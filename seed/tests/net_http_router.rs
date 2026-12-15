//! Integration tests for `Net.Http.Router`: startup-frozen flat-array compressed
//! radix trie HTTP router with static segments, `:param` captures, `*wildcard`
//! catch-alls, per-method trees (0..8), `405 Method Not Allowed` (`Allow` bitmask),
//! query-string stripping, and `#[no-alloc]` zero-allocation hot-path matching.
//!
//! Routed through `common::project` / `common::drive_with_profile` /
//! `common::check_interfaces` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{Mode, Package};
use std::process::Command;
use std::time::Instant;

const PRIM_ATOMIC: &str = include_str!("../prelude/prim/atomic.cinch");
const ENGINE_TYPES: &str = include_str!("../prelude/engine/types.cinch");
const NET_HTTP_ROUTER: &str = include_str!("../prelude/net/http/router.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/package.toml");

fn project_with_router(tag: &str, main_src: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("prim/atomic.cinch", PRIM_ATOMIC),
            ("engine/types.cinch", ENGINE_TYPES),
            ("net/http/router.cinch", NET_HTTP_ROUTER),
            ("Main.cinch", main_src),
        ],
    )
}

fn run_leak_checked(tag: &str, src: &str, expected: i32) -> (String, std::time::Duration) {
    let dir = project_with_router(tag, src);
    let exe = common::build_executable(&dir, "Main.cinch", "net-http-router-test")
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let started = Instant::now();
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "128M")
        .output()
        .expect("run built binary");
    let elapsed = started.elapsed();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{tag}: expected exit {expected}, got {:?};\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report; stderr:\n{stderr}"
    );
    common::cleanup(&dir);
    (stdout, elapsed)
}

#[test]
fn net_http_router_registered_in_stdlib_package_manifest() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/package.toml");
    let entry = pkg
        .modules
        .iter()
        .find(|m| m.name == "Net.Http.Router")
        .expect("Net.Http.Router listed in seed/prelude/package.toml modules");
    assert_eq!(entry.path, "Net/Http/Router.cinch");
}

#[test]
fn net_http_router_abi_layouts_and_no_alloc_check() {
    let src = common::cinch_corpus::source("net_http_router", "net_http_router_abi_layouts_and_no_alloc_check");

    let dir = project_with_router("net-http-router-abi", src);

    // 1. Check via `common::drive_with_profile` (routes through active stage frontend).
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Net.Http.Router type & #[no-alloc] check must succeed");

    // 2. Verify `.cinchif` POD ABI layouts for ParamSpan (8B) and RouteMatch (8B).
    let ifaces = common::check_interfaces(&dir, "Main.cinch").expect("check_interfaces");
    let rmod = ifaces
        .iter()
        .find(|i| i.module == "Net.Http.Router")
        .expect("Net.Http.Router interface emitted");

    let layout_of = |name: &str| {
        rmod.layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in Net.Http.Router"))
    };

    let param_l = layout_of("ParamSpan");
    assert_eq!(param_l.size, 8, "ParamSpan layout: {param_l:?}");
    assert_eq!(param_l.align, 4, "ParamSpan align: {param_l:?}");
    assert_eq!(param_l.fields.len(), 2);
    assert_eq!(param_l.fields[0].offset, 0);
    assert_eq!(param_l.fields[1].offset, 4);

    let match_l = layout_of("RouteMatch");
    assert_eq!(match_l.size, 8, "RouteMatch layout: {match_l:?}");
    assert_eq!(match_l.align, 4, "RouteMatch align: {match_l:?}");
    assert_eq!(match_l.fields.len(), 4);
    assert_eq!(match_l.fields[0].offset, 0);
    assert_eq!(match_l.fields[1].offset, 1);
    assert_eq!(match_l.fields[2].offset, 2);
    assert_eq!(match_l.fields[3].offset, 4);

    // 3. Verify LLVM IR register-passing for 8B POD ParamSpan & RouteMatch (`i64`).
    let ir_path = dir.join("program.ll");
    common::drive_with_profile(
        Mode::EmitIr,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(ir_path.clone()),
        &TargetProfile::native(),
    )
    .expect("emit IR");
    let ir = std::fs::read_to_string(&ir_path).expect("read IR");
    let def_match = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("Main.id-match"))
        .expect("Main.id-match in IR");
    assert!(
        def_match.contains("i64"),
        "RouteMatch should pass/return in a single i64 register: {def_match}"
    );

    common::cleanup(&dir);
}

#[test]
fn net_http_router_120_route_github_k8s_suite_and_validation() {
    let src = common::cinch_corpus::source("net_http_router", "net_http_router_120_route_github_k8s_suite_and_validation");

    run_leak_checked("net-http-router-120-suite", src, 0);
}

#[test]
fn net_http_router_200k_hot_loop_zero_alloc_zero_atomic_rc() {
    let src = common::cinch_corpus::source("net_http_router", "net_http_router_200k_hot_loop_zero_alloc_zero_atomic_rc");

    let (_stdout, elapsed) = run_leak_checked("net-http-router-200k-bench", src, 0);
    let secs = elapsed.as_secs_f64();
    let lookups_per_sec = 200_000.0 / secs.max(1e-9);
    let ns_per_lookup = (secs * 1e9) / 200_000.0;
    eprintln!(
        "Net.Http.Router 200,000 mixed lookups (incl. process+setup): {:.2} ms ({:.2}M/s, {:.1} ns/lookup), allocs=0, atomic_rcs=0, leaked=0",
        secs * 1000.0,
        lookups_per_sec / 1e6,
        ns_per_lookup
    );
}

#[test]
fn net_http_router_static_hash_edge_lengths_collisions_and_backtracking() {
    let src = common::cinch_corpus::source("net_http_router", "net_http_router_static_hash_edge_lengths_collisions_and_backtracking");

    run_leak_checked("net-http-router-edge-suite", src, 0);
}
