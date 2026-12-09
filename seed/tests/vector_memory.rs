//! Actual-source vector induction, mutation witnesses and narrow ISA gates.
//! Proof search never substitutes sampling for the universal LRAT obligations.
mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use cinch::prim_verify::bitblast::CdclLratProver;
use cinch::prim_verify::sem::{eval_node, ConcreteVal, Obligation, ObligationKind, SemGraph, SemParam, SemTy};
use cinch::prim_verify::vector_memory::{plan_raw_selected_primitive, plan_raw_vector_memory, plan_selected_primitive, plan_vector_memory, vector_span_instantiation_key, vector_span_snapshot_key, ByteOrder, PrefixPolicy, PrimitiveBodySelection, PrimitiveEmissionContext, RawVectorMemoryPlan, VectorAbi, VectorMemoryPlan, VerifiedRawXorRegion, VerifiedXorRegion, RAW_MODULAR_MEMORY_DOMAIN_ID};
use cinch::prim_verify::vector_memory_core::rotate_prefix_key;
use cinch::prim_verify::{Evidence, Prover, ProverOutcome};
use std::path::Path;
use std::process::{Command, Output};
use std::sync::LazyLock;

const WIDE: &str = include_str!("../prelude/prim/wide.cinch");

fn bodies(source: &str, name: &str) -> Vec<String> {
    let header = format!("prim {name} ::");
    let start = source.find(&header).expect("actual primitive declaration");
    let mut result = Vec::new(); let mut current = None;
    for line in source[start..].lines().skip(1) {
        let trimmed = line.trim();
        if trimmed == "unsafe llvm {" { current = Some(String::new()); continue; }
        if trimmed.starts_with('}') {
            if let Some(body) = current.take() { result.push(body); }
            if trimmed == "}" { break; }
        } else if let Some(body) = &mut current { body.push_str(line); body.push('\n'); }
    }
    assert_eq!(result.len(), 5, "four actual implementations plus fallback");
    result
}
fn mask_bodies() -> Vec<String> { bodies(WIDE, "wide-xor-mask-dma-hw") }
fn abi(variant: usize, endian: ByteOrder) -> VectorAbi {
    let scalable = variant < 2;
    VectorAbi {
        target_triple: if scalable { "aarch64-unknown-linux-gnu" } else { "x86_64-unknown-linux-gnu" }.into(),
        data_layout: if endian == ByteOrder::Little { "e-p:64:64" } else { "E-p:64:64" }.into(),
        byte_order: endian, pointer_bits: 64, argument_bits: [64, 64, 32], result_bits: 64,
        streaming_body_attribute: variant == 0,
        policy: match variant {
            0 => PrefixPolicy::Scalable { minimum_length: 256, streaming: true },
            1 => PrefixPolicy::Scalable { minimum_length: 64, streaming: false },
            2 => PrefixPolicy::Fixed { bytes: 64, minimum_length: 64 },
            3 => PrefixPolicy::Fixed { bytes: 32, minimum_length: 32 },
            _ => panic!("not a live vector variant"),
        },
        selected_primitive_payload: format!("actual-Prim.Wide-mask-body-{variant}"),
        memory_domain_identity: "root-live-span-schema:owner-allocation-borrow-epoch".into(),
    }
}
fn evidence(plan: &VectorMemoryPlan) -> Vec<Evidence> {
    obligation_evidence(plan.obligations())
}
fn obligation_evidence(goals: &[Obligation]) -> Vec<Evidence> {
    let prover = CdclLratProver::default();
    goals.iter().map(|goal| match prover.prove(goal) {
        ProverOutcome::Proved(proof) => proof,
        other => panic!("{}: {other:?}", goal.name),
    }).collect()
}
fn certified(variant: usize, endian: ByteOrder) -> VerifiedXorRegion {
    let body = &mask_bodies()[variant];
    let plan = plan_vector_memory(body, &abi(variant, endian)).unwrap();
    let proof = evidence(&plan);
    plan.certify(&proof).unwrap()
}

fn certified_raw(variant: usize) -> &'static VerifiedRawXorRegion {
    static CERTIFICATES: LazyLock<Vec<VerifiedRawXorRegion>> = LazyLock::new(|| (0..4).map(|variant| {
        let plan = plan_raw_vector_memory(&mask_bodies()[variant], &abi(variant, ByteOrder::Little)).unwrap();
        plan.certify(&obligation_evidence(plan.obligations())).unwrap()
    }).collect());
    &CERTIFICATES[variant]
}

#[test]
fn actual_fixed_and_scalable_bodies_require_strict_entry_step_exit_lrat() {
    for variant in 0..4 {
        let body = &mask_bodies()[variant];
        let context = abi(variant, ByteOrder::Little);
        let plan = plan_vector_memory(body, &context).unwrap();
        assert_eq!(plan.cutpoints().len(), if variant < 2 { 2 } else { 1 });
        assert!(plan.obligations().iter().any(|g| g.name.contains("prefix-memory-bounds-rank")));
        assert!(plan.obligations().iter().any(|g| g.name.contains("exit-return-and-frame")));
        assert!(plan.certify(&[]).is_err());
        let proof = evidence(&plan);
        let capability = plan.certify(&proof).unwrap();
        assert!(capability.matches(body, &context));
        assert!(capability.receipts().iter().all(|r| r.tier == cinch::prim_verify::TrustTier::KernelCert));
        let mut wrong_context = context.clone();
        wrong_context.selected_primitive_payload.push_str("-tampered");
        assert!(!capability.matches(body, &wrong_context));
        assert!(!capability.matches(&body.replace("ret i64 0", "ret i64 1"), &context));
        let mut forged = proof.clone(); forged[0].payload = "1 0 0\n".into();
        assert!(plan.certify(&forged).is_err());
    }
}

#[derive(Clone, Copy)]
struct Witness { length: u64, index: u64, watch: u64, scale: u64, probe: u64, phase: u32, base: u64, capacity: u64 }
impl Witness {
    fn at(length: u64, index: u64, watch: u64) -> Self {
        Self { length, index, watch, scale: 1, probe: 0, phase: 0, base: 3, capacity: length + 64 }
    }
    fn args(self, goal: &Obligation) -> Vec<ConcreteVal> {
        goal.params.iter().map(|p| {
            let bits = match p.name.as_str() {
                "base" => self.base as u128, "length" => self.length as u128,
                "phase_key" => 0x12ab_34cdu32.rotate_right((self.phase & 3) * 8) as u128,
                "capacity" => self.capacity as u128, "watched_index" => self.watch as u128,
                "watched_address" => self.base.wrapping_add(self.watch) as u128,
                "arbitrary_initial_byte" => 0xa5, "architectural_vscale" => self.scale as u128,
                "arbitrary_access_lane" => self.probe as u128,
                name if name.starts_with("cutpoint_") => self.index as u128,
                other => panic!("unclassified universal proof parameter {other}"),
            };
            let width = match p.ty { SemTy::Bv(n) => n, _ => panic!("noninteger parameter") };
            ConcreteVal::Bv { width, bits }
        }).collect()
    }
}
fn holds(plan: &VectorMemoryPlan, witness: Witness) -> bool {
    plan.obligations().iter().all(|goal| eval_node(&goal.graph, goal.goal, &witness.args(goal)).as_bool())
}
fn holds_raw(plan: &RawVectorMemoryPlan, witness: Witness) -> bool {
    plan.obligations().iter().all(|goal| eval_node(&goal.graph, goal.goal, &witness.args(goal)).as_bool())
}
fn rejected_mutation(variant: usize, from: &str, to: &str, witnesses: &[Witness]) {
    let body = &mask_bodies()[variant];
    assert!(body.contains(from), "mutation did not touch the actual source");
    let mutated = body.replacen(from, to, 1);
    if let Ok(plan) = plan_vector_memory(&mutated, &abi(variant, ByteOrder::Little)) {
        assert!(witnesses.iter().any(|&w| !holds(&plan, w)), "mutation has no concrete counterexample: {from} -> {to}");
    }
}

#[test]
fn actual_offset_key_vl_tail_increment_return_and_overflow_mutations_fail() {
    rejected_mutation(3, "%address = add i64 %0, %idx", "%address = add i64 %0, 1",
        &[Witness::at(64, 32, 1), Witness::at(64, 32, 40)]);
    rejected_mutation(3, "store <32 x i8> %new, ptr %pointer, align 1",
        "%wrongaddress = add i64 %address, 1\n      %wrongpointer = inttoptr i64 %wrongaddress to ptr\n      store <32 x i8> %new, ptr %wrongpointer, align 1",
        &[Witness::at(64, 0, 0), Witness::at(64, 0, 1)]);
    rejected_mutation(3, "%r1 = lshr i32 %2, 8", "%r1 = lshr i32 %2, 16", &[Witness::at(64, 0, 1)]);
    rejected_mutation(1, "%vl = shl i64 %scale, 4", "%vl = shl i64 %scale, 3", &[Witness::at(256, 0, 8), Witness::at(256, 0, 32)]);
    rejected_mutation(1, "i64 0, i64 %rem)", "i64 0, i64 %vl)", &[Witness::at(257, 256, 257)]);
    rejected_mutation(1, "%next = add i64 %idx, %stride", "%next = add i64 %idx, %vl", &[Witness::at(256, 0, 32)]);
    rejected_mutation(1, "%take = select i1 %takefull, i64 %vl, i64 %rem", "%take = select i1 %takefull, i64 %rem, i64 %vl", &[Witness::at(257, 256, 256)]);
    rejected_mutation(1, "ret i64 %1", "ret i64 0", &[Witness::at(256, 256, 0)]);
    rejected_mutation(3, "%limit = and i64 %1, -32", "%limit = and i64 %1, -16", &[Witness::at(48, 32, 32)]);
    rejected_mutation(3, "ret i64 %limit", "ret i64 %1", &[Witness::at(33, 32, 0)]);
    rejected_mutation(3, "%next = add i64 %idx, 32", "%next = add i64 %idx, -32", &[Witness::at(128, 64, 64)]);
    rejected_mutation(1, "%small = icmp ult i64 %1, 64", "%small = icmp ult i64 %1, 256", &[Witness::at(64, 0, 0)]);
    rejected_mutation(1, "i64 0, i64 %rem)", "i64 1, i64 %rem)", &[Witness::at(257, 256, 256)]);
}

#[test]
fn complete_cfg_alpha_renaming_and_unknown_or_secret_operations() {
    for variant in 0..4 {
        let body = &mask_bodies()[variant];
        let renamed = body.replace("%idx", "%cursor").replace("%k0", "%first_key_byte").replace("%setup", "%begin").replace("setup:", "begin:");
        assert!(plan_vector_memory(&renamed, &abi(variant, ByteOrder::Little)).is_ok());
        let unknown = body.replacen("%k0 = trunc", "%ignored = freeze i32 %2\n      %k0 = trunc", 1);
        assert!(plan_vector_memory(&unknown, &abi(variant, ByteOrder::Little)).is_err());
        let secret_branch = body.replacen("%small = icmp ult i64 %1", "%secret = lshr i32 %2, 0\n      %small = icmp ult i32 %secret", 1);
        assert!(plan_vector_memory(&secret_branch, &abi(variant, ByteOrder::Little)).is_err());
        let secret_address = body.replacen("inttoptr i64", "inttoptr i32", 1);
        assert!(plan_vector_memory(&secret_address, &abi(variant, ByteOrder::Little)).is_err());
    }
}

#[test]
fn arbitrary_watch_phase_vscale_and_empty_heap_do_not_disable_safety() {
    for variant in 0..4 {
        for endian in [ByteOrder::Little, ByteOrder::Big] {
            let plan = plan_vector_memory(&mask_bodies()[variant], &abi(variant, endian)).unwrap();
            for mut w in [Witness::at(0, 0, 0), Witness::at(31, 0, 31), Witness::at(64, 0, 1),
                Witness::at(256, 0, 255), Witness::at(257, 256, 256), Witness::at(513, 512, 600),
                Witness { length: u64::MAX - 3, index: u64::MAX - 67, watch: u64::MAX - 4,
                    scale: 16, probe: 0, phase: u32::MAX, base: 0, capacity: u64::MAX - 3 }] {
                assert!(holds(&plan, w), "variant={variant} endian={endian:?}");
                w.phase = 3; w.scale = 16; assert!(holds(&plan, w));
            }
            let empty = Witness { base: u64::MAX, capacity: 0, ..Witness::at(0, 0, 0) };
            assert!(holds(&plan, empty));
            let body = mask_bodies()[variant].replacen("%small =", "%badptr = inttoptr i64 %0 to ptr\n      %badload = load <32 x i8>, ptr %badptr, align 1\n      %small =", 1);
            let bad = plan_vector_memory(&body, &abi(variant, endian)).unwrap();
            assert!(!holds(&bad, empty), "empty cap must not hide a real out-of-span load");
        }
    }
}

#[test]
fn sealed_chronological_transform_preserves_incoming_aliases_involution_and_phase() {
    let capability = certified(3, ByteOrder::Little);
    let mut g = SemGraph::new(); let mut params = Vec::new();
    let mut param = |g: &mut SemGraph, name: &str, bits| {
        let index = params.len(); let ty = SemTy::Bv(bits);
        params.push(SemParam { index, name: name.into(), ty, signed: false }); g.param(index, name, ty)
    };
    let base = param(&mut g, "base", 64); let length = param(&mut g, "length", 64);
    let capacity = param(&mut g, "capacity", 64); let address = param(&mut g, "address", 64);
    let key = param(&mut g, "key", 32); let phase = param(&mut g, "phase", 64);
    // This byte can be the result of an earlier aliasing store, not a new UF.
    let incoming = param(&mut g, "incoming_shared_byte", 8);
    let phase_key = rotate_prefix_key(&mut g, key, phase); let reach = g.bool_const(true);
    let first = capability.instantiate_byte(&mut g, reach, base, length, capacity, phase_key, address, incoming);
    let second = capability.instantiate_byte(&mut g, reach, base, length, capacity, phase_key, address, first.byte);
    let restored = g.bv_eq(second.byte, incoming);
    let advanced = g.bv_add(phase, length);
    let direct = rotate_prefix_key(&mut g, key, advanced);
    let sequential = rotate_prefix_key(&mut g, phase_key, length);
    let phase_equal = g.bv_eq(direct, sequential);
    let property = g.and(restored, phase_equal);
    let goal = g.implies(first.required_domain, property);
    let obligation = Obligation::new("actual-certified-region-involution-phase", "vector-region-composition@1",
        ObligationKind::FunctionalEquiv { spec_name: "incoming-shared-byte-restored-and-phase-composes".into() }, params, g, goal);
    match CdclLratProver::default().prove(&obligation) {
        ProverOutcome::Proved(proof) => {
            use cinch::prim_verify::Checker;
            cinch::prim_verify::bitblast::KernelLratChecker::default().check(&obligation, &proof).unwrap();
        }
        other => panic!("{other:?}"),
    }
}

fn clang20() -> &'static str {
    static CLANG: LazyLock<String> = LazyLock::new(|| {
        let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into());
        let version = Command::new(&clang).arg("--version").output().expect("LLVM 20 compiler");
        let text = String::from_utf8_lossy(&version.stdout);
        assert!(version.status.success() && text.contains("clang version 20."), "this regression requires LLVM 20 via CINCH_CLANG: {text}");
        clang
    });
    &CLANG
}
fn compile_ir(directory: &Path, tag: &str, ir: &str, triple: &str) -> Output {
    let path = directory.join(format!("{tag}.ll")); std::fs::write(&path, ir).unwrap();
    Command::new(clang20()).args(["-target", triple, "-O2", "-c", "-x", "ir"]).arg(&path)
        .arg("-o").arg(path.with_extension("o")).output().unwrap()
}
const VECTOR_DECLARATIONS: &str = "declare i64 @llvm.vscale.i64()\ndeclare <vscale x 16 x i1> @llvm.get.active.lane.mask.nxv16i1.i64(i64, i64)\ndeclare <vscale x 16 x i8> @llvm.masked.load.nxv16i8.p0(ptr, i32 immarg, <vscale x 16 x i1>, <vscale x 16 x i8>)\ndeclare void @llvm.masked.store.nxv16i8.p0(<vscale x 16 x i8>, ptr, i32 immarg, <vscale x 16 x i1>)\n";

// Frozen actual pre-cutover mask assembly, retained only to reproduce the
// original four-function baseline assembler regression. The live kernels above
// are real vector SSA. Module order and the absence of function ISA attributes
// are part of this fixture: isolated SVE alias rejection was never established.
const FROZEN_OPAQUE_MASK_ISA_BASELINE: &str = r#"
define i64 @xor_mask_sme(i64 %0, i64 %1, i32 %2) {
  %small = icmp ult i64 %1, 256
  br i1 %small, label %ret0, label %go
ret0:
  ret i64 0
go:
  call void asm sideeffect ".arch_extension sme\0Asmstart sm\0Acntb x9\0Alsl x11, x9, #2\0Adup z4.s, ${2:w}\0Aptrue p0.b\0Amov x10, #0\0Aadd x12, x10, x11\0Acmp x12, $1\0Ab.hi 2f\0A1:\0Aadd x13, $0, x10\0Ald1b {z0.b}, p0/z, [x13]\0Ald1b {z1.b}, p0/z, [x13, #1, mul vl]\0Ald1b {z2.b}, p0/z, [x13, #2, mul vl]\0Ald1b {z3.b}, p0/z, [x13, #3, mul vl]\0Aeor z0.d, z0.d, z4.d\0Aeor z1.d, z1.d, z4.d\0Aeor z2.d, z2.d, z4.d\0Aeor z3.d, z3.d, z4.d\0Ast1b {z0.b}, p0, [x13]\0Ast1b {z1.b}, p0, [x13, #1, mul vl]\0Ast1b {z2.b}, p0, [x13, #2, mul vl]\0Ast1b {z3.b}, p0, [x13, #3, mul vl]\0Aadd x10, x10, x11\0Aadd x12, x10, x11\0Acmp x12, $1\0Ab.ls 1b\0A2:\0Awhilelo p1.b, x10, $1\0Ab.eq 3f\0Ald1b {z0.b}, p1/z, [$0, x10]\0Aeor z0.d, z0.d, z4.d\0Ast1b {z0.b}, p1, [$0, x10]\0Aadd x10, x10, x9\0Ab 2b\0A3:\0Asmstop sm", "r,r,r,~{x9},~{x10},~{x11},~{x12},~{x13},~{v0},~{v1},~{v2},~{v3},~{v4},~{v5},~{v6},~{v7},~{v8},~{v9},~{v10},~{v11},~{v12},~{v13},~{v14},~{v15},~{v16},~{v17},~{v18},~{v19},~{v20},~{v21},~{v22},~{v23},~{v24},~{v25},~{v26},~{v27},~{v28},~{v29},~{v30},~{v31},~{p0},~{p1},~{p2},~{p3},~{p4},~{p5},~{p6},~{p7},~{p8},~{p9},~{p10},~{p11},~{p12},~{p13},~{p14},~{p15},~{cc},~{memory}"(i64 %0, i64 %1, i32 %2)
  ret i64 %1
}
define i64 @xor_mask_sve(i64 %0, i64 %1, i32 %2) {
  %small = icmp ult i64 %1, 64
  br i1 %small, label %ret0, label %go
ret0:
  ret i64 0
go:
  call void asm sideeffect ".arch_extension sve\0Acntb x9\0Alsl x11, x9, #2\0Adup z4.s, ${2:w}\0Aptrue p0.b\0Amov x10, #0\0Aadd x12, x10, x11\0Acmp x12, $1\0Ab.hi 2f\0A1:\0Aadd x13, $0, x10\0Ald1b {z0.b}, p0/z, [x13]\0Ald1b {z1.b}, p0/z, [x13, #1, mul vl]\0Ald1b {z2.b}, p0/z, [x13, #2, mul vl]\0Ald1b {z3.b}, p0/z, [x13, #3, mul vl]\0Aeor z0.d, z0.d, z4.d\0Aeor z1.d, z1.d, z4.d\0Aeor z2.d, z2.d, z4.d\0Aeor z3.d, z3.d, z4.d\0Ast1b {z0.b}, p0, [x13]\0Ast1b {z1.b}, p0, [x13, #1, mul vl]\0Ast1b {z2.b}, p0, [x13, #2, mul vl]\0Ast1b {z3.b}, p0, [x13, #3, mul vl]\0Aadd x10, x10, x11\0Aadd x12, x10, x11\0Acmp x12, $1\0Ab.ls 1b\0A2:\0Awhilelo p1.b, x10, $1\0Ab.eq 3f\0Ald1b {z0.b}, p1/z, [$0, x10]\0Aeor z0.d, z0.d, z4.d\0Ast1b {z0.b}, p1, [$0, x10]\0Aadd x10, x10, x9\0Ab 2b\0A3:", "r,r,r,~{x9},~{x10},~{x11},~{x12},~{x13},~{z0},~{z1},~{z2},~{z3},~{z4},~{p0},~{p1},~{p2},~{cc},~{memory}"(i64 %0, i64 %1, i32 %2)
  ret i64 %1
}
"#;

#[test]
fn baseline_aarch64_find_alias_regression_and_real_vector_isa_objects() {
    let directory = tempfile::tempdir().unwrap();
    let find = bodies(WIDE, "wide-find-byte-dma-hw");
    let mut baseline = String::from("target triple = \"aarch64-unknown-linux-gnu\"\n");
    baseline.push_str(FROZEN_OPAQUE_MASK_ISA_BASELINE);
    for (name, body) in ["find_byte_sme", "find_byte_sve"].into_iter().zip(find.iter().take(2)) {
        baseline.push_str(&format!("\ndefine i64 @{name}(i64 %0, i64 %1, i8 %2) {{\n{body}}}\n"));
    }
    // Exactly the historical baseline MODULE/profile, not an assertion that
    // each isolated SVE/SME function must independently reject both aliases.
    assert!(!baseline.contains("target-features"));
    let output = compile_ir(directory.path(), "baseline-four-canonical", &baseline, "aarch64-unknown-linux-gnu");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let old_aliases = baseline.replace("\\0Ab.eq ", "\\0Ab.none ").replace("\\0Ab.ne ", "\\0Ab.any ");
    assert_ne!(old_aliases, baseline);
    let output = compile_ir(directory.path(), "baseline-four-old-aliases", &old_aliases, "aarch64-unknown-linux-gnu");
    assert!(!output.status.success(), "old aliases unexpectedly admitted in the historical LLVM 20 baseline module");
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert_eq!(diagnostics.matches("error: invalid condition code").count(), 4, "{diagnostics}");
    for (variant, body) in mask_bodies().iter().take(2).enumerate() {
        let mode = if variant == 0 { "\"target-features\"=\"+sme\" \"aarch64_pstate_sm_body\"" } else { "\"target-features\"=\"+sve\"" };
        let ir = format!("{VECTOR_DECLARATIONS}\ndefine i64 @mask(i64 %0, i64 %1, i32 %2) {mode} {{\n{body}}}\n");
        let output = compile_ir(directory.path(), &format!("mask-{variant}"), &ir, "aarch64-unknown-linux-gnu");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

const EMISSION_CONSUMER: &str = r#"module Main where
  import Prim.Wide
  import Prim.Machine
  #[multiversion]
  #[no-alloc]
  exercise :: I64 -> U64 -> U32 ->{MVar} U64
  exercise p n k = let _ = wide-xor-mask-dma p n k in n
  main :: Unit ->{MVar} Int
  main _ = let r = exercise 0 0 0 in if eq-u64 r 0 then 0 else 1
"#;
fn selected_emit(source: &str, profile: &TargetProfile) -> String {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let path = directory.path().join("out.ll");
    common::drive_with_profile_opts(Mode::EmitIr, StageMode::Refresh, directory.path(), "Main.cinch",
        Some(path.clone()), profile, &DriverOptions::default()).unwrap();
    std::fs::read_to_string(path).unwrap()
}
fn check_automatic_modes(ir: &str) {
    for intrinsic in ["@llvm.vscale.i64(", "@llvm.get.active.lane.mask.nxv16i1.i64(", "@llvm.masked.load.nxv16i8.p0(", "@llvm.masked.store.nxv16i8.p0("] {
        assert!(ir.lines().any(|line| line.starts_with("declare ") && line.contains(intrinsic)), "missing real backend declaration: {intrinsic}");
    }
    let mut sme = false; let mut sve = false;
    for function in ir.split("\ndefine ").skip(1) {
        let function = function.split("\n}").next().unwrap();
        if !function.contains("<vscale x") { continue; }
        let header = function.lines().next().unwrap();
        let mut attributes = header.to_string();
        for token in header.split_whitespace().filter(|s| s.starts_with('#')) {
            let group = format!("attributes {} =", token.trim_end_matches('{'));
            if let Some(line) = ir.lines().find(|line| line.starts_with(&group)) { attributes.push_str(line); }
        }
        if attributes.contains("+sme") {
            assert!(attributes.contains("aarch64_pstate_sm_body"), "SME vector body uses the wrong architectural VL");
            assert!(attributes.contains("noinline")); sme = true;
        } else if attributes.contains("+sve") {
            assert!(!attributes.contains("aarch64_pstate_sm_body"), "ordinary SVE must not enter streaming mode"); sve = true;
        }
    }
    assert!(sme && sve, "actual emitted scalable SME/SVE implementations were not both inspected");
}

#[test]
fn actual_mvar_program_emits_automatic_modes_and_declarations_in_both_frontends() {
    let profile = TargetProfile { name: "vector-memory-aarch64-linux".into(), triple: "aarch64-unknown-linux-gnu".into(),
        arch: "aarch64".into(), os: "linux".into(), libc: "glibc".into(), ..TargetProfile::native() };
    let seed_profile = profile.clone();
    let seed = std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(move || {
        let mut checked = cinch::driver::check_sources_profile(EMISSION_CONSUMER, "vector-memory-consumer.cinch", &seed_profile).map_err(|e| e.to_string())?;
        let ir = cinch::codegen::emit_for(&seed_profile, &checked).map_err(|e| e.to_string())?;
        let layout = ir.lines().find_map(|line| line.strip_prefix("target datalayout = \"").and_then(|s| s.strip_suffix('"')))
            .ok_or("actual emitter omitted its data layout")?;
        let unit = "Prim.Wide.wide-xor-mask-dma-hw";
        let position = checked.prims.iter().position(|p| p.unit == unit).ok_or("actual checked primitive metadata is absent")?;
        let mut inspected = 0;
        for variant in &checked.prims[position].runtime_variants {
            let streaming = variant.required_isa & (cinch::isa::ISA_ARM_SME | cinch::isa::ISA_ARM_SME2) != 0;
            let context = PrimitiveEmissionContext { profile: &seed_profile, data_layout: layout,
                llvm_features: &variant.llvm_features, streaming_body_attribute: streaming,
                memory_domain_identity: "root-live-span-schema:owner-allocation-borrow-epoch" };
            let policy = PrefixPolicy::Scalable { minimum_length: if streaming { 256 } else { 64 }, streaming };
            let selected = plan_selected_primitive(&checked, unit,
                PrimitiveBodySelection::RuntimeVariant { body_index: variant.body_index }, &context, policy)?;
            assert_eq!(selected.required_isa, variant.required_isa);
            assert_eq!(selected.body_index, variant.body_index);
            assert!(!selected.plan.obligations().is_empty());
            let raw = plan_raw_selected_primitive(&checked, unit,
                PrimitiveBodySelection::RuntimeVariant { body_index: variant.body_index }, &context,
                PrefixPolicy::Scalable { minimum_length: if streaming { 256 } else { 64 }, streaming })?;
            assert_eq!(raw.body_index, selected.body_index);
            assert_eq!(raw.required_isa, selected.required_isa);
            assert_eq!(raw.actual_abi.memory_domain_identity, RAW_MODULAR_MEMORY_DOMAIN_ID);
            assert_ne!(raw.plan.binding(), selected.plan.binding());
            inspected += 1;
        }
        assert_eq!(inspected, 2, "both actual checked SME/SVE envelopes must be interpreted");
        let variant = &checked.prims[position].runtime_variants[0];
        let body_index = variant.body_index;
        let features = variant.llvm_features.clone();
        let streaming = variant.required_isa & (cinch::isa::ISA_ARM_SME | cinch::isa::ISA_ARM_SME2) != 0;
        let context = PrimitiveEmissionContext { profile: &seed_profile, data_layout: layout,
            llvm_features: &features, streaming_body_attribute: streaming,
            memory_domain_identity: "root-live-span-schema:owner-allocation-borrow-epoch" };
        let policy = PrefixPolicy::Scalable { minimum_length: if streaming { 256 } else { 64 }, streaming };
        let original = std::mem::replace(&mut checked.prims[position].args[0],
            cinch::core::PrimAbiTy::Int { bits: 32, signed: true });
        assert!(plan_selected_primitive(&checked, unit,
            PrimitiveBodySelection::RuntimeVariant { body_index }, &context, policy.clone()).is_err());
        assert!(plan_raw_selected_primitive(&checked, unit,
            PrimitiveBodySelection::RuntimeVariant { body_index }, &context, policy.clone()).is_err());
        checked.prims[position].args[0] = original;
        checked.prims[position].pure = true;
        assert!(plan_selected_primitive(&checked, unit,
            PrimitiveBodySelection::RuntimeVariant { body_index }, &context, policy).is_err());
        assert!(plan_raw_selected_primitive(&checked, unit,
            PrimitiveBodySelection::RuntimeVariant { body_index }, &context,
            PrefixPolicy::Scalable { minimum_length: if streaming { 256 } else { 64 }, streaming }).is_err());
        Ok::<_, String>(ir)
    }).unwrap().join().unwrap().unwrap();
    let directory = tempfile::tempdir().unwrap();
    check_automatic_modes(&seed);
    let output = compile_ir(directory.path(), "seed-actual-program", &seed, &profile.triple);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    if common::external_frontend::configured().unwrap().is_some() {
        let selected = selected_emit(EMISSION_CONSUMER, &profile);
        check_automatic_modes(&selected);
        let output = compile_ir(directory.path(), "selected-actual-program", &selected, &profile.triple);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn actual_mvar_native_kernel_zero_boundaries_unaligned_canary_involution_and_return_phase() {
    let mut source = NATIVE_CONSUMER.to_string();
    let lengths = [0u32, 1, 15, 16, 31, 32, 63, 64, 127, 128, 255, 256, 257, 513];
    let mut calls = "True".to_string();
    for (n, length) in lengths.into_iter().enumerate().rev() {
        let phase = if n == 12 { u32::MAX } else { n as u32 & 3 };
        let next = 0x12ab_34cdu32.rotate_right((phase.wrapping_add(length) & 3) * 8);
        calls = format!("if one-case p {length} {phase} {next} then ({calls}) else False");
    }
    source.push_str(&format!("\n  run :: forall r. using (io :: Io r) => Unit ->{{IO r, IO, MVar}} Int\n  run _ =\n    let allocation = test-dma-alloc 4096 4096 in\n    let p = wrapping-u64-to-i64 allocation in\n    let ok = {calls} in\n    let _ = test-dma-free allocation 4096 in\n    if ok then 0 else 1\n  main :: Unit ->{{IO r, IO, MVar}} Int\n  main _ = with (io = newIO ()) in run ()\n"));
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("Main.cinch"), source).unwrap();
    let executable = directory.path().join("native-mask");
    common::drive_with_profile_opts(Mode::Build, StageMode::Refresh, directory.path(), "Main.cinch", Some(executable.clone()),
        &TargetProfile::native(), &DriverOptions::default()).unwrap();
    for baseline in [false, true] {
        let mut command = Command::new(&executable);
        command.env_remove("CINCH_CPU_FEATURES");
        if baseline { command.env("CINCH_CPU_FEATURES", "baseline"); }
        let output = command.output().unwrap();
        assert!(output.status.success(), "baseline={baseline}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

const NATIVE_CONSUMER: &str = r#"module Main where
  import Prim.Wide
  import Prim.Machine
  import Engine.Simd.Mask
  foreign import ccall "cinch_engine_dma_alloc" test-dma-alloc :: U64 -> U64 ->{IO} U64
  foreign import ccall "cinch_engine_dma_free" test-dma-free :: U64 -> U64 ->{IO} Unit
  prim read-byte :: I64 ->{MVar} U8 where
    unsafe llvm {
      %pointer = inttoptr i64 %0 to ptr
      %value = load i8, ptr %pointer, align 1
      ret i8 %value
    }
  prim write-byte :: I64 -> U8 ->{MVar} Unit where
    unsafe llvm {
      %pointer = inttoptr i64 %0 to ptr
      store i8 %1, ptr %pointer, align 1
      ret void
    }
  original :: U64 -> U8
  original i = wrapping-u64-to-u8 (wrapping-add-u64 (wrapping-mul-u64 i 13) 7)
  fill :: I64 -> U64 ->{MVar} Unit
  fill p i =
    if ge-u64 i 1024 then ()
    else let _ = write-byte (wrapping-add-i64 p (wrapping-u64-to-i64 i)) (original i) in fill p (wrapping-add-u64 i 1)
  check :: I64 -> U64 -> U64 -> U32 -> U32 ->{MVar} Bool
  check p i len phase masked =
    if ge-u64 i 1024 then True
    else
      let old = original i in
      let shift = wrapping-shl-u32 (bit-and-u32 (wrapping-add-u32 phase (wrapping-u64-to-u32 (wrapping-sub-u64 i 5))) 3) 3 in
      let mask = wrapping-u32-to-u8 (wrapping-shr-u32 0x12AB34CD shift) in
      let expected = if eq-u32 masked 0 then old else if lt-u64 i 5 then old else if ge-u64 i (wrapping-add-u64 len 5) then old else bit-xor-u8 old mask in
      let actual = read-byte (wrapping-add-i64 p (wrapping-u64-to-i64 i)) in
      if eq-u8 actual expected then check p (wrapping-add-u64 i 1) len phase masked else False
  one-case :: I64 -> U32 -> U32 -> U32 ->{MVar} Bool
  one-case p len phase expected-phase =
    let _ = fill p 0 in
    let buffer = wrapping-add-i64 p 5 in
    let first = ws-mask-dma-in-place-at-phase buffer len 0x12AB34CD phase in
    let first-ok = check p 0 (u32-to-u64 len) phase 1 in
    let second = ws-mask-dma-in-place-at-phase buffer len 0x12AB34CD phase in
    let restored = check p 0 (u32-to-u64 len) phase 0 in
    if first-ok then if restored then if eq-u32 first expected-phase then eq-u32 second expected-phase else False else False else False
"#;

#[test]
fn allocation_instance_and_content_snapshot_cache_keys_are_distinct() {
    let live = vector_span_instantiation_key("source-body-abi-proof", b"root-authenticated:owner7:allocation-epoch9:base3:cap1024");
    assert_eq!(live, vector_span_instantiation_key("source-body-abi-proof", b"root-authenticated:owner7:allocation-epoch9:base3:cap1024"));
    let changed_content = vector_span_snapshot_key(&live, b"content-epoch2");
    assert_ne!(changed_content, vector_span_snapshot_key(&live, b"content-epoch1"));
    assert_ne!(live, vector_span_instantiation_key("source-body-abi-proof", b"root-authenticated:owner7:allocation-epoch10:base3:cap1024"));
    assert_ne!(live, vector_span_instantiation_key("different-source-body", b"root-authenticated:owner7:allocation-epoch9:base3:cap1024"));
}

#[test]
fn ordinary_unsafe_cycles_and_wrong_actual_abi_still_fail_even_with_verification_off() {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(|| {
        let profile = TargetProfile {
            prim_verify: cinch::prim_verify::PrimVerifyMode::Off,
            ..TargetProfile::native()
        };
        for (name, first_type, diagnostic) in [
            ("ordinary-spin", "I64", "generic cycles remain forbidden"),
            ("wide-xor-mask-dma-hw", "I64", "generic cycles remain forbidden"),
            ("wrong-typed-spin", "U64", "actual checked primitive ABI"),
        ] {
            let source = format!("module Main where\n  prim {name} :: {first_type} -> U64 -> U32 ->{{MVar}} U64 where\n    unsafe llvm {{\n      br label %spin\n    spin:\n      br label %spin\n    }}\n  main :: Int\n  main = 0\n");
            let error = cinch::driver::check_sources_profile(&source, "uncertified-cycle.cinch", &profile)
                .expect_err("neither unsafe, a kernel spelling nor verification-off authorizes a cycle");
            let message = error.to_string();
            assert!(message.contains("containment (no-escape)") && message.contains(diagnostic), "{message}");
        }
    }).unwrap().join().unwrap();
}

#[test]
fn selfhost_actual_vector_conditional_certificates() {
    let directory = common::project("selfhost-actual-vector-conditional", &[
        ("Main.cinch", include_str!("../../compiler/programs/Run.VectorMemory.cinch")),
    ]);
    std::fs::write(directory.join("vector-body.ll"), &mask_bodies()[3]).unwrap();
    let executable = directory.join("selfhost-vector-memory");
    assert_eq!(common::drive(Mode::Build, &directory, "Main.cinch", Some(executable.clone())).unwrap(), 0);
    let output = Command::new(&executable).current_dir(&directory).output().unwrap();
    let report = std::fs::read_to_string(directory.join("vector-memory-plan-report.txt"));
    assert!(output.status.success(),
        "actual selfhost conditional-vector runner failed: status={:?}\nstdout={}\nstderr={}\nreport={report:?}",
        output.status.code(), String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    report.expect("actual selfhost runner must emit its check report");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn actual_scalable_goals_use_shift_add_without_narrowing_public_counters() {
    for variant in 0..2 {
        let plan = plan_vector_memory(&mask_bodies()[variant], &abi(variant, ByteOrder::Little)).unwrap();
        for goal in plan.obligations() {
            assert!(goal.graph.nodes().iter().all(|(operation, _)|
                !matches!(operation, cinch::prim_verify::sem::SemOp::BvMul(..))));
            for parameter in &goal.params {
                if matches!(parameter.name.as_str(), "base" | "length" | "capacity" |
                    "watched_index" | "architectural_vscale" | "arbitrary_access_lane") ||
                    parameter.name.starts_with("cutpoint_") {
                    assert_eq!(parameter.ty, SemTy::Bv(64));
                }
            }
        }
        assert!(plan.obligations().iter().any(|goal| goal.name == "architectural-vscale-partition-complete"));
        for part in 0..3 {
            assert!(plan.obligations().iter().any(|goal|
                goal.name.contains(&format!("byte-frame-part-{part}"))));
        }
    }
}

#[test]
fn actual_raw_bodies_prove_modular_memory_without_physical_span_premises() {
    for variant in 0..4 {
        let body = &mask_bodies()[variant];
        let context = abi(variant, ByteOrder::Little);
        let raw = plan_raw_vector_memory(body, &context).unwrap();
        let physical = plan_vector_memory(body, &context).unwrap();
        assert_ne!(raw.binding(), physical.binding());
        assert!(raw.certify(&[]).is_err());
        for goal in raw.obligations() {
            assert!(!goal.params.iter().any(|p| matches!(p.name.as_str(), "capacity" | "watched_index")));
            assert!(goal.params.iter().any(|p| p.name == "watched_address" && p.ty == SemTy::Bv(64)));
            if variant >= 2 {
                assert!(!goal.params.iter().any(|p| p.name == "architectural_vscale"));
            }
        }
        let certificate = certified_raw(variant);
        assert!(certificate.matches(body, &context));
        assert_eq!(certificate.memory_domain_identity(), RAW_MODULAR_MEMORY_DOMAIN_ID);
        assert!(certificate.receipts().iter().all(|r| r.tier == cinch::prim_verify::TrustTier::KernelCert));
        let mut physical_context = context.clone();
        physical_context.memory_domain_identity = RAW_MODULAR_MEMORY_DOMAIN_ID.into();
        assert!(plan_vector_memory(body, &physical_context).is_err());
        for (length, index, scale) in [(0, 0, 1), (64, 0, 1), (257, 256, 1),
            (u64::MAX, u64::MAX & !1023, 16)] {
            for base in [0, u64::MAX - 3, u64::MAX] {
                for watch in [0, 1, 256, u64::MAX] {
                    let witness = Witness { length, index, scale, base, watch, capacity: 0,
                        phase: u32::MAX, ..Witness::at(0, 0, 0) };
                    assert!(holds_raw(&raw, witness),
                        "raw modular body {variant}, len={length}, base={base}, watch-offset={watch}");
                }
            }
        }
    }
}

#[test]
fn raw_source_mutations_still_fail_without_nonwrapping_assumptions() {
    let reject = |variant: usize, from: &str, to: &str, witnesses: &[Witness]| {
        let body = &mask_bodies()[variant];
        assert!(body.contains(from), "mutation did not touch actual source");
        let changed = body.replacen(from, to, 1);
        if let Ok(plan) = plan_raw_vector_memory(&changed, &abi(variant, ByteOrder::Little)) {
            assert!(witnesses.iter().any(|w| !holds_raw(&plan, Witness { base: u64::MAX,
                capacity: 0, ..*w })), "raw mutation escaped: {from} -> {to}");
        }
    };
    reject(3, "%address = add i64 %0, %idx", "%address = add i64 %0, 1",
        &[Witness::at(64, 32, 1), Witness::at(64, 32, 40)]);
    reject(3, "%r1 = lshr i32 %2, 8", "%r1 = lshr i32 %2, 16", &[Witness::at(64, 0, 1)]);
    reject(1, "%vl = shl i64 %scale, 4", "%vl = shl i64 %scale, 3", &[Witness::at(256, 0, 8)]);
    reject(1, "i64 0, i64 %rem)", "i64 0, i64 %vl)", &[Witness::at(257, 256, 257)]);
    reject(3, "%next = add i64 %idx, 32", "%next = add i64 %idx, -32", &[Witness::at(128, 64, 64)]);
    reject(1, "ret i64 %1", "ret i64 0", &[Witness::at(256, 256, 0)]);
    reject(3, "ret i64 %limit", "ret i64 %1", &[Witness::at(33, 32, 0)]);
}

#[test]
fn sealed_raw_chronological_region_proves_wraparound_frame_and_involution() {
    let capability = certified_raw(3);
    let mut g = SemGraph::new(); let mut params = Vec::new();
    let mut param = |g: &mut SemGraph, name: &str, bits| {
        let index = params.len(); let ty = SemTy::Bv(bits);
        params.push(SemParam { index, name: name.into(), ty, signed: false }); g.param(index, name, ty)
    };
    let base = param(&mut g, "base", 64); let length = param(&mut g, "length", 64);
    let address = param(&mut g, "absolute_watch", 64); let key = param(&mut g, "key", 32);
    let phase = param(&mut g, "phase", 64);
    // This is the accumulator from the SAME chronological memory reader, so
    // it includes arbitrary earlier aliasing stores and is not a new UF.
    let incoming = param(&mut g, "incoming_shared_byte", 8);
    let phase_key = rotate_prefix_key(&mut g, key, phase); let reach = g.bool_const(true);
    let first = capability.instantiate_byte(&mut g, reach, base, length, phase_key, address, incoming);
    let second = capability.instantiate_byte(&mut g, reach, base, length, phase_key, address, first.byte);
    let relative = g.bv_sub(address, base);
    let hit = g.bv_ult(relative, first.returned_prefix);
    let relative32 = g.bv_trunc(relative, 32); let three = g.bv_const(32, 3);
    let lane = g.bv_and(relative32, three); let shift = g.bv_shl(lane, three);
    let shifted_key = g.bv_lshr(phase_key, shift); let mask = g.bv_trunc(shifted_key, 8);
    let changed = g.bv_xor(incoming, mask); let expected = g.ite(hit, changed, incoming);
    let exact_frame = g.bv_eq(first.byte, expected);
    let restored = g.bv_eq(second.byte, incoming); let goal = g.and(exact_frame, restored);
    // Intentionally unconditional: in particular, base=MAX and len>1 wraps.
    let obligation = Obligation::new("actual-raw-certified-region-frame-involution",
        "cinch-total-modular64-byte-memory@1",
        ObligationKind::FunctionalEquiv { spec_name: "wrapping-frame-and-chronological-involution".into() },
        params, g, goal);
    match CdclLratProver::default().prove(&obligation) {
        ProverOutcome::Proved(proof) => {
            use cinch::prim_verify::Checker;
            cinch::prim_verify::bitblast::KernelLratChecker::default().check(&obligation, &proof).unwrap();
        }
        other => panic!("{other:?}"),
    }
}
