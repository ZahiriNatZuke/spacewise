//! The saved scan of a volume: `<data>\scans\<volume serial>.sws` (REQ-082, REQ-085).
//!
//! The file holds the whole compact [`Tree`] (names, sizes, marks, categories and hardlink
//! groups) plus a header with what the Summary needs without loading the tree (date, totals,
//! category breakdown) and what a later incremental rescan needs (volume serial, `UsnJournalID`
//! and last USN when known). No file content is ever stored.
//!
//! Layout, little-endian:
//!
//! ```text
//! header   HEADER_LEN bytes (magic, version, volume, dates, counts, totals, payload size)
//! blocks   block_count × { raw_len u32, stored_len u32, method u32, stored bytes }
//! trailer  SHA-256 (CNG) of header and blocks
//! ```
//!
//! The payload is cut into [`BLOCK_RAW`] blocks, each compressed with the Windows Compression
//! API (XPRESS Huffman) or stored as is when that does not shrink it. In order it carries:
//! `node_count` node records ([`NODE_RECORD`] bytes: parent, first child, next sibling, own
//! logical and on-disk bytes, name length, marks, category), the names in node order (UTF-16),
//! the hardlink map and the group sizes.
//!
//! Loading trusts nothing: version, every declared size against its hard maximum and against the
//! real length of the file, the hash, every index, parent links that only point backwards (so
//! there are no cycles), child lists that agree with the parent links and header totals that
//! agree with the tree. Any failure returns an error and no tree.
//!
//! Writing is atomic: a temporary file in the same folder, flushed to disk, then moved over the
//! old one with `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`. A failure at any point leaves the
//! previous file as it was.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use crate::categorize::Category;
use crate::ffi::compress::{self, Compressor, Decompressor};
use crate::ffi::sha256::{DIGEST_LEN, Sha256};
use crate::names::NameArena;
use crate::tree::{NO_NODE, Node, NodeFlags, NodeId, Tree};
use crate::volumes::VolumeClass;

/// Version of the format written by this build.
pub const FORMAT_VERSION: u32 = 1;
/// Extension of a saved scan.
pub const EXTENSION: &str = "sws";
/// First bytes of every saved scan.
const MAGIC: [u8; 8] = *b"SWSCAN\r\n";
/// Bytes of the version 1 header.
pub const HEADER_LEN: usize = 264;
/// Raw bytes of every block but the last.
pub const BLOCK_RAW: usize = 1 << 20;
/// Bytes of a block header.
const BLOCK_HEADER: usize = 12;
/// Bytes of a serialized node.
pub const NODE_RECORD: usize = 32;

/// Hard maximum of nodes in a saved scan (a full `C:` holds about 7 million).
pub const MAX_NODES: u32 = 32_000_000;
/// Hard maximum of UTF-16 units of all names.
pub const MAX_NAME_UNITS: u64 = 512 * 1024 * 1024;
/// Hard maximum size of a saved scan file.
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

const FLAG_LINKED: u32 = 1;
const FLAG_USN_JOURNAL: u32 = 2;
const FLAG_LAST_USN: u32 = 4;
const KNOWN_FLAGS: u32 = FLAG_LINKED | FLAG_USN_JOURNAL | FLAG_LAST_USN;

/// How the tree was read; 0 (files written before 0.5.0) means unknown.
const NOT_ELEVATED: u8 = 1;
const ELEVATED: u8 = 2;

const METHOD_STORED: u32 = 0;
const METHOD_XPRESS_HUFF: u32 = 1;

/// Facts about the scan that the tree does not hold, supplied by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanMeta {
    /// Serial of the volume (`FILE_ID_INFO.VolumeSerialNumber`): the name of the file.
    pub volume_serial: u64,
    /// Drive letter at scan time, `A` to `Z`.
    pub letter: char,
    /// Class of the drive at scan time (the rules need it).
    pub volume_class: VolumeClass,
    /// `UsnJournalID` of the volume when the scan knew it (MFT/USN scan, REQ-094).
    pub usn_journal_id: Option<u64>,
    /// Journal position the tree is up to date to, when known: the first USN not applied yet
    /// (REQ-094).
    pub last_usn: Option<i64>,
    /// The tree was read with administrator permissions, so nothing was left out for lack of access.
    pub elevated: bool,
    /// When the scan ended, in milliseconds since the Unix epoch.
    pub finished_at_ms: u64,
    /// How long the scan took, in milliseconds.
    pub elapsed_ms: u64,
    /// Capacity of the volume in bytes at scan time.
    pub capacity: u64,
    /// Free bytes of the volume at scan time.
    pub free_bytes: u64,
}

/// Totals of the tree, stored in the header so the Summary needs no tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SavedSummary {
    pub nodes: u32,
    pub dirs: u32,
    pub files: u32,
    /// Logical bytes of the root.
    pub logical: u64,
    /// Bytes on disk of the root.
    pub on_disk: u64,
    /// On-disk bytes of files per category (first eight slots of [`Category::BAR_ORDER`]).
    pub categories_on_disk: [u64; 8],
    /// Like `categories_on_disk`, with logical bytes.
    pub categories_logical: [u64; 8],
}

impl SavedSummary {
    fn of(tree: &Tree) -> Self {
        let (nodes, ..) = tree.raw_parts();
        let dirs = nodes
            .iter()
            .filter(|n| n.flags.contains(NodeFlags::DIR))
            .count();
        let count = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
        let dirs = u32::try_from(dirs).unwrap_or(u32::MAX);
        Self {
            nodes: count,
            dirs,
            files: count - dirs,
            logical: tree.logical(crate::tree::ROOT),
            on_disk: tree.on_disk(crate::tree::ROOT),
            categories_on_disk: tree.category_totals(),
            categories_logical: tree.category_totals_logical(),
        }
    }
}

/// What the header of a saved scan says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedHeader {
    pub meta: ScanMeta,
    pub summary: SavedSummary,
}

/// Why a saved scan could not be written or read.
#[derive(Debug, thiserror::Error)]
pub enum PersistError {
    /// The file system failed (disk full, access denied, missing file...).
    #[error("E/S: {0}")]
    Io(#[from] io::Error),
    /// Written by a newer build: left alone, never rewritten or deleted by this one.
    #[error("formato {0} más nuevo que el de esta versión")]
    NewerVersion(u32),
    /// The file is not a valid saved scan (truncated, altered, out of range...).
    #[error("escaneo guardado no válido: {0}")]
    Invalid(String),
    /// The tree cannot be saved (empty, or beyond the hard maxima).
    #[error("el árbol no se puede guardar: {0}")]
    Unsupported(&'static str),
}

impl PersistError {
    /// The write failed because the disk is full (`ERROR_DISK_FULL`, `ERROR_HANDLE_DISK_FULL`).
    #[must_use]
    pub fn is_disk_full(&self) -> bool {
        match self {
            Self::Io(e) => {
                crate::disk_fault::classify(e) == Some(crate::disk_fault::DiskFault::Full)
            }
            _ => false,
        }
    }
}

fn invalid(what: impl Into<String>) -> PersistError {
    PersistError::Invalid(what.into())
}

/// Name of the saved scan of a volume: its serial in 16 hex digits.
#[must_use]
pub fn file_name(volume_serial: u64) -> String {
    format!("{volume_serial:016X}.{EXTENSION}")
}

/// Serial of a saved scan file name made by [`file_name`], or `None` for any other name.
#[must_use]
pub fn serial_of_file_name(name: &str) -> Option<u64> {
    let stem = name.strip_suffix(".sws")?;
    (stem.len() == 16 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u64::from_str_radix(stem, 16).ok())
        .flatten()
}

// ---- writing ----------------------------------------------------------------------------------

/// Payload bytes for the given counts.
fn payload_len(nodes: u64, name_units: u64, linked: u64, groups: u64) -> u64 {
    nodes * NODE_RECORD as u64 + name_units * 2 + linked * 8 + groups * 4
}

fn block_count(raw: u64) -> u64 {
    raw.div_ceil(BLOCK_RAW as u64)
}

/// A file writer that fails once `limit` bytes went through: the tests' simulated disk failure.
struct Limited<W> {
    inner: W,
    left: Option<u64>,
}

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(left) = self.left.as_mut() {
            if *left == 0 {
                return Err(io::Error::other("simulated write failure"));
            }
            let n = buf.len().min(usize::try_from(*left).unwrap_or(usize::MAX));
            let n = self.inner.write(&buf[..n])?;
            *left -= n as u64;
            return Ok(n);
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Hashes everything written through it.
struct HashOut<W: Write> {
    out: W,
    hash: Sha256,
    written: u64,
}

impl<W: Write> HashOut<W> {
    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.hash.update(bytes)?;
        self.out.write_all(bytes)?;
        self.written += bytes.len() as u64;
        Ok(())
    }
}

/// Cuts the payload into blocks, compresses and writes them.
struct BlockWriter<'a, W: Write> {
    out: &'a mut HashOut<W>,
    buf: Vec<u8>,
    packed: Vec<u8>,
    compressor: Compressor,
}

impl<'a, W: Write> BlockWriter<'a, W> {
    fn new(out: &'a mut HashOut<W>) -> io::Result<Self> {
        Ok(Self {
            out,
            buf: Vec::with_capacity(BLOCK_RAW),
            packed: Vec::new(),
            compressor: Compressor::new()?,
        })
    }

    fn put(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        while !bytes.is_empty() {
            let room = BLOCK_RAW - self.buf.len();
            let n = room.min(bytes.len());
            self.buf.extend_from_slice(&bytes[..n]);
            bytes = &bytes[n..];
            if self.buf.len() == BLOCK_RAW {
                self.flush_block()?;
            }
        }
        Ok(())
    }

    fn flush_block(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let raw = self.buf.len();
        let packed = self.compressor.compress(&self.buf, &mut self.packed)?;
        let (method, stored): (u32, &[u8]) = if packed < raw {
            (METHOD_XPRESS_HUFF, &self.packed[..packed])
        } else {
            (METHOD_STORED, &self.buf)
        };
        let mut head = [0u8; BLOCK_HEADER];
        // Both lengths are at most `BLOCK_RAW`, far below `u32::MAX`.
        #[allow(clippy::cast_possible_truncation)]
        {
            head[0..4].copy_from_slice(&(raw as u32).to_le_bytes());
            head[4..8].copy_from_slice(&(stored.len() as u32).to_le_bytes());
        }
        head[8..12].copy_from_slice(&method.to_le_bytes());
        self.out.put(&head)?;
        self.out.put(stored)?;
        self.buf.clear();
        Ok(())
    }
}

fn header_bytes(meta: &ScanMeta, summary: &SavedSummary, layout: &Layout) -> [u8; HEADER_LEN] {
    let mut h = [0u8; HEADER_LEN];
    let mut flags = 0u32;
    if layout.linked_present {
        flags |= FLAG_LINKED;
    }
    if meta.usn_journal_id.is_some() {
        flags |= FLAG_USN_JOURNAL;
    }
    if meta.last_usn.is_some() {
        flags |= FLAG_LAST_USN;
    }
    let mut w = Cursor::new(&mut h);
    w.bytes(&MAGIC);
    w.u32(FORMAT_VERSION);
    // `HEADER_LEN` is a small constant.
    #[allow(clippy::cast_possible_truncation)]
    w.u32(HEADER_LEN as u32);
    w.u32(flags);
    // The letter is checked to be `A`..=`Z` before writing.
    #[allow(clippy::cast_possible_truncation)]
    w.u16(meta.letter as u16);
    w.u8(match meta.volume_class {
        VolumeClass::Fixed => 0,
        VolumeClass::Removable => 1,
        VolumeClass::RemovableWithBin => 2,
        VolumeClass::Network => 3,
    });
    // Always 0 before 0.5.0, whose readers ignore it.
    w.u8(if meta.elevated {
        ELEVATED
    } else {
        NOT_ELEVATED
    });
    w.u64(meta.volume_serial);
    w.u64(meta.usn_journal_id.unwrap_or(0));
    w.u64(meta.last_usn.unwrap_or(0).cast_unsigned());
    w.u64(meta.finished_at_ms);
    w.u64(meta.elapsed_ms);
    w.u64(meta.capacity);
    w.u64(meta.free_bytes);
    w.u32(summary.nodes);
    w.u32(summary.dirs);
    w.u32(layout.linked);
    w.u32(layout.groups);
    w.u64(layout.name_units);
    w.u64(summary.logical);
    w.u64(summary.on_disk);
    for v in summary.categories_on_disk {
        w.u64(v);
    }
    for v in summary.categories_logical {
        w.u64(v);
    }
    w.u64(layout.raw);
    // Checked against `MAX_FILE_BYTES` before writing: far below `u32::MAX` blocks.
    #[allow(clippy::cast_possible_truncation)]
    w.u32(layout.blocks as u32);
    w.u32(0);
    debug_assert_eq!(w.at, HEADER_LEN);
    h
}

/// Sizes of the payload sections.
struct Layout {
    linked_present: bool,
    linked: u32,
    groups: u32,
    name_units: u64,
    raw: u64,
    blocks: u64,
}

/// Writes into a fixed buffer; the header is a constant size, so the writes never overflow.
struct Cursor<'a> {
    buf: &'a mut [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, at: 0 }
    }

    fn bytes(&mut self, b: &[u8]) {
        if let Some(dst) = self.buf.get_mut(self.at..self.at + b.len()) {
            dst.copy_from_slice(b);
        }
        self.at += b.len();
    }

    fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }

    fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
}

/// Own bytes of each node: its total minus the totals of its children (what loading adds up again).
fn own_sizes(nodes: &[Node]) -> Vec<(u64, u64)> {
    let mut own: Vec<(u64, u64)> = nodes.iter().map(|n| (n.logical, n.on_disk)).collect();
    for n in nodes {
        if n.parent != NO_NODE
            && let Some(p) = own.get_mut(n.parent as usize)
        {
            p.0 = p.0.saturating_sub(n.logical);
            p.1 = p.1.saturating_sub(n.on_disk);
        }
    }
    own
}

/// Hook over each node record before it is written; production passes [`keep_record`].
type RecordHook<'a> = &'a mut dyn FnMut(usize, &mut [u8; NODE_RECORD]);

fn keep_record(_: usize, _: &mut [u8; NODE_RECORD]) {}

fn write_tree<W: Write>(
    out: &mut HashOut<W>,
    meta: &ScanMeta,
    tree: &Tree,
    hook: RecordHook<'_>,
) -> Result<(), PersistError> {
    let (nodes, names, linked, group_len) = tree.raw_parts();
    if nodes.is_empty() {
        return Err(PersistError::Unsupported("árbol vacío"));
    }
    if !meta.letter.is_ascii_uppercase() {
        return Err(PersistError::Unsupported("letra de unidad no válida"));
    }
    let count = u32::try_from(nodes.len())
        .ok()
        .filter(|&n| n <= MAX_NODES)
        .ok_or(PersistError::Unsupported("demasiados nodos"))?;
    let name_units: u64 = nodes.iter().map(|n| u64::from(n.name_len)).sum();
    if name_units > MAX_NAME_UNITS {
        return Err(PersistError::Unsupported("demasiados nombres"));
    }
    let linked_len = linked.map_or(0, <[_]>::len);
    let linked_count =
        u32::try_from(linked_len).map_err(|_| PersistError::Unsupported("demasiados enlaces"))?;
    let groups = u32::try_from(group_len.len())
        .map_err(|_| PersistError::Unsupported("demasiados grupos"))?;
    let raw = payload_len(
        u64::from(count),
        name_units,
        u64::from(linked_count),
        u64::from(groups),
    );
    let blocks = block_count(raw);
    if raw > MAX_FILE_BYTES {
        return Err(PersistError::Unsupported("el escaneo es demasiado grande"));
    }
    let layout = Layout {
        linked_present: linked.is_some(),
        linked: linked_count,
        groups,
        name_units,
        raw,
        blocks,
    };
    let summary = SavedSummary::of(tree);
    out.put(&header_bytes(meta, &summary, &layout))?;

    let mut w = BlockWriter::new(out)?;
    let own = own_sizes(nodes);
    let mut rec = [0u8; NODE_RECORD];
    for (i, (n, (own_logical, own_disk))) in nodes.iter().zip(own).enumerate() {
        rec[0..4].copy_from_slice(&n.parent.to_le_bytes());
        rec[4..8].copy_from_slice(&n.first_child.to_le_bytes());
        rec[8..12].copy_from_slice(&n.next_sibling.to_le_bytes());
        rec[12..20].copy_from_slice(&own_logical.to_le_bytes());
        rec[20..28].copy_from_slice(&own_disk.to_le_bytes());
        rec[28..30].copy_from_slice(&n.name_len.to_le_bytes());
        rec[30] = n.flags.bits();
        rec[31] = n.category as u8;
        hook(i, &mut rec);
        w.put(&rec)?;
    }
    let mut units = Vec::new();
    for n in nodes {
        let name = names.get(n.name_off, n.name_len);
        if name.len() != usize::from(n.name_len) {
            return Err(PersistError::Unsupported("nombre fuera del almacén"));
        }
        units.clear();
        units.extend(name.iter().flat_map(|u| u.to_le_bytes()));
        w.put(&units)?;
    }
    for &(node, group) in linked.unwrap_or(&[]) {
        let mut pair = [0u8; 8];
        pair[0..4].copy_from_slice(&node.to_le_bytes());
        pair[4..8].copy_from_slice(&group.to_le_bytes());
        w.put(&pair)?;
    }
    for &len in group_len {
        w.put(&len.to_le_bytes())?;
    }
    w.flush_block()?;
    Ok(())
}

/// Writes the saved scan of `tree` at `path` atomically and returns its size in bytes.
///
/// # Errors
/// [`PersistError::Io`] (see [`PersistError::is_disk_full`]) or [`PersistError::Unsupported`];
/// in both cases the file that was at `path` is untouched.
pub fn save(path: &Path, meta: &ScanMeta, tree: &Tree) -> Result<u64, PersistError> {
    save_impl(path, meta, tree, None, &mut keep_record)
}

/// [`save`] with a simulated failure after `fail_after` bytes reach the temporary file. Only for
/// tests (the atomic-write test needs a write that fails half way).
#[doc(hidden)]
pub fn save_failing_after(
    path: &Path,
    meta: &ScanMeta,
    tree: &Tree,
    fail_after: u64,
) -> Result<u64, PersistError> {
    save_impl(path, meta, tree, Some(fail_after), &mut keep_record)
}

/// The temporary file a save writes before moving it into place.
#[must_use]
pub fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}

fn save_impl(
    path: &Path,
    meta: &ScanMeta,
    tree: &Tree,
    fail_after: Option<u64>,
    hook: RecordHook<'_>,
) -> Result<u64, PersistError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = temp_path(path);
    let result = (|| -> Result<u64, PersistError> {
        let file = File::create(&tmp)?;
        let mut out = HashOut {
            out: BufWriter::with_capacity(
                1 << 20,
                Limited {
                    inner: file,
                    left: fail_after,
                },
            ),
            hash: Sha256::new()?,
            written: 0,
        };
        write_tree(&mut out, meta, tree, hook)?;
        let HashOut { out, hash, written } = out;
        let digest = hash.finish()?;
        let mut out = out;
        out.write_all(&digest)?;
        let limited = out.into_inner().map_err(io::IntoInnerError::into_error)?;
        limited.inner.sync_all()?;
        drop(limited);
        compress::replace_file(&tmp, path)?;
        Ok(written + DIGEST_LEN as u64)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

// ---- reading ----------------------------------------------------------------------------------

/// Reads from the file and hashes what it reads.
struct HashIn {
    r: BufReader<File>,
    hash: Sha256,
    pos: u64,
}

impl HashIn {
    fn take(&mut self, buf: &mut [u8]) -> Result<(), PersistError> {
        self.r.read_exact(buf).map_err(|e| {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                invalid("fichero truncado")
            } else {
                PersistError::Io(e)
            }
        })?;
        self.hash.update(buf)?;
        self.pos += buf.len() as u64;
        Ok(())
    }
}

/// Reads fields from a byte slice of known length.
struct Fields<'a> {
    b: &'a [u8],
    at: usize,
}

impl Fields<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let mut out = [0u8; N];
        if let Some(src) = self.b.get(self.at..self.at + N) {
            out.copy_from_slice(src);
        }
        self.at += N;
        out
    }

    fn u8(&mut self) -> u8 {
        self.take::<1>()[0]
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take())
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take())
    }

    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.take())
    }
}

/// The header with the layout of the payload.
struct Parsed {
    header: SavedHeader,
    layout: Layout,
}

fn category_of(v: u8) -> Option<Category> {
    Category::BAR_ORDER.iter().copied().find(|&c| c as u8 == v)
}

fn parse_header(h: &[u8; HEADER_LEN], file_len: u64) -> Result<Parsed, PersistError> {
    let mut f = Fields { b: h, at: 0 };
    if f.take::<8>() != MAGIC {
        return Err(invalid("no es un escaneo guardado"));
    }
    let version = f.u32();
    if version > FORMAT_VERSION {
        return Err(PersistError::NewerVersion(version));
    }
    if version != FORMAT_VERSION {
        return Err(invalid("versión desconocida"));
    }
    if f.u32() as usize != HEADER_LEN {
        return Err(invalid("cabecera de otro tamaño"));
    }
    let flags = f.u32();
    if flags & !KNOWN_FLAGS != 0 {
        return Err(invalid("marcas desconocidas"));
    }
    let letter = char::from_u32(u32::from(f.u16()))
        .filter(char::is_ascii_uppercase)
        .ok_or_else(|| invalid("letra de unidad no válida"))?;
    let volume_class = match f.u8() {
        0 => VolumeClass::Fixed,
        1 => VolumeClass::Removable,
        2 => VolumeClass::RemovableWithBin,
        3 => VolumeClass::Network,
        _ => return Err(invalid("clase de unidad no válida")),
    };
    let read_as = f.u8();
    let volume_serial = f.u64();
    let journal = f.u64();
    let last_usn = f.u64().cast_signed();
    let meta = ScanMeta {
        volume_serial,
        letter,
        volume_class,
        usn_journal_id: (flags & FLAG_USN_JOURNAL != 0).then_some(journal),
        last_usn: (flags & FLAG_LAST_USN != 0).then_some(last_usn),
        elevated: match read_as {
            ELEVATED => true,
            // Only an elevated scan keeps the journal position.
            0 => flags & FLAG_LAST_USN != 0,
            _ => false,
        },
        finished_at_ms: f.u64(),
        elapsed_ms: f.u64(),
        capacity: f.u64(),
        free_bytes: f.u64(),
    };
    let nodes = f.u32();
    let dirs = f.u32();
    let linked = f.u32();
    let groups = f.u32();
    let name_units = f.u64();
    let logical = f.u64();
    let on_disk = f.u64();
    let mut categories_on_disk = [0u64; 8];
    for v in &mut categories_on_disk {
        *v = f.u64();
    }
    let mut categories_logical = [0u64; 8];
    for v in &mut categories_logical {
        *v = f.u64();
    }
    let raw = f.u64();
    let blocks = u64::from(f.u32());
    let _reserved = f.u32();
    if nodes == 0 || nodes > MAX_NODES {
        return Err(invalid("número de nodos fuera de rango"));
    }
    if dirs > nodes {
        return Err(invalid("más carpetas que nodos"));
    }
    if name_units > MAX_NAME_UNITS {
        return Err(invalid("nombres fuera de rango"));
    }
    if linked > nodes || groups > nodes || (flags & FLAG_LINKED == 0 && linked != 0) {
        return Err(invalid("enlaces fuera de rango"));
    }
    let expected = payload_len(
        u64::from(nodes),
        name_units,
        u64::from(linked),
        u64::from(groups),
    );
    if raw != expected || blocks != block_count(raw) {
        return Err(invalid("tamaño declarado incoherente"));
    }
    // Smallest and largest possible file for that payload.
    let min_len = HEADER_LEN as u64 + blocks * BLOCK_HEADER as u64 + DIGEST_LEN as u64;
    let max_len = min_len + raw;
    if file_len > MAX_FILE_BYTES || file_len < min_len || file_len > max_len {
        return Err(invalid("el tamaño del fichero no cuadra con la cabecera"));
    }
    Ok(Parsed {
        header: SavedHeader {
            meta,
            summary: SavedSummary {
                nodes,
                dirs,
                files: nodes - dirs,
                logical,
                on_disk,
                categories_on_disk,
                categories_logical,
            },
        },
        layout: Layout {
            linked_present: flags & FLAG_LINKED != 0,
            linked,
            groups,
            name_units,
            raw,
            blocks,
        },
    })
}

fn open(path: &Path) -> Result<(File, u64), PersistError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    Ok((file, len))
}

/// Reads and checks only the header of a saved scan (cheap: for the Summary at start-up). The
/// hash and the tree are checked by [`load`].
///
/// # Errors
/// [`PersistError::Io`], [`PersistError::NewerVersion`] or [`PersistError::Invalid`].
pub fn read_header(path: &Path) -> Result<SavedHeader, PersistError> {
    let (mut file, len) = open(path)?;
    let mut h = [0u8; HEADER_LEN];
    file.read_exact(&mut h).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            invalid("fichero truncado")
        } else {
            PersistError::Io(e)
        }
    })?;
    Ok(parse_header(&h, len)?.header)
}

/// Yields the payload block by block.
struct BlockReader<'a> {
    input: &'a mut HashIn,
    decompressor: Decompressor,
    left_raw: u64,
    blocks_left: u64,
    buf: Vec<u8>,
    at: usize,
    stored: Vec<u8>,
}

impl BlockReader<'_> {
    fn next_block(&mut self) -> Result<(), PersistError> {
        if self.blocks_left == 0 {
            return Err(invalid("faltan bloques"));
        }
        let mut head = [0u8; BLOCK_HEADER];
        self.input.take(&mut head)?;
        let mut f = Fields { b: &head, at: 0 };
        let raw = f.u32() as usize;
        let stored = f.u32() as usize;
        let method = f.u32();
        let expected = usize::try_from(self.left_raw.min(BLOCK_RAW as u64)).unwrap_or(BLOCK_RAW);
        if raw != expected || raw == 0 {
            return Err(invalid("bloque de tamaño inesperado"));
        }
        // Before reserving: a damaged file can declare up to 4 GiB here.
        if stored == 0 || stored > raw {
            return Err(invalid("bloque no válido"));
        }
        self.stored.resize(stored, 0);
        match method {
            METHOD_STORED if stored == raw => {
                self.input.take(&mut self.stored)?;
                std::mem::swap(&mut self.buf, &mut self.stored);
            }
            METHOD_XPRESS_HUFF if stored > 0 && stored < raw => {
                self.input.take(&mut self.stored)?;
                self.buf.resize(raw, 0);
                let n = self
                    .decompressor
                    .decompress(&self.stored, &mut self.buf)
                    .map_err(|e| invalid(e.to_string()))?;
                if n != raw {
                    return Err(invalid("bloque descomprimido de otro tamaño"));
                }
            }
            _ => return Err(invalid("bloque no válido")),
        }
        self.buf.truncate(raw);
        self.at = 0;
        self.left_raw -= raw as u64;
        self.blocks_left -= 1;
        Ok(())
    }

    fn read(&mut self, out: &mut [u8]) -> Result<(), PersistError> {
        let mut done = 0;
        while done < out.len() {
            if self.at == self.buf.len() {
                self.next_block()?;
            }
            let n = (self.buf.len() - self.at).min(out.len() - done);
            out[done..done + n].copy_from_slice(&self.buf[self.at..self.at + n]);
            self.at += n;
            done += n;
        }
        Ok(())
    }

    fn u32(&mut self) -> Result<u32, PersistError> {
        let mut b = [0u8; 4];
        self.read(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }
}

/// Reads a node record without its name.
fn node_from(rec: &[u8; NODE_RECORD]) -> Result<Node, PersistError> {
    let mut f = Fields { b: rec, at: 0 };
    let mut n = Node::EMPTY;
    n.parent = f.u32();
    n.first_child = f.u32();
    n.next_sibling = f.u32();
    n.logical = f.u64();
    n.on_disk = f.u64();
    n.name_len = f.u16();
    n.flags = NodeFlags::from_bits(f.u8());
    n.category = category_of(f.u8()).ok_or_else(|| invalid("categoría desconocida"))?;
    Ok(n)
}

/// Checks the links of the nodes: parents only point backwards (no cycles), every child list
/// holds exactly the children whose parent is that node, and nothing is linked twice.
fn check_links(nodes: &[Node]) -> Result<(), PersistError> {
    let n = nodes.len();
    let in_range = |id: u32| (id as usize) < n;
    for (i, node) in nodes.iter().enumerate() {
        if node.parent != NO_NODE && (node.parent as usize) >= i {
            return Err(invalid("un padre no precede a su hijo"));
        }
        if i == 0 && node.parent != NO_NODE {
            return Err(invalid("la raíz tiene padre"));
        }
        if !in_range(node.first_child) || !in_range(node.next_sibling) {
            return Err(invalid("enlace fuera de rango"));
        }
    }
    let mut seen = vec![false; n];
    for (p, node) in nodes.iter().enumerate() {
        let mut c = node.first_child;
        while c != 0 {
            let child = &nodes[c as usize];
            if child.parent as usize != p || seen[c as usize] {
                return Err(invalid("lista de hijos incoherente"));
            }
            seen[c as usize] = true;
            c = child.next_sibling;
        }
    }
    for (i, node) in nodes.iter().enumerate() {
        let linked = seen[i];
        if (node.parent != NO_NODE) != linked || (!linked && node.next_sibling != 0) {
            return Err(invalid("nodo fuera de la lista de su padre"));
        }
    }
    Ok(())
}

/// Reads, checks and returns the saved scan at `path`. Nothing is returned unless every check
/// passes, the hash included.
///
/// # Errors
/// [`PersistError::Io`], [`PersistError::NewerVersion`] or [`PersistError::Invalid`].
pub fn load(path: &Path) -> Result<(SavedHeader, Tree), PersistError> {
    let (file, len) = open(path)?;
    let mut input = HashIn {
        r: BufReader::with_capacity(1 << 20, file),
        hash: Sha256::new()?,
        pos: 0,
    };
    let mut h = [0u8; HEADER_LEN];
    input.take(&mut h)?;
    let Parsed { header, layout } = parse_header(&h, len)?;
    let count = header.summary.nodes as usize;
    let mut reader = BlockReader {
        input: &mut input,
        decompressor: Decompressor::new()?,
        left_raw: layout.raw,
        blocks_left: layout.blocks,
        buf: Vec::new(),
        at: 0,
        stored: Vec::new(),
    };

    // Reserve no more than the file could plausibly hold, whatever the header says.
    let mut nodes: Vec<Node> = Vec::with_capacity(count.min(usize::try_from(len).unwrap_or(0)));
    let mut rec = [0u8; NODE_RECORD];
    for _ in 0..count {
        reader.read(&mut rec)?;
        nodes.push(node_from(&rec)?);
    }
    let units: u64 = nodes.iter().map(|n| u64::from(n.name_len)).sum();
    if units != layout.name_units {
        return Err(invalid("la longitud de los nombres no cuadra"));
    }
    let mut names = NameArena::new();
    let mut name: Vec<u16> = Vec::new();
    let mut bytes: Vec<u8> = Vec::new();
    for node in &mut nodes {
        bytes.resize(usize::from(node.name_len) * 2, 0);
        reader.read(&mut bytes)?;
        name.clear();
        name.extend(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| u16::from_le_bytes(p)),
        );
        let (off, stored) = names
            .push(&name)
            .ok_or_else(|| invalid("demasiados nombres"))?;
        if stored != node.name_len {
            return Err(invalid("nombre demasiado largo"));
        }
        node.name_off = off;
    }
    let linked = if layout.linked_present {
        let mut v: Vec<(NodeId, u32)> = Vec::with_capacity((layout.linked as usize).min(count));
        for _ in 0..layout.linked {
            let node = reader.u32()?;
            let group = reader.u32()?;
            if node as usize >= count || group >= layout.groups {
                return Err(invalid("enlace duro fuera de rango"));
            }
            if v.last().is_some_and(|&(prev, _)| prev >= node) {
                return Err(invalid("enlaces duros desordenados"));
            }
            v.push((node, group));
        }
        Some(v)
    } else {
        None
    };
    let mut group_len = Vec::with_capacity((layout.groups as usize).min(count));
    for _ in 0..layout.groups {
        group_len.push(reader.u32()?);
    }
    if reader.left_raw != 0 || reader.blocks_left != 0 || reader.at != reader.buf.len() {
        return Err(invalid("sobran datos"));
    }
    drop(reader);
    if input.pos + DIGEST_LEN as u64 != len {
        return Err(invalid("sobran bytes antes del hash"));
    }
    let mut trailer = [0u8; DIGEST_LEN];
    input
        .r
        .read_exact(&mut trailer)
        .map_err(|_| invalid("falta el hash"))?;
    let HashIn { hash, .. } = input;
    if hash.finish()? != trailer {
        return Err(invalid("el hash no coincide"));
    }

    check_links(&nodes)?;
    // Totals: own bytes added up the tree (parents precede children, so one reverse pass).
    for i in (1..nodes.len()).rev() {
        let p = nodes[i].parent;
        if p != NO_NODE {
            let (l, d) = (nodes[i].logical, nodes[i].on_disk);
            let parent = &mut nodes[p as usize];
            parent.logical = parent.logical.saturating_add(l);
            parent.on_disk = parent.on_disk.saturating_add(d);
        }
    }
    let tree = Tree::from_parts(nodes, names, linked, group_len);
    if SavedSummary::of(&tree) != header.summary {
        return Err(invalid(
            "los totales de la cabecera no cuadran con el árbol",
        ));
    }
    Ok((header, tree))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::tree::{NodeInfo, TreeBuilder};

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn meta() -> ScanMeta {
        ScanMeta {
            volume_serial: 0x1234_5678_9ABC_DEF0,
            letter: 'C',
            volume_class: VolumeClass::Fixed,
            usn_journal_id: Some(42),
            last_usn: Some(-7),
            elevated: true,
            finished_at_ms: 1_764_750_000_000,
            elapsed_ms: 38_000,
            capacity: 1 << 40,
            free_bytes: 1 << 38,
        }
    }

    #[test]
    fn file_names_carry_the_serial_and_nothing_else() {
        assert_eq!(file_name(0xAB), "00000000000000AB.sws");
        assert_eq!(serial_of_file_name("00000000000000AB.sws"), Some(0xAB));
        for bad in [
            "AB.sws",
            "00000000000000AB.sws.tmp",
            "../0000000000000000.sws",
            "x.sws",
        ] {
            assert_eq!(serial_of_file_name(bad), None, "{bad}");
        }
    }

    fn small_tree() -> Tree {
        let dir = NodeInfo {
            flags: NodeFlags::DIR,
            ..NodeInfo::default()
        };
        let file = NodeInfo {
            logical: 10,
            on_disk: 4096,
            ..NodeInfo::default()
        };
        let mut b = TreeBuilder::new();
        let root = b.add(None, &w(r"C:\"), dir).unwrap();
        let a = b.add(Some(root), &w("a"), dir).unwrap();
        let bb = b.add(Some(a), &w("b"), dir).unwrap();
        b.add(Some(bb), &w("f.bin"), file).unwrap();
        b.add(Some(root), &w("g.bin"), file).unwrap();
        b.finish()
    }

    /// Writes `tree` with its node records changed by `hook`; the hash is that of the changed
    /// bytes, so only the structural checks can catch the change.
    fn forged(hook: &mut dyn FnMut(usize, &mut [u8; NODE_RECORD])) -> Result<Tree, PersistError> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file_name(1));
        save_impl(&path, &meta(), &small_tree(), None, hook).unwrap();
        load(&path).map(|(_, t)| t)
    }

    fn set_u32(rec: &mut [u8; NODE_RECORD], at: usize, v: u32) {
        rec[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    #[test]
    fn an_unchanged_forge_loads() {
        assert_eq!(forged(&mut keep_record).unwrap().len(), 5);
    }

    #[test]
    fn indices_out_of_range_are_refused() {
        for field in [0usize, 4, 8] {
            let err = forged(&mut |i, rec| {
                if i == 2 {
                    set_u32(rec, field, 999);
                }
            })
            .unwrap_err();
            assert!(matches!(err, PersistError::Invalid(_)), "{field}: {err}");
        }
    }

    #[test]
    fn a_cycle_is_refused() {
        // `a` (1) and `b` (2) parents of each other: a parent after its child.
        let err = forged(&mut |i, rec| {
            if i == 1 {
                set_u32(rec, 0, 2);
            }
        })
        .unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{err}");
        // A child list that loops back on itself.
        let err = forged(&mut |i, rec| {
            if i == 4 {
                set_u32(rec, 8, 4);
            }
        })
        .unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{err}");
    }

    #[test]
    fn a_child_list_that_disagrees_with_the_parents_is_refused() {
        // `g.bin` (4) unlinked from the root's list while it still names the root as parent.
        let err = forged(&mut |i, rec| {
            if i == 0 {
                set_u32(rec, 4, 1);
            }
        })
        .unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{err}");
    }

    #[test]
    fn an_unknown_category_is_refused() {
        let err = forged(&mut |i, rec| {
            if i == 3 {
                rec[31] = 200;
            }
        })
        .unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{err}");
    }

    #[test]
    fn sizes_that_disagree_with_the_header_are_refused() {
        let err = forged(&mut |i, rec| {
            if i == 3 {
                rec[20..28].copy_from_slice(&1u64.to_le_bytes());
            }
        })
        .unwrap_err();
        assert!(matches!(err, PersistError::Invalid(_)), "{err}");
    }

    #[test]
    fn every_volume_class_survives_the_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        for class in [
            VolumeClass::Fixed,
            VolumeClass::Removable,
            VolumeClass::RemovableWithBin,
            VolumeClass::Network,
        ] {
            let path = dir.path().join(file_name(1));
            let m = ScanMeta {
                volume_class: class,
                ..meta()
            };
            save(&path, &m, &small_tree()).unwrap();
            let (header, _) = load(&path).unwrap();
            assert_eq!(header.meta.volume_class, class);
        }
    }

    #[test]
    fn hardlink_groups_survive_the_round_trip() {
        let mut b = TreeBuilder::new();
        let root = b
            .add(
                None,
                &w(r"C:\"),
                NodeInfo {
                    flags: NodeFlags::DIR,
                    ..NodeInfo::default()
                },
            )
            .unwrap();
        let a = b
            .add(
                Some(root),
                &w("a"),
                NodeInfo {
                    logical: 5,
                    on_disk: 8,
                    ..NodeInfo::default()
                },
            )
            .unwrap();
        let c = b
            .add(
                Some(root),
                &w("c"),
                NodeInfo {
                    logical: 5,
                    on_disk: 8,
                    ..NodeInfo::default()
                },
            )
            .unwrap();
        let t = b.finish();
        let (nodes, names, _, _) = t.raw_parts();
        let t = Tree::from_parts(
            nodes.to_vec(),
            names.clone(),
            Some(vec![(a, 0), (c, 0)]),
            vec![2],
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file_name(1));
        save(&path, &meta(), &t).unwrap();
        let (header, back) = load(&path).unwrap();
        assert_eq!(header.meta, meta());
        assert!(back.links_known());
        assert_eq!(back.scan_link_group(a), Some(Some((0, 2))));
        assert_eq!(back.scan_link_group(root), Some(None));
    }
}
