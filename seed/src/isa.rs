//! Canonical ISA capability registry shared by target profiles, runtime
//! `prim` dispatch, Core multi-versioning, LLVM `target-features` emission,
//! and host-ISA JIT specialization.
//!
//! Bit positions MUST stay in 1:1 agreement with
//! `seed/runtime/src/cpu_features.rs` and `compiler/Cinch.Target.cinch`.

/// Canonical ISA capability metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsaCapability {
    /// Surface capability name used in `when Available <Name>`.
    pub name: &'static str,
    /// Target architecture (`"aarch64"` or `"x86_64"`).
    pub arch: &'static str,
    /// Single-bit mask in `cinch_cpu_features()`.
    pub bit: u64,
    /// LLVM `"target-features"` token (e.g. `"+aes"`).
    pub llvm_feature: &'static str,
}

pub const ISA_ARM_AES: u64 = 1 << 0;
pub const ISA_ARM_PMULL: u64 = 1 << 1;
pub const ISA_ARM_CRC32: u64 = 1 << 2;
pub const ISA_ARM_SHA2: u64 = 1 << 3;
pub const ISA_ARM_SHA3: u64 = 1 << 4;
pub const ISA_ARM_DOTPROD: u64 = 1 << 5;
pub const ISA_ARM_I8MM: u64 = 1 << 6;
pub const ISA_ARM_SVE: u64 = 1 << 7;

pub const ISA_SSE42: u64 = 1 << 8;
pub const ISA_AES_NI: u64 = 1 << 9;
pub const ISA_CLMUL: u64 = 1 << 10;
pub const ISA_AVX2: u64 = 1 << 11;
pub const ISA_BMI2: u64 = 1 << 12;
pub const ISA_FMA: u64 = 1 << 13;
pub const ISA_AVX512F: u64 = 1 << 14;
pub const ISA_VAES: u64 = 1 << 15;

pub const CAPABILITIES: &[IsaCapability] = &[
    IsaCapability { name: "ArmAes", arch: "aarch64", bit: ISA_ARM_AES, llvm_feature: "+aes" },
    IsaCapability { name: "ArmPmull", arch: "aarch64", bit: ISA_ARM_PMULL, llvm_feature: "+aes" },
    IsaCapability { name: "ArmCrc32", arch: "aarch64", bit: ISA_ARM_CRC32, llvm_feature: "+crc" },
    IsaCapability { name: "ArmSha2", arch: "aarch64", bit: ISA_ARM_SHA2, llvm_feature: "+sha2" },
    IsaCapability { name: "ArmSha3", arch: "aarch64", bit: ISA_ARM_SHA3, llvm_feature: "+sha3" },
    IsaCapability { name: "ArmDotProd", arch: "aarch64", bit: ISA_ARM_DOTPROD, llvm_feature: "+dotprod" },
    IsaCapability { name: "ArmI8mm", arch: "aarch64", bit: ISA_ARM_I8MM, llvm_feature: "+i8mm" },
    IsaCapability { name: "ArmSve", arch: "aarch64", bit: ISA_ARM_SVE, llvm_feature: "+sve" },
    IsaCapability { name: "Sse42", arch: "x86_64", bit: ISA_SSE42, llvm_feature: "+sse4.2" },
    IsaCapability { name: "AesNi", arch: "x86_64", bit: ISA_AES_NI, llvm_feature: "+aes" },
    IsaCapability { name: "Clmul", arch: "x86_64", bit: ISA_CLMUL, llvm_feature: "+pclmul" },
    IsaCapability { name: "Avx2", arch: "x86_64", bit: ISA_AVX2, llvm_feature: "+avx2" },
    IsaCapability { name: "Bmi2", arch: "x86_64", bit: ISA_BMI2, llvm_feature: "+bmi2" },
    IsaCapability { name: "Fma", arch: "x86_64", bit: ISA_FMA, llvm_feature: "+fma" },
    IsaCapability { name: "Avx512F", arch: "x86_64", bit: ISA_AVX512F, llvm_feature: "+avx512f" },
    IsaCapability { name: "Vaes", arch: "x86_64", bit: ISA_VAES, llvm_feature: "+vaes" },
];

/// Normalize architecture spellings (`arm64` -> `aarch64`, `amd64` -> `x86_64`).
pub fn canonical_arch(arch: &str) -> &str {
    match arch {
        "arm64" => "aarch64",
        "amd64" => "x86_64",
        other => other,
    }
}

/// Look up a runtime-detectable ISA capability by surface name for `arch`.
/// Accepts qualified names such as `Prim.Wide.ArmAes` by stripping module prefixes.
pub fn lookup_for_arch(arch: &str, name: &str) -> Option<IsaCapability> {
    let arch = canonical_arch(arch);
    let short = name.rsplit('.').next().unwrap_or(name);
    CAPABILITIES
        .iter()
        .copied()
        .find(|c| c.arch == arch && c.name == short)
}

/// Look up any ISA capability by surface name regardless of architecture.
pub fn lookup_by_name(name: &str) -> Option<IsaCapability> {
    let short = name.rsplit('.').next().unwrap_or(name);
    CAPABILITIES.iter().copied().find(|c| c.name == short)
}

/// Convert a bitmask into a deduplicated, deterministic LLVM `"target-features"` string
/// for `arch` (e.g. `"+aes,+crc"`). Returns `None` when `mask == 0`.
pub fn llvm_target_features(arch: &str, mask: u64) -> Option<String> {
    if mask == 0 {
        return None;
    }
    let arch = canonical_arch(arch);
    let mut feats: Vec<&'static str> = Vec::new();
    for cap in CAPABILITIES {
        if cap.arch == arch && (mask & cap.bit) != 0 && !feats.contains(&cap.llvm_feature) {
            feats.push(cap.llvm_feature);
        }
    }
    if feats.is_empty() {
        None
    } else {
        Some(feats.join(","))
    }
}

/// Convert a bitmask into the list of surface capability names (e.g. `["ArmAes", "ArmPmull"]`).
pub fn capability_names_for_mask(arch: &str, mask: u64) -> Vec<String> {
    let arch = canonical_arch(arch);
    let mut out = Vec::new();
    for cap in CAPABILITIES {
        if cap.arch == arch && (mask & cap.bit) != 0 {
            out.push(cap.name.to_string());
        }
    }
    out
}

/// Convert a list of static profile features into their ISA bitmask for `arch`.
pub fn mask_from_profile_features(arch: &str, features: &[String]) -> u64 {
    let mut mask = 0u64;
    for feat in features {
        if let Some(cap) = lookup_for_arch(arch, feat) {
            mask |= cap.bit;
        }
    }
    mask
}

/// Probe the current host CPU's live ISA bitmask directly from OS/CPU hardware.
pub fn detect_host_mask() -> u64 {
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    {
        fn sysctl_flag(name: &std::ffi::CStr) -> bool {
            let mut val: i32 = 0;
            let mut len = std::mem::size_of::<i32>();
            let rc = unsafe {
                libc::sysctlbyname(
                    name.as_ptr(),
                    (&mut val as *mut i32).cast(),
                    &mut len,
                    std::ptr::null_mut(),
                    0,
                )
            };
            rc == 0 && val != 0
        }
        let mut mask = 0u64;
        if sysctl_flag(c"hw.optional.arm.FEAT_AES") {
            mask |= ISA_ARM_AES;
        }
        if sysctl_flag(c"hw.optional.arm.FEAT_PMULL") {
            mask |= ISA_ARM_PMULL;
        }
        if sysctl_flag(c"hw.optional.armv8_crc32") || sysctl_flag(c"hw.optional.arm.FEAT_CRC32") {
            mask |= ISA_ARM_CRC32;
        }
        if sysctl_flag(c"hw.optional.arm.FEAT_SHA256") {
            mask |= ISA_ARM_SHA2;
        }
        if sysctl_flag(c"hw.optional.arm.FEAT_SHA3") {
            mask |= ISA_ARM_SHA3;
        }
        if sysctl_flag(c"hw.optional.arm.FEAT_DotProd") {
            mask |= ISA_ARM_DOTPROD;
        }
        if sysctl_flag(c"hw.optional.arm.FEAT_I8MM") {
            mask |= ISA_ARM_I8MM;
        }
        mask
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        let hwcap = unsafe { libc::getauxval(libc::AT_HWCAP) };
        let hwcap2 = unsafe { libc::getauxval(libc::AT_HWCAP2) };
        let mut mask = 0u64;
        if hwcap & (1 << 3) != 0 {
            mask |= ISA_ARM_AES;
        }
        if hwcap & (1 << 4) != 0 {
            mask |= ISA_ARM_PMULL;
        }
        if hwcap & (1 << 7) != 0 {
            mask |= ISA_ARM_CRC32;
        }
        if hwcap & (1 << 6) != 0 {
            mask |= ISA_ARM_SHA2;
        }
        if hwcap & (1 << 17) != 0 {
            mask |= ISA_ARM_SHA3;
        }
        if hwcap & (1 << 20) != 0 {
            mask |= ISA_ARM_DOTPROD;
        }
        if hwcap & (1 << 22) != 0 {
            mask |= ISA_ARM_SVE;
        }
        if hwcap2 & (1 << 13) != 0 {
            mask |= ISA_ARM_I8MM;
        }
        mask
    }
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{__cpuid, __cpuid_count, _xgetbv};
        let mut mask = 0u64;
        let leaf0 = unsafe { __cpuid(0) };
        if leaf0.eax < 1 {
            return 0;
        }
        let leaf1 = unsafe { __cpuid(1) };
        if leaf1.ecx & (1 << 20) != 0 {
            mask |= ISA_SSE42;
        }
        if leaf1.ecx & (1 << 25) != 0 {
            mask |= ISA_AES_NI;
        }
        if leaf1.ecx & (1 << 1) != 0 {
            mask |= ISA_CLMUL;
        }
        let has_osxsave = leaf1.ecx & (1 << 27) != 0;
        let has_avx = leaf1.ecx & (1 << 28) != 0;
        let xcr0 = if has_osxsave {
            unsafe { _xgetbv(0) }
        } else {
            0
        };
        let os_avx = has_osxsave && has_avx && ((xcr0 & 0x6) == 0x6);
        let os_avx512 = os_avx && ((xcr0 & 0xE6) == 0xE6);
        if os_avx && (leaf1.ecx & (1 << 12) != 0) {
            mask |= ISA_FMA;
        }
        if leaf0.eax >= 7 {
            let leaf7 = unsafe { __cpuid_count(7, 0) };
            if os_avx && (leaf7.ebx & (1 << 5) != 0) {
                mask |= ISA_AVX2;
            }
            if leaf7.ebx & (1 << 8) != 0 {
                mask |= ISA_BMI2;
            }
            if os_avx512 && (leaf7.ebx & (1 << 16) != 0) {
                mask |= ISA_AVX512F;
            }
            if os_avx && (leaf7.ecx & (1 << 9) != 0) {
                mask |= ISA_VAES;
            }
        }
        mask
    }
    #[cfg(not(any(
        all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")),
        target_arch = "x86_64"
    )))]
    {
        0
    }
}

/// Probe the current host CPU's active ISA bitmask (honoring `CINCH_CPU_FEATURES`).
pub fn active_host_mask() -> u64 {
    let hw = detect_host_mask();
    let Ok(raw) = std::env::var("CINCH_CPU_FEATURES") else {
        return hw;
    };
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("auto") || s.eq_ignore_ascii_case("native") {
        return hw;
    }
    if s.eq_ignore_ascii_case("baseline") || s.eq_ignore_ascii_case("none") || s == "0" {
        return 0;
    }
    let (forced, rest) = if let Some(stripped) = s.strip_prefix("force:") {
        (true, stripped)
    } else {
        (false, s)
    };
    let mut wanted = 0u64;
    for part in rest.split(',') {
        if let Some(cap) = lookup_by_name(part.trim()) {
            wanted |= cap.bit;
        }
    }
    if forced { wanted } else { wanted & hw }
}

/// Return the surface capability names supported by the current host CPU
/// (e.g. `["ArmAes", "ArmPmull", "ArmCrc32", "ArmSha2", ...]`).
pub fn detect_host_capability_names(arch: &str) -> Vec<String> {
    capability_names_for_mask(arch, detect_host_mask())
}

/// Canonical deterministic suffix for an ISA bitmask (`"isa_1"`, `"isa_3"`, etc.).
pub fn mask_suffix(mask: u64) -> String {
    format!("isa_{mask:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_and_llvm_features_deterministic() {
        assert_eq!(lookup_for_arch("aarch64", "ArmAes").unwrap().bit, ISA_ARM_AES);
        assert_eq!(lookup_for_arch("arm64", "Prim.Wide.ArmAes").unwrap().bit, ISA_ARM_AES);
        assert!(lookup_for_arch("x86_64", "ArmAes").is_none());
        assert_eq!(
            llvm_target_features("aarch64", ISA_ARM_AES | ISA_ARM_PMULL | ISA_ARM_CRC32).as_deref(),
            Some("+aes,+crc")
        );
        assert_eq!(
            llvm_target_features("x86_64", ISA_AES_NI | ISA_CLMUL | ISA_AVX2).as_deref(),
            Some("+aes,+pclmul,+avx2")
        );
    }

    #[test]
    fn host_probe_runs_cleanly() {
        let mask = detect_host_mask();
        #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
        {
            // Every Apple Silicon chip supports ARMv8 AES, PMULL, and CRC32.
            assert_ne!(mask & ISA_ARM_AES, 0, "expected ArmAes on Apple Silicon");
            assert_ne!(mask & ISA_ARM_PMULL, 0, "expected ArmPmull on Apple Silicon");
            assert_ne!(mask & ISA_ARM_CRC32, 0, "expected ArmCrc32 on Apple Silicon");
        }
        let _ = mask;
    }
}
