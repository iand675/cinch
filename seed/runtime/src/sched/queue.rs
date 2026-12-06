//! Bounded lock-free work-stealing ring buffer (Tokio/Go style).
//!
//! Each scheduler thread owns a [`LocalQueue`] of fixed power-of-two capacity
//! ([`LOCAL_CAP`] = 256). The owner pushes at `tail` and pops at `head.real`;
//! thieves steal half of the remaining items from `head` into their own
//! [`LocalQueue`] in a single batch.
//!
//! # Synchronization protocol
//!
//! `head` packs two 32-bit wrapping counters into one `AtomicU64`:
//! - upper 32 bits: `steal` — the oldest slot still being read by an active
//!   thief (equal to `real` when no thief is active).
//! - lower 32 bits: `real` — the next slot available for owner `pop` or a new
//!   thief.
//!
//! Only the owner writes `tail`. Thieves contend on `head` using CAS: at most
//! one thief can steal from a given victim at a time (a thief seeing
//! `steal != real` backs off immediately to try another victim). While a thief
//! holds `[steal, next_real)`, the owner may still `pop` from `next_real`
//! upward and `push` up to `steal + LOCAL_CAP` without ever colliding with the
//! thief's slice. Once the thief finishes copying `[steal, next_real)`, it
//! commits `steal = next_real` via CAS while preserving any owner updates to
//! `real`.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::atomic::{AtomicU32, AtomicU64};

/// Capacity of each per-worker local run queue (power of two, matching Tokio/Go).
pub(crate) const LOCAL_CAP: usize = 256;
const MASK: usize = LOCAL_CAP - 1;

#[inline]
const fn pack(steal: u32, real: u32) -> u64 {
    ((steal as u64) << 32) | (real as u64)
}

#[inline]
const fn unpack(head: u64) -> (u32, u32) {
    ((head >> 32) as u32, head as u32)
}

/// Fixed-capacity SPMC work-stealing ring buffer.
pub(crate) struct LocalQueue<T> {
    head: AtomicU64,
    tail: AtomicU32,
    buffer: Box<[UnsafeCell<MaybeUninit<T>>; LOCAL_CAP]>,
}

// SAFETY: `LocalQueue<T>` transfers ownership of `T` values between threads
// via the `head`/`tail` acquire-release protocol described above.
unsafe impl<T: Send> Send for LocalQueue<T> {}
unsafe impl<T: Send> Sync for LocalQueue<T> {}

impl<T> LocalQueue<T> {
    pub(crate) fn new() -> Self {
        let buffer: Vec<UnsafeCell<MaybeUninit<T>>> =
            (0..LOCAL_CAP).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect();
        let buffer: Box<[UnsafeCell<MaybeUninit<T>>; LOCAL_CAP]> = buffer
            .into_boxed_slice()
            .try_into()
            .ok()
            .expect("buffer length matches LOCAL_CAP");
        Self {
            head: AtomicU64::new(0),
            tail: AtomicU32::new(0),
            buffer,
        }
    }

    /// Approximate number of items currently in this queue.
    #[cfg(test)]
    #[inline]
    pub(crate) fn len(&self) -> usize {
        let (_, real) = unpack(self.head.load(Relaxed));
        let tail = self.tail.load(Relaxed);
        tail.wrapping_sub(real) as usize
    }

    /// Whether the queue appears empty.
    #[cfg(test)]
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Push `item` onto the owner's tail.
    ///
    /// Returns `Ok(())` on success, or `Err(item)` if the ring is full (256
    /// items), in which case the caller should offload a batch to the global
    /// overflow queue via [`Self::push_overflow`].
    #[inline]
    pub(crate) fn try_push(&self, item: T) -> Result<(), T> {
        let head = self.head.load(Acquire);
        let (steal, _) = unpack(head);
        let tail = self.tail.load(Relaxed);
        if tail.wrapping_sub(steal) >= LOCAL_CAP as u32 {
            return Err(item);
        }
        let idx = (tail as usize) & MASK;
        // SAFETY: `tail - steal < LOCAL_CAP`, so slot `idx` is neither
        // occupied nor being read by any active thief. Only the owner writes
        // at `tail`.
        unsafe {
            (*self.buffer[idx].get()).write(item);
        }
        self.tail.store(tail.wrapping_add(1), Release);
        Ok(())
    }

    /// Offload half of the ring plus `item` into `overflow` (Tokio/Go batch
    /// overflow) when `try_push` reports the ring is full.
    ///
    /// If a thief is concurrently stealing from this ring, `item` alone is
    /// pushed to `overflow` so the owner never blocks on the thief.
    pub(crate) fn push_overflow(&self, item: T, overflow: &mut Vec<T>) {
        let half = (LOCAL_CAP / 2) as u32;
        loop {
            let head = self.head.load(Acquire);
            let (steal, real) = unpack(head);
            let tail = self.tail.load(Relaxed);

            // Space opened up while we were preparing to overflow.
            if tail.wrapping_sub(steal) < LOCAL_CAP as u32 {
                let idx = (tail as usize) & MASK;
                unsafe {
                    (*self.buffer[idx].get()).write(item);
                }
                self.tail.store(tail.wrapping_add(1), Release);
                return;
            }

            // A thief is actively copying from `steal..real`; don't race it.
            if steal != real {
                overflow.push(item);
                return;
            }

            let count = tail.wrapping_sub(real).min(half);
            let next = real.wrapping_add(count);
            if self
                .head
                .compare_exchange_weak(head, pack(next, next), AcqRel, Acquire)
                .is_ok()
            {
                overflow.reserve(count as usize + 1);
                for i in 0..count {
                    let idx = (real.wrapping_add(i) as usize) & MASK;
                    // SAFETY: We advanced both `steal` and `real` past
                    // `real + count`, so no thief or future `pop` can read
                    // these slots.
                    let val = unsafe { (*self.buffer[idx].get()).assume_init_read() };
                    overflow.push(val);
                }
                overflow.push(item);
                return;
            }
        }
    }

    /// Pop the oldest item from the owner's head (FIFO).
    #[inline]
    pub(crate) fn pop(&self) -> Option<T> {
        let mut head = self.head.load(Acquire);
        loop {
            let (steal, real) = unpack(head);
            let tail = self.tail.load(Relaxed);
            if real == tail {
                return None;
            }
            let next_real = real.wrapping_add(1);
            let next_head = if steal == real {
                pack(next_real, next_real)
            } else {
                pack(steal, next_real)
            };
            match self
                .head
                .compare_exchange_weak(head, next_head, AcqRel, Acquire)
            {
                Ok(_) => {
                    let idx = (real as usize) & MASK;
                    // SAFETY: We exclusively claimed slot `real` via CAS.
                    return Some(unsafe { (*self.buffer[idx].get()).assume_init_read() });
                }
                Err(actual) => head = actual,
            }
        }
    }

    /// Steal up to half (`(len + 1) / 2`) of `self`'s items into `dst`,
    /// returning one stolen item directly for the thief to run immediately.
    ///
    /// Returns `None` if `self` is empty, if another thief is currently
    /// stealing from `self`, or if `dst` has no spare capacity.
    pub(crate) fn steal_into(&self, dst: &LocalQueue<T>) -> Option<T> {
        let dst_head = dst.head.load(Acquire);
        let (dst_steal, _) = unpack(dst_head);
        let dst_tail = dst.tail.load(Relaxed);
        let dst_used = dst_tail.wrapping_sub(dst_steal) as usize;
        if dst_used >= LOCAL_CAP {
            return None;
        }
        let dst_free = (LOCAL_CAP - dst_used) as u32;

        let mut prev = self.head.load(Acquire);
        let (steal_start, n_steal) = loop {
            let (steal, real) = unpack(prev);
            if steal != real {
                // Another thief is already stealing from this victim.
                return None;
            }
            let tail = self.tail.load(Acquire);
            let avail = tail.wrapping_sub(real);
            if avail == 0 {
                return None;
            }
            // Steal ceil(avail / 2), capped so `n - 1` fits into `dst`.
            let half = avail - avail / 2;
            let n = half.min(dst_free.saturating_add(1));
            debug_assert!(n >= 1);
            let next_real = real.wrapping_add(n);
            match self
                .head
                .compare_exchange_weak(prev, pack(real, next_real), AcqRel, Acquire)
            {
                Ok(_) => break (real, n),
                Err(actual) => prev = actual,
            }
        };

        // Copy `n_steal - 1` items into `dst`'s buffer, keeping the last item
        // to return directly.
        let batch = n_steal - 1;
        for i in 0..batch {
            let src_idx = (steal_start.wrapping_add(i) as usize) & MASK;
            let dst_idx = (dst_tail.wrapping_add(i) as usize) & MASK;
            // SAFETY: `[steal_start, steal_start + n_steal)` is exclusively
            // claimed by this thief; `dst` is owned by the calling thread and
            // has `batch <= dst_free` free slots starting at `dst_tail`.
            unsafe {
                let val = (*self.buffer[src_idx].get()).assume_init_read();
                (*dst.buffer[dst_idx].get()).write(val);
            }
        }
        let last_idx = (steal_start.wrapping_add(batch) as usize) & MASK;
        let ret = unsafe { (*self.buffer[last_idx].get()).assume_init_read() };

        // Commit `steal = steal_start + n_steal`, preserving any `real`
        // advances performed by the victim's owner in the meantime.
        let next_steal = steal_start.wrapping_add(n_steal);
        let mut cur = self.head.load(Acquire);
        loop {
            let (s, r) = unpack(cur);
            debug_assert_eq!(s, steal_start);
            match self
                .head
                .compare_exchange_weak(cur, pack(next_steal, r), AcqRel, Acquire)
            {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }

        if batch > 0 {
            dst.tail.store(dst_tail.wrapping_add(batch), Release);
        }

        Some(ret)
    }

    /// Steal a single item without needing a destination [`LocalQueue`] (used
    /// when a non-slot caller or final drain steals directly).
    pub(crate) fn steal_one(&self) -> Option<T> {
        let mut prev = self.head.load(Acquire);
        let steal_start = loop {
            let (steal, real) = unpack(prev);
            if steal != real {
                return None;
            }
            let tail = self.tail.load(Acquire);
            if tail == real {
                return None;
            }
            let next_real = real.wrapping_add(1);
            match self
                .head
                .compare_exchange_weak(prev, pack(real, next_real), AcqRel, Acquire)
            {
                Ok(_) => break real,
                Err(actual) => prev = actual,
            }
        };

        let idx = (steal_start as usize) & MASK;
        let ret = unsafe { (*self.buffer[idx].get()).assume_init_read() };

        let next_steal = steal_start.wrapping_add(1);
        let mut cur = self.head.load(Acquire);
        loop {
            let (s, r) = unpack(cur);
            debug_assert_eq!(s, steal_start);
            match self
                .head
                .compare_exchange_weak(cur, pack(next_steal, r), AcqRel, Acquire)
            {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
        Some(ret)
    }
}

impl<T> Drop for LocalQueue<T> {
    fn drop(&mut self) {
        while self.pop().is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    #[test]
    fn fifo_push_pop_and_overflow_preserve_every_item() {
        let q = LocalQueue::<usize>::new();
        let mut overflow = Vec::new();
        for i in 0..400 {
            if let Err(item) = q.try_push(i) {
                q.push_overflow(item, &mut overflow);
            }
        }
        let mut seen = overflow;
        while let Some(v) = q.pop() {
            seen.push(v);
        }
        seen.sort_unstable();
        assert_eq!(seen, (0..400).collect::<Vec<_>>());
    }

    #[test]
    fn steal_into_transfers_half_and_preserves_all_items() {
        let victim = LocalQueue::<usize>::new();
        let thief = LocalQueue::<usize>::new();
        for i in 0..10 {
            victim.try_push(i).unwrap();
        }
        let first = victim.steal_into(&thief).expect("stole");
        // Half of 10 = 5 stolen: 4 into `thief`, 1 returned directly.
        assert_eq!(thief.len(), 4);
        assert_eq!(victim.len(), 5);

        let mut all = vec![first];
        while let Some(v) = thief.pop() {
            all.push(v);
        }
        while let Some(v) = victim.pop() {
            all.push(v);
        }
        all.sort_unstable();
        assert_eq!(all, (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn concurrent_owner_and_four_thieves_lose_or_duplicate_zero_items() {
        const TOTAL: usize = 20_000;
        let victim = Arc::new(LocalQueue::<usize>::new());
        let sum = Arc::new(AtomicUsize::new(0));
        let count = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));

        let mut thieves = Vec::new();
        for _ in 0..4 {
            let v = Arc::clone(&victim);
            let s = Arc::clone(&sum);
            let c = Arc::clone(&count);
            let d = Arc::clone(&done);
            thieves.push(std::thread::spawn(move || {
                let local = LocalQueue::<usize>::new();
                loop {
                    if let Some(x) = local.pop().or_else(|| v.steal_into(&local)) {
                        s.fetch_add(x, Relaxed);
                        c.fetch_add(1, Relaxed);
                    } else if d.load(Acquire) && v.is_empty() {
                        break;
                    } else {
                        std::thread::yield_now();
                    }
                }
            }));
        }

        let mut overflow = Vec::new();
        for i in 0..TOTAL {
            if let Err(item) = victim.try_push(i) {
                victim.push_overflow(item, &mut overflow);
            }
            if i % 7 == 0 {
                if let Some(x) = victim.pop() {
                    sum.fetch_add(x, Relaxed);
                    count.fetch_add(1, Relaxed);
                }
            }
        }
        for x in overflow {
            sum.fetch_add(x, Relaxed);
            count.fetch_add(1, Relaxed);
        }
        while let Some(x) = victim.pop() {
            sum.fetch_add(x, Relaxed);
            count.fetch_add(1, Relaxed);
        }
        done.store(true, Release);
        for t in thieves {
            t.join().unwrap();
        }
        assert_eq!(count.load(Relaxed), TOTAL);
        assert_eq!(sum.load(Relaxed), TOTAL * (TOTAL - 1) / 2);
    }
}
