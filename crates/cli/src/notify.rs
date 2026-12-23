//! Toast notification with the summary of a scheduled run (REQ-069).
//!
//! [`Notifier`] is the seam: the real one raises a Windows toast under the AppUserModelID the
//! installer's shortcut registers; the tests use a double that keeps what it received. A
//! notification that cannot be shown never fails the run: the result file is the record.

use spacewise_cleaner::language::Language;
use spacewise_cleaner::scheduled_store::{Outcome, TaskMode, TaskResult};
use spacewise_cleaner::texts::{format_size, text};

/// AppUserModelID of the installed app (the identifier the installer's shortcut registers).
pub const APP_USER_MODEL_ID: &str = "io.github.spacewise.app";

/// Shows a summary to the user.
pub trait Notifier {
    /// Shows `title` and `body`. Errors are swallowed by the implementation.
    fn notify(&self, title: &str, body: &str);
}

/// Title and body of the toast for a result, in the language the user chose in the app.
#[must_use]
pub fn summary(result: &TaskResult, lang: Language) -> (String, String) {
    let t = |key: &str, params: &[(&str, &str)]| text(lang, key, params);
    let title = "Spacewise".to_owned();
    let mut lines: Vec<String> = Vec::new();
    match result.outcome {
        Outcome::Scanned => lines.push(t(
            "toast.scanned",
            &[("size", &format_size(lang, result.found_bytes))],
        )),
        Outcome::Cleaned => lines.push(t(
            "toast.cleaned",
            &[
                (
                    "size",
                    &format_size(lang, result.moved_to_recycle_bin_bytes),
                ),
                ("items", &result.items_done.to_string()),
            ],
        )),
        Outcome::Skipped => lines.push(
            result
                .reason
                .clone()
                .unwrap_or_else(|| t("toast.skipped_default", &[])),
        ),
        Outcome::Invalid => {
            let reason = result
                .reason
                .clone()
                .unwrap_or_else(|| t("toast.invalid_default", &[]));
            lines.push(t("toast.invalid", &[("reason", &reason)]));
        }
        Outcome::Failed => {
            let reason = result
                .reason
                .clone()
                .unwrap_or_else(|| t("toast.failed_default", &[]));
            lines.push(t("toast.failed", &[("reason", &reason)]));
        }
        // A run that has only begun says nothing: its final result does.
        Outcome::Started => {}
    }
    if result.items_skipped > 0 && result.outcome == Outcome::Cleaned {
        lines.push(t(
            "toast.items_skipped",
            &[("count", &result.items_skipped.to_string())],
        ));
    }
    if !result.braked.is_empty() {
        lines.push(t(
            "toast.rules_braked",
            &[("count", &result.braked.len().to_string())],
        ));
    }
    for w in result.warnings.iter().take(3) {
        lines.push(w.clone());
    }
    if result.mode == TaskMode::ScanOnly && result.outcome == Outcome::Scanned {
        lines.push(t("toast.scan_only_mode", &[]));
    }
    (title, lines.join("\n"))
}

/// The real toast.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToastNotifier;

impl Notifier for ToastNotifier {
    fn notify(&self, title: &str, body: &str) {
        let _ = show_toast(title, body);
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn show_toast(title: &str, body: &str) -> windows::core::Result<()> {
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::core::HSTRING;

    crate::ffi::init_winrt();
    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml_escape(title),
        xml_escape(body)
    );
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    let notifier =
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_USER_MODEL_ID))?;
    notifier.Show(&toast)?;
    // The shell takes the toast over asynchronously; leaving at once can drop it.
    std::thread::sleep(std::time::Duration::from_millis(800));
    Ok(())
}

/// Keeps what it received, for the tests.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct RecordingNotifier {
    /// `(title, body)` of each notification.
    pub received: std::cell::RefCell<Vec<(String, String)>>,
}

#[cfg(test)]
impl Notifier for RecordingNotifier {
    fn notify(&self, title: &str, body: &str) {
        self.received
            .borrow_mut()
            .push((title.to_owned(), body.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    /// REQ-069: the summary carries what was found or moved, skips and braked rules.
    #[test]
    fn summary_mentions_moved_bytes_skips_and_braked_rules() {
        let mut r = TaskResult::new(
            "t",
            "2026-12-02T10:00:00Z",
            TaskMode::Clean,
            Outcome::Cleaned,
        );
        r.moved_to_recycle_bin_bytes = 2 * 1024 * 1024;
        r.items_done = 3;
        r.items_skipped = 1;
        r.braked
            .push(spacewise_cleaner::scheduled_store::BrakedRule {
                rule_id: "x".into(),
                planned_bytes: 1,
                reference_bytes: 1,
            });
        let (_, body) = summary(&r, Language::Es);
        assert!(
            body.contains("2,0 MB a la Papelera (elementos: 3)"),
            "{body}"
        );
        assert!(body.contains("Elementos saltados: 1."), "{body}");
        assert!(body.contains("Reglas frenadas: 1."), "{body}");
    }

    #[test]
    fn the_summary_follows_the_language_of_the_settings() {
        let mut r = TaskResult::new(
            "t",
            "2026-12-02T10:00:00Z",
            TaskMode::Clean,
            Outcome::Cleaned,
        );
        r.moved_to_recycle_bin_bytes = 2 * 1024 * 1024;
        r.items_done = 3;
        let (_, es) = summary(&r, Language::Es);
        let (_, en) = summary(&r, Language::En);
        assert!(es.contains("a la Papelera"), "{es}");
        assert!(
            en.contains("2.0 MB moved to the Recycle Bin (items: 3)"),
            "{en}"
        );
        assert_ne!(es, en);
        // A decimal comma in every language but English.
        let (_, fr) = summary(&r, Language::Fr);
        assert!(fr.contains("2,0 MB") && !fr.contains("2.0 MB"), "{fr}");
    }

    #[test]
    fn xml_is_escaped() {
        assert_eq!(xml_escape("a<b>&\"'"), "a&lt;b&gt;&amp;&quot;&apos;");
    }
}
