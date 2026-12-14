//! Native Watchman-class file watcher runtime (`Effect.Watch` & self-hosted
//! compiler `--watch-*` C ABI).
//!
//! Uses raw OS kernel notification APIs via `crate::sys`:
//! - Linux: `inotify_init1` + `inotify_add_watch` + `ppoll` + wakeup `pipe2`
//! - macOS: `kqueue` + `EVFILT_VNODE` (`O_EVTONLY`) + wakeup `pipe`
//! - Other targets (WASI / freestanding): portable recrawl driver.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(target_os = "linux")]
use std::time::Duration;

use crate::watch_core::{
    OsWatchDriver, PollDriver, QueryResult, RawOsEvent, WakeTrigger, WatchConfig, WatchExpr,
    WatchStats, Watcher,
};

#[cfg(target_os = "linux")]
use crate::watch_core::{PendingMoves, COOKIE_PREFIX};

// ---------------------------------------------------------------------------
// Platform Native Drivers (using crate::sys — zero external crate deps)
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "linux", target_os = "macos"))]
struct PipeWake {
    write_fd: Mutex<i64>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl WakeTrigger for PipeWake {
    fn wake(&self) {
        let fd = *self.write_fd.lock().unwrap_or_else(|e| e.into_inner());
        if fd >= 0 {
            let b = [1u8];
            let _ = crate::sys::write(fd, &b);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for PipeWake {
    fn drop(&mut self) {
        let mut fd = self.write_fd.lock().unwrap_or_else(|e| e.into_inner());
        if *fd >= 0 {
            let _ = crate::sys::close(*fd);
            *fd = -1;
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_driver {
    use super::*;

    const IN_MODIFY: u32 = 0x0000_0002;
    const IN_ATTRIB: u32 = 0x0000_0004;
    const IN_CLOSE_WRITE: u32 = 0x0000_0008;
    const IN_MOVED_FROM: u32 = 0x0000_0040;
    const IN_MOVED_TO: u32 = 0x0000_0080;
    const IN_CREATE: u32 = 0x0000_0100;
    const IN_DELETE: u32 = 0x0000_0200;
    const IN_DELETE_SELF: u32 = 0x0000_0400;
    const IN_MOVE_SELF: u32 = 0x0000_0800;
    const IN_Q_OVERFLOW: u32 = 0x0000_4000;
    const IN_IGNORED: u32 = 0x0000_8000;
    const IN_ONLYDIR: u32 = 0x0100_0000;
    const IN_ISDIR: u32 = 0x4000_0000;
    const POLLIN: i16 = 0x0001;

    const DIR_MASK: u32 = IN_CREATE
        | IN_DELETE
        | IN_MODIFY
        | IN_ATTRIB
        | IN_CLOSE_WRITE
        | IN_MOVED_FROM
        | IN_MOVED_TO
        | IN_DELETE_SELF
        | IN_MOVE_SELF
        | IN_ONLYDIR;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct InotifyEventHeader {
        wd: i32,
        mask: u32,
        cookie: u32,
        len: u32,
    }

    pub struct SysInotifyDriver {
        inotify_fd: i64,
        wake_read_fd: i64,
        wake: Arc<PipeWake>,
        wd_to_rel: HashMap<i32, String>,
        rel_to_wd: HashMap<String, i32>,
        pending_moves: PendingMoves,
        read_buf: Vec<u8>,
    }

    impl SysInotifyDriver {
        pub fn new() -> Result<Self, String> {
            let (ifd, ierr) = crate::sys::inotify_init_nonblock();
            if ifd < 0 {
                return Err(format!("inotify_init1 failed with errno {ierr}"));
            }
            let (rfd, wfd) = match crate::sys::pipe_nonblock() {
                Ok(pair) => pair,
                Err(e) => {
                    let _ = crate::sys::close(ifd);
                    return Err(format!("pipe2 failed with errno {e}"));
                }
            };
            Ok(Self {
                inotify_fd: ifd,
                wake_read_fd: rfd,
                wake: Arc::new(PipeWake {
                    write_fd: Mutex::new(wfd),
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
                let (n, _) = crate::sys::read(self.wake_read_fd, &mut tmp);
                if n <= 0 {
                    break;
                }
            }
        }
    }

    impl Drop for SysInotifyDriver {
        fn drop(&mut self) {
            if self.inotify_fd >= 0 {
                let _ = crate::sys::close(self.inotify_fd);
                self.inotify_fd = -1;
            }
            if self.wake_read_fd >= 0 {
                let _ = crate::sys::close(self.wake_read_fd);
                self.wake_read_fd = -1;
            }
        }
    }

    impl OsWatchDriver for SysInotifyDriver {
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
            let path_bytes = abs_dir.as_os_str().as_encoded_bytes();
            let (wd, err) = crate::sys::inotify_add_watch(self.inotify_fd, path_bytes, DIR_MASK);
            if wd < 0 {
                return Err(format!(
                    "inotify_add_watch(`{}`) failed (errno {err})",
                    abs_dir.display()
                ));
            }
            let wd = wd as i32;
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
                let _ = crate::sys::inotify_rm_watch(self.inotify_fd, wd);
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
                crate::sys::PollFd {
                    fd: self.inotify_fd as i32,
                    events: POLLIN,
                    revents: 0,
                },
                crate::sys::PollFd {
                    fd: self.wake_read_fd as i32,
                    events: POLLIN,
                    revents: 0,
                },
            ];
            let (ready, err) = crate::sys::ppoll_fds(&mut fds, timeout_ms);
            if ready < 0 {
                // EINTR = 4: simply retry.
                if err == 4 {
                    return Ok(());
                }
                return Err(format!("ppoll failed (errno {err})"));
            }
            if (fds[1].revents & POLLIN) != 0 {
                self.drain_wake_pipe();
                out.push(RawOsEvent::Wakeup);
            }
            if (fds[0].revents & POLLIN) != 0 {
                loop {
                    let (n, rerr) = crate::sys::read(self.inotify_fd, &mut self.read_buf);
                    if n < 0 {
                        // EAGAIN / EWOULDBLOCK = 11 on Linux.
                        if rerr == 11 || rerr == 4 {
                            break;
                        }
                        return Err(format!("inotify read failed (errno {rerr})"));
                    }
                    if n == 0 {
                        break;
                    }
                    let total = n as usize;
                    let mut offset = 0usize;
                    let hdr_size = std::mem::size_of::<InotifyEventHeader>();
                    while offset + hdr_size <= total {
                        let hdr = unsafe {
                            std::ptr::read_unaligned(
                                self.read_buf.as_ptr().add(offset) as *const InotifyEventHeader
                            )
                        };
                        let name_len = hdr.len as usize;
                        let next_offset = offset + hdr_size + name_len;
                        if next_offset > total {
                            break;
                        }
                        let name_bytes = &self.read_buf[offset + hdr_size..next_offset];
                        let nul_pos = name_bytes
                            .iter()
                            .position(|&b| b == 0)
                            .unwrap_or(name_bytes.len());
                        let name = String::from_utf8_lossy(&name_bytes[..nul_pos]).into_owned();
                        offset = next_offset;

                        if (hdr.mask & IN_Q_OVERFLOW) != 0 {
                            out.push(RawOsEvent::Overflow);
                            continue;
                        }
                        if (hdr.mask & IN_IGNORED) != 0 {
                            if let Some(rel) = self.wd_to_rel.remove(&hdr.wd) {
                                if self.rel_to_wd.get(&rel) == Some(&hdr.wd) {
                                    self.rel_to_wd.remove(&rel);
                                }
                            }
                            continue;
                        }
                        if name.starts_with(COOKIE_PREFIX) {
                            if (hdr.mask & (IN_CREATE | IN_DELETE)) != 0 {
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
                        let is_dir = (hdr.mask & IN_ISDIR) != 0
                            || (hdr.mask & (IN_DELETE_SELF | IN_MOVE_SELF)) != 0;

                        if (hdr.mask & IN_MOVED_FROM) != 0 {
                            if hdr.cookie != 0 {
                                self.pending_moves
                                    .record_from(hdr.cookie, rel_path, is_dir);
                            } else {
                                out.push(RawOsEvent::PathTouched { rel_path, is_dir });
                            }
                        } else if (hdr.mask & IN_MOVED_TO) != 0 {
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
                        } else if (hdr.mask & (IN_DELETE_SELF | IN_MOVE_SELF)) != 0 {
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
mod darwin_driver {
    use super::*;
    use crate::sys::Kevent;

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

    pub struct SysKqueueDriver {
        kq: i64,
        wake_read_fd: i64,
        wake: Arc<PipeWake>,
        fd_to_rel: HashMap<i64, String>,
        rel_to_fd: HashMap<String, i64>,
    }

    impl SysKqueueDriver {
        pub fn new() -> Result<Self, String> {
            let (kq, kerr) = crate::sys::kqueue_create();
            if kq < 0 {
                return Err(format!("kqueue failed (errno {kerr})"));
            }
            let (rfd, wfd) = match crate::sys::pipe_nonblock() {
                Ok(pair) => pair,
                Err(e) => {
                    let _ = crate::sys::close(kq);
                    return Err(format!("pipe failed (errno {e})"));
                }
            };
            let wake_ev = [Kevent {
                ident: rfd as usize,
                filter: EVFILT_READ,
                flags: EV_ADD | EV_ENABLE | EV_CLEAR,
                fflags: 0,
                data: 0,
                udata: std::ptr::null_mut(),
            }];
            let mut empty = [];
            let (r, e) = crate::sys::kevent_wait(kq, &wake_ev, &mut empty, Some(0));
            if r < 0 {
                let _ = crate::sys::close(rfd);
                let _ = crate::sys::close(wfd);
                let _ = crate::sys::close(kq);
                return Err(format!("kevent wake registration failed (errno {e})"));
            }
            Ok(Self {
                kq,
                wake_read_fd: rfd,
                wake: Arc::new(PipeWake {
                    write_fd: Mutex::new(wfd),
                }),
                fd_to_rel: HashMap::new(),
                rel_to_fd: HashMap::new(),
            })
        }

        fn drain_wake_pipe(&self) {
            let mut tmp = [0u8; 64];
            loop {
                let (n, _) = crate::sys::read(self.wake_read_fd, &mut tmp);
                if n <= 0 {
                    break;
                }
            }
        }
    }

    impl Drop for SysKqueueDriver {
        fn drop(&mut self) {
            for fd in self.fd_to_rel.keys() {
                let _ = crate::sys::close(*fd);
            }
            if self.wake_read_fd >= 0 {
                let _ = crate::sys::close(self.wake_read_fd);
            }
            if self.kq >= 0 {
                let _ = crate::sys::close(self.kq);
            }
        }
    }

    impl OsWatchDriver for SysKqueueDriver {
        fn backend_name(&self) -> &'static str {
            "kqueue"
        }

        fn is_event_driven(&self) -> bool {
            true
        }

        fn add_dir(&mut self, abs_dir: &Path, rel_dir: &str) -> Result<(), String> {
            if self.rel_to_fd.contains_key(rel_dir) {
                return Ok(());
            }
            let path_bytes = abs_dir.as_os_str().as_encoded_bytes();
            let (fd, err) = crate::sys::open_evtonly(path_bytes);
            if fd < 0 {
                return Err(format!(
                    "open(O_EVTONLY, `{}`) failed (errno {err})",
                    abs_dir.display()
                ));
            }
            let ev = [Kevent {
                ident: fd as usize,
                filter: EVFILT_VNODE,
                flags: EV_ADD | EV_ENABLE | EV_CLEAR,
                fflags: VNODE_FLAGS,
                data: 0,
                udata: std::ptr::null_mut(),
            }];
            let mut empty = [];
            let (r, e) = crate::sys::kevent_wait(self.kq, &ev, &mut empty, Some(0));
            if r < 0 {
                let _ = crate::sys::close(fd);
                return Err(format!("kevent add dir failed (errno {e})"));
            }
            self.fd_to_rel.insert(fd, rel_dir.to_string());
            self.rel_to_fd.insert(rel_dir.to_string(), fd);
            Ok(())
        }

        fn remove_dir(&mut self, rel_dir: &str) {
            let to_remove: Vec<(String, i64)> = self
                .rel_to_fd
                .iter()
                .filter(|(k, _)| {
                    *k == rel_dir
                        || (!rel_dir.is_empty()
                            && k.strip_prefix(rel_dir)
                                .is_some_and(|rest| rest.starts_with('/')))
                })
                .map(|(k, &fd)| (k.clone(), fd))
                .collect();
            for (k, fd) in to_remove {
                self.rel_to_fd.remove(&k);
                self.fd_to_rel.remove(&fd);
                let _ = crate::sys::close(fd);
            }
        }

        fn rename_dir(&mut self, old_rel: &str, new_rel: &str) {
            let updates: Vec<(i64, String, String)> = self
                .fd_to_rel
                .iter()
                .filter_map(|(&fd, rel)| {
                    if rel == old_rel {
                        Some((fd, rel.clone(), new_rel.to_string()))
                    } else if let Some(rest) = rel.strip_prefix(old_rel) {
                        if rest.starts_with('/') {
                            Some((fd, rel.clone(), format!("{new_rel}{rest}")))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                })
                .collect();
            for (fd, old_k, new_k) in updates {
                self.rel_to_fd.remove(&old_k);
                self.fd_to_rel.insert(fd, new_k.clone());
                self.rel_to_fd.insert(new_k, fd);
            }
        }

        fn watched_dir_count(&self) -> usize {
            self.fd_to_rel.len()
        }

        fn wait_events(
            &mut self,
            timeout_ms: Option<u64>,
            out: &mut Vec<RawOsEvent>,
        ) -> Result<(), String> {
            let mut events = [Kevent::default(); 64];
            let (n, err) = crate::sys::kevent_wait(self.kq, &[], &mut events, timeout_ms);
            if n < 0 {
                if err == 4 {
                    return Ok(());
                }
                return Err(format!("kevent wait failed (errno {err})"));
            }
            for ev in &events[..n as usize] {
                if ev.ident as i64 == self.wake_read_fd {
                    self.drain_wake_pipe();
                    out.push(RawOsEvent::Wakeup);
                } else if ev.filter == EVFILT_VNODE {
                    let fd = ev.ident as i64;
                    if let Some(rel_dir) = self.fd_to_rel.get(&fd).cloned() {
                        out.push(RawOsEvent::DirChanged { rel_dir });
                    }
                }
            }
            Ok(())
        }

        fn wake_handle(&self) -> Arc<dyn WakeTrigger> {
            self.wake.clone()
        }
    }
}

/// Start a watcher using the best available native kernel driver on this platform.
pub fn start_watcher(root: &Path, cfg: WatchConfig) -> Result<Watcher, String> {
    #[cfg(target_os = "linux")]
    {
        match linux_driver::SysInotifyDriver::new() {
            Ok(driver) => return Watcher::start(root, cfg, driver),
            Err(_) => {}
        }
    }
    #[cfg(target_os = "macos")]
    {
        match darwin_driver::SysKqueueDriver::new() {
            Ok(driver) => return Watcher::start(root, cfg, driver),
            Err(_) => {}
        }
    }
    let poll_ms = cfg.poll_fallback_ms;
    Watcher::start(root, cfg, PollDriver::new(poll_ms))
}

// ---------------------------------------------------------------------------
// Global Handle Registry & C ABI (`cinch_watch_*`) for Effect.Watch
// ---------------------------------------------------------------------------

static NEXT_WATCH_HANDLE: AtomicI64 = AtomicI64::new(1);

fn registry() -> &'static Mutex<HashMap<i64, Arc<Mutex<Watcher>>>> {
    static REG: OnceLock<Mutex<HashMap<i64, Arc<Mutex<Watcher>>>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

thread_local! {
    static LAST_WATCH_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_last_error(msg: impl Into<String>) {
    LAST_WATCH_ERROR.with(|slot| {
        *slot.borrow_mut() = msg.into();
    });
}

fn clear_last_error() {
    LAST_WATCH_ERROR.with(|slot| slot.borrow_mut().clear());
}

unsafe fn slice_str(ptr: i64, len: i64) -> Result<String, String> {
    if len <= 0 {
        return Ok(String::new());
    }
    if ptr == 0 {
        return Err("null string pointer".to_string());
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
    std::str::from_utf8(bytes)
        .map(|s| s.to_string())
        .map_err(|e| format!("invalid UTF-8: {e}"))
}

unsafe fn write_out_bytes(data: &[u8], out_ptr: i64, out_cap: i64) -> i64 {
    if out_ptr == 0 || out_cap <= 0 {
        return data.len() as i64;
    }
    let n = data.len().min(out_cap as usize);
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), out_ptr as *mut u8, n);
    }
    n as i64
}

fn lookup_watcher(handle: i64) -> Result<Arc<Mutex<Watcher>>, String> {
    let reg = registry().lock().unwrap_or_else(|e| e.into_inner());
    reg.get(&handle)
        .cloned()
        .ok_or_else(|| format!("unknown watch handle {handle}"))
}

/// Open a Watchman-class file watcher on `root`.
/// Returns a positive handle ID on success, or `-1` on error (read via
/// `cinch_watch_last_error`).
#[no_mangle]
pub extern "C" fn cinch_watch_open(
    root_ptr: i64,
    root_len: i64,
    cfg_ptr: i64,
    cfg_len: i64,
) -> i64 {
    clear_last_error();
    let root = match unsafe { slice_str(root_ptr, root_len) } {
        Ok(s) if !s.is_empty() => s,
        Ok(_) => {
            set_last_error("watch root path must not be empty");
            return -1;
        }
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let cfg_raw = match unsafe { slice_str(cfg_ptr, cfg_len) } {
        Ok(s) => s,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let cfg = WatchConfig::from_json_str(&cfg_raw);
    match start_watcher(Path::new(&root), cfg) {
        Ok(watcher) => {
            let id = NEXT_WATCH_HANDLE.fetch_add(1, Ordering::Relaxed);
            registry()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id, Arc::new(Mutex::new(watcher)));
            id
        }
        Err(e) => {
            set_last_error(e);
            -1
        }
    }
}

/// Close and stop a watcher cleanly. Returns `0` on success, `-1` if unknown.
#[no_mangle]
pub extern "C" fn cinch_watch_close(handle: i64) -> i64 {
    clear_last_error();
    let removed = registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&handle);
    match removed {
        Some(arc) => {
            let mut w = arc.lock().unwrap_or_else(|e| e.into_inner());
            w.close();
            0
        }
        None => {
            set_last_error(format!("unknown watch handle {handle}"));
            -1
        }
    }
}

/// Read the current Watchman logical clock (`c:<instance>:<tick>`) into `out`.
/// Returns byte count written (or required size if `out_ptr == 0`), or `-1` on error.
#[no_mangle]
pub extern "C" fn cinch_watch_clock(handle: i64, out_ptr: i64, out_cap: i64) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let clock = arc.lock().unwrap_or_else(|e| e.into_inner()).clock();
    unsafe { write_out_bytes(clock.as_bytes(), out_ptr, out_cap) }
}

/// Perform a Watchman cookie synchronization barrier and return the synced clock.
#[no_mangle]
pub extern "C" fn cinch_watch_sync(
    handle: i64,
    timeout_ms: i64,
    out_ptr: i64,
    out_cap: i64,
) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let res = {
        let w = arc.lock().unwrap_or_else(|e| e.into_inner());
        w.sync(timeout_ms.max(50) as u64)
    };
    match res {
        Ok(clock) => unsafe { write_out_bytes(clock.as_bytes(), out_ptr, out_cap) },
        Err(e) => {
            set_last_error(e);
            -1
        }
    }
}

/// Execute a non-blocking Watchman `since` query and serialize the result as JSON.
#[no_mangle]
pub extern "C" fn cinch_watch_query_since(
    handle: i64,
    since_ptr: i64,
    since_len: i64,
    filter_ptr: i64,
    filter_len: i64,
    out_ptr: i64,
    out_cap: i64,
) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let since = match unsafe { slice_str(since_ptr, since_len) } {
        Ok(s) => s,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let filter_raw = match unsafe { slice_str(filter_ptr, filter_len) } {
        Ok(s) => s,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let expr = WatchExpr::parse_filter(&filter_raw);
    let qr: QueryResult = arc
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .query_since(&since, &expr);
    let json = qr.to_json();
    unsafe { write_out_bytes(json.as_bytes(), out_ptr, out_cap) }
}

/// Block until settled matching changes occur after `since` (or `timeout_ms` expires).
/// Returns:
/// - `> 0`: byte length of JSON batch written to `out`
/// - `0`: timeout elapsed with no matching changes
/// - `-1`: error (read via `cinch_watch_last_error`).
#[no_mangle]
pub extern "C" fn cinch_watch_wait(
    handle: i64,
    since_ptr: i64,
    since_len: i64,
    filter_ptr: i64,
    filter_len: i64,
    timeout_ms: i64,
    out_ptr: i64,
    out_cap: i64,
) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let since = match unsafe { slice_str(since_ptr, since_len) } {
        Ok(s) => s,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let filter_raw = match unsafe { slice_str(filter_ptr, filter_len) } {
        Ok(s) => s,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let expr = WatchExpr::parse_filter(&filter_raw);
    let timeout = if timeout_ms < 0 {
        None
    } else {
        Some(timeout_ms as u64)
    };
    let res = arc
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .wait_since(&since, &expr, timeout);
    match res {
        Ok(Some(qr)) => {
            let json = qr.to_json();
            unsafe { write_out_bytes(json.as_bytes(), out_ptr, out_cap) }
        }
        Ok(None) => 0,
        Err(e) => {
            set_last_error(e);
            -1
        }
    }
}

/// Enter a named deferral state (e.g. `"git.rebase"`), pausing `cinch_watch_wait`.
#[no_mangle]
pub extern "C" fn cinch_watch_state_enter(handle: i64, name_ptr: i64, name_len: i64) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let name = match unsafe { slice_str(name_ptr, name_len) } {
        Ok(s) if !s.is_empty() => s,
        Ok(_) => {
            set_last_error("state name must not be empty");
            return -1;
        }
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    arc.lock().unwrap_or_else(|e| e.into_inner()).state_enter(&name);
    0
}

/// Leave a named deferral state and wake any paused `cinch_watch_wait` callers.
#[no_mangle]
pub extern "C" fn cinch_watch_state_leave(handle: i64, name_ptr: i64, name_len: i64) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let name = match unsafe { slice_str(name_ptr, name_len) } {
        Ok(s) if !s.is_empty() => s,
        Ok(_) => {
            set_last_error("state name must not be empty");
            return -1;
        }
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    arc.lock().unwrap_or_else(|e| e.into_inner()).state_leave(&name);
    0
}

/// Force an immediate full recrawl and write the updated clock to `out`.
#[no_mangle]
pub extern "C" fn cinch_watch_recrawl(handle: i64, out_ptr: i64, out_cap: i64) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let res = arc.lock().unwrap_or_else(|e| e.into_inner()).recrawl();
    match res {
        Ok(clock) => unsafe { write_out_bytes(clock.as_bytes(), out_ptr, out_cap) },
        Err(e) => {
            set_last_error(e);
            -1
        }
    }
}

/// Return watcher diagnostics/metrics as JSON.
#[no_mangle]
pub extern "C" fn cinch_watch_stats(handle: i64, out_ptr: i64, out_cap: i64) -> i64 {
    clear_last_error();
    let arc = match lookup_watcher(handle) {
        Ok(w) => w,
        Err(e) => {
            set_last_error(e);
            return -1;
        }
    };
    let stats: WatchStats = arc.lock().unwrap_or_else(|e| e.into_inner()).stats();
    let json = stats.to_json();
    unsafe { write_out_bytes(json.as_bytes(), out_ptr, out_cap) }
}

/// Copy the thread-local last watch error message into `out`.
#[no_mangle]
pub extern "C" fn cinch_watch_last_error(out_ptr: i64, out_cap: i64) -> i64 {
    LAST_WATCH_ERROR.with(|slot| {
        let msg = slot.borrow();
        unsafe { write_out_bytes(msg.as_bytes(), out_ptr, out_cap) }
    })
}

// ---------------------------------------------------------------------------
// Comprehensive Native Watchman Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch_core::{glob_matches, ChangeKind};
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    fn temp_dir(label: &str) -> PathBuf {
        let seq = NEXT_WATCH_HANDLE.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "cinch_watch_test_{label}_{}_{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    fn fast_cfg() -> WatchConfig {
        WatchConfig {
            settle_ms: 20,
            max_settle_ms: 150,
            ..WatchConfig::default()
        }
    }

    #[test]
    fn glob_matcher_supports_double_star_and_char_classes() {
        assert!(glob_matches("**/*.cinch", "Main.cinch"));
        assert!(glob_matches("**/*.cinch", "src/app/Main.cinch"));
        assert!(glob_matches("src/**/*.cinch", "src/Main.cinch"));
        assert!(glob_matches("src/**/*.cinch", "src/a/b/Main.cinch"));
        assert!(!glob_matches("src/*.cinch", "src/a/Main.cinch"));
        assert!(glob_matches("rev[1-3]/Game.cinch", "rev2/Game.cinch"));
        assert!(!glob_matches("rev[1-3]/Game.cinch", "rev4/Game.cinch"));
        assert!(glob_matches("*.sw[!a]", "foo.swp"));
    }

    #[test]
    fn native_backend_handles_create_modify_delete_and_clocks() {
        let root = temp_dir("basic");
        fs::write(root.join("Seed.cinch"), "module Seed where\n").unwrap();

        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        #[cfg(target_os = "linux")]
        assert_eq!(watcher.backend_name(), "inotify");

        // Fresh query against empty since returns all existing files.
        let fresh = watcher.query_since("", &WatchExpr::Suffix("cinch".into()));
        assert!(fresh.is_fresh_instance);
        assert_eq!(fresh.events.len(), 1);
        assert_eq!(fresh.events[0].rel_path, "Seed.cinch");
        let c0 = fresh.clock.clone();

        // Create a new file and wait on kernel notification.
        fs::write(root.join("App.cinch"), "module App where\n  x = 1\n").unwrap();
        let b1 = watcher
            .wait_since(&c0, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("create event");
        assert!(!b1.is_fresh_instance);
        assert_eq!(b1.events.len(), 1);
        assert_eq!(b1.events[0].rel_path, "App.cinch");
        assert_eq!(b1.events[0].kind, ChangeKind::Created);
        assert!(b1.events[0].exists);

        // Modify the file with new content.
        fs::write(root.join("App.cinch"), "module App where\n  x = 2\n").unwrap();
        let b2 = watcher
            .wait_since(&b1.clock, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("modify event");
        assert_eq!(b2.events.len(), 1);
        assert_eq!(b2.events[0].rel_path, "App.cinch");
        assert_eq!(b2.events[0].kind, ChangeKind::Modified);

        // Delete the file -> tombstone with exists=false.
        fs::remove_file(root.join("App.cinch")).unwrap();
        let b3 = watcher
            .wait_since(&b2.clock, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("delete event");
        assert_eq!(b3.events.len(), 1);
        assert_eq!(b3.events[0].rel_path, "App.cinch");
        assert_eq!(b3.events[0].kind, ChangeKind::Deleted);
        assert!(!b3.events[0].exists);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn atomic_editor_save_reports_clean_single_modify() {
        let root = temp_dir("atomic_save");
        let target = root.join("Game.cinch");
        fs::write(&target, "module Game where\n  speed = 1\n").unwrap();

        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        let c0 = watcher.clock();

        // Simulate vim/VSCode atomic save: write temp -> rename over target.
        let tmp = root.join(".Game.cinch.tmp.12345");
        fs::write(&tmp, "module Game where\n  speed = 99\n").unwrap();
        fs::rename(&tmp, &target).unwrap();

        let batch = watcher
            .wait_since(&c0, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("atomic save batch");
        assert_eq!(batch.events.len(), 1);
        assert_eq!(batch.events[0].rel_path, "Game.cinch");
        assert_eq!(batch.events[0].kind, ChangeKind::Modified);
        assert!(batch.events[0].exists);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn nested_directory_creation_race_captures_deep_files() {
        let root = temp_dir("nested_dir");
        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        let c0 = watcher.clock();

        // Create a deep nested directory hierarchy and write a file immediately.
        let deep_dir = root.join("src").join("physics").join("broadphase");
        fs::create_dir_all(&deep_dir).unwrap();
        fs::write(deep_dir.join("Bvh.cinch"), "module Bvh where\n").unwrap();

        let batch = watcher
            .wait_since(&c0, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("deep file batch");
        assert!(
            batch
                .events
                .iter()
                .any(|e| e.rel_path == "src/physics/broadphase/Bvh.cinch" && e.exists),
            "expected deep file in {:?}",
            batch.events
        );

        // Subsequent edits inside that newly auto-watched directory must also fire!
        let c1 = batch.clock.clone();
        fs::write(deep_dir.join("Bvh.cinch"), "module Bvh where\n  n = 42\n").unwrap();
        let batch2 = watcher
            .wait_since(&c1, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("second deep edit");
        assert_eq!(batch2.events.len(), 1);
        assert_eq!(batch2.events[0].rel_path, "src/physics/broadphase/Bvh.cinch");
        assert_eq!(batch2.events[0].kind, ChangeKind::Modified);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cookie_sync_guarantees_visibility_without_sleep() {
        let root = temp_dir("cookie_sync");
        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        let c0 = watcher.clock();

        fs::write(root.join("Synced.cinch"), "module Synced where\n").unwrap();
        let synced_clock = watcher.sync(2000).expect("cookie sync");
        assert_ne!(synced_clock, c0);

        let qr = watcher.query_since(&c0, &WatchExpr::Suffix("cinch".into()));
        assert!(
            qr.events.iter().any(|e| e.rel_path == "Synced.cinch"),
            "cookie sync must guarantee prior write is indexed: {:?}",
            qr.events
        );
        #[cfg(target_os = "linux")]
        assert!(watcher.stats().cookies_synced >= 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unchanged_content_save_is_deduplicated() {
        let root = temp_dir("dedup");
        let path = root.join("Stable.cinch");
        fs::write(&path, "module Stable where\n  v = 7\n").unwrap();

        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        let c0 = watcher.clock();

        // Rewrite exact same bytes (no-op `:w`).
        fs::write(&path, "module Stable where\n  v = 7\n").unwrap();
        let _ = watcher.sync(1000).unwrap();

        let qr = watcher.query_since(&c0, &WatchExpr::Suffix("cinch".into()));
        assert!(
            qr.events.is_empty(),
            "unchanged content should be deduplicated, got {:?}",
            qr.events
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn state_enter_and_state_leave_defer_notifications() {
        let root = temp_dir("state_defer");
        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        let c0 = watcher.clock();

        watcher.state_enter("git.rebase");
        fs::write(root.join("A.cinch"), "module A where\n").unwrap();
        fs::write(root.join("B.cinch"), "module B where\n").unwrap();
        let _ = watcher.sync(1000).unwrap();

        // While state is active, wait_since must defer delivery and time out.
        let deferred = watcher
            .wait_since(&c0, &WatchExpr::Suffix("cinch".into()), Some(80))
            .expect("wait");
        assert!(deferred.is_none(), "events should be deferred during git.rebase");

        // Leaving the state immediately delivers the coalesced batch.
        watcher.state_leave("git.rebase");
        let flushed = watcher
            .wait_since(&c0, &WatchExpr::Suffix("cinch".into()), Some(1000))
            .expect("wait")
            .expect("flushed batch after state_leave");
        let names: Vec<&str> = flushed.events.iter().map(|e| e.rel_path.as_str()).collect();
        assert!(names.contains(&"A.cinch") && names.contains(&"B.cinch"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn watchmanconfig_and_cinchwatchignore_are_honored() {
        let root = temp_dir("config_ignores");
        fs::write(
            root.join(".watchmanconfig"),
            "{\"ignore_dirs\":[\"generated\"],\"settle\":15}\n",
        )
        .unwrap();
        fs::write(root.join(".cinchwatchignore"), "*.log\ndrafts/\n").unwrap();
        fs::create_dir_all(root.join("generated")).unwrap();
        fs::create_dir_all(root.join("drafts")).unwrap();

        let watcher = start_watcher(&root, fast_cfg()).expect("start watcher");
        let c0 = watcher.clock();

        fs::write(root.join("generated").join("Auto.cinch"), "ignored\n").unwrap();
        fs::write(root.join("drafts").join("Scratch.cinch"), "ignored\n").unwrap();
        fs::write(root.join("debug.log"), "ignored\n").unwrap();
        fs::write(root.join("Real.cinch"), "module Real where\n").unwrap();

        let _ = watcher.sync(1000).unwrap();
        let qr = watcher.query_since(&c0, &WatchExpr::MatchAll);
        assert_eq!(qr.events.len(), 1);
        assert_eq!(qr.events[0].rel_path, "Real.cinch");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn settle_coalesces_burst_of_writes_into_one_batch() {
        let root = temp_dir("settle_burst");
        let cfg = WatchConfig {
            settle_ms: 40,
            max_settle_ms: 400,
            ..WatchConfig::default()
        };
        let watcher = start_watcher(&root, cfg).expect("start watcher");
        let c0 = watcher.clock();
        let start_batches = watcher.stats().settled_batches;

        let path = root.join("Burst.cinch");
        for i in 0..15 {
            fs::write(&path, format!("module Burst where\n  v = {i}\n")).unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }

        let batch = watcher
            .wait_since(&c0, &WatchExpr::Suffix("cinch".into()), Some(2000))
            .expect("wait")
            .expect("coalesced batch");
        assert_eq!(batch.events.len(), 1);
        assert_eq!(batch.events[0].rel_path, "Burst.cinch");
        // All 15 rapid writes should settle into at most 1-2 batches (not 15!).
        let delta_batches = watcher.stats().settled_batches - start_batches;
        assert!(
            delta_batches <= 2,
            "expected burst to coalesce into <=2 batches, got {delta_batches}"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn c_abi_roundtrip_open_wait_stats_close() {
        let root = temp_dir("c_abi");
        let root_s = root.to_str().unwrap();
        let cfg = "{\"settle_ms\":15}";
        let h = cinch_watch_open(
            root_s.as_ptr() as i64,
            root_s.len() as i64,
            cfg.as_ptr() as i64,
            cfg.len() as i64,
        );
        assert!(h > 0);

        let mut buf = vec![0u8; 4096];
        let clen = cinch_watch_clock(h, buf.as_mut_ptr() as i64, buf.len() as i64);
        assert!(clen > 0);
        let clock = std::str::from_utf8(&buf[..clen as usize]).unwrap().to_string();
        assert!(clock.starts_with("c:"));

        fs::write(root.join("AbiTest.cinch"), "module AbiTest where\n").unwrap();
        let filter = "suffix:cinch";
        let wlen = cinch_watch_wait(
            h,
            clock.as_ptr() as i64,
            clock.len() as i64,
            filter.as_ptr() as i64,
            filter.len() as i64,
            2000,
            buf.as_mut_ptr() as i64,
            buf.len() as i64,
        );
        assert!(wlen > 0);
        let json = std::str::from_utf8(&buf[..wlen as usize]).unwrap();
        assert!(json.contains("AbiTest.cinch"), "got json: {json}");
        assert!(json.contains("\"is_fresh_instance\":false"));

        let slen = cinch_watch_stats(h, buf.as_mut_ptr() as i64, buf.len() as i64);
        assert!(slen > 0);
        let stats = std::str::from_utf8(&buf[..slen as usize]).unwrap();
        assert!(stats.contains("\"backend\":"));

        assert_eq!(cinch_watch_close(h), 0);
        let _ = fs::remove_dir_all(&root);
    }
}
