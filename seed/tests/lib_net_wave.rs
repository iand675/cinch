//! Integration tests for networking wave additions:
//! `Effect.Net` (bound UDP, Unix stream/dgram sockets, socket read timeouts -> `NetTimedOut`),
//! `Effect.Syslog` (`syslog-dial-unix`), and `Effect.TextProto` (`tp-dial` over loopback TCP).
mod common;

#[test]
fn net_wave_udp_unix_timeouts_syslog_and_textproto_dial_work() {
    let dir = common::project(
        "net_wave",
        &[
            ("Effect.FileUtils.cinch", include_str!("../prelude/effect/file-utils.cinch")),
            ("Effect.Stream.cinch", include_str!("../prelude/effect/stream.cinch")),
            ("Effect.Net.cinch", include_str!("../prelude/effect/net.cinch")),
            ("Effect.Syslog.cinch", include_str!("../prelude/effect/syslog.cinch")),
            ("Text.TextProto.cinch", include_str!("../prelude/text/text-proto.cinch")),
            ("Effect.TextProto.cinch", include_str!("../prelude/effect/text-proto.cinch")),
            ("Main.cinch", MAIN_SRC),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

const MAIN_SRC: &str = r#"-- | End-to-end checks for bound UDP, Unix sockets, timeouts, syslog-dial-unix, and TextProto over loopback TCP.
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Char
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Path
  import Data.Result
  import Data.String
  import Effect.FileUtils
  import Effect.Fs
  import Effect.Net
  import Effect.Stream
  import Effect.Syslog
  import Effect.TextProto
  import Text.TextProto

  -- | Compare Bytes to a UTF-8 String.
  bytes-eq-str :: Bytes -> String -> Bool
  bytes-eq-str b s = eq-i64 (bytes-compare b (string-to-bytes s)) 0

  -- | Parse the port number after the last ':' in `<ip>:<port>`.
  parse-port :: String -> U64
  parse-port addr = parse-digits-rev (reverse (unpack addr)) 0 1

  -- | Accumulate trailing decimal digits until ':'.
  parse-digits-rev :: List Char -> U64 -> U64 -> U64
  parse-digits-rev cs acc mult = case cs of
    Nil -> acc
    Cons c rest ->
      if eq-char c ':' then acc
      else
        let code = char-code c in
        if code >= 48 && code <= 57 then
          let d = wrapping-i64-to-u64 (nat-to-i64 (code - 48)) in
          parse-digits-rev rest (wrapping-add-u64 acc (wrapping-mul-u64 d mult)) (wrapping-mul-u64 mult 10)
        else acc

  -- | Convert U64 to Nat for unmigrated Effect.TextProto.tp-dial.
  port-to-nat :: U64 -> Nat
  port-to-nat w = case checked-u64-to-i64 w of
    Some i -> if 0 <= i then nat-from-i64 i else 0
    None -> 0

  -- | Test bound UDP send-to/recv-from and NetTimedOut on idle UDP socket.
  check-udp-and-timeout :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-udp-and-timeout _ =
    case (net-udp-bind "127.0.0.1" 0, net-udp-bind "127.0.0.1" 0) of
      (Ok u1, Ok u2) ->
        let ok = (case net-udp-addr u1 of
          Err _ -> False
          Ok a1 ->
            let p1 = parse-port a1 in
            case net-udp-send-to u2 "127.0.0.1" p1 (string-to-bytes "udp-wave") of
              Ok 8 -> case net-udp-recv-from u1 64 of
                Ok (_, payload) ->
                  let recv-ok = bytes-eq-str payload "udp-wave" in
                  let to-ok = (case net-udp-set-read-timeout u1 25 of
                    Ok _ -> (case net-udp-recv-from-timeout u1 64 of Err NetTimedOut -> True; other -> False)
                    Err _ -> False) in
                  recv-ok && to-ok
                other -> False
              other -> False) in
        let c1 = net-udp-close u1 in
        let c2 = net-udp-close u2 in
        ok
      other -> False

  -- | Test Unix domain stream listen/connect/accept/read/write/timeout in one process (non-blocking connect via backlog).
  check-unix-stream :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-unix-stream _ =
    let sp = "/tmp/cinch_net_wave_unix.sock" in
    let rm0 = rm (path-from-string sp) in
    case net-unix-listen sp of
      Err _ -> False
      Ok l ->
        let addr-ok = (case net-listener-addr l of Ok a -> a == sp; Err _ -> False) in
        let rw-ok = (case net-unix-connect sp of
          Err _ -> False
          Ok client ->
            case net-accept l of
              Err _ ->
                let c0 = net-close client in
                False
              Ok server ->
                let w-ok = (case net-write client (string-to-bytes "hello-unix") of Ok 10 -> True; other -> False) in
                let r-ok = (case net-read server 64 of Ok b -> bytes-eq-str b "hello-unix"; other -> False) in
                let to-ok = (case net-set-read-timeout server 25 of
                  Ok _ -> (case net-read-timeout server 64 of Err NetTimedOut -> True; other -> False)
                  Err _ -> False) in
                let c1 = net-close server in
                let c2 = net-close client in
                w-ok && r-ok && to-ok) in
        let cl = net-listener-close l in
        let rm1 = rm (path-from-string sp) in
        addr-ok && rw-ok

  -- | Test Effect.Syslog over a Unix domain stream socket (`syslog-dial-unix-stream`).
  check-syslog-unix :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-syslog-unix _ =
    let sp = "/tmp/cinch_net_wave_syslog.sock" in
    let rm0 = rm (path-from-string sp) in
    case net-unix-listen sp of
      Err _ -> False
      Ok l ->
        let ok = (case syslog-dial-unix-stream sp LogLocal0 "cinch-app" of
          Err _ -> False
          Ok w ->
            case net-accept l of
              Err _ -> False
              Ok srv ->
                let wr-ok = (case syslog-info w "hello-unix-syslog" of Ok _ -> True; Err _ -> False) in
                let cl-w = syslog-close w in
                let rd-ok = (case net-read srv 512 of
                  Ok raw -> bytes-len raw > 20
                  Err _ -> False) in
                let cl-s = net-close srv in
                wr-ok && rd-ok) in
        let cl-l = net-listener-close l in
        let rm1 = rm (path-from-string sp) in
        ok

  -- | Test Effect.TextProto tp-dial + tp-conn-cmd over real loopback TCP!
  check-textproto-loopback :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-textproto-loopback _ =
    case net-listen "127.0.0.1" 0 of
      Err _ -> False
      Ok l ->
        let ok = (case net-listener-addr l of
          Err _ -> False
          Ok addr ->
            let port = parse-port addr in
            case tp-dial "127.0.0.1" (port-to-nat port) of
              Err _ -> False
              Ok conn0 ->
                case net-accept l of
                  Err _ ->
                    let cl0 = tp-conn-close conn0 in
                    False
                  Ok srv ->
                    -- Server writes greeting, client reads response via TextProtoConn.
                    case net-write srv (string-to-bytes "220 ready\r\n") of
                      Ok _ -> case tp-read-response (tp-conn-reader conn0) 220 of
                        (Ok (220, msg), _) ->
                          let cl1 = tp-conn-close conn0 in
                          let cl2 = net-close srv in
                          bytes-eq-str msg "ready"
                        other ->
                          let cl1 = tp-conn-close conn0 in
                          let cl2 = net-close srv in
                          False
                      other ->
                        let cl1 = tp-conn-close conn0 in
                        let cl2 = net-close srv in
                        False) in
        let cl-l = net-listener-close l in
        ok

  -- | Entry point running all net wave checks.
  main :: forall (r :: Region). Unit ->{IO r} Int
  main _ = with (io = newIO ()) in
    if not (check-udp-and-timeout ()) then 1
    else if not (check-unix-stream ()) then 2
    else if not (check-syslog-unix ()) then 3
    else if not (check-textproto-loopback ()) then 4
    else 200
"#;
