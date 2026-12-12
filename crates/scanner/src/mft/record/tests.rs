#![allow(clippy::unwrap_used)]

use super::*;

/// Builds records as NTFS writes them, fixups included.
pub struct Builder {
    bytes: Vec<u8>,
    at: usize,
    last: usize,
}

impl Builder {
    pub fn new(sequence: u16, flags: u16, base: u64) -> Self {
        let mut bytes = vec![0u8; 1024];
        bytes[..4].copy_from_slice(b"FILE");
        bytes[4..6].copy_from_slice(&48u16.to_le_bytes());
        bytes[6..8].copy_from_slice(&3u16.to_le_bytes());
        bytes[16..18].copy_from_slice(&sequence.to_le_bytes());
        bytes[20..22].copy_from_slice(&56u16.to_le_bytes());
        bytes[22..24].copy_from_slice(&flags.to_le_bytes());
        bytes[32..40].copy_from_slice(&base.to_le_bytes());
        Self {
            bytes,
            at: 56,
            last: 56,
        }
    }

    fn push(&mut self, attribute: &[u8]) {
        self.bytes[self.at..self.at + attribute.len()].copy_from_slice(attribute);
        self.last = self.at;
        self.at += attribute.len();
    }

    pub fn resident(mut self, kind: u32, value: &[u8]) -> Self {
        let mut a = vec![0u8; (24 + value.len()).next_multiple_of(8)];
        let len = a.len() as u32;
        a[..4].copy_from_slice(&kind.to_le_bytes());
        a[4..8].copy_from_slice(&len.to_le_bytes());
        a[16..20].copy_from_slice(&(value.len() as u32).to_le_bytes());
        a[20..22].copy_from_slice(&24u16.to_le_bytes());
        a[24..24 + value.len()].copy_from_slice(value);
        self.push(&a);
        self
    }

    /// `sizes`: allocated, real, and the total of a stream with holes.
    pub fn outside(
        mut self,
        kind: u32,
        first: u64,
        sizes: (u64, u64, Option<u64>),
        runs: &[u8],
    ) -> Self {
        let head = 72;
        let mut a = vec![0u8; (head + runs.len()).next_multiple_of(8)];
        let len = a.len() as u32;
        a[..4].copy_from_slice(&kind.to_le_bytes());
        a[4..8].copy_from_slice(&len.to_le_bytes());
        a[8] = 1;
        if sizes.2.is_some() {
            a[12..14].copy_from_slice(&0x8000u16.to_le_bytes());
        }
        a[16..24].copy_from_slice(&first.to_le_bytes());
        a[32..34].copy_from_slice(&(head as u16).to_le_bytes());
        a[40..48].copy_from_slice(&sizes.0.to_le_bytes());
        a[48..56].copy_from_slice(&sizes.1.to_le_bytes());
        a[64..72].copy_from_slice(&sizes.2.unwrap_or(0).to_le_bytes());
        a[head..head + runs.len()].copy_from_slice(runs);
        self.push(&a);
        self
    }

    /// Gives a name to the stream added last, which has to be outside the record.
    pub fn named(mut self, stream: &str) -> Self {
        // At the end of the attribute, moving the end further.
        let start = self.last;
        let units: Vec<u8> = stream.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let len = self.at - start;
        let total = (len + units.len()).next_multiple_of(8);
        self.bytes[self.at..self.at + units.len()].copy_from_slice(&units);
        self.bytes[start + 4..start + 8].copy_from_slice(&(total as u32).to_le_bytes());
        self.bytes[start + 9] = (units.len() / 2) as u8;
        self.bytes[start + 10..start + 12].copy_from_slice(&(len as u16).to_le_bytes());
        self.at = start + total;
        self
    }

    pub fn standard(self, last_write: i64, attributes: u32) -> Self {
        let mut v = [0u8; 72];
        v[8..16].copy_from_slice(&last_write.to_le_bytes());
        v[32..36].copy_from_slice(&attributes.to_le_bytes());
        self.resident(STANDARD_INFORMATION, &v)
    }

    pub fn name(self, parent: Reference, space: u8, name: &str) -> Self {
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut v = vec![0u8; 66];
        v[..8].copy_from_slice(&parent.id().to_le_bytes());
        v[64] = units.len() as u8;
        v[65] = space;
        v.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        self.resident(FILE_NAME, &v)
    }

    /// As it is on the disk.
    pub fn build(mut self) -> Vec<u8> {
        self.bytes[self.at..self.at + 4].copy_from_slice(&END.to_le_bytes());
        let used = (self.at + 8) as u32;
        self.bytes[24..28].copy_from_slice(&used.to_le_bytes());
        self.bytes[48..50].copy_from_slice(&0xABCDu16.to_le_bytes());
        for i in 0..2 {
            let end = (i + 1) * STRIDE - 2;
            let original = [self.bytes[end], self.bytes[end + 1]];
            self.bytes[50 + 2 * i..52 + 2 * i].copy_from_slice(&original);
            self.bytes[end..end + 2].copy_from_slice(&0xABCDu16.to_le_bytes());
        }
        self.bytes
    }
}

const ROOT: Reference = Reference {
    number: 5,
    sequence: 5,
};

#[test]
fn a_reference_is_the_file_id() {
    let r = Reference::new(0x0007_0000_0000_1234);
    assert_eq!((r.number, r.sequence), (0x1234, 7));
    assert_eq!(r.id(), 0x0007_0000_0000_1234);
}

#[test]
fn fixups_are_undone_and_a_half_written_record_is_refused() {
    // Long enough to cross the end of the first 512 bytes.
    let data: Vec<u8> = (0..600u32).map(|i| (i % 251) as u8).collect();
    let disk = Builder::new(1, 1, 0).resident(DATA, &data).build();
    let mut good = disk.clone();
    assert!(fix(&mut good));
    let record = Record::parse(&good).unwrap();
    assert_eq!(
        record.attributes().next().unwrap().resident(),
        Some(&data[..])
    );

    let mut torn = disk.clone();
    torn[1022] ^= 1;
    assert!(!fix(&mut torn));
    let mut other = disk;
    other[..4].copy_from_slice(b"BAAD");
    assert!(!fix(&mut other));
    assert!(!fix(&mut []));
}

#[test]
fn every_fact_is_read() {
    let mut disk = Builder::new(3, 1, 0)
        .standard(77, 0x20)
        .name(ROOT, 2, "LONGNA~1.TXT")
        .name(ROOT, 1, "long name ñ.txt")
        .name(Reference::new(40), 0, "link")
        .resident(DATA, b"0123456789")
        .resident(REPARSE_POINT, &0x9000_001Au32.to_le_bytes())
        .build();
    assert!(fix(&mut disk));
    let record = Record::parse(&disk).unwrap();
    assert_eq!((record.sequence, record.is_dir), (3, false));
    assert_eq!(record.base, None);
    let facts: Vec<_> = record.attributes().filter_map(|a| a.fact()).collect();
    let name: Vec<u8> = "long name ñ.txt"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(facts.len(), 5, "without the DOS name: {facts:?}");
    assert_eq!(
        facts[0],
        Fact::Standard {
            last_write: 77,
            attributes: 0x20
        }
    );
    assert_eq!(
        facts[1],
        Fact::Name {
            parent: ROOT,
            name: &name
        }
    );
    assert!(matches!(facts[2], Fact::Name { parent, .. } if parent.number == 40));
    assert_eq!(
        facts[3],
        Fact::Size {
            logical: 10,
            allocated: 16
        }
    );
    assert_eq!(facts[4], Fact::ReparseTag(0x9000_001A));
}

#[test]
fn sizes_of_contents_outside_the_record() {
    let size = |sizes, first| {
        let mut disk = Builder::new(1, 1, 0)
            .outside(DATA, first, sizes, &[0x11, 2, 9, 0])
            .build();
        assert!(fix(&mut disk));
        let record = Record::parse(&disk).unwrap();
        match record.attributes().next().unwrap().fact() {
            Some(Fact::Size { logical, allocated }) => Some((logical, allocated)),
            _ => None,
        }
    };
    let expect = |logical, allocated| Some((logical, allocated));
    assert_eq!(size((8192, 5000, None), 0), expect(5000, 8192));
    // Sparse or compressed: what it takes, not what it would take.
    assert_eq!(
        size((1 << 20, 1 << 20, Some(4096)), 0),
        expect(1 << 20, 4096)
    );
    // The rest of a stream repeats no sizes.
    assert_eq!(size((8192, 5000, None), 2), None);
}

#[test]
fn run_lists() {
    let run = |cluster, clusters| Run { cluster, clusters };
    // 0x300 clusters at 0x10000, then 16 clusters 0x20 before that, then one after.
    let list = [
        0x32, 0x00, 0x03, 0x00, 0x00, 0x01, 0x11, 0x10, 0xE0, 0x11, 0x01, 0x50, 0,
    ];
    assert_eq!(
        runs(&list),
        Some(vec![run(0x10000, 0x300), run(0xFFE0, 16), run(0x10030, 1)])
    );
    assert_eq!(runs(&[0]), Some(vec![]));
    for bad in [
        &[][..],
        &[0x11, 1],
        &[0x11, 1, 5],
        &[0x01, 1, 0],
        &[0x10, 1, 0],
        &[0x11, 0, 5, 0],
        &[0x11, 1, 0xFF, 0],
        &[
            0x99, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0,
        ],
    ] {
        assert_eq!(runs(bad), None, "{bad:x?}");
    }
}

#[test]
fn the_attribute_list_names_each_record_once() {
    let entry = |number: u64| {
        let mut e = vec![0u8; 32];
        e[..4].copy_from_slice(&DATA.to_le_bytes());
        e[4..6].copy_from_slice(&32u16.to_le_bytes());
        e[16..24].copy_from_slice(&number.to_le_bytes());
        e
    };
    let list = [entry(7), entry(9), entry(7)].concat();
    let numbers = |list: &[u8]| {
        listed_records(list)
            .iter()
            .map(|r| r.number)
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers(&list), [7, 9]);
    assert_eq!(numbers(&list[..40]), [7]);
    let mut endless = entry(7);
    endless[4] = 0;
    assert_eq!(numbers(&endless), [7]);
}

/// Whatever is on the disk, parsing ends and does not panic.
#[test]
fn damaged_records_do_not_panic() {
    let disk = Builder::new(1, 1, 0)
        .standard(1, 0)
        .name(ROOT, 1, "a name")
        .outside(DATA, 0, (4096, 10, None), &[0x11, 1, 9, 0])
        .outside(REPARSE_POINT, 0, (4096, 10, None), &[0x11, 1, 9, 0])
        .build();
    let parse = |bytes: &[u8]| {
        if let Some(record) = Record::parse(bytes) {
            for a in record.attributes() {
                let _ = (a.fact(), a.runs(), a.resident(), a.outside_size());
            }
        }
    };
    for at in 0..disk.len() {
        for value in [0, 1, 0x7F, 0x80, 0xFF] {
            let mut bad = disk.clone();
            bad[at] = value;
            parse(&bad);
            if fix(&mut bad) {
                parse(&bad);
            }
        }
    }
    for len in 0..disk.len() {
        parse(&disk[..len]);
        let _ = fix(&mut disk[..len].to_vec());
    }
}
