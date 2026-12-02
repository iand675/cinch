//! Bounded isolated-process execution shared by mutation schemata consumers.

use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub(crate) enum MutationRun {
    Passed,
    Failed(ExitStatus),
    TimedOut,
}

fn run_one(program: &Path, id: usize, timeout: Duration) -> Result<MutationRun, String> {
    let child = Command::new(program)
        .env("CINCH_MUTANT_ID", id.to_string())
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|error| format!("failed to start mutant #{id}: {error}"))?;
    wait_for_mutation(child, id, timeout)
}

fn wait_for_mutation(mut child: std::process::Child, id: usize, timeout: Duration) -> Result<MutationRun, String> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                #[cfg(unix)]
                {
                    use std::os::unix::process::ExitStatusExt;
                    if status.signal() == Some(14) { return Ok(MutationRun::TimedOut); }
                }
                return Ok(if status.success() { MutationRun::Passed } else { MutationRun::Failed(status) });
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("failed to reap mutant #{id}: {error}"));
            }
        }
        let now = Instant::now();
        if now >= deadline {
            // Reap even when the process exits concurrently with cancellation.
            let _ = child.kill();
            child.wait().map_err(|error| format!("failed to reap timed-out mutant #{id}: {error}"))?;
            return Ok(MutationRun::TimedOut);
        }
        std::thread::sleep((deadline - now).min(Duration::from_millis(1)));
    }
}

pub(crate) fn run_mutation_processes(
    program: &Path,
    ids: &[usize],
    jobs: usize,
    timeout: Duration,
) -> Result<Vec<(usize, MutationRun)>, String> {
    if timeout.is_zero() { return Err("mutation deadline must be positive".into()); }
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..jobs.max(1).min(ids.len()) {
            workers.push(scope.spawn(|| {
                let mut completed = Vec::new();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&id) = ids.get(index) else { break };
                    completed.push(run_one(program, id, timeout).map(|outcome| (index, id, outcome)));
                }
                completed
            }));
        }
        let mut completed = Vec::with_capacity(ids.len());
        for worker in workers {
            completed.extend(worker.join().map_err(|_| "mutation worker panicked".to_string())?);
        }
        completed.into_iter().collect::<Result<Vec<_>, String>>()
    })?;
    results.sort_unstable_by_key(|(index, _, _)| *index);
    Ok(results.into_iter().map(|(_, id, outcome)| (id, outcome)).collect())
}

#[derive(Debug)]
pub(crate) struct MutationTestCase {
    pub mutant_id: usize,
    pub test_index: usize,
    pub should_fail: bool,
    pub fail_expected: Option<String>,
    pub timeout: Duration,
}

#[derive(Debug)]
pub(crate) enum MutationTestRun {
    Passed,
    Failed(String),
    TimedOut,
}

fn run_test_case(program: &Path, case: &MutationTestCase) -> Result<MutationTestRun, String> {
    use std::io::{Read, Seek, SeekFrom};
    if case.timeout.is_zero() { return Err("mutation test deadline must be positive".into()); }
    let mut stdout = tempfile::tempfile().map_err(|error| error.to_string())?;
    let mut stderr = tempfile::tempfile().map_err(|error| error.to_string())?;
    let child = Command::new(program)
        .env("CINCH_MUTANT_ID", case.mutant_id.to_string())
        .env("CINCH_MUTATION_TEST_INDEX", case.test_index.to_string())
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().map_err(|error| error.to_string())?)
        .stderr(stderr.try_clone().map_err(|error| error.to_string())?)
        .spawn().map_err(|error| format!("failed to launch mutation test: {error}"))?;
    let outcome = wait_for_mutation(child, case.mutant_id, case.timeout)?;
    if matches!(outcome, MutationRun::TimedOut) { return Ok(MutationTestRun::TimedOut); }
    let succeeded = matches!(outcome, MutationRun::Passed);
    let mut capture_truncated = false;
    let mut expected_matched = false;
    let mut output = String::new();
    for stream in [&mut stdout, &mut stderr] {
        capture_truncated |= stream.metadata().map_err(|error| error.to_string())?.len() > 4 * 1024 * 1024;
        stream.seek(SeekFrom::Start(0)).map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        stream.take(4 * 1024 * 1024).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        let text = String::from_utf8_lossy(&bytes);
        expected_matched |= case.fail_expected.as_ref().is_some_and(|expected| text.contains(expected));
        output.push_str(&text);
    }
    if case.should_fail {
        if succeeded { return Ok(MutationTestRun::Failed("expected test failure, but exited successfully".into())); }
        if let Some(expected) = &case.fail_expected {
            if !expected_matched {
                if capture_truncated {
                    return Err("mutation test output exceeded the capture limit before its expected failure message could be established".into());
                }
                return Ok(MutationTestRun::Failed(format!("expected failure output containing {expected:?}, got {output}")));
            }
        }
        Ok(MutationTestRun::Passed)
    } else if succeeded {
        Ok(MutationTestRun::Passed)
    } else {
        Ok(MutationTestRun::Failed(output))
    }
}

/// Results preserve input order, so caller-side mutant aggregation is stable.
pub(crate) fn run_mutation_tests(program: &Path, cases: &[MutationTestCase], jobs: usize) -> Result<Vec<MutationTestRun>, String> {
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for _ in 0..jobs.max(1).min(cases.len()) {
            workers.push(scope.spawn(|| {
                let mut completed = Vec::new();
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(index) else { break };
                    completed.push(run_test_case(program, case).map(|outcome| (index, outcome)));
                }
                completed
            }));
        }
        let mut completed = Vec::with_capacity(cases.len());
        for worker in workers {
            completed.extend(worker.join().map_err(|_| "mutation test worker panicked".to_string())?);
        }
        completed.into_iter().collect::<Result<Vec<_>, String>>()
    })?;
    results.sort_unstable_by_key(|(index, _)| *index);
    Ok(results.into_iter().map(|(_, outcome)| outcome).collect())
}
