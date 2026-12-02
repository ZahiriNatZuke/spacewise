//! Cloud-file classification by attributes only (REQ-010).
//!
//! A placeholder is recognised from the attributes the directory enumeration
//! already returned. The file is never opened: opening it would hydrate it.

use crate::reparse::{ATTR_RECALL_ON_DATA_ACCESS, ATTR_RECALL_ON_OPEN};

/// `FILE_ATTRIBUTE_OFFLINE`.
pub const ATTR_OFFLINE: u32 = 0x1000;

/// Attribute bits that mark a file whose data is not (fully) local.
pub const CLOUD_ATTRIBUTES: u32 = ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN | ATTR_OFFLINE;

/// True when the attributes say the content lives in the cloud: it counts 0
/// local bytes and must not be opened.
#[must_use]
pub const fn is_cloud_only(attributes: u32) -> bool {
    attributes & CLOUD_ATTRIBUTES != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cloud_bit_alone_classifies() {
        for bit in [
            ATTR_RECALL_ON_DATA_ACCESS,
            ATTR_RECALL_ON_OPEN,
            ATTR_OFFLINE,
        ] {
            assert!(is_cloud_only(bit));
            assert!(is_cloud_only(bit | 0x20 | 0x2));
        }
    }

    #[test]
    fn ordinary_attributes_do_not() {
        for a in [0, 0x20, 0x2 | 0x4, 0x200, 0x800, 0x400] {
            assert!(!is_cloud_only(a), "{a:#x}");
        }
    }
}
