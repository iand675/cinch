//! Optional sampled block lifetimes. Freeing a block on another worker must
//! retire the original allocation. A bucket count lets most frees skip the
//! map entirely. No address is written to the journal as an object ID.
use super::with_writer;
use crate::otel::heap::Block;
use crate::otel::MAX_SAMPLES;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering::*};

static BUCKETS: [AtomicUsize; 16384] = [const { AtomicUsize::new(0) }; 16384];

fn bucket(p: *mut u8) -> &'static AtomicUsize {
    let v = (p as usize >> 3).wrapping_mul(2654435761);
    &BUCKETS[(v ^ (v >> 16)) % BUCKETS.len()]
}

pub(super) fn reset() {
    for b in &BUCKETS {
        b.store(0, Relaxed);
    }
}

#[derive(Clone)]
struct Life {
    task: usize,
    start: u64,
    weight: usize,
    block: Block,
    stack: Vec<usize>,
}

#[derive(Clone)]
pub(super) struct Samples {
    period: usize,
    live: HashMap<usize, Life>,
    retired: VecDeque<(Life, u64)>,
    pruned: u64,
    lost: u64,
}

impl Samples {
    pub(super) fn new(period: usize) -> Self {
        Self {
            period,
            live: HashMap::new(),
            retired: VecDeque::new(),
            pruned: 0,
            lost: 0,
        }
    }

    fn add(&mut self, p: *mut u8, life: Life) {
        if self.live.len() == MAX_SAMPLES {
            self.lost += 1;
            return;
        }
        if self.live.insert(p as usize, life).is_none() {
            bucket(p).fetch_add(1, Release);
        } else {
            // An unobserved release makes the live estimate unreliable.
            self.lost += 1;
        }
    }

    fn remove(&mut self, p: *mut u8, time: u64) {
        if let Some(life) = self.live.remove(&(p as usize)) {
            bucket(p).fetch_sub(1, Release);
            if self.retired.len() == MAX_SAMPLES {
                self.pruned = self.retired.pop_front().unwrap().1;
            }
            self.retired.push_back((life, time));
        }
    }

    pub(super) fn write(self, out: &mut impl Write, cut: u64) -> io::Result<()> {
        let until = if cut == 0 { u64::MAX } else { cut };
        write!(
            out,
            r#","heap":{{"period":{},"lost":{},"pruned":{},"blocks":["#,
            self.period, self.lost, self.pruned
        )?;
        let mut pcs = BTreeSet::new();
        let samples = self.live.into_values().map(|v| (v, 0)).chain(self.retired);
        for (i, (sample, end)) in samples.filter(|(v, _)| v.start <= until).enumerate() {
            if i != 0 {
                write!(out, ",")?;
            }
            let end = if end > until { 0 } else { end };
            write!(
                out,
                r#"[{},{},{},{},{:?},"{}",{},{}]"#,
                sample.task,
                sample.start,
                end,
                sample.weight,
                sample.stack,
                sample.block.name(),
                sample.block.size,
                sample
                    .block
                    .tag
                    .map_or_else(|| "null".to_owned(), |t| t.to_string())
            )?;
            pcs.extend(sample.stack);
        }
        write!(out, r#"],"symbols":{{"#)?;
        let mut first = true;
        for pc in pcs {
            if let Some(name) = crate::sys::profile::symbol(pc) {
                let mut escaped = String::new();
                crate::watch_core::json_escape_into(&name, &mut escaped);
                if !first {
                    write!(out, ",")?;
                }
                first = false;
                write!(out, r#""{pc}":"{escaped}""#)?;
            }
        }
        write!(out, "}}}}")
    }
}

pub(in crate::otel) fn allocated(p: *mut u8, weight: usize, stack: Vec<usize>, block: Block) {
    with_writer(|w| {
        if let Some(live) = &w.recorder.live {
            let mut samples = live.lock().unwrap_or_else(|e| e.into_inner());
            samples.add(
                p,
                Life {
                    task: w.current(),
                    start: w.recorder.clock.now(),
                    weight,
                    block,
                    stack,
                },
            );
        }
    });
}

pub(in crate::otel) fn released(p: *mut u8) {
    if bucket(p).load(Acquire) != 0 {
        with_writer(|w| {
            if let Some(live) = &w.recorder.live {
                let mut samples = live.lock().unwrap_or_else(|e| e.into_inner());
                samples.remove(p, w.recorder.clock.now());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cross_worker_free_retires_only_the_original_lifetime() {
        let p = 0x12340usize;
        let mut tracker = Samples::new(32);
        let sample = |start| Life {
            task: 3,
            start,
            weight: 32,
            block: Block {
                kind: crate::block::KIND_CTOR,
                size: 24,
                tag: Some(7),
            },
            stack: vec![],
        };
        tracker.add(p as *mut u8, sample(10));
        let mut tracker = std::thread::spawn(move || {
            assert_ne!(bucket(p as *mut u8).load(Acquire), 0);
            tracker.remove(p as *mut u8, 30);
            tracker
        })
        .join()
        .unwrap();
        tracker.add(p as *mut u8, sample(40));
        let mut out = Vec::new();
        tracker.clone().write(&mut out, 20).unwrap();
        let data = String::from_utf8(out).unwrap();
        assert!(data.contains(r#"[3,10,0,32,[],"ctor",24,7]"#));
        assert!(!data.contains("[3,40"));
        tracker.remove(p as *mut u8, 55);
        let mut out = Vec::new();
        tracker.write(&mut out, 0).unwrap();
        let data = String::from_utf8(out).unwrap();
        assert!(data.contains(r#"[3,10,30,32,[],"ctor",24,7],[3,40,55,32,[],"ctor",24,7]"#));
    }
}
