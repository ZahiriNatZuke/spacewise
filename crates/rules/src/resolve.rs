//! Resolution of variables and markers in rule patterns, and validation of the resulting root
//! (REQ-020).
//!
//! A pattern becomes a [`PatternMatcher`]: a fixed absolute root plus wildcard components. The
//! root must be absolute, must not be a drive root, must not be the user profile or one of its
//! parents, must not lie inside a protected path and must not be an ancestor of one
//! ([`ProtectedSet`], T10). A missing or empty variable, or an unresolved marker, disables the
//! rule with a reason and never widens the root.

use std::collections::BTreeMap;
use std::fmt;

use crate::detect::{Probe, detect_installed, detect_markers};
use crate::matcher::{PatternMatcher, Piece};
use crate::normalize::{
    NoShortNames, NormalizedPath, ShortNames, UnicodeUpCase, UpCase, normalize,
};
use crate::pattern::{self, Marker, Token};
use crate::protected::{EnvSource, ProtectedSet};

/// Why a resolved root is not acceptable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RootProblem {
    /// Not an absolute path that can be normalized (text of the error).
    Invalid(String),
    /// A drive root such as `C:\` (or a bare UNC share).
    DriveRoot,
    /// The user profile or one of its parents.
    ProfileOrParent,
    /// `USERPROFILE` is missing, so the profile check cannot be done (fail closed).
    ProfileUnknown,
    /// Inside a protected path.
    InsideProtected,
    /// An ancestor of a protected path.
    AncestorOfProtected,
}

impl RootProblem {
    fn explain(&self) -> String {
        match self {
            Self::Invalid(e) => format!("no es una ruta absoluta válida ({e})"),
            Self::DriveRoot => "es la raíz de una unidad".to_owned(),
            Self::ProfileOrParent => {
                "es la carpeta del usuario o una carpeta que la contiene".to_owned()
            }
            Self::ProfileUnknown => {
                "no se pudo comprobar la carpeta del usuario (falta USERPROFILE)".to_owned()
            }
            Self::InsideProtected => "está dentro de una ruta protegida".to_owned(),
            Self::AncestorOfProtected => "contiene una ruta protegida".to_owned(),
        }
    }
}

/// Why a rule pattern is disabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisabledReason {
    InvalidPattern(String),
    /// Environment variable missing or empty.
    UnresolvedVariable(String),
    /// Marker with neither a configured nor a detected value.
    UnresolvedMarker(Marker),
    /// Marker value points to a folder that does not exist (any more).
    MarkerPathMissing {
        marker: Marker,
        path: String,
    },
    UnsafeMarker {
        marker: Marker,
        problem: RootProblem,
    },
    UnsafeRoot(RootProblem),
}

impl DisabledReason {
    /// Spanish explanation of why the rule is off.
    #[must_use]
    pub fn explain(&self) -> String {
        match self {
            Self::InvalidPattern(e) => format!("El patrón de ruta no es válido: {e}."),
            Self::UnresolvedVariable(v) => {
                format!("La variable de entorno %{v}% no existe o está vacía.")
            }
            Self::UnresolvedMarker(m) => format!("El marcador {m} no tiene valor."),
            Self::MarkerPathMissing { marker, path } => {
                format!("El marcador {marker} apunta a «{path}», que ya no existe.")
            }
            Self::UnsafeMarker { marker, problem } => {
                format!("El valor de {marker} no es seguro: {}.", problem.explain())
            }
            Self::UnsafeRoot(problem) => {
                format!("La ruta de la regla no es segura: {}.", problem.explain())
            }
        }
    }

    /// Spanish hint on how to turn the rule on.
    #[must_use]
    pub fn how_to_enable(&self) -> String {
        match self {
            Self::InvalidPattern(_) | Self::UnsafeRoot(_) => {
                "Esta regla no se puede activar desde Ajustes: la ruta de la regla no es utilizable."
                    .to_owned()
            }
            Self::UnresolvedVariable(v) => {
                format!("Define la variable de entorno {v} con una carpeta válida y reinicia la aplicación.")
            }
            Self::UnresolvedMarker(m)
            | Self::MarkerPathMissing { marker: m, .. }
            | Self::UnsafeMarker { marker: m, .. } => format!(
                "Elige la carpeta de {m} desde la pantalla de limpieza (botón «Elegir carpeta»); la regla se activa al guardar."
            ),
        }
    }
}

impl DisabledReason {
    /// The marker this reason is about, when it is about one.
    #[must_use]
    pub fn marker(&self) -> Option<Marker> {
        match self {
            Self::UnresolvedMarker(m)
            | Self::MarkerPathMissing { marker: m, .. }
            | Self::UnsafeMarker { marker: m, .. } => Some(*m),
            _ => None,
        }
    }
}

impl fmt::Display for DisabledReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.explain())
    }
}

/// Marker values the user configured in Settings. They win over detected ones.
#[derive(Debug, Clone, Default)]
pub struct MarkerSettings {
    configured: BTreeMap<Marker, String>,
}

impl MarkerSettings {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets (or, with a blank value, clears) the configured value of a marker.
    pub fn set(&mut self, marker: Marker, value: &str) {
        if value.trim().is_empty() {
            self.configured.remove(&marker);
        } else {
            self.configured.insert(marker, value.trim().to_owned());
        }
    }

    /// The `markers` map of the app's settings (`Projects` to a path...). Unknown names are
    /// ignored. The app and the CLI both build their marker values here, so a scheduled run
    /// resolves `{Projects}` to the folder the user chose in Settings, never to a detected one
    /// when a value is configured.
    #[must_use]
    pub fn from_names<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut settings = Self::new();
        for (name, value) in pairs {
            if let Some(marker) = Marker::from_name(name) {
                settings.set(marker, value);
            }
        }
        settings
    }

    /// The marker values saved in the app's settings file (`<data>\settings.json`), for the
    /// processes that do not hold the settings in memory (the CLI of the scheduled tasks). A
    /// missing file or a file without `markers` configures nothing (detection then applies, as
    /// in the app).
    ///
    /// # Errors
    /// The file cannot be read, is too large, is not JSON or its `markers` is not a map of text:
    /// the caller must not clean then, because the user's choice cannot be honoured.
    pub fn read_from_settings(path: &std::path::Path) -> Result<Self, String> {
        let Some(value) = crate::exclusions::read_settings_json(path)? else {
            return Ok(Self::new());
        };
        let Some(markers) = value.get("markers") else {
            return Ok(Self::new());
        };
        let markers: BTreeMap<String, String> = serde_json::from_value(markers.clone())
            .map_err(|e| format!("settings markers are not a map of text: {e}"))?;
        Ok(Self::from_names(
            markers.iter().map(|(k, v)| (k.as_str(), v.as_str())),
        ))
    }

    /// The configured value of `marker`, if any.
    #[must_use]
    pub fn get(&self, marker: Marker) -> Option<&str> {
        self.configured.get(&marker).map(String::as_str)
    }
}

/// Where the effective value of a marker comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerSource {
    Configured,
    Detected,
}

/// State of one marker, for the Settings screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerInfo {
    pub marker: Marker,
    pub source: Option<MarkerSource>,
    pub value: Option<String>,
    /// The tool the marker stands for is installed (or the user set a value by hand). When it
    /// is not, the rules that need the marker are left out without a warning.
    pub installed: bool,
    /// `Ok` when rules that use it are enabled.
    pub status: Result<(), DisabledReason>,
}

/// Prefix of a pattern that applies to every fixed drive.
pub const DRIVE_PREFIX: &str = "{Drive}";

/// Resolves patterns against an injected environment.
pub struct Resolver<'a> {
    env: &'a dyn EnvSource,
    protected: &'a ProtectedSet,
    probe: &'a dyn Probe,
    upcase: Box<dyn UpCase + Send + Sync>,
    short: Box<dyn ShortNames + Send + Sync>,
    profile: Option<NormalizedPath>,
    markers: BTreeMap<Marker, MarkerInfo>,
    fixed_drives: Vec<char>,
}

impl<'a> Resolver<'a> {
    /// Resolver with the portable normalizers (no 8.3 expansion).
    #[must_use]
    pub fn new(
        env: &'a dyn EnvSource,
        protected: &'a ProtectedSet,
        probe: &'a dyn Probe,
        settings: &MarkerSettings,
    ) -> Self {
        Self::with_normalizers(
            env,
            protected,
            probe,
            settings,
            Box::new(UnicodeUpCase),
            Box::new(NoShortNames),
        )
    }

    /// Resolver for the running system (real environment, file system and Windows tables).
    #[cfg(windows)]
    #[must_use]
    pub fn system(
        protected: &'a ProtectedSet,
        settings: &MarkerSettings,
        env: &'a crate::protected::ProcessEnv,
        probe: &'a crate::detect::RealProbe,
    ) -> Self {
        use crate::ffi::system::{SystemShortNames, SystemUpCase};
        Self::with_normalizers(
            env,
            protected,
            probe,
            settings,
            Box::new(SystemUpCase),
            Box::new(SystemShortNames),
        )
    }

    #[must_use]
    pub fn with_normalizers(
        env: &'a dyn EnvSource,
        protected: &'a ProtectedSet,
        probe: &'a dyn Probe,
        settings: &MarkerSettings,
        upcase: Box<dyn UpCase + Send + Sync>,
        short: Box<dyn ShortNames + Send + Sync>,
    ) -> Self {
        let profile = env
            .var("USERPROFILE")
            .filter(|v| !v.trim().is_empty())
            .and_then(|v| normalize(&v, upcase.as_ref(), short.as_ref()).ok());
        let mut resolver = Self {
            env,
            protected,
            probe,
            upcase,
            short,
            profile,
            markers: BTreeMap::new(),
            fixed_drives: probe.fixed_drives(),
        };
        let detected = detect_markers(env, probe);
        let installed = detect_installed(env, probe);
        for marker in Marker::ALL {
            let (source, value) = match (settings.configured.get(&marker), detected.get(&marker)) {
                (Some(v), _) => (Some(MarkerSource::Configured), Some(v.clone())),
                (None, Some(v)) => (Some(MarkerSource::Detected), Some(v.clone())),
                (None, None) => (None, None),
            };
            let status = match &value {
                Some(v) => resolver.check_marker(marker, v),
                None => Err(DisabledReason::UnresolvedMarker(marker)),
            };
            resolver.markers.insert(
                marker,
                MarkerInfo {
                    marker,
                    source,
                    installed: source == Some(MarkerSource::Configured)
                        || installed.contains(&marker),
                    value: status.as_ref().ok().cloned().or(value),
                    status: status.map(|_| ()),
                },
            );
        }
        resolver
    }

    /// State of every marker: effective value, origin and whether it is usable.
    #[must_use]
    pub fn markers(&self) -> Vec<MarkerInfo> {
        self.markers.values().cloned().collect()
    }

    /// Whether the tool behind `marker` is installed (see [`MarkerInfo::installed`]).
    #[must_use]
    pub fn marker_installed(&self, marker: Marker) -> bool {
        self.markers.get(&marker).is_some_and(|i| i.installed)
    }

    /// Expands the per-drive prefix `{Drive}` of a pattern into one pattern per fixed drive
    /// (`C:`, `D:`, ...); any other pattern comes back as it is. It is understood only as a
    /// prefix, and a drive root is never a pattern root (see `check_root`), so every expanded
    /// pattern still needs at least one folder under the drive.
    #[must_use]
    pub fn expand_drives(&self, pattern: &str) -> Vec<String> {
        let Some(rest) = pattern.strip_prefix(DRIVE_PREFIX) else {
            return vec![pattern.to_owned()];
        };
        if self.fixed_drives.is_empty() {
            // Nothing to expand to: the literal prefix makes the pattern fail with a reason.
            return vec![pattern.to_owned()];
        }
        self.fixed_drives
            .iter()
            .map(|d| format!("{}:{rest}", d.to_ascii_uppercase()))
            .collect()
    }

    fn normalize(&self, text: &str) -> Result<NormalizedPath, RootProblem> {
        normalize(text, self.upcase.as_ref(), self.short.as_ref())
            .map_err(|e| RootProblem::Invalid(e.to_string()))
    }

    /// The path lies in the folder of the user. `false` when either cannot be normalized.
    #[must_use]
    pub fn in_profile(&self, path: &str) -> bool {
        match (&self.profile, self.normalize(path)) {
            (Some(profile), Ok(p)) => p.starts_with(profile),
            _ => false,
        }
    }

    /// Shared safety checks for a root.
    ///
    /// `allow_inside_protected` is only for rules that can never run (`resolve_display_only`): a
    /// root inside a protected path is tolerated, every other check still applies.
    fn check_root(
        &self,
        root: &NormalizedPath,
        allow_inside_protected: bool,
    ) -> Result<(), RootProblem> {
        if root.depth() == 0 {
            return Err(RootProblem::DriveRoot);
        }
        let profile = self.profile.as_ref().ok_or(RootProblem::ProfileUnknown)?;
        if profile.starts_with(root) {
            return Err(RootProblem::ProfileOrParent);
        }
        let inside = self.protected.is_protected_normalized(root);
        if inside && !allow_inside_protected {
            return Err(RootProblem::InsideProtected);
        }
        // A display-only root that is itself protected (the folder, or a folder with protected
        // sub-folders such as `C:\$Recycle.Bin`) is the case being allowed; a root that is only
        // an ancestor of protected paths is still rejected.
        if !inside && self.protected.covers_protected(root.as_str()) {
            return Err(RootProblem::AncestorOfProtected);
        }
        Ok(())
    }

    fn check_marker(&self, marker: Marker, value: &str) -> Result<String, DisabledReason> {
        let unsafe_marker = |problem| DisabledReason::UnsafeMarker { marker, problem };
        let trimmed = value.trim().trim_end_matches(['\\', '/']);
        let root = self.normalize(trimmed).map_err(unsafe_marker)?;
        // Steam's default library lives under `Program Files (x86)`, which is protected; its
        // cache folders are carved out with exceptions. So `{SteamLibrary}` alone may sit inside
        // a protected zone: every pattern root built from it goes through `check_root` again and
        // only that final root decides. Every other marker and problem still disables the rule.
        match self.check_root(&root, false) {
            Ok(()) => {}
            Err(RootProblem::InsideProtected) if marker == Marker::SteamLibrary => {}
            Err(problem) => return Err(unsafe_marker(problem)),
        }
        if !self.probe.dir_exists(trimmed) {
            return Err(DisabledReason::MarkerPathMissing {
                marker,
                path: trimmed.to_owned(),
            });
        }
        Ok(trimmed.to_owned())
    }

    /// Expands one pattern.
    ///
    /// # Errors
    /// A [`DisabledReason`] when the pattern is invalid, a variable or marker is missing, empty
    /// or unsafe, or the resulting root is not acceptable.
    pub fn resolve(&self, pattern_text: &str) -> Result<PatternMatcher, DisabledReason> {
        self.resolve_inner(pattern_text, false)
    }

    /// Like [`Resolver::resolve`], but a root inside a protected path is accepted (REQ-022: the
    /// informative and guide-only rules are shown with their size even over system folders).
    ///
    /// Only for rules whose actionability is not executable: the caller must never build an
    /// executable candidate from the result. A drive root, the user profile, an ancestor of a
    /// protected path and every variable or marker problem still disable the pattern.
    ///
    /// # Errors
    /// The same [`DisabledReason`]s as [`Resolver::resolve`], except `InsideProtected`.
    pub fn resolve_display_only(
        &self,
        pattern_text: &str,
    ) -> Result<PatternMatcher, DisabledReason> {
        self.resolve_inner(pattern_text, true)
    }

    fn resolve_inner(
        &self,
        pattern_text: &str,
        allow_inside_protected: bool,
    ) -> Result<PatternMatcher, DisabledReason> {
        let tokens = pattern::parse(pattern_text)
            .map_err(|e| DisabledReason::InvalidPattern(e.to_string()))?;
        let mut pieces: Vec<Piece> = Vec::new();
        for token in tokens {
            match token {
                Token::Lit(s) => pieces.push(Piece::Lit(s)),
                Token::Star => pieces.push(Piece::Star),
                Token::Env(name) => {
                    let value = self
                        .env
                        .var(&name)
                        .map(|v| v.trim().trim_end_matches(['\\', '/']).to_owned())
                        .filter(|v| !v.is_empty())
                        .ok_or(DisabledReason::UnresolvedVariable(name))?;
                    pieces.push(Piece::Lit(value));
                }
                Token::Marker(marker) => {
                    let info = self
                        .markers
                        .get(&marker)
                        .ok_or(DisabledReason::UnresolvedMarker(marker))?;
                    if let Err(reason) = &info.status {
                        return Err(reason.clone());
                    }
                    let value = info
                        .value
                        .clone()
                        .ok_or(DisabledReason::UnresolvedMarker(marker))?;
                    pieces.push(Piece::Lit(value));
                }
            }
        }
        self.build(&pieces, allow_inside_protected)
    }

    fn build(
        &self,
        pieces: &[Piece],
        allow_inside_protected: bool,
    ) -> Result<PatternMatcher, DisabledReason> {
        let star_at = pieces.iter().position(|p| matches!(p, Piece::Star));
        let head = star_at.map_or(pieces, |i| &pieces[..i]);
        let prefix: String = head
            .iter()
            .filter_map(|p| match p {
                Piece::Lit(s) => Some(s.as_str()),
                Piece::Star => None,
            })
            .collect();
        let (root_text, tail): (&str, Vec<Piece>) = match star_at {
            None => (prefix.as_str(), Vec::new()),
            Some(i) => {
                let (root, partial) = match prefix.rfind(['\\', '/']) {
                    Some(cut) => (&prefix[..cut], &prefix[cut + 1..]),
                    None => ("", prefix.as_str()),
                };
                let mut tail = vec![Piece::Lit(partial.to_owned())];
                tail.extend_from_slice(&pieces[i..]);
                (root, tail)
            }
        };
        let rest = self.split_components(&tail);
        let dotted = |c: &str| c == "." || c == "..";
        if root_text.split(['\\', '/']).any(dotted)
            || rest
                .iter()
                .any(|c| matches!(c.as_slice(), [Piece::Lit(s)] if dotted(s)))
        {
            return Err(DisabledReason::InvalidPattern(
                "`.` and `..` components are not allowed".to_owned(),
            ));
        }
        let root = self
            .normalize(root_text)
            .map_err(DisabledReason::UnsafeRoot)?;
        self.check_root(&root, allow_inside_protected)
            .map_err(DisabledReason::UnsafeRoot)?;
        Ok(PatternMatcher::new(root, rest))
    }

    fn split_components(&self, pieces: &[Piece]) -> Vec<Vec<Piece>> {
        let mut comps: Vec<Vec<Piece>> = Vec::new();
        let mut current: Vec<Piece> = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Star => current.push(Piece::Star),
                Piece::Lit(s) => {
                    let mut segments = s.split(['\\', '/']);
                    if let Some(first) = segments.next()
                        && !first.is_empty()
                    {
                        current.push(Piece::Lit(self.upcase.upper(first)));
                    }
                    for seg in segments {
                        comps.push(std::mem::take(&mut current));
                        if !seg.is_empty() {
                            current.push(Piece::Lit(self.upcase.upper(seg)));
                        }
                    }
                }
            }
        }
        comps.push(current);
        comps.retain(|c| !c.is_empty());
        comps
    }
}
