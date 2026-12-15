//! Data.Complex consumer semantics: the field operations over `F64`.
//!
//! The real `seed/prelude/data/complex.cinch` source sits beside a
//! `Main` module in a temp project, compiled and run through the same
//! driver the CLI uses. Every check is a consumer-visible identity or
//! boundary case: a top-level `c*` value returns 0 or its bit, and `main`
//! sums them, so a nonzero exit code is a bitmask naming the failed check
//! (bit 2^(k-1) is `c<k>`):
//!   bit 1    the imaginary unit squares to -1, and `from-real` crosses in
//!   bit 2    the Ruby sample product (1+2i)(3+4i) == -5+10i, through the
//!            `Mul`/`Sub`/`Neg` operator instances
//!   bit 4    distributivity of `mul` over `add`
//!   bit 8    the Pythagorean magnitude |3+4i| == 5 within tolerance
//!   bit 16   conjugate involution
//!   bit 32   `div` inverts `mul` within tolerance
//!   bit 64   the `a+bi` string form, including the negative imaginary case
//!   bit 128  the `arg` approximation (the axis cases and pi/4)
//!
//! `Data.Complex` is not embedded in the prelude, so the test writes its
//! source beside the entry file and imports it explicitly (the facade
//! integration is the lead's step).

mod common;

use cinch::driver::Mode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const COMPLEX: &str = include_str!("../prelude/data/complex.cinch");
const FLOAT: &str = include_str!("../prelude/data/float.cinch");

fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_complex_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    std::fs::write(dir.join("data/float.cinch"), FLOAT).expect("write Float");
    std::fs::write(dir.join("Complex.cinch"), COMPLEX).expect("write Complex");
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main");
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

fn expect_ok(name: &str, main_src: &str) {
    let code = run_main(name, main_src);
    assert_eq!(code, 0, "{name}: check bitmask {code}");
}

/// The `Main` module: shared helpers (an F64 tolerance, pointwise
/// closeness for reals and for complex numbers) then the program body.
fn main_module(body: &str) -> String {
    let mut src = String::from(
        common::cinch_corpus::source("lib_complex", "main_module"),
    );
    src.push_str(body);
    src.push('\n');
    src
}

/// The field identities and the boundary cases, one device of the module.
#[test]
fn complex_field_identities_and_boundaries() {
    expect_ok(
        "complex",
        &main_module(
            common::cinch_corpus::source("lib_complex", "complex_field_identities_and_boundaries"),
        ),
    );
}
