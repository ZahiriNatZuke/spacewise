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
const CANCEL: &str = "Cancelar";

/// The second confirmation of a permanent delete (REQ-050): number of items and size come from
/// the stored plan. Only a ticked box and the primary button count.
#[must_use]
pub fn confirm_permanent_delete(dialog: &dyn NativeDialog, items: u64, bytes: u64) -> bool {
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: "Borrado definitivo".to_owned(),
        content: format!(
            "Se borrarán para siempre {items} elemento(s), {}. No pasarán por la Papelera y no se \
             podrán recuperar.",
            format_bytes(bytes)
        ),
        details: None,
        checkbox: Some("Entiendo que no se puede deshacer".to_owned()),
        primary: "Borrar definitivamente".to_owned(),
        cancel: CANCEL.to_owned(),
    });
    answer.primary && answer.checked
}

/// Approval of a tool in «versión desconocida» (REQ-076): path, SHA-256 and reason come from the
/// stored plan.
#[must_use]
pub fn confirm_unknown_tool(
    dialog: &dyn NativeDialog,
    exe: &str,
    sha256: &str,
    reason: &str,
) -> bool {
    let (exe, sha256, reason) = (
        untrusted_text(exe),
        untrusted_text(sha256),
        untrusted_text(reason),
    );
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: "Herramienta de versión desconocida".to_owned(),
        content: format!(
            "Spacewise no pudo verificar esta herramienta: {reason}.\n\nRuta: {exe}\nSHA-256: \
             {sha256}\n\nLa aprobación vale solo para este SHA-256."
        ),
        details: None,
        checkbox: None,
        primary: "Aprobar esta herramienta".to_owned(),
        cancel: CANCEL.to_owned(),
    });
    answer.primary
}

/// Emptying the Recycle Bin has its own confirmation (REQ-029). The figures are `None` when the
/// bin could not be queried.
#[must_use]
pub fn confirm_empty_bin(
    dialog: &dyn NativeDialog,
    items: Option<u64>,
    bytes: Option<u64>,
) -> bool {
    let what = match (items, bytes) {
        (Some(items), Some(bytes)) => format!("{items} elemento(s), {}", format_bytes(bytes)),
        _ => "todo su contenido".to_owned(),
    };
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: "Vaciar la Papelera".to_owned(),
        content: format!("Se borrará para siempre {what}. No se podrá recuperar."),
        details: None,
        checkbox: None,
        primary: "Vaciar la Papelera".to_owned(),
        cancel: CANCEL.to_owned(),
    });
    answer.primary
}

/// Asks before an update is downloaded and installed (REQ-052). The version and the notes come
/// from the checked offer, never from the UI. Only the primary button counts.
#[must_use]
pub fn confirm_update(dialog: &dyn NativeDialog, version: &str, notes: &str) -> bool {
    let notes: String = untrusted_multiline(&notes.chars().take(2000).collect::<String>());
    let version = untrusted_text(version);
    let answer = dialog.show(&DialogSpec {
        title: TITLE.to_owned(),
        instruction: format!("Hay una versión nueva: {version}"),
        content: "Se descargará de GitHub, se comprobará su firma y se instalará. Spacewise se \
                  cerrará durante la instalación."
            .to_owned(),
        details: (!notes.trim().is_empty()).then_some(notes),
        checkbox: None,
        primary: "Descargar e instalar".to_owned(),
        cancel: CANCEL.to_owned(),
    });
    answer.primary
}

/// Doubles for the tests: no real dialog is ever opened.
#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
pub mod testing {
    use super::*;
    use std::sync::Mutex;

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
            assert_eq!(confirm_permanent_delete(&dialog, 2, 4096), expected);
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
            r"C:\t\uv.exe",
            "ab12",
            "versión fuera de la tabla"
        ));
        let shown = dialog.shown.lock().unwrap();
        for part in [r"C:\t\uv.exe", "ab12", "versión fuera de la tabla"] {
            assert!(shown[0].content.contains(part), "{part}");
        }
        assert!(!confirm_unknown_tool(
            &ScriptedDialog::new(vec![]),
            "x",
            "y",
            "z"
        ));
    }

    // REQ-029: the bin has its own confirmation.
    #[test]
    fn emptying_the_bin_is_a_yes_only_with_the_button() {
        let yes = ScriptedDialog::new(vec![BUTTON_ONLY]);
        assert!(confirm_empty_bin(&yes, Some(3), Some(2048)));
        assert!(!confirm_empty_bin(&ScriptedDialog::new(vec![]), None, None));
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
            &format!("C:/t/uv{rlo}exe.txt"),
            "ab12",
            &format!("raz{rlo}on"),
        ));
        assert!(confirm_update(
            &dialog,
            &format!("1.0{rlo}"),
            &format!("notas{rlo}\nlinea 2")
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
        assert!(shown[1].details.as_deref().unwrap().contains("\nlinea 2"));
    }
}
