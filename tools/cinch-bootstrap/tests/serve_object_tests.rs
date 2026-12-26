//! Exercise the bootstrap's persistent client protocol against an actual Stage 3.
#[allow(dead_code)]
#[path = "support/builtin_cli.rs"]
mod support;

use cinch_bootstrap::json::{self, Json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use support::Suite;

#[test]
fn resident_clients_match_standalone_emission_across_requests() {
    let suite = Suite::new();
    let cases = [
        ("ir", Some(("arrays", "array_test_interfaces")), "ir", 0),
        (
            "entry",
            Some(("arrays", "array_test_interfaces")),
            "interfaces",
            0,
        ),
        // Both clients define Main.Leaf. Reusing the first client's family
        // index would give Leaf Int the wrong type in the next request.
        ("identity", Some(("tabled_dict", "family_diamond")), "ir", 0),
        (
            "boolean",
            Some(("serve_object_tests", "family_boolean")),
            "ir",
            0,
        ),
        // A failed read must leave the worker usable for the next client.
        ("missing", None, "ir", 2),
        (
            "interfaces",
            Some((
                "salsa_compiler",
                "cinch_build_default_query_cache_end_to_end",
            )),
            "interfaces",
            0,
        ),
    ];
    let mut requests = Vec::new();
    for (id, fixture, mode, status) in cases {
        let name = format!("{id}.cinch");
        if let Some((group, case)) = fixture {
            suite.source(&name, &suite.fixture(group, case));
        }
        let standalone = format!("standalone-{id}.ll");
        let flag = if mode == "ir" {
            "--emit-ir-only"
        } else {
            "--emit-ir-with-interfaces"
        };
        suite.raw(&[flag, &name, &standalone]).code(status);
        let mut request = json::obj([
            ("name", Json::Str(name.clone())),
            ("source", Json::Str(name)),
            ("ir", Json::Str(format!("resident-{id}.ll"))),
            ("client", Json::Str(mode.into())),
            ("layers", Json::Array(Vec::new())),
        ]);
        if id == "entry" {
            request
                .as_object_mut()
                .unwrap()
                .insert("save_build".into(), Json::Bool(false));
        }
        writeln!(requests, "{}", request.to_canonical()).unwrap();
    }
    // Keep the standalone outputs separate so they cannot mask a worker
    // writing the full dependency package on the bootstrap path.
    fs::rename(suite.path("build"), suite.path("standalone-build")).unwrap();
    let mut child = worker(&suite);
    child.stdin.take().unwrap().write_all(&requests).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies = String::from_utf8(output.stdout).unwrap();
    let mut lines = replies.lines();
    assert_eq!(lines.next(), Some("ready"));
    for (id, _, mode, status) in cases {
        let reply = json::parse_unique(lines.next().unwrap()).unwrap();
        assert_eq!(
            reply.get_i64("status"),
            Some(i64::from(status)),
            "{replies}"
        );
        for suffix in ["", ".diagnostics", ".cpk", ".manifest.json"] {
            let path = |prefix| suite.path(&format!("{prefix}-{id}.ll{suffix}"));
            if !path("standalone").exists() {
                assert!(
                    (status != 0 && suffix != ".diagnostics")
                        || (mode == "ir" && matches!(suffix, ".cpk" | ".manifest.json"))
                );
                assert!(!path("resident").exists());
                continue;
            }
            let expected = fs::read(path("standalone")).unwrap();
            let actual = fs::read(path("resident")).unwrap();
            assert!(actual == expected, "{id} output differs for {suffix:?}");
        }
    }
    assert!(lines.next().is_none());
    for suffix in ["cpk", "manifest.json"] {
        assert!(suite
            .path(&format!("standalone-build/entry.{suffix}"))
            .is_file());
        assert!(!suite.path(&format!("build/entry.{suffix}")).exists());
        let ordinary = format!("interfaces.{suffix}");
        let actual = fs::read(suite.path(&format!("build/{ordinary}"))).unwrap();
        let expected = fs::read(suite.path(&format!("standalone-build/{ordinary}"))).unwrap();
        assert!(
            actual == expected,
            "standalone artifact differs for {ordinary}"
        );
    }
}

fn worker(suite: &Suite) -> std::process::Child {
    Command::new(&suite.compiler)
        .current_dir(suite.temp.path())
        .args([
            "--serve-object",
            "--interfaces",
            "base.cpk",
            "--objects",
            "objects.json",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

fn compile_layer(
    child: &mut std::process::Child,
    replies: &mut std::io::Lines<BufReader<std::process::ChildStdout>>,
    name: &str,
    file: &str,
    layers: Vec<Json>,
) -> i64 {
    let request = json::obj([
        ("name", Json::Str(name.into())),
        ("source", Json::Str(format!("{name}.cinch"))),
        ("ir", Json::Str(format!("{file}.ll"))),
        ("abi", Json::Str(format!("{file}.cpk"))),
        ("layers", Json::Array(layers)),
    ]);
    writeln!(child.stdin.as_mut().unwrap(), "{}", request.to_canonical()).unwrap();
    let reply = json::parse_unique(&replies.next().unwrap().unwrap()).unwrap();
    reply.get_i64("status").unwrap()
}

#[test]
fn export_summaries_follow_late_local_and_imported_callees() {
    use cinch_bootstrap::{module_build::delta_of, pack_interfaces::PackedInterfaces, sha256};
    let suite = Suite::new();
    let base = fs::read(suite.path("provider.cpk")).unwrap();
    let manifest = PackedInterfaces::parse(&base)
        .unwrap()
        .full_metadata()
        .unwrap();
    let delta = |name: &str, bytes: &[u8]| {
        let mut package = PackedInterfaces::parse(bytes).unwrap();
        let identity = &package.documents().unwrap()[0].1;
        delta_of(name, identity, &package.metadata().unwrap(), &manifest).unwrap()
    };
    let mut child = worker(&suite);
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(replies.next().unwrap().unwrap(), "ready");
    suite.source(
        "base.cinch",
        &suite.fixture("src_pkg", "lss_summaries_base_source"),
    );
    assert_eq!(
        compile_layer(&mut child, &mut replies, "base", "provider-fns", vec![]),
        0
    );
    let bytes = fs::read(suite.path("provider-fns.cpk")).unwrap();
    suite.source("provider-fns.json", &delta("base", &bytes).to_canonical());
    let layer = json::obj([
        ("key", Json::Str(sha256::digest(&bytes))),
        ("cpk", Json::Str("provider-fns.cpk".into())),
        ("delta", Json::Str("provider-fns.json".into())),
    ]);
    suite.source(
        "chain.cinch",
        &suite.fixture("serve_object_tests", "summary_chain"),
    );
    assert_eq!(
        compile_layer(&mut child, &mut replies, "chain", "chain", vec![layer]),
        0
    );
    child.stdin.take();
    assert!(child.wait().unwrap().success());
    let client = delta("chain", &fs::read(suite.path("chain.cpk")).unwrap());
    for name in [
        "chain.forward",
        "chain.relay",
        "chain.local-forward",
        "chain.local-id",
    ] {
        let unit = client
            .get("units")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row.get_str("symbol") == Some(name))
            .unwrap_or_else(|| panic!("{client:?}"));
        let summary = unit.get("lss").unwrap_or_else(|| panic!("{unit:?}"));
        assert_eq!(summary.get_bool("ret_closed"), Some(true));
        assert_eq!(
            summary.get("ret_params"),
            Some(&Json::Array(vec![Json::Int(0)]))
        );
        assert_eq!(
            summary.get("called_params"),
            Some(&Json::Array(vec![Json::Bool(false)]))
        );
    }
}

fn layer_descriptor(suite: &Suite, manifest: &Json, name: &str, id: &str) -> Json {
    use cinch_bootstrap::{module_build::delta_of, pack_interfaces::PackedInterfaces, sha256};
    let bytes = fs::read(suite.path(&format!("{id}.cpk"))).unwrap();
    let mut package = PackedInterfaces::parse(&bytes).unwrap();
    let identity = &package.documents().unwrap()[0].1;
    let delta = delta_of(name, identity, &package.metadata().unwrap(), manifest).unwrap();
    suite.source(&format!("{id}.json"), &delta.to_canonical());
    json::obj([
        ("key", Json::Str(sha256::digest(&bytes))),
        ("cpk", Json::Str(format!("{id}.cpk"))),
        ("delta", Json::Str(format!("{id}.json"))),
    ])
}

#[test]
fn same_symbol_in_replaced_layer_uses_current_constructor_contract() {
    use cinch_bootstrap::pack_interfaces::PackedInterfaces;
    let suite = Suite::new();
    let fixture = |name: &str| suite.fixture("private_constructor_interfaces", name);
    let base = fs::read(suite.path("provider.cpk")).unwrap();
    let manifest = PackedInterfaces::parse(&base)
        .unwrap()
        .full_metadata()
        .unwrap();
    let mut child = worker(&suite);
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(replies.next().unwrap().unwrap(), "ready");
    let mut compile = |name: &str, file: &str, layers: Vec<Json>| {
        compile_layer(&mut child, &mut replies, name, file, layers)
    };
    suite.source("branch.cinch", &fixture("runtime_branch"));
    let mut make_layer = |name: &str, id: &str, variant: &str| {
        suite.source(&format!("{name}.cinch"), &fixture(variant));
        assert_eq!(compile(name, id, vec![]), 0);
        layer_descriptor(&suite, &manifest, name, id)
    };
    let side = make_layer("side", "side", "runtime_leaf");
    let int = make_layer("leaf", "int", "runtime_leaf");
    let boolean = make_layer("leaf", "boolean", "runtime_leaf_bool");

    // Reuse a prefix, replace its suffix, then keep the suffix while changing
    // the prefix. A key after a mismatch cannot restore an older environment.
    let mut first = None;
    for (id, layers, status) in [
        ("initial", vec![&side, &int], 0),
        ("repeat", vec![&side, &int], 0),
        ("changed", vec![&side, &boolean], 4),
        ("restored", vec![&side, &int], 0),
        ("reordered", vec![&int, &side], 0),
        ("changed-first", vec![&boolean, &side], 4),
        ("int-only", vec![&int], 0),
    ] {
        let out = format!("branch-{id}");
        let actual = compile("branch", &out, layers.into_iter().cloned().collect());
        let diagnostics =
            fs::read_to_string(suite.path(&format!("{out}.ll.diagnostics"))).unwrap_or_default();
        assert_eq!(actual, status, "{id}: {diagnostics}");
        if status == 0 {
            let ir = fs::read(suite.path(&format!("{out}.ll"))).unwrap();
            assert!(first.get_or_insert_with(|| ir.clone()) == &ir);
        } else {
            assert!(
                diagnostics.contains("Bool") && diagnostics.contains("Int"),
                "{diagnostics}"
            );
        }
    }
    // A warm layer is not an implicit import in the next request.
    assert_eq!(compile("branch", "missing", vec![]), 4);
    let error = fs::read_to_string(suite.path("missing.ll.diagnostics")).unwrap();
    assert!(error.contains("leaf"), "{error}");
    child.stdin.take();
    assert!(child.wait().unwrap().success());
}

#[test]
fn inline_tag_width() {
    let suite = Suite::new();
    suite.source(
        "Main.cinch",
        &suite.fixture("serve_object_tests", "inline_tag_width"),
    );
    suite
        .raw(&["--emit-ir-only", "Main.cinch", "tags.ll"])
        .code(0);
    let ir = fs::read_to_string(suite.path("tags.ll")).unwrap();
    // A single oversized constructor requires the whole family to handle escaped tags.
    for (name, escaped) in [("Main.get$2dsmall#b", false), ("Main.get$2dlarge#b", true)] {
        let body = ir
            .split("\ndefine ")
            .find(|f| f.lines().next().unwrap_or_default().contains(name))
            .unwrap_or_else(|| panic!("missing {name}"));
        assert!(body.contains("lshr i64"), "{name}");
        assert_eq!(body.contains("escaped-tag"), escaped, "{name}");
    }
}

#[test]
fn nested_package_error_reaches_worker_before_startup() {
    let suite = Suite::new();
    let path = suite.path("base.cpk");
    let mut package = fs::read(&path).unwrap();
    let [_, _, _, _, _, _, _, documents, abi] =
        cinch_bootstrap::pack_interfaces::packed_sections(&package).unwrap();
    // The first document begins with an object tag, field count and first key.
    // Replace its first value with an array containing one invalid child.
    assert_eq!(&documents[..4], &6u32.to_le_bytes());
    let first_value = package.len() - abi.len() - documents.len() + 12;
    for (slot, word) in package[first_value..]
        .chunks_exact_mut(4)
        .zip([5, 1, u32::MAX])
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    fs::write(path, package).unwrap();
    let output = worker(&suite).wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "error: bootstrap.interfaces: unknown structured contract tag"
    );
}

#[test]
fn preview_checks_before_abi_and_survives_cancellation() {
    use cinch_bootstrap::{module_build::delta_of, pack_interfaces::PackedInterfaces};
    let suite = Suite::new();
    for name in ["leaf", "branch"] {
        suite.source(
            &format!("{name}.cinch"),
            &suite.fixture("private_constructor_interfaces", &format!("runtime_{name}")),
        );
    }
    let base = fs::read(suite.path("provider.cpk")).unwrap();
    let manifest = PackedInterfaces::parse(&base)
        .unwrap()
        .full_metadata()
        .unwrap();
    let mut child = worker(&suite);
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(replies.next().unwrap().unwrap(), "ready");
    let mut exchange = |line: &str| {
        if !line.is_empty() {
            writeln!(child.stdin.as_mut().unwrap(), "{line}").unwrap();
        }
        json::parse_unique(&replies.next().unwrap().unwrap()).unwrap()
    };
    let preview = exchange(
        r#"{"name":"leaf","source":"leaf.cinch","ir":"leaf.ll","abi":"leaf.cpk","preview":"preview.cpk","layers":[]}"#,
    );
    assert_eq!(preview.to_canonical(), r#"{"preview":true}"#);
    let early = fs::read(suite.path("preview.cpk")).unwrap();
    assert_eq!(exchange("").get_i64("status"), Some(0));
    let bytes = fs::read(suite.path("leaf.cpk")).unwrap();
    let mut package = PackedInterfaces::parse(&bytes).unwrap();
    let rows = package.documents().unwrap();
    assert_eq!(
        PackedInterfaces::parse(&early)
            .unwrap()
            .documents()
            .unwrap(),
        rows
    );
    let delta = delta_of("leaf", &rows[0].1, &package.metadata().unwrap(), &manifest).unwrap();
    let compile = |out: &str, pending: bool| {
        json::obj([
            ("name", Json::Str("branch".into())),
            ("source", Json::Str("branch.cinch".into())),
            ("ir", Json::Str(format!("{out}.ll"))),
            ("abi", Json::Str(format!("{out}.cpk"))),
            (
                "layers",
                Json::Array(vec![json::obj([
                    ("pending", Json::Bool(pending)),
                    ("key", Json::Str("leaf".into())),
                    (
                        "cpk",
                        Json::Str(if pending { "preview.cpk" } else { "leaf.cpk" }.into()),
                    ),
                    ("delta", Json::Str("future.json".into())),
                ])]),
            ),
        ])
        .to_canonical()
    };
    // Invalid requests must return immediately instead of blocking for a resume.
    let mut invalid = json::parse_unique(&compile("invalid", true)).unwrap();
    let Json::Object(fields) = &mut invalid else {
        unreachable!()
    };
    let Some(Json::Array(layers)) = fields.get_mut("layers") else {
        unreachable!()
    };
    layers.push(layers[0].clone());
    assert_eq!(exchange(&invalid.to_canonical()).get_i64("status"), Some(1));

    for out in ["cancelled", "early"] {
        assert!(!suite.path("future.json").exists());
        assert_eq!(
            exchange(&compile(out, true)).to_canonical(),
            r#"{"await":true}"#
        );
        assert!(!suite.path(&format!("{out}.ll")).exists());
        if out == "cancelled" {
            assert_ne!(exchange("cancel").get_i64("status").unwrap(), 0);
            assert!(fs::read(suite.path("cancelled.cpk")).unwrap().is_empty());
        }
    }
    suite.source("future.json", &delta.to_canonical());
    assert_eq!(exchange("resume").get_i64("status"), Some(0));
    assert_eq!(
        exchange(&compile("normal", false)).get_i64("status"),
        Some(0)
    );
    for ext in ["ll", "cpk"] {
        let read = |name: &str| fs::read(suite.path(&format!("{name}.{ext}"))).unwrap();
        assert!(read("early") == read("normal"));
    }
    child.stdin.take();
    assert!(child.wait().unwrap().success());
}

#[test]
fn resolved_family_survives_removing_and_replacing_the_provider() {
    use cinch_bootstrap::pack_interfaces::PackedInterfaces;
    let suite = Suite::new();
    let base = fs::read(suite.path("provider.cpk")).unwrap();
    let manifest = PackedInterfaces::parse(&base)
        .unwrap()
        .full_metadata()
        .unwrap();
    let mut child = worker(&suite);
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(replies.next().unwrap().unwrap(), "ready");
    let provider = suite.fixture("serve_object_tests", "palette");
    let mut publish = |id: &str, source: &str| {
        let path = suite.source("palette.cinch", source);
        assert_eq!(
            compile_layer(&mut child, &mut replies, "palette", id, vec![]),
            0
        );
        fs::remove_file(path).unwrap();
        layer_descriptor(&suite, &manifest, "palette", id)
    };
    let original = publish("same", &provider);
    let changed = publish(
        "different",
        &provider.replace("F Blue = I64", "F Blue = Bool"),
    );
    // The client imports convert but does not name F. Its resolved signature
    // must find the current provider's family equations through the contract.
    suite.source(
        "Main.cinch",
        &suite.fixture("serve_object_tests", "family_client"),
    );
    for (layer, status) in [(&original, 0), (&changed, 4), (&original, 0)] {
        let request = json::obj([
            ("name", Json::Str("Main".into())),
            ("source", Json::Str("Main.cinch".into())),
            ("ir", Json::Str("client.ll".into())),
            ("client", Json::Str("release-ir".into())),
            ("layers", Json::Array(vec![layer.clone()])),
        ]);
        writeln!(child.stdin.as_mut().unwrap(), "{}", request.to_canonical()).unwrap();
        let reply = json::parse_unique(&replies.next().unwrap().unwrap()).unwrap();
        let error = fs::read_to_string(suite.path("client.ll.diagnostics")).unwrap();
        assert_eq!(reply.get_i64("status"), Some(status), "{error}");
        if status != 0 {
            assert!(
                error.contains("Bool") && error.contains("integer literal"),
                "{error}"
            );
        }
    }
    child.stdin.take();
    assert!(child.wait().unwrap().success());
}
