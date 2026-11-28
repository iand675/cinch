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
    mask
}

#[cfg(all(target_arch = "aarch64", target_os = "linux"))]
fn probe_linux_aarch64() -> u64 {
    const AT_HWCAP: usize = 16;
    const AT_HWCAP2: usize = 26;

    // Linux arch/arm64/include/uapi/asm/hwcap.h
    const HWCAP_AES: usize = 1 << 3;
    const HWCAP_PMULL: usize = 1 << 4;
    const HWCAP_SHA2: usize = 1 << 6;
    const HWCAP_CRC32: usize = 1 << 7;
    const HWCAP_SHA3: usize = 1 << 17;
    const HWCAP_ASIMDDP: usize = 1 << 20;
    const HWCAP_SVE: usize = 1 << 22;
    const HWCAP2_I8MM: usize = 1 << 13;

    let hwcap = crate::sys::getauxval(AT_HWCAP);
    let hwcap2 = crate::sys::getauxval(AT_HWCAP2);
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
    if hwcap2 & HWCAP2_I8MM != 0 {
        mask |= ISA_ARM_I8MM;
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
        if os_avx && (leaf7.ecx & (1 << 9) != 0) {
            mask |= ISA_VAES;
        }
    }
    mask
}

fn parse_feature_token(tok: &str) -> u64 {
    match tok.trim().to_ascii_lowercase().as_str() {
        "armaes" | "arm-aes" | "arm_aes" | "+aes" => ISA_ARM_AES,
        "armpmull" | "arm-pmull" | "arm_pmull" | "pmull" => ISA_ARM_PMULL,
        "armcrc32" | "arm-crc32" | "arm_crc32" | "crc32" | "+crc" => ISA_ARM_CRC32,
        "armsha2" | "arm-sha2" | "arm_sha2" | "sha2" => ISA_ARM_SHA2,
        "armsha3" | "arm-sha3" | "arm_sha3" | "sha3" => ISA_ARM_SHA3,
        "armdotprod" | "arm-dotprod" | "arm_dotprod" | "dotprod" => ISA_ARM_DOTPROD,
        "armi8mm" | "arm-i8mm" | "arm_i8mm" | "i8mm" => ISA_ARM_I8MM,
        "armsve" | "arm-sve" | "arm_sve" | "sve" => ISA_ARM_SVE,
        "sse42" | "sse4.2" | "sse4_2" => ISA_SSE42,
        "aesni" | "aes-ni" | "aes_ni" => ISA_AES_NI,
        "clmul" | "pclmul" | "pclmulqdq" => ISA_CLMUL,
        "avx2" => ISA_AVX2,
        "bmi2" => ISA_BMI2,
        "fma" => ISA_FMA,
        "avx512f" | "avx-512f" | "avx512" => ISA_AVX512F,
        "vaes" => ISA_VAES,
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
}
