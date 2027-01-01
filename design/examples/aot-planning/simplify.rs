// Standalone counterfactual. Run with rustc -O simplify.rs -o /tmp/simplify.
// Reuse the exact costs, search and exhaustive enumeration from the first study.
#[allow(dead_code)]
mod original {
    include!("planner.rs");

    fn uniform(ops: &[u8]) -> i32 {
        let mut best = 0;
        'candidate: for s in 1..=2 {
            let mut d = ENTER[s];
            for &op in ops {
                let Some(worker_price) = worker(op, s) else {
                    continue 'candidate;
                };
                let base = worker(op, 0).unwrap();
                for i in 0..2 {
                    d[i] += worker_price[i] - base[i];
                }
            }
            best = best.min(worst(d) + EXIT[s]);
        }
        best
    }

    pub fn study(alphabet: &[u8]) {
        let mut m = Vec::new();
        m.resize(5, (0, 0, 0, 0, String::new()));
        let mut n = 0;
        let mut wins = 0;
        let mut oracle_savings = 0;
        for len in 1..=6 {
            for mut key in 0..alphabet.len().pow(len) {
                let ops: Vec<_> = (0..len)
                    .map(|_| {
                        let op = alphabet[key % alphabet.len()];
                        key /= alphabet.len();
                        op
                    })
                    .collect();
                let opt = oracle(&ops).1;
                let u = uniform(&ops);
                let single = portfolio(&ops, TRIALS[1]).delta;
                let old = portfolio(&ops, TRIALS[2]).delta;
                n += 1;
                wins += i32::from(opt < 0);
                oracle_savings -= opt;
                for (idx, score) in [u, single, u.min(single), old, u.min(old)]
                    .into_iter()
                    .enumerate()
                {
                    assert!(opt <= score && score <= 0);
                    let a = &mut m[idx];
                    a.0 += i32::from(score == 0 && opt < 0);
                    a.1 += i32::from(score != opt);
                    a.2 += score - opt;
                    if score - opt > a.3 {
                        a.3 = score - opt;
                        a.4 = String::from_utf8_lossy(&ops).to_string()
                    }
                }
            }
        }
        println!(
            "{} regions={n} potential_wins={wins} oracle_savings={oracle_savings}",
            String::from_utf8_lossy(alphabet)
        );
        for (method, (missed, worse, lost, gap, witness)) in [
            "uniform",
            "mean",
            "uniform_plus_mean",
            "two_scores",
            "uniform_plus_two",
        ]
        .iter()
        .zip(m)
        {
            println!("{method} missed={missed} suboptimal={worse} lost_units={lost} max_gap={gap} witness={witness}")
        }
    }

    pub fn boundaries() {
        // K must end a region. Count the previously published misses on inputs with K.
        let mut errors = 0;
        let mut split_errors = 0;
        let mut tested = 0;
        for len in 2..=6 {
            for mut key in 0..5usize.pow(len) {
                let ops: Vec<_> = (0..len)
                    .map(|_| {
                        let op = b"ALRXK"[key % 5];
                        key /= 5;
                        op
                    })
                    .collect();
                if !ops.contains(&b'K') {
                    continue;
                }
                let joined = oracle(&ops).1;
                tested += 1;
                errors += i32::from(portfolio(&ops, TRIALS[2]).delta > joined);
                for fragment in ops.split(|&x| x == b'K') {
                    split_errors += i32::from(oracle(fragment).1 < uniform(fragment));
                }
            }
        }
        println!("with_snapshot={tested} two_score_joined_suboptimal={errors} uniform_split_suboptimal_fragments={split_errors}");
    }
}
fn main() {
    original::study(b"ALR");
    original::study(b"ALRX");
    if std::env::args().len() == 1 {
        original::boundaries();
    }
}
