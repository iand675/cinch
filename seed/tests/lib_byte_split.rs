//! Complete byte splitting, persistent Producer traversal and explicit shared pull cursors.
mod common;
use cinch::driver::Mode;
use serde_json::Value;

/// The actual source module supplies concrete state transitions and cursor storage.
const SPLIT: &str = include_str!("../prelude/data/bytes/split.cinch");
/// Independent fingerprints consume every returned byte and fragment boundary.
const HELPERS: &str = include_str!("fixtures/byte-split-consumer.cinchpart");

/// Select independent bounded groups without raising checked-RC quarantine limits.
fn consumer(checks: &[String], width: usize) -> String {
    let mut source = HELPERS.to_owned();
    let total_groups = checks.chunks(width).len();
    let chunks: Vec<&[String]> = checks.chunks(width).collect();
    let mut batch_names = Vec::new();
    for (batch_idx, chunk_slice) in chunks.chunks(32).enumerate() {
        let base = batch_idx * 32;
        let mut dispatch = "False".to_owned();
        for (offset, group) in chunk_slice.iter().enumerate().rev() {
            let index = base + offset;
            source.push_str(&format!("\n  -- | Observe complete independent split group {index}.\n  group{index} :: Unit -> Bool\n  group{index} unit = all [\n{}\n    ]\n", group.iter().map(|value| format!("    ({value})")).collect::<Vec<_>>().join(",\n")));
            dispatch = format!("if index == \"{index}\" then group{index} () else {dispatch}");
        }
        let batch_fn = format!("selected-batch{batch_idx}");
        source.push_str(&format!("\n  -- | Select bounded independent split batch {batch_idx} of {total_groups}.\n  {batch_fn} :: String -> Bool\n  {batch_fn} index = {dispatch}\n"));
        batch_names.push(format!("{batch_fn} index"));
    }
    let combined = batch_names.join(" || ");
    source.push_str(&format!("\n  -- | Select a bounded complete output and lifecycle observation.\n  selected :: String -> Bool\n  selected index = {combined}\n  -- | Run the selected independent split group with runtime deep-input sizes.\n  main :: Unit ->{{IO r}} Int\n  main unit = with (io = newIO ()) in case process-args () of\n    Ok (Cons index (Cons size Nil)) -> if index == \"deep\" then (if deep-case (decimal size) then 0 else 1) else 2\n    Ok (Cons index Nil) -> if selected index then 0 else 1\n    other -> 2\n"));
    source
}

/// Compile the isolated source closure and verify ordinary and poisoned owner reclamation.
fn run_with_source(
    checks: Vec<String>,
    width: usize,
    optimized: bool,
    depth: Option<usize>,
    split_source: &str,
) {
    let temporary = tempfile::tempdir().unwrap();
    let directory = temporary.path().to_path_buf();
    let retain_progress = checks
        .iter()
        .any(|check| check == "byte-split-test-progress ()");
    let _cleanup = if retain_progress {
        let _ = temporary.keep();
        None
    } else {
        Some(temporary)
    };
    for (name, text) in [
        ("Data.Bytes.Split", split_source),
        (
            "Data.Bytes.View",
            include_str!("../prelude/data/bytes/view.cinch"),
        ),
        (
            "Data.Bytes.Utf8",
            include_str!("../prelude/data/bytes/utf8.cinch"),
        ),
        (
            "Data.Bytes.Word",
            include_str!("../prelude/data/bytes/word.cinch"),
        ),
        ("Text.Hex", include_str!("../prelude/text/hex.cinch")),
    ] {
        std::fs::write(directory.join(format!("{name}.cinch")), text).unwrap();
    }
    let entry = directory.join("Main.cinch");
    let exe = directory.join("consumer");
    std::fs::write(&entry, consumer(&checks, width)).unwrap();
    let profile = cinch::core::TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..cinch::core::TargetProfile::native()
    };
    if retain_progress {
        let options = cinch::driver::DriverOptions {
            opt_level: optimized.then_some(2),
            ..Default::default()
        };
        std::fs::write(
            directory.join("reproduction-profile.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "mode": "Build", "stage": "Refresh", "optimized": optimized,
                "profile": format!("{profile:?}"), "options": format!("{options:?}"),
                "compiler_api_crate": env!("CARGO_MANIFEST_DIR"),
                "test_executable": std::env::current_exe().ok(),
                "compile_time_runtime_archive": option_env!("CINCH_RUNTIME_ARCHIVE"),
                "entry": entry, "executable": exe,
            }))
            .unwrap(),
        )
        .unwrap();
        eprintln!(
            "retained private progress API project: {}",
            directory.display()
        );
    }
    if optimized {
        let output = exe.clone();
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(
                    Mode::Build,
                    cinch::check::StageMode::Refresh,
                    &entry,
                    Some(&output),
                    &profile,
                    &cinch::driver::DriverOptions {
                        opt_level: Some(2),
                        ..Default::default()
                    },
                )
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
    } else {
        common::drive_with_profile(
            Mode::Build,
            cinch::check::StageMode::Refresh,
            &directory,
            "Main.cinch",
            Some(exe.clone()),
            &profile,
        )
        .unwrap();
    }
    for debug in [false, true] {
        for index in 0..checks.len().div_ceil(width) {
            let mut command = std::process::Command::new(&exe);
            if let Some(count) = depth {
                command.args(["deep".to_owned(), count.to_string()]);
            } else {
                command.arg(index.to_string());
            }
            let output = command
                .env("CINCH_RC_DEBUG", if debug { "1" } else { "0" })
                .env("CINCH_HEAP_LIMIT", if debug { "256M" } else { "32M" })
                .env("CINCH_STACK_SIZE", "8M")
                .env("CINCH_LEAK_CHECK", "1")
                .output()
                .unwrap();
            if retain_progress {
                std::fs::write(
                    directory.join(format!("run-{debug}-{index}.stdout")),
                    &output.stdout,
                )
                .unwrap();
                std::fs::write(
                    directory.join(format!("run-{debug}-{index}.stderr")),
                    &output.stderr,
                )
                .unwrap();
                std::fs::write(
                    directory.join(format!("run-{debug}-{index}.json")),
                    serde_json::to_vec_pretty(&serde_json::json!({
                        "debug": debug, "index": index, "depth": depth,
                        "heap_limit": if debug { "256M" } else { "32M" },
                        "stack_limit": "8M", "leak_check": true, "exit": output.status.code(),
                    }))
                    .unwrap(),
                )
                .unwrap();
            }
            assert_eq!(
                output.status.code(),
                Some(0),
                "index={index}, debug={debug}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(String::from_utf8_lossy(&output.stderr).contains("leaked=0"));
        }
    }
}

/// Preserve the maintained public source for ordinary matrix, owner and deep-size observations.
fn run_with_depth(checks: Vec<String>, width: usize, optimized: bool, depth: Option<usize>) {
    run_with_source(checks, width, optimized, depth, SPLIT);
}

/// Check ordinary reference and ownership groups without a runtime deep-size argument.
fn run(checks: Vec<String>, width: usize, optimized: bool) {
    run_with_depth(checks, width, optimized, None);
}

/// Every actual output byte and boundary agrees with the independent pinned reference fixtures.
#[test]
fn split_lists_producers_and_cursors_match_independent_complete_outputs() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/byte-split-vectors.json")).unwrap();
    let checks = fixture["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            format!(
                "split-case {} {} {} {} {} {} {} {} {}",
                row["input"],
                row["separator"],
                row["start"],
                row["end"],
                row["limit"].as_i64().unwrap().max(-1) as i128 + 1,
                if row["after"].as_bool().unwrap() {
                    "True"
                } else {
                    "False"
                },
                if row["lines"].as_bool().unwrap() {
                    "True"
                } else {
                    "False"
                },
                row["hash"],
                row["count"]
            )
        })
        .collect();
    run(checks, 16, false);
}

/// Live alias mutations, stable compiled patterns, shared cursors and replayable Producers remain distinct.
#[test]
fn split_owners_mutations_and_pull_lifecycle_are_preserved() {
    let checks: Vec<String> = [
        "lifecycle-case",
        "mutation-case",
        "multibyte-mutation-case",
        "aliased-separator-case",
        "yielded-separator-case",
        "empty-mutation-case",
        "lines-mutation-case",
        "temporary-owner-case",
        "counter-boundary-case",
    ]
    .into_iter()
    .map(|name| format!("{name} ()"))
    .collect();
    run(checks.clone(), 1, false);
    run(checks, 1, true);
}

/// Deep fragment lists and complete producer folds fit the unchanged compiled-program stack limit.
#[test]
fn split_deep_construction_uses_bounded_stack_at_o0_and_o2() {
    run_with_depth(vec!["True".into()], 1, false, Some(16384));
    run_with_depth(vec!["True".into()], 1, true, Some(16384));
}

/// An explicit test-only export observes private field boundaries without exposing mutable storage publicly.
#[test]
fn split_private_progress_preserves_width_sentinel_and_guard_invariants() {
    let source = format!(
        "{SPLIT}{}",
        include_str!("fixtures/byte-split-private-progress.cinchpart")
    );
    run_with_source(
        vec!["byte-split-test-progress ()".into()],
        1,
        false,
        None,
        &source,
    );
    run_with_source(
        vec!["byte-split-test-progress ()".into()],
        1,
        true,
        None,
        &source,
    );
}

/// Every declaration, including private cursor and state operations, has owned canonical documentation.
#[test]
fn split_declarations_have_canonical_owned_documentation() {
    let parsed = cinch::cinchdoc::parse_source(
        SPLIT,
        Some("Data.Bytes.Split"),
        "Data.Bytes.Split",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.diagnostics.is_empty() && parsed.orphans.is_empty());
    let mut declarations = Vec::new();
    cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
    assert!(declarations.len() >= 40);
    for declaration in declarations {
        let doc = declaration
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("missing docs: {}", declaration.name));
        assert!(!doc.legacy && !doc.markdown.trim().is_empty());
        let text = doc.markdown.to_lowercase();
        assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
    }
    assert!(!SPLIT.contains("unsafe ") && !SPLIT.contains("bytes-data"));
}

/// Inspect only a named complete definition so unrelated runtime header loads cannot satisfy coverage.
fn split_definition<'a>(ir: &'a str, symbol: &str) -> &'a str {
    let marker = format!("@\"{symbol}\"(");
    let mut offset = 0;
    for line in ir.split_inclusive('\n') {
        if line.starts_with("define ") && line.contains(&marker) {
            let end = offset + ir[offset..].find("\n}").unwrap() + 2;
            return &ir[offset..end];
        }
        offset += line.len();
    }
    panic!("missing actual function definition {symbol}");
}

/// Follow emitted direct calls while allowing the compiler to inline an intermediate adapter.
fn split_call_path(ir: &str, start: &str, wanted: &str) -> Option<Vec<String>> {
    let mut pending = vec![vec![start.to_owned()]];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(path) = pending.pop() {
        let symbol = path.last().unwrap();
        if symbol == wanted {
            return Some(path);
        }
        if !seen.insert(symbol.clone()) {
            continue;
        }
        for line in split_definition(ir, symbol)
            .lines()
            .filter(|line| line.contains("call "))
        {
            for suffix in line.split("@\"").skip(1) {
                let Some((callee, after)) = suffix.split_once('"') else {
                    continue;
                };
                if !after.starts_with('(') {
                    continue;
                }
                if callee.starts_with("Data.Bytes.")
                    || callee.starts_with("Data.Wide.")
                    || callee.starts_with("Prim.")
                    || callee.starts_with("Data.Machine.")
                    || callee.starts_with("cinch.runtime.")
                    || callee.starts_with("cinch.prim.")
                    || callee.starts_with("Main.")
                {
                    let mut next = path.clone();
                    next.push(callee.to_owned());
                    pending.push(next);
                }
            }
        }
    }
    None
}

/// Complete public split pipelines retain their actual bounded packed and scalar searches in foreign objects.
#[test]
fn split_full_public_pipelines_compile_for_wasm_arm_and_big_endian() {
    let source = [
        include_str!("../prelude/data/bytes/word.cinch"),
        include_str!("../prelude/data/bytes/utf8.cinch"),
        include_str!("../prelude/data/bytes/view.cinch"),
        SPLIT,
        include_str!("fixtures/byte-split-portable.cinch"),
    ]
    .join("\n");
    // Retain all target IR even when a subsequent graph assertion or object build fails.
    let directory = tempfile::tempdir().unwrap().keep();
    let mut artifacts = Vec::new();
    for (triple, arch, endian) in [
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions {
            target: Some(triple.into()),
            ..Default::default()
        })
        .unwrap_or_else(|_| {
            assert_eq!(arch, "powerpc64");
            let mut profile = cinch::core::TargetProfile::native();
            profile.triple = triple.into();
            profile.arch = arch.into();
            profile.endian = endian.into();
            profile
        });
        let text = source.clone();
        let ir = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let program =
                    cinch::driver::check_sources_profile(&text, "byte-split-full.cinch", &profile)?;
                cinch::codegen::emit_for(&profile, &program)
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        let file = directory.join(format!("{arch}.ll"));
        std::fs::write(&file, &ir).unwrap();
        artifacts.push((triple, endian, file, ir));
    }
    for (triple, endian, file, ir) in artifacts {
        for callee in [
            "Data.Bytes.Split.split-step",
            "Data.Bytes.View.index-forward-blocks",
            "Data.Bytes.View.index-forward-tail",
            "cinch.runtime.bytesLoadU128",
            "cinch.runtime.bytesGetU8At",
            "Prim.Wide.simd-u8x16-cmpeq.llvm",
            "Prim.Wide.simd-u8x16-movemask.llvm",
            "Prim.Machine.trailing-zeros-u32.llvm",
        ] {
            assert!(
                split_call_path(&ir, "Main.main", callee).is_some(),
                "missing complete entrypoint split call path to {callee}; retained {}",
                file.display()
            );
        }
        for (start, end) in [
            ("Data.Bytes.View.index-forward-blocks", "cinch.runtime.bytesLoadU128"),
            ("Data.Bytes.View.index-forward-blocks", "Prim.Wide.simd-u8x16-cmpeq.llvm"),
            ("Data.Bytes.View.index-forward-blocks", "Prim.Wide.simd-u8x16-movemask.llvm"),
            ("Data.Bytes.View.index-forward-blocks", "Prim.Machine.trailing-zeros-u32.llvm"),
            ("Data.Bytes.View.index-forward-tail", "cinch.runtime.bytesGetU8At"),
        ] {
            assert!(
                split_call_path(&ir, start, end).is_some(),
                "missing real worker path {start} -> {end}; retained {}",
                file.display()
            );
        }
        let load128 = split_definition(&ir, "cinch.runtime.bytesLoadU128");
        assert!(load128.contains("load i128") && load128.contains("align 1"));
        if endian == "big" {
            assert!(load128.contains("@llvm.bswap.i128"));
        }
        let load8 = split_definition(&ir, "cinch.runtime.bytesGetU8At");
        assert!(load8.contains("load i8") && load8.contains("align 1"));
        assert!(
            split_definition(&ir, "Prim.Wide.simd-u8x16-cmpeq.llvm").contains("icmp eq <16 x i8>")
        );
        assert!(
            split_definition(&ir, "Prim.Wide.simd-u8x16-movemask.llvm").contains("bitcast <16 x i1>")
        );
        assert!(
            split_definition(&ir, "Prim.Machine.trailing-zeros-u32.llvm").contains("@llvm.cttz.i32")
        );
        let output = std::process::Command::new(
            std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()),
        )
        .args(["-target", triple, "-O2", "-c", "-x", "ir"])
        .arg(&file)
        .arg("-o")
        .arg(file.with_extension("o"))
        .output()
        .unwrap();
        if !output.status.success() {
            panic!(
                "{triple}: {}\nretained full-adapter inputs: {}",
                String::from_utf8_lossy(&output.stderr),
                directory.display()
            );
        }
    }
}
