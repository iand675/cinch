#[path = "common/mod.rs"]
mod common;

use cinch::core::TargetProfile;
use cinch::driver::{Mode, StageMode};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const HTML_SYNTAX_JSON: &str = include_str!("../../packages/web/syntax/html.syntax.json");
const LIVE_SYNTAX_JSON: &str = include_str!("../../packages/web/syntax/live.syntax.json");

const WEB_TYPES_SRC: &str = include_str!("../../packages/web/src/Web/Types.cinch");
const WEB_CODEC_SRC: &str = include_str!("../../packages/web/src/Web/Codec.cinch");
const WEB_HTML_SRC: &str = include_str!("../../packages/web/src/Web/Html.cinch");
const WEB_LIVE_TEMPLATE_SRC: &str =
    include_str!("../../packages/web/src/Web/Live/Template.cinch");
const WEB_DIRECTIVE_SRC: &str = include_str!("../../packages/web/src/Web/Directive.cinch");
const WEB_API_SRC: &str = include_str!("../../packages/web/src/Web/Api.cinch");
const WEB_RESOURCE_KERNEL_SRC: &str =
    include_str!("../../packages/web/src/Web/Resource/Kernel.cinch");
const WEB_RESOURCE_MACHINE_SRC: &str =
    include_str!("../../packages/web/src/Web/Resource/Machine.cinch");
const WEB_CHANNEL_KERNEL_SRC: &str =
    include_str!("../../packages/web/src/Web/Channel/Kernel.cinch");
const WEB_CHANNEL_PUBSUB_SRC: &str =
    include_str!("../../packages/web/src/Web/Channel/PubSub.cinch");
const WEB_CHANNEL_PRESENCE_SRC: &str =
    include_str!("../../packages/web/src/Web/Channel/Presence.cinch");
const WEB_CHANNEL_RUNTIME_SRC: &str =
    include_str!("../../packages/web/src/Web/Channel/Runtime.cinch");
const WEB_LIVE_VIEW_SRC: &str = include_str!("../../packages/web/src/Web/Live/View.cinch");
const WEB_SERVER_SRC: &str = include_str!("../../packages/web/src/Web/Server.cinch");
const WEB_SCALE_SRC: &str = include_str!("../../packages/web/src/Web/Scale.cinch");
const WEB_SIM_SRC: &str = include_str!("../../packages/web/src/Web/Sim.cinch");
const WEB_FACADE_SRC: &str = include_str!("../../packages/web/src/Web.cinch");

const TEST_WEB_SRC: &str = include_str!("../../packages/web/tests/TestWeb.cinch");
const TODO_LIVE_SRC: &str = include_str!("../../packages/web/examples/TodoLive.cinch");
const SCALE_2M_SRC: &str = include_str!("../../packages/web/examples/Scale2M.cinch");

static NEXT_DIR_ID: AtomicU64 = AtomicU64::new(0);

fn fresh_web_project(prefix: &str, main_src: &str) -> (PathBuf, PathBuf) {
    let seq = NEXT_DIR_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch_web_{prefix}_{}_{}",
        std::process::id(),
        seq
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let files: &[(&str, &str)] = &[
        ("syntax/html.syntax.json", HTML_SYNTAX_JSON),
        ("syntax/live.syntax.json", LIVE_SYNTAX_JSON),
        ("app/Web.Types.cinch", WEB_TYPES_SRC),
        ("app/Web.Codec.cinch", WEB_CODEC_SRC),
        ("app/Web.Html.cinch", WEB_HTML_SRC),
        ("app/Web.Live.Template.cinch", WEB_LIVE_TEMPLATE_SRC),
        ("app/Web.Directive.cinch", WEB_DIRECTIVE_SRC),
        ("app/Web.Api.cinch", WEB_API_SRC),
        ("app/Web.Resource.Kernel.cinch", WEB_RESOURCE_KERNEL_SRC),
        ("app/Web.Resource.Machine.cinch", WEB_RESOURCE_MACHINE_SRC),
        ("app/Web.Channel.Kernel.cinch", WEB_CHANNEL_KERNEL_SRC),
        ("app/Web.Channel.PubSub.cinch", WEB_CHANNEL_PUBSUB_SRC),
        ("app/Web.Channel.Presence.cinch", WEB_CHANNEL_PRESENCE_SRC),
        ("app/Web.Channel.Runtime.cinch", WEB_CHANNEL_RUNTIME_SRC),
        ("app/Web.Live.View.cinch", WEB_LIVE_VIEW_SRC),
        ("app/Web.Server.cinch", WEB_SERVER_SRC),
        ("app/Web.Scale.cinch", WEB_SCALE_SRC),
        ("app/Web.Sim.cinch", WEB_SIM_SRC),
        ("app/Web.cinch", WEB_FACADE_SRC),
        ("app/Main.cinch", main_src),
    ];

    for (rel, content) in files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .unwrap_or_else(|e| panic!("failed to create {}: {e}", parent.display()));
        }
        std::fs::write(&path, content)
            .unwrap_or_else(|e| panic!("failed to write {}: {e}", path.display()));
    }

    let entry = dir.join("app").join("Main.cinch");
    (dir, entry)
}

fn build_and_run_leaks_clean(prefix: &str, main_src: &str) {
    let (dir, _entry) = fresh_web_project(prefix, main_src);
    let exe = dir.join("build").join("main");
    if let Some(parent) = exe.parent() {
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|e| panic!("failed to create {}: {e}", parent.display()));
    }

    let build_res = common::drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "app/Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
    );
    assert_eq!(
        build_res.map_err(|e| e.to_string()),
        Ok(0),
        "failed to build web project `{prefix}`"
    );

    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .unwrap_or_else(|e| panic!("failed to execute {}: {e}", exe.display()));

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "`{prefix}` exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "`{prefix}` leaked blocks (expected `leaked=0` in stderr):\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );

    common::cleanup(&dir);
}

#[test]
fn web_test_suite_passes_leak_free() {
    build_and_run_leaks_clean("test_web", TEST_WEB_SRC);
}

#[test]
fn web_todo_live_example_runs_leak_free() {
    build_and_run_leaks_clean("todo_live", TODO_LIVE_SRC);
}

#[test]
fn web_scale_2m_example_runs_leak_free() {
    build_and_run_leaks_clean("scale_2m", SCALE_2M_SRC);
}

#[test]
fn web_facade_and_ws_echo_roundtrip_runs_leak_free() {
    let facade_smoke_src = r#"module Main where

  import Algebra.Semigroup
  import Data.Bool
  import Data.Bytes
  import Data.Json
  import Data.List
  import Data.Machine
  import Data.Option
  import Data.Result
  import Data.String
  import Engine.Types
  import Net.Http.Types as Http
  import Relation.Eq
  import Text.Scan hiding (string-join)
  import Web
  import Web.Html as Html
  import Web.Live.Template as Live

  import syntax "../syntax/html.syntax.json" as html
  import syntax "../syntax/live.syntax.json" as live

  has-substr :: String -> String -> Bool
  has-substr needle haystack = string-contains needle haystack

  bytes-to-str :: Bytes -> String
  bytes-to-str bs = case string-from-bytes bs of
    Some s -> s
    None -> ""

  main :: Unit ->{IO, MVar} Int
  main _ =
    let secret = string-to-bytes "facade-secret" in
    let page = Html.render-html (html!{<p class="hi">#{"hello <facade>"}</p>}) in
    let html-ok = has-substr "&lt;facade&gt;" page in
    let live-s = Live.render-live-html-string (live!{<div phx-click="ping">#{"ok"}</div>}) in
    let live-ok = has-substr "phx-click=\"ping\"" live-s in
    let ping-route =
          dir-provide (dir-get <&> dir-path-exact "/ping")
            (\_ -> dir-complete-text 200 "pong") in
    let app = web-app-with-route ping-route web-app-empty in
    let srv = sim-server-new app secret in
    let http-ok =
          has-substr "pong"
            (bytes-to-str
              (sim-http1-exchange srv
                (string-to-bytes "GET /ping HTTP/1.1\r\nHost: localhost\r\n\r\n"))) in
    let ws-ctx =
          mk-request-ctx Http.MethodGet "/socket" ""
            [ MkHeaderPair "Upgrade" "websocket"
            , MkHeaderPair "Connection" "Upgrade"
            , MkHeaderPair "Sec-WebSocket-Key" "dGhlIHNhbXBsZSBub25jZQ=="
            ]
            (bytes-new 0) in
    let ws-ok = (
          case web-server-ws-upgrade-response ws-ctx of
            None -> False
            Some r ->
              resp-status r == 101
                && (case lookup-header "sec-websocket-accept" (resp-headers r) of
                      Some accept -> accept == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
                      None -> False)
        ) in
    let echo-ok = (
          case pubsub-new-standalone 0 16 8 32 of
            None -> False
            Some ps ->
              case channel-shard-new ps 16 2 4 of
                None ->
                  let _dp = pubsub-destroy ps in
                  False
                Some shard ->
                  let h = channel-shard-open shard 1 1 0 in
                  let jf = PhoenixFrame
                        { pf-join-ref = Some "1"
                        , pf-ref = Some "1"
                        , pf-topic = "room:echo"
                        , pf-event = "phx_join"
                        , pf-payload = JObjEnd
                        } in
                  let pf = PhoenixFrame
                        { pf-join-ref = Some "1"
                        , pf-ref = Some "2"
                        , pf-topic = "room:echo"
                        , pf-event = "echo"
                        , pf-payload = JObj "msg" (JStr "ping") JObjEnd
                        } in
                  let _rj = channel-shard-dispatch-frame shard h jf in
                  let rp = channel-shard-dispatch-frame shard h pf in
                  let frame-rt = (
                        case phoenix-decode-frame (phoenix-encode-frame pf) of
                          Ok dec -> dec.pf-event == "echo" && rp.pf-event == "phx_reply"
                          Err _ -> False
                      ) in
                  let _c = channel-shard-close shard h in
                  let _ds = channel-shard-destroy shard in
                  let _dp = pubsub-destroy ps in
                  frame-rt
        ) in
    let plan = scale-compute-plan scale-config-default2m in
    let scale-ok = eq-u32 plan.sp-shards 16 && plan.sp-fits-budget in
    if html-ok && live-ok && http-ok && ws-ok && echo-ok && scale-ok then 0 else 1
"#;
    build_and_run_leaks_clean("web_facade_smoke", facade_smoke_src);
}
