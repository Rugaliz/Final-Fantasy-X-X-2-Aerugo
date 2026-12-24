//! Work of a picture done on other threads while the picture's own goes on: filling the draws' constant buffers.
//! The draws keep their order; only what fills their contents runs beside it (`aerugo_gfx::game::Constants` waits
//! for its own).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Condvar, LazyLock, Mutex, PoisonError};

pub type Job = Box<dyn FnOnce() + Send>;

/// Jobs handed over at a time (a thread's waking costs more than one of them).
const BATCH: usize = 16;

#[derive(Default)]
struct Queue {
    batches: Mutex<VecDeque<Vec<Job>>>,
    more: Condvar,
}

static QUEUE: LazyLock<&'static Queue> = LazyLock::new(|| {
    let queue: &'static Queue = Box::leak(Box::default());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 6);
    for i in 0..threads {
        let started = std::thread::Builder::new().name(format!("draws {i}")).spawn(move || {
            loop {
                let mut batches = queue.batches.lock().unwrap_or_else(PoisonError::into_inner);
                let batch = loop {
                    match batches.pop_front() {
                        Some(b) => break b,
                        None => batches = queue.more.wait(batches).unwrap_or_else(PoisonError::into_inner),
                    }
                };
                drop(batches);
                run(batch);
            }
        });
        if let Err(e) = started {
            log::warn!("a thread for the draws' constants: {e}");
        }
    }
    queue
});

thread_local! { static WAITING: RefCell<Vec<Job>> = const { RefCell::new(Vec::new()) }; }

fn run(batch: Vec<Job>) {
    for job in batch {
        if catch_unwind(AssertUnwindSafe(job)).is_err() {
            log::error!("a draw's constants could not be filled: the draw reads zeros");
        }
    }
}

fn hand_over(batch: Vec<Job>) {
    QUEUE.batches.lock().unwrap_or_else(PoisonError::into_inner).push_back(batch);
    QUEUE.more.notify_one();
}

/// Have `job` done on another thread. The last ones of a picture wait for [`flush`].
pub fn push(job: Job) {
    let full = WAITING.with_borrow_mut(|w| {
        w.push(job);
        (w.len() >= BATCH).then(|| std::mem::replace(w, Vec::with_capacity(BATCH)))
    });
    if let Some(batch) = full {
        hand_over(batch);
    }
}

/// Hand over the jobs pushed so far, however few.
pub fn flush() {
    let left = WAITING.with_borrow_mut(std::mem::take);
    if !left.is_empty() {
        hand_over(left);
    }
}

/// Do what no thread has begun yet (before the results are needed).
pub fn help() {
    flush();
    loop {
        let batch = QUEUE.batches.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
        match batch {
            Some(b) => run(b),
            None => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use aerugo_gfx::game::{Constants, Stage};

    use super::*;

    /// Each draw gets its own constants whoever fills them, and one whose filling fails reads as empty (the renderer
    /// never waits for ever).
    #[test]
    fn constants_filled_elsewhere() {
        let mut all = Vec::new();
        for i in 0..100u32 {
            let (constants, to_come) = Constants::later();
            all.push(constants);
            push(Box::new(move || {
                assert_ne!(i, 40, "(this one fails on purpose)");
                to_come.set(vec![(Stage::Vertex, i, vec![i as u8; 16])]);
            }));
        }
        help();
        for (i, c) in all.iter().enumerate() {
            match i {
                40 => assert!(c.is_empty()),
                _ => assert_eq!(c[0], (Stage::Vertex, i as u32, vec![i as u8; 16])),
            }
        }
    }
}
