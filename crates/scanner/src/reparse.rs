//! Traversal decision by reparse tag and attributes (REQ-003).
//!
//! The decision uses only what the directory enumeration already returned
//! (attributes and `ReparsePointTag`), so nothing is opened to make it.

/// `FILE_ATTRIBUTE_DIRECTORY`.
pub const ATTR_DIRECTORY: u32 = 0x10;
/// `FILE_ATTRIBUTE_REPARSE_POINT`.
pub const ATTR_REPARSE_POINT: u32 = 0x400;
/// `FILE_ATTRIBUTE_RECALL_ON_OPEN`: opening the directory would hydrate it.
pub const ATTR_RECALL_ON_OPEN: u32 = 0x4_0000;
/// `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`.
pub const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

/// `IO_REPARSE_TAG_MOUNT_POINT` (junctions and volume mount points).
pub const TAG_MOUNT_POINT: u32 = 0xA000_0003;
/// `IO_REPARSE_TAG_SYMLINK`.
pub const TAG_SYMLINK: u32 = 0xA000_000C;
/// `IO_REPARSE_TAG_APPEXECLINK` (Store app execution aliases).
pub const TAG_APPEXECLINK: u32 = 0x8000_001B;
/// `IO_REPARSE_TAG_CLOUD` (the `CLOUD_1`..`CLOUD_F` variants differ in bits 12-15).
pub const TAG_CLOUD: u32 = 0x9000_001A;
/// `IO_REPARSE_TAG_WOF`: a file Windows compressed as a whole. Windows hides it in listings.
pub const TAG_WOF: u32 = 0x8000_0017;
const TAG_CLOUD_MASK: u32 = 0xFFFF_0FFF;

/// Bit 29 of the tag: `IsReparseTagNameSurrogate`.
#[must_use]
pub const fn is_name_surrogate(tag: u32) -> bool {
    tag & 0x2000_0000 != 0
}

/// Any `IO_REPARSE_TAG_CLOUD_*` tag.
#[must_use]
pub const fn is_cloud(tag: u32) -> bool {
    tag & TAG_CLOUD_MASK == TAG_CLOUD
}

/// Kind of reparse point, for display (REQ-003: "su tipo").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReparseKind {
    /// Junction or volume mount point.
    MountPoint,
    /// Symbolic link.
    Symlink,
    /// App execution alias.
    AppExecLink,
    /// Cloud Files placeholder (REQ-010).
    Cloud,
    /// Another name surrogate (WCI link, project link...).
    OtherSurrogate(u32),
    /// Another non-surrogate tag (dedup, WOF, ...).
    Other(u32),
}

/// Classifies a tag; `None` when the entry is not a reparse point.
#[must_use]
pub const fn kind(attributes: u32, tag: u32) -> Option<ReparseKind> {
    if attributes & ATTR_REPARSE_POINT == 0 {
        return None;
    }
    Some(match tag {
        TAG_MOUNT_POINT => ReparseKind::MountPoint,
        TAG_SYMLINK => ReparseKind::Symlink,
        TAG_APPEXECLINK => ReparseKind::AppExecLink,
        t if is_cloud(t) => ReparseKind::Cloud,
        t if is_name_surrogate(t) => ReparseKind::OtherSurrogate(t),
        t => ReparseKind::Other(t),
    })
}

/// Why a directory is not entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// Junction, symlink, mount point or another name surrogate.
    NameSurrogate,
    /// `IO_REPARSE_TAG_APPEXECLINK`.
    AppExecLink,
    /// Directory with `FILE_ATTRIBUTE_RECALL_ON_OPEN` (unpopulated cloud folder).
    RecallOnOpen,
    /// Layers of Windows containers ([`crate::walk::container_layers`]).
    ContainerLayers,
}

/// What the walk does with a directory entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Enumerate its contents.
    Enter,
    /// List it as a node without entering.
    Skip(SkipReason),
}

/// Decides whether a directory is entered. Callers only ask for directories;
/// files are never opened whatever this returns.
#[must_use]
pub const fn decide(attributes: u32, tag: u32) -> Decision {
    if attributes & ATTR_REPARSE_POINT != 0 {
        if tag == TAG_APPEXECLINK {
            return Decision::Skip(SkipReason::AppExecLink);
        }
        if is_name_surrogate(tag) {
            return Decision::Skip(SkipReason::NameSurrogate);
        }
    }
    // Cloud-tagged and other non-surrogate folders are real folders: entered
    // unless opening them would trigger a recall.
    if attributes & ATTR_RECALL_ON_OPEN != 0 {
        return Decision::Skip(SkipReason::RecallOnOpen);
    }
    Decision::Enter
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR_RP: u32 = ATTR_DIRECTORY | ATTR_REPARSE_POINT;

    #[test]
    fn junction_and_symlink_are_not_entered() {
        assert_eq!(
            decide(DIR_RP, TAG_MOUNT_POINT),
            Decision::Skip(SkipReason::NameSurrogate)
        );
        assert_eq!(
            decide(DIR_RP, TAG_SYMLINK),
            Decision::Skip(SkipReason::NameSurrogate)
        );
    }

    #[test]
    fn any_name_surrogate_is_not_entered() {
        // IO_REPARSE_TAG_WCI_LINK_1 (0xA000101B) and an invented surrogate.
        assert_eq!(
            decide(DIR_RP, 0xA000_101B),
            Decision::Skip(SkipReason::NameSurrogate)
        );
        assert_eq!(
            decide(DIR_RP, 0x2000_0099),
            Decision::Skip(SkipReason::NameSurrogate)
        );
    }

    #[test]
    fn simulated_appexeclink_is_not_entered() {
        assert!(!is_name_surrogate(TAG_APPEXECLINK));
        assert_eq!(
            decide(DIR_RP, TAG_APPEXECLINK),
            Decision::Skip(SkipReason::AppExecLink)
        );
        assert_eq!(
            kind(DIR_RP, TAG_APPEXECLINK),
            Some(ReparseKind::AppExecLink)
        );
    }

    #[test]
    fn cloud_folder_is_entered_unless_recall_on_open() {
        for variant in [TAG_CLOUD, 0x9000_101A, 0x9000_F01A] {
            assert!(is_cloud(variant));
            assert_eq!(decide(DIR_RP, variant), Decision::Enter);
            assert_eq!(
                decide(DIR_RP | ATTR_RECALL_ON_OPEN, variant),
                Decision::Skip(SkipReason::RecallOnOpen)
            );
            assert_eq!(kind(DIR_RP, variant), Some(ReparseKind::Cloud));
        }
    }

    #[test]
    fn plain_folder_with_recall_on_open_is_not_entered() {
        assert_eq!(
            decide(ATTR_DIRECTORY | ATTR_RECALL_ON_OPEN, 0),
            Decision::Skip(SkipReason::RecallOnOpen)
        );
        assert_eq!(decide(ATTR_DIRECTORY, 0), Decision::Enter);
        // RECALL_ON_DATA_ACCESS alone does not block listing a folder.
        assert_eq!(
            decide(ATTR_DIRECTORY | ATTR_RECALL_ON_DATA_ACCESS, 0),
            Decision::Enter
        );
    }

    #[test]
    fn tag_is_ignored_without_reparse_attribute() {
        assert_eq!(decide(ATTR_DIRECTORY, TAG_MOUNT_POINT), Decision::Enter);
        assert_eq!(kind(ATTR_DIRECTORY, TAG_MOUNT_POINT), None);
    }

    #[test]
    fn kinds_are_classified() {
        assert_eq!(kind(DIR_RP, TAG_MOUNT_POINT), Some(ReparseKind::MountPoint));
        assert_eq!(kind(DIR_RP, TAG_SYMLINK), Some(ReparseKind::Symlink));
        // IO_REPARSE_TAG_DEDUP: not a surrogate, entered as a normal folder.
        assert_eq!(
            kind(DIR_RP, 0x8000_0013),
            Some(ReparseKind::Other(0x8000_0013))
        );
        assert_eq!(decide(DIR_RP, 0x8000_0013), Decision::Enter);
    }
}
