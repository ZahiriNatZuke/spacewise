//! Reads the whole `$MFT` from the volume and gives the entries of each folder.
//!
//! The `$MFT` is one file with one record per file or folder of the volume: its name or names
//! (each with the folder it is in), sizes, dates and attributes. Reading it from start to end in
//! large blocks takes seconds where opening each folder takes minutes.
//!
//! The disk may be behind what Windows has in memory. The journal names what changed in the last
//! minutes, and those records (and any read half-written) are asked to Windows one by one.

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use rayon::prelude::*;

use super::record::{self, Fact, Record, Reference, Run};
use super::{DirListing, parse_usn};
use crate::cancel::CancelToken;
use crate::entry::{NO_PARENT, RawEntry};
use crate::ffi::dir::{self, FileNow};
use crate::ffi::volume::{
    MAX_CLUSTER_BYTES, NtfsData, PageBuffer, RawVolume, VolumeHandle, Waiter,
};
use crate::reparse::{
    self, ATTR_DIRECTORY, ATTR_RECALL_ON_DATA_ACCESS, ATTR_RECALL_ON_OPEN, ATTR_REPARSE_POINT,
    Decision,
};
use crate::sizing::ATTR_SPARSE;

/// Bytes of the `$MFT` read and parsed at a time by each thread. Not less than the largest
/// cluster [`VolumeHandle::ntfs_data`] accepts, so that every block starts in a cluster.
const BLOCK_BYTES: usize = MAX_CLUSTER_BYTES;
/// Record of the root folder.
const ROOT: usize = 5;
/// The records before this one are the files of NTFS itself, which no listing shows.
const FIRST_USER_RECORD: usize = 16;
/// Windows writes what it has pending within seconds, or a few minutes when there is a lot: older
/// changes are on the disk.
const RECENT: Duration = Duration::from_secs(10 * 60);
/// More unreadable records than this are not records half-written: the disk is encrypted.
const MAX_TORN: usize = 10_000;
/// NTFS does not let an attribute list grow past this.
const MAX_LIST: u64 = 256 * 1024;
/// End of the journal searched for recent changes.
const RECENT_BYTES: i64 = 64 << 20;
/// Space for one file record and the header Windows puts before it.
const RECORD_WORDS: usize = 4096 / 8 + 2;

const IN_USE: u8 = 1;
const DIR: u8 = 2;
/// Asked to Windows after the read from the disk: what the disk said of it is void.
const REFRESHED: u8 = 4;
/// Already in the list of folders.
const LISTED: u8 = 8;

/// What is kept of a file or folder.
#[derive(Debug, Clone, Copy, Default)]
struct Node {
    logical: u64,
    allocated: u64,
    last_write: i64,
    attributes: u32,
    sequence: u16,
    flags: u8,
}

/// One name of a file or folder, inside one folder.
#[derive(Debug, Clone, Copy)]
struct Name {
    parent: u32,
    node: u32,
    /// Into the names of its block, and later into [`Index::units`].
    at: u32,
    parent_sequence: u16,
    sequence: u16,
    len: u8,
}

/// What a block of records says, apart from its nodes.
#[derive(Debug, Default)]
struct Facts {
    names: Vec<Name>,
    units: Vec<u16>,
    /// From records that continue another one.
    sizes: Vec<(Reference, u64, u64)>,
    tags: Vec<(Reference, u32)>,
    /// Tags still to be read, in this cluster.
    far_tags: Vec<(Reference, u64)>,
    /// Records to ask again.
    torn: Vec<u64>,
}

impl Facts {
    /// Adds a record; `node` is the place of `number`, untouched when the record continues
    /// another one.
    fn add(&mut self, number: u64, record: &Record<'_>, node: &mut Node) {
        let owner = record.base.unwrap_or(Reference {
            number,
            sequence: record.sequence,
        });
        if record.base.is_none() {
            node.sequence = record.sequence;
            node.flags |= IN_USE | if record.is_dir { DIR } else { 0 };
        }
        for fact in record.attributes().filter_map(|a| a.fact()) {
            match fact {
                Fact::Standard {
                    last_write,
                    attributes,
                } => {
                    if record.base.is_none() {
                        node.last_write = last_write;
                        node.attributes = attributes;
                    }
                }
                Fact::Name { parent, name } => {
                    let units = name.as_chunks::<2>().0.iter();
                    self.name(owner, parent, units.map(|c| u16::from_le_bytes(*c)));
                }
                Fact::Size { logical, allocated } => {
                    if record.base.is_none() {
                        node.logical = logical;
                        node.allocated = node.allocated.saturating_add(allocated);
                    } else {
                        self.sizes.push((owner, logical, allocated));
                    }
                }
                Fact::Packed { allocated } => {
                    if record.base.is_none() {
                        node.allocated = node.allocated.saturating_add(allocated);
                    } else {
                        self.sizes.push((owner, 0, allocated));
                    }
                }
                Fact::ReparseTag(tag) => self.tags.push((owner, tag)),
                Fact::ReparseAt { cluster } => self.far_tags.push((owner, cluster)),
            }
        }
    }
}

impl Facts {
    /// Adds a file or folder from its base record and, for what may be out of it, from `now`.
    fn add_open(&mut self, owner: Reference, record: &Record<'_>, now: &FileNow, node: &mut Node) {
        // Windows hides the tag of the files it compressed; the record has it.
        let mut tag = now.reparse_tag;
        for fact in record.attributes().filter_map(|a| a.fact()) {
            match fact {
                Fact::Standard {
                    last_write,
                    attributes,
                } => {
                    node.last_write = last_write;
                    node.attributes = attributes;
                }
                Fact::ReparseTag(inside) if tag == 0 => tag = inside,
                _ => {}
            }
        }
        node.sequence = record.sequence;
        node.flags |= IN_USE | if record.is_dir { DIR } else { 0 };
        node.logical = now.logical;
        node.allocated = now.allocated;
        if tag != 0 {
            self.tags.push((owner, tag));
        }
        for link in &now.links {
            self.name(
                owner,
                Reference::new(link.parent),
                link.name.iter().copied(),
            );
        }
    }

    fn name(
        &mut self,
        owner: Reference,
        parent: Reference,
        units: impl ExactSizeIterator<Item = u16>,
    ) {
        if let (Ok(node), Ok(parent_number), Ok(at), Ok(len)) = (
            u32::try_from(owner.number),
            u32::try_from(parent.number),
            u32::try_from(self.units.len()),
            u8::try_from(units.len()),
        ) {
            self.units.extend(units);
            self.names.push(Name {
                parent: parent_number,
                node,
                at,
                parent_sequence: parent.sequence,
                sequence: owner.sequence,
                len,
            });
        }
    }
}

/// Every file and folder of a volume.
#[derive(Debug, Default)]
pub struct Index {
    nodes: Vec<Node>,
    names: Vec<Name>,
    units: Vec<u16>,
    tags: HashMap<u64, u32>,
    /// Names of each folder: `children[starts[n]..starts[n + 1]]` are positions in `names`.
    starts: Vec<u32>,
    children: Vec<u32>,
    not_from_disk: Option<String>,
}

impl Index {
    /// Reads the index of a volume. `None` when cancelled.
    ///
    /// # Errors
    /// The volume is not NTFS, it cannot be opened (it needs admin) or read.
    pub fn read(letter: char, cancel: &CancelToken) -> io::Result<Option<Self>> {
        let volume = VolumeHandle::open_volume(letter)?;
        let shape = volume.ntfs_data()?;
        let reason = match Self::read_disk(&volume, shape, cancel) {
            Ok(done) => return Ok(done),
            Err(e) => e.to_string(),
        };
        let raw = RawVolume::open(letter)?;
        let source = Source {
            volume: &volume,
            raw: &raw,
            shape,
            up_to_date: true,
        };
        Ok(Self::read_from(&source, cancel)?.map(|index| Self {
            not_from_disk: Some(reason),
            ..index
        }))
    }

    /// Reads the index from the disk, without making Windows write what it has pending. Any error
    /// means that the volume has to be read instead.
    fn read_disk(
        volume: &VolumeHandle,
        shape: NtfsData,
        cancel: &CancelToken,
    ) -> io::Result<Option<Self>> {
        // What the disk lacks has to be known, and now: reading it would be for nothing.
        recent_changes(volume)?;
        let raw = RawVolume::open_disk(volume)?
            .ok_or_else(|| io::Error::other("the volume is not one piece of a disk"))?;
        let source = Source {
            volume,
            raw: &raw,
            shape,
            up_to_date: false,
        };
        Self::read_from(&source, cancel)
    }

    /// Why it was read through the volume, which is slower, and not from the disk.
    #[must_use]
    pub fn not_from_disk(&self) -> Option<&str> {
        self.not_from_disk.as_deref()
    }

    fn read_from(source: &Source<'_>, cancel: &CancelToken) -> io::Result<Option<Self>> {
        let map = MftMap::new(source)?;
        let mut index = Self::default();
        let Some(mut on_disk) = index.read_blocks(source.raw, &map, cancel)? else {
            return Ok(None);
        };
        let mut again = match recent_changes(source.volume) {
            Ok(recent) => recent,
            Err(_) if source.up_to_date => HashSet::new(),
            Err(e) => return Err(e),
        };
        let torn = on_disk.iter().map(|f| f.torn.len()).sum::<usize>();
        if torn > MAX_TORN && !source.up_to_date {
            return Err(io::Error::other("the disk does not hold a readable MFT"));
        }
        again.extend(on_disk.iter_mut().flat_map(|f| std::mem::take(&mut f.torn)));
        let Some(asked) = index.ask_again(source, again, cancel) else {
            return Ok(None);
        };
        index.join(on_disk, asked, |cluster| {
            let mut buffer = PageBuffer::new(1);
            let bytes = buffer.bytes_mut();
            let at = offset(cluster, source.shape).ok()?;
            source
                .raw
                .read_at(&mut Waiter::new().ok()?, at, bytes)
                .ok()?;
            bytes.first_chunk().map(|b| u32::from_le_bytes(*b))
        })?;
        index.group();
        Ok((!cancel.is_cancelled()).then_some(index))
    }

    /// Reads and parses every block. `None` when cancelled.
    fn read_blocks(
        &mut self,
        raw: &RawVolume,
        map: &MftMap,
        cancel: &CancelToken,
    ) -> io::Result<Option<Vec<Facts>>> {
        let record_bytes = map.shape.record_bytes;
        let per_block = BLOCK_BYTES / record_bytes;
        self.nodes = vec![Node::default(); map.records()?];
        let blocks = Mutex::new(self.nodes.chunks_mut(per_block).enumerate());
        // One buffer per thread, which takes blocks until there are none left.
        let worker = || -> io::Result<Vec<Facts>> {
            let mut waiter = Waiter::new()?;
            let mut buffer = PageBuffer::new(BLOCK_BYTES);
            let mut out = Vec::new();
            while !cancel.is_cancelled() {
                let next = blocks.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some((block, nodes)) = next else { break };
                if !map.any_used(block * per_block, nodes.len()) {
                    continue;
                }
                let wanted = nodes.len() * record_bytes;
                let bytes = buffer.bytes_mut();
                map.read(
                    raw,
                    &mut waiter,
                    (block * BLOCK_BYTES) as u64,
                    wanted,
                    bytes,
                )?;
                let first = (block * per_block) as u64;
                out.push(parse_block(bytes, record_bytes, first, nodes));
            }
            Ok(out)
        };
        let done = rayon::broadcast(|_| worker())
            .into_iter()
            .collect::<io::Result<Vec<_>>>()?;
        let facts = done.into_iter().flatten().collect();
        Ok((!cancel.is_cancelled()).then_some(facts))
    }

    /// Asks Windows for the records `numbers` and puts them in place of what the disk said.
    /// `None` when cancelled.
    fn ask_again(
        &mut self,
        source: &Source<'_>,
        numbers: HashSet<u64>,
        cancel: &CancelToken,
    ) -> Option<Vec<Facts>> {
        /// Records created while the disk was being read can be past the end it had.
        const GROWTH: usize = 1 << 20;
        let limit = (self.nodes.len() + GROWTH) as u64;
        let mut out = Vec::new();
        let mut asked = HashSet::new();
        let mut pending: Vec<u64> = numbers.into_iter().collect();
        while !pending.is_empty() {
            pending.retain(|&n| n < limit && asked.insert(n));
            pending.sort_unstable();
            let answers: Vec<Answers> = pending
                .par_chunks(256)
                .map(|chunk| {
                    let mut answers = Answers::default();
                    for &number in chunk {
                        if cancel.is_cancelled() {
                            break;
                        }
                        answers.ask(source, number);
                    }
                    answers
                })
                .collect();
            if cancel.is_cancelled() {
                return None;
            }
            pending.clear();
            for a in answers {
                for (number, mut node) in a.nodes {
                    let at = usize::try_from(number).unwrap_or(usize::MAX);
                    if at >= self.nodes.len() {
                        self.nodes.resize(at + 1, Node::default());
                    }
                    node.flags |= REFRESHED;
                    if let Some(slot) = self.nodes.get_mut(at) {
                        *slot = node;
                    }
                }
                pending.extend(a.owners);
                out.push(a.facts);
            }
        }
        Some(out)
    }

    /// The node `reference` names, unless its record is free or of another file by now.
    fn node(&self, reference: Reference) -> Option<&Node> {
        self.nodes
            .get(usize::try_from(reference.number).ok()?)
            .filter(|n| n.flags & IN_USE != 0 && n.sequence == reference.sequence)
    }

    /// Puts together what the blocks say. `on_disk` is void for the records asked again.
    fn join(
        &mut self,
        on_disk: Vec<Facts>,
        asked: Vec<Facts>,
        tag_at: impl Fn(u64) -> Option<u32>,
    ) -> io::Result<()> {
        let all = || on_disk.iter().chain(&asked);
        let units = all().map(|f| f.units.len()).sum::<usize>();
        let names = all().map(|f| f.names.len()).sum::<usize>();
        if u32::try_from(units).is_err() || u32::try_from(names).is_err() {
            return Err(io::Error::other("too many names in the MFT"));
        }
        self.units.reserve_exact(units);
        self.names.reserve_exact(names);
        let void = on_disk.len();
        for (i, f) in on_disk.into_iter().chain(asked).enumerate() {
            let on_disk = i < void;
            let valid = |index: &Self, r: Reference| {
                index
                    .node(r)
                    .is_some_and(|n| !on_disk || n.flags & REFRESHED == 0)
            };
            for (owner, logical, allocated) in f.sizes {
                if valid(self, owner)
                    && let Ok(at) = usize::try_from(owner.number)
                    && let Some(node) = self.nodes.get_mut(at)
                {
                    // A file has at most one of each: its length, and what one or two streams take.
                    node.logical = node.logical.max(logical);
                    node.allocated = node.allocated.saturating_add(allocated);
                }
            }
            for (owner, tag) in f.tags {
                if valid(self, owner) {
                    self.tags.insert(owner.number, tag);
                }
            }
            for (owner, cluster) in f.far_tags {
                if valid(self, owner)
                    && let Some(tag) = tag_at(cluster)
                {
                    self.tags.insert(owner.number, tag);
                }
            }
            let base = u32::try_from(self.units.len()).unwrap_or(u32::MAX);
            for mut name in f.names {
                let parent = Reference {
                    number: name.parent.into(),
                    sequence: name.parent_sequence,
                };
                let owner = Reference {
                    number: name.node.into(),
                    sequence: name.sequence,
                };
                if name.node as usize >= FIRST_USER_RECORD
                    && valid(self, owner)
                    && self.node(parent).is_some_and(|p| p.flags & DIR != 0)
                {
                    name.at = name.at.saturating_add(base);
                    self.names.push(name);
                }
            }
            self.units.extend_from_slice(&f.units);
        }
        Ok(())
    }

    /// Sorts the names by folder.
    fn group(&mut self) {
        let mut starts = vec![0u32; self.nodes.len() + 1];
        for name in &self.names {
            if let Some(n) = starts.get_mut(name.parent as usize + 1) {
                *n += 1;
            }
        }
        let mut sum = 0;
        for n in &mut starts {
            sum += *n;
            *n = sum;
        }
        let mut next = starts.clone();
        let mut children = vec![0u32; self.names.len()];
        for (i, name) in (0u32..).zip(&self.names) {
            if let Some(at) = next.get_mut(name.parent as usize) {
                if let Some(slot) = children.get_mut(*at as usize) {
                    *slot = i;
                }
                *at += 1;
            }
        }
        self.starts = starts;
        self.children = children;
    }

    fn names_in(&self, folder: usize) -> impl Iterator<Item = &Name> {
        let at = |i: usize| self.starts.get(i).map_or(0, |&n| n as usize);
        self.children
            .get(at(folder)..at(folder + 1))
            .unwrap_or(&[])
            .iter()
            .filter_map(|&i| self.names.get(i as usize))
    }

    /// Attributes and reparse tag, as a folder listing gives them.
    fn attributes(&self, number: u32, node: &Node) -> (u32, u32) {
        // In the record this bit means «has extended attributes».
        let mut attributes = node.attributes & !(ATTR_RECALL_ON_OPEN | ATTR_DIRECTORY);
        if node.flags & DIR != 0 {
            attributes |= ATTR_DIRECTORY;
        }
        let tag = if attributes & ATTR_REPARSE_POINT == 0 {
            0
        } else {
            self.tags.get(&number.into()).copied().unwrap_or(0)
        };
        if tag == reparse::TAG_WOF {
            return (attributes & !(ATTR_REPARSE_POINT | ATTR_SPARSE), 0);
        }
        // The driver of cloud files adds this one when a folder is listed.
        if node.flags & DIR == 0
            && reparse::is_cloud(tag)
            && node.allocated == 0
            && node.logical > 0
        {
            attributes |= ATTR_RECALL_ON_DATA_ACCESS;
        }
        (attributes, tag)
    }

    /// Folders a scan enters, parents always before their children.
    fn folders(&mut self) -> Vec<u32> {
        let mut order = vec![ROOT as u32];
        let mut at = 0;
        while let Some(&folder) = order.get(at) {
            at += 1;
            let below: Vec<u32> = self
                .names_in(folder as usize)
                .filter_map(|name| {
                    let node = self.nodes.get(name.node as usize)?;
                    let (attributes, tag) = self.attributes(name.node, node);
                    (node.flags & DIR != 0
                        && node.flags & LISTED == 0
                        && reparse::decide(attributes, tag) == Decision::Enter)
                        .then_some(name.node)
                })
                .collect();
            for number in below {
                // Only a damaged volume has a folder in two places; it would never end.
                if let Some(node) = self.nodes.get_mut(number as usize)
                    && node.flags & LISTED == 0
                {
                    node.flags |= LISTED;
                    order.push(number);
                }
            }
        }
        order
    }

    fn listing(&self, folder: u32) -> DirListing {
        let id = |number: u32| {
            let sequence = self.nodes.get(number as usize).map_or(0, |n| n.sequence);
            Reference {
                number: number.into(),
                sequence,
            }
            .id()
        };
        let mut listing = DirListing {
            dir: id(folder),
            ..DirListing::default()
        };
        for name in self.names_in(folder as usize) {
            let Some(node) = self.nodes.get(name.node as usize) else {
                continue;
            };
            let start = name.at as usize;
            let units = self
                .units
                .get(start..start + usize::from(name.len))
                .unwrap_or(&[]);
            let (attributes, tag) = self.attributes(name.node, node);
            let at = u32::try_from(listing.names.len()).unwrap_or(u32::MAX);
            let mut e = RawEntry::new(NO_PARENT, at, name.len.into(), attributes);
            e.reparse_tag = tag;
            if node.flags & DIR == 0 {
                e.logical_size = node.logical;
                e.allocation_size = node.allocated;
            }
            e.last_write = node.last_write;
            e.set_file_id(id(name.node).into());
            listing.names.extend_from_slice(units);
            listing.entries.push(e);
        }
        listing
    }

    /// Gives the listing of every folder to `emit`, parents first. Stops when `emit` returns
    /// `false` or the token is cancelled; returns whether it got to the end.
    pub fn send(mut self, cancel: &CancelToken, emit: &mut dyn FnMut(DirListing) -> bool) -> bool {
        /// Folders prepared in parallel before they are sent in order.
        const CHUNK: usize = 4096;
        for chunk in self.folders().chunks(CHUNK) {
            if cancel.is_cancelled() {
                return false;
            }
            let listings: Vec<DirListing> = chunk.par_iter().map(|&f| self.listing(f)).collect();
            for listing in listings {
                if !emit(listing) {
                    return false;
                }
            }
        }
        true
    }
}

/// Parses the records of `bytes`, the first one being `first`, into `nodes`.
fn parse_block(bytes: &mut [u8], record_bytes: usize, first: u64, nodes: &mut [Node]) -> Facts {
    let mut facts = Facts::default();
    for ((number, node), raw) in (first..)
        .zip(nodes)
        .zip(bytes.chunks_exact_mut(record_bytes))
    {
        // A record never used is all zeros.
        if raw.iter().take(4).all(|&b| b == 0) {
            continue;
        }
        if !record::fix(raw) {
            facts.torn.push(number);
        } else if let Some(record) = Record::parse(raw) {
            facts.add(number, &record, node);
        }
    }
    facts
}

/// The two ways to ask an open volume.
struct Source<'a> {
    /// Control codes.
    volume: &'a VolumeHandle,
    /// Clusters.
    raw: &'a RawVolume,
    shape: NtfsData,
    /// `raw` has every change made before it was open.
    up_to_date: bool,
}

/// Answers of Windows about some records.
#[derive(Debug, Default)]
struct Answers {
    nodes: Vec<(u64, Node)>,
    facts: Facts,
    /// The record continues this other one: that is the one to ask.
    owners: Vec<u64>,
}

impl Answers {
    /// A record that cannot be read counts as free: one damaged record does not stop the scan.
    fn ask(&mut self, source: &Source<'_>, number: u64) {
        let mut node = Node::default();
        let mut words = [0u64; RECORD_WORDS];
        let record = source
            .volume
            .file_record(number, &mut words)
            .ok()
            .flatten()
            .and_then(Record::parse);
        if let Some(record) = record {
            if let Some(owner) = record.base {
                self.owners.push(owner.number);
            } else if record.has_parts_outside() {
                let reference = Reference {
                    number,
                    sequence: record.sequence,
                };
                // Those parts may not be on the disk yet. Windows gives what they say, unless the
                // file cannot be opened: then what the disk has of it is the best there is.
                let Ok(now) = source.volume.file_now(reference.id()) else {
                    return;
                };
                self.facts.add_open(reference, &record, &now, &mut node);
            } else {
                let facts = &mut self.facts;
                let _ = with_extensions(source, number, &mut |at, record| {
                    facts.add(at, record, &mut node);
                });
            }
        }
        self.nodes.push((number, node));
    }
}

/// Gives `each` the record `number` and, when its attributes do not fit in it, the others that
/// its `$ATTRIBUTE_LIST` names.
fn with_extensions(
    source: &Source<'_>,
    number: u64,
    each: &mut dyn FnMut(u64, &Record<'_>),
) -> io::Result<()> {
    let mut words = [0u64; RECORD_WORDS];
    let Some(record) = source
        .volume
        .file_record(number, &mut words)?
        .and_then(Record::parse)
    else {
        return Ok(());
    };
    each(number, &record);
    let Some(list) = record
        .attributes()
        .find(|a| a.kind == record::ATTRIBUTE_LIST)
    else {
        return Ok(());
    };
    let far;
    let list = if let Some(inside) = list.resident() {
        inside
    } else {
        far = read_stream(
            source,
            &list.runs().map(|r| r.1).unwrap_or_default(),
            list.outside_size().unwrap_or(0),
            MAX_LIST,
        )?;
        &far
    };
    let owner = Reference {
        number,
        sequence: record.sequence,
    };
    for other in record::listed_records(list) {
        let mut words = [0u64; RECORD_WORDS];
        if other.number != number
            && let Some(extension) = source
                .volume
                .file_record(other.number, &mut words)?
                .and_then(Record::parse)
            && extension.base == Some(owner)
        {
            each(other.number, &extension);
        }
    }
    Ok(())
}

/// Contents of a stream outside its record, which cannot be longer than `max`.
fn read_stream(source: &Source<'_>, runs: &[Run], len: u64, max: u64) -> io::Result<Vec<u8>> {
    if len > max {
        return Err(io::Error::other("damaged MFT: stream too long"));
    }
    let shape = source.shape;
    let mut waiter = Waiter::new()?;
    let mut out = Vec::new();
    for run in runs {
        let bytes = run.clusters.saturating_mul(shape.cluster_bytes);
        // Whole clusters, and only those the contents reach.
        let left = len
            .saturating_sub(out.len() as u64)
            .next_multiple_of(shape.cluster_bytes);
        let wanted = usize::try_from(bytes.min(left)).unwrap_or(0);
        if wanted == 0 {
            break;
        }
        let mut buffer = PageBuffer::new(wanted);
        let part = buffer.bytes_mut().get_mut(..wanted).unwrap_or(&mut []);
        source
            .raw
            .read_at(&mut waiter, offset(run.cluster, shape)?, part)?;
        out.extend_from_slice(part);
    }
    out.truncate(usize::try_from(len).unwrap_or(0));
    Ok(out)
}

/// Byte of the volume where a cluster starts.
fn offset(cluster: u64, shape: NtfsData) -> io::Result<u64> {
    cluster
        .checked_mul(shape.cluster_bytes)
        .ok_or_else(|| io::Error::other("cluster out of the volume"))
}

/// Where the `$MFT` is on the disk.
#[derive(Debug)]
struct MftMap {
    shape: NtfsData,
    /// In order, without holes, from its first byte.
    runs: Vec<Run>,
    /// One bit per record, set when it is in use. Records past its end count as used.
    used: Vec<u8>,
}

/// Pieces of a stream: the first cluster each one covers and its runs.
type Parts = Vec<(u64, Vec<Run>)>;

impl MftMap {
    fn new(source: &Source<'_>) -> io::Result<Self> {
        let shape = source.shape;
        let (mut data, mut bitmap) = (Parts::new(), Parts::new());
        let (mut used, mut used_bytes) = (Vec::new(), 0);
        with_extensions(source, 0, &mut |_, record| {
            for a in record.attributes().filter(record::Attribute::unnamed) {
                match a.kind {
                    record::DATA => data.extend(a.runs()),
                    record::BITMAP => {
                        used.extend_from_slice(a.resident().unwrap_or(&[]));
                        used_bytes += a.outside_size().unwrap_or(0);
                        bitmap.extend(a.runs());
                    }
                    _ => {}
                }
            }
        })?;
        let runs = in_order(data)
            .filter(|(_, clusters)| clusters.saturating_mul(shape.cluster_bytes) >= shape.mft_bytes)
            .ok_or_else(|| io::Error::other("the MFT cannot be located"))?
            .0;
        if let Some((runs, _)) = in_order(bitmap)
            && !runs.is_empty()
        {
            // It grows ahead of the MFT, but never to this.
            let max = shape.mft_bytes / shape.record_bytes as u64 / 4 + (1 << 20);
            used = read_stream(source, &runs, used_bytes, max)?;
        }
        let map = Self { shape, runs, used };
        // An encrypted volume read from its disk is noticed here, before reading all of it.
        let cluster = usize::try_from(shape.cluster_bytes.max(4096)).unwrap_or(BLOCK_BYTES);
        let mut buffer = PageBuffer::new(cluster);
        let bytes = buffer.bytes_mut();
        map.read(source.raw, &mut Waiter::new()?, 0, cluster, bytes)?;
        if !bytes.get_mut(..shape.record_bytes).is_some_and(record::fix) {
            return Err(io::Error::other("the MFT is not where it should be"));
        }
        Ok(map)
    }

    /// Whether any of the `count` records from `first` (a multiple of 8) may be in use. A volume
    /// that had many more files keeps the records: reading them would be for nothing.
    fn any_used(&self, first: usize, count: usize) -> bool {
        self.used
            .get(first / 8..(first + count).div_ceil(8))
            .is_none_or(|bits| bits.iter().any(|&b| b != 0))
    }

    fn records(&self) -> io::Result<usize> {
        u32::try_from(self.shape.mft_bytes / self.shape.record_bytes as u64)
            .map(|n| n as usize)
            .map_err(|_| io::Error::other("too many records in the MFT"))
    }

    /// Pieces of the volume, as `(byte, length)`, that hold `len` bytes of the `$MFT` from byte
    /// `at`, which is the start of a cluster. The last one is rounded up to a whole cluster.
    fn pieces(&self, at: u64, len: usize) -> io::Result<Vec<(u64, usize)>> {
        let size = self.shape.cluster_bytes;
        let mut skip = at / size;
        let mut left = (len as u64).div_ceil(size);
        let mut out = Vec::new();
        for run in &self.runs {
            if left == 0 {
                break;
            }
            if skip >= run.clusters {
                skip -= run.clusters;
                continue;
            }
            let clusters = (run.clusters - skip).min(left);
            out.push((
                offset(run.cluster.saturating_add(skip), self.shape)?,
                usize::try_from(clusters * size).unwrap_or(usize::MAX),
            ));
            skip = 0;
            left -= clusters;
        }
        if left == 0 {
            Ok(out)
        } else {
            Err(io::Error::other("read past the end of the MFT"))
        }
    }

    fn read(
        &self,
        raw: &RawVolume,
        waiter: &mut Waiter,
        at: u64,
        len: usize,
        out: &mut [u8],
    ) -> io::Result<()> {
        let mut out = out;
        for (from, len) in self.pieces(at, len)? {
            let (part, rest) = out
                .split_at_mut_checked(len)
                .ok_or_else(|| io::Error::other("block too long"))?;
            raw.read_at(waiter, from, part)?;
            out = rest;
        }
        Ok(())
    }
}

/// Joins the pieces of a stream: its runs and how many clusters they are. `None` when one is
/// missing.
fn in_order(mut parts: Parts) -> Option<(Vec<Run>, u64)> {
    parts.sort_unstable_by_key(|p| p.0);
    let mut runs = Vec::new();
    let mut clusters = 0u64;
    for (first, part) in parts {
        if first != clusters {
            return None;
        }
        for run in part {
            clusters = clusters.checked_add(run.clusters)?;
            runs.push(run);
        }
    }
    Some((runs, clusters))
}

/// Records of the files and folders that changed in the last minutes. An error when the journal
/// does not tell them all: there is none, it was just created or there are too many.
fn recent_changes(volume: &VolumeHandle) -> io::Result<HashSet<u64>> {
    /// 100 ns units between 1601 and 1970.
    const UNIX_EPOCH: i64 = 116_444_736_000_000_000;
    const PAGE: i64 = 4096;
    let mut out = HashSet::new();
    let journal = volume.query_journal()?;
    let since = SystemTime::now()
        .checked_sub(RECENT)
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_nanos() / 100).ok())
        .map_or(0, |t| t + UNIX_EPOCH);
    // No record crosses a page of the journal, so one starts at each page.
    let mut at = ((journal.next_usn - RECENT_BYTES) & !(PAGE - 1)).max(journal.first_usn);
    let mut buffer = vec![0u64; 1 << 17];
    let mut reaches = false;
    while at < journal.next_usn {
        let n = volume.read_journal(journal.journal_id, at, &mut buffer)?;
        let (next, records) = parse_usn(dir::as_bytes(&buffer).get(..n).unwrap_or(&[]))?;
        reaches |= records.first().is_some_and(|r| r.time < since);
        for r in records.iter().filter(|r| r.time >= since) {
            out.insert(Reference::new(r.file_id).number);
            out.insert(Reference::new(r.parent_id).number);
        }
        if next.cast_signed() <= at {
            break;
        }
        at = next.cast_signed();
    }
    if reaches {
        Ok(out)
    } else {
        Err(io::Error::other("the journal does not go back far enough"))
    }
}

#[cfg(test)]
mod tests;
