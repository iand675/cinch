//! A random byte in every period, independently per worker and stratum.
//! This avoids aliasing repetitive allocation patterns. A large block can
//! cross many strata, but still needs only one unwind and one lock.
use super::{record, Capture, Sample, MAX_SAMPLES};
use crate::block;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

static PERIOD: AtomicUsize = AtomicUsize::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
// Exact capture stops once its lifetime log fills. Further allocations
// only increment this counter. The first loss invalidates both snapshots.
static FULL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LOST: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static CURSOR: Cell<Cursor> = const { Cell::new(Cursor { generation: 0, left: 0, tail: 0, rng: 0 }) };
}

#[derive(Clone, Copy)]
pub(crate) struct Cursor {
    generation: u64,
    left: usize,
    tail: usize,
    rng: u64,
}

fn random(state: &mut u64, n: u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    ((*state as u128 * n as u128) >> 64) as u64
}

impl Cursor {
    fn next(&mut self, period: usize) {
        let offset = random(&mut self.rng, period as u64) as usize + 1;
        self.left = self.tail + offset;
        self.tail = period - offset;
    }

    fn observe(&mut self, bytes: usize, period: usize) -> usize {
        if self.left > bytes {
            self.left -= bytes;
            return 0;
        }
        let mut rest = bytes - self.left;
        let mut hits = 1;
        if rest >= self.tail {
            rest -= self.tail;
            self.tail = 0;
            hits += rest / period;
            rest %= period;
        }
        self.next(period);
        if rest >= self.left {
            hits += 1;
            rest -= self.left;
            self.next(period);
        }
        self.left -= rest;
        hits * period
    }
}

pub(super) fn configure(period: usize, generation: u64) {
    FULL.store(false, Relaxed);
    LOST.store(0, Relaxed);
    GENERATION.store(generation, Relaxed);
    PERIOD.store(period, std::sync::atomic::Ordering::Release);
}

/// Physical block shape at allocation. A reuse may later change the tag.
/// Keep size separate from the statistical weight of a sampled block.
#[derive(Clone, Copy)]
pub(in crate::otel) struct Block {
    pub kind: u8,
    pub size: usize,
    pub tag: Option<u64>,
}

impl Block {
    fn inline(header: u64, size: usize) -> Self {
        let kind = block::kind(header);
        let tag = (kind == block::KIND_CTOR).then(|| block::shape_field_tag(block::layout(header)));
        Self { kind, size, tag }
    }
    pub fn name(self) -> &'static str {
        crate::alloc_kinds::kind_name(self.kind)
    }
}

#[derive(Default)]
pub(super) struct Heap {
    pub period: usize,
    pub samples: Vec<Sample>,
    pub dropped: u64,
    pub merged: u64,
    live: HashMap<usize, usize>,
    bytes: u64,
    pub peak: usize,
    pub peak_time: u64,
    peak_bytes: u64,
}

impl Heap {
    fn track(&mut self, address: usize, sample: Sample) {
        self.live.insert(address, self.samples.len());
        self.bytes += sample.value;
        self.samples.push(sample);
        if self.bytes > self.peak_bytes {
            self.peak_bytes = self.bytes;
            self.peak = self.samples.len();
            self.peak_time = self.samples.last().unwrap().time;
        }
    }

    fn release(&mut self, address: usize, now: u64) {
        if let Some(i) = self.live.remove(&address) {
            self.bytes -= self.samples[i].value;
            self.samples[i].freed_at = Some(now);
            self.samples[i].freed_after = Some(self.samples.len());
        }
    }
}

impl Capture {
    fn allocated(&mut self, address: usize, value: usize, frames: Vec<usize>, block: Block) {
        let sample = Sample {
            span: self.current(),
            time: self.now(),
            value: value as u64,
            frames,
            block: Some(block),
            freed_at: None,
            freed_after: None,
        };
        let heap = &mut self.heap;
        if heap.period == 1 {
            if heap.samples.len() < MAX_SAMPLES {
                heap.track(address, sample);
                if heap.samples.len() == MAX_SAMPLES {
                    FULL.store(true, Relaxed);
                }
            } else {
                heap.dropped += 1;
            }
        } else if heap.samples.len() < MAX_SAMPLES {
            heap.samples.push(sample);
        } else {
            // Partition the stream into independent weighted reservoirs.
            // Each slot represents all its bytes. Replace its representative
            // with probability new_bytes / combined_bytes. This preserves
            // total weight exactly and each stack's weight in expectation.
            heap.merged += 1;
            let index = random(&mut self.rng, MAX_SAMPLES as u64) as usize;
            let slot = &mut heap.samples[index];
            let combined = slot.value.saturating_add(sample.value);
            if random(&mut self.rng, combined) < sample.value {
                *slot = sample;
            }
            slot.value = combined;
        }
    }
}

pub(super) fn lost() -> u64 {
    LOST.load(Relaxed)
}

#[inline(always)]
pub(crate) fn sample_small(cell: &Cell<Cursor>, bytes: usize, p: *mut u8, header: u64) {
    let mut cursor = cell.get();
    if cursor.left > bytes && cursor.generation == GENERATION.load(Relaxed) {
        cursor.left -= bytes;
        cell.set(cursor);
    } else {
        sample_stratum(cell, p, Block::inline(header, bytes));
    }
}

#[inline(never)]
fn sample_stratum(cell: &Cell<Cursor>, p: *mut u8, block: Block) {
    let period = PERIOD.load(std::sync::atomic::Ordering::Acquire);
    if period < 2 {
        return;
    }
    let mut cursor = cell.get();
    let generation = GENERATION.load(Relaxed);
    if cursor.generation != generation {
        cursor.generation = generation;
        cursor.rng = (generation ^ cell.as_ptr() as u64).max(1);
        cursor.tail = 0;
        cursor.next(period);
    }
    let weight = cursor.observe(block.size, period);
    cell.set(cursor);
    if weight > 0 {
        let frames = crate::sys::profile::stack();
        if super::flight::enabled() {
            super::flight::allocated(p, weight, frames, block);
        } else {
            record(|s| s.allocated(0, weight, frames, block));
        }
    }
}

/// # Safety
/// p has its initialized header and any escaped constructor descriptor.
#[inline]
pub(crate) unsafe fn allocation(p: *mut u8, bytes: usize, header: u64) {
    let period = PERIOD.load(Relaxed);
    if period == 0 {
        return;
    }
    let mut block = Block::inline(header, bytes);
    if block.kind == block::KIND_CTOR && block::shape_escaped(block::layout(header)) {
        // SAFETY: the slow allocation path already installed the descriptor.
        block.tag = Some(unsafe { block::ctor_tag_of(p) });
    }
    match period {
        1 if FULL.load(Relaxed) => {
            LOST.fetch_add(1, Relaxed);
        }
        1 => {
            let frames = crate::sys::profile::stack();
            record(|s| s.allocated(p as usize, bytes, frames, block));
        }
        _ => CURSOR.with(|cell| sample_stratum(cell, p, block)),
    }
}

pub(crate) fn released(p: *mut u8) {
    if super::flight::enabled() {
        super::flight::released(p);
    } else if PERIOD.load(Relaxed) == 1 && LOST.load(Relaxed) == 0 {
        record(|s| s.heap.release(p as usize, s.now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_hit_per_byte_stratum_including_large_blocks() {
        for period in [2, 17, 512, 1024] {
            let mut c = Cursor {
                generation: 1,
                left: 0,
                tail: 0,
                rng: 12345,
            };
            c.next(period);
            for _ in 0..100 {
                let mut total = 0;
                for bytes in [1, period - 1, 23 * period + 1, 1, period - 2] {
                    total += c.observe(bytes, period);
                }
                assert_eq!(total, 25 * period);
            }
        }
    }

    #[test]
    fn full_reservoir_preserves_bytes_and_late_stacks() {
        let mut s = Capture::new(1, 123, "test".into(), 1);
        s.heap.period = 16;
        for i in 0..MAX_SAMPLES * 3 {
            s.allocated(0, 16, vec![i], Block::inline(0, 16));
        }
        let samples = &s.heap.samples;
        assert_eq!(samples.len(), MAX_SAMPLES);
        assert!(samples.iter().any(|x| x.frames[0] >= 2 * MAX_SAMPLES));
        assert_eq!(
            samples.iter().map(|x| x.value).sum::<u64>(),
            48 * MAX_SAMPLES as u64
        );
        assert_eq!(s.heap.merged, 2 * MAX_SAMPLES as u64);
    }

    #[test]
    fn inline_shape_preserves_tag_zero_and_excludes_other_kinds() {
        let header = |kind| block::header(block::RC_FRESH, kind, block::shape_field(0, 1));
        assert_eq!(Block::inline(header(block::KIND_CTOR), 24).tag, Some(0));
        assert_eq!(Block::inline(header(block::KIND_CLOSURE), 24).tag, None);
    }

    #[test]
    fn peak_handles_address_reuse_and_interleaved_frees() {
        let mut h = Heap::default();
        let block = Block::inline(0, 10);
        let sample = |value| Sample {
            value,
            time: 1,
            span: 0,
            frames: vec![],
            block: Some(block),
            freed_at: None,
            freed_after: None,
        };
        h.track(10, sample(10));
        h.track(20, sample(20));
        h.release(10, 2);
        h.track(10, sample(15));
        h.release(20, 3);
        assert_eq!((h.bytes, h.peak, h.peak_bytes), (15, 3, 35));
        assert_eq!(h.samples[0].freed_after, Some(2));
        assert_eq!(h.samples[1].freed_after, Some(3));
        assert_eq!(h.samples[2].freed_after, None);
        assert_eq!(h.samples[0].freed_at, Some(2));
        assert_eq!(h.samples[1].freed_at, Some(3));
        assert_eq!(h.samples[2].freed_at, None);
    }
}
