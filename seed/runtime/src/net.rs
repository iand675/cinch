//! Networking runtime support (P40's networking family): the
//! `cinch_net_*` externs behind the prelude's socket and name-resolution
//! homes (`design/stdlib-parity-ruby.md`'s `Socket`/`Resolv`/`Net::HTTP`
//! entries; the transports P32's OTel export needs).
//!
//! # Boundary convention
//!
//! The platform layer's (`crate::platform`): a `Bytes` argument and a
//! `Bytes` result cross as their word (read through `crate::abi::as_bytes`,
//! freshly boxed through `crate::abi::box_bytes`), ports, handles and
//! byte counts as machine scalars, and a NEGATIVE result is the negated
//! error code of the shared named vocabulary (a refused connection or a
//! broken stream is `IO_ERROR`; a handle that was closed or never
//! existed, and a malformed host or port, are `INVALID_ARGUMENT`).
//! Because platform.rs's codes are the shared vocabulary, this module
//! reads them from there rather than restating them.
//!
//! # The handle table
//!
//! Live sockets live in a `Mutex`-guarded map keyed by a counter value
//! handed out once and never reused (the ownership style of
//! `crate::task`'s scope records), so a handle the caller invented, or
//! one this module already closed, is always `INVALID_ARGUMENT` rather
//! than somebody else's socket. The lock is held only for the lookup: a
//! blocking read or write works on a `try_clone`d dup of the stream, so
//! one socket's blocking call never stalls another's. Closing drops the
//! table's copy, so a dup that is still reading observes the end of the
//! stream (`read` returns 0) rather than an error.
//!
//! # The resolved-address format
//!
//! `cinch_net_resolve` returns a fresh `Bytes` holding one line per
//! resolved address, each spelled `<ip>:<port>` and newline terminated:
//! the `std::net::SocketAddr` text (`127.0.0.1:8080`, and the bracketed
//! `[::1]:8080` for IPv6), UTF-8, in the resolver's order. That is the
//! format the DNS home presents.
//!
//! # Named refusals (boundaries this module does not cross)
//!
//! * plain TCP only: no TLS (a caller that needs it wraps the stream),
//!   no UDP, no listening or accepting (this module is the client side).
//! * no timeouts: connect and read block until the platform call
//!   returns, and neither observes the concurrency cancellation token
//!   (concurrency specification section 4), so a canceled task's socket
//!   call still returns only when the socket does. A cancellation-aware
//!   read needs the poll/timeout shim this slice does not ship.
//! * UTF-8 host names only: a host word that is not UTF-8 text is
//!   `INVALID_ARGUMENT` (the resolver takes text; an arbitrary byte name
//!   is not something the platform resolves).
//! * one read, not a filled length: a read returns what one platform
//!   call produced (at most `max` bytes, and fewer when the kernel says
//!   so), never a loop to fill the requested length.
//! * a write's warning: writing to a socket whose peer has closed its
//!   read side raises `SIGPIPE`, which a program built by this compiler
//!   does not have ignored (the entry point is the generated `main`), so
//!   such a write can terminate the process instead of reporting
//!   `IO_ERROR`. That is the hazard `cinch_proc_stdin`'s pipe write
//!   carries too; it needs the signal discipline this slice does not
//!   ship.
//!
//! The exports are `#[unsafe(no_mangle)]` `cinch_*` externs verified with
//! `nm` by the tests below (the standing runtime rule).

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use crate::platform::{io_code, INVALID_ARGUMENT};

/// A live connected stream socket (TCP or Unix domain).
enum LiveStream {
    Tcp(TcpStream),
    Unix(UnixStream),
}

impl LiveStream {
    fn try_clone(&self) -> std::io::Result<Self> {
        match self {
            LiveStream::Tcp(s) => s.try_clone().map(LiveStream::Tcp),
            LiveStream::Unix(s) => s.try_clone().map(LiveStream::Unix),
        }
    }

    fn read_once(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            LiveStream::Tcp(s) => s.read(buf),
            LiveStream::Unix(s) => s.read(buf),
        }
    }

    fn write_all_bytes(&mut self, data: &[u8]) -> std::io::Result<()> {
        match self {
            LiveStream::Tcp(s) => s.write_all(data),
            LiveStream::Unix(s) => s.write_all(data),
        }
    }

    fn set_read_timeout(&self, dur: Option<Duration>) -> std::io::Result<()> {
        match self {
            LiveStream::Tcp(s) => s.set_read_timeout(dur),
            LiveStream::Unix(s) => s.set_read_timeout(dur),
        }
    }

    fn set_write_timeout(&self, dur: Option<Duration>) -> std::io::Result<()> {
        match self {
            LiveStream::Tcp(s) => s.set_write_timeout(dur),
            LiveStream::Unix(s) => s.set_write_timeout(dur),
        }
    }
}

/// A live stream listener (TCP or Unix domain).
enum LiveListener {
    Tcp(TcpListener),
    Unix(UnixListener),
}

impl LiveListener {
    fn try_clone(&self) -> std::io::Result<Self> {
        match self {
            LiveListener::Tcp(l) => l.try_clone().map(LiveListener::Tcp),
            LiveListener::Unix(l) => l.try_clone().map(LiveListener::Unix),
        }
    }
}

/// The live sockets, by handle word.
static SOCKETS: LazyLock<Mutex<BTreeMap<i64, LiveStream>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// The live stream listeners, by handle word.
static LISTENERS: LazyLock<Mutex<BTreeMap<i64, LiveListener>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// The live bound UDP sockets, by handle word.
static UDP_SOCKETS: LazyLock<Mutex<BTreeMap<i64, UdpSocket>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// The next handle word. Handles are handed out once and never reused,
/// so a stale handle is always invalid rather than live again.
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

/// The handle table (a poisoned lock is recovered: the table's
/// invariant is per-entry, never per-call).
fn table() -> std::sync::MutexGuard<'static, BTreeMap<i64, LiveStream>> {
    SOCKETS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The listener handle table.
fn listener_table() -> std::sync::MutexGuard<'static, BTreeMap<i64, LiveListener>> {
    LISTENERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The bound UDP socket table.
fn udp_table() -> std::sync::MutexGuard<'static, BTreeMap<i64, UdpSocket>> {
    UDP_SOCKETS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Take ownership of a connected stream and answer its handle word.
fn insert(stream: LiveStream) -> i64 {
    let h = NEXT_HANDLE.fetch_add(1, Ordering::SeqCst);
    table().insert(h, stream);
    h
}

/// Take ownership of a bound listener and answer its handle word.
fn insert_listener(listener: LiveListener) -> i64 {
    let h = NEXT_HANDLE.fetch_add(1, Ordering::SeqCst);
    listener_table().insert(h, listener);
    h
}

/// Take ownership of a bound UDP socket and answer its handle word.
fn insert_udp(sock: UdpSocket) -> i64 {
    let h = NEXT_HANDLE.fetch_add(1, Ordering::SeqCst);
    udp_table().insert(h, sock);
    h
}

/// A dup of a live handle's stream, or `None` when the handle is not
/// live. The dup is what the caller reads and writes through, so the
/// table lock is released before any blocking call.
fn dup(h: i64) -> Option<LiveStream> {
    table().get(&h).and_then(|s| s.try_clone().ok())
}

/// A dup of a live listener handle so blocking `accept` runs outside the lock.
fn dup_listener(h: i64) -> Option<LiveListener> {
    listener_table().get(&h).and_then(|l| l.try_clone().ok())
}

/// A dup of a live UDP socket so blocking `recv_from`/`send_to` runs outside the lock.
fn dup_udp(h: i64) -> Option<UdpSocket> {
    udp_table().get(&h).and_then(|u| u.try_clone().ok())
}

/// A port word: the `u16` range only.
fn port_of(port: i64) -> Option<u16> {
    u16::try_from(port).ok()
}

/// The UTF-8 host text of a `Bytes` word, or `None` when the word does
/// not hold UTF-8. A word that is not a `Bytes` word is the undefined
/// value fault path, as for every `Bytes` intrinsic.
unsafe fn host_of<'a>(word: i64) -> Option<&'a str> {
    std::str::from_utf8(unsafe { crate::abi::as_bytes(word) }.as_slice()).ok()
}

/// Raw OS filesystem path from a `Bytes` word.
unsafe fn path_of(word: i64) -> Option<std::path::PathBuf> {
    let bytes = unsafe { crate::abi::as_bytes(word) }.as_slice();
    if bytes.is_empty() || bytes.contains(&0) {
        return None;
    }
    Some(std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec())))
}

/// Decode a millisecond timeout (`0` clears timeout, negative is invalid).
fn timeout_of(ms: i64) -> Option<Option<Duration>> {
    if ms < 0 {
        None
    } else if ms == 0 {
        Some(None)
    } else {
        Some(Some(Duration::from_millis(ms as u64)))
    }
}

/// Connect to `host` (a `Bytes` word of UTF-8 host text) at `port`
/// (0..=65535) over TCP: a live socket handle, or the negated error
/// code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_tcp_connect(host: i64, port: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    match TcpStream::connect((name, port)) {
        Ok(s) => insert(LiveStream::Tcp(s)),
        Err(e) => -io_code(&e),
    }
}

/// Connect to `host` at `port` over TCP with a connect timeout in milliseconds
/// (`0` disables timeout): a live socket handle, or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_tcp_connect_timeout(host: i64, port: i64, timeout_ms: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    let Some(dur_opt) = timeout_of(timeout_ms) else {
        return -INVALID_ARGUMENT;
    };
    let Some(dur) = dur_opt else {
        return match TcpStream::connect((name, port)) {
            Ok(s) => insert(LiveStream::Tcp(s)),
            Err(e) => -io_code(&e),
        };
    };
    let addrs: Vec<std::net::SocketAddr> = match (name, port).to_socket_addrs() {
        Ok(it) => it.collect(),
        Err(e) => return -io_code(&e),
    };
    if addrs.is_empty() {
        return -INVALID_ARGUMENT;
    }
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, dur) {
            Ok(s) => return insert(LiveStream::Tcp(s)),
            Err(e) => last_err = Some(e),
        }
    }
    match last_err {
        Some(e) => -io_code(&e),
        None => -INVALID_ARGUMENT,
    }
}

/// Set the read timeout in milliseconds (`0` clears) on a TCP, Unix stream,
/// or UDP socket handle: 0, or the negated error code.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_set_read_timeout(h: i64, timeout_ms: i64) -> i64 {
    let Some(dur) = timeout_of(timeout_ms) else {
        return -INVALID_ARGUMENT;
    };
    if let Some(s) = dup(h) {
        return match s.set_read_timeout(dur) {
            Ok(()) => 0,
            Err(e) => -io_code(&e),
        };
    }
    if let Some(u) = dup_udp(h) {
        return match u.set_read_timeout(dur) {
            Ok(()) => 0,
            Err(e) => -io_code(&e),
        };
    }
    -INVALID_ARGUMENT
}

/// Set the write timeout in milliseconds (`0` clears) on a TCP, Unix stream,
/// or UDP socket handle: 0, or the negated error code.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_set_write_timeout(h: i64, timeout_ms: i64) -> i64 {
    let Some(dur) = timeout_of(timeout_ms) else {
        return -INVALID_ARGUMENT;
    };
    if let Some(s) = dup(h) {
        return match s.set_write_timeout(dur) {
            Ok(()) => 0,
            Err(e) => -io_code(&e),
        };
    }
    if let Some(u) = dup_udp(h) {
        return match u.set_write_timeout(dur) {
            Ok(()) => 0,
            Err(e) => -io_code(&e),
        };
    }
    -INVALID_ARGUMENT
}

/// Bind a TCP listener on `host` (UTF-8 host text) and `port` (0..=65535,
/// with 0 requesting an OS-assigned ephemeral port): a live listener handle
/// or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_tcp_listen(host: i64, port: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    match TcpListener::bind((name, port)) {
        Ok(l) => insert_listener(LiveListener::Tcp(l)),
        Err(e) => -io_code(&e),
    }
}

/// Accept one incoming connection on TCP or Unix listener handle `h`: a live
/// socket handle (usable with `cinch_net_read`, `cinch_net_write`, and
/// `cinch_net_close`), or the negated error code.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_tcp_accept(h: i64) -> i64 {
    let Some(l) = dup_listener(h) else {
        return -INVALID_ARGUMENT;
    };
    match l {
        LiveListener::Tcp(tl) => match tl.accept() {
            Ok((stream, _peer)) => insert(LiveStream::Tcp(stream)),
            Err(e) => -io_code(&e),
        },
        LiveListener::Unix(ul) => match ul.accept() {
            Ok((stream, _peer)) => insert(LiveStream::Unix(stream)),
            Err(e) => -io_code(&e),
        },
    }
}

/// Return the bound local address of listener handle `h` (`<ip>:<port>` for
/// TCP, socket path for Unix) as a fresh `Bytes` word, or the negated error code.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_listener_addr(h: i64) -> i64 {
    let Some(l) = dup_listener(h) else {
        return -INVALID_ARGUMENT;
    };
    match l {
        LiveListener::Tcp(tl) => match tl.local_addr() {
            Ok(addr) => crate::abi::box_bytes(crate::bytes::Bytes::from(addr.to_string().into_bytes())),
            Err(e) => -io_code(&e),
        },
        LiveListener::Unix(ul) => match ul.local_addr() {
            Ok(addr) => {
                let bytes = addr
                    .as_pathname()
                    .map(|p| p.as_os_str().as_bytes().to_vec())
                    .unwrap_or_default();
                crate::abi::box_bytes(crate::bytes::Bytes::from(bytes))
            }
            Err(e) => -io_code(&e),
        },
    }
}

/// Close a TCP or Unix listener handle: 0, or `-INVALID_ARGUMENT` if not live.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_listener_close(h: i64) -> i64 {
    if listener_table().remove(&h).is_some() {
        0
    } else {
        -INVALID_ARGUMENT
    }
}

/// Send one UDP datagram containing `data` to `(host, port)`: the number of
/// bytes sent, or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_udp_send(host: i64, port: i64, data: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    let payload = unsafe { crate::abi::as_bytes(data) }.as_slice();
    let addr = match (name, port).to_socket_addrs() {
        Ok(mut addrs) => match addrs.next() {
            Some(a) => a,
            None => return -INVALID_ARGUMENT,
        },
        Err(e) => return -io_code(&e),
    };
    let bind_addr = if addr.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
    let sock = match UdpSocket::bind(bind_addr) {
        Ok(s) => s,
        Err(e) => return -io_code(&e),
    };
    match sock.send_to(payload, addr) {
        Ok(n) => i64::try_from(n).unwrap_or(i64::MAX),
        Err(e) => -io_code(&e),
    }
}

/// Bind a UDP socket on `(host, port)` (`port == 0` picks an ephemeral port):
/// a live UDP handle, or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_udp_bind(host: i64, port: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    match UdpSocket::bind((name, port)) {
        Ok(s) => insert_udp(s),
        Err(e) => -io_code(&e),
    }
}

/// Receive one UDP datagram on handle `h` (up to `max` payload bytes), returning
/// `<peer_ip>:<peer_port>\n<payload>` as a fresh `Bytes` word, or negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_udp_recv_from(h: i64, max: i64) -> i64 {
    let Ok(max) = usize::try_from(max) else {
        return -INVALID_ARGUMENT;
    };
    if max == 0 {
        return -INVALID_ARGUMENT;
    }
    let Some(sock) = dup_udp(h) else {
        return -INVALID_ARGUMENT;
    };
    let mut buf = vec![0u8; max];
    loop {
        match sock.recv_from(&mut buf) {
            Ok((n, peer)) => {
                let peer_str = peer.to_string();
                let mut out = Vec::with_capacity(peer_str.len() + 1 + n);
                out.extend_from_slice(peer_str.as_bytes());
                out.push(b'\n');
                out.extend_from_slice(&buf[..n]);
                return crate::abi::box_bytes(crate::bytes::Bytes::from(out));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return -io_code(&e),
        }
    }
}

/// Send one UDP datagram from bound UDP handle `h` to `(host, port)`: bytes
/// sent, or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_udp_send_to(h: i64, host: i64, port: i64, data: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    let payload = unsafe { crate::abi::as_bytes(data) }.as_slice();
    let Some(sock) = dup_udp(h) else {
        return -INVALID_ARGUMENT;
    };
    let addr = match (name, port).to_socket_addrs() {
        Ok(mut addrs) => match addrs.next() {
            Some(a) => a,
            None => return -INVALID_ARGUMENT,
        },
        Err(e) => return -io_code(&e),
    };
    match sock.send_to(payload, addr) {
        Ok(n) => i64::try_from(n).unwrap_or(i64::MAX),
        Err(e) => -io_code(&e),
    }
}

/// Return the bound local `<ip>:<port>` address of UDP handle `h` as a fresh
/// `Bytes` word, or the negated error code.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_udp_addr(h: i64) -> i64 {
    let Some(sock) = dup_udp(h) else {
        return -INVALID_ARGUMENT;
    };
    match sock.local_addr() {
        Ok(addr) => crate::abi::box_bytes(crate::bytes::Bytes::from(addr.to_string().into_bytes())),
        Err(e) => -io_code(&e),
    }
}

/// Close bound UDP socket handle `h`: 0, or `-INVALID_ARGUMENT` if not live.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_udp_close(h: i64) -> i64 {
    if udp_table().remove(&h).is_some() {
        0
    } else {
        -INVALID_ARGUMENT
    }
}

/// Connect to a Unix domain stream socket at `path`: a live socket handle
/// (in the shared `SOCKETS` table), or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_unix_connect(path: i64) -> i64 {
    let Some(p) = (unsafe { path_of(path) }) else {
        return -INVALID_ARGUMENT;
    };
    match UnixStream::connect(&p) {
        Ok(s) => insert(LiveStream::Unix(s)),
        Err(e) => -io_code(&e),
    }
}

/// Bind a Unix domain stream listener at `path`: a live listener handle
/// (usable with `cinch_net_tcp_accept`, `cinch_net_listener_addr`, and
/// `cinch_net_listener_close`), or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_unix_listen(path: i64) -> i64 {
    let Some(p) = (unsafe { path_of(path) }) else {
        return -INVALID_ARGUMENT;
    };
    match UnixListener::bind(&p) {
        Ok(l) => insert_listener(LiveListener::Unix(l)),
        Err(e) => -io_code(&e),
    }
}

/// Send one Unix domain datagram containing `data` to socket `path` (e.g.
/// `/dev/log`): bytes sent, or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_unix_dgram_send(path: i64, data: i64) -> i64 {
    let Some(p) = (unsafe { path_of(path) }) else {
        return -INVALID_ARGUMENT;
    };
    let payload = unsafe { crate::abi::as_bytes(data) }.as_slice();
    let sock = match UnixDatagram::unbound() {
        Ok(s) => s,
        Err(e) => return -io_code(&e),
    };
    match sock.send_to(payload, &p) {
        Ok(n) => i64::try_from(n).unwrap_or(i64::MAX),
        Err(e) => -io_code(&e),
    }
}

/// Read the next bytes of a TCP or Unix stream socket into a fresh `Bytes` word:
/// what one platform call produced (at most `max` bytes, empty at EOF), or the
/// negated error code (including `-TIMED_OUT` when a read timeout expires).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_read(h: i64, max: i64) -> i64 {
    let Ok(max) = usize::try_from(max) else {
        return -INVALID_ARGUMENT;
    };
    if max == 0 {
        return -INVALID_ARGUMENT;
    }
    let Some(mut s) = dup(h) else {
        return -INVALID_ARGUMENT;
    };
    let mut buf = vec![0u8; max];
    loop {
        match s.read_once(&mut buf) {
            Ok(n) => {
                buf.truncate(n);
                return crate::abi::box_bytes(crate::bytes::Bytes::from(buf));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return -io_code(&e),
        }
    }
}

/// Write a `Bytes` word's content to a TCP or Unix stream socket: the byte
/// count, or the negated error code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_write(h: i64, data: i64) -> i64 {
    let data = unsafe { crate::abi::as_bytes(data) }.as_slice();
    let Some(mut s) = dup(h) else {
        return -INVALID_ARGUMENT;
    };
    match s.write_all_bytes(data) {
        Ok(()) => i64::try_from(data.len()).unwrap_or(i64::MAX),
        Err(e) => -io_code(&e),
    }
}

/// Close a socket: 0, or the negated `InvalidArgument` code for a
/// handle that is not live. Closing twice is the second case, an error
/// rather than a no-op: the handle word is gone.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_net_close(h: i64) -> i64 {
    if table().remove(&h).is_some() {
        0
    } else {
        -INVALID_ARGUMENT
    }
}

/// Resolve `host` (a `Bytes` word of UTF-8 host text) at `port`
/// (0..=65535): a fresh `Bytes` holding one `<ip>:<port>` line per
/// resolved address (the module header's format), or the negated error
/// code. A name that resolves to nothing is an empty `Bytes`, not an
/// error: the resolver answered.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_net_resolve(host: i64, port: i64) -> i64 {
    let Some(name) = (unsafe { host_of(host) }) else {
        return -INVALID_ARGUMENT;
    };
    let Some(port) = port_of(port) else {
        return -INVALID_ARGUMENT;
    };
    match (name, port).to_socket_addrs() {
        Ok(addrs) => {
            let mut out: Vec<u8> = Vec::new();
            for a in addrs {
                out.extend_from_slice(a.to_string().as_bytes());
                out.push(b'\n');
            }
            crate::abi::box_bytes(crate::bytes::Bytes::from(out))
        }
        Err(e) => -io_code(&e),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    /// One `Bytes` word holding `s`'s bytes.
    fn bytes_of(s: &str) -> i64 {
        crate::abi::box_bytes(crate::bytes::Bytes::from(s.as_bytes().to_vec()))
    }

    /// A `Bytes` word's content as text.
    fn text_of(word: i64) -> String {
        String::from_utf8(unsafe { crate::abi::as_bytes(word) }.as_slice().to_vec())
            .expect("utf-8")
    }

    /// A listener on a loopback port with a peer thread that echoes one
    /// line and then closes its side (so the client reaches the end of
    /// the stream).
    fn echoing_peer() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().expect("accept");
            let mut line = Vec::new();
            let mut b = [0u8; 1];
            while s.read(&mut b).unwrap_or(0) == 1 {
                line.push(b[0]);
                if b[0] == b'\n' {
                    break;
                }
            }
            let mut reply = b"echo:".to_vec();
            reply.extend_from_slice(&line);
            let _ = s.write_all(&reply);
            let _ = s.flush();
            // Dropping the stream closes the peer's side: the client's
            // next read is the end of the stream.
        });
        port
    }

    /// A loopback port with nothing listening on it (bound, then
    /// dropped; the race a repeated bind would lose is acceptable for a
    /// refused-connection probe).
    fn dead_port() -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = l.local_addr().expect("local addr").port();
        drop(l);
        port
    }

    /// The standing runtime rule: every `cinch_*` export is a global
    /// text symbol in the built runtime artifact (`nm`-verified, as in
    /// `crate::text`).
    #[test]
    fn net_exports_are_global_text_symbols() {
        let candidates = crate::test_artifacts::runtime_archives();
        let syms = [
            "cinch_net_tcp_connect",
            "cinch_net_tcp_connect_timeout",
            "cinch_net_set_read_timeout",
            "cinch_net_set_write_timeout",
            "cinch_net_tcp_listen",
            "cinch_net_tcp_accept",
            "cinch_net_listener_addr",
            "cinch_net_listener_close",
            "cinch_net_udp_send",
            "cinch_net_udp_bind",
            "cinch_net_udp_recv_from",
            "cinch_net_udp_send_to",
            "cinch_net_udp_addr",
            "cinch_net_udp_close",
            "cinch_net_unix_connect",
            "cinch_net_unix_listen",
            "cinch_net_unix_dgram_send",
            "cinch_net_read",
            "cinch_net_write",
            "cinch_net_close",
            "cinch_net_resolve",
        ];
        for archive in &candidates {
            let out = std::process::Command::new("nm")
                .arg(archive)
                .output()
                .expect("run nm on the runtime artifact");
            let listing = String::from_utf8_lossy(&out.stdout);
            let all_present = syms.iter().all(|sym| {
                listing.lines().any(|line| {
                    let fields: Vec<&str> = line.split_whitespace().collect();
                    // `nm` prints `address T name` (GNU) or `address T
                    // _name` (Mach-O); `U` marks an undefined
                    // reference, which is not an export.
                    fields.len() >= 3
                        && fields[1] == "T"
                        && (fields[2] == *sym || fields[2] == format!("_{sym}"))
                })
            });
            if all_present {
                return;
            }
        }
        panic!(
            "the cinch_net exports are not global text symbols in any runtime artifact ({candidates:?})"
        );
    }

    /// A real loopback round trip: connect, write a line, read the
    /// peer's echo back, read the end of the stream as an empty buffer,
    /// and a closed or invented handle as the named error.
    #[test]
    fn socket_round_trip_eof_and_named_errors() {
        let port = echoing_peer();
        let host = bytes_of("127.0.0.1");
        let h = unsafe { cinch_net_tcp_connect(host, i64::from(port)) };
        assert!(h > 0, "connect: {h} (port {port})");
        let line = bytes_of("hello\n");
        assert_eq!(unsafe { cinch_net_write(h, line) }, 6);
        let reply = unsafe { cinch_net_read(h, 1024) };
        assert!(reply > 0, "read: {reply}");
        assert_eq!(text_of(reply), "echo:hello\n");
        // The peer closed its side: the next read is the end of the
        // stream, an empty buffer rather than an error.
        let eof = unsafe { cinch_net_read(h, 1024) };
        assert!(eof > 0, "eof read: {eof}");
        assert_eq!(unsafe { crate::abi::cinch_bytes_len(eof) }, 0);
        assert_eq!(cinch_net_close(h), 0);
        // A closed handle is the named error, on a read and on a second
        // close alike.
        assert_eq!(unsafe { cinch_net_read(h, 1024) }, -INVALID_ARGUMENT);
        assert_eq!(cinch_net_close(h), -INVALID_ARGUMENT);
        assert_eq!(unsafe { cinch_net_read(4096, 1024) }, -INVALID_ARGUMENT);
        // A refused connection is an error, not a hang and not a panic.
        // The probe frees a port before connecting to it, so the OS can
        // re-hand that port to somebody else in between (observed as a
        // rare flake on a loaded machine); each attempt takes a fresh
        // port, and only a port nobody took can answer the refusal.
        let mut dead = 0;
        for _ in 0..8 {
            dead = unsafe { cinch_net_tcp_connect(host, i64::from(dead_port())) };
            if dead < 0 {
                break;
            }
        }
        assert!(dead < 0, "connect to a freed port never reported an error");
        // The resolver answers at least one address line for the local
        // name, in the documented `<ip>:<port>` shape.
        let localhost = bytes_of("localhost");
        let lines = unsafe { cinch_net_resolve(localhost, i64::from(port)) };
        assert!(lines > 0, "resolve: {lines}");
        let text = text_of(lines);
        assert!(text.ends_with('\n'), "resolve did not newline-terminate: {text:?}");
        assert!(
            text.lines().all(|l| l.contains(':') && l.ends_with(&port.to_string())),
            "resolve lines are not <ip>:<port>: {text:?}"
        );
        // A malformed host or port is the named argument error.
        assert_eq!(unsafe { cinch_net_tcp_connect(localhost, 70000) }, -INVALID_ARGUMENT);
        assert_eq!(unsafe { cinch_net_resolve(host, -1) }, -INVALID_ARGUMENT);
    }

    #[test]
    fn listener_accept_addr_close_and_udp_send_round_trip() {
        let host = bytes_of("127.0.0.1");
        let l = unsafe { cinch_net_tcp_listen(host, 0) };
        assert!(l > 0, "listen: {l}");
        let addr_word = cinch_net_listener_addr(l);
        assert!(addr_word > 0, "addr: {addr_word}");
        let addr_text = text_of(addr_word);
        let port: u16 = addr_text
            .rsplit(':')
            .next()
            .expect("port")
            .parse()
            .expect("numeric port");
        assert!(port > 0);
        let client_thread = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
            s.write_all(b"ping").expect("write");
            let mut buf = [0u8; 4];
            std::io::Read::read_exact(&mut s, &mut buf).expect("read");
            assert_eq!(&buf, b"pong");
        });
        let accepted = cinch_net_tcp_accept(l);
        assert!(accepted > 0, "accept: {accepted}");
        let got = unsafe { cinch_net_read(accepted, 16) };
        assert!(got > 0);
        assert_eq!(text_of(got), "ping");
        assert_eq!(unsafe { cinch_net_write(accepted, bytes_of("pong")) }, 4);
        assert_eq!(cinch_net_close(accepted), 0);
        client_thread.join().expect("client join");
        assert_eq!(cinch_net_listener_close(l), 0);
        assert_eq!(cinch_net_listener_close(l), -INVALID_ARGUMENT);
        assert_eq!(cinch_net_tcp_accept(l), -INVALID_ARGUMENT);
        assert_eq!(cinch_net_listener_addr(l), -INVALID_ARGUMENT);
        // UDP datagram loopback round trip.
        let udp_rx = UdpSocket::bind("127.0.0.1:0").expect("bind udp");
        let udp_port = udp_rx.local_addr().expect("udp addr").port();
        let sent = unsafe { cinch_net_udp_send(host, i64::from(udp_port), bytes_of("syslog!")) };
        assert_eq!(sent, 7);
        let mut rx_buf = [0u8; 32];
        let (n, _) = udp_rx.recv_from(&mut rx_buf).expect("udp recv");
        assert_eq!(&rx_buf[..n], b"syslog!");
    }

    #[test]
    fn udp_unix_and_timeout_round_trips() {
        use crate::platform::TIMED_OUT;
        let host = bytes_of("127.0.0.1");

        // Bound UDP bind / addr / send_to / recv_from / read_timeout / close
        let u1 = unsafe { cinch_net_udp_bind(host, 0) };
        let u2 = unsafe { cinch_net_udp_bind(host, 0) };
        assert!(u1 > 0 && u2 > 0);
        let addr1 = text_of(cinch_net_udp_addr(u1));
        let port1: u16 = addr1.rsplit(':').next().unwrap().parse().unwrap();
        assert_eq!(unsafe { cinch_net_udp_send_to(u2, host, i64::from(port1), bytes_of("dgram-hi")) }, 8);
        let got = unsafe { cinch_net_udp_recv_from(u1, 64) };
        assert!(got > 0);
        let got_text = text_of(got);
        let (peer, payload) = got_text.split_once('\n').expect("peer\\npayload");
        assert!(peer.starts_with("127.0.0.1:"));
        assert_eq!(payload, "dgram-hi");
        // Timeout on idle UDP socket returns -TIMED_OUT
        assert_eq!(cinch_net_set_read_timeout(u1, 30), 0);
        assert_eq!(unsafe { cinch_net_udp_recv_from(u1, 64) }, -TIMED_OUT);
        assert_eq!(cinch_net_udp_close(u1), 0);
        assert_eq!(cinch_net_udp_close(u2), 0);

        // Unix domain stream listener / connect / accept / read / write / timeout
        let sock_path = std::env::temp_dir().join(format!("cinch_unix_stream_{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&sock_path);
        let sock_w = bytes_of(&sock_path.display().to_string());
        let ul = unsafe { cinch_net_unix_listen(sock_w) };
        assert!(ul > 0, "unix listen: {ul}");
        assert_eq!(text_of(cinch_net_listener_addr(ul)), sock_path.display().to_string());
        let sp_clone = sock_path.clone();
        let t = std::thread::spawn(move || {
            let mut c = UnixStream::connect(&sp_clone).expect("unix connect");
            c.write_all(b"unix-ping").expect("write");
            let mut buf = [0u8; 9];
            c.read_exact(&mut buf).expect("read");
            assert_eq!(&buf, b"unix-pong");
        });
        let acc = cinch_net_tcp_accept(ul);
        assert!(acc > 0, "unix accept: {acc}");
        let msg = unsafe { cinch_net_read(acc, 64) };
        assert!(msg > 0);
        assert_eq!(text_of(msg), "unix-ping");
        assert_eq!(unsafe { cinch_net_write(acc, bytes_of("unix-pong")) }, 9);
        assert_eq!(cinch_net_close(acc), 0);
        t.join().expect("unix client");
        assert_eq!(cinch_net_listener_close(ul), 0);
        let _ = std::fs::remove_file(&sock_path);

        // Unix domain datagram send (syslog /dev/log transport)
        let dgram_path = std::env::temp_dir().join(format!("cinch_unix_dgram_{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&dgram_path);
        let rx = UnixDatagram::bind(&dgram_path).expect("bind unix dgram");
        let sent = unsafe {
            cinch_net_unix_dgram_send(bytes_of(&dgram_path.display().to_string()), bytes_of("<14>hi"))
        };
        assert_eq!(sent, 6);
        let mut dbuf = [0u8; 32];
        let dn = rx.recv(&mut dbuf).expect("recv unix dgram");
        assert_eq!(&dbuf[..dn], b"<14>hi");
        let _ = std::fs::remove_file(&dgram_path);
    }
}
