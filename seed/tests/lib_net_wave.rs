//! Integration tests for networking wave additions:
//! `Effect.Net` (bound UDP, Unix stream/dgram sockets, socket read timeouts -> `NetTimedOut`),
//! `Effect.Syslog` (`syslog-dial-unix`), and `Effect.TextProto` (`tp-dial` over loopback TCP).
mod common;

#[test]
fn net_wave_udp_unix_timeouts_syslog_and_textproto_dial_work() {
    let dir = common::project(
        "net_wave",
        &[
            ("effect/file-utils.cinch", include_str!("../prelude/effect/file-utils.cinch")),
            ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
            ("effect/net.cinch", include_str!("../prelude/effect/net.cinch")),
            ("effect/syslog.cinch", include_str!("../prelude/effect/syslog.cinch")),
            ("text/text-proto.cinch", include_str!("../prelude/text/text-proto.cinch")),
            ("effect/text-proto.cinch", include_str!("../prelude/effect/text-proto.cinch")),
            ("Main.cinch", main_src_src()),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

fn main_src_src() -> &'static str {
    common::cinch_corpus::source("lib_net_wave", "main_src")
}
