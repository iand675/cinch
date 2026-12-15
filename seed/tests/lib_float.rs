//! Binary64 mathematics against the reference SDK's portable implementations (`tooling/float_vectors.go`):
//! every function's result on special values, threshold neighbourhoods and seeded random inputs over every
//! binade is the identical bit pattern (NaN payloads aside). The branch-free kernels also lower for other
//! targets.
mod common;

use serde_json::Value;

/// One-argument functions, two-argument functions and the split forms, by fixture key and Cinch checker.
const ROWS: &[(&str, &str)] = &[
    ("sqrt", "unary sqrt-f64"), ("floor", "unary floor-f64"), ("ceil", "unary ceil-f64"), ("trunc", "unary trunc-f64"),
    ("round", "unary round-f64"), ("roundeven", "unary round-to-even-f64"), ("cbrt", "unary cbrt-f64"),
    ("exp", "unary exp-f64"), ("exp2", "unary exp2-f64"), ("expm1", "unary expm1-f64"), ("log", "unary log-f64"),
    ("log2", "unary log2-f64"), ("log10", "unary log10-f64"), ("log1p", "unary log1p-f64"), ("logb", "unary logb-f64"),
    ("sin", "unary sin-f64"), ("cos", "unary cos-f64"), ("tan", "unary tan-f64"), ("asin", "unary asin-f64"),
    ("acos", "unary acos-f64"), ("atan", "unary atan-f64"), ("sinh", "unary sinh-f64"), ("cosh", "unary cosh-f64"),
    ("tanh", "unary tanh-f64"), ("asinh", "unary asinh-f64"), ("acosh", "unary acosh-f64"), ("atanh", "unary atanh-f64"),
    ("pow", "binary pow-f64"), ("atan2", "binary atan2-f64"), ("hypot", "binary hypot-f64"), ("mod", "binary mod-f64"),
    ("remainder", "binary remainder-f64"), ("nextafter", "binary nextafter-f64"), ("dim", "binary dim-f64"),
    ("max", "binary max-of-f64"), ("min", "binary min-of-f64"), ("copysign", "binary copysign-f64"),
    ("frexp", "frexp-row"), ("modf", "modf-row"), ("sincos", "sincos-row"), ("ldexp", "ldexp-row"),
    ("ilogb", "ilogb-row"), ("pow10", "pow10-row"),
    ("erf", "unary erf-f64"), ("erfc", "unary erfc-f64"), ("erfinv", "unary erfinv-f64"), ("erfcinv", "unary erfcinv-f64"),
    ("gamma", "unary gamma-f64"), ("j0", "unary j0-f64"), ("j1", "unary j1-f64"), ("y0", "unary y0-f64"), ("y1", "unary y1-f64"),
    ("lgamma", "lgamma-row"), ("jn", "order-row jn-f64"), ("yn", "order-row yn-f64"), ("fma", "fma-row"),
];

/// Every function matches the reference bit for bit.
#[test]
fn float_functions_match_reference() {
    let f: Value = serde_json::from_str(include_str!("fixtures/float-vectors.json")).unwrap();
    let rows = ROWS.iter().map(|(key, check)| format!("{check} {:?}", f[*key].as_str().unwrap())).collect::<Vec<_>>();
    let dir = common::project("float", &[
        ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row; 200 means all passed");
    common::cleanup(&dir);
}

/// The kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn float_kernels_compile_for_arm_wasm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian) in [
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions { target: Some(triple.into()), ..Default::default() })
            .unwrap_or_else(|_| {
                let mut profile = cinch::core::TargetProfile::native();
                profile.triple = triple.into();
                profile.arch = arch.into();
                profile.endian = endian.into();
                profile
            });
        let project = directory.path().join(arch);
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("data/float.cinch"), include_str!("../prelude/data/float.cinch")).unwrap();
        std::fs::write(project.join("Main.cinch"), "import data/float\n-- | Reach the kernels.\nmain: Int\nmain = if flt-f64 (add-f64 (pow-f64 (sin-f64 (exp-f64 2)) (log-f64 3)) (add-f64 (mod-f64 7 (atan2-f64 1 2)) (add-f64 (tanh-f64 (cbrt-f64 5)) (add-f64 (gamma-f64 4) (add-f64 (jn-f64 3 2) (fma-f64 1 2 3)))))) 0 then 1 else 0\n").unwrap();
        let ir_path = project.join("program.ll");
        let source_project = project.clone();
        let ir = std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                common::drive_with_profile(cinch::driver::Mode::EmitIr, cinch::check::StageMode::Refresh, &source_project, "Main.cinch", Some(ir_path.clone()), &profile)
                    .map(|_| std::fs::read_to_string(&ir_path).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(ir.contains("@llvm.copysign.f64"));
        assert!(!ir.contains("@exp(") && !ir.contains("@log("), "no host libm calls");
        let output = std::process::Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
            .args(["-target", triple, "-O2", "-c", "-x", "ir"])
            .arg(project.join("program.ll"))
            .arg("-o")
            .arg(project.join("program.o"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{triple}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn float_declarations_have_canonical_documentation() {
    common::assert_documented("Data.Float", include_str!("../prelude/data/float.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_float", "helpers")
}
