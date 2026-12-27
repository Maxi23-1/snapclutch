use std::{
    ops::Deref,
    sync::{Arc, Mutex},
};

/// Everything is kept in blocks of this size. It is large enough that the allocator hands it straight to the
/// system, so hours of small packets leave no holes in the heap.
pub const BLOCK: usize = 1 << 20;

/// Unused blocks that are kept for the next packets.
const SPARE: usize = 8;

/// Gives out blocks and takes them back.
pub struct Pool {
    state: Mutex<State>,
    /// Blocks beyond this many are given back to the system as soon as they are free.
    limit: usize,
}

struct State {
    spare: Vec<Vec<u8>>,
    allocated: usize,
}

impl Pool {
    pub fn new(limit_bytes: u64) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                spare: Vec::with_capacity(SPARE),
                allocated: 0,
            }),
            limit: (limit_bytes / BLOCK as u64) as usize,
        })
    }

    pub fn take(self: &Arc<Self>) -> Block {
        let mut state = self.state.lock().unwrap();
        let data = state.spare.pop().unwrap_or_else(|| {
            state.allocated += 1;
            Vec::with_capacity(BLOCK)
        });
        Block {
            data,
            pool: self.clone(),
        }
    }

    pub fn allocated_bytes(&self) -> u64 {
        (self.state.lock().unwrap().allocated * BLOCK) as u64
    }
}

/// At most [`BLOCK`] bytes. Goes back to its pool when dropped.
pub struct Block {
    data: Vec<u8>,
    pool: Arc<Pool>,
}

impl Block {
    /// Takes as much of `data` as fits and returns how much that was.
    pub fn append(&mut self, data: &[u8]) -> usize {
        let len = data.len().min(BLOCK - self.data.len());
        self.data.extend_from_slice(&data[..len]);
        len
    }

    pub fn is_full(&self) -> bool {
        self.data.len() == BLOCK
    }
}

impl Deref for Block {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.data
    }
}

impl Drop for Block {
    fn drop(&mut self) {
        let mut data = std::mem::take(&mut self.data);
        data.clear();
        let mut state = self.pool.state.lock().unwrap();
        if state.spare.len() < SPARE && state.allocated <= self.pool.limit {
            state.spare.push(data);
        } else {
            state.allocated -= 1;
            // Giving memory back takes a moment, and others may want a block.
            drop(state);
            drop(data);
        }
    }
}
