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
        let source = common::cinch_corpus::source("tls_deadline", "stalled_partial_tls_handshake_retains_the_absolute_deadline").replace("__HONOR__", honor_cancel);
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
    let source = common::cinch_corpus::source("tls_deadline", "partial_tls_handshake_cancellation_returns_then_permits_finite_cleanup");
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
