//! Watchman-class file watcher engine for the `cinch` CLI (`cinch watch`,
//! `cinch hotpatch watch`).
//!
//! Shares the Watchman core and Darwin kqueue driver with `cinchruntime`.
//! The Linux CLI binds `inotify` and `poll` via `libc`.

#[path = "../runtime/src/watch_core.rs"]
pub mod watch_core;

use std::path::Path;

pub use watch_core::{
    glob_matches, ChangeKind, EntryType, FileEntry, OsWatchDriver, PollDriver, QueryResult,
    RawOsEvent, WakeTrigger, WatchConfig, WatchEvent, WatchExpr, WatchStats, Watcher,
};

#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::ffi::CString;
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
struct LibcPipeWake {
    write_fd: Mutex<i32>,
}

#[cfg(target_os = "linux")]
impl WakeTrigger for LibcPipeWake {
    fn wake(&self) {
        let fd = *self.write_fd.lock().unwrap_or_else(|e| e.into_inner());
        if fd >= 0 {
            let b = [1u8];
            unsafe {
                let _ = libc::write(fd, b.as_ptr().cast(), 1);
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for LibcPipeWake {
    fn drop(&mut self) {
        let mut fd = self.write_fd.lock().unwrap_or_else(|e| e.into_inner());
        if *fd >= 0 {
            unsafe {
                libc::close(*fd);
            }
            *fd = -1;
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_libc {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    use std::time::Duration;
    use watch_core::{PendingMoves, COOKIE_PREFIX};

    const DIR_MASK: u32 = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MODIFY
        | libc::IN_ATTRIB
        | libc::IN_CLOSE_WRITE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_DELETE_SELF
        | libc::IN_MOVE_SELF
        | libc::IN_ONLYDIR;

    pub struct LibcInotifyDriver {
        inotify_fd: i32,
        wake_read_fd: i32,
        wake: Arc<LibcPipeWake>,
        wd_to_rel: HashMap<i32, String>,
        rel_to_wd: HashMap<String, i32>,
        pending_moves: PendingMoves,
        read_buf: Vec<u8>,
    }

    impl LibcInotifyDriver {
        #[crate::grows_stack]
        pub fn new() -> Result<Self, String> {
            let ifd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
            if ifd < 0 {
                return Err(format!(
                    "inotify_init1 failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let mut pipe_fds = [0i32; 2];
            if unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } < 0
            {
                let err = std::io::Error::last_os_error();
                unsafe {
                    libc::close(ifd);
                }
                return Err(format!("pipe2 failed: {err}"));
            }
            Ok(Self {
                inotify_fd: ifd,
                wake_read_fd: pipe_fds[0],
                wake: Arc::new(LibcPipeWake {
                    write_fd: Mutex::new(pipe_fds[1]),
                }),
                wd_to_rel: HashMap::new(),
                rel_to_wd: HashMap::new(),
                pending_moves: PendingMoves::default(),
                read_buf: vec![0u8; 64 * 1024],
            })
        }

        fn drain_wake_pipe(&self) {
            let mut tmp = [0u8; 64];
            loop {
                let n = unsafe { libc::read(self.wake_read_fd, tmp.as_mut_ptr().cast(), tmp.len()) };
                if n <= 0 {
                    break;
                }
            }
        }
    }

    impl Drop for LibcInotifyDriver {
        fn drop(&mut self) {
            if self.inotify_fd >= 0 {
                unsafe {
                    libc::close(self.inotify_fd);
                }
                self.inotify_fd = -1;
            }
            if self.wake_read_fd >= 0 {
                unsafe {
                    libc::close(self.wake_read_fd);
                }
                self.wake_read_fd = -1;
            }
        }
    }

    impl OsWatchDriver for LibcInotifyDriver {
        fn backend_name(&self) -> &'static str {
            "inotify"
        }
        fn is_event_driven(&self) -> bool {
            true
        }
        fn add_dir(&mut self, abs_dir: &Path, rel_dir: &str) -> Result<(), String> {
            if self.rel_to_wd.contains_key(rel_dir) {
                return Ok(());
            }
            let cpath = CString::new(abs_dir.as_os_str().as_bytes())
                .map_err(|_| format!("NUL byte in path `{}`", abs_dir.display()))?;
            let wd = unsafe { libc::inotify_add_watch(self.inotify_fd, cpath.as_ptr(), DIR_MASK) };
            if wd < 0 {
                return Err(format!(
                    "inotify_add_watch(`{}`) failed: {}",
                    abs_dir.display(),
                    std::io::Error::last_os_error()
                ));
            }
            if let Some(old_rel) = self.wd_to_rel.insert(wd, rel_dir.to_string()) {
                if old_rel != rel_dir {
                    self.rel_to_wd.remove(&old_rel);
                }
            }
            self.rel_to_wd.insert(rel_dir.to_string(), wd);
            Ok(())
        }
        fn remove_dir(&mut self, rel_dir: &str) {
            let to_remove: Vec<(String, i32)> = self
                .rel_to_wd
                .iter()
                .filter(|(k, _)| {
                    *k == rel_dir
                        || (!rel_dir.is_empty()
                            && k.strip_prefix(rel_dir)
                                .is_some_and(|rest| rest.starts_with('/')))
                })
                .map(|(k, &wd)| (k.clone(), wd))
                .collect();
            for (k, wd) in to_remove {
                self.rel_to_wd.remove(&k);
                self.wd_to_rel.remove(&wd);
                unsafe {
                    let _ = libc::inotify_rm_watch(self.inotify_fd, wd);
                }
            }
        }
        fn rename_dir(&mut self, old_rel: &str, new_rel: &str) {
            let updates: Vec<(i32, String, String)> = self
                .wd_to_rel
                .iter()
                .filter_map(|(&wd, rel)| {
                    if rel == old_rel {
                        Some((wd, rel.clone(), new_rel.to_string()))
                    } else if let Some(rest) = rel.strip_prefix(old_rel) {
                        if rest.starts_with('/') {
                            Some((wd, rel.clone(), format!("{new_rel}{rest}")))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                })
                .collect();
            for (wd, old_k, new_k) in updates {
                self.rel_to_wd.remove(&old_k);
                self.wd_to_rel.insert(wd, new_k.clone());
                self.rel_to_wd.insert(new_k, wd);
            }
        }
        fn watched_dir_count(&self) -> usize {
            self.wd_to_rel.len()
        }
        fn wait_events(
            &mut self,
            timeout_ms: Option<u64>,
            out: &mut Vec<RawOsEvent>,
        ) -> Result<(), String> {
            let mut fds = [
                libc::pollfd {
                    fd: self.inotify_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: self.wake_read_fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let timeout = match timeout_ms {
                Some(ms) => ms.min(i32::MAX as u64) as i32,
                None => -1,
            };
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
            if ready < 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EINTR) {
                    return Ok(());
                }
                return Err(format!("poll failed: {err}"));
            }
            if (fds[1].revents & libc::POLLIN) != 0 {
                self.drain_wake_pipe();
                out.push(RawOsEvent::Wakeup);
            }
            if (fds[0].revents & libc::POLLIN) != 0 {
                loop {
                    let n = unsafe {
                        libc::read(
                            self.inotify_fd,
                            self.read_buf.as_mut_ptr().cast(),
                            self.read_buf.len(),
                        )
                    };
                    if n < 0 {
                        let err = std::io::Error::last_os_error();
                        if matches!(err.raw_os_error(), Some(libc::EAGAIN) | Some(libc::EINTR)) {
                            break;
                        }
                        return Err(format!("inotify read failed: {err}"));
                    }
                    if n == 0 {
                        break;
                    }
                    let total = n as usize;
                    let mut offset = 0usize;
                    let hdr_size = std::mem::size_of::<libc::inotify_event>();
                    while offset + hdr_size <= total {
                        let hdr = unsafe {
                            std::ptr::read_unaligned(
                                self.read_buf.as_ptr().add(offset) as *const libc::inotify_event
                            )
                        };
                        let name_len = hdr.len as usize;
                        let next_offset = offset + hdr_size + name_len;
                        if next_offset > total {
                            break;
                        }
                        let name_bytes = &self.read_buf[offset + hdr_size..next_offset];
                        let nul = name_bytes
                            .iter()
                            .position(|&b| b == 0)
                            .unwrap_or(name_bytes.len());
                        let name = String::from_utf8_lossy(&name_bytes[..nul]).into_owned();
                        offset = next_offset;

                        if (hdr.mask & libc::IN_Q_OVERFLOW) != 0 {
                            out.push(RawOsEvent::Overflow);
                            continue;
                        }
                        if (hdr.mask & libc::IN_IGNORED) != 0 {
                            if let Some(rel) = self.wd_to_rel.remove(&hdr.wd) {
                                if self.rel_to_wd.get(&rel) == Some(&hdr.wd) {
                                    self.rel_to_wd.remove(&rel);
                                }
                            }
                            continue;
                        }
                        if name.starts_with(COOKIE_PREFIX) {
                            if (hdr.mask & (libc::IN_CREATE | libc::IN_DELETE)) != 0 {
                                out.push(RawOsEvent::CookieObserved(name));
                            }
                            continue;
                        }
                        let Some(dir_rel) = self.wd_to_rel.get(&hdr.wd).cloned() else {
                            continue;
                        };
                        let rel_path = if name.is_empty() {
                            dir_rel.clone()
                        } else if dir_rel.is_empty() {
                            name
                        } else {
                            format!("{dir_rel}/{name}")
                        };
                        let is_dir = (hdr.mask & libc::IN_ISDIR) != 0
                            || (hdr.mask & (libc::IN_DELETE_SELF | libc::IN_MOVE_SELF)) != 0;

                        if (hdr.mask & libc::IN_MOVED_FROM) != 0 {
                            if hdr.cookie != 0 {
                                self.pending_moves
                                    .record_from(hdr.cookie, rel_path, is_dir);
                            } else {
                                out.push(RawOsEvent::PathTouched { rel_path, is_dir });
                            }
                        } else if (hdr.mask & libc::IN_MOVED_TO) != 0 {
                            if let Some((from_rel, from_is_dir)) =
                                self.pending_moves.take_to(hdr.cookie)
                            {
                                out.push(RawOsEvent::Renamed {
                                    from_rel,
                                    to_rel: rel_path,
                                    is_dir: is_dir || from_is_dir,
                                });
                            } else {
                                out.push(RawOsEvent::PathTouched { rel_path, is_dir });
                            }
                        } else if (hdr.mask & (libc::IN_DELETE_SELF | libc::IN_MOVE_SELF)) != 0 {
                            out.push(RawOsEvent::DirChanged { rel_dir: dir_rel });
                        } else {
                            out.push(RawOsEvent::PathTouched { rel_path, is_dir });
                        }
                    }
                }
            }
            self.pending_moves
                .expire_stale(Duration::from_millis(25), out);
            Ok(())
        }
        fn wake_handle(&self) -> Arc<dyn WakeTrigger> {
            self.wake.clone()
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "../runtime/src/watch_darwin.rs"]
mod darwin_driver;

pub fn start_watcher(root: &Path, cfg: WatchConfig) -> Result<Watcher, String> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(driver) = linux_libc::LibcInotifyDriver::new() {
            return Watcher::start(root, cfg, driver);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(driver) = darwin_driver::KqueueDriver::new(cfg.poll_fallback_ms) {
            return Watcher::start(root, cfg, driver);
        }
    }
    let poll_ms = cfg.poll_fallback_ms;
    Watcher::start(root, cfg, PollDriver::new(poll_ms))
}
