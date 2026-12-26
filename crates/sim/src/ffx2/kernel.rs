//! The kernel's tables (`battle/kernel/*.bin`): ranges of records by their ids, and each range's texts after its records.

use aerugo_vfs::{Language, Vfs};

/// A table of the kernel's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    data: Vec<u8>,
}

/// A stretch of ids: the first and the last, a record's size, the records' and where they start.
struct Range {
    first: usize,
    last: usize,
    record: usize,
    records: usize,
    at: usize,
}

impl Table {
    pub fn read(vfs: &Vfs, lang: Language, name: &str) -> Option<Table> {
        let path = format!("ffx_ps2/ffx2/master/jppc/battle/kernel/{name}.bin");
        let data = vfs.read_localized(&path, lang).map_err(|e| log::error!("GAP: {path}: {e}")).ok()?;
        Some(Table { data })
    }

    fn word(&self, at: usize) -> usize {
        self.data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }

    fn ranges(&self) -> impl Iterator<Item = Range> {
        (0..self.word(0)).map(|i| {
            let [first, last, record, records, at] = [0, 4, 8, 12, 16].map(|k| self.word(0xc + i * 20 + k));
            Range { first, last, record, records, at }
        })
    }

    /// How many records the first range has.
    pub fn count(&self) -> usize {
        self.ranges().next().map_or(0, |r| r.last + 1 - r.first)
    }

    /// An id's record and where its range's texts start (an id of no range: the first range's first record).
    fn find(&self, id: usize) -> Option<(&[u8], usize)> {
        let r = self.ranges().find(|r| (r.first..=r.last).contains(&id));
        let (r, id) = match r {
            Some(r) => (r, id),
            None => self.ranges().next().map(|r| (r.first, r)).map(|(first, r)| (r, first))?,
        };
        let from = r.at + (id - r.first) * r.record;
        Some((self.data.get(from..from + r.record)?, r.at + r.records))
    }

    pub fn record(&self, id: usize) -> Option<&[u8]> {
        self.find(id).map(|(r, _)| r)
    }

    /// The text a record starts with the place of: its name.
    pub fn name(&self, id: usize) -> Option<&[u8]> {
        let (record, texts) = self.find(id)?;
        let at = u16::from_le_bytes([*record.first()?, *record.get(1)?]);
        let text = self.data.get(texts + usize::from(at)..)?;
        Some(&text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())])
    }
}
