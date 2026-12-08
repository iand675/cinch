//! Canonical per-architecture ISA capability registry shared by target
//! profiles, runtime `prim` dispatch, Core multi-versioning, LLVM
//! `target-features` emission, and host-ISA JIT specialization.
//!
//! Each architecture owns its own independent bitspace starting at bit 0
//! (word 0 holds bits 0..63; `cinch_cpu_features_word(word)` extends cleanly
//! to 128+ bits per architecture without sharing bits across architectures).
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
    /// Word index in `cinch_cpu_features_word(word)` (`0` for bits 0..63).
    pub word: u8,
    /// Single-bit mask within `word`.
    pub bit: u64,
    /// LLVM `"target-features"` token (e.g. `"+aes"`).
    pub llvm_feature: &'static str,
}

// ---------------------------------------------------------------------------
// AArch64 capabilities (word 0, contiguous bits 0..46)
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
// x86_64 capabilities (word 0, contiguous bits 0..47 — independent of AArch64)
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

pub const AARCH64_CAPABILITIES: &[IsaCapability] = &[
    IsaCapability { name: "ArmAes", arch: "aarch64", word: 0, bit: ISA_ARM_AES, llvm_feature: "+aes" },
    IsaCapability { name: "ArmPmull", arch: "aarch64", word: 0, bit: ISA_ARM_PMULL, llvm_feature: "+aes" },
    IsaCapability { name: "ArmCrc32", arch: "aarch64", word: 0, bit: ISA_ARM_CRC32, llvm_feature: "+crc" },
    IsaCapability { name: "ArmSha2", arch: "aarch64", word: 0, bit: ISA_ARM_SHA2, llvm_feature: "+sha2" },
    IsaCapability { name: "ArmSha3", arch: "aarch64", word: 0, bit: ISA_ARM_SHA3, llvm_feature: "+sha3" },
    IsaCapability { name: "ArmDotProd", arch: "aarch64", word: 0, bit: ISA_ARM_DOTPROD, llvm_feature: "+dotprod" },
    IsaCapability { name: "ArmI8mm", arch: "aarch64", word: 0, bit: ISA_ARM_I8MM, llvm_feature: "+i8mm" },
    IsaCapability { name: "ArmSve", arch: "aarch64", word: 0, bit: ISA_ARM_SVE, llvm_feature: "+sve" },
    IsaCapability { name: "ArmSve2", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2, llvm_feature: "+sve2" },
    IsaCapability { name: "ArmSme", arch: "aarch64", word: 0, bit: ISA_ARM_SME, llvm_feature: "+sme" },
    IsaCapability { name: "ArmSme2", arch: "aarch64", word: 0, bit: ISA_ARM_SME2, llvm_feature: "+sme2" },
    IsaCapability { name: "ArmSmeFa64", arch: "aarch64", word: 0, bit: ISA_ARM_SME_FA64, llvm_feature: "+sme-fa64" },
    IsaCapability { name: "ArmSha512", arch: "aarch64", word: 0, bit: ISA_ARM_SHA512, llvm_feature: "+sha3" },
    IsaCapability { name: "ArmSm3", arch: "aarch64", word: 0, bit: ISA_ARM_SM3, llvm_feature: "+sm4" },
    IsaCapability { name: "ArmSm4", arch: "aarch64", word: 0, bit: ISA_ARM_SM4, llvm_feature: "+sm4" },
    IsaCapability { name: "ArmLse", arch: "aarch64", word: 0, bit: ISA_ARM_LSE, llvm_feature: "+lse" },
    IsaCapability { name: "ArmLse2", arch: "aarch64", word: 0, bit: ISA_ARM_LSE2, llvm_feature: "+lse2" },
    IsaCapability { name: "ArmRcpc", arch: "aarch64", word: 0, bit: ISA_ARM_RCPC, llvm_feature: "+rcpc" },
    IsaCapability { name: "ArmRcpc2", arch: "aarch64", word: 0, bit: ISA_ARM_RCPC2, llvm_feature: "+rcpc" },
    IsaCapability { name: "ArmRcpc3", arch: "aarch64", word: 0, bit: ISA_ARM_RCPC3, llvm_feature: "+rcpc3" },
    IsaCapability { name: "ArmFp16", arch: "aarch64", word: 0, bit: ISA_ARM_FP16, llvm_feature: "+fullfp16" },
    IsaCapability { name: "ArmFhm", arch: "aarch64", word: 0, bit: ISA_ARM_FHM, llvm_feature: "+fp16fml" },
    IsaCapability { name: "ArmBf16", arch: "aarch64", word: 0, bit: ISA_ARM_BF16, llvm_feature: "+bf16" },
    IsaCapability { name: "ArmFcma", arch: "aarch64", word: 0, bit: ISA_ARM_FCMA, llvm_feature: "+complxnum" },
    IsaCapability { name: "ArmJscvt", arch: "aarch64", word: 0, bit: ISA_ARM_JSCVT, llvm_feature: "+jsconv" },
    IsaCapability { name: "ArmFrintts", arch: "aarch64", word: 0, bit: ISA_ARM_FRINTTS, llvm_feature: "+fptoint" },
    IsaCapability { name: "ArmFlagm", arch: "aarch64", word: 0, bit: ISA_ARM_FLAGM, llvm_feature: "+flagm" },
    IsaCapability { name: "ArmFlagm2", arch: "aarch64", word: 0, bit: ISA_ARM_FLAGM2, llvm_feature: "+flagm2" },
    IsaCapability { name: "ArmRdm", arch: "aarch64", word: 0, bit: ISA_ARM_RDM, llvm_feature: "+rdm" },
    IsaCapability { name: "ArmDit", arch: "aarch64", word: 0, bit: ISA_ARM_DIT, llvm_feature: "+dit" },
    IsaCapability { name: "ArmSb", arch: "aarch64", word: 0, bit: ISA_ARM_SB, llvm_feature: "+sb" },
    IsaCapability { name: "ArmRand", arch: "aarch64", word: 0, bit: ISA_ARM_RAND, llvm_feature: "+rand" },
    IsaCapability { name: "ArmBti", arch: "aarch64", word: 0, bit: ISA_ARM_BTI, llvm_feature: "+bti" },
    IsaCapability { name: "ArmPaca", arch: "aarch64", word: 0, bit: ISA_ARM_PACA, llvm_feature: "+pauth" },
    IsaCapability { name: "ArmMte", arch: "aarch64", word: 0, bit: ISA_ARM_MTE, llvm_feature: "+mte" },
    IsaCapability { name: "ArmMops", arch: "aarch64", word: 0, bit: ISA_ARM_MOPS, llvm_feature: "+mops" },
    IsaCapability { name: "ArmCssc", arch: "aarch64", word: 0, bit: ISA_ARM_CSSC, llvm_feature: "+cssc" },
    IsaCapability { name: "ArmDgh", arch: "aarch64", word: 0, bit: ISA_ARM_DGH, llvm_feature: "+dgh" },
    IsaCapability { name: "ArmSve2Aes", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2_AES, llvm_feature: "+sve2-aes" },
    IsaCapability { name: "ArmSve2Pmull", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2_PMULL, llvm_feature: "+sve2-aes" },
    IsaCapability { name: "ArmSve2BitPerm", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2_BITPERM, llvm_feature: "+sve2-bitperm" },
    IsaCapability { name: "ArmSve2Sha3", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2_SHA3, llvm_feature: "+sve2-sha3" },
    IsaCapability { name: "ArmSve2Sm4", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2_SM4, llvm_feature: "+sve2-sm4" },
    IsaCapability { name: "ArmSmeI16i64", arch: "aarch64", word: 0, bit: ISA_ARM_SME_I16I64, llvm_feature: "+sme-i16i64" },
    IsaCapability { name: "ArmSmeF64f64", arch: "aarch64", word: 0, bit: ISA_ARM_SME_F64F64, llvm_feature: "+sme-f64f64" },
    IsaCapability { name: "ArmSme2p1", arch: "aarch64", word: 0, bit: ISA_ARM_SME2P1, llvm_feature: "+sme2p1" },
    IsaCapability { name: "ArmSve2p1", arch: "aarch64", word: 0, bit: ISA_ARM_SVE2P1, llvm_feature: "+sve2p1" },
];

pub const X86_64_CAPABILITIES: &[IsaCapability] = &[
    IsaCapability { name: "Sse3", arch: "x86_64", word: 0, bit: ISA_SSE3, llvm_feature: "+sse3" },
    IsaCapability { name: "Ssse3", arch: "x86_64", word: 0, bit: ISA_SSSE3, llvm_feature: "+ssse3" },
    IsaCapability { name: "Sse41", arch: "x86_64", word: 0, bit: ISA_SSE41, llvm_feature: "+sse4.1" },
    IsaCapability { name: "Sse42", arch: "x86_64", word: 0, bit: ISA_SSE42, llvm_feature: "+sse4.2" },
    IsaCapability { name: "Popcnt", arch: "x86_64", word: 0, bit: ISA_POPCNT, llvm_feature: "+popcnt" },
    IsaCapability { name: "AesNi", arch: "x86_64", word: 0, bit: ISA_AES_NI, llvm_feature: "+aes" },
    IsaCapability { name: "Clmul", arch: "x86_64", word: 0, bit: ISA_CLMUL, llvm_feature: "+pclmul" },
    IsaCapability { name: "Avx", arch: "x86_64", word: 0, bit: ISA_AVX, llvm_feature: "+avx" },
    IsaCapability { name: "Avx2", arch: "x86_64", word: 0, bit: ISA_AVX2, llvm_feature: "+avx2" },
    IsaCapability { name: "Fma", arch: "x86_64", word: 0, bit: ISA_FMA, llvm_feature: "+fma" },
    IsaCapability { name: "F16c", arch: "x86_64", word: 0, bit: ISA_F16C, llvm_feature: "+f16c" },
    IsaCapability { name: "Bmi1", arch: "x86_64", word: 0, bit: ISA_BMI1, llvm_feature: "+bmi" },
    IsaCapability { name: "Bmi2", arch: "x86_64", word: 0, bit: ISA_BMI2, llvm_feature: "+bmi2" },
    IsaCapability { name: "Lzcnt", arch: "x86_64", word: 0, bit: ISA_LZCNT, llvm_feature: "+lzcnt" },
    IsaCapability { name: "Movbe", arch: "x86_64", word: 0, bit: ISA_MOVBE, llvm_feature: "+movbe" },
    IsaCapability { name: "Adx", arch: "x86_64", word: 0, bit: ISA_ADX, llvm_feature: "+adx" },
    IsaCapability { name: "Rdrand", arch: "x86_64", word: 0, bit: ISA_RDRAND, llvm_feature: "+rdrnd" },
    IsaCapability { name: "Rdseed", arch: "x86_64", word: 0, bit: ISA_RDSEED, llvm_feature: "+rdseed" },
    IsaCapability { name: "Fsgsbase", arch: "x86_64", word: 0, bit: ISA_FSGSBASE, llvm_feature: "+fsgsbase" },
    IsaCapability { name: "ShaNi", arch: "x86_64", word: 0, bit: ISA_SHA_NI, llvm_feature: "+sha" },
    IsaCapability { name: "Gfni", arch: "x86_64", word: 0, bit: ISA_GFNI, llvm_feature: "+gfni" },
    IsaCapability { name: "Vaes", arch: "x86_64", word: 0, bit: ISA_VAES, llvm_feature: "+vaes" },
    IsaCapability { name: "Vpclmulqdq", arch: "x86_64", word: 0, bit: ISA_VPCLMULQDQ, llvm_feature: "+vpclmulqdq" },
    IsaCapability { name: "Avx512F", arch: "x86_64", word: 0, bit: ISA_AVX512F, llvm_feature: "+avx512f" },
    IsaCapability { name: "Avx512Dq", arch: "x86_64", word: 0, bit: ISA_AVX512DQ, llvm_feature: "+avx512dq" },
    IsaCapability { name: "Avx512Ifma", arch: "x86_64", word: 0, bit: ISA_AVX512IFMA, llvm_feature: "+avx512ifma" },
    IsaCapability { name: "Avx512Cd", arch: "x86_64", word: 0, bit: ISA_AVX512CD, llvm_feature: "+avx512cd" },
    IsaCapability { name: "Avx512Bw", arch: "x86_64", word: 0, bit: ISA_AVX512BW, llvm_feature: "+avx512bw" },
    IsaCapability { name: "Avx512Vl", arch: "x86_64", word: 0, bit: ISA_AVX512VL, llvm_feature: "+avx512vl" },
    IsaCapability { name: "Avx512Vbmi", arch: "x86_64", word: 0, bit: ISA_AVX512VBMI, llvm_feature: "+avx512vbmi" },
    IsaCapability { name: "Avx512Vbmi2", arch: "x86_64", word: 0, bit: ISA_AVX512VBMI2, llvm_feature: "+avx512vbmi2" },
    IsaCapability { name: "Avx512Vnni", arch: "x86_64", word: 0, bit: ISA_AVX512VNNI, llvm_feature: "+avx512vnni" },
    IsaCapability { name: "Avx512Bitalg", arch: "x86_64", word: 0, bit: ISA_AVX512BITALG, llvm_feature: "+avx512bitalg" },
    IsaCapability { name: "Avx512Vpopcntdq", arch: "x86_64", word: 0, bit: ISA_AVX512VPOPCNTDQ, llvm_feature: "+avx512vpopcntdq" },
    IsaCapability { name: "Avx512Bf16", arch: "x86_64", word: 0, bit: ISA_AVX512BF16, llvm_feature: "+avx512bf16" },
    IsaCapability { name: "Avx512Fp16", arch: "x86_64", word: 0, bit: ISA_AVX512FP16, llvm_feature: "+avx512fp16" },
    IsaCapability { name: "AvxVnni", arch: "x86_64", word: 0, bit: ISA_AVX_VNNI, llvm_feature: "+avxvnni" },
    IsaCapability { name: "AvxIfma", arch: "x86_64", word: 0, bit: ISA_AVX_IFMA, llvm_feature: "+avxifma" },
    IsaCapability { name: "AvxNeConvert", arch: "x86_64", word: 0, bit: ISA_AVX_NE_CONVERT, llvm_feature: "+avxneconvert" },
    IsaCapability { name: "AvxVnniInt8", arch: "x86_64", word: 0, bit: ISA_AVX_VNNI_INT8, llvm_feature: "+avxvnniint8" },
    IsaCapability { name: "AvxVnniInt16", arch: "x86_64", word: 0, bit: ISA_AVX_VNNI_INT16, llvm_feature: "+avxvnniint16" },
    IsaCapability { name: "Sha512Ni", arch: "x86_64", word: 0, bit: ISA_SHA512_NI, llvm_feature: "+sha512" },
    IsaCapability { name: "Sm3Ni", arch: "x86_64", word: 0, bit: ISA_SM3_NI, llvm_feature: "+sm3" },
    IsaCapability { name: "Sm4Ni", arch: "x86_64", word: 0, bit: ISA_SM4_NI, llvm_feature: "+sm4" },
    IsaCapability { name: "AmxTile", arch: "x86_64", word: 0, bit: ISA_AMX_TILE, llvm_feature: "+amx-tile" },
    IsaCapability { name: "AmxInt8", arch: "x86_64", word: 0, bit: ISA_AMX_INT8, llvm_feature: "+amx-int8" },
    IsaCapability { name: "AmxBf16", arch: "x86_64", word: 0, bit: ISA_AMX_BF16, llvm_feature: "+amx-bf16" },
    IsaCapability { name: "Avx10_1", arch: "x86_64", word: 0, bit: ISA_AVX10_1, llvm_feature: "+avx10.1" },
];

/// Return the capability table for `arch` (`"aarch64"` or `"x86_64"`).
pub fn capabilities_for_arch(arch: &str) -> &'static [IsaCapability] {
    match canonical_arch(arch) {
        "aarch64" => AARCH64_CAPABILITIES,
        "x86_64" => X86_64_CAPABILITIES,
        _ => &[],
    }
}

/// Normalize architecture spellings (`arm64` -> `aarch64`, `amd64` -> `x86_64`).
pub fn canonical_arch(arch: &str) -> &str {
    match arch {
        "arm64" => "aarch64",
        "amd64" => "x86_64",
        other => other,
    }
}

/// Look up a runtime-detectable ISA capability by surface name for `arch`.
/// Accepts qualified names such as `prim/wide/ArmAes` or `prim/wide.ArmAes` by stripping module prefixes.
pub fn lookup_for_arch(arch: &str, name: &str) -> Option<IsaCapability> {
    let short = name.rsplit(&['/', '.'][..]).next().unwrap_or(name);
    capabilities_for_arch(arch)
        .iter()
        .copied()
        .find(|c| c.name == short)
}

/// Look up any ISA capability by surface name regardless of architecture.
pub fn lookup_by_name(name: &str) -> Option<IsaCapability> {
    let short = name.rsplit(&['/', '.'][..]).next().unwrap_or(name);
    AARCH64_CAPABILITIES
        .iter()
        .chain(X86_64_CAPABILITIES.iter())
        .copied()
        .find(|c| c.name == short)
}

/// Convert a bitmask into a deduplicated, deterministic LLVM `"target-features"` string
/// for `arch` (e.g. `"+aes,+crc"`). Returns `None` when `mask == 0`.
pub fn llvm_target_features(arch: &str, mask: u64) -> Option<String> {
    if mask == 0 {
        return None;
    }
    let mut feats: Vec<&'static str> = Vec::new();
    for cap in capabilities_for_arch(arch) {
        if cap.word == 0 && (mask & cap.bit) != 0 && !feats.contains(&cap.llvm_feature) {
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
    let mut out = Vec::new();
    for cap in capabilities_for_arch(arch) {
        if cap.word == 0 && (mask & cap.bit) != 0 {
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
            if cap.word == 0 {
                mask |= cap.bit;
            }
        }
    }
    mask
}

/// Probe the current host CPU's live ISA bitmask (word 0) directly from OS/CPU hardware.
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
        if sysctl_flag(c"hw.optional.arm.FEAT_AES") { mask |= ISA_ARM_AES; }
        if sysctl_flag(c"hw.optional.arm.FEAT_PMULL") { mask |= ISA_ARM_PMULL; }
        if sysctl_flag(c"hw.optional.armv8_crc32") || sysctl_flag(c"hw.optional.arm.FEAT_CRC32") { mask |= ISA_ARM_CRC32; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SHA256") { mask |= ISA_ARM_SHA2; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SHA3") { mask |= ISA_ARM_SHA3; }
        if sysctl_flag(c"hw.optional.arm.FEAT_DotProd") { mask |= ISA_ARM_DOTPROD; }
        if sysctl_flag(c"hw.optional.arm.FEAT_I8MM") { mask |= ISA_ARM_I8MM; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SME") { mask |= ISA_ARM_SME; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SME2") { mask |= ISA_ARM_SME2; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SME_FA64") { mask |= ISA_ARM_SME_FA64; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SHA512") { mask |= ISA_ARM_SHA512; }
        if sysctl_flag(c"hw.optional.arm.FEAT_LSE") || sysctl_flag(c"hw.optional.armv8_1_atomics") { mask |= ISA_ARM_LSE; }
        if sysctl_flag(c"hw.optional.arm.FEAT_LSE2") { mask |= ISA_ARM_LSE2; }
        if sysctl_flag(c"hw.optional.arm.FEAT_LRCPC") { mask |= ISA_ARM_RCPC; }
        if sysctl_flag(c"hw.optional.arm.FEAT_LRCPC2") { mask |= ISA_ARM_RCPC2; }
        if sysctl_flag(c"hw.optional.arm.FEAT_LRCPC3") { mask |= ISA_ARM_RCPC3; }
        if sysctl_flag(c"hw.optional.arm.FEAT_FP16") { mask |= ISA_ARM_FP16; }
        if sysctl_flag(c"hw.optional.arm.FEAT_FHM") { mask |= ISA_ARM_FHM; }
        if sysctl_flag(c"hw.optional.arm.FEAT_BF16") { mask |= ISA_ARM_BF16; }
        if sysctl_flag(c"hw.optional.arm.FEAT_FCMA") { mask |= ISA_ARM_FCMA; }
        if sysctl_flag(c"hw.optional.arm.FEAT_JSCVT") { mask |= ISA_ARM_JSCVT; }
        if sysctl_flag(c"hw.optional.arm.FEAT_FRINTTS") { mask |= ISA_ARM_FRINTTS; }
        if sysctl_flag(c"hw.optional.arm.FEAT_FlagM") { mask |= ISA_ARM_FLAGM; }
        if sysctl_flag(c"hw.optional.arm.FEAT_FlagM2") { mask |= ISA_ARM_FLAGM2; }
        if sysctl_flag(c"hw.optional.arm.FEAT_RDM") { mask |= ISA_ARM_RDM; }
        if sysctl_flag(c"hw.optional.arm.FEAT_DIT") { mask |= ISA_ARM_DIT; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SB") { mask |= ISA_ARM_SB; }
        if sysctl_flag(c"hw.optional.arm.FEAT_BTI") { mask |= ISA_ARM_BTI; }
        if sysctl_flag(c"hw.optional.arm.FEAT_PAuth") { mask |= ISA_ARM_PACA; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SME_I16I64") { mask |= ISA_ARM_SME_I16I64; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SME_F64F64") { mask |= ISA_ARM_SME_F64F64; }
        if sysctl_flag(c"hw.optional.arm.FEAT_SME2p1") { mask |= ISA_ARM_SME2P1; }
        mask
    }
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    {
        let hwcap = unsafe { libc::getauxval(libc::AT_HWCAP) } as u64;
        let hwcap2 = unsafe { libc::getauxval(libc::AT_HWCAP2) } as u64;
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
    {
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
    #[cfg(not(any(
        all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")),
        target_arch = "x86_64"
    )))]
    {
        0
    }
}

fn normalize_token(tok: &str) -> String {
    tok.trim()
        .trim_start_matches('+')
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | '.'))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Parse a single `CINCH_CPU_FEATURES` token for `arch` (case-insensitive, supports aliases).
pub fn parse_feature_token_for_arch(arch: &str, tok: &str) -> u64 {
    let trimmed = tok.trim();
    if let Some(cap) = lookup_for_arch(arch, trimmed) {
        return cap.bit;
    }
    let norm = normalize_token(trimmed);
    for cap in capabilities_for_arch(arch) {
        if normalize_token(cap.name) == norm {
            return cap.bit;
        }
        if let Some(stripped) = cap.name.strip_prefix("Arm") {
            if normalize_token(stripped) == norm {
                return cap.bit;
            }
        }
        if normalize_token(cap.llvm_feature) == norm {
            return cap.bit;
        }
    }
    match canonical_arch(arch) {
        "x86_64" => match norm.as_str() {
            "pclmul" | "pclmulqdq" => ISA_CLMUL,
            "avx512" => ISA_AVX512F,
            "vpclmul" => ISA_VPCLMULQDQ,
            "sha" => ISA_SHA_NI,
            "bmi" => ISA_BMI1,
            "rdrnd" => ISA_RDRAND,
            _ => 0,
        },
        "aarch64" => match norm.as_str() {
            "crc" => ISA_ARM_CRC32,
            "atomics" => ISA_ARM_LSE,
            "lrcpc" => ISA_ARM_RCPC,
            "lrcpc2" => ISA_ARM_RCPC2,
            "lrcpc3" => ISA_ARM_RCPC3,
            "fullfp16" => ISA_ARM_FP16,
            "fp16fml" => ISA_ARM_FHM,
            "complxnum" => ISA_ARM_FCMA,
            "jsconv" => ISA_ARM_JSCVT,
            "fptoint" => ISA_ARM_FRINTTS,
            "pauth" => ISA_ARM_PACA,
            "rng" => ISA_ARM_RAND,
            _ => 0,
        },
        _ => 0,
    }
}

/// Parse a single `CINCH_CPU_FEATURES` token for the current host architecture.
pub fn parse_feature_token(tok: &str) -> u64 {
    parse_feature_token_for_arch(std::env::consts::ARCH, tok)
}

/// Parse a `CINCH_CPU_FEATURES` specification string for `arch` against a hardware bitmask.
pub fn parse_features_spec_for_arch(arch: &str, raw: &str, hw: u64) -> u64 {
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
        wanted |= parse_feature_token_for_arch(arch, part);
    }
    if forced { wanted } else { wanted & hw }
}

/// Parse a `CINCH_CPU_FEATURES` specification string for the host architecture.
pub fn parse_features_spec(raw: &str, hw: u64) -> u64 {
    parse_features_spec_for_arch(std::env::consts::ARCH, raw, hw)
}

/// Probe the current host CPU's active ISA bitmask (honoring `CINCH_CPU_FEATURES`).
pub fn active_host_mask() -> u64 {
    let hw = detect_host_mask();
    let Ok(raw) = std::env::var("CINCH_CPU_FEATURES") else {
        return hw;
    };
    parse_features_spec(&raw, hw)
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
        assert_eq!(lookup_for_arch("arm64", "prim/wide.ArmAes").unwrap().bit, ISA_ARM_AES);
        assert_eq!(lookup_for_arch("arm64", "prim/wide/ArmAes").unwrap().bit, ISA_ARM_AES);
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
            // Every Apple Silicon chip supports ARMv8 AES, PMULL, CRC32, SHA2, LSE.
            assert_ne!(mask & ISA_ARM_AES, 0, "expected ArmAes on Apple Silicon");
            assert_ne!(mask & ISA_ARM_PMULL, 0, "expected ArmPmull on Apple Silicon");
            assert_ne!(mask & ISA_ARM_CRC32, 0, "expected ArmCrc32 on Apple Silicon");
            assert_ne!(mask & ISA_ARM_LSE, 0, "expected ArmLse on Apple Silicon");
        }
        let _ = mask;
    }

    #[test]
    fn all_per_arch_capabilities_contiguous_and_parseable() {
        assert_eq!(AARCH64_CAPABILITIES.len(), 47);
        assert_eq!(X86_64_CAPABILITIES.len(), 48);

        for (arch, table) in [
            ("aarch64", AARCH64_CAPABILITIES),
            ("x86_64", X86_64_CAPABILITIES),
        ] {
            let mut all_bits = 0u64;
            for (idx, cap) in table.iter().enumerate() {
                assert_eq!(cap.arch, arch);
                assert_eq!(cap.word, 0);
                assert_eq!(cap.bit, 1u64 << idx, "bit mismatch for {arch} {}", cap.name);
                assert_eq!(parse_feature_token_for_arch(arch, cap.name), cap.bit);
                assert_eq!(
                    parse_feature_token_for_arch(arch, &cap.name.to_ascii_lowercase()),
                    cap.bit
                );
                assert_eq!(
                    parse_feature_token_for_arch(arch, &cap.name.to_ascii_uppercase()),
                    cap.bit
                );
                assert_eq!(
                    parse_features_spec_for_arch(
                        arch,
                        &format!("force:{}", cap.name.to_ascii_lowercase()),
                        0
                    ),
                    cap.bit
                );
                assert_eq!(
                    parse_features_spec_for_arch(arch, &cap.name.to_ascii_lowercase(), 0),
                    0
                );
                assert_eq!(
                    parse_features_spec_for_arch(arch, &cap.name.to_ascii_lowercase(), cap.bit),
                    cap.bit
                );
                all_bits |= cap.bit;
            }
            assert_eq!(all_bits, (1u64 << table.len()) - 1);
        }

        assert_eq!(
            llvm_target_features("aarch64", ISA_ARM_SME | ISA_ARM_SME2 | ISA_ARM_SVE2).as_deref(),
            Some("+sve2,+sme,+sme2")
        );
        assert_eq!(
            llvm_target_features(
                "x86_64",
                ISA_AVX512F | ISA_AVX512BW | ISA_AVX512VL | ISA_VAES | ISA_VPCLMULQDQ | ISA_SHA_NI
            )
            .as_deref(),
            Some("+sha,+vaes,+vpclmulqdq,+avx512f,+avx512bw,+avx512vl")
        );
    }
}
