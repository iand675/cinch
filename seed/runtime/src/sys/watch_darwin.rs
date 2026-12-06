//! Darwin vnode notifications shared by the runtime and the compiler CLI.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const F_SETFD: i32 = 2;
const FD_CLOEXEC: i32 = 1;
const F_GETFL: i32 = 3;
const F_SETFL: i32 = 4;
const O_NONBLOCK: i32 = 0x0004;
const O_NOFOLLOW: i32 = 0x0100;
const O_EVTONLY: i32 = 0x8000;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub(super) struct Kevent {
    pub ident: usize,
    pub filter: i16,
    pub flags: u16,
    pub fflags: u32,
    pub data: isize,
    pub udata: *mut c_void,
}

#[repr(C)]
struct Timespec {
    tv_sec: isize,
    tv_nsec: isize,
}

unsafe extern "C" {
    fn kqueue() -> i32;
    fn kevent(
        kq: i32,
        changes: *const Kevent,
        nchanges: i32,
        events: *mut Kevent,
        nevents: i32,
        timeout: *const Timespec,
    ) -> i32;
    fn fcntl(fd: i32, command: i32, ...) -> i32;
}

pub(super) fn create_queue() -> io::Result<OwnedFd> {
    let fd = unsafe { kqueue() };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: kqueue returned a new descriptor owned by this caller.
    let queue = unsafe { OwnedFd::from_raw_fd(fd) };
    if unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(queue)
}

pub(super) fn set_nonblocking(file: &impl AsRawFd) -> io::Result<()> {
    let fd = file.as_raw_fd();
    let flags = unsafe { fcntl(fd, F_GETFL) };
    if flags < 0 || unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn open_event_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(O_EVTONLY | O_NOFOLLOW)
        .open(path)
}

pub(super) fn kevent_wait(
    queue: &OwnedFd,
    changes: &[Kevent],
    events: &mut [Kevent],
    timeout_ms: Option<u64>,
) -> io::Result<usize> {
    let timeout = timeout_ms.map(|ms| Timespec {
        tv_sec: (ms / 1000) as isize,
        tv_nsec: ((ms % 1000) * 1_000_000) as isize,
    });
    let timeout_ptr = timeout
        .as_ref()
        .map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: the queue is owned, and the pointers name buffers and a timeout
    // valid for the duration of this call. The event buffer is writable.
    let count = unsafe {
        kevent(
            queue.as_raw_fd(),
            changes.as_ptr(),
            changes.len() as i32,
            events.as_mut_ptr(),
            events.len() as i32,
            timeout_ptr,
        )
    };
    if count < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(count as usize)
    }
}
