//! Synthetic NTFS tree factory. Every node is created inside a `TempDir` owned by the tree.
//!
//! Junctions, compression, sparse flags and ACLs are produced with the Windows system tools
//! (`mklink`, `compact`, `fsutil`, `icacls`), invoked by absolute path from `%SystemRoot%`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

use crate::ffi;

const ATTR_SPARSE: u32 = 0x200;
const ATTR_REPARSE: u32 = 0x400;
const ATTR_COMPRESSED: u32 = 0x800;
const ATTR_OFFLINE: u32 = 0x1000;
const ATTR_RECALL_ON_OPEN: u32 = 0x4_0000;
const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
const TAG_MOUNT_POINT: u32 = 0xA000_0003;
const TAG_SYMLINK: u32 = 0xA000_000C;

/// What a node of the synthetic tree is, as the scanner must recognise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// Plain directory.
    Directory,
    /// Plain file.
    File,
    /// Junction (`IO_REPARSE_TAG_MOUNT_POINT`).
    Junction,
    /// Symbolic link (`IO_REPARSE_TAG_SYMLINK`).
    Symlink,
    /// Any other reparse point.
    OtherReparse,
    /// File with the NTFS sparse attribute.
    Sparse,
    /// File with the NTFS compressed attribute.
    Compressed,
    /// Simulated cloud placeholder (offline / recall attributes).
    CloudPlaceholder,
}

/// A synthetic tree rooted in a `TempDir`.
#[derive(Debug)]
pub struct SyntheticTree {
    dir: TempDir,
    denied: Vec<PathBuf>,
}

impl SyntheticTree {
    /// Creates an empty tree.
    ///
    /// # Errors
    /// Fails when the temp directory cannot be created.
    pub fn new() -> io::Result<Self> {
        let dir = tempfile::Builder::new()
            .prefix("spacewise-tree-")
            .tempdir()?;
        Ok(Self {
            dir,
            denied: Vec::new(),
        })
    }

    /// Root of the tree.
    #[must_use]
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Absolute path of a relative entry.
    #[must_use]
    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// Creates a directory (and parents).
    ///
    /// # Errors
    /// Propagates the I/O error.
    pub fn dir(&self, rel: &str) -> io::Result<PathBuf> {
        let p = self.path(rel);
        fs::create_dir_all(&p)?;
        Ok(p)
    }

    /// Creates a file with the given content (parents included).
    ///
    /// # Errors
    /// Propagates the I/O error.
    pub fn file(&self, rel: &str, content: &[u8]) -> io::Result<PathBuf> {
        let p = self.path(rel);
        make_parent(&p)?;
        fs::write(&p, content)?;
        Ok(p)
    }

    /// Creates a junction `rel` pointing at `target` (an existing directory).
    ///
    /// # Errors
    /// Fails if `mklink /J` fails.
    pub fn junction(&self, rel: &str, target: &Path) -> io::Result<PathBuf> {
        let p = self.path(rel);
        make_parent(&p)?;
        // `mklink` reads a `/` inside a path as a switch, so both paths go with `\` only.
        let link = backslashed(&p);
        let dest = backslashed(target);
        run(
            &system_exe("cmd.exe"),
            &[
                "/C".as_ref(),
                "mklink".as_ref(),
                "/J".as_ref(),
                link.as_os_str(),
                dest.as_os_str(),
            ],
        )?;
        Ok(p)
    }

    /// Creates a directory symlink, or `Ok(None)` when the OS refuses it for lack of privilege
    /// (developer mode off), so callers can skip instead of failing.
    ///
    /// # Errors
    /// Propagates any I/O error other than a missing privilege.
    pub fn symlink_dir(&self, rel: &str, target: &Path) -> io::Result<Option<PathBuf>> {
        let p = self.path(rel);
        make_parent(&p)?;
        match std::os::windows::fs::symlink_dir(target, &p) {
            Ok(()) => Ok(Some(p)),
            Err(e) if e.raw_os_error() == Some(1314) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Creates a hardlink `rel` to the existing file `existing`.
    ///
    /// # Errors
    /// Propagates the I/O error.
    pub fn hardlink(&self, rel: &str, existing: &Path) -> io::Result<PathBuf> {
        let p = self.path(rel);
        make_parent(&p)?;
        fs::hard_link(existing, &p)?;
        Ok(p)
    }

    /// Creates a sparse file whose logical size is `logical_len` and whose allocated size is
    /// (almost) zero.
    ///
    /// # Errors
    /// Fails if `fsutil` fails.
    pub fn sparse(&self, rel: &str, logical_len: u64) -> io::Result<PathBuf> {
        let p = self.path(rel);
        make_parent(&p)?;
        File::create(&p)?;
        run(
            &system_exe("fsutil.exe"),
            &["sparse".as_ref(), "setflag".as_ref(), p.as_os_str()],
        )?;
        let f = OpenOptions::new().write(true).open(&p)?;
        f.set_len(logical_len)?;
        Ok(p)
    }

    /// Creates an NTFS-compressed file of `len` highly compressible bytes.
    ///
    /// # Errors
    /// Fails if `compact` fails.
    pub fn compressed(&self, rel: &str, len: usize) -> io::Result<PathBuf> {
        let p = self.path(rel);
        make_parent(&p)?;
        let mut f = File::create(&p)?;
        f.write_all(&vec![b'a'; len])?;
        drop(f);
        run(
            &system_exe("compact.exe"),
            &["/C".as_ref(), "/I".as_ref(), "/Q".as_ref(), p.as_os_str()],
        )?;
        Ok(p)
    }

    /// Creates a directory whose ACL denies `FILE_LIST_DIRECTORY` to Everyone. The deny is
    /// removed when the tree is dropped so the `TempDir` can be deleted.
    ///
    /// # Errors
    /// Fails if `icacls` fails.
    pub fn denied_dir(&mut self, rel: &str) -> io::Result<PathBuf> {
        let p = self.dir(rel)?;
        run(
            &system_exe("icacls.exe"),
            &[p.as_os_str(), "/deny".as_ref(), "*S-1-1-0:(RD)".as_ref()],
        )?;
        self.denied.push(p.clone());
        Ok(p)
    }

    /// Creates a file whose absolute path is longer than `min_len` characters (260 or more),
    /// using `\\?\` extended paths. Returns the extended-length path.
    ///
    /// # Errors
    /// Propagates the I/O error.
    pub fn long_path_file(&self, min_len: usize) -> io::Result<PathBuf> {
        let mut dir = verbatim(self.dir.path());
        let segment = "d".repeat(100);
        while dir.as_os_str().len() < min_len {
            dir.push(&segment);
        }
        fs::create_dir_all(&dir)?;
        let file = dir.join("deep.txt");
        fs::write(&file, b"deep")?;
        Ok(file)
    }

    /// A path longer than 32 767 characters (the Win32 hard limit). It cannot exist on disk, so
    /// it is only constructed, never created: use it to test error handling.
    #[must_use]
    pub fn over_limit_path(&self) -> PathBuf {
        let mut p = verbatim(self.dir.path());
        let segment = "x".repeat(200);
        while p.as_os_str().len() <= 32_767 {
            p.push(&segment);
        }
        p
    }

    /// Simulates a cloud placeholder: a file carrying the offline and recall attributes.
    /// Falls back to the offline attribute alone when the OS rejects the recall bits.
    ///
    /// # Errors
    /// Fails when even the offline attribute cannot be set.
    pub fn cloud_placeholder(&self, rel: &str, content: &[u8]) -> io::Result<PathBuf> {
        let p = self.file(rel, content)?;
        let full = ATTR_OFFLINE | ATTR_RECALL_ON_OPEN | ATTR_RECALL_ON_DATA_ACCESS;
        if ffi::set_file_attributes(&p, full).is_err() {
            ffi::set_file_attributes(&p, ATTR_OFFLINE)?;
        }
        Ok(p)
    }
}

impl Drop for SyntheticTree {
    fn drop(&mut self) {
        for p in &self.denied {
            let _ = Command::new(system_exe("icacls.exe"))
                .arg(p)
                .args(["/remove:d", "*S-1-1-0"])
                .output();
        }
    }
}

/// Recognises a node the way the scanner must, without following reparse points.
///
/// # Errors
/// Propagates the I/O error of the metadata lookup.
pub fn classify(path: &Path) -> io::Result<NodeKind> {
    let md = fs::symlink_metadata(path)?;
    let attrs = md.file_attributes();
    if attrs & ATTR_REPARSE != 0 {
        return Ok(match ffi::reparse_tag(path)? {
            TAG_MOUNT_POINT => NodeKind::Junction,
            TAG_SYMLINK => NodeKind::Symlink,
            _ => NodeKind::OtherReparse,
        });
    }
    if attrs & ATTR_OFFLINE != 0 {
        return Ok(NodeKind::CloudPlaceholder);
    }
    if md.is_dir() {
        return Ok(NodeKind::Directory);
    }
    if attrs & ATTR_SPARSE != 0 {
        return Ok(NodeKind::Sparse);
    }
    if attrs & ATTR_COMPRESSED != 0 {
        return Ok(NodeKind::Compressed);
    }
    Ok(NodeKind::File)
}

/// `(volume serial, file index, hardlink count)`: the identity key of REQ-008.
///
/// # Errors
/// Propagates the I/O error.
pub fn file_identity(path: &Path) -> io::Result<(u32, u64, u32)> {
    ffi::file_identity(&File::open(path)?)
}

fn verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if s.starts_with(r"\\?\") {
        p.to_path_buf()
    } else {
        PathBuf::from(format!(r"\\?\{s}"))
    }
}

fn make_parent(p: &Path) -> io::Result<()> {
    match p.parent() {
        Some(parent) => fs::create_dir_all(parent),
        None => Ok(()),
    }
}

fn system_exe(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let sys = PathBuf::from(root).join("System32");
    if name == "fsutil.exe" || name == "compact.exe" || name == "icacls.exe" || name == "cmd.exe" {
        sys.join(name)
    } else {
        PathBuf::from(name)
    }
}

fn run(exe: &Path, args: &[&std::ffi::OsStr]) -> io::Result<Output> {
    let out = Command::new(exe).args(args).output()?;
    if out.status.success() {
        Ok(out)
    } else {
        Err(io::Error::other(format!(
            "{} failed: {} {}",
            exe.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn plain_nodes_are_recognised() {
        let t = SyntheticTree::new().unwrap();
        let d = t.dir("a/b").unwrap();
        let f = t.file("a/b/f.txt", b"hello").unwrap();
        assert_eq!(classify(&d).unwrap(), NodeKind::Directory);
        assert_eq!(classify(&f).unwrap(), NodeKind::File);
    }

    #[test]
    fn junction_is_created_and_recognised() {
        let t = SyntheticTree::new().unwrap();
        let target = t.dir("real").unwrap();
        let j = t.junction("link", &target).unwrap();
        assert_eq!(classify(&j).unwrap(), NodeKind::Junction);
        assert_eq!(classify(&target).unwrap(), NodeKind::Directory);
    }

    #[test]
    fn junction_accepts_forward_slashes() {
        let t = SyntheticTree::new().unwrap();
        let target = t.dir("a/real").unwrap();
        let j = t.junction("b/link", &target).unwrap();
        assert_eq!(classify(&j).unwrap(), NodeKind::Junction);
    }

    #[test]
    fn symlink_is_recognised_when_privilege_allows() {
        let t = SyntheticTree::new().unwrap();
        let target = t.dir("real").unwrap();
        match t.symlink_dir("sym", &target).unwrap() {
            Some(s) => assert_eq!(classify(&s).unwrap(), NodeKind::Symlink),
            None => eprintln!("skipped: symlink privilege not available (developer mode off)"),
        }
    }

    #[test]
    fn hardlinks_share_identity_and_count() {
        let t = SyntheticTree::new().unwrap();
        let a = t.file("a.bin", b"data").unwrap();
        let b = t.hardlink("sub/b.bin", &a).unwrap();
        let (va, ia, na) = file_identity(&a).unwrap();
        let (vb, ib, nb) = file_identity(&b).unwrap();
        assert_eq!((va, ia), (vb, ib));
        assert_eq!((na, nb), (2, 2));
    }

    #[test]
    fn sparse_file_has_flag_and_small_allocation() {
        let t = SyntheticTree::new().unwrap();
        let p = t.sparse("big.sparse", 10 * 1024 * 1024).unwrap();
        assert_eq!(classify(&p).unwrap(), NodeKind::Sparse);
        assert_eq!(fs::metadata(&p).unwrap().len(), 10 * 1024 * 1024);
    }

    #[test]
    fn compressed_file_has_flag() {
        let t = SyntheticTree::new().unwrap();
        let p = t.compressed("c.txt", 256 * 1024).unwrap();
        assert_eq!(classify(&p).unwrap(), NodeKind::Compressed);
    }

    #[test]
    fn denied_dir_cannot_be_listed_and_is_cleaned_up() {
        let mut t = SyntheticTree::new().unwrap();
        let d = t.denied_dir("secret").unwrap();
        let err = fs::read_dir(&d).map(|_| ()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        let root = t.root().to_path_buf();
        drop(t);
        assert!(
            !root.exists(),
            "TempDir must be deletable after the deny is removed"
        );
    }

    #[test]
    fn long_path_exceeds_260_and_exists() {
        let t = SyntheticTree::new().unwrap();
        let f = t.long_path_file(300).unwrap();
        assert!(f.as_os_str().len() > 260);
        assert_eq!(fs::read(&f).unwrap(), b"deep");
    }

    #[test]
    fn over_limit_path_exceeds_32767_and_cannot_be_created() {
        let t = SyntheticTree::new().unwrap();
        let p = t.over_limit_path();
        assert!(p.as_os_str().len() > 32_767);
        assert!(fs::create_dir_all(&p).is_err());
    }

    #[test]
    fn cloud_placeholder_is_recognised() {
        let t = SyntheticTree::new().unwrap();
        let p = t.cloud_placeholder("cloud.docx", b"x").unwrap();
        assert_eq!(classify(&p).unwrap(), NodeKind::CloudPlaceholder);
    }
}

/// Rewrites every `/` of a path as `\`, for tools such as `mklink` that parse `/` as a switch.
fn backslashed(p: &Path) -> PathBuf {
    PathBuf::from(p.as_os_str().to_string_lossy().replace('/', "\\"))
}
