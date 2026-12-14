//! Runtime CPU instruction-set extension (ISA) detection for Cinch artifacts.
//!
//! Exports a cached, lock-free bitmask (`cinch_cpu_features` for word 0 and
//! `cinch_cpu_features_word(word)` for multi-word expansion beyond 64 bits)
//! used by runtime-dispatched `prim` wrappers and multi-versioned
//! `#[multiversion]` entry points.
//!
//! Each architecture owns its own independent contiguous bitspace starting at
//! bit 0. Bit layout is 1:1 with `seed/src/isa.rs` and `compiler/cinch/target.cinch`.
//!
//! Environment override (`CINCH_CPU_FEATURES`):
//! - unset / `"auto"` / `"native"` : live host hardware probe
//! - `"baseline"` / `"none"` / `"0"` : force `0` (portable baseline fallback)
//! - comma-separated names (e.g. `"ArmAes,ArmPmull"`): mask of listed features,
//!   intersected with live host hardware unless prefixed with `"force:"`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

// ---------------------------------------------------------------------------
// AArch64 word-0 capabilities (bits 0..46)
// ---------------------------------------------------------------------------
pub const ISA_ARM_AES: u64 = 1 << 0;
pub const ISA_ARM_PMULL: u64 = 1 << 1;
pub const ISA_ARM_CRC32: u64 = 1 << 2;
pub const ISA_ARM_SHA2: u64 = 1 << 3;
pub const ISA_ARM_SHA3: u64 = 1 << 4;
pub const ISA_ARM_DOTPROD: u64 = 1 << 5;
pub const ISA_ARM_I8MM: u64 = 1 << 6;
pub const ISA_ARM_SVE: u64 = 1 << 7;
pub const ISA_ARM_SVE2: u64 = 1 << 8;
pub const ISA_ARM_SME: u64 = 1 << 9;
pub const ISA_ARM_SME2: u64 = 1 << 10;
pub const ISA_ARM_SME_FA64: u64 = 1 << 11;
pub const ISA_ARM_SHA512: u64 = 1 << 12;
pub const ISA_ARM_SM3: u64 = 1 << 13;
pub const ISA_ARM_SM4: u64 = 1 << 14;
pub const ISA_ARM_LSE: u64 = 1 << 15;
pub const ISA_ARM_LSE2: u64 = 1 << 16;
pub const ISA_ARM_RCPC: u64 = 1 << 17;
pub const ISA_ARM_RCPC2: u64 = 1 << 18;
pub const ISA_ARM_RCPC3: u64 = 1 << 19;
pub const ISA_ARM_FP16: u64 = 1 << 20;
pub const ISA_ARM_FHM: u64 = 1 << 21;
pub const ISA_ARM_BF16: u64 = 1 << 22;
pub const ISA_ARM_FCMA: u64 = 1 << 23;
pub const ISA_ARM_JSCVT: u64 = 1 << 24;
pub const ISA_ARM_FRINTTS: u64 = 1 << 25;
pub const ISA_ARM_FLAGM: u64 = 1 << 26;
pub const ISA_ARM_FLAGM2: u64 = 1 << 27;
pub const ISA_ARM_RDM: u64 = 1 << 28;
pub const ISA_ARM_DIT: u64 = 1 << 29;
pub const ISA_ARM_SB: u64 = 1 << 30;
pub const ISA_ARM_RAND: u64 = 1 << 31;
pub const ISA_ARM_BTI: u64 = 1 << 32;
pub const ISA_ARM_PACA: u64 = 1 << 33;
pub const ISA_ARM_MTE: u64 = 1 << 34;
pub const ISA_ARM_MOPS: u64 = 1 << 35;
pub const ISA_ARM_CSSC: u64 = 1 << 36;
pub const ISA_ARM_DGH: u64 = 1 << 37;
pub const ISA_ARM_SVE2_AES: u64 = 1 << 38;
pub const ISA_ARM_SVE2_PMULL: u64 = 1 << 39;
pub const ISA_ARM_SVE2_BITPERM: u64 = 1 << 40;
pub const ISA_ARM_SVE2_SHA3: u64 = 1 << 41;
pub const ISA_ARM_SVE2_SM4: u64 = 1 << 42;
pub const ISA_ARM_SME_I16I64: u64 = 1 << 43;
pub const ISA_ARM_SME_F64F64: u64 = 1 << 44;
pub const ISA_ARM_SME2P1: u64 = 1 << 45;
pub const ISA_ARM_SVE2P1: u64 = 1 << 46;

// ---------------------------------------------------------------------------
// x86_64 word-0 capabilities (bits 0..47 — independent of AArch64)
// ---------------------------------------------------------------------------
pub const ISA_SSE3: u64 = 1 << 0;
pub const ISA_SSSE3: u64 = 1 << 1;
pub const ISA_SSE41: u64 = 1 << 2;
pub const ISA_SSE42: u64 = 1 << 3;
pub const ISA_POPCNT: u64 = 1 << 4;
pub const ISA_AES_NI: u64 = 1 << 5;
pub const ISA_CLMUL: u64 = 1 << 6;
pub const ISA_AVX: u64 = 1 << 7;
pub const ISA_AVX2: u64 = 1 << 8;
pub const ISA_FMA: u64 = 1 << 9;
pub const ISA_F16C: u64 = 1 << 10;
pub const ISA_BMI1: u64 = 1 << 11;
pub const ISA_BMI2: u64 = 1 << 12;
pub const ISA_LZCNT: u64 = 1 << 13;
pub const ISA_MOVBE: u64 = 1 << 14;
pub const ISA_ADX: u64 = 1 << 15;
pub const ISA_RDRAND: u64 = 1 << 16;
pub const ISA_RDSEED: u64 = 1 << 17;
pub const ISA_FSGSBASE: u64 = 1 << 18;
pub const ISA_SHA_NI: u64 = 1 << 19;
pub const ISA_GFNI: u64 = 1 << 20;
pub const ISA_VAES: u64 = 1 << 21;
pub const ISA_VPCLMULQDQ: u64 = 1 << 22;
pub const ISA_AVX512F: u64 = 1 << 23;
pub const ISA_AVX512DQ: u64 = 1 << 24;
pub const ISA_AVX512IFMA: u64 = 1 << 25;
pub const ISA_AVX512CD: u64 = 1 << 26;
pub const ISA_AVX512BW: u64 = 1 << 27;
pub const ISA_AVX512VL: u64 = 1 << 28;
pub const ISA_AVX512VBMI: u64 = 1 << 29;
pub const ISA_AVX512VBMI2: u64 = 1 << 30;
pub const ISA_AVX512VNNI: u64 = 1 << 31;
pub const ISA_AVX512BITALG: u64 = 1 << 32;
pub const ISA_AVX512VPOPCNTDQ: u64 = 1 << 33;
pub const ISA_AVX512BF16: u64 = 1 << 34;
pub const ISA_AVX512FP16: u64 = 1 << 35;
pub const ISA_AVX_VNNI: u64 = 1 << 36;
pub const ISA_AVX_IFMA: u64 = 1 << 37;
pub const ISA_AVX_NE_CONVERT: u64 = 1 << 38;
pub const ISA_AVX_VNNI_INT8: u64 = 1 << 39;
pub const ISA_AVX_VNNI_INT16: u64 = 1 << 40;
pub const ISA_SHA512_NI: u64 = 1 << 41;
pub const ISA_SM3_NI: u64 = 1 << 42;
pub const ISA_SM4_NI: u64 = 1 << 43;
pub const ISA_AMX_TILE: u64 = 1 << 44;
pub const ISA_AMX_INT8: u64 = 1 << 45;
pub const ISA_AMX_BF16: u64 = 1 << 46;
pub const ISA_AVX10_1: u64 = 1 << 47;

/// Multi-word cache (all 64 bits of each word are usable).
static INITIALIZED: AtomicBool = AtomicBool::new(false);
static CACHED_WORD0: AtomicU64 = AtomicU64::new(0);
static CACHED_WORD1: AtomicU64 = AtomicU64::new(0);

/// Probe live host CPU ISA capabilities (word 0, word 1) without consulting env overrides.
pub fn probe_host_hardware_words() -> (u64, u64) {
    #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
    {
        (probe_macos_aarch64(), 0)
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        (probe_linux_aarch64(), 0)
    }
    #[cfg(target_arch = "x86_64")]
    {
        (probe_x86_64(), 0)
    }
    #[cfg(not(any(
        all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")),
        target_arch = "x86_64"
    )))]
    {
        (0, 0)
    }
}

/// Probe live host CPU ISA capabilities (word 0) without consulting env overrides.
pub fn probe_host_hardware() -> u64 {
    probe_host_hardware_words().0
}

#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
fn probe_macos_aarch64() -> u64 {
    let mut mask = 0u64;
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_AES\0") { mask |= ISA_ARM_AES; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_PMULL\0") { mask |= ISA_ARM_PMULL; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.armv8_crc32\0")
        || crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_CRC32\0")
    {
        mask |= ISA_ARM_CRC32;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SHA256\0") { mask |= ISA_ARM_SHA2; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SHA3\0") { mask |= ISA_ARM_SHA3; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_DotProd\0") { mask |= ISA_ARM_DOTPROD; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_I8MM\0") { mask |= ISA_ARM_I8MM; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME\0") { mask |= ISA_ARM_SME; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME2\0") { mask |= ISA_ARM_SME2; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME_FA64\0") { mask |= ISA_ARM_SME_FA64; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SHA512\0") { mask |= ISA_ARM_SHA512; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_LSE\0")
        || crate::sys::sysctl_flag_nul(b"hw.optional.armv8_1_atomics\0")
    {
        mask |= ISA_ARM_LSE;
    }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_LSE2\0") { mask |= ISA_ARM_LSE2; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_LRCPC\0") { mask |= ISA_ARM_RCPC; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_LRCPC2\0") { mask |= ISA_ARM_RCPC2; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_LRCPC3\0") { mask |= ISA_ARM_RCPC3; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_FP16\0") { mask |= ISA_ARM_FP16; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_FHM\0") { mask |= ISA_ARM_FHM; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_BF16\0") { mask |= ISA_ARM_BF16; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_FCMA\0") { mask |= ISA_ARM_FCMA; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_JSCVT\0") { mask |= ISA_ARM_JSCVT; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_FRINTTS\0") { mask |= ISA_ARM_FRINTTS; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_FlagM\0") { mask |= ISA_ARM_FLAGM; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_FlagM2\0") { mask |= ISA_ARM_FLAGM2; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_RDM\0") { mask |= ISA_ARM_RDM; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_DIT\0") { mask |= ISA_ARM_DIT; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SB\0") { mask |= ISA_ARM_SB; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_BTI\0") { mask |= ISA_ARM_BTI; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_PAuth\0") { mask |= ISA_ARM_PACA; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME_I16I64\0") { mask |= ISA_ARM_SME_I16I64; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME_F64F64\0") { mask |= ISA_ARM_SME_F64F64; }
    if crate::sys::sysctl_flag_nul(b"hw.optional.arm.FEAT_SME2p1\0") { mask |= ISA_ARM_SME2P1; }
    mask
}

#[cfg(all(target_arch = "aarch64", target_os = "linux"))]
fn probe_linux_aarch64() -> u64 {
    const AT_HWCAP: usize = 16;
    const AT_HWCAP2: usize = 26;

    let hwcap = crate::sys::getauxval(AT_HWCAP) as u64;
    let hwcap2 = crate::sys::getauxval(AT_HWCAP2) as u64;
    let mut mask = 0u64;
    if hwcap & (1u64 << 3) != 0 { mask |= ISA_ARM_AES; }
    if hwcap & (1u64 << 4) != 0 { mask |= ISA_ARM_PMULL; }
    if hwcap & (1u64 << 6) != 0 { mask |= ISA_ARM_SHA2; }
    if hwcap & (1u64 << 7) != 0 { mask |= ISA_ARM_CRC32; }
    if hwcap & (1u64 << 8) != 0 { mask |= ISA_ARM_LSE; }
    if (hwcap & ((1u64 << 9) | (1u64 << 10))) == ((1u64 << 9) | (1u64 << 10)) { mask |= ISA_ARM_FP16; }
    if hwcap & (1u64 << 12) != 0 { mask |= ISA_ARM_RDM; }
    if hwcap & (1u64 << 13) != 0 { mask |= ISA_ARM_JSCVT; }
    if hwcap & (1u64 << 14) != 0 { mask |= ISA_ARM_FCMA; }
    if hwcap & (1u64 << 15) != 0 { mask |= ISA_ARM_RCPC; }
    if hwcap & (1u64 << 17) != 0 { mask |= ISA_ARM_SHA3; }
    if hwcap & (1u64 << 18) != 0 { mask |= ISA_ARM_SM3; }
    if hwcap & (1u64 << 19) != 0 { mask |= ISA_ARM_SM4; }
    if hwcap & (1u64 << 20) != 0 { mask |= ISA_ARM_DOTPROD; }
    if hwcap & (1u64 << 21) != 0 { mask |= ISA_ARM_SHA512; }
    if hwcap & (1u64 << 22) != 0 { mask |= ISA_ARM_SVE; }
    if hwcap & (1u64 << 23) != 0 { mask |= ISA_ARM_FHM; }
    if hwcap & (1u64 << 24) != 0 { mask |= ISA_ARM_DIT; }
    if hwcap & (1u64 << 25) != 0 { mask |= ISA_ARM_LSE2; }
    if hwcap & (1u64 << 26) != 0 { mask |= ISA_ARM_RCPC2; }
    if hwcap & (1u64 << 27) != 0 { mask |= ISA_ARM_FLAGM; }
    if hwcap & (1u64 << 29) != 0 { mask |= ISA_ARM_SB; }
    if hwcap & (1u64 << 30) != 0 { mask |= ISA_ARM_PACA; }
    if hwcap2 & (1u64 << 1) != 0 { mask |= ISA_ARM_SVE2; }
    if hwcap2 & (1u64 << 2) != 0 { mask |= ISA_ARM_SVE2_AES; }
    if hwcap2 & (1u64 << 3) != 0 { mask |= ISA_ARM_SVE2_PMULL; }
    if hwcap2 & (1u64 << 4) != 0 { mask |= ISA_ARM_SVE2_BITPERM; }
    if hwcap2 & (1u64 << 5) != 0 { mask |= ISA_ARM_SVE2_SHA3; }
    if hwcap2 & (1u64 << 6) != 0 { mask |= ISA_ARM_SVE2_SM4; }
    if hwcap2 & (1u64 << 7) != 0 { mask |= ISA_ARM_FLAGM2; }
    if hwcap2 & (1u64 << 8) != 0 { mask |= ISA_ARM_FRINTTS; }
    if hwcap2 & (1u64 << 13) != 0 { mask |= ISA_ARM_I8MM; }
    if hwcap2 & (1u64 << 14) != 0 { mask |= ISA_ARM_BF16; }
    if hwcap2 & (1u64 << 15) != 0 { mask |= ISA_ARM_DGH; }
    if hwcap2 & (1u64 << 16) != 0 { mask |= ISA_ARM_RAND; }
    if hwcap2 & (1u64 << 17) != 0 { mask |= ISA_ARM_BTI; }
    if hwcap2 & (1u64 << 18) != 0 { mask |= ISA_ARM_MTE; }
    if hwcap2 & (1u64 << 23) != 0 { mask |= ISA_ARM_SME; }
    if hwcap2 & (1u64 << 24) != 0 { mask |= ISA_ARM_SME_I16I64; }
    if hwcap2 & (1u64 << 25) != 0 { mask |= ISA_ARM_SME_F64F64; }
    if hwcap2 & (1u64 << 30) != 0 { mask |= ISA_ARM_SME_FA64; }
    if hwcap2 & (1u64 << 34) != 0 { mask |= ISA_ARM_CSSC; }
    if hwcap2 & (1u64 << 36) != 0 { mask |= ISA_ARM_SVE2P1; }
    if hwcap2 & (1u64 << 37) != 0 { mask |= ISA_ARM_SME2; }
    if hwcap2 & (1u64 << 38) != 0 { mask |= ISA_ARM_SME2P1; }
    if hwcap2 & (1u64 << 43) != 0 { mask |= ISA_ARM_MOPS; }
    if hwcap2 & (1u64 << 46) != 0 { mask |= ISA_ARM_RCPC3; }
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
    if leaf1.ecx & (1 << 0) != 0 { mask |= ISA_SSE3; }
    if leaf1.ecx & (1 << 1) != 0 { mask |= ISA_CLMUL; }
    if leaf1.ecx & (1 << 9) != 0 { mask |= ISA_SSSE3; }
    if leaf1.ecx & (1 << 19) != 0 { mask |= ISA_SSE41; }
    if leaf1.ecx & (1 << 20) != 0 { mask |= ISA_SSE42; }
    if leaf1.ecx & (1 << 22) != 0 { mask |= ISA_MOVBE; }
    if leaf1.ecx & (1 << 23) != 0 { mask |= ISA_POPCNT; }
    if leaf1.ecx & (1 << 25) != 0 { mask |= ISA_AES_NI; }
    if leaf1.ecx & (1 << 30) != 0 { mask |= ISA_RDRAND; }

    let has_osxsave = leaf1.ecx & (1 << 27) != 0;
    let has_avx = leaf1.ecx & (1 << 28) != 0;
    let xcr0 = if has_osxsave { unsafe { _xgetbv(0) } } else { 0 };
    let os_avx = has_osxsave && has_avx && ((xcr0 & 0x6) == 0x6);
    let os_avx512 = os_avx && ((xcr0 & 0xE6) == 0xE6);
    let os_amx = os_avx && ((xcr0 & (0x3 << 17)) == (0x3 << 17));

    if os_avx { mask |= ISA_AVX; }
    if os_avx && (leaf1.ecx & (1 << 12) != 0) { mask |= ISA_FMA; }
    if os_avx && (leaf1.ecx & (1 << 29) != 0) { mask |= ISA_F16C; }

    let ext0 = unsafe { __cpuid(0x8000_0000) };
    if ext0.eax >= 0x8000_0001 {
        let ext1 = unsafe { __cpuid(0x8000_0001) };
        if ext1.ecx & (1 << 5) != 0 { mask |= ISA_LZCNT; }
    }

    if leaf0.eax >= 7 {
        let leaf7 = unsafe { __cpuid_count(7, 0) };
        if leaf7.ebx & (1 << 0) != 0 { mask |= ISA_FSGSBASE; }
        if leaf7.ebx & (1 << 3) != 0 { mask |= ISA_BMI1; }
        if os_avx && (leaf7.ebx & (1 << 5) != 0) { mask |= ISA_AVX2; }
        if leaf7.ebx & (1 << 8) != 0 { mask |= ISA_BMI2; }
        if os_avx512 && (leaf7.ebx & (1 << 16) != 0) { mask |= ISA_AVX512F; }
        if os_avx512 && (leaf7.ebx & (1 << 17) != 0) { mask |= ISA_AVX512DQ; }
        if leaf7.ebx & (1 << 18) != 0 { mask |= ISA_RDSEED; }
        if leaf7.ebx & (1 << 19) != 0 { mask |= ISA_ADX; }
        if os_avx512 && (leaf7.ebx & (1 << 21) != 0) { mask |= ISA_AVX512IFMA; }
        if os_avx512 && (leaf7.ebx & (1 << 28) != 0) { mask |= ISA_AVX512CD; }
        if leaf7.ebx & (1 << 29) != 0 { mask |= ISA_SHA_NI; }
        if os_avx512 && (leaf7.ebx & (1 << 30) != 0) { mask |= ISA_AVX512BW; }
        if os_avx512 && (leaf7.ebx & (1 << 31) != 0) { mask |= ISA_AVX512VL; }

        if os_avx512 && (leaf7.ecx & (1 << 1) != 0) { mask |= ISA_AVX512VBMI; }
        if os_avx512 && (leaf7.ecx & (1 << 6) != 0) { mask |= ISA_AVX512VBMI2; }
        if leaf7.ecx & (1 << 8) != 0 { mask |= ISA_GFNI; }
        if os_avx && (leaf7.ecx & (1 << 9) != 0) { mask |= ISA_VAES; }
        if os_avx && (leaf7.ecx & (1 << 10) != 0) { mask |= ISA_VPCLMULQDQ; }
        if os_avx512 && (leaf7.ecx & (1 << 11) != 0) { mask |= ISA_AVX512VNNI; }
        if os_avx512 && (leaf7.ecx & (1 << 12) != 0) { mask |= ISA_AVX512BITALG; }
        if os_avx512 && (leaf7.ecx & (1 << 14) != 0) { mask |= ISA_AVX512VPOPCNTDQ; }

        if os_amx && (leaf7.edx & (1 << 22) != 0) { mask |= ISA_AMX_BF16; }
        if os_avx512 && (leaf7.edx & (1 << 23) != 0) { mask |= ISA_AVX512FP16; }
        if os_amx && (leaf7.edx & (1 << 24) != 0) { mask |= ISA_AMX_TILE; }
        if os_amx && (leaf7.edx & (1 << 25) != 0) { mask |= ISA_AMX_INT8; }

        if leaf7.eax >= 1 {
            let leaf7_1 = unsafe { __cpuid_count(7, 1) };
            if os_avx && (leaf7_1.eax & (1 << 0) != 0) { mask |= ISA_SHA512_NI; }
            if os_avx && (leaf7_1.eax & (1 << 1) != 0) { mask |= ISA_SM3_NI; }
            if os_avx && (leaf7_1.eax & (1 << 2) != 0) { mask |= ISA_SM4_NI; }
            if os_avx && (leaf7_1.eax & (1 << 4) != 0) { mask |= ISA_AVX_VNNI; }
            if os_avx512 && (leaf7_1.eax & (1 << 5) != 0) { mask |= ISA_AVX512BF16; }
            if os_avx && (leaf7_1.eax & (1 << 23) != 0) { mask |= ISA_AVX_IFMA; }
            if os_avx && (leaf7_1.edx & (1 << 4) != 0) { mask |= ISA_AVX_VNNI_INT8; }
            if os_avx && (leaf7_1.edx & (1 << 5) != 0) { mask |= ISA_AVX_NE_CONVERT; }
            if os_avx && (leaf7_1.edx & (1 << 10) != 0) { mask |= ISA_AVX_VNNI_INT16; }
            if os_avx512 && (leaf7_1.edx & (1 << 19) != 0) { mask |= ISA_AVX10_1; }
        }
    }
    mask
}

fn normalize_token(tok: &str) -> String {
    tok.trim()
        .trim_start_matches('+')
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | '.'))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn parse_aarch64_token(norm: &str) -> u64 {
    match norm {
        "armaes" | "aes" => ISA_ARM_AES,
        "armpmull" | "pmull" => ISA_ARM_PMULL,
        "armcrc32" | "crc32" | "crc" => ISA_ARM_CRC32,
        "armsha2" | "sha2" => ISA_ARM_SHA2,
        "armsha3" | "sha3" => ISA_ARM_SHA3,
        "armdotprod" | "dotprod" => ISA_ARM_DOTPROD,
        "armi8mm" | "i8mm" => ISA_ARM_I8MM,
        "armsve" | "sve" => ISA_ARM_SVE,
        "armsve2" | "sve2" => ISA_ARM_SVE2,
        "armsme" | "sme" => ISA_ARM_SME,
        "armsme2" | "sme2" => ISA_ARM_SME2,
        "armsmefa64" | "smefa64" => ISA_ARM_SME_FA64,
        "armsha512" | "sha512" => ISA_ARM_SHA512,
        "armsm3" | "sm3" => ISA_ARM_SM3,
        "armsm4" | "sm4" => ISA_ARM_SM4,
        "armlse" | "lse" | "atomics" => ISA_ARM_LSE,
        "armlse2" | "lse2" => ISA_ARM_LSE2,
        "armrcpc" | "rcpc" | "lrcpc" => ISA_ARM_RCPC,
        "armrcpc2" | "rcpc2" | "lrcpc2" => ISA_ARM_RCPC2,
        "armrcpc3" | "rcpc3" | "lrcpc3" => ISA_ARM_RCPC3,
        "armfp16" | "fp16" | "fullfp16" => ISA_ARM_FP16,
        "armfhm" | "fhm" | "fp16fml" => ISA_ARM_FHM,
        "armbf16" | "bf16" => ISA_ARM_BF16,
        "armfcma" | "fcma" | "complxnum" => ISA_ARM_FCMA,
        "armjscvt" | "jscvt" | "jsconv" => ISA_ARM_JSCVT,
        "armfrintts" | "frintts" | "fptoint" => ISA_ARM_FRINTTS,
        "armflagm" | "flagm" => ISA_ARM_FLAGM,
        "armflagm2" | "flagm2" => ISA_ARM_FLAGM2,
        "armrdm" | "rdm" => ISA_ARM_RDM,
        "armdit" | "dit" => ISA_ARM_DIT,
        "armsb" | "sb" => ISA_ARM_SB,
        "armrand" | "rand" | "rng" => ISA_ARM_RAND,
        "armbti" | "bti" => ISA_ARM_BTI,
        "armpaca" | "paca" | "pauth" => ISA_ARM_PACA,
        "armmte" | "mte" => ISA_ARM_MTE,
        "armmops" | "mops" => ISA_ARM_MOPS,
        "armcssc" | "cssc" => ISA_ARM_CSSC,
        "armdgh" | "dgh" => ISA_ARM_DGH,
        "armsve2aes" | "sve2aes" => ISA_ARM_SVE2_AES,
        "armsve2pmull" | "sve2pmull" => ISA_ARM_SVE2_PMULL,
        "armsve2bitperm" | "sve2bitperm" => ISA_ARM_SVE2_BITPERM,
        "armsve2sha3" | "sve2sha3" => ISA_ARM_SVE2_SHA3,
        "armsve2sm4" | "sve2sm4" => ISA_ARM_SVE2_SM4,
        "armsmei16i64" | "smei16i64" => ISA_ARM_SME_I16I64,
        "armsmef64f64" | "smef64f64" => ISA_ARM_SME_F64F64,
        "armsme2p1" | "sme2p1" => ISA_ARM_SME2P1,
        "armsve2p1" | "sve2p1" => ISA_ARM_SVE2P1,
        _ => 0,
    }
}

#[cfg(any(target_arch = "x86_64", test))]
fn parse_x86_64_token(norm: &str) -> u64 {
    match norm {
        "sse3" => ISA_SSE3,
        "ssse3" => ISA_SSSE3,
        "sse41" => ISA_SSE41,
        "sse42" => ISA_SSE42,
        "popcnt" => ISA_POPCNT,
        "aesni" | "aes" => ISA_AES_NI,
        "clmul" | "pclmul" | "pclmulqdq" => ISA_CLMUL,
        "avx" => ISA_AVX,
        "avx2" => ISA_AVX2,
        "fma" => ISA_FMA,
        "f16c" => ISA_F16C,
        "bmi1" | "bmi" => ISA_BMI1,
        "bmi2" => ISA_BMI2,
        "lzcnt" => ISA_LZCNT,
        "movbe" => ISA_MOVBE,
        "adx" => ISA_ADX,
        "rdrand" | "rdrnd" => ISA_RDRAND,
        "rdseed" => ISA_RDSEED,
        "fsgsbase" => ISA_FSGSBASE,
        "shani" | "sha" => ISA_SHA_NI,
        "gfni" => ISA_GFNI,
        "vaes" => ISA_VAES,
        "vpclmulqdq" | "vpclmul" => ISA_VPCLMULQDQ,
        "avx512f" | "avx512" => ISA_AVX512F,
        "avx512dq" => ISA_AVX512DQ,
        "avx512ifma" => ISA_AVX512IFMA,
        "avx512cd" => ISA_AVX512CD,
        "avx512bw" => ISA_AVX512BW,
        "avx512vl" => ISA_AVX512VL,
        "avx512vbmi" => ISA_AVX512VBMI,
        "avx512vbmi2" => ISA_AVX512VBMI2,
        "avx512vnni" => ISA_AVX512VNNI,
        "avx512bitalg" => ISA_AVX512BITALG,
        "avx512vpopcntdq" => ISA_AVX512VPOPCNTDQ,
        "avx512bf16" => ISA_AVX512BF16,
        "avx512fp16" => ISA_AVX512FP16,
        "avxvnni" => ISA_AVX_VNNI,
        "avxifma" => ISA_AVX_IFMA,
        "avxneconvert" => ISA_AVX_NE_CONVERT,
        "avxvnniint8" => ISA_AVX_VNNI_INT8,
        "avxvnniint16" => ISA_AVX_VNNI_INT16,
        "sha512ni" | "sha512" => ISA_SHA512_NI,
        "sm3ni" | "sm3" => ISA_SM3_NI,
        "sm4ni" | "sm4" => ISA_SM4_NI,
        "amxtile" => ISA_AMX_TILE,
        "amxint8" => ISA_AMX_INT8,
        "amxbf16" => ISA_AMX_BF16,
        "avx101" => ISA_AVX10_1,
        _ => 0,
    }
}

fn parse_feature_token(tok: &str) -> u64 {
    let norm = normalize_token(tok);
    #[cfg(target_arch = "aarch64")]
    {
        parse_aarch64_token(&norm)
    }
    #[cfg(target_arch = "x86_64")]
    {
        parse_x86_64_token(&norm)
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        let _ = norm;
        0
    }
}

fn compute_initial_features() -> (u64, u64) {
    let (hw0, hw1) = probe_host_hardware_words();
    let Ok(raw) = std::env::var("CINCH_CPU_FEATURES") else {
        return (hw0, hw1);
    };
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("auto") || s.eq_ignore_ascii_case("native") {
        return (hw0, hw1);
    }
    if s.eq_ignore_ascii_case("baseline") || s.eq_ignore_ascii_case("none") || s == "0" {
        return (0, 0);
    }
    let (forced, rest) = if let Some(stripped) = s.strip_prefix("force:") {
        (true, stripped)
    } else {
        (false, s)
    };
    let mut wanted0 = 0u64;
    for part in rest.split(',') {
        wanted0 |= parse_feature_token(part);
    }
    if forced {
        (wanted0, 0)
    } else {
        (wanted0 & hw0, 0)
    }
}

#[inline(never)]
fn init_features_slow() -> (u64, u64) {
    let (w0, w1) = compute_initial_features();
    CACHED_WORD0.store(w0, Ordering::Relaxed);
    CACHED_WORD1.store(w1, Ordering::Relaxed);
    INITIALIZED.store(true, Ordering::Release);
    (w0, w1)
}

/// Return the cached 64-bit host ISA capability bitmask (word 0).
#[no_mangle]
pub extern "C" fn cinch_cpu_features() -> u64 {
    if INITIALIZED.load(Ordering::Acquire) {
        return CACHED_WORD0.load(Ordering::Relaxed);
    }
    init_features_slow().0
}

/// Return the cached 64-bit host ISA capability bitmask for `word` (`0` = bits 0..63, `1` = bits 64..127).
#[no_mangle]
pub extern "C" fn cinch_cpu_features_word(word: u32) -> u64 {
    if !INITIALIZED.load(Ordering::Acquire) {
        let (w0, w1) = init_features_slow();
        return match word {
            0 => w0,
            1 => w1,
            _ => 0,
        };
    }
    match word {
        0 => CACHED_WORD0.load(Ordering::Relaxed),
        1 => CACHED_WORD1.load(Ordering::Relaxed),
        _ => 0,
    }
}

/// Return `1` when every bit in `mask` (word 0) is supported by the active host CPU mask, else `0`.
#[no_mangle]
pub extern "C" fn cinch_cpu_has_feature(mask: u64) -> u32 {
    let active = cinch_cpu_features();
    if (active & mask) == mask { 1 } else { 0 }
}

/// Return `1` when every bit in `mask` of `word` is supported by the active host CPU mask, else `0`.
#[no_mangle]
pub extern "C" fn cinch_cpu_has_feature_word(word: u32, mask: u64) -> u32 {
    let active = cinch_cpu_features_word(word);
    if (active & mask) == mask { 1 } else { 0 }
}

/// Override the cached runtime CPU feature bitmask (word 0, for deterministic testing).
#[no_mangle]
pub extern "C" fn cinch_cpu_set_override(mask: u64) {
    CACHED_WORD0.store(mask, Ordering::Relaxed);
    CACHED_WORD1.store(0, Ordering::Relaxed);
    INITIALIZED.store(true, Ordering::Release);
}

/// Override a specific word of the cached runtime CPU feature bitmask (for deterministic testing).
#[no_mangle]
pub extern "C" fn cinch_cpu_set_override_word(word: u32, mask: u64) {
    if !INITIALIZED.load(Ordering::Acquire) {
        let _ = init_features_slow();
    }
    match word {
        0 => CACHED_WORD0.store(mask, Ordering::Relaxed),
        1 => CACHED_WORD1.store(mask, Ordering::Relaxed),
        _ => {}
    }
    INITIALIZED.store(true, Ordering::Release);
}

/// Clear any runtime CPU feature override and re-probe on the next call.
#[no_mangle]
pub extern "C" fn cinch_cpu_clear_override() {
    INITIALIZED.store(false, Ordering::Release);
    CACHED_WORD0.store(0, Ordering::Relaxed);
    CACHED_WORD1.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_and_query_roundtrip() {
        cinch_cpu_set_override(ISA_ARM_AES | ISA_ARM_CRC32);
        assert_eq!(cinch_cpu_features(), ISA_ARM_AES | ISA_ARM_CRC32);
        assert_eq!(cinch_cpu_features_word(0), ISA_ARM_AES | ISA_ARM_CRC32);
        assert_eq!(cinch_cpu_features_word(1), 0);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_AES), 1);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_AES | ISA_ARM_CRC32), 1);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_SHA3), 0);
        cinch_cpu_set_override_word(1, 1u64 << 63);
        assert_eq!(cinch_cpu_features_word(1), 1u64 << 63);
        assert_eq!(cinch_cpu_has_feature_word(1, 1u64 << 63), 1);
        cinch_cpu_set_override(0);
        assert_eq!(cinch_cpu_has_feature(ISA_ARM_AES), 0);
        assert_eq!(cinch_cpu_has_feature(0), 1);
        cinch_cpu_clear_override();
    }

    #[test]
    fn parse_all_per_arch_tokens_case_insensitive() {
        let aarch64_cases: &[(&str, u64)] = &[
            ("ArmAes", ISA_ARM_AES),
            ("ArmPmull", ISA_ARM_PMULL),
            ("ArmCrc32", ISA_ARM_CRC32),
            ("ArmSha2", ISA_ARM_SHA2),
            ("ArmSha3", ISA_ARM_SHA3),
            ("ArmDotProd", ISA_ARM_DOTPROD),
            ("ArmI8mm", ISA_ARM_I8MM),
            ("ArmSve", ISA_ARM_SVE),
            ("ArmSve2", ISA_ARM_SVE2),
            ("ArmSme", ISA_ARM_SME),
            ("ArmSme2", ISA_ARM_SME2),
            ("ArmSmeFa64", ISA_ARM_SME_FA64),
            ("ArmSha512", ISA_ARM_SHA512),
            ("ArmSm3", ISA_ARM_SM3),
            ("ArmSm4", ISA_ARM_SM4),
            ("ArmLse", ISA_ARM_LSE),
            ("ArmLse2", ISA_ARM_LSE2),
            ("ArmRcpc", ISA_ARM_RCPC),
            ("ArmRcpc2", ISA_ARM_RCPC2),
            ("ArmRcpc3", ISA_ARM_RCPC3),
            ("ArmFp16", ISA_ARM_FP16),
            ("ArmFhm", ISA_ARM_FHM),
            ("ArmBf16", ISA_ARM_BF16),
            ("ArmFcma", ISA_ARM_FCMA),
            ("ArmJscvt", ISA_ARM_JSCVT),
            ("ArmFrintts", ISA_ARM_FRINTTS),
            ("ArmFlagm", ISA_ARM_FLAGM),
            ("ArmFlagm2", ISA_ARM_FLAGM2),
            ("ArmRdm", ISA_ARM_RDM),
            ("ArmDit", ISA_ARM_DIT),
            ("ArmSb", ISA_ARM_SB),
            ("ArmRand", ISA_ARM_RAND),
            ("ArmBti", ISA_ARM_BTI),
            ("ArmPaca", ISA_ARM_PACA),
            ("ArmMte", ISA_ARM_MTE),
            ("ArmMops", ISA_ARM_MOPS),
            ("ArmCssc", ISA_ARM_CSSC),
            ("ArmDgh", ISA_ARM_DGH),
            ("ArmSve2Aes", ISA_ARM_SVE2_AES),
            ("ArmSve2Pmull", ISA_ARM_SVE2_PMULL),
            ("ArmSve2BitPerm", ISA_ARM_SVE2_BITPERM),
            ("ArmSve2Sha3", ISA_ARM_SVE2_SHA3),
            ("ArmSve2Sm4", ISA_ARM_SVE2_SM4),
            ("ArmSmeI16i64", ISA_ARM_SME_I16I64),
            ("ArmSmeF64f64", ISA_ARM_SME_F64F64),
            ("ArmSme2p1", ISA_ARM_SME2P1),
            ("ArmSve2p1", ISA_ARM_SVE2P1),
        ];
        assert_eq!(aarch64_cases.len(), 47);
        for &(name, bit) in aarch64_cases {
            assert_eq!(parse_aarch64_token(&normalize_token(name)), bit, "aarch64 name={name}");
        }

        let x86_cases: &[(&str, u64)] = &[
            ("Sse3", ISA_SSE3),
            ("Ssse3", ISA_SSSE3),
            ("Sse41", ISA_SSE41),
            ("Sse42", ISA_SSE42),
            ("Popcnt", ISA_POPCNT),
            ("AesNi", ISA_AES_NI),
            ("Clmul", ISA_CLMUL),
            ("Avx", ISA_AVX),
            ("Avx2", ISA_AVX2),
            ("Fma", ISA_FMA),
            ("F16c", ISA_F16C),
            ("Bmi1", ISA_BMI1),
            ("Bmi2", ISA_BMI2),
            ("Lzcnt", ISA_LZCNT),
            ("Movbe", ISA_MOVBE),
            ("Adx", ISA_ADX),
            ("Rdrand", ISA_RDRAND),
            ("Rdseed", ISA_RDSEED),
            ("Fsgsbase", ISA_FSGSBASE),
            ("ShaNi", ISA_SHA_NI),
            ("Gfni", ISA_GFNI),
            ("Vaes", ISA_VAES),
            ("Vpclmulqdq", ISA_VPCLMULQDQ),
            ("Avx512F", ISA_AVX512F),
            ("Avx512Dq", ISA_AVX512DQ),
            ("Avx512Ifma", ISA_AVX512IFMA),
            ("Avx512Cd", ISA_AVX512CD),
            ("Avx512Bw", ISA_AVX512BW),
            ("Avx512Vl", ISA_AVX512VL),
            ("Avx512Vbmi", ISA_AVX512VBMI),
            ("Avx512Vbmi2", ISA_AVX512VBMI2),
            ("Avx512Vnni", ISA_AVX512VNNI),
            ("Avx512Bitalg", ISA_AVX512BITALG),
            ("Avx512Vpopcntdq", ISA_AVX512VPOPCNTDQ),
            ("Avx512Bf16", ISA_AVX512BF16),
            ("Avx512Fp16", ISA_AVX512FP16),
            ("AvxVnni", ISA_AVX_VNNI),
            ("AvxIfma", ISA_AVX_IFMA),
            ("AvxNeConvert", ISA_AVX_NE_CONVERT),
            ("AvxVnniInt8", ISA_AVX_VNNI_INT8),
            ("AvxVnniInt16", ISA_AVX_VNNI_INT16),
            ("Sha512Ni", ISA_SHA512_NI),
            ("Sm3Ni", ISA_SM3_NI),
            ("Sm4Ni", ISA_SM4_NI),
            ("AmxTile", ISA_AMX_TILE),
            ("AmxInt8", ISA_AMX_INT8),
            ("AmxBf16", ISA_AMX_BF16),
            ("Avx10_1", ISA_AVX10_1),
        ];
        assert_eq!(x86_cases.len(), 48);
        for &(name, bit) in x86_cases {
            assert_eq!(parse_x86_64_token(&normalize_token(name)), bit, "x86_64 name={name}");
        }
    }
}
