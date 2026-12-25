//! Subprocess verification that atomic RC overflow (`<= RC_ATOMIC_OVERFLOW`
//! and `RC_MIN`) traps cleanly with `EXIT_PANIC` (71) instead of wrapping into
//! `RC_FRAME` (`2^34 - 1`) and triggering concurrent `cinch_frame_release` (#353).

use cinchruntime::abi::{cinch_alloc_ctor_16, EXIT_PANIC};
use cinchruntime::block::{self, KIND_CTOR, RC_ATOMIC_OVERFLOW, RC_MIN};
use cinchruntime::rc::{cinch_dup, cinch_dup_mt};

#[test]
fn atomic_rc_overflow_traps_before_wrapping_to_rc_frame() {
    if let Ok(mode) = std::env::var("CINCH_TEST_ATOMIC_RC_OVERFLOW_CHILD") {
        let field = block::shape_field(0, 0) as i64;
        let p = unsafe { cinch_alloc_ctor_16(field) };
        unsafe {
            p.cast::<i64>().write(0);
            p.cast::<i64>().add(1).write(0);
        }
        let w = p as usize as i64;
        let start_rc = match mode.as_str() {
            "threshold_dup" | "threshold_dup_mt" => RC_ATOMIC_OVERFLOW,
            "rc_min_dup" | "rc_min_dup_mt" => RC_MIN,
            other => panic!("unknown child mode: {other}"),
        };
        unsafe {
            let hp = p.sub(block::HEADER_BYTES).cast::<u64>();
            hp.write(block::header(start_rc, KIND_CTOR, field as u32));
            if mode.ends_with("_mt") {
                cinch_dup_mt(w);
            } else {
                cinch_dup(w);
            }
        }
        std::process::exit(0);
    }

    let exe = std::env::current_exe().expect("current test executable");
    for mode in ["threshold_dup", "threshold_dup_mt", "rc_min_dup", "rc_min_dup_mt"] {
        let out = std::process::Command::new(&exe)
            .args([
                "--exact",
                "atomic_rc_overflow_traps_before_wrapping_to_rc_frame",
                "--nocapture",
            ])
            .env("CINCH_TEST_ATOMIC_RC_OVERFLOW_CHILD", mode)
            .output()
            .expect("spawn overflow child");
        assert_eq!(
            out.status.code(),
            Some(EXIT_PANIC),
            "mode {mode} did not trap with EXIT_PANIC (status={:?}, stderr={})",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("atomic reference count overflow"),
            "mode {mode} missing overflow diagnostic: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
