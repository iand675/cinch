//! Runtime integration tests for share-nothing pinned OS worker threads,
//! 4 KiB-aligned DMA `mmap` slabs, and per-thread allocation & atomic-RC
//! telemetry counters (`seed/runtime/src/engine_thread.rs`).

mod common;

use common::source_frontend::{run_source, run_source_objects};

/// Compile a small C fixture to an object file and return its path.
fn c_fixture(name: &str, src: &str) -> String {
    let dir = std::env::temp_dir().join(format!("cinch-engine-rt-{}-{}", name, std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let c_path = dir.join(format!("{name}.c"));
    let o_path = dir.join(format!("{name}.o"));
    std::fs::write(&c_path, src).expect("write fixture");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".to_string());
    let status = std::process::Command::new(&clang)
        .arg("-O2")
        .arg("-c")
        .arg(&c_path)
        .arg("-o")
        .arg(&o_path)
        .status()
        .expect("run clang");
    assert!(status.success(), "{name}: clang failed to compile C fixture");
    o_path.to_string_lossy().into_owned()
}

fn expect_ok(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation/run failed: {e}"),
    }
}

fn expect_ok_objects(name: &str, src: &str, objects: &[&str], expected: i32) {
    match run_source_objects(src, objects) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation/run failed: {e}"),
    }
}

#[test]
fn dma_alloc_alignment_and_free_from_cinch() {
    let src = common::cinch_corpus::source("engine_rt_worker", "dma_alloc_alignment_and_free_from_cinch");
    expect_ok("dma-alloc-alignment", src, 0);
}

#[test]
fn pinned_workers_spawn_join_and_observe_zero_alloc_zero_atomic_rc_in_no_alloc_loop() {
    // Minimal C bridge that exposes Cinch-exported worker entry points as
    // static immortal Cinch closure records (`{ header: (KIND_CLOSURE << 40),
    // code: stub, arity: 1, nfilled: 0 }`) matching `seed/runtime/src/task.rs`.
    let bridge = c_fixture(
        "engine_worker_bridge",
        r#"
#include <stdint.h>

extern int64_t worker_pure_loop(int64_t arg);
extern int64_t worker_local_alloc(int64_t arg);

typedef struct {
    uint64_t header;
    int64_t code;
    int64_t arity;
    int64_t nfilled;
} CinchStaticClosure;

/* KIND_CLOSURE = 2, bits 35..40 (`block_kinds.rs`: RC_BITS = 35); rc = 0 (RC_IMMORTAL). */
#define IMMORTAL_CLOSURE_HEADER ((uint64_t)2ULL << 35)

static int64_t stub_pure_loop(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return worker_pure_loop(argv[0]);
}

static int64_t stub_local_alloc(int64_t self, int64_t argc, int64_t *argv) {
    (void)self;
    (void)argc;
    return worker_local_alloc(argv[0]);
}

static CinchStaticClosure clo_pure_loop;
static CinchStaticClosure clo_local_alloc;

int64_t engine_get_pure_loop_closure(void) {
    clo_pure_loop.header = IMMORTAL_CLOSURE_HEADER;
    clo_pure_loop.code = (int64_t)(uintptr_t)stub_pure_loop;
    clo_pure_loop.arity = 1;
    clo_pure_loop.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_pure_loop.code;
}

int64_t engine_get_local_alloc_closure(void) {
    clo_local_alloc.header = IMMORTAL_CLOSURE_HEADER;
    clo_local_alloc.code = (int64_t)(uintptr_t)stub_local_alloc;
    clo_local_alloc.arity = 1;
    clo_local_alloc.nfilled = 0;
    return (int64_t)(uintptr_t)&clo_local_alloc.code;
}
"#,
    );

    let src = common::cinch_corpus::source("engine_rt_worker", "pinned_workers_spawn_join_and_observe_zero_alloc_zero_atomic_rc_in_no_alloc_loop");
    expect_ok_objects("pinned-workers-and-telemetry", src, &[&bridge], 0);
}
