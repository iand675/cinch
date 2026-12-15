//! Text templates against the reference SDK (`tooling/template_vectors.go`): fields, maps,
//! lists, range (with break and continue, maps in key order and integers), if/else-if, with/
//! else-with, variables and scoping, trim markers, comments, define, block and template calls,
//! constants, every builtin, printf verbs, flags, widths and exactly rounded floats, escaping,
//! user functions, custom delimiters and missing-key modes. Outputs are compared byte for byte;
//! failures by whether parsing or execution fails.
mod common;

use serde_json::Value;

/// Hex of a string's bytes.
fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("template", &[
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
        ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
        ("text/builder.cinch", include_str!("../prelude/text/builder.cinch")),
        ("text/json.cinch", include_str!("../prelude/text/json.cinch")),
        ("text/lex.cinch", include_str!("../prelude/text/lex.cinch")),
        ("text/parse.cinch", include_str!("../prelude/text/parse.cinch")),
        ("text/scan.cinch", include_str!("../prelude/text/scan.cinch")),
        ("text/template.cinch", include_str!("../prelude/text/template.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// Every reference template renders the same bytes or fails at the same stage.
#[test]
fn templates_match_reference_outputs() {
    let cases: Value = serde_json::from_str(include_str!("fixtures/template-vectors.json")).unwrap();
    let rows = cases.as_array().unwrap().iter().map(|c| {
        let f = |k: &str| format!("(t \"{}\")", hex(c[k].as_str().unwrap()));
        format!("case-row {} {} {} {} {} {} {}", f("text"), f("data"), f("left"), f("right"), f("missingkey"), f("output"), f("error"))
    }).collect::<Vec<_>>();
    for batch in rows.chunks(30) {
        run_batch(batch);
    }
}

/// Template sets: named execution, redefinition, lookups and formatting helpers.
#[test]
fn template_sets_and_helpers_behave() {
    run_batch(&["sets ()".to_string()]);
}

/// The delimiter search and escaping kernels lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn template_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
        for (name, text) in [
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
            ("Data.Unicode.Kernel", include_str!("../prelude/data/unicode/kernel.cinch")),
            ("Data.Unicode.Tables", include_str!("../prelude/data/unicode/tables.cinch")),
            ("Text.Builder", include_str!("../prelude/text/builder.cinch")),
            ("Text.Json", include_str!("../prelude/text/json.cinch")),
            ("Text.Lex", include_str!("../prelude/text/lex.cinch")),
            ("Text.Parse", include_str!("../prelude/text/parse.cinch")),
            ("Text.Scan", include_str!("../prelude/text/scan.cinch")),
            ("Text.Template", include_str!("../prelude/text/template.cinch")),
            ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import text/template\n-- | Reach the kernels.\nmain: Int\nmain = case template-parse (template-new \"t\") \"a long run of text before the action {{html .}}\" of\n  Ok t -> (case template-execute t (TvString \"<b>\") of Ok out -> 0; Err e -> 1)\n  Err e -> 2\n").unwrap();
        let ir_path = project.join("program.ll");
        let entry = project.join("Main.cinch");
        let ir = std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(cinch::driver::Mode::EmitIr, cinch::check::StageMode::Refresh, &entry, Some(&ir_path), &profile, &cinch::driver::DriverOptions::default())
                    .map(|_| std::fs::read_to_string(&ir_path).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(ir.contains("<16 x i8>") && ir.contains("bitcast <16 x i1>"));
        if endian == "big" {
            assert!(ir.contains("call i128 @llvm.bswap.i128"));
        }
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
fn template_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Template", include_str!("../prelude/text/template.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_template", "helpers")
}
