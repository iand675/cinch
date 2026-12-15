//! XML decoding and encoding against the reference SDK (`tooling/xml_vectors.go`): documents
//! decode to the reference tokens (namespace-translated, and raw) up to the reference error
//! message and line; token sequences encode to the reference bytes with and without indentation,
//! including generated attribute prefixes, or fail with the reference error; escaping matches.
//! Element trees are built, queried and rendered back.
mod common;

use serde_json::Value;

/// Hex of a string's UTF-8 bytes.
fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// A Cinch string built from hex.
fn text(s: &str) -> String {
    format!("(t \"{}\")", hex(s))
}

/// A Cinch token description.
fn token(t: &Value) -> String {
    let attrs = t["attrs"].as_array().unwrap().iter().map(|a| {
        let a = a.as_array().unwrap();
        format!("({}, {}, {})", text(a[0].as_str().unwrap()), text(a[1].as_str().unwrap()), text(a[2].as_str().unwrap()))
    }).collect::<Vec<_>>();
    format!("(Tk {:?} {} {} [{}] (b \"{}\") {})", t["kind"].as_str().unwrap(), text(t["space"].as_str().unwrap()), text(t["local"].as_str().unwrap()), attrs.join(", "), t["data"].as_str().unwrap(), text(t["target"].as_str().unwrap()))
}

/// A Cinch token list.
fn tokens(v: &Value) -> String {
    format!("[{}]", v.as_array().unwrap().iter().map(token).collect::<Vec<_>>().join(", "))
}

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("xml", &[
        ("text/xml.cinch", include_str!("../prelude/text/xml.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// The fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/xml-vectors.json")).unwrap()
}

/// Documents decode to the reference tokens and errors.
#[test]
fn xml_decodes_reference_tokens_and_errors() {
    let f = fixture();
    let rows = f["decode"].as_array().unwrap().iter().map(|r| format!("dec {} (b \"{}\") {} {}", if r["raw"].as_bool().unwrap() { "True" } else { "False" }, r["input"].as_str().unwrap(), tokens(&r["tokens"]), text(r["error"].as_str().unwrap()))).collect::<Vec<_>>();
    for batch in rows.chunks(35) {
        run_batch(batch);
    }
}

/// Token sequences encode to the reference bytes or errors; escaping matches; trees round-trip.
#[test]
fn xml_encodes_reference_bytes_escapes_and_builds_trees() {
    let f = fixture();
    let mut rows = f["encode"].as_array().unwrap().iter().map(|r| format!("enc {} {} {} (b \"{}\") {}", tokens(&r["tokens"]), text(r["prefix"].as_str().unwrap()), text(r["indent"].as_str().unwrap()), r["output"].as_str().unwrap(), text(r["error"].as_str().unwrap()))).collect::<Vec<_>>();
    rows.extend(f["escape"].as_array().unwrap().iter().map(|r| format!("esc (b {:?}) (b {:?})", r[0].as_str().unwrap(), r[1].as_str().unwrap())));
    rows.push("trees ()".to_string());
    for batch in rows.chunks(30) {
        run_batch(batch);
    }
}

fn wireform_xml_project(entry: &str) -> std::path::PathBuf {
    let dir = common::project("wireform-xml", &[("Main.cinch", entry)]);
    let prelude = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    for module in [
        "Data.Bytes.Build", "Data.Bytes.Utf8", "Text.Scan",
        "Text.Xml", "Text.Xml.Value",
        "Text.Xml.Path", "Text.Xml.FastDOM", "Text.Xml.DSL", "Text.Xml.XSLT", "Text.Xml.Schema",
        "Text.Xml.Codec", "Text.Xml.CodeGen", "Text.Xml.Derive", "Text.Xml.Literal", "Text.Xml.Stream",
    ] {
        std::fs::copy(
            prelude.join(format!("{}.cinch", module.replace('.', "/"))),
            dir.join(format!("{module}.cinch")),
        ).unwrap();
    }
    dir
}

/// Exercise the native parser, cursor, and transformation.
#[test]
fn xml_wireform_value_and_streams() {
    let dir = wireform_xml_project(include_str!("fixtures/xml-wireform.cinch"));
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Verify backpressure with one queue slot and propagation of producer errors.
#[test]
fn xml_wireform_concurrent_stream() {
    let dir = wireform_xml_project(include_str!("fixtures/xml-concurrent.cinch"));
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Compile the declarations emitted for a schema, then execute the generated codecs.
#[test]
fn xml_wireform_codegen_compiles_and_round_trips() {
    let dir = wireform_xml_project(include_str!("fixtures/xml-xsd-generate.cinch"));
    let generator = common::build_executable(&dir, "Main.cinch", "generate-xsd").unwrap();
    let output = std::process::Command::new(generator).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    std::fs::write(dir.join("Generated.Xsd.cinch"), output.stdout).unwrap();
    std::fs::write(dir.join("Main.cinch"), include_str!("fixtures/xml-literal-generate.cinch")).unwrap();
    let generator = common::build_executable(&dir, "Main.cinch", "generate-literal").unwrap();
    let output = std::process::Command::new(generator).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    std::fs::write(dir.join("Generated.XmlLiteral.cinch"), output.stdout).unwrap();
    std::fs::write(dir.join("Main.cinch"), include_str!("fixtures/xml-xsd-consumer.cinch")).unwrap();
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// The span scanners lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn xml_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Text.Xml", include_str!("../prelude/text/xml.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import text/xml\n-- | Reach the kernels.\nmain: Int\nmain = case xml-tokens (xml-escape-text (bytes-new 20)) of\n  Ok ts -> 0\n  Err e -> 1\n").unwrap();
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
fn xml_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Xml", include_str!("../prelude/text/xml.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_xml", "helpers")
}
