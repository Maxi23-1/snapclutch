//! What the game does on the processor: the same amount in every frame, spread over some threads that wait for each
//! other, as the engines of games do.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Barrier, Mutex, MutexGuard,
    },
    thread::JoinHandle,
};

/// Width and height of the picture that they make.
pub const SIDE: usize = 512;
const THREADS: usize = 4;
/// Lines for each thread.
pub const PART: usize = SIDE / THREADS;

struct Shared {
    seed: Vec<u32>,
    parts: [Mutex<Vec<u32>>; THREADS],
    begin: Barrier,
    end: Barrier,
    over: AtomicBool,
}

pub struct Work {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

fn mix(mut value: u32) -> u32 {
    value ^= value << 13;
    value ^= value >> 17;
    value ^ value << 5
}

/// Fine noise with larger shapes in it, for the ground.
pub fn seed() -> Vec<u32> {
    let mut state = 0x1234_5678;
    let mut noise = vec![0u32; SIDE * SIDE];
    for pixel in &mut noise {
        state = mix(state);
        *pixel = state;
    }
    // Neighbours are mixed, or the picture would be nothing but dots.
    for _ in 0..3 {
        let before = noise.clone();
        for (index, pixel) in noise.iter_mut().enumerate() {
            let (x, y) = (index % SIDE, index / SIDE);
            let at = |x: usize, y: usize| before[y % SIDE * SIDE + x % SIDE] >> 2 & 0x3f3f_3f3f;
            *pixel = at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1);
        }
    }
    // The mean of many is grey, so the contrast is brought back.
    for pixel in &mut noise {
        let channel = |shift: u32| {
            let value = (*pixel >> shift & 0xff) as i32;
            (((value - 126) * 4 + 128).clamp(0, 255) as u32) << shift
        };
        *pixel = channel(0) | channel(8) | channel(16) | channel(24);
    }
    noise
}

impl Work {
    /// `rounds` is how often each pixel is worked on.
    pub fn new(rounds: u32, seed: Vec<u32>) -> Self {
        let shared = Arc::new(Shared {
            seed,
            parts: std::array::from_fn(|_| Mutex::new(vec![0; SIDE * PART])),
            begin: Barrier::new(THREADS + 1),
            end: Barrier::new(THREADS + 1),
            over: AtomicBool::new(false),
        });
        let thread = |index: usize| {
            let shared = shared.clone();
            std::thread::spawn(move || loop {
                shared.begin.wait();
                if shared.over.load(Relaxed) {
                    return;
                }
                let mut pixels = shared.parts[index].lock().expect("nobody panics");
                let seed = &shared.seed[index * SIDE * PART..];
                for (pixel, seed) in pixels.iter_mut().zip(seed) {
                    let mut value = *pixel ^ seed | 1;
                    for _ in 0..rounds {
                        value = mix(value);
                    }
                    // The large shapes stay, and only fine noise changes from frame to frame.
                    *pixel = seed ^ value & 0x0f0f_0f0f;
                }
                drop(pixels);
                shared.end.wait();
            })
        };
        Self {
            threads: (0..THREADS).map(thread).collect(),
            shared,
        }
    }

    /// Does the work of one frame.
    pub fn run(&self) {
        self.shared.begin.wait();
        self.shared.end.wait();
    }

    pub fn parts(&self) -> impl Iterator<Item = MutexGuard<'_, Vec<u32>>> {
        let parts = self.shared.parts.iter();
        parts.map(|part| part.lock().expect("nobody panics"))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.shared.over.store(true, Relaxed);
        self.shared.begin.wait();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
