//! Structured form of the verifier's reasons, so the screen and the native dialog compose the
//! text in the user's language instead of showing the English sentence of the log.
//!
//! Every reason of the verifier is built with [`make`] from one row of [`REASONS`]: the verdicts
//! keep their neutral English `String` (log, history), and [`parse_reason`] turns it back into
//! `code` plus parameters by matching the same row. A reason that matches no row (a text from
//! outside, such as an OS error) comes out as `other` with its raw text. The Spanish and
//! English columns are what the user sees; `src/i18n/{es,en}.json` carry the same text
//! (a test keeps them equal). The text of every language, those two included, is served from
//! `texts/<code>.json` under `reason.<code>` (`crate::texts`); a test keeps the two columns equal
//! to `texts/es.json` and `texts/en.json`.

use std::collections::BTreeMap;

use crate::language::Language;

/// One row: code, template of the log text, Spanish text, English text. A `{name}` is a
/// parameter. The order matters: the first row that matches wins, so the narrower ones come first.
type Row = (&'static str, &'static str, &'static str, &'static str);

pub const REASONS: &[Row] = &[
    (
        "config_file",
        "`{file}` in an ancestor folder can change the tool ({path})",
        "El archivo de configuración {path} puede cambiar lo que hace la herramienta. Muévelo o cámbiale el nombre para poder limpiar",
        "The configuration file {path} can change what the tool does. Move it or rename it to be able to clean",
    ),
    (
        "config_global_json",
        "global.json in an ancestor folder could select another .NET SDK ({path})",
        "El archivo {path} podría elegir otra versión de .NET",
        "The file {path} could select another .NET version",
    ),
    (
        "config_package_manager",
        "`package.json` with `packageManager` in an ancestor folder ({path})",
        "El archivo {path} pide una versión concreta de la herramienta",
        "The file {path} asks for a specific version of the tool",
    ),
    (
        "store_moved",
        "the store folder {path} is a link or cannot be opened",
        "La carpeta {path} es un enlace a otro sitio o no se puede abrir: no se limpia para no borrar donde no toca",
        "The folder {path} is a link to another place or cannot be opened: it is not cleaned, so nothing is deleted where it should not be",
    ),
    (
        "config_unreadable",
        "`{file}` in an ancestor folder cannot be read ({path})",
        "No se pudo leer el archivo de configuración {path}",
        "The configuration file {path} could not be read",
    ),
    (
        "revocation_unchecked",
        "revocation not checkable (revocación no comprobable)",
        "No se pudo comprobar la revocación de la firma",
        "The signature revocation could not be checked",
    ),
    (
        "folder_writable",
        "folder writable by the current user: {path}",
        "La carpeta es escribible por tu usuario: {path}",
        "The folder is writable by your user: {path}",
    ),
    (
        "cannot_read_permissions",
        "cannot read the permissions of {path}: {error}",
        "No se pudieron leer los permisos de {path}: {error}",
        "Could not read the permissions of {path}: {error}",
    ),
    (
        "version_not_in_table",
        "version {version} of {tool} is not in the table",
        "La versión {version} de {tool} no está en la tabla de versiones conocidas",
        "Version {version} of {tool} is not in the table of known versions",
    ),
    (
        "not_signed",
        "{exe} is not signed",
        "{exe} no está firmado",
        "{exe} is not signed",
    ),
    (
        "hash_unavailable",
        "{exe}: hash not available",
        "{exe}: no se pudo calcular el hash",
        "{exe}: the hash could not be computed",
    ),
    (
        "local_build",
        "{exe} is a local build without a published hash",
        "{exe} es una compilación local sin hash publicado",
        "{exe} is a local build without a published hash",
    ),
    (
        "unexpected_publisher",
        "{exe} is signed by `{publisher}`, not an expected publisher, and its hash is not in the table",
        "{exe} está firmado por «{publisher}», que no es un editor esperado, y su hash no está en la tabla",
        "{exe} is signed by “{publisher}”, which is not an expected publisher, and its hash is not in the table",
    ),
    (
        "hash_not_in_table",
        "{exe}: version not in the table (sha256 {sha256})",
        "{exe}: versión que no está en la tabla (sha256 {sha256})",
        "{exe}: version not in the table (sha256 {sha256})",
    ),
    (
        "hash_of_other_version",
        "{exe} does not have the hash of {key} {version} (hash of another known version or modified)",
        "{exe} no tiene el hash de {key} {version} (es el de otra versión conocida o fue modificado)",
        "{exe} does not have the hash of {key} {version} (it is the hash of another known version or it was modified)",
    ),
    (
        "hash_of_other",
        "{exe} has the hash of {other}",
        "{exe} tiene el hash de {other}",
        "{exe} has the hash of {other}",
    ),
    (
        "publisher_mismatch",
        "publisher `{publisher}` is not the expected `{expected}`",
        "El editor «{publisher}» no es el esperado («{expected}»)",
        "The publisher “{publisher}” is not the expected one (“{expected}”)",
    ),
    (
        "signature_unreadable",
        "signature without a readable signer",
        "Firma sin un firmante legible",
        "Signature without a readable signer",
    ),
    (
        "signature_modified",
        "signature does not match the file (modified)",
        "La firma no coincide con el archivo (fue modificado)",
        "The signature does not match the file (it was modified)",
    ),
    (
        "signature_invalid",
        "invalid signature (0x{code})",
        "Firma no válida (0x{code})",
        "Invalid signature (0x{code})",
    ),
    (
        "cannot_hold_folder",
        "cannot hold folder `{rel}` without write sharing: {error}",
        "No se pudo retener la carpeta «{rel}» sin compartir escritura: {error}",
        "Could not hold the folder “{rel}” without write sharing: {error}",
    ),
    (
        "cannot_hold_file",
        "cannot hold `{rel}` without write sharing: {error}",
        "No se pudo retener «{rel}» sin compartir escritura: {error}",
        "Could not hold “{rel}” without write sharing: {error}",
    ),
    (
        "cannot_hold_exe",
        "cannot hold {path} without write sharing: {error}",
        "No se pudo retener {path} sin compartir escritura: {error}",
        "Could not hold {path} without write sharing: {error}",
    ),
    (
        "name_altered",
        "{path} has a name Windows alters when launching (trailing dot or space, or a reserved name)",
        "{path} tiene un nombre que Windows altera al lanzarlo (punto o espacio final, o nombre reservado)",
        "{path} has a name that Windows alters when launching it (a trailing dot or space, or a reserved name)",
    ),
    (
        "no_js_entry",
        "no JS entry point",
        "La herramienta no tiene punto de entrada JS",
        "The tool has no JS entry point",
    ),
    (
        "no_package_folder",
        "no package folder",
        "No se encontró la carpeta del paquete",
        "The package folder was not found",
    ),
    (
        "no_site_packages",
        "no site-packages",
        "No se encontró la carpeta site-packages",
        "The site-packages folder was not found",
    ),
    (
        "cannot_read_folder",
        "cannot read folder `{rel}`: {error}",
        "No se pudo leer la carpeta «{rel}»: {error}",
        "Could not read the folder “{rel}”: {error}",
    ),
    (
        "reparse_point",
        "reparse point inside the package: `{rel}`",
        "Punto de reanálisis dentro del paquete: «{rel}»",
        "Reparse point inside the package: “{rel}”",
    ),
    (
        "folder_too_deep",
        "package folder too deep at `{prefix}`",
        "La carpeta del paquete es demasiado profunda en «{prefix}»",
        "The package folder is too deep at “{prefix}”",
    ),
    (
        "cannot_list",
        "cannot list `{prefix}`: {error}",
        "No se pudo listar «{prefix}»: {error}",
        "Could not list “{prefix}”: {error}",
    ),
    (
        "non_utf8_name",
        "non-UTF-8 name inside `{prefix}`",
        "Nombre que no es UTF-8 dentro de «{prefix}»",
        "Non-UTF-8 name inside “{prefix}”",
    ),
    (
        "cannot_read",
        "cannot read `{rel}`: {error}",
        "No se pudo leer «{rel}»: {error}",
        "Could not read “{rel}”: {error}",
    ),
    (
        "too_many_entries",
        "package has too many entries",
        "El paquete tiene demasiadas entradas",
        "The package has too many entries",
    ),
    (
        "unexpected_entry",
        "unexpected entry inside the package: `{rel}`",
        "Entrada inesperada dentro del paquete: «{rel}»",
        "Unexpected entry inside the package: “{rel}”",
    ),
    (
        "cannot_hash",
        "cannot hash `{rel}`: {error}",
        "No se pudo calcular el hash de «{rel}»: {error}",
        "Could not hash “{rel}”: {error}",
    ),
    (
        "marker_too_large",
        "`.corepack` marker larger than 4 KiB",
        "El marcador «.corepack» pesa más de 4 KiB",
        "The “.corepack” marker is larger than 4 KiB",
    ),
    (
        "package_mismatch",
        "package does not match its version in the table: {details}",
        "El paquete no coincide con su versión de la tabla: {details}",
        "The package does not match its version in the table: {details}",
    ),
    (
        "package_recheck_failed",
        "package no longer verifies after the run: {why}",
        "El paquete ya no se verifica tras la ejecución: {why}",
        "The package no longer verifies after the run: {why}",
    ),
    (
        "package_list_changed",
        "the package file list changed during the run (a file appeared, vanished or changed)",
        "La lista de archivos del paquete cambió durante la ejecución (un archivo apareció, desapareció o cambió)",
        "The package file list changed during the run (a file appeared, vanished or changed)",
    ),
    (
        "package_json_invalid",
        "package.json is not valid JSON",
        "package.json no es un JSON válido",
        "package.json is not valid JSON",
    ),
    (
        "package_json_no_version",
        "package.json has no valid version",
        "package.json no tiene una versión válida",
        "package.json has no valid version",
    ),
    (
        "package_json_missing",
        "package.json missing",
        "Falta package.json",
        "package.json is missing",
    ),
    (
        "package_version_unknown",
        "package version unknown: {error}",
        "Versión del paquete desconocida: {error}",
        "Unknown package version: {error}",
    ),
    (
        "pip_version_unknown",
        "pip version unknown: {count} pip-*.dist-info folders",
        "Versión de pip desconocida: hay {count} carpetas pip-*.dist-info",
        "Unknown pip version: there are {count} pip-*.dist-info folders",
    ),
    (
        "corepack_not_found",
        "corepack package not found",
        "No se encontró el paquete de corepack",
        "The corepack package was not found",
    ),
    (
        "lkg_not_found",
        "corepack lastKnownGood.json not found",
        "No se encontró lastKnownGood.json de corepack",
        "corepack lastKnownGood.json was not found",
    ),
    (
        "lkg_unreadable",
        "corepack lastKnownGood.json unreadable",
        "No se pudo leer lastKnownGood.json de corepack",
        "corepack lastKnownGood.json could not be read",
    ),
    (
        "lkg_malformed",
        "corepack lastKnownGood.json is malformed",
        "lastKnownGood.json de corepack está mal formado",
        "corepack lastKnownGood.json is malformed",
    ),
    (
        "lkg_too_large",
        "corepack lastKnownGood.json is larger than {max} bytes",
        "lastKnownGood.json de corepack pesa más de {max} bytes",
        "corepack lastKnownGood.json is larger than {max} bytes",
    ),
    (
        "lkg_no_version",
        "corepack lastKnownGood.json has no version for {tool}",
        "lastKnownGood.json de corepack no tiene versión para {tool}",
        "corepack lastKnownGood.json has no version for {tool}",
    ),
    (
        "lkg_invalid_version",
        "corepack lastKnownGood.json has an invalid version",
        "lastKnownGood.json de corepack tiene una versión no válida",
        "corepack lastKnownGood.json has an invalid version",
    ),
    (
        "not_in_corepack_cache",
        "{tool} {version} is not in the corepack cache",
        "{tool} {version} no está en la caché de corepack",
        "{tool} {version} is not in the corepack cache",
    ),
];

/// One reason: a stable `code` and the values the sentence needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasonPart {
    pub code: &'static str,
    pub params: BTreeMap<&'static str, String>,
}

/// Splits a template into its literal pieces and the names of its parameters
/// (`lits.len() == names.len() + 1`).
fn pieces(template: &'static str) -> (Vec<&'static str>, Vec<&'static str>) {
    let mut lits = Vec::new();
    let mut names = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        lits.push(&rest[..open]);
        names.push(&rest[open + 1..open + close]);
        rest = &rest[open + close + 1..];
    }
    lits.push(rest);
    (lits, names)
}

/// The log text of the reason `code` with its parameters. An unknown code gives the code itself.
#[must_use]
pub fn make(code: &str, params: &[(&str, &str)]) -> String {
    let Some((_, raw, _, _)) = REASONS.iter().find(|r| r.0 == code) else {
        return code.to_owned();
    };
    fill(raw, params)
}

fn fill(template: &str, params: &[(&str, &str)]) -> String {
    crate::texts::fill(template, params)
}

/// Matches `seg` against a template; the values of its parameters when it fits.
fn matches(template: &'static str, seg: &str) -> Option<BTreeMap<&'static str, String>> {
    let (lits, names) = pieces(template);
    let mut out = BTreeMap::new();
    if names.is_empty() {
        return (seg == lits[0]).then_some(out);
    }
    let mut rest = seg.strip_prefix(lits[0])?;
    for (i, name) in names.iter().enumerate() {
        let lit = lits[i + 1];
        let value = if i + 1 == names.len() {
            rest.strip_suffix(lit)?
        } else {
            let at = rest.find(lit)?;
            let v = &rest[..at];
            rest = &rest[at + lit.len()..];
            v
        };
        if value.is_empty() {
            return None;
        }
        out.insert(*name, value.to_owned());
    }
    Some(out)
}

fn one(seg: &str) -> Option<ReasonPart> {
    REASONS
        .iter()
        .find_map(|(code, raw, _, _)| matches(raw, seg).map(|params| ReasonPart { code, params }))
}

fn other(seg: &str) -> ReasonPart {
    ReasonPart {
        code: "other",
        params: BTreeMap::from([("text", seg.to_owned())]),
    }
}

/// Splits a joined verdict reason (`a; b`) into structured parts.
#[must_use]
pub fn parse_reason(reason: &str) -> Vec<ReasonPart> {
    let mut out: Vec<ReasonPart> = Vec::new();
    for seg in reason.split("; ") {
        match one(seg) {
            Some(p) => out.push(p),
            None => {
                // A path or message that itself contains `; ` belongs to the previous part.
                if let Some(last) = out.last_mut()
                    && last.code == "folder_writable"
                    && let Some(path) = last.params.get_mut("path")
                {
                    path.push_str("; ");
                    path.push_str(seg);
                } else {
                    out.push(other(seg));
                }
            }
        }
    }
    out
}

/// The reason as one sentence in `language`; the parts are joined with `; `. A part that the
/// table does not know goes in as its raw text.
#[must_use]
pub fn render(parts: &[ReasonPart], language: Language) -> String {
    parts
        .iter()
        .map(|p| {
            if REASONS.iter().any(|r| r.0 == p.code) {
                let params: Vec<(&str, &str)> =
                    p.params.iter().map(|(k, v)| (*k, v.as_str())).collect();
                crate::texts::text(language, &format!("reason.{}", p.code), &params)
            } else {
                p.params.get("text").cloned().unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_folder_and_unknown_version_of_the_real_npm_case() {
        let parts = parse_reason(
            r"folder writable by the current user: C:\nvm4w\nodejs; version 11.16.0 of npm is not in the table",
        );
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].code, "folder_writable");
        assert_eq!(parts[0].params["path"], r"C:\nvm4w\nodejs");
        assert_eq!(parts[1].code, "version_not_in_table");
        assert_eq!(parts[1].params["version"], "11.16.0");
        assert_eq!(parts[1].params["tool"], "npm");
    }

    #[test]
    fn path_with_separator_stays_in_one_part() {
        let parts = parse_reason(r"folder writable by the current user: C:\a; b");
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].params["path"], r"C:\a; b");
    }

    #[test]
    fn signature_and_hash_reasons() {
        assert_eq!(parse_reason("node.exe is not signed")[0].code, "not_signed");
        assert_eq!(
            parse_reason("node.exe is signed by `X`, not an expected publisher, and its hash is not in the table")[0]
                .params["publisher"],
            "X"
        );
        assert_eq!(
            parse_reason("npm: version not in the table (sha256 ab12)")[0].params["sha256"],
            "ab12"
        );
        assert_eq!(
            parse_reason(super::super::REASON_REVOCATION_UNCHECKED)[0].code,
            "revocation_unchecked"
        );
    }

    #[test]
    fn unrecognised_text_is_kept_raw() {
        let parts = parse_reason("something new");
        assert_eq!(parts[0].code, "other");
        assert_eq!(parts[0].params["text"], "something new");
    }

    /// Sample values for the parameters of a row.
    fn sample(code: &str) -> String {
        let (_, raw, _, _) = REASONS.iter().find(|r| r.0 == code).unwrap();
        let (_, names) = pieces(raw);
        let params: Vec<(String, String)> = names
            .iter()
            .map(|n| ((*n).to_owned(), format!("v-{n}")))
            .collect();
        let refs: Vec<(&str, &str)> = params
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        make(code, &refs)
    }

    #[test]
    fn every_reason_the_verifier_builds_is_recognised_with_its_parameters() {
        for (code, raw, _, _) in REASONS {
            let text = sample(code);
            let parts = parse_reason(&text);
            assert_eq!(parts.len(), 1, "{code}: {text}");
            assert_eq!(parts[0].code, *code, "{text}");
            let (_, names) = pieces(raw);
            for n in names {
                assert_eq!(parts[0].params[n], format!("v-{n}"), "{code}");
            }
        }
    }

    #[test]
    fn every_row_is_used_by_the_verifier_and_the_verifier_builds_nothing_else() {
        let sources = [
            include_str!("mod.rs"),
            include_str!("package.rs"),
            include_str!("corepack.rs"),
            include_str!("../command.rs"),
            include_str!("../child_env.rs"),
            include_str!("../pnpm_store.rs"),
        ];
        let mut used = std::collections::BTreeSet::new();
        for src in sources {
            // The join of two verdicts (`a; b`) is the one text built by hand.
            let prod = src
                .split("#[cfg(test)]")
                .next()
                .unwrap()
                .replace(r#"format!("{a}; {b}")"#, "");
            // Without whitespace, so a call that rustfmt split in lines is still found.
            let prod: String = prod.split_whitespace().collect();
            for chunk in prod.split("make(\"").skip(1) {
                used.insert(chunk.split('"').next().unwrap().to_owned());
            }
            for forbidden in [
                "Untrusted(format!",
                "Unknown(format!",
                "Untrusted(\"",
                "Unknown(\"",
                "Invalid(format!",
                "Invalid(\"",
            ] {
                assert!(
                    !prod.contains(forbidden),
                    "a reason built by hand: {forbidden}"
                );
            }
        }
        for code in &used {
            assert!(REASONS.iter().any(|r| r.0 == code), "unknown code {code}");
        }
        for (code, _, _, _) in REASONS {
            assert!(
                used.contains(*code) || *code == "revocation_unchecked",
                "{code} is never built"
            );
        }
        assert_eq!(
            make("revocation_unchecked", &[]),
            super::super::REASON_REVOCATION_UNCHECKED
        );
    }

    #[test]
    fn the_screen_translations_equal_the_table() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/i18n");
        for (file, col) in [("es.json", 2), ("en.json", 3)] {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            let json: serde_json::Value = serde_json::from_str(&text).unwrap();
            let reasons = &json["cleanup"]["preview"]["reasons"];
            for row in REASONS {
                let want = if col == 2 { row.2 } else { row.3 };
                assert_eq!(reasons[row.0].as_str(), Some(want), "{file} {}", row.0);
            }
        }
    }

    #[test]
    fn the_texts_files_equal_the_table_and_have_a_reason_for_every_row() {
        // The other three languages are translated on their own: they only need a text.
        for language in Language::ALL {
            for row in REASONS {
                let key = format!("reason.{}", row.0);
                let got = crate::texts::text(language, &key, &[]);
                match language {
                    Language::Es => assert_eq!(got, row.2, "es {key}"),
                    Language::En => assert_eq!(got, row.3, "en {key}"),
                    Language::Pt | Language::Fr | Language::It => {
                        assert!(!got.is_empty() && got != key, "{} {key}", language.code());
                    }
                }
            }
        }
    }

    #[test]
    fn render_composes_the_npm_case_in_each_language_without_the_other() {
        let parts = parse_reason(
            r"folder writable by the current user: C:
vm4w
odejs; version 11.16.0 of npm is not in the table",
        );
        let es = render(&parts, Language::Es);
        let en = render(&parts, Language::En);
        assert_eq!(
            es,
            r"La carpeta es escribible por tu usuario: C:
vm4w
odejs; La versión 11.16.0 de npm no está en la tabla de versiones conocidas"
        );
        assert!(en.contains("is not in the table of known versions"));
        assert!(!en.contains("carpeta") && !es.contains("is not in the"));
        assert_eq!(
            render(&parse_reason("something new"), Language::Es),
            "something new"
        );
    }
}
