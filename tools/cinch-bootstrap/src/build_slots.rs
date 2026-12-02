//! Cross-process build semaphore (1:1 port of tooling/build_slots.py).
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::sys::{flock_file, LOCK_EX, LOCK_NB, LOCK_UN};

pub const DEFAULT_SLOTS: usize = 6;

static HELD: Mutex<Vec<File>> = Mutex::new(Vec::new());

pub fn slot_count() -> Result<usize, String> {
    let raw = env::var("CINCH_BUILD_SLOTS").unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(DEFAULT_SLOTS);
    }
    let val: usize = trimmed
        .parse()
        .map_err(|_| "CINCH_BUILD_SLOTS must be a positive integer".to_string())?;
    if val < 1 {
        return Err("CINCH_BUILD_SLOTS must be a positive integer".to_string());
    }
    Ok(val)
}

pub fn slot_directory() -> Result<PathBuf, String> {
    let dir = match env::var("CINCH_BUILD_SLOTS_DIR") {
        Ok(raw) if !raw.is_empty() => PathBuf::from(raw),
        _ => env::temp_dir().join("cinch-build-slots"),
    };
    fs::create_dir_all(&dir).map_err(|e| format!("create slot dir {}: {e}", dir.display()))?;
    Ok(dir)
}

pub struct SlotGuard {
    _file: File,
}

pub fn hold(owner: &str) -> Result<(), String> {
    let mut held = HELD.lock().unwrap();
    if !held.is_empty() {
        return Ok(());
    }
    let file = acquire(owner, Duration::from_millis(250), None)?;
    held.push(file);
    Ok(())
}

pub fn acquire_slot(owner: &str, poll: Duration) -> Result<SlotGuard, String> {
    let file = acquire(owner, poll, None)?;
    Ok(SlotGuard { _file: file })
}

pub fn acquire_slot_with_hook<F>(owner: &str, poll: Duration, mut hook: F) -> Result<SlotGuard, String>
where
    F: FnMut(Duration),
{
    let file = acquire(owner, poll, Some(&mut hook))?;
    Ok(SlotGuard { _file: file })
}

fn acquire(
    owner: &str,
    poll: Duration,
    mut sleep_hook: Option<&mut dyn FnMut(Duration)>,
) -> Result<File, String> {
    let count = slot_count()?;
    let directory = slot_directory()?;
    let admission = OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("admission.lock"))
        .map_err(|e| format!("open admission.lock: {e}"))?;
    flock_file(&admission, LOCK_EX).map_err(|e| format!("flock admission.lock: {e}"))?;
    loop {
        for index in 0..count {
            let mut handle = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .open(directory.join(format!("{index}.lock")))
                .map_err(|e| format!("open slot lock {index}: {e}"))?;
            match flock_file(&handle, LOCK_EX | LOCK_NB) {
                Ok(()) => {
                    if !owner.is_empty() {
                        let _ = handle.seek(SeekFrom::Start(0));
                        let _ = handle.set_len(0);
                        let _ = writeln!(handle, "{owner} {}", std::process::id());
                        let _ = handle.flush();
                    }
                    return Ok(handle);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    continue;
                }
                Err(_) => {
                    continue;
                }
            }
        }
        if let Some(ref mut hook) = sleep_hook {
            hook(poll);
        } else {
            thread::sleep(poll);
        }
    }
}

pub fn status() -> Result<Vec<(usize, String)>, String> {
    let directory = slot_directory()?;
    let count = slot_count()?;
    let mut held = Vec::new();
    for index in 0..count {
        let path = directory.join(format!("{index}.lock"));
        if !path.is_file() {
            continue;
        }
        let mut handle = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| format!("open {}: {e}", path.display()))?;
        match flock_file(&handle, LOCK_EX | LOCK_NB) {
            Ok(()) => {
                let _ = flock_file(&handle, LOCK_UN);
            }
            Err(_) => {
                let _ = handle.seek(SeekFrom::Start(0));
                let mut text = String::new();
                let _ = handle.read_to_string(&mut text);
                held.push((index, text.trim().to_string()));
            }
        }
    }
    Ok(held)
}
