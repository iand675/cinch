mod common;

use cinch::driver::Mode;

fn source_src() -> &'static str {
    common::cinch_corpus::source("header_machine_proof", "source")
}

#[test]
fn symbolic_machine_headers_use_checked_bodies_and_reject_false_definition() {
    let positive = common::project("machine-proof-header", &[("Main.cinch", source_src())]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual shared circuit and its proof consumers: {result:?}");

    let mutant = source_src().replace(
        "alias value = circuit value",
        "alias value = bit-xor-u128 (circuit value) 1",
    );
    let negative = common::project("machine-proof-header-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("a false source definition must not acquire proof authority");
    assert!(error.contains("Disproved"), "the actual shared-circuit body must be refuted: {error}");
    eprintln!("false-definition rejection: {error}");
}

fn boolean_evidence_source_src() -> &'static str {
    common::cinch_corpus::source("header_machine_proof", "boolean_evidence_source")
}

#[test]
fn boolean_evidence_uses_actual_checked_literals_and_rejects_false_body() {
    let positive = common::project("machine-proof-bool-evidence", &[("Main.cinch", boolean_evidence_source_src())]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual True/False evidence: {result:?}");

    let mutant = boolean_evidence_source_src().replace(
        "if ne-u8 value 0 then 1 else 0",
        "if ne-u8 value 0 then 0 else 1",
    );
    let negative = common::project("machine-proof-bool-evidence-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("Boolean evidence must not authorize a false source body");
    assert!(error.contains("Disproved"), "the actual body must be refuted, not merely unsupported: {error}");
    eprintln!("Boolean-evidence false-body rejection: {error}");
}

fn named_scalar_source_src() -> &'static str {
    common::cinch_corpus::source("header_machine_proof", "named_scalar_source")
}

#[test]
fn named_scalar_values_force_actual_checked_nullary_bodies() {
    let positive = common::project("machine-proof-named-scalars", &[("Main.cinch", named_scalar_source_src())]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual checked zero-argument scalar values: {result:?}");

    let mutant = named_scalar_source_src().replace(
        "then expected else zero",
        "then zero else expected",
    );
    let negative = common::project("machine-proof-named-scalars-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("named scalar values must not authorize a false source body");
    assert!(error.contains("Disproved"), "the actual body must be refuted, not merely unsupported: {error}");
    eprintln!("Named-scalar false-body rejection: {error}");
}

fn selected_llvm_primitive_source_src() -> &'static str {
    common::cinch_corpus::source("header_machine_proof", "selected_llvm_primitive_source")
}

fn selected_llvm_source_src() -> &'static str {
    common::cinch_corpus::source("header_machine_proof", "selected_llvm_source")
}

#[test]
fn selected_scalar_llvm_uses_actual_payload_and_rejects_mutated_body() {
    let positive = common::project("machine-proof-selected-llvm", &[
        ("fixture/prims.cinch", selected_llvm_primitive_source_src()),
        ("Main.cinch", selected_llvm_source_src()),
    ]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual selected scalar LLVM: {result:?}");

    let mutant = selected_llvm_primitive_source_src().replace("lshr i32 %0, 8", "shl i32 %0, 8");
    let negative = common::project("machine-proof-selected-llvm-mutant", &[
        ("fixture/prims.cinch", &mutant),
        ("Main.cinch", selected_llvm_source_src()),
    ]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("an actual wrong selected LLVM body must not acquire proof authority");
    assert!(error.contains("Disproved"), "the actual payload must be refuted, not merely unsupported: {error}");
    eprintln!("Selected-LLVM false-body rejection: {error}");

    let wide_primitive = selected_llvm_primitive_source_src().replace("U32", "U64");
    let wide_client = selected_llvm_source_src().replace("U32", "U64")
        .replace("wrapping-shr-u32", "wrapping-shr-u64");
    let abi_mismatch = common::project("machine-proof-selected-llvm-abi", &[
        ("fixture/prims.cinch", &wide_primitive),
        ("Main.cinch", &wide_client),
    ]);
    let result = common::drive(Mode::Check, &abi_mismatch, "Main.cinch", None);
    common::cleanup(&abi_mismatch);
    eprintln!("Selected-LLVM ABI rejection: {}", result.expect_err("an i32 payload cannot implement the actual U64 declaration"));

    let ordinary_source = common::cinch_corpus::source("header_machine_proof", "selected_scalar_llvm_uses_actual_payload_and_rejects_mutated_body");
    let changed_declaration = common::project("machine-proof-selected-llvm-declaration", &[
        ("fixture/prims.cinch", ordinary_source),
        ("Main.cinch", selected_llvm_source_src()),
    ]);
    let result = common::drive(Mode::Check, &changed_declaration, "Main.cinch", None);
    common::cleanup(&changed_declaration);
    let error = result.expect_err("an ordinary same-unit declaration cannot reuse primitive authority");
    assert!(error.contains("Disproved"), "the actual ordinary body must be refuted: {error}");
    eprintln!("Changed-declaration false-body rejection: {error}");
}

fn aes_mix_linear_source_src() -> &'static str {
    common::cinch_corpus::source("header_machine_proof", "aes_mix_linear_source")
}

#[test]
fn actual_universal_aes_mix_linearity_and_affine_mutant_use_checked_lrat() {
    let positive = common::project("machine-proof-aes-mix-linear", &[("Main.cinch", aes_mix_linear_source_src())]);
    let result = common::drive(Mode::Check, &positive, "Main.cinch", None);
    common::cleanup(&positive);
    assert_eq!(result, Ok(0), "actual universal two-U128 MixColumns: {result:?}");

    let mutant = aes_mix_linear_source_src().replace(
        "(bit-xor-u128 r2 r3)",
        "(bit-xor-u128 r2 (bit-xor-u128 r3 (simd-u8x16-splat 1)))",
    );
    let negative = common::project("machine-proof-aes-mix-affine-mutant", &[("Main.cinch", &mutant)]);
    let result = common::drive(Mode::Check, &negative, "Main.cinch", None);
    common::cleanup(&negative);
    let error = result.expect_err("an affine-mutated live AES body must not acquire linearity authority");
    assert!(error.contains("Disproved"), "the actual affine mutant must be refuted, not merely unsupported: {error}");
    eprintln!("Actual AES affine-mutant rejection: {error}");
}

#[test]
fn numeric_if_joins_common_ranges_without_cross_buffer_equalities() {
    let source = common::cinch_corpus::source("header_machine_proof", "numeric_if_joins_common_ranges_without_cross_buffer_equalities");
    let project = common::project("numeric-if-common-range", &[("Main.cinch", source)]);
    let result = common::drive(Mode::Run, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "both actual length identities and literal carriers: {result:?}");

    let controls = [
        ("numeric-if-different-carrier", common::cinch_corpus::source("header_machine_proof", "numeric_if_joins_common_ranges_without_cross_buffer_equalities_2")),
        ("numeric-if-structural-bound", common::cinch_corpus::source("header_machine_proof", "numeric_if_joins_common_ranges_without_cross_buffer_equalities_3")),
        ("numeric-if-later-write", common::cinch_corpus::source("header_machine_proof", "numeric_if_joins_common_ranges_without_cross_buffer_equalities_4")),
    ];
    for (tag, control) in controls {
        let project = common::project(tag, &[("Main.cinch", control)]);
        let result = common::drive(Mode::Check, &project, "Main.cinch", None);
        common::cleanup(&project);
        let error = result.expect_err("the join must not change carriers, structural bounds, or write ordering");
        assert!(!error.contains("parse error"), "{tag} must reach its actual type/evidence check: {error}");
        if tag == "numeric-if-later-write" {
            assert!(error.contains("stale evidence"), "actual same-region write must invalidate the saved predicate: {error}");
        }
        eprintln!("{tag}: {error}");
    }

    let fresh = controls[2].1.replace("(writer u)", "()");
    let project = common::project("numeric-if-fresh-effect-result", &[("Main.cinch", &fresh)]);
    let result = common::drive(Mode::Check, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "an actually fresh saved conditional result remains usable: {result:?}");

    let immutable = controls[2].1.replace("(m :: Mut r Nat)", "(m :: Nat)");
    let project = common::project("numeric-if-immutable-subject", &[("Main.cinch", &immutable)]);
    let result = common::drive(Mode::Check, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "unrelated IO cannot invalidate an immutable Nat subject: {result:?}");

    let original_inline = controls[2].1.replace(
        "let captured = if pick then provider u else provider u in\n    accept m captured (writer u)",
        "accept m (provider u) (writer u)",
    );
    let plain_saved = controls[2].1.replace(
        "if pick then provider u else provider u", "provider u",
    );
    let forwarded_after_write = controls[2].1.replace(
        "accept m captured (writer u)",
        "let written = writer u in\n    let forwarded = captured in\n    accept m forwarded ()",
    );
    let future_entry_write = controls[2].1.replace(
        "accept m captured (writer u)",
        "let entered = accept m captured () in\n    accept m captured ()",
    );
    for (tag, source) in [
        ("numeric-if-original-inline-write", original_inline),
        ("numeric-if-plain-saved-write", plain_saved),
        ("numeric-if-forwarded-after-write", forwarded_after_write),
        ("numeric-if-future-entry-write", future_entry_write),
    ] {
        let project = common::project(tag, &[("Main.cinch", &source)]);
        let result = common::drive(Mode::Check, &project, "Main.cinch", None);
        common::cleanup(&project);
        let error = result.expect_err("saving or forwarding must not refresh a mutable observation");
        assert!(error.contains("stale evidence"), "{tag} must reach actual same-region invalidation: {error}");
        eprintln!("{tag}: {error}");
    }
}

#[test]
fn numeric_if_branch_locals_keep_actual_parent_scope() {
    let source = common::cinch_corpus::source("header_machine_proof", "numeric_if_branch_locals_keep_actual_parent_scope");
    let project = common::project("numeric-if-private-parent-scope", &[("Main.cinch", source)]);
    let result = common::drive(Mode::Run, &project, "Main.cinch", None);
    common::cleanup(&project);
    assert_eq!(result, Ok(0), "branch-local buffers keep actual identities and a common nonnegative range: {result:?}");

    let negative = common::cinch_corpus::source("header_machine_proof", "numeric_if_branch_locals_keep_actual_parent_scope_2");
    let project = common::project("numeric-if-private-not-parent", &[("Main.cinch", negative)]);
    let result = common::drive(Mode::Check, &project, "Main.cinch", None);
    common::cleanup(&project);
    let error = result.expect_err("same spelling must not turn either private buffer into the parent buffer");
    assert!(error.contains("obligation") || error.contains("evidence"), "the actual unproved parent equality must refuse: {error}");
    eprintln!("private branch identity rejection: {error}");
}
