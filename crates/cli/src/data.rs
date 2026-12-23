//! `spacewise-cli data clear --yes` (REQ-030): what the uninstaller of the installed version runs
//! when the user asks to delete their data. It is the same deletion as "Borrar datos locales" of
//! the app: the data folder stays, no link is followed, and a data folder that is itself a link is
//! refused. A portable copy refuses the command before getting here.

use std::fs;
use std::path::Path;

use clap::Subcommand;
use spacewise_cleaner::local_data::{self, LocalDataError};

/// Subcommands of `data`.
#[derive(Debug, Subcommand)]
pub enum DataCommand {
    /// Deletes everything in the data folder (settings, history, logs, scans).
    Clear {
        /// Required: without it nothing is deleted.
        #[arg(long)]
        yes: bool,
    },
}

/// Why `data` did not complete.
#[derive(Debug, PartialEq, Eq)]
pub enum DataFail {
    /// Exit code 2, nothing touched.
    Usage(String),
    /// Exit code 1: something is left.
    Failed(String),
}

/// Runs the command on the data folder `root`. `Ok` only when nothing is left to delete.
///
/// # Errors
/// [`DataFail`].
pub fn run(command: &DataCommand, root: &Path) -> Result<(), DataFail> {
    let DataCommand::Clear { yes } = command;
    if !yes {
        return Err(DataFail::Usage(
            "`data clear` deletes the data of Spacewise and needs `--yes`; nothing was touched"
                .to_owned(),
        ));
    }
    let report = local_data::delete_contents(root, &[]).map_err(|e| {
        DataFail::Failed(match e {
            LocalDataError::RootIsLink => {
                "the data folder is a link: nothing was deleted".to_owned()
            }
            LocalDataError::Unreadable(reason) => {
                format!("the data folder cannot be read: {reason}")
            }
        })
    })?;
    // An entry that could not even be listed is in no report: the folder itself says.
    let left = fs::read_dir(root).map_or(0, Iterator::count);
    if report.failed.is_empty() && left == 0 {
        return Ok(());
    }
    Err(DataFail::Failed(format!(
        "some data could not be deleted: {}",
        report.failed.join("; ")
    )))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use spacewise_testkit::tree::SyntheticTree;

    use super::*;

    const YES: DataCommand = DataCommand::Clear { yes: true };

    #[test]
    fn clear_empties_the_folder_and_keeps_it() {
        let t = SyntheticTree::new().unwrap();
        t.file(r"Spacewise\settings.json", b"{}").unwrap();
        t.file(r"Spacewise\scheduled\results\a.json", b"{}")
            .unwrap();
        let root = t.root().join("Spacewise");
        assert_eq!(run(&YES, &root), Ok(()));
        assert!(root.is_dir());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    }

    #[test]
    fn without_yes_nothing_is_deleted() {
        let t = SyntheticTree::new().unwrap();
        let file = t.file(r"Spacewise\settings.json", b"{}").unwrap();
        let result = run(
            &DataCommand::Clear { yes: false },
            &t.root().join("Spacewise"),
        );
        assert!(matches!(result, Err(DataFail::Usage(_))), "{result:?}");
        assert!(file.exists());
    }

    #[test]
    fn a_data_folder_that_is_a_link_is_refused() {
        let t = SyntheticTree::new().unwrap();
        let victim = t.file(r"elsewhere\keep.txt", b"x").unwrap();
        let link = t
            .junction("Spacewise", &t.root().join("elsewhere"))
            .unwrap();
        let result = run(&YES, &link);
        assert!(matches!(result, Err(DataFail::Failed(_))), "{result:?}");
        assert!(victim.exists());
    }

    #[test]
    fn a_link_inside_goes_without_touching_its_target() {
        let t = SyntheticTree::new().unwrap();
        let victim = t.file(r"elsewhere\keep.txt", b"x").unwrap();
        t.file(r"Spacewise\settings.json", b"{}").unwrap();
        t.junction(r"Spacewise\link", &t.root().join("elsewhere"))
            .unwrap();
        assert_eq!(run(&YES, &t.root().join("Spacewise")), Ok(()));
        assert!(victim.exists());
    }

    #[test]
    fn what_cannot_be_deleted_is_a_failure() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = SyntheticTree::new().unwrap();
        let file = t.file(r"Spacewise\open.log", b"x").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        let result = run(&YES, &t.root().join("Spacewise"));
        assert!(matches!(result, Err(DataFail::Failed(_))), "{result:?}");
        drop(held);
    }
}
