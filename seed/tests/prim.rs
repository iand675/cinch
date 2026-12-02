//! `prim` declarations with inline target-IR bodies (primitive
//! operations and inline target IR specification sections 2-8): the
//! per-family bodies compile, containment validation names its
//! violations, the `clr`/`jvm` slots are reserved, and capability-scoped
//! body selection is recorded in the artifact manifest only (never in
//! the contract projection). Evidence is IR observation and manifest
//! observation (design/llvm-contract-attributes.md), never wiring
//! tests.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{self, check_sources, target_profile, DriverOptions, Mode};
use common::source_frontend::{check_sources_profile, run_source};
use std::path::PathBuf;

/// The `prim` acceptance fixture: one prim with `llvm` and `asm` bodies
/// carrying immediate parameters.
const BODIES: &str = include_str!("fixtures/prim/bodies.cinch");

/// The emitted LLVM IR of one checked source (every IR test carries a
/// `main`, which code generation requires).
fn ir_of(name: &str, src: &str) -> String {
    let program =
        check_sources(src, "<test>").unwrap_or_else(|e| panic!("{name}: check failed: {e}"));
    cinch::codegen::emit(&program).unwrap_or_else(|e| panic!("{name}: emit failed: {e}"))
}

/// The one line of `ir` defining one unit (`define ...`).
fn define_of(ir: &str, unit: &str) -> String {
    let quoted = format!("@\"{unit}\"(");
    ir.lines()
        .find(|l| l.starts_with("define ") && l.contains(&quoted))
        .unwrap_or_else(|| panic!("{unit}: no define in {ir}"))
        .to_string()
}

/// The body of one unit's define (its lines between `{` and `}`).
fn body_of(ir: &str, unit: &str) -> String {
    let quoted = format!("@\"{unit}\"(");
    let mut lines = ir.lines();
    while let Some(l) = lines.next() {
        if l.starts_with("define ") && l.contains(&quoted) {
            let mut body = String::new();
            for l in lines.by_ref() {
                if l == "}" {
                    return body;
                }
                body.push_str(l);
                body.push('\n');
            }
        }
    }
    panic!("{unit}: no body in {ir}")
}

/// Assert that checking the program fails with a message containing
/// `needle`.
fn expect_err(name: &str, src: &str, needle: &str) {
    match common::source_frontend::check_sources(src, name) {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

/// Assert that the Rust checker fails with a message containing
/// `needle`. The `uses` contract rule is the bootstrap compiler's own:
/// the self-hosted Cinch checker refuses a `uses` entry before it reaches
/// any shape rule, so the rule is asserted against the driver directly.
fn expect_err_driver(name: &str, src: &str, needle: &str) {
    match driver::check_sources(src, name) {
        Ok(_) => panic!("{name}: expected an error containing {needle:?}, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains(needle),
                "{name}: error {msg:?} does not contain {needle:?}"
            );
        }
    }
}

/// Write one source to a fresh temporary project and return its
/// directory.
fn write_project(name: &str, src: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch-prim-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project");
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    dir
}

/// The artifact manifest of one checked source under `profile`.
fn manifest_of(name: &str, src: &str, profile: &TargetProfile) -> String {
    let dir = write_project(name, src);
    common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, profile)
        .unwrap_or_else(|e| panic!("{name}: check run failed: {e}"));
    std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .unwrap_or_else(|e| panic!("{name}: manifest missing: {e}"))
}

// ------------------------------------- the bodies check and compile

#[test]
fn prim_with_llvm_and_asm_bodies_checks_and_compiles() {
    // The fixture checks, compiles and runs: the `llvm` body is the
    // artifact's selected body.
    let code = run_source(BODIES).expect("the prim compiles and runs");
    assert_eq!(code, 0);

    // IR observation: the immediate parameter carries `immarg` on the
    // unit it belongs to (LLVM admits the `immarg` parameter attribute
    // only on intrinsics, so the contract rides the unit as `!immarg`
    // metadata naming the immediate parameters; design/
    // llvm-contract-attributes.md).
    let ir = ir_of("bodies", BODIES);
    let llvm_define = define_of(&ir, "Main.add2.llvm");
    assert!(llvm_define.contains("immarg"), "{llvm_define}");
    assert!(body_of(&ir, "Main.add2.llvm").contains("add i32"), "{ir}");

    // The `asm` body carries `llvm.sideeffect`: the marker call keeping
    // it alive and the `sideeffect` inline-asm flag on the fragment.
    let asm_define = define_of(&ir, "Main.add2.asm");
    assert!(asm_define.contains("immarg"), "{asm_define}");
    let asm_body = body_of(&ir, "Main.add2.asm");
    assert!(asm_body.contains("llvm.sideeffect"), "{asm_body}");
    assert!(asm_body.contains("asm sideeffect"), "{asm_body}");
}

#[test]
fn intrinsic_families_migrate_onto_prim_bodies() {
    // The intrinsic migration path (section 7): an operation the closed
    // `PrimOp` set lowers by hand (`checkedAddI64` becomes
    // `llvm.sadd.with.overflow.i64`) is expressible as a `prim` with the
    // same inline body, so the intrinsic families move onto `prim`
    // declarations without a foreign call surface.
    let src = r#"
module Main where
  prim addWrap :: I64 -> I64 -> I64 where
    llvm {
      %o = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %0, i64 %1)
      %v = extractvalue { i64, i1 } %o, 0
      ret i64 %v
    }

  main :: Int
  main =
    if addWrap 40 2 == 42 then 0 else 1
"#;
    let code = run_source(src).expect("the prim reproduces the intrinsic's inline lowering");
    assert_eq!(code, 0);
}

#[test]
fn uses_contracts_declare_their_symbols_and_link() {
    // A fragment calls its external symbols directly, so the module states
    // the contract's machine signature and the calls resolve at link time
    // (primitive operations and inline target IR specification section 4).
    // The contract is the C ABI, not the marshalling shape of a `foreign
    // import`: `I64` crosses as `i64` here, and a `Unit` result as `void`.
    let src = r#"
module Main where
  prim allocRoundTrip :: I64 -> I64 where
    unsafe llvm {
      %p = call ptr @malloc(i64 %0)
      call void @free(ptr %p)
      ret i64 0
    } uses (malloc :: I64 -> I64), (free :: I64 -> Unit)

  main :: Int
  main = if allocRoundTrip 16 == 0 then 0 else 1
"#;
    let ir = ir_of("uses", src);
    assert!(
        ir.contains("declare i64 @\"malloc\"(i64)"),
        "the malloc contract is not declared: {ir}"
    );
    assert!(
        ir.contains("declare void @\"free\"(i64)"),
        "the free contract is not declared: {ir}"
    );
    let code = run_source(src).expect("the prim with uses compiles, links and runs");
    assert_eq!(code, 0);
}

#[test]
fn uses_entries_state_a_machine_abi() {
    // The declared shape has to match what a prim can hold: the fragment
    // calls the symbol directly, so a pointer or an aggregate would cross
    // unmarshalled (specification section 4).
    expect_err_driver(
        "uses-aggregate",
        r#"
module Main where
  prim bad :: U32 -> U32 where
    unsafe llvm {
      ret i32 %0
    } uses (takes :: Bytes -> U32)

  main :: Int
  main = 0
"#,
        "machine scalar",
    );
    expect_err_driver(
        "uses-result",
        r#"
module Main where
  prim bad :: U32 -> U32 where
    unsafe llvm {
      ret i32 %0
    } uses (takes :: U32 -> Bytes)

  main :: Int
  main = 0
"#,
        "machine scalar or `Unit`",
    );
}

// --------------------------------------------- containment validation

#[test]
fn escaping_body_fails_containment_naming_no_escape() {
    expect_err(
        "escape",
        r#"
module Main where
  prim leak :: U32 -> U32 where
    llvm {
      %v = call i32 @sneaky(i32 %0)
      ret i32 %v
    }

  main :: Int
  main = 0
"#,
        "no-escape",
    );
}

#[test]
fn extra_parameters_fail_containment_naming_signature_discipline() {
    expect_err(
        "extra-params",
        r#"
module Main where
  prim wide :: U32 -> U32 where
    llvm {
      define i32 @extra(i32 %x, i32 %y) {
        %s = add i32 %x, %y
        ret i32 %s
      }
      ret i32 %0
    }

  main :: Int
  main = 0
"#,
        "signature discipline",
    );
}

#[test]
fn unwinding_body_fails_containment_naming_no_unwind() {
    expect_err(
        "unwind",
        r#"
module Main where
  prim raises :: U32 -> U32 where
    llvm {
      %v = invoke i32 @f(i32 %0) to label %ok unwind label %bad
      ret i32 %v
    }

  main :: Int
  main = 0
"#,
        "no-unwind",
    );
}

#[test]
fn effectful_body_fails_containment_naming_effects() {
    expect_err(
        "effects",
        r#"
module Main where
  prim writes :: U32 -> U32 where
    llvm {
      store i32 %0, ptr %1
      ret i32 %0
    }

  main :: Int
  main = 0
"#,
        "determinism of effects",
    );
}

// ------------------------------------------------- reserved families

#[test]
fn clr_and_jvm_body_slots_are_reserved() {
    expect_err(
        "clr",
        r#"
module Main where
  prim net :: U32 -> U32 where
    clr {
      ldarg.0
    }

  main :: Int
  main = 0
"#,
        "reserved",
    );
    expect_err(
        "jvm",
        r#"
module Main where
  prim jit :: U32 -> U32 where
    jvm {
      iload 1
    }

  main :: Int
  main = 0
"#,
        "reserved",
    );
}

// -------------------------------------- capability-scoped selection

#[test]
fn capability_scoped_selection_is_manifest_only() {
    // Two `llvm` bodies distinguished only by their `when` condition:
    // the same contract, different instruction shapes. Which one runs
    // is selection: fixed per artifact, recorded in the manifest, and
    // never observable from the source.
    let src = r#"
module Main where
  prim pick :: U32 -> U32 where
    llvm {
      %s = add i32 1, %0
      ret i32 %s
    } when Available VecU32Target
    llvm {
      %s = add i32 %0, 1
      ret i32 %s
    }

  main :: Int
  main =
    if pick 41 == 42 then 0 else 1
"#;

    // The baseline rule: without the capability the baseline body is
    // the fallback, and the manifest names it.
    let baseline = manifest_of("pick-baseline", src, &TargetProfile::native());
    assert!(baseline.contains("\"condition\":null"), "{baseline}");
    assert!(baseline.contains("baseline"), "{baseline}");
    assert!(baseline.contains("\"family\":\"llvm\""), "{baseline}");

    // With the capability evidence the conditional body is selected,
    // and the manifest names the capability and why.
    let mut capped = TargetProfile::native();
    capped.required.push("VecU32Target".to_string());
    let cap = manifest_of("pick-cap", src, &capped);
    assert!(cap.contains("Available VecU32Target"), "{cap}");
    assert!(cap.contains("condition holds in the target profile"), "{cap}");

    // The two artifacts' IR shows the different bodies, while a source
    // probe cannot observe which body was chosen: both programs compute
    // the same result.
    let ir0 = ir_of("pick-baseline", src);
    assert!(body_of(&ir0, "Main.pick.llvm").contains("add i32 %0, 1"), "{ir0}");
    // The emitted IR is the observation, so this program comes from the
    // Rust frontend.
    let ir1_program = cinch::driver::check_sources_profile(src, "pick-cap", &capped)
        .expect("the capped artifact checks");
    let ir1 = cinch::codegen::emit(&ir1_program).expect("emit");
    assert!(body_of(&ir1, "Main.pick.llvm").contains("add i32 1, %0"), "{ir1}");
    assert_eq!(run_source(src).expect("baseline run"), 0);

    // Selection is representation: the contract projection carries no
    // family and no condition.
    let dir = write_project("pick-iface", src);
    common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &capped)
        .expect("check run");
    let iface =
        common::project_interface(&dir, "Main.cinch", "Main").to_json();
    assert!(!iface.contains("Available"), "{iface}");
    assert!(!iface.contains("VecU32Target"), "{iface}");
}

// ------------------------------------------- the tier identity rules

#[test]
fn justified_prim_records_its_law_identity() {
    // A body justified by a law method: the contract is the signature
    // plus the law identity (section 5), recorded in the manifest's
    // declared assumptions.
    let src = r#"
module Main where
  prim twice :: U32 -> U32 where
    llvm {
      %s = add i32 %0, %0
      ret i32 %s
    } justify TwiceLaws.twiceLaw

  signature TwiceLaws where
    law twiceLaw :: (x :: U32) -> Eq (twice x) (wrapping-add-u32 x x)

  main :: Int
  main =
    if twice 21 == 42 then 0 else 1
"#;
    let code = run_source(src).expect("the justified prim compiles and runs");
    assert_eq!(code, 0);
    let m = manifest_of("tier-justified", src, &TargetProfile::native());
    assert!(m.contains("\"tier\":\"justified\""), "{m}");
    assert!(m.contains("Main.twiceLaw"), "{m}");
    let interface = |source: &str| {
        common::source_frontend::check_source_interfaces(source, "justified-prim.cinch")
            .unwrap().into_iter().find(|iface| iface.module == "Main").unwrap()
    };
    let original = interface(src);
    assert!(original.assumptions.declared.iter().any(|law| law == "Main.twiceLaw"));
    assert!(original.assumptions.primitives.is_empty());
    let equivalent = src.replace("add i32 %0, %0", "shl i32 %0, 1");
    assert_eq!(original.iface_hash(), interface(&equivalent).iface_hash());
    let other_equation = src.replace("Eq (twice x)", "Eq (wrapping-add-u32 x x)");
    expect_err("wrong-primitive-law", &other_equation, "equation");
}

#[test]
fn assumed_prim_identity_is_the_body_hash() {
    // Without justification the body content is contract (section 5):
    // the assumed prim's identity is a body hash, recorded in the
    // assumption manifest and tagged with its selected family.
    let src = r#"
module Main where
  prim addB :: U32 -> U32 -> U32 where
    llvm {
      %s = add i32 %0, %1
      ret i32 %s
    }

  main :: Int
  main =
    if addB 40 2 == 42 then 0 else 1
"#;
    let m = manifest_of("tier-assumed", src, &TargetProfile::native());
    assert!(m.contains("\"tier\":\"assumed\""), "{m}");
    assert!(m.contains("prim:Main.addB#"), "{m}");
    assert!(m.contains("\"family\":\"llvm\""), "{m}");

    let with_intrinsic = src.replace(
        "module Main where",
        "module Main where\n  foreign import ccall \"cinch.prim.eqI64\" equal :: I64 -> I64 -> Bool",
    );
    let interface = |source: &str| {
        let interfaces = common::source_frontend::check_source_interfaces(source, "assumed-prim.cinch")
            .expect("the assumed primitive interface checks");
        interfaces.into_iter().find(|iface| iface.module == "Main").unwrap()
    };
    let original = interface(&with_intrinsic);
    let updated = interface(&with_intrinsic.replace("add i32", "sub i32"));
    let assumed = |iface: &cinch::interface::Iface| {
        assert!(iface.assumptions.primitives.iter().any(|id| id == "cinch.prim.eqI64"));
        iface.assumptions.primitives.iter().find(|id| id.starts_with("prim:Main.addB#"))
            .expect("the compiled interface keeps the assumed primitive identity")
            .clone()
    };
    assert_ne!(assumed(&original), assumed(&updated));
    assert_ne!(original.iface_hash(), updated.iface_hash());
}

/// The text of one unit's function attribute group (empty when the unit
/// carries no group).
fn attrs_of(ir: &str, unit: &str) -> String {
    let define = define_of(ir, unit);
    let Some((_, tail)) = define.split_once(" #") else {
        return String::new();
    };
    let n = tail
        .split_whitespace()
        .next()
        .expect("an attribute group number");
    let head = format!("attributes #{n} = {{ ");
    ir.lines()
        .find_map(|l| l.strip_prefix(&head).and_then(|r| r.strip_suffix(" }")))
        .unwrap_or_else(|| panic!("{unit}: attribute group #{n} missing in {ir}"))
        .to_string()
}

/// One checked source's manifest under an explicit profile.
fn manifest_profile(name: &str, src: &str, profile: &TargetProfile) -> String {
    manifest_of(name, src, profile)
}

// ---------------------------------- section 12: effect rows and unsafe

#[test]
fn pure_prim_calls_leave_evidence_intact_and_carry_memory_none() {
    // A prim with an empty effect row is proven pure by containment:
    // its calls leave mutable-location evidence intact, and a caller
    // through it keeps `memory(none)`.
    let src = r#"
module Main where
  prim bump :: U32 -> U32 where
    llvm {
      %s = add i32 %0, 1
      ret i32 %s
    }

  caller :: U32 -> U32
  caller x = bump x

  prog :: forall region. Mut region Nat -> Option (Fin 5)
  prog m =
    case decide (copyOut m < 5) of
      Yes bound ->
        let u = caller 7 in
        Some (Fin (copyOut m) bound)
      No _ -> None

  main :: Int
  main = 0
"#;
    common::source_frontend::check_sources(src, "pure-prim-evidence").expect("a pure prim call leaves evidence intact");
    let ir = ir_of("pure-prim-evidence", src);
    assert!(attrs_of(&ir, "Main.caller").contains("memory(none)"), "{ir}");
}

#[test]
fn effectful_prim_calls_invalidate_per_row() {
    // A prim whose row carries `Io` is effectful per its row, exactly
    // like any function with that row: its call invalidates
    // mutable-location evidence.
    expect_err(
        "io-prim",
        r#"
module Main where
  prim churn :: I64 ->{IO} I64 where
    llvm {
      ret i64 %0
    }

  prog :: forall region. Mut region Nat ->{IO} Option (Fin 5)
  prog m =
    case decide (copyOut m < 5) of
      Yes bound ->
        let u = churn 7 in
        Some (Fin (copyOut m) bound)
      No _ -> None

  main :: Int
  main = 0
"#,
        "stale evidence",
    );
}

#[test]
fn unsafe_pure_prim_records_its_assumption_and_stays_scan_gated() {
    // An `unsafe` body's declared row is trusted, not verified: the
    // trust is a visible assumption (the per-body identity), and the
    // scan-gated attributes stay gated (trust is recorded, the claim is
    // not free).
    let src = r#"
module Main where
  prim tick :: U32 -> U32 where
    unsafe asm {
      nop
    }

  main :: Int
  main = 0
"#;
    let m = manifest_of("unsafe-trust", src, &TargetProfile::native());
    assert!(m.contains("\"trust\":[") && m.contains("trusted not verified"), "{m}");
    assert!(m.contains("prim:Main.tick#"), "{m}");
    let i = m
        .find("\"declared\":[")
        .unwrap_or_else(|| panic!("declared assumptions: {m}"));
    let declared = &m[i..m[i..].find(']').map(|j| i + j).unwrap_or(m.len())];
    assert!(declared.contains("prim:Main.tick#"), "{declared}");
    let ir = ir_of("unsafe-trust", src);
    let attrs = attrs_of(&ir, "Main.tick.asm");
    assert!(!attrs.contains("willreturn") && !attrs.contains("nofree"), "{attrs}");
}

#[test]
fn containment_rejects_a_pure_row_with_stores_even_unsafe() {
    // Visible effects are rejected even under `unsafe`: trust covers
    // only what containment cannot see.
    expect_err(
        "unsafe-stores",
        r#"
module Main where
  prim writes :: U32 -> U32 where
    unsafe llvm {
      store i32 %0, ptr %1
      ret i32 %0
    }

  main :: Int
  main = 0
"#,
        "determinism of effects",
    );
}

#[test]
fn memory_intrinsic_containment_requires_exact_abi_and_checked_effects() {
    let fill = "call void @llvm.memset.p0.i64(ptr %p, i8 %1, i64 %2, i1 false)";
    let copy = "call void @llvm.memmove.p0.p0.i64(ptr %p, ptr %p, i64 %2, i1 false)";
    let source = |body: &str, trust: &str, row: &str| format!(
        "module Main where\n  prim memory :: I64 -> U8 -> U64 ->{row} I64 where\n    {trust}llvm {{\n      %p = inttoptr i64 %0 to ptr\n      {body}\n      ret i64 1\n    }}\n  main :: Int\n  main = 0\n"
    );
    for call in [fill, copy] {
        let accepted = source(call, "unsafe ", "{MVar}");
        common::source_frontend::check_sources(&accepted, "memory-intrinsic")
            .expect("exact unsafe effectful memory call checks");
        let ir = ir_of("memory-intrinsic", &accepted);
        let declaration = if call == fill {
            "declare void @llvm.memset.p0.i64("
        } else {
            "declare void @llvm.memmove.p0.p0.i64(ptr writeonly, ptr readonly, i64, i1 immarg)"
        };
        assert!(ir.contains(declaration), "{ir}");
        for (trust, row) in [("unsafe ", ""), ("", "{MVar}")] {
            expect_err("memory-intrinsic-effects", &source(call, trust, row), "containment");
        }
        for malformed in [
            call.replace("call void", "%bad = call i64"),
            call.replace("i64 %2", "i32 %2"),
            call.replace(", i1 false", ""),
            call.replace("i1 false", "i1 true"),
            call.replace("i1 false)", "i1 false,)"),
            call.replace("i1 false", "i1 1"),
            call.replace("i1 false", "i1 %3"),
            call.replace(".i64(", ".i128("),
            call.replace(".p0.", ".p9."),
        ] {
            expect_err("memory-intrinsic-abi", &source(&malformed, "unsafe ", "{MVar}"), "containment");
        }
    }
}

#[test]
fn unverifiable_bodies_without_unsafe_are_rejected() {
    // Nothing is silently trusted: an `asm` template declares its row
    // under `unsafe` or it does not compile.
    expect_err(
        "asm-trust-required",
        r#"
module Main where
  prim silent :: U32 -> U32 where
    asm {
      nop
    }

  main :: Int
  main = 0
"#,
        "mark it `unsafe`",
    );
}

// ------------------------------ section 13: target-gated body selection

/// A target profile for one triple with its components set by hand. A
/// body's `when` atoms read these fields, so a test states exactly what
/// the compile target is instead of inheriting the host's os or arch
/// (which is the difference between reading a target and reading the
/// build machine).
fn profile_for(triple: &str, os: &str, arch: &str, libc: &str, word_size: u32) -> TargetProfile {
    let mut profile = TargetProfile::native();
    profile.name = triple.to_string();
    profile.triple = triple.to_string();
    profile.os = os.to_string();
    profile.arch = arch.to_string();
    profile.libc = libc.to_string();
    profile.word_size = word_size;
    profile
}

/// The emitted LLVM IR of one checked source under an explicit profile.
fn ir_profile(name: &str, src: &str, profile: &TargetProfile) -> String {
    // An IR observation needs the checked program itself, so it reads the
    // Rust frontend; every check a caller only observes the outcome of
    // goes through the selected frontend.
    let program = cinch::driver::check_sources_profile(src, name, profile)
        .unwrap_or_else(|e| panic!("{name}: check failed: {e}"));
    cinch::codegen::emit(&program).unwrap_or_else(|e| panic!("{name}: emit failed: {e}"))
}

/// Checking one source under an explicit profile fails with a message
/// containing `needle` (and every `also` needle).
fn expect_err_profile(
    name: &str,
    src: &str,
    profile: &TargetProfile,
    needle: &str,
    also: &[&str],
) -> String {
    let diagnostic = check_sources_profile(src, name, profile).err()
        .unwrap_or_else(|| {
            panic!("{name}: expected an error containing {needle:?}, but it checked")
        });
    let msg = diagnostic.to_string();
    assert!(msg.contains(needle), "{name}: {msg:?} does not contain {needle:?}");
    for extra in also {
        assert!(msg.contains(extra), "{name}: {msg:?} does not contain {extra:?}");
    }
    msg
}

/// The `x86_64-unknown-linux-gnu` profile: a GNU/Linux target whose every
/// component is stated, built by hand rather than taken from the host.
fn linux_x86_64() -> TargetProfile {
    profile_for("x86_64-unknown-linux-gnu", "linux", "x86_64", "glibc", 64)
}

#[test]
fn embedded_register_assembly_requires_explicit_trust_even_when_unselected() {
    let src = r#"module Main where
  prim probe :: U32 -> U32 where
    llvm {
      %regs = call { i32, i32, i32, i32 } asm "cpuid", "={ax},={bx},={cx},={dx},{ax},{cx}"(i32 1, i32 0)
      %out = extractvalue { i32, i32, i32, i32 } %regs, 2
      ret i32 %out
    } when arch never-selected
    llvm { ret i32 %0 }

  main :: Int
  main = 0
"#;
    expect_err("untrusted-asm", src, "unsafe");
    common::source_frontend::check_sources(&src.replacen("llvm {", "unsafe llvm {", 1), "trusted-asm")
        .expect("the explicitly trusted register call checks");
}

#[test]
fn llvm_body_guards_follow_the_requested_target() {
    let source = r#"module Main where
  foreign import ccall "cinch.prim.eqU32" same-word :: U32 -> U32 -> Bool
  prim guarded :: U32 -> U32 where
    llvm { ret i32 101 } when os linux when arch aarch64
    llvm { ret i32 202 }
    llvm { ret i32 303 } when arch x86_64 when os linux

  main :: Int
  main = if same-word (guarded 0) 101 then 0 else 1
"#;
    for (triple, portable, selected) in [
        ("aarch64-unknown-linux-gnu", false, 101),
        ("aarch64-unknown-linux-gnu", true, 202),
        ("aarch64-apple-darwin", false, 202),
        ("x86_64-unknown-linux-gnu", false, 303),
        ("x86_64-unknown-linux-gnu", true, 202),
    ] {
        let mut profile = target_profile(&DriverOptions {
            target: Some(triple.into()),
            ..Default::default()
        }).unwrap();
        if portable { profile.arch = "portable".into(); }
        let ir = common::source_frontend::emit_ir_profile(source, &profile)
            .unwrap_or_else(|error| panic!("{triple}: {error}"));
        assert!(ir.lines().any(|line| line == format!(r#"target triple = "{triple}""#)), "{triple}");
        for marker in [101, 202, 303] {
            let instruction = format!("ret i32 {marker}");
            assert_eq!(ir.lines().any(|line| line.trim() == instruction), marker == selected,
                "{triple}: unexpected selection for {marker}");
        }
    }
}

#[test]
fn the_selected_assembly_worker_returns_its_machine_value() {
    let source = r#"module Main where
  prim advance :: U32 -> U32 where
    llvm {
      ret i32 %0
    }
    unsafe asm {
      leal 1($1), $0
    } when arch x86_64

  main :: Int
  main = if advance 41 == 42 then 42 else 41
"#;
    let expected = if cfg!(target_arch = "x86_64") { 42 } else { 41 };
    assert_eq!(run_source(source).unwrap(), expected);
}

#[test]
fn platform_gated_asm_bodies_select_per_arch() {
    // The canonical shape: a portable `llvm` baseline beside per-arch
    // `asm` bodies. Selection is manifest-only with the platform in the
    // body row's reason; a source probe cannot observe the choice.
    let src = r#"
module Main where
  prim pop :: U32 -> U32 where
    unsafe asm {
      popcnt
    } when arch x86_64 immarg 0
    unsafe asm {
      cnt
    } immarg 0 when arch aarch64
    llvm {
      ret i32 %0
    }

  main :: Int
  main =
    if pop 3 == 0 then 0 else 0
"#;
    let x86 = profile_for("x86_64-unknown-linux-gnu", "linux", "x86_64", "glibc", 64);
    let arm = profile_for("aarch64-unknown-linux-gnu", "linux", "aarch64", "glibc", 64);
    let other = profile_for("riscv64-unknown-linux-gnu", "linux", "riscv64", "glibc", 64);

    // x86_64: the matching `asm` body wins, and the manifest names the
    // platform.
    let mx = manifest_profile("pop-x86", src, &x86);
    assert!(mx.contains("arch x86_64"), "{mx}");
    assert!(mx.contains("condition holds in the target profile"), "{mx}");
    let irx = ir_profile("pop-x86", src, &x86);
    assert!(body_of(&irx, "Main.pop.asm").contains("popcnt"), "{irx}");
    assert!(define_of(&irx, "Main.pop.asm").contains("!immarg"));
    assert!(!body_of(&irx, "Main.pop.asm").contains(" cnt"), "{irx}");

    // aarch64: the other conditional wins.
    let ma = manifest_profile("pop-arm", src, &arm);
    assert!(ma.contains("arch aarch64"), "{ma}");
    let ira = ir_profile("pop-arm", src, &arm);
    assert!(body_of(&ira, "Main.pop.asm").contains("cnt"), "{ira}");
    assert!(define_of(&ira, "Main.pop.asm").contains("!immarg"));
    assert!(!body_of(&ira, "Main.pop.asm").contains("popcnt"), "{ira}");

    // A third architecture: no condition matches, so the portable `llvm`
    // baseline is the fallback and no `asm` unit is emitted.
    let mo = manifest_profile("pop-other", src, &other);
    assert!(mo.contains("baseline"), "{mo}");
    assert!(!mo.contains("arch x86_64\\\""), "{mo}");
    let iro = ir_profile("pop-other", src, &other);
    assert!(body_of(&iro, "Main.pop.llvm").contains("ret i32"), "{iro}");
    assert!(!iro.contains("Main.pop.asm"), "{iro}");

    // Selection is representation: the contract projection carries no
    // platform, and the program's behavior does not depend on the body
    // chosen.
    let dir = write_project("pop-iface", src);
    common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &x86)
        .expect("check run");
    let iface = common::project_interface(&dir, "Main.cinch", "Main").to_json();
    assert!(!iface.contains("x86_64") && !iface.contains("arch "), "{iface}");
}

#[test]
fn os_gated_bodies_select_the_target_os() {
    // Two bodies gated on the operating system, both `asm`. The profiles
    // are stated by hand, so this fails if a condition reads the build
    // host (this host is darwin) instead of the compile target.
    let src = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      linuxmarker
    } when os linux
    unsafe asm {
      darwinmarker
    } when os darwin

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let linux = linux_x86_64();
    let darwin = profile_for("aarch64-apple-darwin", "darwin", "aarch64", "libSystem", 64);

    let mlin = manifest_profile("os-linux", src, &linux);
    assert!(mlin.contains("os linux"), "{mlin}");
    assert!(mlin.contains("condition holds in the target profile"), "{mlin}");
    let irlin = ir_profile("os-linux", src, &linux);
    assert!(body_of(&irlin, "Main.probe.asm").contains("linuxmarker"), "{irlin}");
    assert!(!body_of(&irlin, "Main.probe.asm").contains("darwinmarker"), "{irlin}");

    let mdar = manifest_profile("os-darwin", src, &darwin);
    assert!(mdar.contains("os darwin"), "{mdar}");
    let irdar = ir_profile("os-darwin", src, &darwin);
    assert!(body_of(&irdar, "Main.probe.asm").contains("darwinmarker"), "{irdar}");
    assert!(!body_of(&irdar, "Main.probe.asm").contains("linuxmarker"), "{irdar}");
}

#[test]
fn the_driver_target_names_the_body_that_compiles() {
    // The same selection through the driver's own target option: naming
    // `x86_64-unknown-linux-gnu` on a Darwin machine compiles the Linux
    // body and not the Darwin one, which is the cross-compilation shape
    // the syscall layer needs and the whole point of reading a target
    // profile rather than the host.
    let src = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      linuxmarker
    } when os linux
    unsafe asm {
      darwinmarker
    } when os darwin

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let options = |target: &str| DriverOptions {
        target: Some(target.to_string()),
        ..DriverOptions::default()
    };
    let linux = target_profile(&options("x86_64-unknown-linux-gnu"))
        .expect("the cross target's profile");
    assert_eq!(linux.os, "linux");
    assert_eq!(linux.arch, "x86_64");
    let irlin = ir_profile("driver-linux", src, &linux);
    assert!(body_of(&irlin, "Main.probe.asm").contains("linuxmarker"), "{irlin}");
    assert!(!irlin.contains("darwinmarker"), "{irlin}");

    let darwin = target_profile(&options("aarch64-apple-darwin"))
        .expect("the host target's profile");
    assert_eq!(darwin.os, "darwin");
    let irdar = ir_profile("driver-darwin", src, &darwin);
    assert!(body_of(&irdar, "Main.probe.asm").contains("darwinmarker"), "{irdar}");
    assert!(!irdar.contains("linuxmarker"), "{irdar}");
}

#[test]
fn word_size_gated_bodies_select_the_target_width() {
    // `word-size` reads the profile's `Usize`/`Isize` width, not the
    // host's: a 32-bit target takes the narrow body on this 64-bit
    // machine.
    let src = r#"
module Main where
  prim word :: U32 -> U32 where
    unsafe asm {
      narrowmarker
    } when word-size 32
    unsafe asm {
      widemarker
    } when word-size 64

  main :: Int
  main =
    if word 3 == 0 then 0 else 0
"#;
    let narrow = profile_for("i686-unknown-linux-gnu", "linux", "x86", "glibc", 32);
    let wide = linux_x86_64();

    let mn = manifest_profile("word-32", src, &narrow);
    assert!(mn.contains("word-size 32"), "{mn}");
    let irn = ir_profile("word-32", src, &narrow);
    assert!(body_of(&irn, "Main.word.asm").contains("narrowmarker"), "{irn}");
    assert!(!body_of(&irn, "Main.word.asm").contains("widemarker"), "{irn}");

    let mw = manifest_profile("word-64", src, &wide);
    assert!(mw.contains("word-size 64"), "{mw}");
    let irw = ir_profile("word-64", src, &wide);
    assert!(body_of(&irw, "Main.word.asm").contains("widemarker"), "{irw}");
    assert!(!body_of(&irw, "Main.word.asm").contains("narrowmarker"), "{irw}");
}

#[test]
fn a_negated_atom_holds_where_the_target_is_not_that_os() {
    // `not (os windows)` is the negation of the atom, so the two bodies
    // partition the targets: Windows takes the first, everything else
    // the second.
    let src = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      windowsmarker
    } when os windows
    unsafe asm {
      portablemarker
    } when not (os windows)

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let linux = linux_x86_64();
    let windows = profile_for("x86_64-pc-windows-msvc", "windows", "x86_64", "msvcrt", 64);

    let mlin = manifest_profile("not-windows-linux", src, &linux);
    assert!(mlin.contains("not (os windows)"), "{mlin}");
    let irlin = ir_profile("not-windows-linux", src, &linux);
    assert!(body_of(&irlin, "Main.probe.asm").contains("portablemarker"), "{irlin}");
    assert!(!body_of(&irlin, "Main.probe.asm").contains("windowsmarker"), "{irlin}");

    let mwin = manifest_profile("not-windows-win", src, &windows);
    assert!(mwin.contains("os windows"), "{mwin}");
    let irwin = ir_profile("not-windows-win", src, &windows);
    assert!(body_of(&irwin, "Main.probe.asm").contains("windowsmarker"), "{irwin}");
    assert!(!body_of(&irwin, "Main.probe.asm").contains("portablemarker"), "{irwin}");

    // The negated atom alone, with no other body, is unsatisfiable on the
    // target it negates: the refusal names the negated clause.
    let only_negated = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      portablemarker
    } when not (os windows)

  main :: Int
  main = 0
"#;
    expect_err_profile(
        "not-windows-alone",
        only_negated,
        &windows,
        "not (os windows)",
        &["the target's os is `windows`"],
    );
}

#[test]
fn clauses_on_one_body_are_a_conjunction() {
    // Two clauses on one body, both required. Reading either clause alone
    // (or reading them as a disjunction) would select the `asm` body on
    // one of the two profiles that must fall back to the baseline.
    let src = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      linuxarmmarker
    } when os linux when arch aarch64
    llvm {
      ret i32 %0
    }

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let linux_arm = profile_for("aarch64-unknown-linux-gnu", "linux", "aarch64", "glibc", 64);
    let linux_x86 = linux_x86_64();
    let darwin_arm = profile_for("aarch64-apple-darwin", "darwin", "aarch64", "libSystem", 64);

    // Both atoms hold: the conditional body wins and the manifest renders
    // the conjunction.
    let mb = manifest_profile("conj-arm-linux", src, &linux_arm);
    assert!(mb.contains("os linux and arch aarch64"), "{mb}");
    let irb = ir_profile("conj-arm-linux", src, &linux_arm);
    assert!(body_of(&irb, "Main.probe.asm").contains("linuxarmmarker"), "{irb}");

    // The os alone: the arch clause does not hold, so the baseline is the
    // fallback.
    let mx = manifest_profile("conj-x86-linux", src, &linux_x86);
    assert!(mx.contains("baseline"), "{mx}");
    let irx = ir_profile("conj-x86-linux", src, &linux_x86);
    assert!(!irx.contains("Main.probe.asm"), "{irx}");

    // The arch alone: the os clause does not hold either.
    let md = manifest_profile("conj-arm-darwin", src, &darwin_arm);
    assert!(md.contains("baseline"), "{md}");
    let ird = ir_profile("conj-arm-darwin", src, &darwin_arm);
    assert!(!ird.contains("Main.probe.asm"), "{ird}");
}

#[test]
fn a_condition_no_body_satisfies_names_the_atom() {
    // The refusal is honest: it names the atom that failed, what the
    // target is instead, and the whole vocabulary, so a mistyped or
    // unsatisfiable condition is not confused with a missing body.
    let source = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      windowsmarker
    } when os windows

  main :: Int
  main = 0
"#;
    let msg = expect_err_profile(
        "no-body-platform",
        source,
        &linux_x86_64(),
        "no body applies",
        &[
            "os windows",
            "the target's os is `linux`",
            "x86_64-unknown-linux-gnu",
            "Available <capability>",
            "arch <name>",
            "os <name>",
            "libc <name>",
            "endian <little|big>",
            "word-size <bits>",
            "target <triple>",
            "not (<atom>)",
        ],
    );
    assert!(msg.contains("the `asm` body's `when os windows`"), "{msg}");

    // A capability atom fails differently: it names the evidence the
    // profile does carry, so a missing capability reads as a capability
    // answer rather than a platform mismatch.
    let capability_source = r#"
module Main where
  prim probe :: U32 -> U32 where
    llvm {
      ret i32 %0
    } when Available VecU32Target

  main :: Int
  main = 0
"#;
    let mut profile = linux_x86_64();
    profile.required.clear();
    profile.features.clear();
    expect_err_profile(
        "no-body-capability",
        capability_source,
        &profile,
        "Available VecU32Target",
        &["the target profile carries no capability evidence"],
    );
    profile.required.push("SomeOtherCapability".to_string());
    expect_err_profile(
        "no-body-capability-listed",
        capability_source,
        &profile,
        "the target profile carries SomeOtherCapability",
        &[],
    );
}

#[test]
fn conditional_only_prims_reject_naming_the_missing_platform() {
    // The reject-or-select rule (section 13): a conditional-only prim
    // whose conditions do not match rejects, naming the platform.
    let source = r#"
module Main where
  prim pop :: U32 -> U32 where
    unsafe asm {
      popcnt
    } when arch x86_64

  main :: Int
  main = 0
"#;
    let arm = profile_for("aarch64-unknown-linux-gnu", "linux", "aarch64", "glibc", 64);
    expect_err_profile("pop-missing", source, &arm, "arch x86_64", &["the target's arch is `aarch64`"]);

    let x86 = linux_x86_64();
    check_sources_profile(source, "pop-present", &x86)
        .expect("the same primitive has a body on x86_64");
}

#[test]
fn every_atom_and_negation_read_the_target_profile() {
    // The atoms that no other case pins: `libc`, `endian`, `target`, and
    // the negated forms of the remaining atoms. Each body is the only one
    // in its family, so a wrong evaluation rejects instead of picking a
    // baseline.
    let src = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      gnu
    } when libc glibc when endian little when target x86_64-unknown-linux-gnu
    unsafe asm {
      musl
    } when libc musl

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let linux = linux_x86_64();
    let irlin = ir_profile("atoms-linux", src, &linux);
    assert!(body_of(&irlin, "Main.probe.asm").contains("gnu"), "{irlin}");
    assert!(!body_of(&irlin, "Main.probe.asm").contains("musl"), "{irlin}");

    let musl = profile_for("x86_64-unknown-linux-musl", "linux", "x86_64", "musl", 64);
    let irmusl = ir_profile("atoms-musl", src, &musl);
    assert!(body_of(&irmusl, "Main.probe.asm").contains("musl"), "{irmusl}");
    assert!(!body_of(&irmusl, "Main.probe.asm").contains("gnu"), "{irmusl}");

    // A big-endian target takes the negated endian atom, and a mismatched
    // triple is refused by name.
    let negated = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      littleendian
    } when not (endian big)
    unsafe asm {
      bigendian
    } when endian big

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let irle = ir_profile("endian-little", negated, &linux);
    assert!(body_of(&irle, "Main.probe.asm").contains("littleendian"), "{irle}");
    let mut big = linux_x86_64();
    big.endian = "big".to_string();
    let irbe = ir_profile("endian-big", negated, &big);
    assert!(body_of(&irbe, "Main.probe.asm").contains("bigendian"), "{irbe}");

    let wrong_triple = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      exact
    } when target aarch64-apple-darwin

  main :: Int
  main = 0
"#;
    expect_err_profile(
        "atoms-wrong-triple",
        wrong_triple,
        &linux,
        "target aarch64-apple-darwin",
        &["the target's triple is `x86_64-unknown-linux-gnu`"],
    );

    // The `target` atom is a declaration keyword in the rest of the
    // grammar, so its clause spelling is pinned here, negated and as a
    // body's last clause.
    let negated_triple = r#"
module Main where
  prim probe :: U32 -> U32 where
    unsafe asm {
      nottriplemarker
    } when not (target aarch64-apple-darwin)
    unsafe asm {
      exacttriplemarker
    } when target aarch64-apple-darwin

  main :: Int
  main =
    if probe 3 == 0 then 0 else 0
"#;
    let irnot = ir_profile("triple-not-darwin", negated_triple, &linux);
    assert!(body_of(&irnot, "Main.probe.asm").contains("nottriplemarker"), "{irnot}");
    assert!(!body_of(&irnot, "Main.probe.asm").contains("exacttriplemarker"), "{irnot}");
    let darwin = profile_for("aarch64-apple-darwin", "darwin", "aarch64", "libSystem", 64);
    let irtriple = ir_profile("triple-darwin", negated_triple, &darwin);
    assert!(body_of(&irtriple, "Main.probe.asm").contains("exacttriplemarker"), "{irtriple}");
    assert!(!body_of(&irtriple, "Main.probe.asm").contains("nottriplemarker"), "{irtriple}");
}

#[test]
fn verified_prim_with_source_spec_emits_receipts_and_preserves_iface_hash() {
    let src = r#"
module Main where
  spec twice-spec :: U32 -> U32
  twice-spec x = wrapping-add-u32 x x

  prim twice :: U32 -> U32 spec twice-spec where
    llvm {
      %s = add i32 %0, %0
      ret i32 %s
    } justify verify

  main :: Int
  main =
    if twice 21 == 42 then 0 else 1
"#;
    let code = run_source(src).expect("the formally verified prim compiles and runs");
    assert_eq!(code, 0);

    let m = manifest_of("tier-verified", src, &TargetProfile::native());
    assert!(m.contains("\"tier\":\"verified\""), "{m}");
    assert!(m.contains("\"evidence_format\":\"lrat/v1\""), "{m}");
    assert!(m.contains("\"checker_id\":\"cinch-kernel-lrat@1\""), "{m}");
    assert!(m.contains("Main.twice-spec#"), "{m}");

    let interface = |source: &str| {
        common::source_frontend::check_source_interfaces(source, "verified-prim.cinch")
            .unwrap()
            .into_iter()
            .find(|iface| iface.module == "Main")
            .unwrap()
    };
    let original = interface(src);
    // Formally verified prims carry zero assumed body hashes or unproved laws.
    assert!(original.assumptions.primitives.is_empty(), "{:?}", original.assumptions);
    assert!(original.assumptions.declared.is_empty(), "{:?}", original.assumptions);
    assert_eq!(original.prim_proofs.len(), 1);
    assert_eq!(original.prim_proofs[0].name, "twice");
    assert_eq!(original.prim_proofs[0].tier, "kernel-cert");

    // Replacing the LLVM body with a different, formally equivalent implementation
    // (`shl i32 %0, 1`) keeps the exact same `.cinchif` contract `iface_hash`!
    let equivalent = src.replace("add i32 %0, %0", "shl i32 %0, 1");
    assert_eq!(original.iface_hash(), interface(&equivalent).iface_hash());

    // Replacing the LLVM body with a non-equivalent implementation fails at compile
    // time with a concrete counterexample!
    let broken = src.replace("add i32 %0, %0", "add i32 %0, 1");
    expect_err("broken-verified-prim", &broken, "failed formal verification");
}

#[test]
fn verified_prim_jpl_profile_rejects_compiled_lrat_tier() {
    let compiled_in_jpl = r#"
#[profile("jpl")]
module Main where
  spec id-spec :: U32 -> U32
  id-spec x = x

  prim id-u32 :: U32 -> U32 spec id-spec where
    llvm {
      ret i32 %0
    } justify verify-compiled-lrat

  main :: Int
  main = case 2 + 2 of
    n -> case decide (n < 5) of
      Yes _ -> case decide (n < 3) of
        Yes _ -> 1
        No _ -> if id-u32 7 == 7 then 0 else 1
      No _ -> 1
"#;
    expect_err("jpl-rejects-compiled-cert", compiled_in_jpl, "rejected by policy");

    let kernel_in_jpl = compiled_in_jpl.replace("verify-compiled-lrat", "verify");
    let code = run_source(&kernel_in_jpl).expect("kernel-cert is admitted under #[profile(\"jpl\")]");
    assert_eq!(code, 0);
}

#[test]
fn lax_and_off_prim_verify_modes_relax_prereqs_honestly() {
    use cinch::prim_verify::PrimVerifyMode;

    // 1. Lax mode admits `verify-compiled-lrat` even inside a `#[profile("jpl")]`
    // module and records `compiled-cert` + `prim_verify: "lax"` honestly.
    let compiled_in_jpl = r#"
#[profile("jpl")]
module Main where
  spec id-spec :: U32 -> U32
  id-spec x = x

  prim id-u32 :: U32 -> U32 spec id-spec where
    llvm {
      ret i32 %0
    } justify verify-compiled-lrat

  main :: Int
  main = case 2 + 2 of
    n -> case decide (n < 5) of
      Yes _ -> case decide (n < 3) of
        Yes _ -> 1
        No _ -> if id-u32 7 == 7 then 0 else 1
      No _ -> 1
"#;
    let lax_profile = TargetProfile {
        prim_verify: PrimVerifyMode::Lax,
        ..TargetProfile::native()
    };
    let m_jpl_lax = manifest_of("jpl-lax-compiled", compiled_in_jpl, &lax_profile);
    assert!(m_jpl_lax.contains("\"prim_verify\":\"lax\""), "{m_jpl_lax}");
    assert!(m_jpl_lax.contains("\"tier\":\"verified\""), "{m_jpl_lax}");
    assert!(m_jpl_lax.contains("\"tier\":\"compiled-cert\""), "{m_jpl_lax}");

    // 2. Lax mode downgrades unproved prerequisites (e.g. a float prim when no
    // external SMT solver is available) to an explicit `assumed` receipt rather
    // than failing compilation OR falsely stamping `verified` in `.cinchif`.
    let float_prim = r#"
module Main where
  prim add-f64-local :: F64 -> F64 -> F64 where
    llvm {
      %r = fadd double %0, %1
      ret double %r
    } justify verify

  main :: Int
  main = 0
"#;
    // In default mode (without an SMT solver), this fails as unverified unless a
    // solver is installed; in lax mode it ALWAYS compiles cleanly and records
    // either a real SMT receipt or an explicit `cinch-lax-bypass@1` assumed receipt.
    let m_float_lax = manifest_of("float-lax", float_prim, &lax_profile);
    assert!(m_float_lax.contains("\"prim_verify\":\"lax\""), "{m_float_lax}");
    assert!(
        m_float_lax.contains("cinch-lax-bypass@1") || m_float_lax.contains("\"tier\":\"smt-verified\""),
        "{m_float_lax}"
    );
    if m_float_lax.contains("cinch-lax-bypass@1") {
        // Honest downgrade: prim tier is `assumed`, never forged `verified`.
        assert!(m_float_lax.contains("\"tier\":\"assumed\""), "{m_float_lax}");
        assert!(m_float_lax.contains("prim:Main.add-f64-local#"), "{m_float_lax}");
    }

    // 3. Lax mode STILL rejects an actively disproved broken LLVM body!
    let broken = r#"
module Main where
  spec twice-spec :: U32 -> U32
  twice-spec x = wrapping-add-u32 x x

  prim twice :: U32 -> U32 spec twice-spec where
    llvm {
      %r = add i32 %0, 1
      ret i32 %r
    } justify verify

  main :: Int
  main = 0
"#;
    expect_err_profile(
        "lax-still-catches-counterexample",
        broken,
        &lax_profile,
        "failed formal verification",
        &[],
    );

    // 4. `off` mode skips provers completely and records `cinch-verify-off@1`
    // with `tier: "assumed"` honestly in the manifest.
    let off_profile = TargetProfile {
        prim_verify: PrimVerifyMode::Off,
        ..TargetProfile::native()
    };
    let m_off = manifest_of("verify-off", broken, &off_profile);
    assert!(m_off.contains("\"prim_verify\":\"off\""), "{m_off}");
    assert!(m_off.contains("\"tier\":\"assumed\""), "{m_off}");
    assert!(m_off.contains("cinch-verify-off@1"), "{m_off}");
}

#[test]
fn verified_prim_return_refinements_flow_to_solver_and_prelude_has_zero_scalar_unsafe() {
    // 1. Return refinements declared on `prim` (such as `count-ones-u8 :: U8 -> refined (0 <= r && r <= 8) U32`
    //    and `u8-to-u128 :: (x :: U8) -> refined (0 <= r && r <= 255 && r == x) U128`) flow directly into
    //    Cinch's refinement solver without any hand-coded `prim_result_promise` entry!
    let src = r#"
module Main where
  import Data.Wide

  take-bit-count :: refined (0 <= r && r <= 8) U32 -> U32
  take-bit-count n = n

  take-byte-wide :: refined (0 <= r && r <= 255) U128 -> U128
  take-byte-wide n = n

  main :: Int
  main =
    let c = take-bit-count (count-ones-u8 170) in
    let w = take-byte-wide (u8-to-u128 42) in
    if c == 4 && w == 42 then 0 else 1
"#;
    let code = run_source(src).expect("prim-return-refinements should run");
    assert_eq!(code, 0);

    // 2. Calling `raw-sdiv-i64` without discharging `b /= 0 && Not (a == MIN && b == -1)` is rejected,
    //    while guarding via `decide` discharges it cleanly (and `checked-div-i64` / `checked-div-i128` work).
    let bad_sdiv = r#"
module Main where
  import Prim.Machine

  bad :: I64 -> I64 -> I64
  bad a b = raw-sdiv-i64 a b

  main :: Int
  main = 0
"#;
    expect_err("raw-sdiv-unguarded", bad_sdiv, "refinement");

    let good_sdiv = r#"
module Main where
  import Data.Wide

  check-i128 :: Int
  check-i128 = case checked-div-i128 (-170141183460469231731687303715884105728) (-1) of
    Some _ -> 1
    None -> case checked-div-i128 100 (-4) of
      Some q128 -> if q128 == -25 then 0 else 1
      None -> 1

  main :: Int
  main =
    case checked-div-i64 (-9223372036854775808) (-1) of
      Some _ -> 1
      None -> case checked-div-i64 42 (-6) of
        Some q -> if q == -7 then check-i128 else 1
        None -> 1
"#;
    let code2 = run_source(good_sdiv).expect("checked-sdiv-i64-and-i128 should run");
    assert_eq!(code2, 0);

    // 3. Zero `unsafe llvm` prim bodies remain in `Prim/Machine.cinch` or `Data/Wide.cinch`.
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let engine = cinch::prim_verify::VerifierEngine::default_engine(
        cinch::prim_verify::Policy::jpl_strict(),
    );
    let sems = engine.semantics_refs();
    for rel in ["prelude/Prim/Machine.cinch", "prelude/Data/Wide.cinch"] {
        let bodies = cinch::prim_verify::prelude_bridge::extract_file_obligations(
            &root.join(rel),
            &sems,
        )
        .expect("prelude file should parse");
        let unsafe_names: Vec<_> = bodies
            .iter()
            .filter(|b| b.is_unsafe)
            .map(|b| b.prim_name.clone())
            .collect();
        assert!(
            unsafe_names.is_empty(),
            "{rel} should have 0 unsafe llvm prims, found: {unsafe_names:?}"
        );
    }
}

#[test]
fn persistent_proof_cache_and_replay_only_fail_closed_on_tamper() {
    use cinch::prim_verify::{Evidence, EvidenceStore, Policy, VerificationStatus, VerifierEngine};

    let tmp = tempfile::tempdir().expect("tempdir");
    let cache_dir = tmp.path().join("proof-cache");

    // 1. Cold build populates the disk proof cache and emits live `prim_proofs` for the prelude
    //    as well as the user's `prim ... justify verify`.
    let src = r#"
module Main where
  spec add1-spec :: U32 -> U32
  add1-spec x = wrapping-add-u32 x 1

  prim add1-cached :: U32 -> U32 spec add1-spec where
    llvm {
      %r = add i32 %0, 1
      ret i32 %r
    } justify verify

  main :: Int
  main = if add1-cached 41 == 42 then 0 else 1
"#;
    let warm_profile = TargetProfile {
        proof_cache: Some(cache_dir.clone()),
        replay_only: false,
        ..TargetProfile::native()
    };
    let manifest = manifest_of("proof-cache-warm", src, &warm_profile);
    assert!(manifest.contains("cinch-kernel-lrat@1"), "{manifest}");
    assert!(manifest.contains("Prim.Machine.raw-sdiv-i64"), "{manifest}");
    let cached_files: Vec<_> = std::fs::read_dir(&cache_dir)
        .expect("cache dir created")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    assert!(
        !cached_files.is_empty(),
        "expected cached .lrat_v1.json files in {}",
        cache_dir.display()
    );

    // 2. Replay-only build with the populated cache succeeds with ZERO provers!
    let replay_profile = TargetProfile {
        proof_cache: Some(cache_dir.clone()),
        replay_only: true,
        ..TargetProfile::native()
    };
    let replay_manifest = manifest_of("proof-cache-replay", src, &replay_profile);
    assert!(replay_manifest.contains("cinch-kernel-lrat@1"), "{replay_manifest}");

    // 3. Replay-only against an empty cache directory MUST fail closed.
    let empty_dir = tmp.path().join("empty-cache");
    let empty_replay_profile = TargetProfile {
        proof_cache: Some(empty_dir),
        replay_only: true,
        ..TargetProfile::native()
    };
    expect_err_profile(
        "replay-only-empty-cache-fails",
        src,
        &empty_replay_profile,
        "replay-only",
        &[],
    );

    // 4. Tampering with a cached `.lrat_v1.json` proof file MUST fail closed in replay-only mode!
    let mut tampered_any = false;
    for p in &cached_files {
        if let Ok(text) = std::fs::read_to_string(p) {
            if let Ok(mut ev) = serde_json::from_str::<Evidence>(&text) {
                ev.payload = "99999 0 0\n".to_string();
                std::fs::write(p, serde_json::to_string(&ev).unwrap()).unwrap();
                tampered_any = true;
            }
        }
    }
    assert!(tampered_any);
    expect_err_profile(
        "replay-only-tampered-cache-fails",
        src,
        &replay_profile,
        "REJECTED",
        &[],
    );

    // 5. Direct engine API test: replay-only engine has zero provers and rejects tampered cache.
    let mut engine = VerifierEngine::default_engine(Policy::jpl_strict())
        .with_store(EvidenceStore::with_disk_dir(cache_dir))
        .with_replay_only(true);
    assert!(engine.provers.is_empty());
    let sems = engine.semantics_refs();
    let bodies = cinch::prim_verify::prelude_bridge::extract_source_obligations(src, &sems)
        .expect("parse");
    let ob = &bodies[0].obligations[0];
    match engine.verify(ob).status {
        VerificationStatus::Unverified { reasons } => {
            assert!(
                reasons.iter().any(|r| r.contains("REJECTED") || r.contains("replay-only")),
                "unexpected reasons: {reasons:?}"
            );
        }
        other => panic!("expected fail-closed Unverified on tampered cache, got {other:?}"),
    }
}

#[test]
fn acyclic_cfg_and_cross_target_equiv_work_end_to_end() {
    // 1. Acyclic multi-block `br`/`phi` prim compiles, verifies with LRAT, and executes!
    let cfg_src = r#"
module Main where
  prim guarded-div-u32 :: U32 -> U32 -> U32 where
    llvm {
      %z = icmp eq i32 %1, 0
      br i1 %z, label %iszero, label %nonzero
    iszero:
      br label %join
    nonzero:
      %q = udiv i32 %0, %1
      br label %join
    join:
      %r = phi i32 [ 0, %iszero ], [ %q, %nonzero ]
      ret i32 %r
    } justify verify

  main :: Int
  main =
    if guarded-div-u32 42 0 == 0 && guarded-div-u32 42 6 == 7 then 0 else 1
"#;
    let code = run_source(cfg_src).expect("acyclic CFG prim should compile and run");
    assert_eq!(code, 0);

    // 2. Cyclic backward `br` is rejected by containment!
    let cyclic_src = r#"
module Main where
  prim spin :: U32 -> U32 where
    llvm {
    loop:
      br label %loop
    }

  main :: Int
  main = 0
"#;
    expect_err("cyclic-br-rejected", cyclic_src, "no-escape");

    // 3. Cross-target equivalence across `when arch x86_64`, `when arch aarch64`, and baseline
    //    succeeds when bodies agree, and fails compilation when they disagree!
    let ct_good = r#"
module Main where
  prim dbl :: U32 -> U32 where
    llvm {
      %r = shl i32 %0, 1
      ret i32 %r
    } when arch x86_64 justify verify
    llvm {
      %r = add i32 %0, %0
      ret i32 %r
    } when arch aarch64 justify verify
    llvm {
      %r = mul i32 %0, 2
      ret i32 %r
    } justify verify

  main :: Int
  main = if dbl 21 == 42 then 0 else 1
"#;
    let code2 = run_source(ct_good).expect("agreeing cross-target prim should run");
    assert_eq!(code2, 0);

    let ct_bad = ct_good.replace("add i32 %0, %0", "add i32 %0, 3");
    expect_err("cross-target-mismatch", &ct_bad, "cross-target equivalence");
}
