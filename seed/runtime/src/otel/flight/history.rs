//! Only the owning OS thread appends. A snapshot seals a history forever.
use super::{Bank, Entry};
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU8, Ordering::*};

const OPEN: u8 = 0;
const WRITING: u8 = 1;
const SEALED: u8 = 2;

pub(super) struct History {
    state: AtomicU8,
    bank: UnsafeCell<Bank>,
}

// SAFETY: only the successful OPEN -> WRITING transition grants mutable
// access. SEALED is terminal and all readers acquire the last publication.
unsafe impl Sync for History {}

impl History {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            state: AtomicU8::new(OPEN),
            bank: UnsafeCell::new(Bank::new(capacity)),
        }
    }

    #[inline(always)]
    pub(super) fn push(&self, entry: Entry) -> bool {
        if self
            .state
            .compare_exchange(OPEN, WRITING, Acquire, Relaxed)
            .is_err()
        {
            return false;
        }
        // SAFETY: WRITING excludes all other accesses until the release.
        unsafe { (*self.bank.get()).push(entry) };
        self.state.store(OPEN, Release);
        true
    }

    pub(super) fn seal(&self) -> &Bank {
        loop {
            match self.state.compare_exchange(OPEN, SEALED, AcqRel, Acquire) {
                Ok(_) | Err(SEALED) => break,
                Err(_) => std::thread::yield_now(),
            }
        }
        // SAFETY: no writer can enter a SEALED bank, including when a
        // subsequent exit snapshot reuses the first bank.
        unsafe { &*self.bank.get() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    fn entry(stamp: u64) -> Entry {
        Entry {
            stamp,
            task: stamp as usize,
            name: "yield_ready",
            arg: !stamp,
        }
    }

    #[test]
    fn sealing_during_wrap_publishes_whole_entries_once() {
        let first = History::new(37);
        let second = History::new(37);
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            let producer = scope.spawn(|| {
                for stamp in 0..50_000 {
                    if stamp == 100 {
                        barrier.wait();
                    }
                    if !first.push(entry(stamp)) {
                        assert!(second.push(entry(stamp)));
                    }
                }
            });
            barrier.wait();
            let frozen = first.seal();
            let split = frozen.overwritten + frozen.entries.len() as u64;
            assert!(split >= 100);
            assert!(!first.push(entry(50_000)));
            producer.join().unwrap();
            assert!(std::ptr::eq(frozen, first.seal()));
            let after = second.seal();
            assert_eq!(
                split + after.overwritten + after.entries.len() as u64,
                50_000
            );
            for (bank, end) in [(frozen, split), (after, 50_000)] {
                let start = end - bank.entries.len() as u64;
                for (e, stamp) in bank.iter().zip(start..end) {
                    assert_eq!((e.stamp, e.task, e.arg), (stamp, stamp as usize, !stamp));
                }
            }
        });
    }
}
