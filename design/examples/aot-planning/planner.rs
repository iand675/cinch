// Standalone experiment, not part of the Cinch compiler. rustc -O planner.rs
// An input is a linear region of already checked, already indexed choices.
// A append, L scalar length observer, R reverse, K keep a public snapshot.
// P public, S private suffix, D private dense. Two synthetic cost scenarios.
use std::{hint::black_box, time::Instant};

const N: usize = 32;
const INF: i32 = 1_000_000;
const STATES: &[u8; 3] = b"PSD";
const ENTER: [[i32; 2]; 3] = [[0, 0], [2, 2], [6, 14]];
const EXIT: [i32; 3] = [0, 4, 2];
fn worker(op: u8, dst: usize) -> Option<[i32; 2]> {
    match (op, dst) {
        (b'A', 0) => Some([4, 8]),
        (b'A', 1 | 2) => Some([1, 1]),
        (b'L', _) => Some([1, 1]),
        (b'R', 0) => Some([10, 14]),
        (b'R', 2) => Some([2, 2]),
        (b'K', 0) => Some([1, 1]),
        // Adversarial crossover. The cheaper average route regresses in scenario 0.
        (b'X', 0) => Some([10, 30]),
        (b'X', 1) => Some([2, 22]),
        (b'X', 2) => Some([3, 5]),
        _ => None,
    }
}
fn edge(op: u8, src: usize, dst: usize) -> Option<[i32; 2]> {
    let base = worker(op, 0)?;
    let cost = worker(op, dst)?;
    Some(std::array::from_fn(|w| {
        cost[w] - base[w]
            + if src == dst {
                0
            } else {
                EXIT[src] + ENTER[dst][w]
            }
    }))
}
fn worst([x, y]: [i32; 2]) -> i32 {
    x.max(y)
}

#[derive(Debug, PartialEq)]
struct Plan {
    delta: i32,
    path: [u8; N],
    work: usize,
}
fn solve(ops: &[u8], fuel: usize) -> Result<Plan, &'static str> {
    project(ops, fuel, 0)
}
fn project(ops: &[u8], fuel: usize, projection: usize) -> Result<Plan, &'static str> {
    if ops.len() > N {
        return Err("length");
    }
    let mut back = [[0u8; 3]; N];
    let mut cost = [0, INF, INF];
    let mut work = 0;
    for (i, &op) in ops.iter().enumerate() {
        let mut next = [INF; 3];
        for dst in 0..3 {
            for src in 0..3 {
                if work == fuel {
                    return Err("fuel");
                }
                work += 1;
                if cost[src] == INF {
                    continue;
                }
                if let Some(d) = edge(op, src, dst) {
                    let score = cost[src]
                        + match projection {
                            0 => worst(d),
                            1 => d[0] + d[1],
                            2 => d[0],
                            3 => d[1],
                            _ => unreachable!(),
                        };
                    if score < next[dst] {
                        next[dst] = score;
                        back[i][dst] = src as u8;
                    }
                }
            }
        }
        cost = next;
    }
    let (delta, mut state) = (0..3)
        .map(|s| (cost[s] + EXIT[s] * if projection == 1 { 2 } else { 1 }, s))
        .min()
        .unwrap();
    if delta >= INF {
        return Err("no path");
    }
    let mut path = [b'P'; N];
    if delta < 0 {
        for i in (0..ops.len()).rev() {
            path[i] = STATES[state];
            state = back[i][state] as usize;
        }
    }
    Ok(Plan { delta, path, work })
}
// A pin names a complete route for an already resolved region. Replay skips
// search and profitability, but rejects impossible implementation choices.
fn replay(ops: &[u8], pin: &[u8]) -> Result<i32, &'static str> {
    if ops.len() != pin.len() || ops.len() > N {
        return Err("shape");
    }
    let (mut src, mut total) = (0, 0);
    for (&op, &name) in ops.iter().zip(pin) {
        let dst = STATES.iter().position(|&s| s == name).ok_or("state")?;
        total += worst(edge(op, src, dst).ok_or("unsupported")?);
        src = dst;
    }
    Ok(total + EXIT[src])
}
// Exhaustively enumerate assignments with separate boundary accounting.
// Compare sum(max(delta)) to max(sum(delta)) for two fixed input scenarios.
fn oracle(ops: &[u8]) -> (i32, i32) {
    let mut best = (INF, INF);
    'route: for mut key in 0..3usize.pow(ops.len() as u32) {
        let mut score = 0;
        let mut worlds = [0, 0];
        let mut prev = 0;
        for &op in ops {
            let s = key % 3;
            key /= 3;
            let Some(mut prices) = worker(op, s) else {
                continue 'route;
            };
            let base = worker(op, 0).unwrap();
            for w in 0..2 {
                if prev != s {
                    prices[w] += ENTER[s][w] + EXIT[prev]
                }
                prices[w] -= base[w];
                worlds[w] += prices[w];
            }
            score += worst(prices);
            prev = s;
        }
        best.0 = best.0.min(score + EXIT[prev]);
        best.1 = best.1.min(worst(worlds) + EXIT[prev]);
    }
    best
}
fn rescore(ops: &[u8], plan: &Plan) -> i32 {
    let mut delta = [0, 0];
    let mut src = 0;
    for (&op, &c) in ops.iter().zip(&plan.path) {
        let dst = STATES.iter().position(|&s| s == c).unwrap();
        let d = edge(op, src, dst).unwrap();
        for w in 0..2 {
            delta[w] += d[w]
        }
        src = dst;
    }
    worst(delta) + EXIT[src]
}
// Re-score whole routes. Projection 1 minimizes the sum across scenarios.
// Ties retain the incumbent, starting with the unchanged public route.
fn portfolio(ops: &[u8], projections: &[usize]) -> Plan {
    let mut best = Plan {
        delta: 0,
        path: [b'P'; N],
        work: 0,
    };
    for &q in projections {
        let proposal = project(ops, 288, q).unwrap();
        best.work += proposal.work;
        let delta = rescore(ops, &proposal);
        if delta < best.delta {
            best.delta = delta;
            best.path = proposal.path;
        }
    }
    best
}
const TRIALS: [&[usize]; 4] = [&[0], &[1], &[1, 0], &[1, 0, 2, 3]];
fn verify(alphabet: &[u8]) {
    println!("alphabet={}", String::from_utf8_lossy(alphabet));
    let mut metrics = [
        (0, 0, 0, 0, String::new()),
        (0, 0, 0, 0, String::new()),
        (0, 0, 0, 0, String::new()),
        (0, 0, 0, 0, String::new()),
    ];
    assert_eq!(solve(b"AAA", 26), Err("fuel"));
    assert_eq!(solve(&[b'A'; 33], 999), Err("length"));
    assert_eq!(replay(b"R", b"S"), Err("unsupported"));
    assert_eq!(replay(b"AK", b"SS"), Err("unsupported"));
    assert_eq!(replay(b"A", b"S"), Ok(3)); // legal but loses
    assert_eq!(replay(b"A", b""), Err("shape"));
    assert_eq!(replay(b"A", b"?"), Err("state"));
    let (mut tested, mut wins, mut missed, mut suboptimal) = (0, 0, 0, 0);
    let mut max_gap = 0;
    let mut example = Vec::new();
    for n in 0..=6 {
        for mut key in 0..alphabet.len().pow(n) {
            let ops: Vec<_> = (0..n)
                .map(|_| {
                    let x = alphabet[key % alphabet.len()];
                    key /= alphabet.len();
                    x
                })
                .collect();
            let p = solve(&ops, 288).unwrap();
            let (exact, correlated) = oracle(&ops);
            assert_eq!(p.delta, exact);
            assert_eq!(replay(&ops, &p.path[..ops.len()]), Ok(exact));
            assert!(correlated <= exact && exact <= 0);
            tested += 1;
            wins += (exact < 0) as i32;
            missed += (exact == 0 && correlated < 0) as i32;
            // Under the two fixed scenarios, how much worse is the chosen path?
            for (k, t) in TRIALS.iter().enumerate() {
                let r = portfolio(&ops, t);
                let m = &mut metrics[k];
                assert!(r.delta >= correlated && r.delta <= 0);
                assert_eq!(r.delta, rescore(&ops, &r));
                m.0 += (r.delta < 0) as usize;
                m.1 += (r.delta == 0 && correlated < 0) as usize;
                m.2 += (r.delta > correlated) as usize;
                if r.delta - correlated > m.3 {
                    m.3 = r.delta - correlated;
                    m.4 = String::from_utf8_lossy(&ops).to_string();
                }
            }
            let gap = rescore(&ops, &p) - correlated;
            assert!(gap >= 0);
            suboptimal += (gap > 0) as i32;
            if gap > max_gap {
                max_gap = gap;
                example = ops
            }
        }
    }
    println!("regions={tested} exact_matches={tested} wins={wins} missed_wins={missed} suboptimal={suboptimal} max_gap={max_gap} witness={}",String::from_utf8_lossy(&example));
    for (i, (wins, misses, worse, gap, witness)) in metrics.iter().enumerate() {
        println!("projections={:?} wins={wins} missed_wins={misses} suboptimal={worse} max_gap={gap} witness={witness}",TRIALS[i]);
    }
}
fn examples() {
    assert_eq!(oracle(b"X").1, -2);
    assert_eq!(portfolio(b"X", TRIALS[1]).delta, 0);
    assert_eq!(portfolio(b"X", TRIALS[2]).delta, -2);
    for ops in [
        "A", "ALA", "ALAA", "AKAA", "AR", "RA", "AAR", "RRA", "AAAAA", "AAKAAA", "X",
    ] {
        let p = portfolio(ops.as_bytes(), TRIALS[1]);
        println!(
            "{ops:8} route={:8} delta={:3} correlated_opt={:3} checks={}",
            String::from_utf8_lossy(&p.path[..ops.len()]),
            p.delta,
            oracle(ops.as_bytes()).1,
            p.work
        );
    }
    // A public cut at a fixed window boundary can make both halves lose.
    let x = b"AAAA";
    assert!(
        solve(x, 288).unwrap().delta
            < solve(&x[..2], 288).unwrap().delta + solve(&x[2..], 288).unwrap().delta
    );
}
fn bench() {
    let mut data = [[b'A'; N]; 256];
    let mut rng = 713u32;
    for op in data.iter_mut().flatten() {
        rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        *op = b"AAAALLRK"[(rng >> 29) as usize];
    }
    for n in [2, 4, 8, 16, 32] {
        let routes: Vec<_> = data
            .iter()
            .map(|x| solve(&x[..n], 288).unwrap().path)
            .collect();
        for mode in ["edge", "mid", "pair", "four", "replay"] {
            let mut samples = [0u128; 11];
            let reps = 32768;
            for nanos in &mut samples {
                let t = Instant::now();
                for i in 0..reps {
                    let ops = black_box(&data[i % 256][..n]);
                    if mode == "replay" {
                        black_box(replay(ops, black_box(&routes[i % 256][..n])).unwrap());
                    } else {
                        let projections = match mode {
                            "edge" => TRIALS[0],
                            "mid" => TRIALS[1],
                            "pair" => TRIALS[2],
                            _ => TRIALS[3],
                        };
                        black_box(portfolio(ops, projections));
                    }
                }
                *nanos = t.elapsed().as_nanos() / reps as u128;
            }
            samples.sort();
            println!(
                "n={n:2} {:6} median={:4} ns/region min={} max={}",
                mode, samples[5], samples[0], samples[10]
            );
        }
    }
}
fn main() {
    verify(b"ALRK");
    verify(b"ALRKX");
    examples();
    bench()
}
