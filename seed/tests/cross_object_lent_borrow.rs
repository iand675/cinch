//! Stage 0 + Stage 3 integration tests for cross-object borrowed-parameter ABI
//! (`lent` / `#tail` workers) and reverse-caller worklist borrow inference
//! (Ullrich & de Moura, IFL 2019; Reinking et al., PLDI 2021).
mod common;

use cinch::driver::Mode;
use std::process::Command;

fn decode_llvm_escapes(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                let b = ((h << 4) | l) as u8;
                if b.is_ascii_graphic() || b == b' ' {
                    out.push(b as char);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn build_and_run_leak_checked(tag: &str, main_src: &str) {
    let dir = common::project(tag, &[("Main.cinch", main_src)]);
    let bin = dir.join("prog");
    common::drive(Mode::Build, &dir, "Main.cinch", Some(bin.clone()))
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let output = Command::new(&bin)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .unwrap_or_else(|e| panic!("{tag}: run failed: {e}"));
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    common::cleanup(&dir);
    assert!(
        output.status.success(),
        "{tag}: exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("live=0") && stderr.contains("leaked=0"),
        "{tag}: leak check did not report live=0 leaked=0:\n{stderr}"
    );
}

#[test]
fn cross_object_lent_calls_and_dynamic_dicts_zero_leaks() {
    let src = common::cinch_corpus::source("cross_object_lent_borrow", "cross_object_lent_calls_and_dynamic_dicts_zero_leaks");
    build_and_run_leak_checked("cross_object_lent_zero_leaks", src);
}

#[test]
fn stage3_emits_external_lent_tail_and_borrow_workers() {
    let src = common::cinch_corpus::source("cross_object_lent_borrow", "stage3_emits_external_lent_tail_and_borrow_workers");
    let dir = common::project("cross_object_lent_ir", &[("Main.cinch", src)]);
    let ir_path = dir.join("out.ll");
    common::drive(Mode::EmitIr, &dir, "Main.cinch", Some(ir_path.clone()))
        .expect("emit-ir succeeds");
    let raw_ir = std::fs::read_to_string(&ir_path).expect("read emitted IR");
    let decoded = decode_llvm_escapes(&raw_ir);

    if common::external_frontend::configured()
        .expect("check frontend")
        .is_some()
    {
        // Stage 3 self-hosted compiler must call library `#tail` lent workers directly.
        assert!(
            decoded.contains("Data.String.string-concat-all#tail"),
            "Stage 3 IR missing Data.String.string-concat-all#tail call"
        );
        assert!(
            decoded.contains("Data.List.list-length@O#tail"),
            "Stage 3 IR missing Data.List.list-length@O#tail call"
        );
        assert!(
            decoded.contains("Data.HashMap.hash-map-lookup-str@O#tail"),
            "Stage 3 IR missing Data.HashMap.hash-map-lookup-str@O#tail call"
        );
        // Local wrappers over borrowed library calls must infer `#b` borrow workers.
        for fn_sig in [
            "cat$2dtwice#b\"",
            "same$2dstr#b\"",
            "len$2dsum#b\"",
            "lookup$2dtwice#b\"",
        ] {
            assert!(
                raw_ir.contains(fn_sig),
                "Stage 3 IR missing borrowed worker {fn_sig}"
            );
        }
    }

    // Also verify build + leak-checked execution on both Stage 0 and Stage 3.
    let bin = dir.join("prog");
    common::drive(Mode::Build, &dir, "Main.cinch", Some(bin.clone())).expect("build succeeds");
    let output = Command::new(&bin)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run succeeds");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    common::cleanup(&dir);
    assert!(output.status.success(), "program failed:\n{stderr}");
    assert!(
        stderr.contains("live=0") && stderr.contains("leaked=0"),
        "leak check did not report live=0 leaked=0:\n{stderr}"
    );
}
