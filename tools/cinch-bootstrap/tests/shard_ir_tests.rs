//! Port of tooling/tests/test_shard_ir.py
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use cinch_bootstrap::shard_ir::{
    self, compile_shards, declaration_for, module_name_of, object_cache, parse_module,
    promote_locals, should_passthrough, split_module, split_per_module, stable_assignment,
    write_per_module_text, write_shards,
};
use cinch_bootstrap::sys::{self, TempDir};

static ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn test_target_in_a_path_does_not_disable_shards() {
    let dir = TempDir::new("bootstrap-target-").unwrap();
    let ir = dir.path().join("program.ll");
    fs::write(&ir, "define i32 @main() {\n  ret i32 0\n}\n").unwrap();
    let out = ir.with_extension("");
    let args = vec![
        ir.to_string_lossy().into_owned(),
        "-o".into(),
        out.to_string_lossy().into_owned(),
    ];
    let (_, inputs, output) = shard_ir::clang_command(&args);
    assert!(should_passthrough(&args, &inputs, output.as_deref(), 2, 1).is_some());

    for flags in [
        vec!["-target".to_string(), "wasm32".to_string()],
        vec!["--target=wasm32".to_string()],
        vec!["-arch".to_string(), "arm64".to_string()],
    ] {
        let mut full = flags;
        full.extend(args.iter().cloned());
        let (_, ins, outp) = shard_ir::clang_command(&full);
        assert!(should_passthrough(&full, &ins, outp.as_deref(), 2, 1).is_none());
    }
}

#[test]
fn test_invalid_later_shard_preserves_previous_outputs() {
    let ir = "define i32 @A.f() {\n  ret i32 1\n}\ndefine i32 @B.f() {\n  ret i32 2\n}\n";
    let dir = TempDir::new("shard-preserve-").unwrap();
    let path = dir.path().join("program.ll");
    fs::write(&path, ir).unwrap();
    let outputs = write_shards(&path, dir.path(), 2, "compiler", false, None).unwrap();
    let expected: Vec<Vec<u8>> = outputs.iter().map(|p| fs::read(p).unwrap()).collect();

    let broken = ir
        .replace("ret i32 1", "ret i32 3")
        .replace("ret i32 2", "%x = call i32 @missing()\n  ret i32 %x");
    fs::write(&path, broken).unwrap();
    let err = write_shards(&path, dir.path(), 2, "compiler", false, None).unwrap_err();
    assert!(err.contains("undefined symbol missing"), "{err}");

    let after: Vec<Vec<u8>> = outputs.iter().map(|p| fs::read(p).unwrap()).collect();
    assert_eq!(after, expected);
}

#[test]
fn test_function_boundaries_and_multiline_units() {
    for newline in ["\n", "\r\n", "\r"] {
        let body = ["define i32 @main() {", "  ret i32 0", "}", ""].join(newline);
        let declaration = ["declare i32 @call(", "  i32)", ""].join(newline);
        let input = format!("{declaration}{body}!0 = !{{}}");
        let module = parse_module(&input).unwrap();
        assert_eq!(module.functions[0].text, body);
        assert_eq!(module.declares["call"], declaration);
        assert_eq!(module.metadata, vec!["!0 = !{}"]);

        let broken = format!("{declaration}{newline}{}", body.split('}').next().unwrap());
        let err = parse_module(&broken).unwrap_err();
        assert!(err.contains("line 4 has no closing brace"), "{err}");
    }
}

#[test]
fn test_function_data_stays_with_the_definition() {
    let define = "define i64 @\"X.app\"(ptr %self, i64 %argc, ptr %argv) prefix <{ i64, i64 }> \
                  <{ i64 4848492524724309041, i64 ptrtoint (ptr @\"X.tapp\" to i64) }> #3 {\n  ret i64 0\n}\n";
    assert_eq!(
        declaration_for(define).unwrap(),
        "declare i64 @\"X.app\"(ptr %self, i64 %argc, ptr %argv) #3\n"
    );
}

#[test]
fn test_quoted_symbols_in_function_data_may_spell_brackets() {
    let define = "define i64 @\"Ord_Nat.<=.app\"(ptr %self, i64 %argc, ptr %argv) prefix <{ i64, i64 }> \
                  <{ i64 1, i64 ptrtoint (ptr @\"Ord_Nat.<=.tapp\" to i64) }> #2 {\n  ret i64 0\n}\n";
    assert_eq!(
        declaration_for(define).unwrap(),
        "declare i64 @\"Ord_Nat.<=.app\"(ptr %self, i64 %argc, ptr %argv) #2\n"
    );
}

#[test]
fn test_linkage_is_removed_and_attributes_kept() {
    assert_eq!(
        declaration_for("define internal i64 @f(i64 %x) #1 {\n}\n").unwrap(),
        "declare i64 @f(i64 %x) #1\n"
    );
}

fn build_twelve_module(override_m5: Option<usize>) -> String {
    let names: Vec<String> = (0..12).map(|k| format!("M{k}.f")).collect();
    let mut out = String::from("@text = private constant [2 x i8] c\"a\\00\"\n");
    for (k, name) in names.iter().enumerate() {
        let callee = &names[(k + 1) % names.len()];
        let val = if name == "M5.f" {
            override_m5.unwrap_or(k)
        } else {
            k
        };
        out.push_str(&format!(
            "define i32 @{name}(i32 %x) {{\n  %y = call i32 @{callee}(i32 %x)\n  ret i32 {val}\n}}\n"
        ));
    }
    out
}

#[test]
fn test_a_body_edit_changes_one_shard() {
    let before = split_module(&build_twelve_module(None), 8, true).unwrap();
    let after = split_module(&build_twelve_module(Some(99)), 8, true).unwrap();
    assert_eq!(before.len(), 8);
    let diff = before.iter().zip(after.iter()).filter(|(a, b)| a != b).count();
    assert_eq!(diff, 1);
    assert_eq!(
        split_module(&build_twelve_module(None), 8, false).unwrap(),
        split_module(&build_twelve_module(None), 8, false).unwrap()
    );
}

#[test]
fn test_module_level_content_has_its_own_shard() {
    let shards = split_module(&build_twelve_module(None), 8, true).unwrap();
    assert!(shards[0].contains("@text = private constant"));
    assert!(!shards[0].contains("define"));
    let mut defined: Vec<String> = shards
        .iter()
        .flat_map(|s| {
            parse_module(s)
                .unwrap()
                .functions
                .into_iter()
                .map(|u| u.name)
        })
        .collect();
    defined.sort();
    let mut expected: Vec<String> = (0..12).map(|k| format!("M{k}.f")).collect();
    expected.sort();
    assert_eq!(defined, expected);
}

#[test]
fn test_one_shard_cannot_be_stable() {
    let module = parse_module(&build_twelve_module(None)).unwrap();
    let err = stable_assignment(&module, 1).unwrap_err();
    assert!(err.contains("at least two"), "{err}");
}

fn compile_with_fake_clang(
    dir: &std::path::Path,
    texts: &[&str],
    cache_dir: &std::path::Path,
    flags: &[String],
) -> (usize, Vec<String>) {
    let clang = dir.join("clang");
    let mut cache = {
        let _guard = ENV_LOCK.lock().unwrap();
        if !clang.exists() {
            fs::write(
                &clang,
                format!(
                    "#!/bin/sh\n\
                     if [ \"$1\" = --version ]; then echo fake clang 1; exit 0; fi\n\
                     echo run >> \"{}/calls\"\n\
                     while [ \"$1\" != -c ]; do shift; done\n\
                     cp \"$2\" \"$4\"\n",
                    dir.display()
                ),
            )
            .unwrap();
            sys::set_mode(&clang, 0o755).unwrap();
        }
        env::set_var("CINCH_SHARD_CACHE", cache_dir);
        let c = object_cache(&clang.to_string_lossy(), flags).unwrap();
        env::remove_var("CINCH_SHARD_CACHE");
        c
    };
    let mut shards: Vec<PathBuf> = Vec::new();
    let mut objects: Vec<PathBuf> = Vec::new();
    for (k, text) in texts.iter().enumerate() {
        let s = dir.join(format!("s{k}.ll"));
        fs::write(&s, text).unwrap();
        let o = dir.join(format!("s{k}.o"));
        let _ = fs::remove_file(&o);
        shards.push(s);
        objects.push(o);
    }
    let (code, log) = compile_shards(
        &shards,
        &objects,
        &clang.to_string_lossy(),
        2,
        2,
        dir,
        None,
        flags,
        cache.as_mut(),
    )
    .unwrap();
    assert_eq!(code, 0, "{log}");
    let calls = dir.join("calls");
    let count = if calls.exists() {
        let n = fs::read_to_string(&calls).unwrap().lines().count();
        let _ = fs::remove_file(&calls);
        n
    } else {
        0
    };
    let outputs: Vec<String> = objects
        .iter()
        .map(|o| fs::read_to_string(o).unwrap())
        .collect();
    (count, outputs)
}

#[test]
fn test_unchanged_shards_are_reused_and_changed_ones_compiled() {
    let dir = TempDir::new("shard-cache-").unwrap();
    let cache = dir.path().join("cache");
    assert_eq!(
        compile_with_fake_clang(dir.path(), &["a", "b", "c"], &cache, &[]),
        (3, vec!["a".into(), "b".into(), "c".into()])
    );
    assert_eq!(
        compile_with_fake_clang(dir.path(), &["a", "b", "c"], &cache, &[]),
        (0, vec!["a".into(), "b".into(), "c".into()])
    );
    assert_eq!(
        compile_with_fake_clang(dir.path(), &["a", "B", "c"], &cache, &[]),
        (1, vec!["a".into(), "B".into(), "c".into()])
    );
    assert_eq!(
        compile_with_fake_clang(dir.path(), &["a"], &cache, &["-fno-inline".into()]).0,
        1
    );
}

#[test]
fn test_profile_compiles_never_use_the_cache() {
    let dir = TempDir::new("shard-pgo-cache-").unwrap();
    let cache = dir.path().join("cache");
    let flags = vec!["-fprofile-use=x.profdata".into()];
    assert_eq!(compile_with_fake_clang(dir.path(), &["a"], &cache, &flags).0, 1);
    assert_eq!(compile_with_fake_clang(dir.path(), &["a"], &cache, &flags).0, 1);
    assert!(!cache.exists());

    let gen_flags = vec!["-fprofile-generate=/tmp/raw".into()];
    assert_eq!(compile_with_fake_clang(dir.path(), &["a"], &cache, &gen_flags).0, 1);
    assert!(!cache.exists());
}

#[test]
fn test_profile_use_caches_by_profdata_contents_across_paths() {
    let dir = TempDir::new("shard-pgo-use-cache-").unwrap();
    let cache = dir.path().join("cache");
    let prof_a = dir.path().join("lane-a.profdata");
    let prof_b = dir.path().join("lane-b.profdata");
    fs::write(&prof_a, b"profdata-v1").unwrap();
    fs::write(&prof_b, b"profdata-v1").unwrap();

    let flags_a = vec![format!("-fprofile-use={}", prof_a.display())];
    let flags_b = vec![format!("-fprofile-use={}", prof_b.display())];

    // First compile populates cache.
    assert_eq!(compile_with_fake_clang(dir.path(), &["a", "b"], &cache, &flags_a).0, 2);
    // Identical profdata bytes at a different workspace path hit the cache (0 compiles).
    assert_eq!(compile_with_fake_clang(dir.path(), &["a", "b"], &cache, &flags_b).0, 0);
    // Updating profdata bytes at the same path invalidates the cache key.
    fs::write(&prof_b, b"profdata-v2").unwrap();
    assert_eq!(compile_with_fake_clang(dir.path(), &["a", "b"], &cache, &flags_b).0, 2);
}

const LIBRARY_IR: &str = concat!(
    "@k = private constant [2 x i8] c\"@w\"\n",
    "define internal i32 @\"m.w\"(i32 %x) {\n  ret i32 %x\n}\n",
    "define internal i32 @\"m.v\"(i32 %x) {\n  %y = call i32 @\"m.w\"(i32 %x)\n  ret i32 %y\n}\n",
    "define i32 @M.entry(i32 %x) {\n  %y = call i32 @\"m.v\"(i32 %x)\n  ret i32 %y\n}\n",
);

#[test]
fn test_local_functions_become_hidden_and_keep_their_callers() {
    let mut module = parse_module(LIBRARY_IR).unwrap();
    assert_eq!(promote_locals(&mut module, "t1"), 2);
    let text: String = module.functions.iter().map(|u| u.text.as_str()).collect();
    assert!(text.contains("define hidden i32 @\"m.w$t1\"(i32 %x)"));
    assert!(text.contains("call i32 @\"m.w$t1\"(i32 %x)"));
    assert!(text.contains("call i32 @\"m.v$t1\"(i32 %x)"));
    assert!(text.contains("define i32 @M.entry(i32 %x)"));
    assert!(!text.contains("internal"));
    assert!(module.globals[0].text.contains("c\"@w\""));
}

#[test]
fn test_a_promoted_worker_is_declared_and_not_copied() {
    let dir = TempDir::new("shard-promote-").unwrap();
    let path = dir.path().join("unit.ll");
    fs::write(&path, LIBRARY_IR).unwrap();
    let copied: Vec<String> = write_shards(&path, dir.path(), 4, "c", true, None)
        .unwrap()
        .into_iter()
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    let promoted: Vec<String> = write_shards(&path, dir.path(), 4, "p", true, Some("t1"))
        .unwrap()
        .into_iter()
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    let entry = copied.iter().find(|t| t.contains("define i32 @M.entry")).unwrap();
    assert_eq!(entry.matches("define internal").count(), 2);
    let w_count: usize = promoted
        .iter()
        .map(|t| t.matches("define hidden i32 @\"m.w$t1\"").count())
        .sum();
    let v_count: usize = promoted
        .iter()
        .map(|t| t.matches("define hidden i32 @\"m.v$t1\"").count())
        .sum();
    assert_eq!(w_count, 1);
    assert_eq!(v_count, 1);
}

#[test]
fn test_split_per_module_partitions_by_cinch_module_and_promotes_thread_local_globals() {
    assert_eq!(module_name_of("Cinch.Infer.check-expr"), "Cinch.Infer");
    assert_eq!(module_name_of("Cinch.Infer.check-expr#tail"), "Cinch.Infer");
    assert_eq!(module_name_of("Data.List.map@Int"), "Data.List");
    assert_eq!(module_name_of("Data.List.Cons"), "Data.List");
    assert_eq!(module_name_of("Main.main"), "Main");
    assert_eq!(module_name_of("main"), "Main");
    assert_eq!(module_name_of("__apply"), "Main");

    let ir = concat!(
        "target triple = \"x86_64-unknown-linux-gnu\"\n",
        "@cinch.tail.argv = internal thread_local global [8 x i64] zeroinitializer\n",
        "@msg = private constant [2 x i8] c\"hi\"\n",
        "define i64 @\"Data.Math.add\"(i64 %a, i64 %b) {\n",
        "  %p = getelementptr [8 x i64], ptr @cinch.tail.argv, i64 0, i64 0\n",
        "  store i64 %a, ptr %p\n",
        "  %s = add i64 %a, %b\n",
        "  ret i64 %s\n",
        "}\n",
        "define i64 @\"Main.main\"() {\n",
        "  %r = call i64 @\"Data.Math.add\"(i64 2, i64 3)\n",
        "  ret i64 %r\n",
        "}\n",
        "define i32 @main() {\n",
        "  %r = call i64 @\"Main.main\"()\n",
        "  %c = trunc i64 %r to i32\n",
        "  ret i32 %c\n",
        "}\n",
    );

    let per_mod = split_per_module(ir).unwrap();
    assert_eq!(
        per_mod.keys().cloned().collect::<Vec<_>>(),
        vec!["Data.Math".to_string(), "Main".to_string()]
    );
    let math_ir = &per_mod["Data.Math"];
    assert!(math_ir.contains("define i64 @\"Data.Math.add\""));
    assert!(!math_ir.contains("define i64 @\"Main.main\""));
    // Mutable internal thread_local global must be declared external, not duplicated.
    assert!(
        math_ir.contains("@cinch.tail.argv = external thread_local global [8 x i64]"),
        "expected external thread_local declaration in Data.Math:\n{math_ir}"
    );
    let main_ir = &per_mod["Main"];
    assert!(main_ir.contains("define i64 @\"Main.main\""));
    assert!(main_ir.contains("define i32 @main()"));
    assert!(main_ir.contains("declare i64 @\"Data.Math.add\"(i64 %a, i64 %b)"));
    assert!(
        main_ir.contains("@cinch.tail.argv = thread_local global [8 x i64] zeroinitializer"),
        "expected promoted external thread_local definition in Main:\n{main_ir}"
    );

    let dir = TempDir::new("per-mod-write-").unwrap();
    let written = write_per_module_text(ir, dir.path(), None).unwrap();
    assert_eq!(written.len(), 2);
    assert!(dir.path().join("Data.Math.ll").is_file());
    assert!(dir.path().join("Main.ll").is_file());
}
