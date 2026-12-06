//! macOS kqueue driver shared by the runtime and compiler CLI.

#[path = "sys/watch_darwin.rs"]
mod sys;

use super::watch_core::{OsWatchDriver, RawOsEvent, WakeTrigger};
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sys::Kevent;

const EVFILT_READ: i16 = -1;
const EVFILT_VNODE: i16 = -4;
const EV_ADD: u16 = 0x0001;
const EV_ENABLE: u16 = 0x0004;
const EV_CLEAR: u16 = 0x0020;

const NOTE_DELETE: u32 = 0x0000_0001;
const NOTE_WRITE: u32 = 0x0000_0002;
const NOTE_EXTEND: u32 = 0x0000_0004;
const NOTE_ATTRIB: u32 = 0x0000_0008;
const NOTE_LINK: u32 = 0x0000_0010;
const NOTE_RENAME: u32 = 0x0000_0020;
const NOTE_REVOKE: u32 = 0x0000_0040;

const VNODE_FLAGS: u32 =
    NOTE_DELETE | NOTE_WRITE | NOTE_EXTEND | NOTE_ATTRIB | NOTE_LINK | NOTE_RENAME | NOTE_REVOKE;

struct VnodeWatch {
    _file: File,
    rel_path: String,
    identity: (u64, u64),
    is_dir: bool,
}

struct PipeWake(Mutex<io::PipeWriter>);

impl WakeTrigger for PipeWake {
    fn wake(&self) {
        let _ = self.0.lock().unwrap_or_else(|e| e.into_inner()).write(&[1]);
    }
}

pub struct KqueueDriver {
    queue: OwnedFd,
    wake_reader: io::PipeReader,
    wake: Arc<PipeWake>,
    by_fd: HashMap<i32, VnodeWatch>,
    by_path: HashMap<String, i32>,
    watched_dirs: usize,
    unwatched: HashMap<String, bool>,
    poll_interval: Duration,
    last_poll: Instant,
}

impl KqueueDriver {
    pub fn new(poll_ms: u64) -> Result<Self, String> {
        let queue = sys::create_queue().map_err(|error| format!("kqueue failed: {error}"))?;
        let (wake_reader, wake_writer) =
            io::pipe().map_err(|error| format!("watch wake pipe failed: {error}"))?;
        sys::set_nonblocking(&wake_reader)
            .and_then(|_| sys::set_nonblocking(&wake_writer))
            .map_err(|error| format!("watch wake pipe setup failed: {error}"))?;
        let changes = [Kevent {
            ident: wake_reader.as_raw_fd() as usize,
            filter: EVFILT_READ,
            flags: EV_ADD | EV_ENABLE | EV_CLEAR,
            ..Kevent::default()
        }];
        sys::kevent_wait(&queue, &changes, &mut [], Some(0))
            .map_err(|error| format!("kevent wake registration failed: {error}"))?;
        Ok(Self {
            queue,
            wake_reader,
            wake: Arc::new(PipeWake(Mutex::new(wake_writer))),
            by_fd: HashMap::new(),
            by_path: HashMap::new(),
            watched_dirs: 0,
            unwatched: HashMap::new(),
            poll_interval: Duration::from_millis(poll_ms.max(50)),
            last_poll: Instant::now(),
        })
    }

    fn remove_path(&mut self, rel_path: &str) {
        self.unwatched.remove(rel_path);
        if let Some(watch) = self
            .by_path
            .remove(rel_path)
            .and_then(|fd| self.by_fd.remove(&fd))
        {
            self.watched_dirs -= usize::from(watch.is_dir);
        }
    }

    // kqueue monitors the opened vnode. Reopen when a rename or atomic
    // save leaves a different inode at the same path.
    fn watch_path(&mut self, abs: &Path, rel: &str, metadata: &Metadata) -> Result<bool, String> {
        let identity = (metadata.dev(), metadata.ino());
        let is_dir = metadata.is_dir();
        if let Some(&fd) = self.by_path.get(rel) {
            let current = &self.by_fd[&fd];
            if current.identity == identity && current.is_dir == is_dir {
                return Ok(false);
            }
        }
        self.remove_path(rel);
        let opened = self.open_watch(abs, identity, is_dir);
        let file = match opened {
            Ok(file) => file,
            Err(error) => {
                // Descriptor limits and races opening a replaced path must
                // not silently drop coverage. Retry these paths on a timer.
                self.unwatched.insert(rel.to_string(), is_dir);
                return Err(error);
            }
        };
        let fd = file.as_raw_fd();
        self.by_path.insert(rel.to_string(), fd);
        self.by_fd.insert(
            fd,
            VnodeWatch {
                _file: file,
                rel_path: rel.to_string(),
                identity,
                is_dir,
            },
        );
        self.watched_dirs += usize::from(is_dir);
        Ok(true)
    }

    fn open_watch(&self, path: &Path, identity: (u64, u64), is_dir: bool) -> Result<File, String> {
        let file = sys::open_event_file(path)
            .map_err(|error| format!("watch open {}: {error}", path.display()))?;
        let actual = file.metadata().map_err(|error| error.to_string())?;
        let expected_type = if is_dir {
            actual.is_dir()
        } else {
            actual.is_file()
        };
        if (actual.dev(), actual.ino()) != identity || !expected_type {
            return Err(format!(
                "watch path `{}` changed while opening",
                path.display()
            ));
        }
        let changes = [Kevent {
            ident: file.as_raw_fd() as usize,
            filter: EVFILT_VNODE,
            flags: EV_ADD | EV_ENABLE | EV_CLEAR,
            fflags: VNODE_FLAGS,
            data: 0,
            udata: std::ptr::null_mut(),
        }];
        sys::kevent_wait(&self.queue, &changes, &mut [], Some(0)).map_err(|error| {
            format!("kevent registration failed for {}: {error}", path.display())
        })?;
        Ok(file)
    }

    fn path_event(rel_path: String, is_dir: bool) -> RawOsEvent {
        if is_dir {
            RawOsEvent::DirChanged { rel_dir: rel_path }
        } else {
            RawOsEvent::PathTouched { rel_path, is_dir }
        }
    }

    fn drain_wake_pipe(&mut self) {
        let mut bytes = [0; 64];
        while matches!(self.wake_reader.read(&mut bytes), Ok(count) if count > 0) {}
    }
}

impl OsWatchDriver for KqueueDriver {
    fn backend_name(&self) -> &'static str {
        "kqueue"
    }

    fn is_event_driven(&self) -> bool {
        true
    }

    fn add_dir(&mut self, abs_dir: &Path, rel_dir: &str) -> Result<(), String> {
        let metadata = std::fs::symlink_metadata(abs_dir).map_err(|error| error.to_string())?;
        if !metadata.is_dir() {
            return Err(format!(
                "watch path `{}` is no longer a directory",
                abs_dir.display()
            ));
        }
        self.watch_path(abs_dir, rel_dir, &metadata).map(|_| ())
    }

    fn remove_dir(&mut self, rel_dir: &str) {
        let paths: Vec<String> = self
            .by_path
            .keys()
            .chain(self.unwatched.keys())
            .filter(|path| {
                *path == rel_dir
                    || path
                        .strip_prefix(rel_dir)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .cloned()
            .collect();
        for path in paths {
            self.remove_path(&path);
        }
    }

    fn rename_dir(&mut self, old_rel: &str, new_rel: &str) {
        if old_rel == new_rel {
            return;
        }
        let updates: Vec<_> = self
            .by_path
            .iter()
            .filter_map(|(path, &fd)| {
                let rest = path.strip_prefix(old_rel)?;
                if rest.is_empty() || rest.starts_with('/') {
                    Some((fd, path.clone(), format!("{new_rel}{rest}")))
                } else {
                    None
                }
            })
            .collect();
        for (fd, old, new) in updates {
            self.by_path.remove(&old);
            self.remove_path(&new);
            if let Some(watch) = self.by_fd.get_mut(&fd) {
                watch.rel_path.clone_from(&new);
                self.by_path.insert(new, fd);
            }
        }
    }

    fn update_file_watch(&mut self, abs: &Path, rel: &str, metadata: Option<&Metadata>) -> bool {
        match metadata {
            Some(meta) if meta.is_file() => self.watch_path(abs, rel, meta).unwrap_or(false),
            Some(meta) if meta.is_dir() => {
                let is_file_watch = self
                    .by_path
                    .get(rel)
                    .is_some_and(|fd| !self.by_fd[fd].is_dir)
                    || self.unwatched.get(rel) == Some(&false);
                if is_file_watch {
                    self.remove_path(rel);
                }
                false
            }
            _ => {
                self.remove_path(rel);
                false
            }
        }
    }

    fn watched_dir_count(&self) -> usize {
        self.watched_dirs
    }

    fn wait_events(
        &mut self,
        timeout_ms: Option<u64>,
        out: &mut Vec<RawOsEvent>,
    ) -> Result<(), String> {
        let timeout_ms = if self.unwatched.is_empty() {
            timeout_ms
        } else {
            let remaining = self.poll_interval.saturating_sub(self.last_poll.elapsed());
            let poll_ms = remaining.as_nanos().div_ceil(1_000_000) as u64;
            Some(timeout_ms.map_or(poll_ms, |wait| wait.min(poll_ms)))
        };
        let mut events = [Kevent::default(); 64];
        let n = match sys::kevent_wait(&self.queue, &[], &mut events, timeout_ms) {
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(()),
            Err(error) => return Err(format!("kevent wait failed: {error}")),
        };
        for ev in &events[..n] {
            if ev.ident == self.wake_reader.as_raw_fd() as usize {
                self.drain_wake_pipe();
                out.push(RawOsEvent::Wakeup);
            } else if ev.filter == EVFILT_VNODE {
                let fd = ev.ident as i32;
                if let Some(watch) = self.by_fd.get(&fd) {
                    let rel = watch.rel_path.clone();
                    let is_dir = watch.is_dir;
                    if ev.fflags & NOTE_REVOKE != 0 {
                        self.remove_path(&rel);
                    }
                    out.push(Self::path_event(rel, is_dir));
                }
            }
        }
        if !self.unwatched.is_empty() && self.last_poll.elapsed() >= self.poll_interval {
            self.last_poll = Instant::now();
            out.extend(
                self.unwatched
                    .iter()
                    .map(|(rel, &is_dir)| Self::path_event(rel.clone(), is_dir)),
            );
        }
        Ok(())
    }

    fn wake_handle(&self) -> Arc<dyn WakeTrigger> {
        self.wake.clone()
    }
}

#[cfg(test)]
#[test]
fn stale_file_registration_polls_and_then_rearms() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("cinch-vnode-rearm-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("Watched.cinch");
    let replacement = root.join("Replacement.cinch");
    std::fs::write(&path, "original").unwrap();
    let stale = std::fs::symlink_metadata(&path).unwrap();
    std::fs::write(&replacement, "replacement").unwrap();
    std::fs::rename(&replacement, &path).unwrap();

    let mut driver = KqueueDriver::new(50).unwrap();
    assert!(driver.watch_path(&path, "Watched.cinch", &stale).is_err());
    let mut events = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    while events.is_empty() && Instant::now() < deadline {
        driver.wait_events(Some(100), &mut events).unwrap();
    }
    assert!(matches!(events.as_slice(),
        [RawOsEvent::PathTouched { rel_path, is_dir: false }] if rel_path == "Watched.cinch"
    ));

    let current = std::fs::symlink_metadata(&path).unwrap();
    assert!(driver.watch_path(&path, "Watched.cinch", &current).unwrap());
    assert!(driver.unwatched.is_empty());
    std::fs::write(&path, "ordinary write").unwrap();
    events.clear();
    let deadline = Instant::now() + Duration::from_secs(2);
    while events.is_empty() && Instant::now() < deadline {
        driver.wait_events(Some(100), &mut events).unwrap();
    }
    assert!(matches!(events.as_slice(),
        [RawOsEvent::PathTouched { rel_path, is_dir: false }] if rel_path == "Watched.cinch"
    ));

    drop(driver);
    std::fs::remove_dir_all(&root).unwrap();
}
