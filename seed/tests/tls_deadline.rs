//! Native TLS handshake deadlines on real TCP, with message/channel barriers.
//! The peer deliberately withholds the remainder of a TLS record; no test sleeps.
mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

fn with_peer(
    source: &str,
    connections: usize,
    peer: impl FnOnce(Vec<TcpStream>, Receiver<()>) -> std::io::Result<()> + Send + 'static,
) -> (i32, String) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (release, released) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let mut streams = Vec::with_capacity(connections);
        for _ in 0..connections {
            let (stream, _) = listener.accept()?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            stream.set_write_timeout(Some(Duration::from_secs(5)))?;
            streams.push(stream);
        }
        peer(streams, released)
    });
    let source = source.replace("__PORT__", &address.port().to_string());
    let result = common::source_frontend::run_project_source_io(&source, b"", &[("CINCH_THREADS", "1")]);
    let _ = release.send(());
    // Wake all accepts if source compilation failed before making connections.
    for _ in 0..connections {
        let _ = TcpStream::connect_timeout(&address, Duration::from_millis(100));
    }
    let peer_result = thread.join().expect("TLS peer panicked");
    let result = result.expect("typed TLS deadline source failed");
    assert!(peer_result.is_ok(), "TLS peer barrier failed: {peer_result:?}; actual source exit/output: {result:?}");
    result
}

fn receive_client_hello(stream: &mut TcpStream) -> std::io::Result<()> {
    let mut header = [0; 5];
    stream.read_exact(&mut header)?;
    assert_eq!(header[0], 22, "the real TLS client must send a handshake record");
    let size = u16::from_be_bytes([header[3], header[4]]) as usize;
    assert!((4..=16384).contains(&size));
    let mut hello = vec![0; size];
    stream.read_exact(&mut hello)?;
    assert_eq!(hello[0], 1, "the record must contain ClientHello");
    Ok(())
}

#[test]
fn stalled_partial_tls_handshake_retains_the_absolute_deadline() {
    // Both branches must use bounded Net operations, including cleanup's
    // cancellation-ignoring branch. The peer sends only two header bytes.
    for honor_cancel in ["True", "False"] {
        let source = r#"
module Main where
  import Crypto.Tls
  import Data.Bool
  import Data.Bytes
  import Data.Nat
  import Data.Result
  import Data.String
  import Effect.Clock
  import Effect.Net
  import Effect.Tls

  deadline :: forall r. using (io :: Io r) => U64 ->{IO r} I64
  deadline duration = case checked-add-u64 (clock-monotonic-ns ()) duration of
    None -> 9223372036854775807
    Some total -> case checked-u64-to-i64 total of
      None -> 9223372036854775807
      Some n -> n

  exercise :: forall r. using (io :: Io r) => Socket ->{IO r, Cancel r} Int
  exercise sock =
    let cfg = tls-config-with-curves [CurveX25519] (tls-config-with-server-name "broker.test" tls-config-default) in
    case tls-client-until sock cfg (deadline 1000000000) __HONOR__ of
      Err (TlsIoNet NetTimedOut) -> case net-write-deadline sock (string-to-bytes "T") (deadline 1000000000) of
        Ok 1 -> 0
        _ -> 1
      Ok conn -> case tls-abort conn of
        Ok _ -> 2
        Err _ -> 2
      Err _ -> 3

  main :: Unit ->{IO r, Cancel r} Int
  main u = with (io = newIO ()) in
    case net-connect-until "127.0.0.1" __PORT__ (deadline 5000000000) of
      Err _ -> 4
      Ok sock ->
        let result = exercise sock in
        case net-close sock of
          Ok _ -> result
          Err _ -> case result of
            0 -> 5
            n -> n
"#.replace("__HONOR__", honor_cancel);
        let (code, output) = with_peer(&source, 1, |mut streams, released| {
            let stream = &mut streams[0];
            receive_client_hello(stream)?;
            stream.write_all(&[22, 3])?;
            let mut marker = [0];
            stream.read_exact(&mut marker)?;
            assert_eq!(&marker, b"T", "deadline failure must return as NetTimedOut");
            assert_eq!(stream.read(&mut marker)?, 0);
            released.recv_timeout(Duration::from_secs(5)).expect("TLS deadline source did not finish");
            Ok(())
        });
        assert_eq!(code, 0, "honor_cancel={honor_cancel}");
        assert_eq!(output, "");
    }
}

#[test]
fn partial_tls_handshake_cancellation_returns_then_permits_finite_cleanup() {
    let source = r#"
module Main where
  import Crypto.Tls
  import Data.Bool
  import Data.Bytes
  import Data.Nat
  import Data.Result
  import Data.String
  import Effect.Clock
  import Effect.Net
  import Effect.Tls

  deadline :: forall r. using (io :: Io r) => Unit ->{IO r} I64
  deadline u = case checked-add-u64 (clock-monotonic-ns ()) 5000000000 of
    None -> 9223372036854775807
    Some total -> case checked-u64-to-i64 total of
      None -> 9223372036854775807
      Some n -> n

  reader :: forall r. using (io :: Io r) => Socket ->{IO r, Cancel r} Result LoadError Nat
  reader sock =
    let cfg = tls-config-with-curves [CurveX25519] (tls-config-with-server-name "broker.test" tls-config-default) in
    case tls-client-until sock cfg 9223372036854775807 True of
      Err (TlsIoNet NetCancelled) ->
        let sent = net-write-deadline sock (string-to-bytes "C") (deadline ()) in
        let closed = net-close sock in
        case (sent, closed) of
          (Ok 1, Ok _) -> case ioWrite (string-to-bytes "C") of
            _ -> Ok 0
          (Err _, _) -> Err (LoadError 2)
          (_, Err _) -> Err (LoadError 5)
          _ -> Err (LoadError 2)
      Ok conn -> case tls-abort conn of
        Ok _ -> Err (LoadError 3)
        Err _ -> Err (LoadError 3)
      Err error ->
        let _ = ioWrite (string-to-bytes (tls-io-error-message error)) in
        case net-close sock of
          Ok _ -> Err (LoadError 4)
          Err _ -> Err (LoadError 4)

  fail-after-partial :: forall r. using (io :: Io r) => Socket ->{IO r, Cancel r} Result LoadError Nat
  fail-after-partial control =
    let received = net-read-until control 1 (deadline ()) in
    let closed = net-close control in
    case (received, closed) of
      (Err _, _) -> Err (LoadError 9)
      (Ok _, Err _) -> Err (LoadError 13)
      (Ok bytes, Ok _) -> case string-from-bytes bytes of
        Some "R" -> Err (LoadError 7)
        _ -> Err (LoadError 8)
  work :: forall r. using (io :: Io r) => Socket -> Socket ->{Async r, IO r, Cancel r, Diverge} Result LoadError (Nat, Nat)
  work sock control = withScope $ \scope -> do
    worker <- spawn scope (\() -> reader sock)
    failure <- spawn scope (\() -> fail-after-partial control)
    joinAllOrCancel scope failure worker

  main :: Unit ->{Async r, IO r, Cancel r, Diverge} Int
  main u = with (io = newIO ()) in
    case net-connect-until "127.0.0.1" __PORT__ (deadline ()) of
      Err _ -> 10
      Ok sock -> case net-connect-until "127.0.0.1" __PORT__ (deadline ()) of
        Err _ -> case net-close sock of
          Ok _ -> 11
          Err _ -> 11
        Ok control -> case work sock control of
          Err (LoadError code) ->
            if code == 7 then 0 else 12
          _ -> 12
"#;
    let (code, output) = with_peer(source, 2, |mut streams, _| {
        let mut control = streams.pop().unwrap();
        let mut data = streams.pop().unwrap();
        receive_client_hello(&mut data).map_err(|error| std::io::Error::new(error.kind(), format!("ClientHello: {error}")))?;
        data.write_all(&[22, 3])?;
        // Cancellation cannot happen until the actual ClientHello was received
        // and the partial peer record was sent. No scheduler timing is assumed.
        control.write_all(b"R")?;
        let mut marker = [0];
        data.read_exact(&mut marker).map_err(|error| std::io::Error::new(error.kind(), format!("cleanup marker: {error}")))?;
        assert_eq!(&marker, b"C");
        assert_eq!(data.read(&mut marker).map_err(|error| std::io::Error::new(error.kind(), format!("cleanup EOF: {error}")))?, 0);
        Ok(())
    });
    assert_eq!(code, 0);
    assert_eq!(output, "C", "canceled TLS must return NetCancelled before structured join finishes");
}
