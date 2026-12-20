//! Native confirmations opened by Rust, never by the UI (REQ-034, REQ-050, REQ-076).
//!
//! The protective decisions of the app (second confirmation of a permanent delete, approval of
//! an unknown tool, emptying the Recycle Bin) are taken in a native Windows dialog that the UI
//! code cannot press. [`NativeDialog`] is the seam: the real implementation shows a
//! `TaskDialogIndirect` with «Cancelar» as the default button; the tests use a double that
//! answers a script. What counts as a yes lives here, not in the dialog: a permanent delete needs
//! the check box **and** the primary button.

use std::io;
use std::path::PathBuf;

use spacewise_cleaner::language::Language;
use spacewise_cleaner::verify::reason::{parse_reason, render};

use crate::ipc::validate::format_bytes;

/// What a dialog shows. Owned text, so a double can record it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogSpec {
    pub title: String,
    pub instruction: String,
    pub content: String,
    /// Collapsible details, when there are any.
    pub details: Option<String>,
    /// Text of the check box, when the dialog asks for one.
    pub checkbox: Option<String>,
    pub primary: String,
    /// «Cancelar»: always the default button.
    pub cancel: String,
}

/// What the user did in a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogAnswer {
    /// The primary button was pressed.
    pub primary: bool,
    /// The check box was ticked.
    pub checked: bool,
}

impl DialogAnswer {
    /// «Cancelar» (or Esc, or the window's close button).
    pub const CANCELLED: Self = Self {
        primary: false,
        checked: false,
    };
}

/// A modal native dialog. A dialog that cannot be shown answers [`DialogAnswer::CANCELLED`].
pub trait NativeDialog: Send + Sync {
    fn show(&self, spec: &DialogSpec) -> DialogAnswer;
}

/// The native «Guardar como» dialog (REQ-034).
pub trait SaveDialog: Send + Sync {
    /// The path the user picked, or `None` when they cancelled.
    ///
    /// # Errors
    /// The dialog could not be shown.
    fn choose(&self, suggested_name: &str) -> io::Result<Option<PathBuf>>;

    /// The native folder picker (REQ-020): the folder the user picked, or `None` when they
    /// cancelled. Doubles that do not care answer «cancelled».
    ///
    /// # Errors
    /// The dialog could not be shown.
    fn choose_folder(&self, _title: &str) -> io::Result<Option<PathBuf>> {
        Ok(None)
    }
}

/// The real dialogs.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDialogs;

impl NativeDialog for SystemDialogs {
    fn show(&self, spec: &DialogSpec) -> DialogAnswer {
        use crate::ffi::dialogs::{TaskDialogSpec, task_dialog};
        let shown = task_dialog(&TaskDialogSpec {
            title: &spec.title,
            instruction: &spec.instruction,
            content: &spec.content,
            details: spec.details.as_deref(),
            checkbox: spec.checkbox.as_deref(),
            primary: &spec.primary,
            cancel: &spec.cancel,
        });
        match shown {
            Ok(result) => DialogAnswer {
                primary: result.primary,
                checked: result.checked,
            },
            Err(error) => {
                // Fail closed: a dialog that cannot open is «Cancelar».
                tracing::warn!(%error, "no se pudo abrir el diálogo nativo");
                DialogAnswer::CANCELLED
            }
        }
    }
}

impl SaveDialog for SystemDialogs {
    fn choose(&self, suggested_name: &str) -> io::Result<Option<PathBuf>> {
        crate::ffi::dialogs::save_file_dialog(suggested_name)
    }

    fn choose_folder(&self, title: &str) -> io::Result<Option<PathBuf>> {
        crate::ffi::dialogs::pick_folder_dialog(title)
    }
}

/// Code points neutralized in untrusted text, the same ranges as `untrustedText` in
/// `src/lib/untrusted-text.ts` plus the soft hyphen, the zero width (non) joiners and the tag
/// characters: controls, bidi marks and invisible format characters that reorder or hide text.
const NEUTRALIZED: &[std::ops::RangeInclusive<u32>] = &[
    0x0000..=0x001F,
    0x007F..=0x009F,
    0x00AD..=0x00AD,
    0x061C..=0x061C,
    0x180E..=0x180E,
    0x200B..=0x200D,
    0x200E..=0x200F,
    0x2028..=0x2029,
    0x202A..=0x202E,
    0x2060..=0x2069,
    0xFEFF..=0xFEFF,
    0xE0000..=0xE007F,
];

/// Visible mark around the code point of a neutralized character, as in the UI.
const MARK_OPEN: u32 = 0x27E8;
const MARK_CLOSE: u32 = 0x27E9;

fn is_neutralized(code: u32) -> bool {
    NEUTRALIZED.iter().any(|range| range.contains(&code))
}

fn neutralize(value: &str, keep_line_breaks: bool) -> String {
    let open = char::from_u32(MARK_OPEN).unwrap_or('<');
    let close = char::from_u32(MARK_CLOSE).unwrap_or('>');
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        let code = u32::from(ch);
        if keep_line_breaks && matches!(ch, '\n' | '\r' | '\t') {
            out.push(ch);
        } else if is_neutralized(code) {
            out.push(open);
            out.push_str(&format!("U+{code:04X}"));
            out.push(close);
        } else {
            out.push(ch);
        }
    }
    out
}

/// Text that comes from disk or from the network (paths, reasons, versions) and goes into a
/// native dialog: every control, bidi or invisible character becomes a visible `U+XXXX` mark, so
/// a name cannot reorder or hide what the user reads before approving (REQ-056).
#[must_use]
pub fn untrusted_text(value: &str) -> String {
    neutralize(value, false)
}

/// Like [`untrusted_text`] for multi-line text (release notes): keeps line breaks and tabs.
#[must_use]
pub fn untrusted_multiline(value: &str) -> String {
    neutralize(value, true)
}

const TITLE: &str = "Spacewise";

/// Spanish or English text, by the language of the app.
fn tr(language: Language, es: &str, en: &str) -> String {
    match language {
        Language::Es => es,
        Language::En => en,
    }
    .to_owned()
}

fn cancel(language: Language) -> String {
    tr(language, "Cancelar", "Cancel")
}

/// The second confirmation of a permanent delete (REQ-050): number of items and size come from
/// the stored plan. Only a ticked box and the primary button count.
/// `n` with its noun in the form that agrees with it: "1 elemento", "12 elementos".
fn counted<T>(n: T, one: &str, many: &str) -> String
where
    T: PartialEq + From<u8> + std::fmt::Display,
{
    let noun = if n == T::from(1) { one } else { many };
    format!("{n} {noun}")
}

#[must_use]
pub fn confirm_permanent_delete(
    dialog: &dyn NativeDialog,
    language: Language,
    items: u64,
    bytes: u64,
) -> bool {
    let size = format_bytes(bytes);
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(language, "Borrado definitivo", "Permanent delete"),
        content: tr(
            language,
            &format!(
                "Lo elegido se borrará para siempre: {}, {size}. No pasará por la Papelera y no se podrá recuperar.",
                counted(items, "elemento", "elementos")
            ),
            &format!(
                "What you chose will be deleted forever: {}, {size}. It will not go through the Recycle Bin and cannot be recovered.",
                counted(items, "item", "items")
            ),
        ),
        details: None,
        checkbox: Some(tr(
            language,
            "Entiendo que no se puede deshacer",
            "I understand this cannot be undone",
        )),
        primary: tr(language, "Borrar definitivamente", "Delete permanently"),
        cancel: cancel(language),
    });
    answer.primary && answer.checked
}

/// Saving a scheduled task that cleans: from then on it deletes on its own, with nobody in front
/// of the screen, so the yes is asked here, where the page cannot press it. `rules` is how many
/// rules the task runs; `items` and `bytes` are what the preview of today would clean.
#[must_use]
pub fn confirm_scheduled_cleanup(
    dialog: &dyn NativeDialog,
    language: Language,
    drive: &str,
    rules: usize,
    items: usize,
    bytes: u64,
) -> bool {
    let size = format_bytes(bytes);
    let drive = untrusted_text(drive);
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            "Limpieza programada",
            "Scheduled cleanup",
        ),
        content: tr(
            language,
            &format!(
                "Esta tarea limpiará {drive} sin preguntar cada vez que se ejecute, con {}. Hoy limpiaría {}, {size}.",
                counted(rules, "regla", "reglas"),
                counted(items, "elemento", "elementos")
            ),
            &format!(
                "This task will clean {drive} without asking every time it runs, with {}. Today it would clean {}, {size}.",
                counted(rules, "rule", "rules"),
                counted(items, "item", "items")
            ),
        ),
        details: None,
        checkbox: None,
        primary: tr(language, "Programar la limpieza", "Schedule the cleanup"),
        cancel: cancel(language),
    });
    answer.primary
}

/// Cleaning on a removable drive (REQ-098): the drive is named by letter and label, and the
/// figures come from the stored plan. Only the primary button counts.
#[must_use]
pub fn confirm_removable_cleanup(
    dialog: &dyn NativeDialog,
    language: Language,
    letter: char,
    label: &str,
    items: u64,
    bytes: u64,
) -> bool {
    let size = format_bytes(bytes);
    let drive = drive_name(letter, label);
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            &format!("Limpiar en el disco extraíble {drive}"),
            &format!("Clean up on the removable drive {drive}"),
        ),
        content: tr(
            language,
            &format!(
                "Lo elegido irá a la Papelera de {drive}: {}, {size}. Si el disco se desconecta o se cambia por otro antes de terminar, no se tocará nada más.",
                counted(items, "elemento", "elementos")
            ),
            &format!(
                "What you chose will go to the Recycle Bin of {drive}: {}, {size}. If the drive is unplugged or swapped for another before the end, nothing else is touched.",
                counted(items, "item", "items")
            ),
        ),
        details: None,
        checkbox: None,
        primary: tr(
            language,
            &format!("Limpiar en {letter}:"),
            &format!("Clean up on {letter}:"),
        ),
        cancel: cancel(language),
    });
    answer.primary
}

/// «Liberar espacio» in a cloud folder (REQ-088): the files stay in the cloud and the sync
/// client removes the local copy. Figures and provider come from the stored candidates.
#[must_use]
pub fn confirm_free_up(
    dialog: &dyn NativeDialog,
    language: Language,
    provider: &str,
    files: u64,
    bytes: u64,
) -> bool {
    let size = format_bytes(bytes);
    let provider = untrusted_text(provider);
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            "Liberar espacio (se queda en la nube)",
            "Free up space (stays in the cloud)",
        ),
        content: tr(
            language,
            &format!(
                "{provider} quitará la copia local de {}, {size}. Lo liberado sigue en la nube y se descarga otra vez al abrirlo. No se borra nada.",
                counted(files, "archivo", "archivos")
            ),
            &format!(
                "{provider} will remove the local copy of {}, {size}. What is freed stays in the cloud and downloads again when opened. Nothing is deleted.",
                counted(files, "file", "files")
            ),
        ),
        details: None,
        checkbox: None,
        primary: tr(language, "Liberar espacio", "Free up space"),
        cancel: cancel(language),
    });
    answer.primary
}

/// Approval of a tool in «versión desconocida» (REQ-076): path, SHA-256 and reason come from the
/// stored plan. The reason is composed in the language of the app from its codes; a text the
/// verifier does not know shows raw. Everything goes through [`untrusted_text`].
#[must_use]
pub fn confirm_unknown_tool(
    dialog: &dyn NativeDialog,
    language: Language,
    exe: &str,
    sha256: &str,
    reason: &str,
) -> bool {
    let reason = render(&parse_reason(reason), language);
    let (exe, sha256, reason) = (
        untrusted_text(exe),
        untrusted_text(sha256),
        untrusted_text(&reason),
    );
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            "Herramienta de versión desconocida",
            "Tool of unknown version",
        ),
        content: tr(
            language,
            &format!(
                "Spacewise no pudo verificar esta herramienta: {reason}.

Ruta: {exe}
SHA-256: {sha256}

La aprobación vale solo para este SHA-256."
            ),
            &format!(
                "Spacewise could not verify this tool: {reason}.

Path: {exe}
SHA-256: {sha256}

The approval is only valid for this SHA-256."
            ),
        ),
        details: None,
        checkbox: None,
        primary: tr(language, "Aprobar esta herramienta", "Approve this tool"),
        cancel: cancel(language),
    });
    answer.primary
}

/// One rule of the confirmation of [`confirm_elevated`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevatedItem {
    pub name_es: String,
    pub name_en: String,
    /// What is lost, in Spanish and English, when the rule is a dangerous one.
    pub warning: Option<(String, String)>,
    /// Size the scan found.
    pub bytes: u64,
}

/// Running rules with admin (REQ-093): nothing goes to the Recycle Bin. A dangerous rule, done
/// with its official tool, also needs the box ticked.
#[must_use]
pub fn confirm_elevated(
    dialog: &dyn NativeDialog,
    language: Language,
    items: &[ElevatedItem],
) -> bool {
    let list = items
        .iter()
        .map(|i| {
            let name = tr(language, &i.name_es, &i.name_en);
            tr(
                language,
                &format!("• {name} (hasta {})", format_bytes(i.bytes)),
                &format!("• {name} (up to {})", format_bytes(i.bytes)),
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let warnings: Vec<String> = items
        .iter()
        .filter_map(|i| i.warning.as_ref().map(|w| (i, w)))
        .map(|(i, (es, en))| {
            tr(
                language,
                &format!("{}: {es}", i.name_es),
                &format!("{}: {en}", i.name_en),
            )
        })
        .collect();
    let mut content = tr(
        language,
        &format!(
            "Se hará con permisos de administrador y no pasa por la Papelera: no se podrá \
             deshacer.\n\n{list}"
        ),
        &format!(
            "This runs with administrator permissions and skips the Recycle Bin: it cannot be \
             undone.\n\n{list}"
        ),
    );
    for warning in &warnings {
        content.push_str("\n\n");
        content.push_str(warning);
    }
    let needs_box = !warnings.is_empty();
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            "Limpiar con permisos de administrador",
            "Clean with administrator permissions",
        ),
        content,
        details: None,
        checkbox: needs_box.then(|| {
            tr(
                language,
                "Entiendo lo que se pierde y quiero continuar",
                "I understand what is lost and want to continue",
            )
        }),
        primary: tr(language, "Continuar", "Continue"),
        cancel: cancel(language),
    });
    answer.primary && (answer.checked || !needs_box)
}

/// `D: (Datos)`, or only `D:` when the drive has no label.
fn drive_name(letter: char, label: &str) -> String {
    let label = untrusted_text(label.trim());
    if label.is_empty() {
        format!("{letter}:")
    } else {
        format!("{letter}: ({label})")
    }
}

/// Emptying the Recycle Bin of a drive has its own confirmation, which names it (REQ-029;
/// REQ-012 of 0.4).
#[must_use]
pub fn confirm_empty_bin(
    dialog: &dyn NativeDialog,
    language: Language,
    letter: char,
    label: &str,
    items: u64,
    bytes: u64,
) -> bool {
    let drive = drive_name(letter, label);
    let size = format_bytes(bytes);
    let what = format!("{}, {size}", counted(items, "elemento", "elementos"));
    let what_en = format!("{}, {size}", counted(items, "item", "items"));
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            &format!("Vaciar la Papelera de {drive}"),
            &format!("Empty the Recycle Bin of {drive}"),
        ),
        content: tr(
            language,
            &format!(
                "Se borrará para siempre lo que hay en la Papelera de {drive}: {what}. No se podrá recuperar. Las Papeleras de otros discos no se tocan."
            ),
            &format!(
                "What is in the Recycle Bin of {drive} will be deleted forever: {what_en}. It cannot be recovered. The bins of other drives are not touched."
            ),
        ),
        details: None,
        checkbox: None,
        primary: tr(
            language,
            &format!("Vaciar la de {letter}:"),
            &format!("Empty the one on {letter}:"),
        ),
        cancel: cancel(language),
    });
    answer.primary
}

/// Turning expert mode on (REQ-090): what it unlocks and what it never does. Only a ticked box
/// and the primary button count.
#[must_use]
pub fn confirm_expert_mode(dialog: &dyn NativeDialog, language: Language) -> bool {
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(language, "Activar el modo experto", "Turn on expert mode"),
        content: tr(
            language,
            "Con el modo experto, el Explorador ofrece «Enviar a la Papelera» sobre tus datos personales protegidos: Documentos, Escritorio, Imágenes, Vídeos, Música, Descargas, steamapps\\common y carpetas .git.

Nunca desbloquea Windows, los programas, las credenciales y claves, las sesiones de navegadores, las apps de la Store ni las carpetas de nube. Todo va a la Papelera, nunca se borra para siempre, y cada orden pide otra confirmación.

El modo experto se apaga al cerrar la app.",
            "With expert mode, the Explorer offers «Send to Recycle Bin» on your protected personal data: Documents, Desktop, Pictures, Videos, Music, Downloads, steamapps\\common and .git folders.

It never unlocks Windows, programs, credentials and keys, browser sessions, Store apps or cloud folders. Everything goes to the Recycle Bin, nothing is deleted forever, and every order asks again.

Expert mode turns off when the app closes.",
        ),
        details: None,
        checkbox: Some(tr(
            language,
            "Entiendo que podré enviar mis datos personales a la Papelera",
            "I understand I will be able to send my personal data to the Recycle Bin",
        )),
        primary: tr(language, "Activar el modo experto", "Turn on expert mode"),
        cancel: cancel(language),
    });
    answer.primary && answer.checked
}

/// Paths shown in the body of a dialog; the rest go to the details only.
const LISTED_PATHS: usize = 10;

/// The first [`LISTED_PATHS`] paths, one per line, plus «and N more»; and all of them for the
/// details. Every path goes through [`untrusted_text`].
fn path_list(language: Language, paths: &[String]) -> (String, String) {
    let all: Vec<String> = paths.iter().map(|p| untrusted_text(p)).collect();
    let mut shown = all
        .iter()
        .take(LISTED_PATHS)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    if all.len() > LISTED_PATHS {
        let more = all.len() - LISTED_PATHS;
        shown.push('\n');
        shown.push_str(&tr(
            language,
            &format!("… y {more} más"),
            &format!("… and {more} more"),
        ));
    }
    (shown, all.join("\n"))
}

/// An expert-mode order (REQ-091): every path, from the live tree, and the total. The items go
/// to the Recycle Bin. Only the primary button counts.
#[must_use]
pub fn confirm_expert_recycle(
    dialog: &dyn NativeDialog,
    language: Language,
    paths: &[String],
    bytes: u64,
) -> bool {
    let (shown, all) = path_list(language, paths);
    let (count, size) = (paths.len(), format_bytes(bytes));
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            "Enviar a la Papelera (modo experto)",
            "Send to Recycle Bin (expert mode)",
        ),
        content: tr(
            language,
            &format!(
                "Lo elegido irá a la Papelera: {}, {size}. Son datos personales protegidos:\n\n{shown}",
                counted(count, "elemento", "elementos")
            ),
            &format!(
                "What you chose will go to the Recycle Bin: {}, {size}. It is protected personal data:\n\n{shown}",
                counted(count, "item", "items")
            ),
        ),
        details: Some(all),
        checkbox: None,
        primary: tr(language, "Enviar a la Papelera", "Send to Recycle Bin"),
        cancel: cancel(language),
    });
    answer.primary
}

/// Copies of duplicate groups (REQ-096): every path, the total and how many copies stay. The
/// copies go to the Recycle Bin. Only the primary button counts.
#[must_use]
pub fn confirm_duplicates_recycle(
    dialog: &dyn NativeDialog,
    language: Language,
    paths: &[String],
    bytes: u64,
    groups: usize,
) -> bool {
    let (shown, all) = path_list(language, paths);
    let (count, size) = (paths.len(), format_bytes(bytes));
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            "Enviar copias duplicadas a la Papelera",
            "Send duplicate copies to the Recycle Bin",
        ),
        content: tr(
            language,
            &format!(
                "A la Papelera: {}, {size}, de {}. En cada grupo queda al menos una copia.\n\n{shown}",
                counted(count, "copia", "copias"),
                counted(groups, "grupo", "grupos")
            ),
            &format!(
                "To the Recycle Bin: {}, {size}, from {}. At least one copy of each group stays.\n\n{shown}",
                counted(count, "copy", "copies"),
                counted(groups, "group", "groups")
            ),
        ),
        details: Some(all),
        checkbox: None,
        primary: tr(language, "Enviar a la Papelera", "Send to Recycle Bin"),
        cancel: cancel(language),
    });
    answer.primary
}

/// Release notes as plain text for the native dialog: the `#` of the headings, the `**` of
/// bold text and the `- ` of the bullets go away, bullets become `•` and a bullet or paragraph
/// wrapped over several lines in CHANGELOG.md is joined into one. Nothing else is interpreted.
#[must_use]
pub fn plain_release_notes(notes: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    // Whether the last line is a bullet or paragraph that a wrapped line continues.
    let mut open = false;
    for raw in notes.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            open = false;
            if lines.last().is_some_and(|l| !l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        let text = trimmed.replace("**", "");
        if let Some(rest) = trimmed.strip_prefix('#') {
            lines.push(rest.trim_start_matches('#').trim().replace("**", ""));
            open = false;
        } else if let Some(rest) = ["- ", "* ", "+ "]
            .iter()
            .find_map(|bullet| trimmed.strip_prefix(bullet))
        {
            lines.push(format!("\u{2022} {}", rest.trim().replace("**", "")));
            open = true;
        } else if open {
            if let Some(last) = lines.last_mut() {
                last.push(' ');
                last.push_str(&text);
            }
        } else {
            lines.push(text);
            open = true;
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

/// Asks before an update is downloaded and installed (REQ-052). The version and the notes come
/// from the checked offer, never from the UI: the app's own dialog is hidden while this one is
/// open, so this is the only prompt on screen. Only the primary button counts.
#[must_use]
pub fn confirm_update(
    dialog: &dyn NativeDialog,
    language: Language,
    version: &str,
    notes: &str,
) -> bool {
    let notes: String = plain_release_notes(&notes.chars().take(2000).collect::<String>());
    let notes = untrusted_multiline(&notes);
    let version = untrusted_text(version);
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: tr(
            language,
            &format!("¿Instalar Spacewise {version}?"),
            &format!("Install Spacewise {version}?"),
        ),
        content: tr(
            language,
            "Se descargará de GitHub, se comprobará su firma y se instalará. Spacewise se cerrará durante la instalación.",
            "It will be downloaded from GitHub, its signature will be checked and it will be installed. Spacewise will close during the installation.",
        ),
        details: (!notes.trim().is_empty()).then_some(notes),
        checkbox: None,
        primary: tr(language, "Descargar e instalar", "Download and install"),
        cancel: cancel(language),
    });
    answer.primary
}

/// Doubles for the tests: no real dialog is ever opened.
#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
pub mod testing {
    use super::*;
    use std::sync::Mutex;

    /// Says yes to everything, with the box ticked: for tests that are about something else.
    pub struct Agree;

    impl NativeDialog for Agree {
        fn show(&self, _spec: &DialogSpec) -> DialogAnswer {
            DialogAnswer {
                primary: true,
                checked: true,
            }
        }
    }

    /// Answers a script (then «Cancelar») and records what it was asked.
    pub struct ScriptedDialog {
        answers: Mutex<Vec<DialogAnswer>>,
        pub shown: Mutex<Vec<DialogSpec>>,
    }

    impl ScriptedDialog {
        pub fn new(answers: Vec<DialogAnswer>) -> Self {
            Self {
                answers: Mutex::new(answers),
                shown: Mutex::new(Vec::new()),
            }
        }

        /// How many dialogs were shown.
        pub fn count(&self) -> usize {
            self.shown.lock().unwrap().len()
        }
    }

    impl NativeDialog for ScriptedDialog {
        fn show(&self, spec: &DialogSpec) -> DialogAnswer {
            self.shown.lock().unwrap().push(spec.clone());
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() {
                DialogAnswer::CANCELLED
            } else {
                answers.remove(0)
            }
        }
    }

    /// A save dialog that returns a fixed path, or `None` (the user cancelled).
    pub struct ScriptedSave {
        pub target: Mutex<Option<PathBuf>>,
        pub calls: Mutex<u32>,
    }

    impl ScriptedSave {
        pub fn new(target: Option<PathBuf>) -> Self {
            Self {
                target: Mutex::new(target),
                calls: Mutex::new(0),
            }
        }
    }

    impl SaveDialog for ScriptedSave {
        fn choose(&self, _suggested_name: &str) -> io::Result<Option<PathBuf>> {
            *self.calls.lock().unwrap() += 1;
            Ok(self.target.lock().unwrap().clone())
        }
    }

    pub const YES: DialogAnswer = DialogAnswer {
        primary: true,
        checked: true,
    };
    /// The primary button without ticking the box.
    pub const BUTTON_ONLY: DialogAnswer = DialogAnswer {
        primary: true,
        checked: false,
    };
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::testing::{BUTTON_ONLY, ScriptedDialog, YES};
    use super::*;

    // REQ-050: the box alone, the button alone or «Cancelar» are all a no.
    #[test]
    fn a_permanent_delete_needs_the_box_and_the_button() {
        let cases = [
            (YES, true),
            (BUTTON_ONLY, false),
            (
                DialogAnswer {
                    primary: false,
                    checked: true,
                },
                false,
            ),
            (DialogAnswer::CANCELLED, false),
        ];
        for (answer, expected) in cases {
            let dialog = ScriptedDialog::new(vec![answer]);
            assert_eq!(
                confirm_permanent_delete(&dialog, Language::Es, 2, 4096),
                expected
            );
            let shown = dialog.shown.lock().unwrap();
            assert_eq!(shown[0].cancel, "Cancelar");
            assert!(shown[0].checkbox.is_some());
            assert!(shown[0].content.contains('2'));
        }
    }

    // REQ-076: the dialog shows path, hash and reason, and only the button approves.
    #[test]
    fn the_tool_dialog_shows_path_hash_and_reason() {
        let dialog = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_unknown_tool(
            &dialog,
            Language::Es,
            r"C:\t\uv.exe",
            "ab12",
            "versión fuera de la tabla"
        ));
        let shown = dialog.shown.lock().unwrap();
        for part in [r"C:\t\uv.exe", "ab12", "versión fuera de la tabla"] {
            assert!(shown[0].content.contains(part), "{part}");
        }
        // Every line starts at the margin: no source indentation leaks into the dialog.
        assert!(shown[0].content.contains("\nSHA-256: ab12\n"));
        assert!(shown[0].content.lines().all(|l| !l.starts_with(' ')));
        assert!(!confirm_unknown_tool(
            &ScriptedDialog::new(vec![]),
            Language::En,
            "x",
            "y",
            "z"
        ));
    }

    // REQ-098: the removable drive is named, and only the button counts.
    #[test]
    fn the_removable_dialog_names_the_drive() {
        let dialog = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_removable_cleanup(
            &dialog,
            Language::Es,
            'E',
            "USB",
            3,
            2048
        ));
        let shown = dialog.shown.lock().unwrap();
        assert!(shown[0].instruction.contains("E: (USB)"), "{shown:?}");
        let no = ScriptedDialog::new(vec![DialogAnswer::CANCELLED]);
        assert!(!confirm_removable_cleanup(&no, Language::En, 'E', "", 1, 1));
    }

    // REQ-088: freeing up has its own confirmation.
    #[test]
    fn freeing_up_is_a_yes_only_with_the_button() {
        let yes = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_free_up(&yes, Language::En, "OneDrive", 2, 4096));
        let no = ScriptedDialog::new(vec![DialogAnswer::CANCELLED]);
        assert!(!confirm_free_up(&no, Language::Es, "OneDrive", 2, 4096));
    }

    // REQ-029: the bin has its own confirmation.
    #[test]
    fn emptying_the_bin_is_a_yes_only_with_the_button() {
        let yes = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_empty_bin(&yes, Language::En, 'D', "Datos", 3, 2048));
        let shown = yes.shown.lock().unwrap();
        assert!(shown[0].instruction.contains("D: (Datos)"), "{shown:?}");
        assert!(shown[0].content.contains("D: (Datos)"), "{shown:?}");
        assert!(!confirm_empty_bin(
            &ScriptedDialog::new(vec![]),
            Language::Es,
            'D',
            "",
            0,
            0
        ));
    }

    // H2: bidi, controls and invisible characters in untrusted text become a visible mark.
    #[test]
    fn untrusted_text_replaces_bidi_and_invisible_characters_with_a_mark() {
        let cp = |c: u32| char::from_u32(c).unwrap();
        let input = format!(
            "a{}b{}c{}d{}e{}",
            cp(0x202E),
            cp(0xAD),
            cp(0x200C),
            cp(0xE0041),
            cp(0x07)
        );
        let out = untrusted_text(&input);
        for bad in [0x202E_u32, 0xAD, 0x200C, 0xE0041, 0x07] {
            assert!(!out.contains(cp(bad)), "{bad:X}");
        }
        for mark in ["U+202E", "U+00AD", "U+200C", "U+E0041", "U+0007"] {
            assert!(out.contains(mark), "{mark}");
        }
        assert_eq!(untrusted_text("C:/data/x.exe"), "C:/data/x.exe");
        assert_eq!(untrusted_multiline("a\nb\tc"), "a\nb\tc");
        assert_eq!(
            untrusted_text("a\nb"),
            format!("a{}U+000A{}b", cp(0x27E8), cp(0x27E9))
        );
    }

    // H2: the tool and update dialogs never show the raw bidi character.
    #[test]
    fn the_native_dialogs_neutralize_untrusted_text() {
        let rlo = char::from_u32(0x202E).unwrap();
        let dialog = ScriptedDialog::new(vec![BUTTON_ONLY, BUTTON_ONLY]);
        assert!(confirm_unknown_tool(
            &dialog,
            Language::Es,
            &format!("C:/t/uv{rlo}exe.txt"),
            "ab12",
            &format!("raz{rlo}on"),
        ));
        assert!(confirm_update(
            &dialog,
            Language::Es,
            &format!("1.0{rlo}"),
            &format!("- notas{rlo}\n- linea 2")
        ));
        let shown = dialog.shown.lock().unwrap();
        for spec in shown.iter() {
            let all = format!(
                "{}{}{}",
                spec.instruction,
                spec.content,
                spec.details.clone().unwrap_or_default()
            );
            assert!(!all.contains(rlo));
            assert!(all.contains("U+202E"));
        }
        // Line breaks between list items stay real line breaks, not neutralized marks.
        assert!(
            shown[1]
                .details
                .as_deref()
                .unwrap()
                .contains("\n\u{2022} linea 2")
        );
    }

    // No dialog text carries the indentation of the source: words are separated by one space.
    #[test]
    fn dialog_texts_have_no_runs_of_spaces() {
        let dialog = ScriptedDialog::new(vec![YES, BUTTON_ONLY, BUTTON_ONLY]);
        for language in [Language::Es, Language::En] {
            let _ = confirm_permanent_delete(&dialog, language, 1, 10);
            let _ = confirm_empty_bin(&dialog, language, 'D', "", 0, 0);
            let _ = confirm_update(&dialog, language, "1.0.0", "notes");
        }
        for spec in dialog.shown.lock().unwrap().iter() {
            for text in [&spec.instruction, &spec.content] {
                assert!(!text.contains("  "), "{text:?}");
            }
        }
    }

    // The notes of CHANGELOG.md read as text in the native dialog: no Markdown marks and the
    // wrapped lines of a bullet joined.
    #[test]
    fn release_notes_become_plain_text() {
        let notes = "### Added\n\n- **Last scan on start:** each drive remembers,\n  with the date.\n- **Daily totals:** grouped by day.\n";
        assert_eq!(
            plain_release_notes(notes),
            "Added\n\n\u{2022} Last scan on start: each drive remembers, with the date.\n\u{2022} Daily totals: grouped by day."
        );
        assert_eq!(plain_release_notes("Una línea\nsigue"), "Una línea sigue");
        assert_eq!(plain_release_notes(""), "");
        let dialog = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_update(&dialog, Language::En, "0.2.1", notes));
        let spec = dialog.shown.lock().unwrap()[0].clone();
        assert_eq!(spec.instruction, "Install Spacewise 0.2.1?");
        let details = spec.details.unwrap();
        assert!(!details.contains("U+000A") && !details.contains("**") && !details.contains('#'));
    }

    // The reason of the npm case (unknown version) is composed in the language of the app: no
    // English in the Spanish dialog and no Spanish in the English one.
    #[test]
    fn the_tool_dialog_composes_the_reason_in_the_language_of_the_app() {
        let reason = r"folder writable by the current user: C:\nvm4w\nodejs; version 11.16.0 of npm is not in the table";
        let cases: [(Language, &str, &[&str]); 2] = [
            (
                Language::Es,
                "La versión 11.16.0 de npm no está en la tabla de versiones conocidas",
                &[
                    "is not in the table",
                    "writable by",
                    "Path:",
                    "could not",
                    "Approve",
                ],
            ),
            (
                Language::En,
                "Version 11.16.0 of npm is not in the table of known versions",
                &[
                    "Ruta:",
                    "escribible",
                    "Spacewise no",
                    "aprobación",
                    "Cancelar",
                ],
            ),
        ];
        for (language, wanted, banned) in cases {
            let dialog = ScriptedDialog::new(vec![BUTTON_ONLY]);
            assert!(confirm_unknown_tool(
                &dialog,
                language,
                r"C:\nvm4w\nodejs\npm.cmd",
                "ab12",
                reason
            ));
            let spec = dialog.shown.lock().unwrap()[0].clone();
            let all = format!(
                "{}\n{}\n{}\n{}",
                spec.instruction, spec.content, spec.primary, spec.cancel
            );
            assert!(all.contains(wanted), "{all}");
            for b in banned {
                assert!(!all.contains(b), "{b} in {all}");
            }
        }
    }

    // A reason the verifier does not know is shown raw, still neutralized.
    #[test]
    fn an_unknown_reason_is_shown_raw_and_neutralized() {
        let rlo = char::from_u32(0x202E).unwrap();
        let dialog = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_unknown_tool(
            &dialog,
            Language::En,
            "x",
            "y",
            &format!("something new{rlo}")
        ));
        let content = dialog.shown.lock().unwrap()[0].content.clone();
        assert!(content.contains("something new") && !content.contains(rlo));
    }

    #[test]
    fn the_other_dialogs_follow_the_language_too() {
        let dialog = ScriptedDialog::new(vec![YES, BUTTON_ONLY, BUTTON_ONLY]);
        assert!(confirm_permanent_delete(&dialog, Language::En, 1, 10));
        assert!(confirm_empty_bin(&dialog, Language::En, 'D', "", 0, 0));
        assert!(confirm_update(&dialog, Language::En, "1.0.0", ""));
        for spec in dialog.shown.lock().unwrap().iter() {
            let all = format!(
                "{} {} {} {} {}",
                spec.instruction,
                spec.content,
                spec.primary,
                spec.cancel,
                spec.checkbox.clone().unwrap_or_default()
            );
            for b in [
                "Borrad",
                "Papelera",
                "versión",
                "Cancelar",
                "Entiendo",
                "Descargar",
            ] {
                assert!(!all.contains(b), "{b} in {all}");
            }
            assert_eq!(spec.cancel, "Cancel");
        }
    }

    // REQ-090: turning expert mode on needs the box and the button; it says what never unlocks.
    #[test]
    fn expert_mode_needs_the_box_and_the_button() {
        for (answer, expected) in [
            (YES, true),
            (BUTTON_ONLY, false),
            (DialogAnswer::CANCELLED, false),
        ] {
            let dialog = ScriptedDialog::new(vec![answer]);
            assert_eq!(confirm_expert_mode(&dialog, Language::Es), expected);
            let shown = dialog.shown.lock().unwrap();
            assert!(shown[0].checkbox.is_some());
            assert!(shown[0].content.contains("Nunca desbloquea"));
            assert!(shown[0].content.contains("se apaga al cerrar"));
        }
    }

    // REQ-091, REQ-096: the body lists the first paths and the total, the details all of them,
    // every path neutralized.
    #[test]
    fn manual_orders_list_their_paths_and_total() {
        let rlo = char::from_u32(0x202E).unwrap();
        let mut paths: Vec<String> = (0..12).map(|i| format!(r"D:\Descargas\f{i}")).collect();
        paths[0].push(rlo);
        let dialog = ScriptedDialog::new(vec![BUTTON_ONLY, BUTTON_ONLY]);
        assert!(confirm_expert_recycle(&dialog, Language::Es, &paths, 4096));
        assert!(confirm_duplicates_recycle(
            &dialog,
            Language::En,
            &paths[..2],
            2048,
            1
        ));
        let shown = dialog.shown.lock().unwrap();
        let expert = &shown[0];
        assert!(expert.content.contains("12 elementos"));
        assert!(expert.content.contains(r"D:\Descargas\f9"));
        assert!(!expert.content.contains(r"D:\Descargas\f10"));
        assert!(expert.content.contains("y 2 más"));
        let details = expert.details.clone().unwrap();
        assert!(details.contains(r"D:\Descargas\f11"));
        assert!(!expert.content.contains(rlo) && !details.contains(rlo));
        assert!(shown[1].content.contains("2 copies"));
        assert!(shown[1].content.contains("from 1 group."));
        assert!(!shown[1].content.contains("more"));
        assert!(!confirm_expert_recycle(
            &ScriptedDialog::new(vec![]),
            Language::En,
            &paths,
            1
        ));
    }
}
