//! User exclusions (REQ-097, REQ-030 rewritten): patterns the user adds in Settings so that
//! Spacewise never proposes, previews or cleans what they designate.
//!
//! An excluded path is still scanned and measured; it only stops being a candidate of any rule,
//! of the duplicate finder and of the expert mode. Exclusions only ever *add* protection: they
//! are checked on their own ([`ExclusionSet::is_excluded`]) or layered on top of the compiled
//! list ([`crate::protected::ProtectedSet::with_exclusions`]), and nothing here can make a
//! protected path cleanable.
//!
//! Syntax of a pattern (validated on save by [`normalize_patterns`]):
//!
//! * It starts with a drive (`D:\...`), a UNC share (`\\server\share\...`), one known
//!   environment variable (`%LOCALAPPDATA%\...`, see [`KNOWN_VARIABLES`]) or `**` (any folder on
//!   any drive).
//! * `*` matches zero or more characters inside one component, `?` exactly one character, and a
//!   whole `**` component matches zero or more components.
//! * Matching is case-insensitive, like NTFS: both sides are upper-cased with the same table.
//! * A pattern designates a path and everything below it.
//!
//! The settings file is untrusted input, so every list is validated again when it is compiled.

use std::collections::HashSet;
use std::fmt;
use std::io::Read;
use std::path::Path;

use spacewise_scanner::tree::{NodeId, Tree};

use crate::candidates::{Candidate, CandidateReport};
use crate::estimate::{self, LinkSource};
use crate::normalize::{NormalizedPath, ShortNames, UnicodeUpCase, UpCase, normalize};
use crate::policy::Actionability;
use crate::protected::{EnvSource, MapEnv};

/// Most exclusions a user can keep.
pub const MAX_EXCLUSIONS: usize = 100;
/// Longest pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 512;
/// Most components in one pattern.
pub const MAX_PATTERN_COMPONENTS: usize = 64;
/// Largest settings file read for the exclusions (same limit as the app, REQ-062).
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;

/// Environment variables a pattern may start with, in their canonical spelling.
pub const KNOWN_VARIABLES: &[&str] = &[
    "USERPROFILE",
    "LOCALAPPDATA",
    "APPDATA",
    "TEMP",
    "TMP",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "WINDIR",
    "PUBLIC",
    "ONEDRIVE",
];

/// Why a list of exclusions is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExclusionErrorKind {
    /// More than [`MAX_EXCLUSIONS`] patterns.
    TooMany {
        count: usize,
    },
    Empty,
    /// More than [`MAX_PATTERN_CHARS`] characters.
    TooLong,
    /// More than [`MAX_PATTERN_COMPONENTS`] components.
    TooDeep,
    /// A control character, `<`, `>`, `"`, `|`, or a `:` that is not the drive's.
    InvalidChar,
    /// Not a drive, a UNC share, a known variable or `**` at the start.
    NotAbsolute,
    UnknownVariable(String),
    UnclosedVariable,
    /// A `%VAR%` that is not at the very start.
    VariableNotAtStart,
    /// A `.` or `..` component.
    DotComponent,
    /// `**` mixed with other characters in one component (`a**`).
    BadDoubleStar,
}

/// A list of exclusions that cannot be saved or used, with the position of the bad pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionError {
    /// 0-based index of the pattern, `None` for a problem of the whole list.
    pub index: Option<usize>,
    pub kind: ExclusionErrorKind,
}

impl fmt::Display for ExclusionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(i) = self.index {
            write!(f, "exclusión {}: ", i + 1)?;
        }
        match &self.kind {
            ExclusionErrorKind::TooMany { count } => {
                write!(f, "hay {count} exclusiones y el máximo es {MAX_EXCLUSIONS}")
            }
            ExclusionErrorKind::Empty => f.write_str("está vacía"),
            ExclusionErrorKind::TooLong => {
                write!(f, "pasa de {MAX_PATTERN_CHARS} caracteres")
            }
            ExclusionErrorKind::TooDeep => {
                write!(f, "tiene más de {MAX_PATTERN_COMPONENTS} carpetas")
            }
            ExclusionErrorKind::InvalidChar => f.write_str("tiene un carácter no válido"),
            ExclusionErrorKind::NotAbsolute => f.write_str(
                "debe empezar por una unidad (D:\\), una variable conocida (%LOCALAPPDATA%) o **",
            ),
            ExclusionErrorKind::UnknownVariable(name) => {
                write!(f, "la variable %{name}% no está admitida")
            }
            ExclusionErrorKind::UnclosedVariable => f.write_str("a un % le falta el cierre"),
            ExclusionErrorKind::VariableNotAtStart => {
                f.write_str("una variable solo puede ir al principio")
            }
            ExclusionErrorKind::DotComponent => f.write_str("no admite . ni .. como carpeta"),
            ExclusionErrorKind::BadDoubleStar => {
                f.write_str("** tiene que ser una carpeta entera (\\**\\)")
            }
        }
    }
}

impl std::error::Error for ExclusionError {}

fn err(index: usize, kind: ExclusionErrorKind) -> ExclusionError {
    ExclusionError {
        index: Some(index),
        kind,
    }
}

/// Start of a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Head {
    /// `D:`.
    Drive(char),
    /// `\\server\share`.
    Unc(String, String),
    /// `%NAME%`, canonical name from [`KNOWN_VARIABLES`].
    Var(&'static str),
    /// `**` at the start: any drive, any folder.
    AnyDepth,
}

/// A pattern split into its start and its components (already checked).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Parsed {
    head: Head,
    comps: Vec<String>,
}

impl Parsed {
    fn render(&self) -> String {
        let mut out = match &self.head {
            Head::Drive(d) => format!("{d}:"),
            Head::Unc(server, share) => format!("\\\\{server}\\{share}"),
            Head::Var(name) => format!("%{name}%"),
            Head::AnyDepth => "**".to_owned(),
        };
        if self.comps.is_empty() {
            if matches!(self.head, Head::Drive(_)) {
                out.push('\\');
            }
            return out;
        }
        for c in &self.comps {
            out.push('\\');
            out.push_str(c);
        }
        out
    }
}

fn has_wildcard(component: &str) -> bool {
    component.contains(['*', '?'])
}

fn known_variable(name: &str) -> Option<&'static str> {
    KNOWN_VARIABLES
        .iter()
        .copied()
        .find(|k| k.eq_ignore_ascii_case(name))
}

/// Parses and checks one pattern.
fn parse(index: usize, raw: &str) -> Result<Parsed, ExclusionError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(err(index, ExclusionErrorKind::Empty));
    }
    if text.chars().count() > MAX_PATTERN_CHARS {
        return Err(err(index, ExclusionErrorKind::TooLong));
    }
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|'))
    {
        return Err(err(index, ExclusionErrorKind::InvalidChar));
    }
    let text = text.replace('/', "\\");
    let (head, rest): (Head, &str) = if let Some(after) = text.strip_prefix('%') {
        let end = after
            .find('%')
            .ok_or_else(|| err(index, ExclusionErrorKind::UnclosedVariable))?;
        let name = &after[..end];
        let canonical = known_variable(name)
            .ok_or_else(|| err(index, ExclusionErrorKind::UnknownVariable(name.to_owned())))?;
        let rest = &after[end + 1..];
        if !rest.is_empty() && !rest.starts_with('\\') {
            return Err(err(index, ExclusionErrorKind::NotAbsolute));
        }
        (Head::Var(canonical), rest)
    } else if let Some(body) = text.strip_prefix("\\\\") {
        let mut parts = body.splitn(3, '\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        if server.is_empty()
            || share.is_empty()
            || [server, share]
                .iter()
                .any(|p| has_wildcard(p) || p.contains(['%', ':']) || *p == "." || *p == "..")
        {
            return Err(err(index, ExclusionErrorKind::NotAbsolute));
        }
        let rest_start = 2 + server.len() + 1 + share.len();
        (
            Head::Unc(server.to_owned(), share.to_owned()),
            text.get(rest_start..).unwrap_or(""),
        )
    } else if let Some(rest) = text.strip_prefix("**") {
        if !rest.is_empty() && !rest.starts_with('\\') {
            return Err(err(index, ExclusionErrorKind::BadDoubleStar));
        }
        (Head::AnyDepth, rest)
    } else {
        let bytes = text.as_bytes();
        if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
            return Err(err(
                index,
                if text.contains(':') {
                    ExclusionErrorKind::InvalidChar
                } else {
                    ExclusionErrorKind::NotAbsolute
                },
            ));
        }
        let rest = &text[2..];
        if !rest.is_empty() && !rest.starts_with('\\') {
            return Err(err(index, ExclusionErrorKind::NotAbsolute));
        }
        (Head::Drive((bytes[0] as char).to_ascii_uppercase()), rest)
    };
    let mut comps: Vec<String> = Vec::new();
    for c in rest.split('\\').filter(|c| !c.is_empty()) {
        if c == "." || c == ".." {
            return Err(err(index, ExclusionErrorKind::DotComponent));
        }
        if c.contains(':') {
            return Err(err(index, ExclusionErrorKind::InvalidChar));
        }
        if c.contains('%') {
            return Err(err(index, ExclusionErrorKind::VariableNotAtStart));
        }
        if c.contains("**") && c != "**" {
            return Err(err(index, ExclusionErrorKind::BadDoubleStar));
        }
        // `**\**` is the same as `**`.
        let after_any = comps.last().map_or(head == Head::AnyDepth, |l| l == "**");
        if c == "**" && after_any {
            continue;
        }
        comps.push(c.to_owned());
    }
    if comps.len() > MAX_PATTERN_COMPONENTS {
        return Err(err(index, ExclusionErrorKind::TooDeep));
    }
    Ok(Parsed { head, comps })
}

/// Validates and normalizes a list of exclusions for saving: trims, turns `/` into `\`,
/// collapses repeated separators and `**\**`, drops a trailing `\`, writes the drive letter and
/// the variable in upper case, and drops patterns that only differ in case from an earlier one
/// (NTFS compares names without case).
///
/// # Errors
/// The first problem found: too many patterns, or the index and reason of a bad one.
pub fn normalize_patterns(patterns: &[String]) -> Result<Vec<String>, ExclusionError> {
    if patterns.len() > MAX_EXCLUSIONS {
        return Err(ExclusionError {
            index: None,
            kind: ExclusionErrorKind::TooMany {
                count: patterns.len(),
            },
        });
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (index, raw) in patterns.iter().enumerate() {
        let rendered = parse(index, raw)?.render();
        if seen.insert(UnicodeUpCase.upper(&rendered)) {
            out.push(rendered);
        }
    }
    Ok(out)
}

/// One element of a component glob.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Elem {
    Ch(char),
    /// `?`: one character.
    One,
    /// `*`: zero or more characters.
    Star,
}

/// One compiled component.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Comp {
    /// Upper-cased literal name.
    Lit(String),
    /// Upper-cased glob with `*` and `?`.
    Glob(Vec<Elem>),
    /// `**`: zero or more components.
    AnyDepth,
}

/// Linear two-pointer glob over one component, no backtracking blowup.
fn glob_matches(elems: &[Elem], text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let (mut e, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while t < chars.len() {
        match elems.get(e) {
            Some(Elem::Star) => {
                star = Some((e, t));
                e += 1;
            }
            Some(Elem::One) => {
                e += 1;
                t += 1;
            }
            Some(Elem::Ch(c)) if *c == chars[t] => {
                e += 1;
                t += 1;
            }
            _ => match star {
                Some((se, st)) => {
                    e = se + 1;
                    t = st + 1;
                    star = Some((se, st + 1));
                }
                None => return false,
            },
        }
    }
    elems[e..].iter().all(|x| matches!(x, Elem::Star))
}

impl Comp {
    fn matches(&self, part: &str) -> bool {
        match self {
            Self::Lit(s) => s == part,
            Self::Glob(elems) => glob_matches(elems, part),
            Self::AnyDepth => true,
        }
    }
}

fn compile_component(component: &str, upcase: &dyn UpCase) -> Comp {
    if component == "**" {
        return Comp::AnyDepth;
    }
    let upper = upcase.upper(component);
    if !has_wildcard(&upper) {
        // Same shape as a normalized path: no trailing dots or spaces.
        return Comp::Lit(upper.trim_end_matches(['.', ' ']).to_owned());
    }
    Comp::Glob(
        upper
            .chars()
            .map(|c| match c {
                '*' => Elem::Star,
                '?' => Elem::One,
                other => Elem::Ch(other),
            })
            .collect(),
    )
}

/// A compiled pattern: components matched against the components of a normalized path.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Compiled {
    comps: Vec<Comp>,
}

impl Compiled {
    /// True when the pattern designates `parts` or one of its ancestors (simulation of the
    /// pattern as an automaton, `O(parts * comps)`).
    fn matches_prefix(&self, parts: &[&str]) -> bool {
        let m = self.comps.len();
        let mut states = vec![false; m + 1];
        states[0] = true;
        self.close(&mut states);
        if states[m] {
            return true;
        }
        for part in parts {
            let mut next = vec![false; m + 1];
            for (i, active) in states.iter().enumerate().take(m) {
                if !active {
                    continue;
                }
                match &self.comps[i] {
                    Comp::AnyDepth => next[i] = true,
                    comp => {
                        if comp.matches(part) {
                            next[i + 1] = true;
                        }
                    }
                }
            }
            self.close(&mut next);
            if next[m] {
                return true;
            }
            if !next.iter().any(|s| *s) {
                return false;
            }
            states = next;
        }
        false
    }

    /// `**` may match zero components: its state also reaches the next one.
    fn close(&self, states: &mut [bool]) {
        for i in 0..self.comps.len() {
            if states[i] && self.comps[i] == Comp::AnyDepth {
                states[i + 1] = true;
            }
        }
    }
}

/// The user's exclusions, compiled for this machine. Empty by default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExclusionSet {
    patterns: Vec<Compiled>,
    /// Patterns whose variable is not set on this machine: they match nothing.
    unresolved: Vec<String>,
}

impl ExclusionSet {
    /// No exclusions.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Validates (as [`normalize_patterns`]) and compiles `patterns`. Variables are read from
    /// `env`; the fixed start of each pattern is normalized like any path (volume case table and
    /// 8.3 expansion), the rest is upper-cased with `upcase`. A pattern whose variable is missing
    /// on this machine matches nothing and is listed in [`Self::unresolved`].
    ///
    /// # Errors
    /// The list is not valid.
    pub fn compile(
        patterns: &[String],
        env: &dyn EnvSource,
        upcase: &dyn UpCase,
        short: &dyn ShortNames,
    ) -> Result<Self, ExclusionError> {
        if patterns.len() > MAX_EXCLUSIONS {
            return Err(ExclusionError {
                index: None,
                kind: ExclusionErrorKind::TooMany {
                    count: patterns.len(),
                },
            });
        }
        let mut set = Self::default();
        for (index, raw) in patterns.iter().enumerate() {
            let parsed = parse(index, raw)?;
            match compile_one(&parsed, env, upcase, short) {
                Some(compiled) => set.patterns.push(compiled),
                None => set.unresolved.push(parsed.render()),
            }
        }
        Ok(set)
    }

    /// No pattern to check.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.patterns.is_empty()
    }

    /// Number of compiled patterns.
    #[must_use]
    pub fn len(&self) -> usize {
        self.patterns.len()
    }

    /// Patterns that could not be resolved on this machine (they match nothing).
    #[must_use]
    pub fn unresolved(&self) -> &[String] {
        &self.unresolved
    }

    /// True when `path` is designated by an exclusion or lies below one (REQ-097). The path must
    /// be normalized with the same case table the set was compiled with.
    #[must_use]
    pub fn is_excluded(&self, path: &NormalizedPath) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let parts: Vec<&str> = path
            .as_str()
            .split('\\')
            .filter(|c| !c.is_empty())
            .collect();
        self.patterns.iter().any(|p| p.matches_prefix(&parts))
    }

    /// [`Self::is_excluded`] for a raw path. A path that cannot be normalized counts as excluded
    /// (exclusions only add protection), except when the set is empty.
    #[must_use]
    pub fn is_excluded_path(
        &self,
        path: &str,
        upcase: &dyn UpCase,
        short: &dyn ShortNames,
    ) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        normalize(path, upcase, short).map_or(true, |p| self.is_excluded(&p))
    }
}

fn compile_one(
    parsed: &Parsed,
    env: &dyn EnvSource,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
) -> Option<Compiled> {
    let mut comps: Vec<Comp> = Vec::new();
    let mut rest: &[String] = &parsed.comps;
    let fixed_root = match &parsed.head {
        Head::AnyDepth => {
            comps.push(Comp::AnyDepth);
            None
        }
        Head::Drive(d) => Some(format!("{d}:")),
        Head::Unc(server, share) => Some(format!("\\\\{server}\\{share}")),
        Head::Var(name) => {
            let value = env.var(name)?;
            let value = value.trim();
            if value.is_empty() {
                return None;
            }
            Some(value.to_owned())
        }
    };
    if let Some(mut fixed) = fixed_root {
        // The literal components right after the start join it, so 8.3 names expand.
        let literal = rest
            .iter()
            .take_while(|c| !has_wildcard(c) && *c != "**")
            .count();
        for c in &rest[..literal] {
            fixed.push('\\');
            fixed.push_str(c);
        }
        rest = &rest[literal..];
        let root = normalize(&fixed, upcase, short).ok()?;
        comps.extend(
            root.as_str()
                .split('\\')
                .filter(|c| !c.is_empty())
                .map(|c| Comp::Lit(c.to_owned())),
        );
    }
    comps.extend(rest.iter().map(|c| compile_component(c, upcase)));
    // A trailing `**` adds nothing: a pattern already covers everything below it.
    while comps.len() > 1 && comps.last() == Some(&Comp::AnyDepth) {
        comps.pop();
    }
    Some(Compiled { comps })
}

/// Reads the `exclusions` list of the app's settings file, for the processes that do not hold
/// the settings in memory (the CLI and the cleaning executor).
///
/// A missing file or a file without the field gives no exclusions. A file that is too large, is
/// not JSON, or whose list is not valid is an error: the caller must not clean then, because the
/// user's exclusions cannot be honoured.
///
/// # Errors
/// The file cannot be read or its exclusions are not valid.
pub fn read_from_settings(path: &Path) -> Result<Vec<String>, String> {
    let Some(value) = read_settings_json(path)? else {
        return Ok(Vec::new());
    };
    let Some(list) = value.get("exclusions") else {
        return Ok(Vec::new());
    };
    let list: Vec<String> = serde_json::from_value(list.clone())
        .map_err(|e| format!("settings exclusions are not a list of text: {e}"))?;
    normalize_patterns(&list).map_err(|e| format!("settings exclusions: {e}"))
}

/// The app's settings file as JSON, read with the app's size limit (REQ-062). `None` when the
/// file does not exist. Shared by every reader of the settings outside the app (exclusions,
/// marker values), so the CLI sees the same file the same way.
///
/// # Errors
/// The file cannot be read, is too large or is not JSON.
pub(crate) fn read_settings_json(path: &Path) -> Result<Option<serde_json::Value>, String> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("settings file cannot be read: {e}")),
    };
    let mut bytes = Vec::new();
    file.take(MAX_SETTINGS_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("settings file cannot be read: {e}"))?;
    if bytes.len() as u64 > MAX_SETTINGS_BYTES {
        return Err("settings file is too large".to_owned());
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| format!("settings file is not JSON: {e}"))
}

/// A copy of the [`KNOWN_VARIABLES`] of `env`, to compile exclusions again later without the
/// original environment (the app keeps it with a finished scan).
#[must_use]
pub fn snapshot_env(env: &dyn EnvSource) -> MapEnv {
    let pairs: Vec<(String, String)> = KNOWN_VARIABLES
        .iter()
        .filter_map(|name| env.var(name).map(|value| ((*name).to_owned(), value)))
        .collect();
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    MapEnv::new(&borrowed)
}

/// The exclusions saved in the app's settings file, compiled for this machine (process
/// environment, the system case table and 8.3 expansion). For the cleaning executors of the app
/// and the CLI, which layer them on the protected list right before acting.
///
/// # Errors
/// See [`read_from_settings`]; the caller must not clean then.
#[cfg(windows)]
pub fn system_from_settings(path: &Path) -> Result<ExclusionSet, String> {
    use crate::ffi::system::{SystemShortNames, SystemUpCase};
    use crate::protected::ProcessEnv;
    let list = read_from_settings(path)?;
    ExclusionSet::compile(&list, &ProcessEnv, &SystemUpCase, &SystemShortNames)
        .map_err(|e| e.to_string())
}

/// Takes the user's exclusions into a candidate report (REQ-097):
///
/// * a candidate whose path is excluded (or lies below an exclusion) leaves the report, whatever
///   its actionability;
/// * an executable candidate that holds excluded entries is kept, cleaned around them like
///   around protected entries (`protected_inside`, `contents_only`), and its estimate leaves
///   them out.
///
/// The order (largest freeable space first) and `nested_in` are rebuilt. With an empty set the
/// report comes back as it was.
#[must_use]
pub fn apply_to_report(
    report: CandidateReport,
    tree: &Tree,
    exclusions: &ExclusionSet,
    upcase: &dyn UpCase,
    short: &dyn ShortNames,
    links: &dyn LinkSource,
) -> CandidateReport {
    if exclusions.is_empty() {
        return report;
    }
    let CandidateReport {
        candidates,
        disabled,
    } = report;
    let excluded_node = |id: NodeId| exclusions.is_excluded_path(&tree.path(id), upcase, short);
    let keep: Vec<bool> = candidates
        .iter()
        .map(|c| !exclusions.is_excluded_path(&c.path, upcase, short))
        .collect();
    let orig_nested: Vec<Option<usize>> = candidates.iter().map(|c| c.nested_in).collect();
    let mut kept: Vec<(usize, Candidate)> = Vec::new();
    for (index, mut candidate) in candidates.into_iter().enumerate() {
        if !keep[index] {
            continue;
        }
        if candidate.actionability == Actionability::Executable {
            let below = excluded_below(tree, candidate.node, &excluded_node);
            if !below.is_empty() {
                candidate.protected_inside = true;
                candidate.contents_only = true;
                candidate.estimate =
                    estimate::estimate_one_excluding(tree, candidate.node, links, &below);
            }
        }
        kept.push((index, candidate));
    }
    // Old index -> position among the kept ones.
    let mut position: Vec<Option<usize>> = vec![None; keep.len()];
    for (pos, (old, _)) in kept.iter().enumerate() {
        position[*old] = Some(pos);
    }
    // The closest container that is still in the report: a removed one is skipped and the chain
    // goes on to its own container (the bound only guards against bad data).
    let container = |old: usize| {
        let mut current = orig_nested.get(old).copied().flatten();
        for _ in 0..=orig_nested.len() {
            let outer = current?;
            if let Some(pos) = position.get(outer).copied().flatten() {
                return Some(pos);
            }
            current = orig_nested.get(outer).copied().flatten();
        }
        None
    };
    let containers: Vec<Option<usize>> = kept.iter().map(|(old, _)| container(*old)).collect();
    let mut out: Vec<Candidate> = kept.into_iter().map(|(_, c)| c).collect();
    for (candidate, nested) in out.iter_mut().zip(containers) {
        candidate.nested_in = nested;
    }
    // Re-sort by size: the estimates of candidates with excluded entries shrank.
    let mut indexed: Vec<(usize, Candidate)> = out.into_iter().enumerate().collect();
    indexed.sort_by(|(_, a), (_, b)| {
        b.estimate
            .on_disk
            .cmp(&a.estimate.on_disk)
            .then_with(|| b.estimate.logical.cmp(&a.estimate.logical))
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut final_index = vec![0usize; indexed.len()];
    for (pos, (i, _)) in indexed.iter().enumerate() {
        final_index[*i] = pos;
    }
    let candidates = indexed
        .into_iter()
        .map(|(_, mut c)| {
            c.nested_in = c.nested_in.map(|outer| final_index[outer]);
            c
        })
        .collect();
    CandidateReport {
        candidates,
        disabled,
    }
}

/// The topmost excluded entries below `node` (not `node` itself). An excluded subtree is not
/// walked further.
fn excluded_below(
    tree: &Tree,
    node: NodeId,
    is_excluded: &dyn Fn(NodeId) -> bool,
) -> HashSet<NodeId> {
    let mut found = HashSet::new();
    let mut level: Vec<NodeId> = tree.children(node).collect();
    while !level.is_empty() {
        let mut next = Vec::new();
        for &id in &level {
            if is_excluded(id) {
                found.insert(id);
            } else if tree.is_dir(id) {
                next.extend(tree.children(id));
            }
        }
        level = next;
    }
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::normalize::{NoShortNames, normalize_basic};
    use crate::protected::MapEnv;

    fn env() -> MapEnv {
        MapEnv::new(&[
            ("USERPROFILE", r"C:\Users\usuario"),
            ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
            ("TEMP", r"C:\Data\TEMPOR~1"),
        ])
    }

    fn set(patterns: &[&str]) -> ExclusionSet {
        let list: Vec<String> = patterns.iter().map(|p| (*p).to_owned()).collect();
        ExclusionSet::compile(&list, &env(), &UnicodeUpCase, &NoShortNames).unwrap()
    }

    fn excluded(s: &ExclusionSet, path: &str) -> bool {
        s.is_excluded(&normalize_basic(path).unwrap())
    }

    #[test]
    fn glob_handles_star_and_question_mark() {
        let g = |p: &str| match compile_component(p, &UnicodeUpCase) {
            Comp::Glob(e) => e,
            other => panic!("not a glob: {other:?}"),
        };
        assert!(glob_matches(&g("*.LOG"), "A.LOG"));
        assert!(glob_matches(&g("*.LOG"), ".LOG"));
        assert!(!glob_matches(&g("*.LOG"), "A.LOGX"));
        assert!(glob_matches(&g("V?"), "V1"));
        assert!(!glob_matches(&g("V?"), "V"));
        assert!(!glob_matches(&g("V?"), "V12"));
        assert!(glob_matches(&g("*A*B"), "XAYB"));
        assert!(!glob_matches(&g("*A*B"), "BA"));
    }

    #[test]
    fn a_trailing_double_star_is_the_pattern_itself() {
        let s = set(&[r"D:\Keep\**"]);
        assert!(excluded(&s, r"D:\Keep"));
        assert!(excluded(&s, r"D:\Keep\a\b"));
        assert!(!excluded(&s, r"D:\Keeper"));
    }

    #[test]
    fn short_names_in_a_variable_are_expanded_through_the_normalizer() {
        struct Fs;
        impl ShortNames for Fs {
            fn expand(&self, parent: &str, c: &str) -> Option<String> {
                (parent == r"C:\DATA" && c.eq_ignore_ascii_case("TEMPOR~1"))
                    .then(|| "Temporales".to_owned())
            }
        }
        let s = ExclusionSet::compile(&[r"%TEMP%\keep".to_owned()], &env(), &UnicodeUpCase, &Fs)
            .unwrap();
        assert!(excluded(&s, r"C:\Data\Temporales\keep\x"));
    }

    #[test]
    fn render_round_trips() {
        for (raw, want) in [
            ("d:/Keep//this/", r"D:\Keep\this"),
            ("  %localappdata%\\x  ", r"%LOCALAPPDATA%\x"),
            (r"**\**\node_modules\**\**", r"**\node_modules\**"),
            ("e:", r"E:\"),
            (r"\\srv\share\a", r"\\srv\share\a"),
        ] {
            assert_eq!(normalize_patterns(&[raw.to_owned()]).unwrap(), vec![want]);
        }
    }
}
