//! Typed bounded TCP through the selected seed/selfhost frontend.
//! Peers synchronize by TCP messages and channels, never scheduling sleeps.
mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

fn with_peer(
    source: &str,
    peer: impl FnOnce(TcpStream, Receiver<()>) -> std::io::Result<()> + Send + 'static,
) -> (i32, String) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (release, released) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let (stream, _) = listener.accept()?;
        drop(listener);
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        peer(stream, released)
    });
    let source = source.replace("__PORT__", &address.port().to_string());
    let result = common::source_frontend::run_project_source_io(&source, b"", &[]);
    let _ = release.send(());
    // Wake accept if compilation failed before the program connected.
    let _ = TcpStream::connect_timeout(&address, Duration::from_millis(100));
    let peer_result = thread.join().expect("TCP peer panicked");
    let result = result.expect("typed deadline source failed");
    peer_result.expect("TCP barrier failed");
    result
}

#[test]
fn typed_until_round_trip_stalled_read_and_named_refusals() {
    let source = common::cinch_corpus::source("net_deadline", "typed_until_round_trip_stalled_read_and_named_refusals");
    let (code, output) = with_peer(source, |mut stream, released| {
        let mut request = [0; 4];
        stream.read_exact(&mut request)?;
        assert_eq!(&request, b"ping");
        stream.write_all(b"R")?;
        // Keep the peer open and silent until the bounded read has returned.
        released.recv_timeout(Duration::from_secs(5)).expect("bounded read did not finish");
        Ok(())
    });
    assert_eq!(code, 0);
    assert_eq!(output, "");
}

#[test]
fn typed_deadline_cleanup_is_io_only_and_still_times_out() {
    let source = common::cinch_corpus::source("net_deadline", "typed_deadline_cleanup_is_io_only_and_still_times_out");
    let (code, output) = with_peer(source, |mut stream, released| {
        let mut request = [0; 4];
        stream.read_exact(&mut request)?;
        assert_eq!(&request, b"ping");
        stream.write_all(b"R")?;
        released.recv_timeout(Duration::from_secs(5)).expect("cleanup deadline did not finish");
        Ok(())
    });
    assert_eq!(code, 0);
    assert_eq!(output, "");
}

#[test]
fn structured_cancel_returns_named_error_then_allows_bounded_cleanup() {
    let source = common::cinch_corpus::source("net_deadline", "structured_cancel_returns_named_error_then_allows_bounded_cleanup");
    let (code, output) = with_peer(source, |mut stream, _| {
        let mut byte = [0];
        stream.read_exact(&mut byte)?;
        assert_eq!(&byte, b"S");
        stream.write_all(b"R")?;
        // The parent waits for an MVar barrier before failing its child;
        // this byte is cleanup sent by the canceled child, not peer data.
        stream.read_exact(&mut byte)?;
        assert_eq!(&byte, b"C");
        assert_eq!(stream.read(&mut byte)?, 0);
        Ok(())
    });
    assert_eq!(code, 0);
    assert_eq!(output, "C", "the canceled read must return NetCancelled before join finishes");
}

#[test]
fn cancellable_network_calls_require_the_cancel_effect() {
    for call in [
        "net-connect-until \"127.0.0.1\" 80 0",
        "net-read-until (Socket 0) 1 0",
        "net-write-until (Socket 0) (string-to-bytes \"x\") 0",
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("net_deadline", "cancellable_network_calls_require_the_cancel_effect"), &[("_n_call", &(call).to_string())]);
        let error = common::source_frontend::check_project_source(&source)
            .expect_err("cancellable network call must not typecheck as IO-only");
        assert!(error.contains("Cancel"), "{call}: {error}");
    }
}

#[test]
fn bounded_network_calls_refuse_freestanding_wasm() {
    let profile = cinch::core::TargetProfile::wasm32(cinch::core::ArtifactProfile::CoreWasm);
    for call in [
        "net-connect-until \"127.0.0.1\" 80 0",
        "net-read-until (Socket 0) 1 0",
        "net-write-until (Socket 0) (string-to-bytes \"x\") 0",
        "net-connect-deadline \"127.0.0.1\" 80 0",
        "net-read-deadline (Socket 0) 1 0",
        "net-write-deadline (Socket 0) (string-to-bytes \"x\") 0",
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("net_deadline", "bounded_network_calls_refuse_freestanding_wasm"), &[("_n_call", &(call).to_string())]);
        let error = common::source_frontend::emit_project_source_ir_profile(&source, &profile)
            .expect_err("bounded TCP must not link absent freestanding runtime symbols");
        assert!(error.contains("bounded TCP requires a native target"), "{call}: {error}");
    }
}


#[test]
fn raw_network_intrinsics_cannot_run_during_staging() {
    // Raw imports have pure boundary signatures. That must not grant compile-time
    // permission to perform I/O or silently produce a made-up Result value.
    for (symbol, signature, call) in [
        ("netTcpConnect", "Bytes -> I64 -> Result I64 I64", "raw (bytes-new 0) 80"),
        ("netTcpConnectUntil", "Bytes -> I64 -> I64 -> I64 -> Result I64 I64", "raw (bytes-new 0) 80 0 1"),
        ("netReadUntil", "I64 -> Nat -> I64 -> I64 -> Result I64 Bytes", "raw 0 1 0 1"),
        ("netWriteUntil", "I64 -> Bytes -> I64 -> I64 -> Result I64 Nat", "raw 0 (bytes-new 0) 0 1"),
    ] {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("net_deadline", "raw_network_intrinsics_cannot_run_during_staging"), &[("_n_symbol", &(symbol).to_string()), ("_n_signature", &(signature).to_string()), ("_n_call", &(call).to_string())]);
        let error = common::source_frontend::check_project_source(&source)
            .expect_err("raw network operation must never execute during staging");
        assert!(error.contains("compile time") && error.contains(symbol), "{symbol}: {error}");
    }
}
