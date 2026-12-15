//! Integration tests for Effect.Expvar (publishable live metrics and /debug/vars JSON)
//! and Effect.Syslog (RFC 3164 / RFC 5424 formatting, custom sink, Effect.Log bridge,
//! and live loopback UDP and TCP syslog server capture).
mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use std::io::Read;
use std::net::{TcpListener, UdpSocket};
use std::sync::mpsc;
use std::time::Duration;

/// All source-distributed modules required by Effect.Expvar and Effect.Syslog.
fn expvar_syslog_modules<'a>(main: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![
        (
            "data/bytes/build.cinch",
            include_str!("../prelude/data/bytes/build.cinch"),
        ),
        (
            "data/ip-addr.cinch",
            include_str!("../prelude/data/ip-addr.cinch"),
        ),
        (
            "text/uri.cinch",
            include_str!("../prelude/text/uri.cinch"),
        ),
        (
            "text/punycode.cinch",
            include_str!("../prelude/text/punycode.cinch"),
        ),
        (
            "text/cookie.cinch",
            include_str!("../prelude/text/cookie.cinch"),
        ),
        (
            "text/text-proto.cinch",
            include_str!("../prelude/text/text-proto.cinch"),
        ),
        (
            "text/url.cinch",
            include_str!("../prelude/text/url.cinch"),
        ),
        (
            "text/url/codec.cinch",
            include_str!("../prelude/text/url/codec.cinch"),
        ),
        (
            "text/url/error.cinch",
            include_str!("../prelude/text/url/error.cinch"),
        ),
        (
            "text/url/ip.cinch",
            include_str!("../prelude/text/url/ip.cinch"),
        ),
        (
            "text/url/model.cinch",
            include_str!("../prelude/text/url/model.cinch"),
        ),
        (
            "text/url/parser.cinch",
            include_str!("../prelude/text/url/parser.cinch"),
        ),
        (
            "text/url/query.cinch",
            include_str!("../prelude/text/url/query.cinch"),
        ),
        (
            "text/url/resolve.cinch",
            include_str!("../prelude/text/url/resolve.cinch"),
        ),
        (
            "text/url/scan.cinch",
            include_str!("../prelude/text/url/scan.cinch"),
        ),
        (
            "text/url/userinfo.cinch",
            include_str!("../prelude/text/url/userinfo.cinch"),
        ),
        (
            "text/http.cinch",
            include_str!("../prelude/text/http.cinch"),
        ),
        (
            "data/mutable/var.cinch",
            include_str!("../prelude/data/mutable/var.cinch"),
        ),
        (
            "effect/net.cinch",
            include_str!("../prelude/effect/net.cinch"),
        ),
        (
            "effect/log.cinch",
            include_str!("../prelude/effect/log.cinch"),
        ),
        (
            "effect/expvar.cinch",
            include_str!("../prelude/effect/expvar.cinch"),
        ),
        (
            "effect/syslog.cinch",
            include_str!("../prelude/effect/syslog.cinch"),
        ),
        ("Main.cinch", main),
    ]
}

/// Build `Main.cinch` at the requested optimization level and return the executable path.
fn build_at_opt(dir: &std::path::Path, out_name: &str, opt_level: u8) -> std::path::PathBuf {
    let exe = dir.join(out_name);
    let profile = TargetProfile {
        reclaim: true,
        ..TargetProfile::native()
    };
    let opts = DriverOptions {
        opt_level: Some(opt_level),
        ..DriverOptions::default()
    };
    let code = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
        &opts,
    )
    .unwrap_or_else(|e| panic!("build at -O{opt_level} failed: {e}"));
    assert_eq!(code, 0, "driver build returned {code} at -O{opt_level}");
    exe
}

/// Run a compiled executable with `CINCH_LEAK_CHECK=1`, asserting exit code 0 and zero leaks.
fn run_leak_checked(exe: &std::path::Path, label: &str) {
    let output = std::process::Command::new(exe)
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap_or_else(|e| panic!("execute {label}: {e}"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{label} failed with exit={:?}, stderr={stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{label} reported memory leaks: {stderr}"
    );
}

/// Every declaration in Effect.Expvar and Effect.Syslog carries canonical documentation.
#[test]
fn expvar_and_syslog_have_canonical_documentation() {
    common::assert_documented(
        "Effect.Expvar",
        include_str!("../prelude/effect/expvar.cinch"),
    );
    common::assert_documented(
        "Effect.Syslog",
        include_str!("../prelude/effect/syslog.cinch"),
    );
}

/// Exercise all 5 Effect.Expvar variable types, duplicate publish rejection, explicit registry
/// isolation, nested maps, dynamic callbacks, sorted JSON snapshots, and /debug/vars HTTP
/// responses at both -O0 and -O2 with leak checking.
#[test]
fn expvar_metrics_registry_and_http_response() {
    let main = common::cinch_corpus::source("lib_expvar_syslog", "expvar_metrics_registry_and_http_response");

    let dir = common::project("expvar_suite", &expvar_syslog_modules(main));
    for opt in [0u8, 2u8] {
        let exe = build_at_opt(&dir, &format!("expvar_O{opt}"), opt);
        run_leak_checked(&exe, &format!("expvar -O{opt}"));
    }
    common::cleanup(&dir);
}

/// Exercise pure Effect.Syslog facilities, severities, priority roundtrips, UTC timestamps,
/// RFC 3164 / RFC 5424 formatting, CR/LF sanitization, and Effect.Log level mapping.
#[test]
fn syslog_pure_formatting_priorities_and_timestamps() {
    let main = common::cinch_corpus::source("lib_expvar_syslog", "syslog_pure_formatting_priorities_and_timestamps");

    let dir = common::project("syslog_pure", &expvar_syslog_modules(main));
    for opt in [0u8, 2u8] {
        let exe = build_at_opt(&dir, &format!("syslog_pure_O{opt}"), opt);
        run_leak_checked(&exe, &format!("syslog_pure -O{opt}"));
    }
    common::cleanup(&dir);
}

/// Exercise custom sink capture, all 8 severity helpers, Effect.Log bridge, and real loopback
/// UDP and TCP syslog server capture (including post-close Err SyslogClosed) at -O0 and -O2
/// with leak checking.
#[test]
fn syslog_sink_log_bridge_and_live_udp_tcp_loopback() {
    for opt in [0u8, 2u8] {
        let udp_rx = UdpSocket::bind("127.0.0.1:0").expect("bind loopback UDP syslog server");
        let udp_port = udp_rx.local_addr().unwrap().port();

        let tcp_srv = TcpListener::bind("127.0.0.1:0").expect("bind loopback TCP syslog server");
        let tcp_port = tcp_srv.local_addr().unwrap().port();

        let dir = common::project(&format!("syslog_live_O{opt}"), &[]);
        let sink_path = dir.join("captured_sink.log");
        let sink_path_str = sink_path.to_str().expect("UTF-8 sink path");

        let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_expvar_syslog", "syslog_sink_log_bridge_and_live_udp_tcp_loopback"), &[("sink_path_str", &(sink_path_str).to_string()), ("udp_port", &(udp_port).to_string()), ("tcp_port", &(tcp_port).to_string())]);

        for (name, src) in expvar_syslog_modules(&main) {
            std::fs::write(dir.join(name), src).expect("write module");
        }
        let exe = build_at_opt(&dir, &format!("syslog_live_O{opt}"), opt);

        let (udp_tx, udp_rx_chan) = mpsc::channel::<Vec<String>>();
        std::thread::spawn(move || {
            let _ = udp_rx.set_read_timeout(Some(Duration::from_secs(10)));
            let mut msgs = Vec::new();
            let mut buf = [0u8; 65535];
            for _ in 0..3 {
                match udp_rx.recv(&mut buf) {
                    Ok(n) => msgs.push(String::from_utf8_lossy(&buf[..n]).into_owned()),
                    Err(_) => break,
                }
            }
            let _ = udp_tx.send(msgs);
        });

        let (tcp_tx, tcp_rx_chan) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut received = String::new();
            if let Ok((mut stream, _)) = tcp_srv.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let mut bytes = Vec::new();
                let _ = stream.read_to_end(&mut bytes);
                received = String::from_utf8_lossy(&bytes).into_owned();
            }
            let _ = tcp_tx.send(received);
        });

        run_leak_checked(&exe, &format!("syslog_live -O{opt}"));

        let udp_msgs = udp_rx_chan
            .recv_timeout(Duration::from_secs(10))
            .expect("receive captured UDP syslog datagrams");
        assert_eq!(udp_msgs.len(), 3, "UDP msgs at -O{opt}: {udp_msgs:?}");
        assert!(
            udp_msgs[0].starts_with("<134>")
                && udp_msgs[0].ends_with(" udphost udptest[1234]: udp-rfc3164-msg"),
            "unexpected UDP msg 0: {}",
            udp_msgs[0]
        );
        assert!(
            udp_msgs[1].starts_with("<131>1 ")
                && udp_msgs[1].ends_with(" udphost udptest 1234 U54 - udp-rfc5424-msg"),
            "unexpected UDP msg 1: {}",
            udp_msgs[1]
        );
        assert!(
            udp_msgs[2].starts_with("<131>1 ")
                && udp_msgs[2].contains(
                    "\"fields\":{\"code\":500},\"level\":\"error\",\"message\":\"udp-log-bridge\""
                ),
            "unexpected UDP msg 2: {}",
            udp_msgs[2]
        );

        let tcp_raw = tcp_rx_chan
            .recv_timeout(Duration::from_secs(10))
            .expect("receive captured TCP syslog stream");
        assert!(
            tcp_raw.ends_with('\n'),
            "TCP stream must be newline-framed: {tcp_raw:?}"
        );
        let tcp_lines: Vec<&str> = tcp_raw.trim_end_matches('\n').split('\n').collect();
        assert_eq!(tcp_lines.len(), 2, "TCP lines at -O{opt}: {tcp_lines:?}");
        assert!(
            tcp_lines[0].starts_with("<149>")
                && tcp_lines[0].ends_with(" tcphost tcptest[5678]: tcp-first line"),
            "unexpected TCP line 0: {}",
            tcp_lines[0]
        );
        assert!(
            tcp_lines[1].starts_with("<150>1 ")
                && tcp_lines[1].contains(
                    "\"fields\":{\"port\":8080},\"level\":\"info\",\"message\":\"tcp-started\""
                ),
            "unexpected TCP line 1: {}",
            tcp_lines[1]
        );

        common::cleanup(&dir);
    }
}
