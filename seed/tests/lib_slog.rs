//! Integration tests for `Text.Log.Slog` and `Effect.Log.Slog` (Go `log/slog` and `log`).
mod common;

#[test]
fn slog_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Log.Slog", include_str!("../prelude/Text/Log/Slog.cinch"));
    common::assert_documented("Effect.Log.Slog", include_str!("../prelude/Effect/Log/Slog.cinch"));
}

#[test]
fn slog_text_json_groups_levels_and_classic_log_work() {
    let dir = common::project(
        "slog",
        &[
            ("Text.Builder.cinch", include_str!("../prelude/Text/Builder.cinch")),
            ("Effect.Stream.cinch", include_str!("../prelude/Effect/Stream.cinch")),
            ("Effect.Log.cinch", include_str!("../prelude/Effect/Log.cinch")),
            ("Text.Log.Slog.cinch", include_str!("../prelude/Text/Log/Slog.cinch")),
            ("Effect.Log.Slog.cinch", include_str!("../prelude/Effect/Log/Slog.cinch")),
            ("Main.cinch", MAIN_SRC),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

const MAIN_SRC: &str = r#"-- | End-to-end checks for Text.Log.Slog and Effect.Log.Slog.
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.Json
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Effect.Log
  import Effect.Log.Slog
  import Effect.Stream
  import Text.Log.Slog

  -- | Extract written UTF-8 text from a buffered `ByteWriter`.
  written-text :: forall r. ByteWriter r -> String
  written-text w = case writer-bytes w of
    Some bs -> (case string-from-bytes bs of Some s -> s; None -> "")
    None -> ""

  -- | Check level arithmetic, string formatting, and parsing.
  check-levels :: Bool
  check-levels =
    slog-level-string slog-level-debug == "DEBUG"
      && slog-level-string slog-level-info == "INFO"
      && slog-level-string slog-level-warn == "WARN"
      && slog-level-string slog-level-error == "ERROR"
      && slog-level-string (slog-level-add slog-level-info 2) == "INFO+2"
      && slog-level-string (slog-level-add slog-level-debug (-1)) == "DEBUG-1"
      && (case slog-level-parse "warn+3" of Some l -> slog-level-int l == 7; None -> False)
      && (case slog-level-parse "debug-2" of Some l -> slog-level-int l == (-6); None -> False)
      && (case slog-level-parse "bogus" of None -> True; Some _ -> False)

  -- | Check RFC 3339 timestamp and duration formatting.
  check-time-duration :: Bool
  check-time-duration =
    slog-format-rfc3339-ns 1700000000123000000 == "2023-11-14T22:13:20.123Z"
      && slog-format-rfc3339-ns 0 == "1970-01-01T00:00:00Z"
      && slog-format-duration-ns 0 == "0s"
      && slog-format-duration-ns 500 == "500ns"
      && slog-format-duration-ns 1500000 == "1.5ms"
      && slog-format-duration-ns 65000000000 == "1m5s"

  -- | Check logfmt TextHandler output including groups, quoting, and ReplaceAttr.
  check-text-handler :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-text-handler _ =
    let opts = slog-options-with-level slog-default-options slog-level-debug in
    let h0 = slog-text-handler (writer-buffer) opts in
    let l0 = slog-with-group (slog-with (slog-new h0) [slog-string "svc" "api"]) "req" in
    case slog-log-at l0 1700000000000000000 slog-level-info "hello world" [slog-int "status" 200, slog-bool "ok" True, slog-string "note" "a=b"] of
      (Ok _, l1) ->
        let out = case slog-handler-writer (slog-logger-handler l1) of Some w -> written-text w; None -> "" in
        out == "time=2023-11-14T22:13:20Z level=INFO msg=\"hello world\" svc=api req.status=200 req.ok=true req.note=\"a=b\"\n"
      other -> False

  -- | Check JSONHandler output with nested groups, level filtering, and escaping.
  check-json-handler :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-json-handler _ =
    let opts = slog-options-with-level slog-default-options slog-level-warn in
    let h0 = slog-json-handler (writer-buffer) opts in
    let l0 = slog-with-group (slog-new h0) "http" in
    case slog-log-at l0 0 slog-level-info "ignored" Nil of
      (Ok _, l1) ->
        case slog-log-at l1 0 slog-level-error "bad \"quote\"\nline" [slog-int "code" 500, slog-bool "retry" False] of
          (Ok _, l2) ->
            let out = case slog-handler-writer (slog-logger-handler l2) of Some w -> written-text w; None -> "" in
            out == "{\"level\":\"ERROR\",\"msg\":\"bad \\\"quote\\\"\\nline\",\"http\":{\"code\":500,\"retry\":false}}\n"
          other -> False
      other -> False

  -- | Check MultiHandler fan-out and Effect.Log bridge.
  check-multi-and-bridge :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-multi-and-bridge _ =
    let h1 = slog-text-handler (writer-buffer) slog-default-options in
    let h2 = slog-json-handler (writer-buffer) slog-default-options in
    let multi = slog-new (slog-multi-handler [h1, h2]) in
    case slog-emit-log-effect multi Info "boot" (fields [("port", num 8080)]) of
      (Ok _, l1) -> slog-enabled l1 slog-level-info && not (slog-enabled l1 slog-level-debug)
      other -> False

  -- | Check classic Go `log.Logger` prefix and flag formatting.
  check-classic-log :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-classic-log _ =
    let l0 = std-logger (writer-buffer) "APP: " (bit-or-u32 (bit-or-u32 log-flag-date log-flag-time) log-flag-microseconds) in
    case std-logger-print-at l0 1700000000123456000 "started" of
      (Ok _, l1) ->
        let l2 = std-logger-set-flags (std-logger-set-prefix l1 "[srv] ") (bit-or-u32 log-flag-date log-flag-msgprefix) in
        case std-logger-print-at l2 1700000000000000000 "ready\n" of
          (Ok _, l3) ->
            written-text (std-logger-writer l3) == "APP: 2023/11/14 22:13:20.123456 started\n2023/11/14 [srv] ready\n"
          other -> False
      other -> False

  -- | Entry point running all checks with explicit IO capability.
  main :: forall (r :: Region). Unit ->{IO r} Int
  main _ = with (io = newIO ()) in
    if not check-levels then 1
    else if not check-time-duration then 2
    else if not (check-text-handler ()) then 3
    else if not (check-json-handler ()) then 4
    else if not (check-multi-and-bridge ()) then 5
    else if not (check-classic-log ()) then 6
    else 200
"#;
