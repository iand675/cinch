//! Host-ISA JIT specialization and live function-replacement helpers.
//!
//! Compiled unconditionally (even when the `jit` Cargo feature / `libLLVM` is
//! unavailable on the host) so host-ISA specialization, IR rewriting, and
//! replaceable dispatch-slot generation are always typechecked and tested.
//! `seed/src/jit.rs` wires these directly to LLVM ORC LLJIT under
//! `#[cfg(feature = "jit")]`.

use crate::core::{Program, TargetProfile};

/// Outcome of specializing a `Program` directly for a live host ISA mask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostSpecializationReport {
    /// Active host ISA bitmask used for specialization.
    pub host_mask: u64,
    /// Number of `prim` plans promoted directly to a host ISA variant.
    pub promoted_prims: usize,
    /// LLVM `"target-features"` string enabled across specialized units (if any).
    pub llvm_features: Option<String>,
}

/// Statically specialize a `Program` for a detected host ISA bitmask `host_mask`
/// (e.g. from `crate::isa::active_host_mask()`), eliminating all runtime dispatch
/// overhead so the JIT compiles and inlines the exact host ISA directly into
/// every caller.
pub fn specialize_program_for_host_mask(
    program: &mut Program,
    profile: &TargetProfile,
    host_mask: u64,
) -> HostSpecializationReport {
    let mut report = HostSpecializationReport {
        host_mask,
        promoted_prims: 0,
        llvm_features: crate::isa::llvm_target_features(&profile.arch, host_mask),
    };
    let mut promoted_units: Vec<(String, u64)> = Vec::new();
    for plan in &mut program.prims {
        if let Some(best) = plan
            .runtime_variants
            .iter()
            .find(|v| (host_mask & v.required_isa) == v.required_isa)
            .cloned()
        {
            plan.selected = best.body_index;
            plan.selected_why = format!(
                "JIT host-ISA specialization (mask 0x{:x}, {})",
                best.required_isa, best.llvm_features
            );
            let fam = plan.bodies[best.body_index].family.clone();
            plan.family_units = vec![(fam, best.body_index)];
            plan.required_isa = best.required_isa;
            promoted_units.push((plan.unit.clone(), best.required_isa));
            report.promoted_prims += 1;
        }
        plan.runtime_variants.clear();
    }

    // Stamp `required_isa` on promoted prim units and propagate host features to
    // all regular functions in the JIT module so LLVM inlines freely with zero
    // cross-feature barriers.
    if host_mask != 0 {
        for f in &mut program.fns {
            if let Some((_, pmask)) = promoted_units.iter().find(|(u, _)| u == &f.id.0) {
                f.hints.required_isa |= *pmask;
            } else if f.prim.is_none() && f.ctor.is_none() {
                f.hints.required_isa |= host_mask;
            }
        }
    }

    report
}

/// Convenience wrapper probing the active host CPU mask (`cinch_cpu_features()`).
pub fn specialize_program_for_host(
    program: &mut Program,
    profile: &TargetProfile,
) -> HostSpecializationReport {
    let host_mask = crate::isa::active_host_mask();
    specialize_program_for_host_mask(program, profile, host_mask)
}

/// Build the canonical LLVM IR for a live-replaceable function dispatch slot.
///
/// Mirrors `native_jit.rs`'s `@__cinch_native_apply_slot` pattern:
/// - `@__cinch_isa_slot_<slot>` holds the active target function pointer
///   (initially pointing at `@<initial_target>`).
/// - `@<entry>` performs a relaxed atomic load of the slot and issues a
///   `musttail call` to the active implementation (zero frame overhead).
/// - `@__cinch_isa_swap_<slot>(ptr %next)` atomically replaces the active
///   implementation (`atomicrmw xchg ... acq_rel`) and returns the previous ptr
///   so the caller can retire its `LLVMOrcResourceTracker`.
pub fn build_replaceable_slot_ir(
    slot: &str,
    entry: &str,
    initial_target: &str,
    ret_ty: &str,
    param_tys: &[&str],
) -> String {
    let params_decl: Vec<String> = param_tys
        .iter()
        .enumerate()
        .map(|(i, ty)| format!("{ty} %a{i}"))
        .collect();
    let args_call: Vec<String> = param_tys
        .iter()
        .enumerate()
        .map(|(i, ty)| format!("{ty} %a{i}"))
        .collect();
    let fn_sig_types = param_tys.join(", ");
    let slot_global = format!("__cinch_isa_slot_{slot}");
    let swap_fn = format!("__cinch_isa_swap_{slot}");

    let call_and_ret = if ret_ty == "void" {
        format!(
            "  musttail call void %target({})\n  ret void\n",
            args_call.join(", ")
        )
    } else {
        format!(
            "  %r = musttail call {ret_ty} %target({})\n  ret {ret_ty} %r\n",
            args_call.join(", ")
        )
    };

    format!(
        "declare {ret_ty} @\"{initial_target}\"({fn_sig_types})\n\
         @\"{slot_global}\" = global ptr @\"{initial_target}\", align 8\n\
         define {ret_ty} @\"{entry}\"({params}) {{\n\
         entry:\n\
           %target = load atomic ptr, ptr @\"{slot_global}\" acquire, align 8\n\
         {call_and_ret}\
         }}\n\
         define ptr @\"{swap_fn}\"(ptr %next) {{\n\
         entry:\n\
           %prev = atomicrmw xchg ptr @\"{slot_global}\", ptr %next acq_rel, align 8\n\
           ret ptr %prev\n\
         }}\n",
        params = params_decl.join(", "),
    )
}

/// Return the canonical atomic swap symbol name for `slot`.
pub fn swap_symbol_name(slot: &str) -> String {
    format!("__cinch_isa_swap_{slot}")
}

/// Return the canonical global pointer slot symbol name for `slot`.
pub fn slot_global_name(slot: &str) -> String {
    format!("__cinch_isa_slot_{slot}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaceable_slot_ir_emits_atomic_musttail_and_swap() {
        let ir = build_replaceable_slot_ir(
            "aes_seal",
            "Net.Tls.Fast.tls-aead-seal-inplace",
            "Net.Tls.Fast.tls-aead-seal-inplace$mv_base",
            "i64",
            &["i64", "i64", "i64"],
        );
        assert!(ir.contains("@\"__cinch_isa_slot_aes_seal\" = global ptr"));
        assert!(ir.contains("load atomic ptr, ptr @\"__cinch_isa_slot_aes_seal\" acquire"));
        assert!(ir.contains("musttail call i64 %target(i64 %a0, i64 %a1, i64 %a2)"));
        assert!(ir.contains("define ptr @\"__cinch_isa_swap_aes_seal\"(ptr %next)"));
        assert!(ir.contains("atomicrmw xchg ptr @\"__cinch_isa_slot_aes_seal\", ptr %next acq_rel"));
    }

    #[test]
    fn native_detected_profile_populates_host_features() {
        let profile = TargetProfile::native_detected();
        assert!(!profile.runtime_dispatch);
        #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
        {
            assert!(profile.features.iter().any(|f| f == "ArmAes"));
            assert!(profile.features.iter().any(|f| f == "ArmPmull"));
            assert!(profile.features.iter().any(|f| f == "ArmCrc32"));
        }
    }
}
