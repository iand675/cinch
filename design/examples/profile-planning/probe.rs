// Rust harness for Cinch main d548c6602, not a Stage 3 benchmark.
// Raw-word slot storage only. Store format and length occupy two words.
// All calls own a reference to the input. An optional second owner keeps
// a snapshot; profiling never takes a reference to the array.
use cinchruntime::{
    arrays::cinch_array_replicate,
    rc::{cinch_drop, cinch_dup},
    slots::{cinch_slots_ensure_unique, cinch_slots_new},
};
use std::{hint::black_box, time::Instant};

unsafe fn payload(a: i64) -> *mut i64 {
    (a as *mut i64).add(2)
}

// Both implementations increment every slot and return one owned result.
// These are separate monomorphizations, including for the training run.
#[inline(never)]
unsafe fn run<const COW: bool, const AUDIT: bool>(
    large: usize,
    large_shared: bool,
    pairs: usize,
    mut seed: u32,
) -> (i64, [u64; 4]) {
    let mut checksum = 0i64;
    let mut cells = [0u64; 4];
    for i in 0..pairs {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        for lane in 0..2 {
            let big = (seed >> 31) == lane;
            let shared = big == large_shared;
            let n = if big { large } else { 4 };
            let v = i as i64 + 1;
            let a = cinch_array_replicate(n as i64, v, 0);
            if shared {
                cinch_dup(a);
            }
            let b = if COW {
                cinch_slots_ensure_unique(a, 0, n as i64, n as i64)
            } else {
                cinch_slots_new(n as i64, 0)
            };
            let src = payload(if COW { b } else { a });
            let dst = payload(b);
            for j in 0..n {
                dst.add(j).write(src.add(j).read() + 1);
            }
            if !COW {
                cinch_drop(a);
            }
            if AUDIT {
                // No growth, offset zero, min_cap == capacity. A changed
                // address therefore means detachment on this input.
                if COW {
                    let detached = a != b;
                    assert_eq!(shared, detached);
                    cells[2 * big as usize + detached as usize] += 1;
                }
                for j in 0..n {
                    assert_eq!(dst.add(j).read(), v + 1);
                    if shared {
                        assert_eq!(payload(a).add(j).read(), v);
                    }
                }
            }
            black_box(b);
            checksum += dst.add(n - 1).read();
            if shared {
                checksum += payload(a).read();
                cinch_drop(a);
            }
            cinch_drop(b);
        }
    }
    (checksum, cells)
}
fn main() {
    for large in [32, 4096] {
        for large_shared in [false, true] {
            let (expected, h) = unsafe { run::<true, true>(large, large_shared, 512, 41) };
            assert_eq!(
                expected,
                unsafe { run::<false, true>(large, large_shared, 512, 41) }.0
            );
            assert_eq!((h[0] + h[1], h[2] + h[3], h[1] + h[3]), (512, 512, 512));
            let copied = (4 * h[1] + large as u64 * h[3]) / 512;
            let cow_words = 2 * copied;
            let fresh_words = 4 + large as u64;
            let policy = if cow_words <= fresh_words {
                "COW"
            } else {
                "fresh"
            };
            let pairs = if large == 32 { 32768 } else { 1024 };
            let mut timings = [Vec::new(), Vec::new()];
            let mut wins = 0;
            for r in 0..17 {
                let mut sums = [0, 0];
                for k in 0..2 {
                    let mode = (r + k) % 2;
                    let seed = 97 + r as u32;
                    let start = Instant::now();
                    let value = unsafe {
                        if mode == 0 {
                            run::<true, false>(large, large_shared, pairs, seed)
                        } else {
                            run::<false, false>(large, large_shared, pairs, seed)
                        }
                    };
                    sums[mode] = black_box(value.0);
                    let ns = start.elapsed().as_nanos() as f64 / (2 * pairs) as f64;
                    if r >= 2 {
                        timings[mode].push(ns);
                    }
                }
                assert_eq!(sums[0], sums[1]);
                if r >= 2 {
                    let faster = if timings[0].last() < timings[1].last() {
                        "COW"
                    } else {
                        "fresh"
                    };
                    wins += usize::from(faster == policy);
                }
            }
            for xs in &mut timings {
                xs.sort_by(f64::total_cmp);
            }
            println!("sizes=4/{large} large_shared={large_shared} cells={h:?} copied_words_per_pair={copied} prediction={policy} median_ns_per_map cow={:.1} fresh={:.1} prediction_wins={wins}/15",timings[0][7],timings[1][7]);
        }
    }
}
