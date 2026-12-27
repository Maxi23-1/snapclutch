use crate::{
    pool::{Block, Pool, BLOCK},
    ring::Slot,
    Packet, Time,
};
use std::{collections::VecDeque, io, ops::Range, sync::Arc};

/// A packet without its data. The data of the packets of a lane lies back to back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub pts: Time,
    pub dts: Time,
    pub duration: Time,
    pub len: u32,
    pub stream: u16,
    pub key: bool,
}

impl Entry {
    /// `len` is the size that `packet` has in an MP4.
    pub fn new(packet: &Packet, len: usize) -> Self {
        Self {
            pts: packet.pts,
            // Sound has no order of its own for decoding.
            dts: if packet.stream == 0 {
                packet.dts
            } else {
                packet.pts
            },
            duration: packet.duration,
            len: len as u32,
            stream: packet.stream as u16,
            key: packet.key,
        }
    }

    pub fn end(&self) -> Time {
        self.pts + self.duration
    }
}

/// Packets that come and go together.
#[derive(Clone)]
pub struct Group {
    /// Where its data starts, counted from the start of the lane.
    pub at: u64,
    pub entries: Vec<Entry>,
    pub end: Time,
}

impl Group {
    fn new(at: u64, capacity: usize) -> Self {
        Self {
            at,
            entries: Vec::with_capacity(capacity),
            end: Time::MIN,
        }
    }

    pub fn start(&self) -> Time {
        self.entries[0].pts
    }
}

#[derive(Clone)]
pub enum Stored {
    Memory(Arc<Block>),
    Disk(Arc<Slot>),
}

struct Sealed {
    stored: Stored,
    /// Time of the packet that filled it.
    time: Time,
}

/// An endless run of bytes of which the newest part is kept, with the packets in it.
///
/// Packets lie across the borders of blocks, so no space is lost. Blocks on disk always come before those in
/// memory.
pub struct Lane {
    pool: Arc<Pool>,
    pub groups: VecDeque<Arc<Group>>,
    /// The group that still grows. Empty only before the first packet.
    pub open: Group,
    blocks: VecDeque<Sealed>,
    /// Number of the first block in `blocks`.
    first: u64,
    on_disk: usize,
    current: Block,
    written: u64,
    entries: usize,
}

impl Lane {
    pub fn new(pool: &Arc<Pool>) -> Self {
        Self {
            pool: pool.clone(),
            groups: VecDeque::new(),
            open: Group::new(0, 0),
            blocks: VecDeque::new(),
            first: 0,
            on_disk: 0,
            current: pool.take(),
            written: 0,
            entries: 0,
        }
    }

    /// Adds a packet whose data is `pieces` one after the other.
    pub fn push<'a>(&mut self, entry: Entry, pieces: impl Iterator<Item = &'a [u8]>) {
        for mut piece in pieces {
            self.written += piece.len() as u64;
            loop {
                let taken = self.current.append(piece);
                piece = &piece[taken..];
                if self.current.is_full() {
                    let full = std::mem::replace(&mut self.current, self.pool.take());
                    self.blocks.push_back(Sealed {
                        stored: Stored::Memory(Arc::new(full)),
                        time: entry.pts,
                    });
                }
                if piece.is_empty() {
                    break;
                }
            }
        }
        self.open.end = self.open.end.max(entry.end());
        self.open.entries.push(entry);
        self.entries += 1;
    }

    /// The next packet starts a new group.
    pub fn close_group(&mut self) {
        if self.open.entries.is_empty() {
            return;
        }
        let next = Group::new(self.written, self.open.entries.len());
        let mut group = std::mem::replace(&mut self.open, next);
        group.entries.shrink_to_fit();
        self.groups.push_back(Arc::new(group));
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.open.entries.is_empty()
    }

    fn front(&self) -> &Group {
        self.groups.front().map_or(&self.open, |g| g)
    }

    /// Start of the oldest group. Only for lanes that are not empty.
    pub fn start(&self) -> Time {
        self.front().start()
    }

    /// What would be the start without the oldest group.
    pub fn next_start(&self) -> Option<Time> {
        match self.groups.get(1) {
            Some(group) => Some(group.start()),
            None if self.groups.len() == 1 => self.open.entries.first().map(|e| e.pts),
            None => None,
        }
    }

    /// Forgets the oldest group, which is not the open one.
    pub fn pop_front(&mut self) {
        if let Some(group) = self.groups.pop_front() {
            self.entries -= group.entries.len();
            self.release();
        }
    }

    pub fn clear(&mut self) {
        self.groups.clear();
        self.open = Group::new(self.written, 0);
        self.entries = 0;
        self.release();
    }

    /// Drops the blocks that lie wholly before the oldest group.
    fn release(&mut self) {
        let keep = self.front().at / BLOCK as u64;
        while self.first < keep && self.blocks.pop_front().is_some() {
            self.first += 1;
            self.on_disk = self.on_disk.saturating_sub(1);
        }
    }

    /// Memory of what is kept, without snapshots.
    pub fn memory_bytes(&self) -> u64 {
        ((self.blocks.len() - self.on_disk + 1) * BLOCK) as u64 + self.entries_bytes()
    }

    pub fn entries_bytes(&self) -> u64 {
        (self.entries * size_of::<Entry>()) as u64
    }

    pub fn data_bytes(&self) -> u64 {
        self.written - self.front().at
    }

    /// The oldest full blocks in memory with their numbers and times.
    pub fn in_memory(&self) -> impl Iterator<Item = (u64, Time, &Arc<Block>)> {
        let first = self.first + self.on_disk as u64;
        let blocks = self.blocks.iter().skip(self.on_disk);
        (first..).zip(blocks).filter_map(|(n, b)| match &b.stored {
            Stored::Memory(block) => Some((n, b.time, block)),
            Stored::Disk(_) => None,
        })
    }

    /// Block `number` is on disk now. Must be called in order.
    pub fn moved(&mut self, number: u64, slot: Slot) {
        // It may have become too old in the meantime.
        if number == self.first + self.on_disk as u64 {
            if let Some(block) = self.blocks.get_mut(self.on_disk) {
                block.stored = Stored::Disk(Arc::new(slot));
                self.on_disk += 1;
            }
        }
    }

    /// References to the groups from index `from` on. The open group and the block that is being filled are
    /// copied.
    pub fn span(&self, from: usize) -> Span {
        let mut groups: Vec<_> = self
            .groups
            .range(from.min(self.groups.len())..)
            .cloned()
            .collect();
        if !self.open.entries.is_empty() {
            groups.push(Arc::new(self.open.clone()));
        }
        let at = groups.first().map_or(self.written, |g| g.at);
        let first = at / BLOCK as u64;
        let skip = (first - self.first) as usize;
        let mut blocks = Vec::with_capacity(self.blocks.len() - skip + 1);
        blocks.extend(self.blocks.range(skip..).map(|b| b.stored.clone()));
        let mut last = self.pool.take();
        last.append(&self.current);
        blocks.push(Stored::Memory(Arc::new(last)));
        Span {
            groups,
            blocks,
            first,
        }
    }
}

/// A part of a lane that no longer changes.
pub struct Span {
    pub groups: Vec<Arc<Group>>,
    blocks: Vec<Stored>,
    first: u64,
}

impl Span {
    /// All packets from a group on, with the positions of their data.
    pub fn entries_from(&self, group: usize) -> impl Iterator<Item = (Entry, u64)> + '_ {
        self.groups[group..].iter().flat_map(|group| {
            let mut at = group.at;
            group.entries.iter().map(move |entry| {
                let start = at;
                at += entry.len as u64;
                (*entry, start)
            })
        })
    }

    /// The first group that needs nothing from the disk.
    pub fn first_in_memory(&self) -> Option<usize> {
        let on_disk = self
            .blocks
            .iter()
            .rposition(|b| matches!(b, Stored::Disk(_)));
        let from = on_disk.map_or(0, |i| (self.first + i as u64 + 1) * BLOCK as u64);
        self.groups.iter().position(|g| g.at >= from)
    }

    pub fn reader(&self) -> Reader<'_> {
        Reader {
            span: self,
            cache: Vec::new(),
        }
    }
}

/// Reads from a span. Keeps the last blocks that came from the disk.
pub struct Reader<'a> {
    span: &'a Span,
    cache: Vec<(u64, Vec<u8>)>,
}

/// Sound tracks take turns, so a border between blocks can be crossed several times.
const CACHED: usize = 2;

impl Reader<'_> {
    /// The data at `range`, up to the end of the block that it starts in.
    pub fn read(&mut self, range: Range<u64>) -> io::Result<&[u8]> {
        let number = range.start / BLOCK as u64;
        let start = (range.start % BLOCK as u64) as usize;
        let end = (start as u64 + range.end - range.start).min(BLOCK as u64) as usize;
        let block = match &self.span.blocks[(number - self.span.first) as usize] {
            Stored::Memory(block) => &block[..],
            Stored::Disk(slot) => {
                let index = match self.cache.iter().position(|(n, _)| *n == number) {
                    Some(index) => index,
                    None => {
                        let mut data = if self.cache.len() == CACHED {
                            self.cache.remove(0).1
                        } else {
                            vec![0; BLOCK]
                        };
                        slot.read(&mut data)?;
                        self.cache.push((number, data));
                        self.cache.len() - 1
                    }
                };
                &self.cache[index].1[..]
            }
        };
        Ok(&block[start..end])
    }
}
