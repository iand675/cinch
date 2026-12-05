//! Runtime CPU instruction-set extension (ISA) detection for Cinch artifacts.
//!
//! Exports a cached, lock-free single-load bitmask (`cinch_cpu_features`) used
//! by runtime-dispatched `prim` wrappers and multi-versioned `#[multiversion]`
//! entry points.
//!
//! Bit layout is canonical across `seed/runtime/src/cpu_features.rs`,
//! `seed/src/isa.rs`, and `compiler/Cinch.Target.cinch`:
//!
//! - bit  0 (0x0001): `ArmAes`      (aarch64 `+aes`)
//! - bit  1 (0x0002): `ArmPmull`    (aarch64 `+aes` / FEAT_PMULL)
//! - bit  2 (0x0004): `ArmCrc32`    (aarch64 `+crc`)
//! - bit  3 (0x0008): `ArmSha2`     (aarch64 `+sha2`)
//! - bit  4 (0x0010): `ArmSha3`     (aarch64 `+sha3`)
//! - bit  5 (0x0020): `ArmDotProd`  (aarch64 `+dotprod`)
//! - bit  6 (0x0040): `ArmI8mm`     (aarch64 `+i8mm`)
//! - bit  7 (0x0080): `ArmSve`      (aarch64 `+sve`)
//! - bit  8 (0x0100): `Sse42`       (x86_64 `+sse4.2`)
//! - bit  9 (0x0200): `AesNi`       (x86_64 `+aes`)
//! - bit 10 (0x0400): `Clmul`       (x86_64 `+pclmul`)
//! - bit 11 (0x0800): `Avx2`        (x86_64 `+avx2`)
//! - bit 12 (0x1000): `Bmi2`        (x86_64 `+bmi2`)
//! - bit 13 (0x2000): `Fma`         (x86_64 `+fma`)
//! - bit 14 (0x4000): `Avx512F`     (x86_64 `+avx512f`)
//! - bit 15 (0x8000): `Vaes`        (x86_64 `+vaes`)
//! - bit 16 (0x10000): `ArmSme`     (aarch64 `+sme`)
//! - bit 17 (0x20000): `ArmSme2`    (aarch64 `+sme2`)
//! - bit 18 (0x40000): `ArmSve2`    (aarch64 `+sve2`)
//! - bit 19 (0x80000): `Avx512Bw`   (x86_64 `+avx512bw`)
//! - bit 20 (0x100000): `Avx512Vl`  (x86_64 `+avx512vl`)
//! - bit 21 (0x200000): `Vpclmulqdq` (x86_64 `+vpclmulqdq`)
//! - bit 22 (0x400000): `ShaNi`     (x86_64 `+sha`)
//! - bit 23 (0x800000): `ArmSmeFa64` (aarch64 `+sme-fa64`; full A64 ISA legal in streaming mode)
//!
//! Environment override (`CINCH_CPU_FEATURES`):
//! - unset / `"auto"` : live host hardware probe
//! - `"baseline"` / `"none"` / `"0"` : force `0` (portable baseline fallback)
//! - comma-separated names (e.g. `"ArmAes,ArmPmull"`): mask of listed features,
//!   intersected with live host hardware unless prefixed with `"force:"`.

use std::sync::atomic::{AtomicU64, Ordering};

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

pub const ISA_ARM_SME: u64 = 1 << 16;
pub const ISA_ARM_SME2: u64 = 1 << 17;
pub const ISA_ARM_SVE2: u64 = 1 << 18;
pub const ISA_AVX512BW: u64 = 1 << 19;
pub const ISA_AVX512VL: u64 = 1 << 20;
pub const ISA_VPCLMULQDQ: u64 = 1 << 21;
pub const ISA_SHA_NI: u64 = 1 << 22;
pub const ISA_ARM_SME_FA64: u64 = 1 << 23;

/// Sentinel bit indicating the cache has been initialized (bit 63 is never an ISA feature).
const INITIALIZED_BIT: u64 = 1u64 << 63;

/// Cached feature mask (`INITIALIZED_BIT | active_features`).
static CACHED_FEATURES: AtomicU64 = AtomicU64::new(0);

/// Probe live host CPU ISA capabilities without consulting env overrides.
pub fn probe_host_hardware() -> u64 {
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    {
        probe_macos_aarch64()
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        probe_linux_aarch64()
    }
    #[cfg(target_arch = "x86_64")]
    {
        probe_x86_64()
    }
    #[cfg(not(any(
        all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")),
        target_arch = "x86_64"
    )))]
    {
        0
    }
}

#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
fn probe_macos_aarch64() -> u64 {
    let mut mask = 0u64;
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_AES\0") {
        mask |= ISA_ARM_AES;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_PMULL\0") {
        mask |= ISA_ARM_PMULL;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.armv8_crc32\0")
        || crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_CRC32\0")
    {
        mask |= ISA_ARM_CRC32;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SHA256\0") {
        mask |= ISA_ARM_SHA2;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SHA3\0") {
        mask |= ISA_ARM_SHA3;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_DotProd\0") {
        mask |= ISA_ARM_DOTPROD;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_I8MM\0") {
        mask |= ISA_ARM_I8MM;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME\0") {
        mask |= ISA_ARM_SME;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME2\0") {
        mask |= ISA_ARM_SME2;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME_FA64\0") {
        mask |= ISA_ARM_SME_FA64;
    }
    mask
}

#[cfg(all(target_arch = "aarch64", target_os = "linux"))]
fn probe_linux_aarch64() -> u64 {
    const AT_HWCAP: usize = 16;
    const AT_HWCAP2: usize = 26;

    // Linux arch/arm64/include/uapi/asm/hwcap.h
    const HWCAP_AES: u64 = 1 << 3;
    const HWCAP_PMULL: u64 = 1 << 4;
    const HWCAP_SHA2: u64 = 1 << 6;
    const HWCAP_CRC32: u64 = 1 << 7;
    const HWCAP_SHA3: u64 = 1 << 17;
    const HWCAP_ASIMDDP: u64 = 1 << 20;
    const HWCAP_SVE: u64 = 1 << 22;
    const HWCAP2_SVE2: u64 = 1 << 1;
    const HWCAP2_I8MM: u64 = 1 << 13;
    const HWCAP2_SME: u64 = 1 << 23;
    const HWCAP2_SME2: u64 = 1 << 37;
    const HWCAP2_SME_FA64: u64 = 1 << 30;

    let hwcap = crate::sys::getauxval(AT_HWCAP) as u64;
    let hwcap2 = crate::sys::getauxval(AT_HWCAP2) as u64;
    let mut mask = 0u64;
    if hwcap & HWCAP_AES != 0 {
        mask |= ISA_ARM_AES;
    }
    if hwcap & HWCAP_PMULL != 0 {
        mask |= ISA_ARM_PMULL;
    }
    if hwcap & HWCAP_CRC32 != 0 {
        mask |= ISA_ARM_CRC32;
    }
    if hwcap & HWCAP_SHA2 != 0 {
        mask |= ISA_ARM_SHA2;
    }
    if hwcap & HWCAP_SHA3 != 0 {
        mask |= ISA_ARM_SHA3;
    }
    if hwcap & HWCAP_ASIMDDP != 0 {
        mask |= ISA_ARM_DOTPROD;
    }
    if hwcap & HWCAP_SVE != 0 {
        mask |= ISA_ARM_SVE;
    }
    if hwcap2 & HWCAP2_SVE2 != 0 {
        mask |= ISA_ARM_SVE2;
    }
    if hwcap2 & HWCAP2_I8MM != 0 {
        mask |= ISA_ARM_I8MM;
    }
    if hwcap2 & HWCAP2_SME != 0 {
        mask |= ISA_ARM_SME;
    }
    if hwcap2 & HWCAP2_SME2 != 0 {
        mask |= ISA_ARM_SME2;
    }
    if hwcap2 & HWCAP2_SME_FA64 != 0 {
        mask |= ISA_ARM_SME_FA64;
    }
    mask
}

#[cfg(target_arch = "x86_64")]
fn probe_x86_64() -> u64 {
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
        if leaf7.ebx & (1 << 29) != 0 {
            mask |= ISA_SHA_NI;
        }
        if os_avx512 && (leaf7.ebx & (1 << 30) != 0) {
            mask |= ISA_AVX512BW;
        }
        if os_avx512 && (leaf7.ebx & (1 << 31) != 0) {
            mask |= ISA_AVX512VL;
        }
        if os_avx && (leaf7.ecx & (1 << 9) != 0) {
            mask |= ISA_VAES;
        }
        if os_avx && (leaf7.ecx & (1 << 10) != 0) {
            mask |= ISA_VPCLMULQDQ;
        }
    }
    mask
}

fn parse_feature_token(tok: &str) -> u64 {
    match tok.trim().to_ascii_lowercase().as_str() {
        "armaes" | "arm-aes" | "arm_aes" | "+aes" => ISA_ARM_AES,
        "armpmull" | "arm-pmull" | "arm_pmull" | "pmull" => ISA_ARM_PMULL,
        "armcrc32" | "arm-crc32" | "arm_crc32" | "crc32" | "+crc" => ISA_ARM_CRC32,
        "armsha2" | "arm-sha2" | "arm_sha2" | "sha2" | "+sha2" => ISA_ARM_SHA2,
        "armsha3" | "arm-sha3" | "arm_sha3" | "sha3" | "+sha3" => ISA_ARM_SHA3,
        "armdotprod" | "arm-dotprod" | "arm_dotprod" | "dotprod" | "+dotprod" => ISA_ARM_DOTPROD,
        "armi8mm" | "arm-i8mm" | "arm_i8mm" | "i8mm" | "+i8mm" => ISA_ARM_I8MM,
        "armsve" | "arm-sve" | "arm_sve" | "sve" | "+sve" => ISA_ARM_SVE,
        "armsme" | "arm-sme" | "arm_sme" | "sme" | "+sme" => ISA_ARM_SME,
        "armsme2" | "arm-sme2" | "arm_sme2" | "sme2" | "+sme2" => ISA_ARM_SME2,
        "armsve2" | "arm-sve2" | "arm_sve2" | "sve2" | "+sve2" => ISA_ARM_SVE2,
        "sse42" | "sse4.2" | "sse4_2" | "+sse4.2" => ISA_SSE42,
        "aesni" | "aes-ni" | "aes_ni" => ISA_AES_NI,
        "clmul" | "pclmul" | "pclmulqdq" | "+pclmul" => ISA_CLMUL,
        "avx2" | "+avx2" => ISA_AVX2,
        "bmi2" | "+bmi2" => ISA_BMI2,
        "fma" | "+fma" => ISA_FMA,
        "avx512f" | "avx-512f" | "avx512" | "+avx512f" => ISA_AVX512F,
        "vaes" | "+vaes" => ISA_VAES,
        "avx512bw" | "avx-512bw" | "avx512_bw" | "+avx512bw" => ISA_AVX512BW,
        "avx512vl" | "avx-512vl" | "avx512_vl" | "+avx512vl" => ISA_AVX512VL,
        "vpclmulqdq" | "vpclmul" | "+vpclmulqdq" => ISA_VPCLMULQDQ,
        "shani" | "sha-ni" | "sha_ni" | "sha" | "+sha" => ISA_SHA_NI,
        "armsmefa64" | "arm-sme-fa64" | "arm_sme_fa64" | "smefa64" | "sme-fa64" | "sme_fa64" | "+sme-fa64" => ISA_ARM_SME_FA64,
        _ => 0,
    }
}

fn compute_initial_features() -> u64 {
    let hw = probe_host_hardware();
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
        wanted |= parse_feature_token(part);
    }
    if forced {
        wanted
    } else {
        wanted & hw
    }
}

#[inline(never)]
fn init_features_slow() -> u64 {
    let bits = compute_initial_features() & !INITIALIZED_BIT;
    CACHED_FEATURES.store(bits | INITIALIZED_BIT, Ordering::Release);
    bits
}

/// Return the cached 64-bit host ISA capability bitmask.
#[no_mangle]
pub extern "C" fn cinch_cpu_features() -> u64 {
    let v = CACHED_FEATURES.load(Ordering::Relaxed);
    if v & INITIALIZED_BIT != 0 {
        return v & !INITIALIZED_BIT;
    }
    init_features_slow()
}

/// Return `1` when every bit in `mask` is supported by the active host CPU mask, else `0`.
#[no_mangle]
pub extern "C" fn cinch_cpu_has_feature(mask: u64) -> u32 {
    let active = cinch_cpu_features();
    if (active & mask) == mask {
        1
    } else {
        0
    }
}

/// Override the cached runtime CPU feature bitmask (for deterministic testing).
#[no_mangle]
pub extern "C" fn cinch_cpu_set_override(mask: u64) {
    CACHED_FEATURES.store((mask & !INITIALIZED_BIT) | INITIALIZED_BIT, Ordering::Release);
}

/// Clear any runtime CPU feature override and re-probe on the next call.
#[no_mangle]
pub extern "C" fn cinch_cpu_clear_override() {
    CACHED_FEATURES.store(0, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_and_query_roundtrip() {
        cinch_cpu_set_override(ISA_ARM_AES | ISA_ARM_CRC32);
        assert_eq!(cinch_cpu_features(), ISA_ARM_AES | ISA_ARM_CRC32);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_AES), 1);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_AES | ISA_ARM_CRC32), 1);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_SHA3), 0);
        cinch_cpu_set_override(0);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_AES), 0);
        assert_eq!(cinch_cpu_has_feature(0), 1);
        cinch_cpu_clear_override();
    }

    #[test]
    fn parse_all_23_tokens_case_insensitive() {
        let cases: &[(&str, u64)] = &[
            ("ArmAes", ISA_ARM_AES),
            ("ArmPmull", ISA_ARM_PMULL),
            ("ArmCrc32", ISA_ARM_CRC32),
            ("ArmSha2", ISA_ARM_SHA2),
            ("ArmSha3", ISA_ARM_SHA3),
            ("ArmDotProd", ISA_ARM_DOTPROD),
            ("ArmI8mm", ISA_ARM_I8MM),
            ("ArmSve", ISA_ARM_SVE),
            ("Sse42", ISA_SSE42),
            ("AesNi", ISA_AES_NI),
            ("Clmul", ISA_CLMUL),
            ("Avx2", ISA_AVX2),
            ("Bmi2", ISA_BMI2),
            ("Fma", ISA_FMA),
            ("Avx512F", ISA_AVX512F),
            ("Vaes", ISA_VAES),
            ("ArmSme", ISA_ARM_SME),
            ("ArmSme2", ISA_ARM_SME2),
            ("ArmSve2", ISA_ARM_SVE2),
            ("Avx512Bw", ISA_AVX512BW),
            ("Avx512Vl", ISA_AVX512VL),
            ("Vpclmulqdq", ISA_VPCLMULQDQ),
            ("ShaNi", ISA_SHA_NI),
            ("ArmSmeFa64", ISA_ARM_SME_FA64),
        ];
        assert_eq!(cases.len(), 24);
        for &(name, bit) in cases {
            assert_eq!(parse_feature_token(name), bit, "name={name}");
            assert_eq!(parse_feature_token(&name.to_ascii_lowercase()), bit);
            assert_eq!(parse_feature_token(&name.to_ascii_uppercase()), bit);
        }
    }
}
