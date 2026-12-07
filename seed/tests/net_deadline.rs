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
    let source = r#"
module Main where
  import Data.Bytes
  import Data.Nat
  import Data.Result
  import Data.String
  import Effect.Clock
  import Effect.Net

  deadline :: forall r. using (io :: Io r) => U64 ->{IO r} I64
  deadline duration = case checked-add-u64 (clock-monotonic-ns ()) duration of
    None -> 9223372036854775807
    Some total -> case checked-u64-to-i64 total of
      None -> 9223372036854775807
      Some n -> n

  exercise :: forall r. using (io :: Io r) => Socket -> I64 ->{IO r, Cancel r} Int
  exercise s limit = case net-write-until s (string-to-bytes "ping") limit of
    Err e -> 1
    Ok 4 -> case net-read-until s 1 limit of
      Err e -> 2
      Ok b -> case string-from-bytes b of
        Some "R" -> case net-read-until s 1 (deadline 50000000) of
          Err NetTimedOut -> 0
          _ -> 3
        _ -> 4
    _ -> 5

  refusals :: forall r. using (io :: Io r) => Unit ->{IO r, Cancel r} Int
  refusals u = case net-connect-until "localhost" 80 9223372036854775807 of
    Err NetInvalidArgument -> case net-connect-until "127.0.0.1" 80 0 of
      Err NetTimedOut -> case net-connect-until "127.0.0.1" 80 (-1) of
        Err NetInvalidArgument -> 0
        _ -> 6
      _ -> 7
    _ -> 8

  main :: Unit ->{IO r, Cancel r} Int
  main u = with (io = newIO ()) in case refusals () of
    0 -> let limit = deadline 5000000000 in
      case net-connect-until "127.0.0.1" __PORT__ limit of
        Err e -> 9
        Ok s -> let result = exercise s limit in case net-close s of
          Ok _ -> result
          Err e -> 10
    n -> n
"#;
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
    let source = r#"
module Main where
  import Data.Nat
  import Data.Result
  import Data.String
  import Effect.Clock
  import Effect.Net

  deadline :: forall r. using (io :: Io r) => U64 ->{IO r} I64
  deadline duration = case checked-add-u64 (clock-monotonic-ns ()) duration of
    None -> 9223372036854775807
    Some total -> case checked-u64-to-i64 total of
      None -> 9223372036854775807
      Some n -> n

  exercise :: forall r. using (io :: Io r) => Socket -> I64 ->{IO r} Int
  exercise s limit = case net-write-deadline s (string-to-bytes "ping") limit of
    Ok 4 -> case net-read-deadline s 1 limit of
      Ok b -> case string-from-bytes b of
        Some "R" -> case net-read-deadline s 1 (deadline 50000000) of
          Err NetTimedOut -> 0
          _ -> 1
        _ -> 2
      Err e -> 3
    _ -> 4

  main :: Unit ->{IO r} Int
  main u = with (io = newIO ()) in let limit = deadline 5000000000 in
    case net-connect-deadline "127.0.0.1" __PORT__ limit of
      Err e -> 5
      Ok s -> let result = exercise s limit in case net-close s of
        Ok _ -> result
        Err e -> 6
"#;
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
    let source = r#"
module Main where
  import Data.Nat
  import Data.Result
  import Data.String
  import Effect.Clock
  import Effect.Concurrent.MVar
  import Effect.Net

  deadline :: forall r. using (io :: Io r) => Unit ->{IO r} I64
  deadline u = case checked-add-u64 (clock-monotonic-ns ()) 5000000000 of
    None -> 9223372036854775807
    Some total -> case checked-u64-to-i64 total of
      None -> 9223372036854775807
      Some n -> n

  worker :: forall r. using (io :: Io r) => Socket -> MVar Unit ->{IO r, MVar, Cancel r, Diverge} Result LoadError Nat
  worker s ready = case mvar-put ready () of
    _ -> case net-read-until s 1 9223372036854775807 of
      Err NetCancelled -> case net-write-deadline s (string-to-bytes "C") (deadline ()) of
        Ok 1 -> case net-close s of
          _ -> case ioWrite (string-to-bytes "C") of
            _ -> Ok 0
        _ -> case net-close s of
          _ -> Err (LoadError 2)
      _ -> case net-close s of
        _ -> Err (LoadError 3)

  work :: forall r. using (io :: Io r) => Socket ->{Async r, IO r, MVar, Cancel r, Diverge} Result LoadError (Nat, Nat)
  work s = let ready = mvar-new-empty () in withScope $ \scope -> do
    failure <- spawn scope (\() -> case mvar-take ready of
      _ -> Err (LoadError 7))
    reader <- spawn scope (\() -> worker s ready)
    joinAllOrCancel scope failure reader

  handshake :: forall r. using (io :: Io r) => Socket -> I64 ->{IO r, Cancel r} Int
  handshake s limit = case net-write-until s (string-to-bytes "S") limit of
    Ok 1 -> case net-read-until s 1 limit of
      Ok b -> case string-from-bytes b of
        Some "R" -> 0
        _ -> 1
      _ -> 2
    _ -> 3

  main :: Unit ->{Async r, IO r, MVar, Cancel r, Diverge} Int
  main u = with (io = newIO ()) in let limit = deadline () in
    case net-connect-until "127.0.0.1" __PORT__ limit of
      Err e -> 4
      Ok s -> case handshake s limit of
        0 -> case work s of
          Err (LoadError 7) -> 0
          _ -> 5
        _ -> case net-close s of
          _ -> 6
"#;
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
        let source = format!(
            "module Main where\n  import Data.String\n  import Effect.Net\n  main :: Unit ->{{IO r}} Int\n  main u = with (io = newIO ()) in case {call} of\n    _ -> 0\n"
        );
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
        let source = format!(
            "module Main where\n  import Data.String\n  import Effect.Net\n  main :: Unit ->{{IO r, Cancel r}} Int\n  main u = with (io = newIO ()) in case {call} of\n    Ok _ -> 1\n    Err _ -> 0\n"
        );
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
        let source = format!(
            "module Main where\n  import Data.Bytes\n  foreign import ccall \"cinch.runtime.{symbol}\" raw :: {signature}\n  stage result :: Int\n  stage result = case {call} of\n    _ -> 0\n  generate do\n    emit (quoteDecls where {{ answer :: Int; answer = $(quoteInt result) }})\n"
        );
        let error = common::source_frontend::check_project_source(&source)
            .expect_err("raw network operation must never execute during staging");
        assert!(error.contains("compile time") && error.contains(symbol), "{symbol}: {error}");
    }
}
