//! Mail addresses, address formatting, message header blocks and dates against reference
//! vectors from `tooling/mail_vectors.go`: RFC 5322 address lists and single addresses with
//! groups, comments, quoted strings, domain literals, UTF-8 and encoded words; quoting and
//! encoded-word formatting; lenient header blocks; and dates with numeric and named zones.
//! Errors are compared by kind. The atext and qtext scanners also lower for other targets.
mod common;

use serde_json::Value;

/// Hex of a string's UTF-8 bytes.
fn hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// A Cinch string literal built from hex, so no escaping is involved.
fn text(v: &Value) -> String {
    format!("(t \"{}\")", hex(v.as_str().unwrap()))
}

/// An expected address list.
fn list(v: &Value) -> String {
    let items = v.as_array().unwrap().iter().map(|a| format!("({}, {})", text(&a["name"]), text(&a["address"]))).collect::<Vec<_>>();
    format!("[{}]", items.join(", "))
}

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("mail", &[
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/utf8.cinch", include_str!("../prelude/data/bytes/utf8.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("data/ip-addr.cinch", include_str!("../prelude/data/ip-addr.cinch")),
        ("data/time/date.cinch", include_str!("../prelude/data/time/date.cinch")),
        ("data/time/date-time.cinch", include_str!("../prelude/data/time/date-time.cinch")),
        ("data/time/duration.cinch", include_str!("../prelude/data/time/duration.cinch")),
        ("data/time/monotonic.cinch", include_str!("../prelude/data/time/monotonic.cinch")),
        ("data/time/offset.cinch", include_str!("../prelude/data/time/offset.cinch")),
        ("data/time/time-of-day.cinch", include_str!("../prelude/data/time/time-of-day.cinch")),
        ("data/time/timestamp.cinch", include_str!("../prelude/data/time/timestamp.cinch")),
        ("data/time/weekday.cinch", include_str!("../prelude/data/time/weekday.cinch")),
        ("data/time/zone.cinch", include_str!("../prelude/data/time/zone.cinch")),
        ("data/time/zone/posix.cinch", include_str!("../prelude/data/time/zone/posix.cinch")),
        ("data/time/zone/types.cinch", include_str!("../prelude/data/time/zone/types.cinch")),
        ("data/time/zoned.cinch", include_str!("../prelude/data/time/zoned.cinch")),
        ("data/unicode/kernel.cinch", include_str!("../prelude/data/unicode/kernel.cinch")),
        ("data/unicode/tables.cinch", include_str!("../prelude/data/unicode/tables.cinch")),
        ("effect/time.cinch", include_str!("../prelude/effect/time.cinch")),
        ("text/base64/encoding.cinch", include_str!("../prelude/text/base64/encoding.cinch")),
        ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("text/mail.cinch", include_str!("../prelude/text/mail.cinch")),
        ("text/mime.cinch", include_str!("../prelude/text/mime.cinch")),
        ("text/text-proto.cinch", include_str!("../prelude/text/text-proto.cinch")),
        ("text/time/rfc2822.cinch", include_str!("../prelude/text/time/rfc2822.cinch")),
        ("text/time/scan.cinch", include_str!("../prelude/text/time/scan.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main: Int\n  main = first [{}] 0\n", rows.join(",\n    "), HELPERS = helpers_src())),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// The fixture.
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/mail-vectors.json")).unwrap()
}

/// Address lists parse to the reference addresses or fail with the reference kind.
#[test]
fn mail_address_lists_match_reference() {
    let f = fixture();
    let rows = f["lists"].as_array().unwrap().iter().map(|c| format!("many (b \"{}\") {:?} {}", c["hex"].as_str().unwrap(), c["error"].as_str().unwrap(), list(&c["list"]))).collect::<Vec<_>>();
    for batch in rows.chunks(45) {
        run_batch(batch);
    }
}

/// Single addresses, formatting, header blocks and dates match the reference.
#[test]
fn mail_single_addresses_formatting_messages_and_dates_match_reference() {
    let f = fixture();
    let mut rows = f["singles"].as_array().unwrap().iter().map(|c| format!("one (b \"{}\") {:?} {}", c["hex"].as_str().unwrap(), c["error"].as_str().unwrap(), list(&c["list"]))).collect::<Vec<_>>();
    rows.extend(f["formats"].as_array().unwrap().iter().map(|c| format!("shows {} {} {}", text(&c["name"]), text(&c["address"]), text(&c["text"]))));
    rows.extend(f["messages"].as_array().unwrap().iter().map(|c| {
        let fields = c["fields"].as_array().unwrap().iter().map(|kv| {
            let kv = kv.as_array().unwrap();
            format!("({}, [{}])", text(&kv[0]), kv[1..].iter().map(text).collect::<Vec<_>>().join(", "))
        }).collect::<Vec<_>>();
        format!("reads (b \"{}\") {:?} [{}] {}", hex(c["input"].as_str().unwrap()), c["error"].as_str().unwrap(), fields.join(", "), text(&c["body"]))
    }));
    rows.extend(f["dates"].as_array().unwrap().iter().map(|c| format!("dated {} {:?} ({}) ({})", text(&c["input"]), c["error"].as_str().unwrap(), c["unix"], c["offset"])));
    rows.push("named-zones ()".to_string());
    rows.push("accessors ()".to_string());
    run_batch(&rows);
}

/// The atext and qtext scanners lower for 64-bit ARM, WebAssembly and a big-endian target.
#[test]
fn mail_kernels_compile_for_arm_wasm_and_big_endian_targets() {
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
            ("Data.Bytes.Utf8", include_str!("../prelude/data/bytes/utf8.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
            ("Data.IpAddr", include_str!("../prelude/data/ip-addr.cinch")),
            ("Data.Time.Date", include_str!("../prelude/data/time/date.cinch")),
            ("Data.Time.DateTime", include_str!("../prelude/data/time/date-time.cinch")),
            ("Data.Time.Duration", include_str!("../prelude/data/time/duration.cinch")),
            ("Data.Time.Monotonic", include_str!("../prelude/data/time/monotonic.cinch")),
            ("Data.Time.Offset", include_str!("../prelude/data/time/offset.cinch")),
            ("Data.Time.TimeOfDay", include_str!("../prelude/data/time/time-of-day.cinch")),
            ("Data.Time.Timestamp", include_str!("../prelude/data/time/timestamp.cinch")),
            ("Data.Time.Weekday", include_str!("../prelude/data/time/weekday.cinch")),
            ("Data.Time.Zone", include_str!("../prelude/data/time/zone.cinch")),
            ("Data.Time.Zone.Posix", include_str!("../prelude/data/time/zone/posix.cinch")),
            ("Data.Time.Zone.Types", include_str!("../prelude/data/time/zone/types.cinch")),
            ("Data.Time.Zoned", include_str!("../prelude/data/time/zoned.cinch")),
            ("Data.Unicode.Kernel", include_str!("../prelude/data/unicode/kernel.cinch")),
            ("Data.Unicode.Tables", include_str!("../prelude/data/unicode/tables.cinch")),
            ("Effect.Time", include_str!("../prelude/effect/time.cinch")),
            ("Text.Base64.Encoding", include_str!("../prelude/text/base64/encoding.cinch")),
            ("Text.Binary", include_str!("../prelude/text/binary.cinch")),
            ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
            ("Text.Mail", include_str!("../prelude/text/mail.cinch")),
            ("Text.Mime", include_str!("../prelude/text/mime.cinch")),
            ("Text.TextProto", include_str!("../prelude/text/text-proto.cinch")),
            ("Text.Time.Rfc2822", include_str!("../prelude/text/time/rfc2822.cinch")),
            ("Text.Time.Scan", include_str!("../prelude/text/time/scan.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(project.join("Main.cinch"), "import text/mail\n-- | Reach the kernels.\nmain: Int\nmain = case mail-parse-address \"\\\"A long quoted display name\\\" <a.very.long.local.part@example.com>\" of\n  Ok a -> 0\n  Err e -> 1\n").unwrap();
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
fn mail_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Mail", include_str!("../prelude/text/mail.cinch"));
}

/// Checked consumer helpers.
fn helpers_src() -> &'static str {
    common::cinch_corpus::source("lib_mail", "helpers")
}
