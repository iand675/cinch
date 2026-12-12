//! Pluggable formal verification framework for Cinch inline target-IR primitives.
//!
//! Architecture (five replaceable seams):
//! 1. [`IrSemantics`] — versioned target-IR parser & lowering into [`sem::SemGraph`]
//!    (e.g. `llvm-sem@21.1`; extensible to `wasm`, Sail ISA models, etc.).
//! 2. [`sem::Obligation`] — canonical, content-addressed verification goal derived
//!    from the shared semantic DAG (single source of truth across all backends).
//! 3. [`Prover`] — untrusted proof search / falsification plugins (`CdclLratProver`,
//!    `ExternalSatProver` for CaDiCaL, `ExternalSmtProver` for Z3/Bitwuzla/cvc5).
//! 4. [`Checker`] — TCB-bearing evidence verifiers (`KernelLratChecker`,
//!    `CompiledLratChecker`, `SmtAttestationChecker`), emitting explicit [`TrustReceipt`]s.
//! 5. [`Policy`] & [`EvidenceStore`] — admission rules (e.g. `dev` vs `jpl`) and
//!    content-addressed caching keyed by `(goal_hash, evidence_format, encoding_version)`.

pub mod bitblast;
pub mod constant_time;
pub mod llvm_ir;
pub mod mem_contract;
pub mod prelude_bridge;
pub mod sem;
pub mod smt;
pub mod translate_val;
pub mod vector_memory;
pub mod vector_memory_core;

use bitblast::{CdclLratProver, CompiledLratChecker, ExternalSatProver, KernelLratChecker};
use llvm_ir::LlvmSemantics;
use prelude_bridge::ExtractedPrimBody;
use sem::{Obligation, SemParam, SemProgram, SemTy, TheorySet};
use serde::{Deserialize, Serialize};
use smt::{emit_smtlib2, AletheProofChecker, ExternalSmtProver, SmtAttestationChecker};
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

// =========================================================================
// Pluggable Core Traits & Data Types
// =========================================================================

/// Verification trust tiers, ordered from minimal TCB to unverified.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[derive(crate::Snap)]
pub enum TrustTier {
    /// Native proof term checked inside Cinch's dependent core kernel.
    KernelProof,
    /// Solver certificate (e.g. LRAT) checked by the minimal kernel verifier.
    KernelCert,
    /// Solver certificate checked by a compiled checker (adds compiler to TCB).
    CompiledCert,
    /// Trusted SMT solver verdict (`unsat` without kernel proof reconstruction).
    SmtVerified,
    /// Unverified assumption (containment-only or `unsafe`).
    Assumed,
}

impl fmt::Display for TrustTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TrustTier::KernelProof => write!(f, "kernel-proof"),
            TrustTier::KernelCert => write!(f, "kernel-cert"),
            TrustTier::CompiledCert => write!(f, "compiled-cert"),
            TrustTier::SmtVerified => write!(f, "smt-verified"),
            TrustTier::Assumed => write!(f, "assumed"),
        }
    }
}

/// Compilation strictness mode for formal verification of `prim` bodies.
///
/// Selectable via `--prim-verify=strict|dev|lax|off` (or `--lax-prim-verify` /
/// `CINCH_PRIM_VERIFY=...`). Lax and off modes stay honest: unproved bodies
/// downgrade to `PrimTier::Assumed` with an explicit `TrustTier::Assumed`
/// receipt rather than forging a verified contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[derive(crate::Snap)]
pub enum PrimVerifyMode {
    /// Enforce `jpl` strictness under `#[profile("jpl")]`, `dev` elsewhere.
    #[default]
    Default,
    /// Enforce `Policy::jpl_strict()` (`KernelCert`/`KernelProof` only) everywhere.
    Strict,
    /// Permissive fast-iteration mode: uses a tighter SAT budget, admits all
    /// verified tiers (even in `jpl` modules), downgrades `Unverified` / missing
    /// solver prerequisites to an explicit `TrustTier::Assumed` receipt, and
    /// still fails on actively `Disproved` counterexamples.
    Lax,
    /// Skip running provers/checkers during compilation; records an explicit
    /// `TrustTier::Assumed` receipt (`cinch-verify-off@1`) and keeps the prim
    /// at `PrimTier::Assumed`.
    Off,
}

impl PrimVerifyMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" | "dev" => Some(Self::Default),
            "strict" | "jpl" => Some(Self::Strict),
            "lax" => Some(Self::Lax),
            "off" | "none" | "skip" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn from_env() -> Self {
        std::env::var("CINCH_PRIM_VERIFY")
            .ok()
            .and_then(|v| Self::parse(&v))
            .unwrap_or(Self::Default)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Strict => "strict",
            Self::Lax => "lax",
            Self::Off => "off",
        }
    }
}

/// Errors produced by an [`IrSemantics`] plugin.
#[derive(Clone, Debug)]
pub enum SemError {
    Parse(String),
    Unsupported(String),
}

impl fmt::Display for SemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SemError::Parse(s) => write!(f, "parse error: {s}"),
            SemError::Unsupported(s) => write!(f, "unsupported: {s}"),
        }
    }
}

/// Seam 1: Pluggable, versioned formal semantics for an inline target-IR family.
pub trait IrSemantics: Send + Sync {
    /// Versioned semantics identifier (e.g. `"llvm-sem@21.1"`).
    fn id(&self) -> &str;
    /// Inline target-IR family name (e.g. `"llvm"`, `"wasm"`, `"asm"`).
    fn family(&self) -> &str;
    /// Parse and lower an inline body fragment into the shared `SemGraph`.
    fn lower(
        &self,
        fragment: &str,
        params: &[SemParam],
        ret_ty: SemTy,
    ) -> Result<SemProgram, SemError>;
}

/// Serialized proof artifact crossing the untrusted-prover / trusted-checker seam.
#[derive(crate::StackClone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    /// Extensible format tag (e.g. `"lrat/v1"`, `"smt-attestation/v1"`, `"alethe/v1"`).
    pub format: String,
    /// Identifier of the untrusted prover that produced this artifact.
    pub prover_id: String,
    /// Format-specific payload.
    pub payload: String,
}

/// Concrete failing assignment produced when an obligation is disproved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Counterexample {
    pub inputs: Vec<(String, String)>,
    /// True iff the shared concrete evaluator independently confirmed `!goal`
    /// and every reached primitive application agrees with the compile-time
    /// evaluator. Otherwise the disproof is the model's alone.
    pub validated: bool,
    pub summary: String,
}

/// Result returned by an untrusted [`Prover`].
#[derive(Clone, Debug)]
pub enum ProverOutcome {
    Proved(Evidence),
    Disproved(Counterexample),
    Unknown(String),
}

/// Seam 2: Pluggable untrusted proof search / falsification backend.
pub trait Prover: Send + Sync {
    fn id(&self) -> &str;
    fn supported_theories(&self) -> TheorySet;
    fn prove(&self, obligation: &Obligation) -> ProverOutcome;
}

/// Structured proof receipt emitted by a [`Checker`], recording the exact TCB.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[derive(crate::Snap)]
pub struct TrustReceipt {
    pub goal_hash: String,
    pub semantics_id: String,
    pub evidence_format: String,
    pub checker_id: String,
    pub tcb: Vec<String>,
    pub tier: TrustTier,
    pub details: String,
}

/// Errors produced when checking [`Evidence`].
#[derive(Clone, Debug)]
pub enum CheckError {
    InvalidCertificate(String),
    CannotReconstruct(String),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::InvalidCertificate(s) => write!(f, "invalid certificate: {s}"),
            CheckError::CannotReconstruct(s) => write!(f, "cannot reconstruct formula: {s}"),
        }
    }
}

/// Seam 3: Pluggable trusted verifier for one [`Evidence::format`].
pub trait Checker: Send + Sync {
    fn id(&self) -> &str;
    fn format(&self) -> &str;
    fn check(&self, obligation: &Obligation, evidence: &Evidence) -> Result<TrustReceipt, CheckError>;
}

// =========================================================================
// Seam 4: Content-Addressed Evidence Store
// =========================================================================

/// Content-addressed evidence cache; LRAT keys include the canonical bit-blaster version.
/// Enables prove-once, check-deterministically workflows without keeping solvers installed.
#[derive(Clone, Debug, Default)]
pub struct EvidenceStore {
    memory: HashMap<(String, String), Evidence>,
    disk_dir: Option<PathBuf>,
    use_shared_memory: bool,
}

fn shared_evidence_cache(
) -> &'static std::sync::Mutex<HashMap<(String, String), Evidence>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<HashMap<(String, String), Evidence>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

fn evidence_cache_format(format: &str) -> String {
    if format == bitblast::LRAT_FORMAT_ID {
        let mut identity = String::with_capacity(bitblast::BITBLAST_VERSION_ID.len() + 1 + format.len());
        identity.push_str(bitblast::BITBLAST_VERSION_ID);
        identity.push('.');
        identity.push_str(format);
        identity
    } else {
        format.to_owned()
    }
}

/// Resolve persistent proof cache directory from `CINCH_PROOF_CACHE` if configured.
pub fn proof_cache_dir_from_env() -> Option<PathBuf> {
    let raw = std::env::var("CINCH_PROOF_CACHE").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("off")
        || trimmed.eq_ignore_ascii_case("none")
    {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

/// Resolve air-gapped replay-only mode from `CINCH_REPLAY_ONLY`.
pub fn replay_only_from_env() -> bool {
    std::env::var("CINCH_REPLAY_ONLY")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

impl EvidenceStore {
    pub fn in_memory() -> Self {
        Self::default()
    }

    pub fn with_disk_dir(dir: PathBuf) -> Self {
        Self {
            memory: HashMap::new(),
            disk_dir: Some(dir),
            use_shared_memory: false,
        }
    }

    pub fn from_env() -> Self {
        match proof_cache_dir_from_env() {
            Some(dir) => Self::with_disk_dir(dir),
            None => Self::in_memory(),
        }
    }

    /// Share verified certificates across in-process compilations (every lookup
    /// is still re-checked by the minimal kernel checker, so TCB is unchanged).
    pub fn with_shared_memory(mut self) -> Self {
        self.use_shared_memory = true;
        self
    }

    pub fn disk_dir(&self) -> Option<&std::path::Path> {
        self.disk_dir.as_deref()
    }

    pub fn disk_path(&self, goal_hash: &str, format: &str) -> Option<PathBuf> {
        let dir = self.disk_dir.as_ref()?;
        let safe_hash = goal_hash.replace(':', "_");
        let mut safe_fmt = evidence_cache_format(format);
        while let Some(offset) = safe_fmt.find('/') { safe_fmt.replace_range(offset..offset + 1, "_"); }
        Some(dir.join(format!("{safe_hash}.{safe_fmt}.json")))
    }

    #[crate::grows_stack]
    pub fn get(&mut self, goal_hash: &str, format: &str) -> Option<Evidence> {
        self.get_checked(goal_hash, format).ok().flatten()
    }

    /// Look up cached evidence, distinguishing a cache miss (`Ok(None)`) from a
    /// corrupted/unparseable disk entry (`Err(reason)`).
    #[crate::grows_stack]
    pub fn get_checked(&mut self, goal_hash: &str, format: &str) -> Result<Option<Evidence>, String> {
        let key = (goal_hash.to_string(), evidence_cache_format(format));
        if let Some(ev) = self.memory.get(&key) {
            return Ok(Some(ev.clone()));
        }
        if self.use_shared_memory {
            if let Ok(guard) = shared_evidence_cache().lock() {
                if let Some(ev) = guard.get(&key) {
                    let ev = ev.clone();
                    self.memory.insert(key, ev.clone());
                    if let Some(path) = self.disk_path(goal_hash, format) {
                        if !path.exists() {
                            if let Some(parent) = path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            if let Ok(json) = serde_json::to_string(&ev) {
                                let _ = std::fs::write(path, json);
                            }
                        }
                    }
                    return Ok(Some(ev));
                }
            }
        }
        if let Some(path) = self.disk_path(goal_hash, format) {
            if path.exists() {
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("failed reading cached proof `{}`: {e}", path.display()))?;
                let ev = serde_json::from_str::<Evidence>(&text).map_err(|e| {
                    format!("corrupt cached proof `{}`: {e}", path.display())
                })?;
                self.memory.insert(key.clone(), ev.clone());
                if self.use_shared_memory {
                    if let Ok(mut guard) = shared_evidence_cache().lock() {
                        guard.insert(key, ev.clone());
                    }
                }
                return Ok(Some(ev));
            }
        }
        Ok(None)
    }

    pub fn put(&mut self, goal_hash: &str, evidence: &Evidence) {
        let key = (goal_hash.to_string(), evidence_cache_format(&evidence.format));
        self.memory.insert(key.clone(), evidence.clone());
        if self.use_shared_memory {
            if let Ok(mut guard) = shared_evidence_cache().lock() {
                guard.insert(key, evidence.clone());
            }
        }
        if let Some(path) = self.disk_path(goal_hash, &evidence.format) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string(evidence) {
                let _ = std::fs::write(path, json);
            }
        }
    }
}

// =========================================================================
// Seam 5: Admission Policy (Dev vs JPL Strict)
// =========================================================================

/// Policy governing which [`TrustTier`]s are admitted for a build or safety profile.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Policy {
    pub name: String,
    pub max_allowed_tier: TrustTier,
}

impl Policy {
    /// Development policy: admits kernel proofs, certificates, and SMT verdicts.
    pub fn dev_default() -> Self {
        Self {
            name: "dev".to_string(),
            max_allowed_tier: TrustTier::SmtVerified,
        }
    }

    /// Strict safety-profile policy (`#[profile("jpl")]`): admits only kernel-checked
    /// proofs and kernel-checked certificates; rejects compiled-cert and trusted SMT.
    pub fn jpl_strict() -> Self {
        Self {
            name: "jpl".to_string(),
            max_allowed_tier: TrustTier::KernelCert,
        }
    }

    /// Lax iteration policy: admits all tiers (including compiled-cert, SMT verdicts,
    /// and explicitly downgraded `assumed` receipts).
    pub fn lax() -> Self {
        Self {
            name: "lax".to_string(),
            max_allowed_tier: TrustTier::Assumed,
        }
    }

    pub fn admits(&self, receipt: &TrustReceipt) -> Result<(), String> {
        if receipt.tier <= self.max_allowed_tier {
            Ok(())
        } else {
            Err(format!(
                "policy `{}` requires tier <= `{}`, but checker `{}` produced `{}` (TCB: {:?})",
                self.name, self.max_allowed_tier, receipt.checker_id, receipt.tier, receipt.tcb
            ))
        }
    }
}

// =========================================================================
// Verification Engine (Pluggable Registry + Portfolio + Checker Dispatch)
// =========================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum VerificationStatus {
    Verified {
        receipt: TrustReceipt,
        from_cache: bool,
    },
    RejectedByPolicy {
        receipt: TrustReceipt,
        reason: String,
    },
    Disproved {
        prover_id: String,
        counterexample: Counterexample,
    },
    Unverified {
        reasons: Vec<String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObligationReport {
    pub name: String,
    pub kind: String,
    pub goal_hash: String,
    pub status: VerificationStatus,
}

pub struct VerifierEngine {
    pub semantics: Vec<Box<dyn IrSemantics>>,
    pub provers: Vec<Box<dyn Prover>>,
    pub checkers: Vec<Box<dyn Checker>>,
    pub store: EvidenceStore,
    pub policy: Policy,
    /// When `true`, never invoke any `Prover`: replay strictly from `self.store`
    /// through `self.checkers` and fail closed on missing or tampered proofs.
    pub replay_only: bool,
}

impl VerifierEngine {
    /// Default engine: `llvm-sem@21.1`, built-in CDCL+LRAT prover, both kernel-LRAT
    /// and SMT-attestation checkers, in-memory cache, `dev` policy.
    pub fn default_engine(policy: Policy) -> Self {
        let mut engine = Self {
            semantics: vec![Box::new(LlvmSemantics)],
            provers: vec![Box::new(CdclLratProver::default())],
            checkers: vec![
                Box::new(KernelLratChecker::default()),
                Box::new(AletheProofChecker),
                Box::new(SmtAttestationChecker),
            ],
            store: EvidenceStore::in_memory(),
            policy,
            replay_only: false,
        };
        // Auto-register any installed external SMT solver into the portfolio as fallback
        // (for IEEE-754 floats and wide nonlinear bit-vectors). Prefer proof-producing
        // `cvc5 --proof-format=alethe` first so SMT proofs upgrade to `TrustTier::KernelCert`
        // via `AletheProofChecker` and cache cleanly for offline `replay-only` builds.
        for (kind, bin) in detected_external_smt_solvers() {
            match *kind {
                "cvc5" => {
                    engine.provers.push(Box::new(ExternalSmtProver::cvc5_alethe(*bin)));
                    engine.provers.push(Box::new(ExternalSmtProver::cvc5(*bin)));
                }
                "bitwuzla" => engine.provers.push(Box::new(ExternalSmtProver::bitwuzla(*bin))),
                "z3" => engine.provers.push(Box::new(ExternalSmtProver::z3(*bin))),
                _ => {}
            }
        }
        engine
    }

    /// Engine configured with a compiled-cert checker (demonstrates replacing the checker
    /// plugin independently of the prover).
    pub fn with_compiled_lrat_checker(mut self) -> Self {
        self.checkers.retain(|c| c.format() != bitblast::LRAT_FORMAT_ID);
        self.checkers.insert(0, Box::new(CompiledLratChecker::default()));
        self
    }

    /// Fast, permissive engine for `PrimVerifyMode::Lax`: tighter SAT budget so heavy
    /// bit-vector proofs don't stall iteration, paired with `Policy::lax()`.
    pub fn lax_engine() -> Self {
        let mut engine = Self::default_engine(Policy::lax());
        engine.provers[0] = Box::new(CdclLratProver {
            max_clauses: 50_000,
            max_conflicts: 2_000,
        });
        engine
    }

    pub fn with_replay_only(mut self, replay_only: bool) -> Self {
        self.replay_only = replay_only;
        if replay_only {
            self.provers.clear();
        }
        self
    }

    pub fn with_store(mut self, store: EvidenceStore) -> Self {
        self.store = store;
        self
    }

    pub fn add_prover(&mut self, prover: Box<dyn Prover>) {
        self.provers.push(prover);
    }

    pub fn add_checker(&mut self, checker: Box<dyn Checker>) {
        self.checkers.push(checker);
    }

    pub fn semantics_refs(&self) -> Vec<&dyn IrSemantics> {
        self.semantics.iter().map(|s| s.as_ref()).collect()
    }

    /// Verify one `Obligation`:
    /// 1. Try cached `Evidence` for any registered `Checker` format (no solver needed!).
    /// 2. Otherwise run the ordered `Prover` portfolio.
    /// 3. Independently verify returned `Evidence` via a matching `Checker`.
    /// 4. Enforce `self.policy` on the resulting `TrustReceipt`.
    pub fn verify(&mut self, obligation: &Obligation) -> ObligationReport {
        // Step 1: Check content-addressed cache first (deterministic replay without invoking solvers).
        let checker_formats: Vec<String> =
            self.checkers.iter().map(|c| c.format().to_string()).collect();
        let mut cache_errors: Vec<String> = Vec::new();
        for fmt in checker_formats {
            match self.store.get_checked(&obligation.goal_hash, &fmt) {
                Ok(Some(ev)) => match self.check_evidence(obligation, &ev) {
                    Ok(receipt) => {
                        let status = match self.policy.admits(&receipt) {
                            Ok(()) => VerificationStatus::Verified {
                                receipt,
                                from_cache: true,
                            },
                            Err(reason) => {
                                VerificationStatus::RejectedByPolicy { receipt, reason }
                            }
                        };
                        return ObligationReport {
                            name: obligation.name.clone(),
                            kind: obligation.kind.to_string(),
                            goal_hash: obligation.goal_hash.clone(),
                            status,
                        };
                    }
                    Err(err) => {
                        // Fail-closed: tampered or invalid cached certificate is NEVER admitted.
                        cache_errors.push(format!(
                            "cached `{fmt}` certificate REJECTED ({err})"
                        ));
                    }
                },
                Ok(None) => {}
                Err(err) => {
                    cache_errors.push(format!("cached `{fmt}` entry REJECTED ({err})"));
                }
            }
        }

        if self.replay_only {
            if cache_errors.is_empty() {
                cache_errors.push(format!(
                    "replay-only mode: no cached certificate for `{}` (provers disabled)",
                    obligation.goal_hash
                ));
            }
            return ObligationReport {
                name: obligation.name.clone(),
                kind: obligation.kind.to_string(),
                goal_hash: obligation.goal_hash.clone(),
                status: VerificationStatus::Unverified {
                    reasons: cache_errors,
                },
            };
        }

        // Step 2: Run pluggable prover portfolio.
        let needed = obligation.theories();
        let mut reasons = cache_errors;
        for prover in &self.provers {
            if !prover.supported_theories().subsumes(needed) {
                reasons.push(format!(
                    "{}: skipped (does not support {:?})",
                    prover.id(),
                    needed
                ));
                continue;
            }
            match prover.prove(obligation) {
                ProverOutcome::Proved(ev) => {
                    match self.check_evidence(obligation, &ev) {
                        Ok(receipt) => {
                            self.store.put(&obligation.goal_hash, &ev);
                            let status = match self.policy.admits(&receipt) {
                                Ok(()) => VerificationStatus::Verified {
                                    receipt,
                                    from_cache: false,
                                },
                                Err(reason) => {
                                    VerificationStatus::RejectedByPolicy { receipt, reason }
                                }
                            };
                            return ObligationReport {
                                name: obligation.name.clone(),
                                kind: obligation.kind.to_string(),
                                goal_hash: obligation.goal_hash.clone(),
                                status,
                            };
                        }
                        Err(err) => {
                            // Untrusted prover produced invalid evidence — never trust it!
                            reasons.push(format!(
                                "{}: REJECTED bogus evidence ({err})",
                                prover.id()
                            ));
                        }
                    }
                }
                ProverOutcome::Disproved(cx) => {
                    return ObligationReport {
                        name: obligation.name.clone(),
                        kind: obligation.kind.to_string(),
                        goal_hash: obligation.goal_hash.clone(),
                        status: VerificationStatus::Disproved {
                            prover_id: prover.id().to_string(),
                            counterexample: cx,
                        },
                    };
                }
                ProverOutcome::Unknown(msg) => {
                    reasons.push(format!("{}: {msg}", prover.id()));
                }
            }
        }

        ObligationReport {
            name: obligation.name.clone(),
            kind: obligation.kind.to_string(),
            goal_hash: obligation.goal_hash.clone(),
            status: VerificationStatus::Unverified { reasons },
        }
    }

    /// Package admission checks the supplied evidence against the actual
    /// reconstructed goal. Neither the solver portfolio nor an unrelated
    /// local cache entry may repair missing or tampered package evidence.
    pub(crate) fn replay_packaged(
        &self,
        obligation: &Obligation,
        evidence: &Evidence,
    ) -> Result<TrustReceipt, String> {
        // A local solver attestation is not a portable proof. Only the
        // LRAT checker reconstructs the obligation independently of the
        // package producer's solver and its claims about solver output.
        if evidence.format != bitblast::LRAT_FORMAT_ID {
            return Err(format!("{} is not an independently replayable package certificate", evidence.format));
        }
        let receipt = self.check_evidence(obligation, evidence)?;
        self.policy.admits(&receipt)?;
        if receipt.goal_hash != obligation.goal_hash || receipt.semantics_id != obligation.semantics_id
            || receipt.tier == TrustTier::Assumed {
            return Err("package receipt does not discharge this obligation".into());
        }
        Ok(receipt)
    }

    fn check_evidence(
        &self,
        obligation: &Obligation,
        ev: &Evidence,
    ) -> Result<TrustReceipt, String> {
        let checker = self
            .checkers
            .iter()
            .find(|c| c.format() == ev.format)
            .ok_or_else(|| format!("no checker registered for format `{}`", ev.format))?;
        checker.check(obligation, ev).map_err(|e| e.to_string())
    }
}

fn detected_external_smt_solvers() -> &'static [(&'static str, &'static str)] {
    static DETECTED: std::sync::OnceLock<Vec<(&'static str, &'static str)>> =
        std::sync::OnceLock::new();
    DETECTED
        .get_or_init(|| {
            [("cvc5", "cvc5"), ("bitwuzla", "bitwuzla"), ("z3", "z3")]
                .into_iter()
                .filter(|(_, bin)| command_exists(bin))
                .collect()
        })
        .as_slice()
}

fn command_exists(bin: &str) -> bool {
    std::process::Command::new("which")
        .arg(bin)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// =========================================================================
// CLI Entrypoint: `cinch verify-prims <file.cinch ...>`
// =========================================================================

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AuditSummary {
    pub policy: String,
    pub prim_bodies_seen: usize,
    pub skipped_unsafe: usize,
    pub skipped_unsupported: usize,
    pub obligations_total: usize,
    pub verified: usize,
    pub verified_from_cache: usize,
    pub disproved: usize,
    pub rejected_by_policy: usize,
    pub unverified: usize,
    pub findings: Vec<ObligationReport>,
}

pub fn cli(args: &[String]) -> i32 {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut policy_name = "dev".to_string();
    let mut checker_mode = "kernel".to_string();
    let mut smt_bin: Option<String> = None;
    let mut cadical_bin: Option<String> = None;
    let mut cache_dir: Option<PathBuf> = proof_cache_dir_from_env();
    let mut replay_only = replay_only_from_env();
    let mut emit_smt_dir: Option<PathBuf> = None;
    let mut audit_unsafe = false;
    let mut audit_cache_line_files: Vec<PathBuf> = Vec::new();
    let mut word_bits: u16 = 64;
    let mut json_out = false;
    let mut verbose = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if let Some(p) = a.strip_prefix("--policy=") {
            policy_name = p.to_string();
        } else if let Some(c) = a.strip_prefix("--checker=") {
            checker_mode = c.to_string();
        } else if let Some(s) = a.strip_prefix("--smt=") {
            smt_bin = Some(s.to_string());
        } else if let Some(s) = a.strip_prefix("--cadical=") {
            cadical_bin = Some(s.to_string());
        } else if let Some(d) = a.strip_prefix("--cache-dir=").or_else(|| a.strip_prefix("--proof-cache=")) {
            cache_dir = Some(PathBuf::from(d));
        } else if let Some(ws) = a.strip_prefix("--word-size=") {
            match ws {
                "32" => word_bits = 32,
                "64" => word_bits = 64,
                other => {
                    eprintln!("cinch verify-prims: unsupported --word-size=`{other}` (expected 32 or 64)");
                    return 2;
                }
            }
        } else if let Some(triple) = a.strip_prefix("--target=") {
            let arch = triple.split('-').next().unwrap_or(triple);
            if matches!(arch, "wasm32" | "i386" | "i686" | "arm" | "armv7" | "riscv32" | "mips") {
                word_bits = 32;
            } else if matches!(arch, "x86_64" | "aarch64" | "arm64" | "riscv64" | "wasm64" | "powerpc64le") {
                word_bits = 64;
            } else {
                eprintln!("cinch verify-prims: unrecognized --target=`{triple}`");
                return 2;
            }
        } else if a == "--replay-only" {
            replay_only = true;
        } else if a == "--audit-unsafe" {
            audit_unsafe = true;
        } else if let Some(p) = a.strip_prefix("--audit-cache-line=") {
            audit_cache_line_files.push(PathBuf::from(p));
        } else if let Some(d) = a.strip_prefix("--emit-smt=") {
            emit_smt_dir = Some(PathBuf::from(d));
        } else if a == "--json" {
            json_out = true;
        } else if a == "--verbose" || a == "-v" {
            verbose = true;
        } else if a == "--help" || a == "-h" {
            eprintln!(
                "usage: cinch verify-prims <file.cinch...> [options]\n\
                 options:\n\
                 \x20 --policy=dev|jpl|lax      admission policy (default: dev)\n\
                 \x20 --checker=kernel|compiled LRAT checker TCB tier (default: kernel)\n\
                 \x20 --word-size=32|64         target pointer/word width in bits (default: 64)\n\
                 \x20 --target=<triple>         resolve pointer/word width from target triple\n\
                 \x20 --smt=<binary>            plug in external SMT-LIB 2 solver (z3/bitwuzla/cvc5)\n\
                 \x20 --cadical=<binary>        plug in external CaDiCaL LRAT solver\n\
                 \x20 --proof-cache=<dir>       content-addressed evidence cache directory (--cache-dir)\n\
                 \x20 --replay-only             replay cached proofs only (zero provers; fail closed)\n\
                 \x20 --emit-smt=<dir>          write generated .smt2 files for unverified/all goals\n\
                 \x20 --audit-unsafe            audit unsafe llvm memory/atomic/syscall contracts\n\
                 \x20 --audit-cache-line=<file> audit #[repr(C, align(128))] ring struct cache-line isolation\n\
                 \x20 --json                    emit machine-readable JSON report\n\
                 \x20 --verbose                 print every verified obligation receipt"
            );
            return 0;
        } else if a.starts_with('-') {
            eprintln!("cinch verify-prims: unknown flag `{a}`");
            return 2;
        } else {
            files.push(PathBuf::from(a));
        }
        i += 1;
    }

    if files.is_empty() && audit_cache_line_files.is_empty() {
        eprintln!("cinch verify-prims: expected at least one `.cinch` file");
        return 2;
    }

    let policy = match policy_name.as_str() {
        "dev" => Policy::dev_default(),
        "jpl" => Policy::jpl_strict(),
        "lax" => Policy::lax(),
        other => {
            eprintln!("cinch verify-prims: unknown policy `{other}` (expected `dev`, `jpl`, or `lax`)");
            return 2;
        }
    };

    let mut engine = if policy.name == "lax" {
        VerifierEngine::lax_engine()
    } else {
        VerifierEngine::default_engine(policy)
    };
    if checker_mode == "compiled" {
        engine = engine.with_compiled_lrat_checker();
    }
    if let Some(dir) = cache_dir {
        engine.store = EvidenceStore::with_disk_dir(dir);
    }
    if replay_only {
        engine = engine.with_replay_only(true);
    } else {
        if let Some(bin) = cadical_bin {
            engine.provers.insert(0, Box::new(ExternalSatProver::cadical(bin)));
        }
        if let Some(bin) = smt_bin {
            if bin.contains("cvc5") {
                engine.add_prover(Box::new(ExternalSmtProver::cvc5_alethe(bin.clone())));
                engine.add_prover(Box::new(ExternalSmtProver::cvc5(bin)));
            } else if bin.contains("bitwuzla") {
                engine.add_prover(Box::new(ExternalSmtProver::bitwuzla(bin)));
            } else {
                engine.add_prover(Box::new(ExternalSmtProver::z3(bin)));
            }
        }
    }

    if let Some(dir) = &emit_smt_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let mut summary = AuditSummary {
        policy: engine.policy.name.clone(),
        ..Default::default()
    };

    for file in &files {
        let extracted: Vec<ExtractedPrimBody> = {
            let sems = engine.semantics_refs();
            match prelude_bridge::extract_file_obligations_for_word_bits(file, &sems, word_bits) {
                Ok(e) => e,
                Err(err) => {
                    eprintln!("cinch verify-prims: {}: {err}", file.display());
                    return 1;
                }
            }
        };

        for body in extracted {
            summary.prim_bodies_seen += 1;
            if body.is_unsafe {
                summary.skipped_unsafe += 1;
                continue;
            }
            if let Some(reason) = &body.skip_reason {
                summary.skipped_unsupported += 1;
                if verbose && !json_out {
                    println!(
                        "  [skip] {}.{} ({}) — {reason}",
                        body.module, body.prim_name, body.when_desc
                    );
                }
                continue;
            }

            for ob in &body.obligations {
                summary.obligations_total += 1;
                if let Some(dir) = &emit_smt_dir {
                    let fname = format!("{}.smt2", ob.name.replace(['.', ':', '#'], "_"));
                    let _ = std::fs::write(dir.join(fname), emit_smtlib2(ob));
                }
                let report = engine.verify(ob);
                match &report.status {
                    VerificationStatus::Verified { receipt, from_cache } => {
                        summary.verified += 1;
                        if *from_cache {
                            summary.verified_from_cache += 1;
                        }
                        if verbose && !json_out {
                            println!(
                                "  [PASS] {} ({}, {}, cache={}): {}",
                                report.name,
                                receipt.tier,
                                receipt.checker_id,
                                from_cache,
                                receipt.details
                            );
                        }
                    }
                    VerificationStatus::Disproved { prover_id, counterexample } => {
                        summary.disproved += 1;
                        if !json_out {
                            println!(
                                "  [FAIL] {} disproved by {}: {}",
                                report.name, prover_id, counterexample.summary
                            );
                            for (k, v) in &counterexample.inputs {
                                println!("         {k} = {v}");
                            }
                        }
                        summary.findings.push(report);
                    }
                    VerificationStatus::RejectedByPolicy { reason, .. } => {
                        summary.rejected_by_policy += 1;
                        if !json_out {
                            println!("  [POLICY] {}: {reason}", report.name);
                        }
                        summary.findings.push(report);
                    }
                    VerificationStatus::Unverified { reasons } => {
                        summary.unverified += 1;
                        if verbose && !json_out {
                            println!(
                                "  [OPEN] {} — {}",
                                report.name,
                                reasons.join("; ")
                            );
                        }
                    }
                }
            }
        }
    }

    if json_out {
        println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    } else {
        println!(
            "\nprim-verify summary (policy={}): bodies={} (unsafe={}, unsupported={}) | \
             obligations={} | verified={} (cached={}) | disproved={} | policy-rejected={} | open={}",
            summary.policy,
            summary.prim_bodies_seen,
            summary.skipped_unsafe,
            summary.skipped_unsupported,
            summary.obligations_total,
            summary.verified,
            summary.verified_from_cache,
            summary.disproved,
            summary.rejected_by_policy,
            summary.unverified
        );
    }

    let mut boundary_violations = 0usize;
    if audit_unsafe {
        for file in &files {
            match mem_contract::audit_file_contracts_for_word_bits(file, word_bits) {
                Ok(rep) => {
                    boundary_violations += rep.violations.len();
                    if !json_out {
                        println!(
                            "boundary-audit {}: unsafe={} atomics={} mem={} asm={} syscalls={} violations={}",
                            file.display(),
                            rep.unsafe_bodies_audited,
                            rep.atomic_ops_checked,
                            rep.memory_ops_checked,
                            rep.inline_asm_checked,
                            rep.linux_syscalls_checked,
                            rep.violations.len()
                        );
                        for v in &rep.violations {
                            println!("  [CONTRACT] {}.{}#{} ({}): {}", v.module, v.prim_name, v.body_index, v.rule, v.message);
                        }
                    }
                }
                Err(err) => {
                    eprintln!("cinch verify-prims: boundary audit {}: {err}", file.display());
                    return 1;
                }
            }
        }
    }

    for cl_file in &audit_cache_line_files {
        match mem_contract::audit_cache_line_file(cl_file, mem_contract::MIN_CACHE_LINE_BYTES) {
            Ok(rep) => {
                boundary_violations += rep.violations.len();
                if json_out {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                } else {
                    println!(
                        "cache-line-audit {}: structs={} cursor_pairs={} violations={}",
                        cl_file.display(),
                        rep.structs_checked,
                        rep.cursor_pairs_checked,
                        rep.violations.len()
                    );
                    for v in &rep.violations {
                        println!("  [CACHE-LINE] {} ({}): {}", v.struct_name, v.rule, v.message);
                    }
                }
            }
            Err(err) => {
                eprintln!("cinch verify-prims: cache-line audit {}: {err}", cl_file.display());
                return 1;
            }
        }
    }

    if summary.disproved > 0
        || summary.rejected_by_policy > 0
        || boundary_violations > 0
        || (replay_only && summary.unverified > 0)
    {
        1
    } else {
        0
    }
}

/// CLI entrypoint for `cinch verify-codegen [<file.cinch>] [--module=<Mod>] [--target=<triple>|--word-size=32|64]`:
/// checks the program (resolving `cinch/stdlib` when `--module` is given), emits LLVM IR,
/// and runs LRAT translation validation (`SemGraph(Core) ⊑ SemGraph(LLVM)`) across all
/// pure scalar functions in the target module prefix.
pub fn cli_verify_codegen(args: &[String]) -> i32 {
    let mut path_str: Option<&str> = None;
    let mut module_filter: Option<String> = None;
    let mut target_triple: Option<&str> = None;
    let mut word_bits_override: Option<u32> = None;
    let mut i = 0usize;
    while i < args.len() {
        let a = &args[i];
        if let Some(m) = a.strip_prefix("--module=") {
            module_filter = Some(m.to_string());
        } else if a == "--module" {
            if let Some(next) = args.get(i + 1) {
                module_filter = Some(next.clone());
                i += 1;
            } else {
                eprintln!("cinch verify-codegen: --module requires a value");
                return 2;
            }
        } else if let Some(t) = a.strip_prefix("--target=") {
            target_triple = Some(t);
        } else if a == "--target" {
            if let Some(next) = args.get(i + 1) {
                target_triple = Some(next.as_str());
                i += 1;
            } else {
                eprintln!("cinch verify-codegen: --target requires a value");
                return 2;
            }
        } else if let Some(ws) = a.strip_prefix("--word-size=") {
            match ws {
                "32" => word_bits_override = Some(32),
                "64" => word_bits_override = Some(64),
                other => {
                    eprintln!("cinch verify-codegen: unsupported --word-size=`{other}` (expected 32 or 64)");
                    return 2;
                }
            }
        } else if a == "--word-size" {
            match args.get(i + 1).map(|s| s.as_str()) {
                Some("32") => {
                    word_bits_override = Some(32);
                    i += 1;
                }
                Some("64") => {
                    word_bits_override = Some(64);
                    i += 1;
                }
                other => {
                    eprintln!("cinch verify-codegen: unsupported --word-size=`{}` (expected 32 or 64)", other.unwrap_or(""));
                    return 2;
                }
            }
        } else if !a.starts_with('-') && path_str.is_none() {
            path_str = Some(a.as_str());
        }
        i += 1;
    }
    if path_str.is_none() && module_filter.is_none() {
        eprintln!("usage: cinch verify-codegen [<file.cinch>] [--module=<Module>] [--target=<triple>|--word-size=32|64]");
        return 2;
    }
    let mut profile = match target_triple {
        Some(triple) => {
            let arch = triple.split('-').next().unwrap_or(triple);
            if arch == "wasm32" {
                crate::core::TargetProfile::wasm32(crate::core::ArtifactProfile::CoreWasm)
            } else if arch == "wasm64" {
                crate::core::TargetProfile::wasm64(crate::core::ArtifactProfile::CoreWasm)
            } else if matches!(arch, "i386" | "i686" | "arm" | "armv7" | "riscv32" | "mips") {
                let mut p = crate::core::TargetProfile::native();
                p.triple = triple.to_string();
                p.arch = arch.to_string();
                p.word_size = 32;
                p
            } else if matches!(arch, "x86_64" | "aarch64" | "arm64" | "riscv64" | "wasm64" | "powerpc64le") {
                let mut p = crate::core::TargetProfile::native();
                p.triple = triple.to_string();
                p.arch = arch.to_string();
                p.word_size = 64;
                p
            } else {
                eprintln!("cinch verify-codegen: unrecognized --target=`{triple}`");
                return 2;
            }
        }
        None => crate::core::TargetProfile::native(),
    };
    if let Some(wb) = word_bits_override {
        profile.word_size = wb;
    }
    let (program, prefix, emit_mod) = if let Some(mod_name) = module_filter {
        let prefix = if mod_name.ends_with('.') {
            mod_name.clone()
        } else {
            format!("{mod_name}.")
        };
        let checked = if let Some(p) = path_str {
            crate::driver::check_project_for_codegen_verify(std::path::Path::new(p), &profile)
        } else {
            let tmp_dir = std::env::temp_dir().join(format!(
                "cinch-verify-codegen-{}-{}",
                std::process::id(),
                mod_name.replace(['.', '/'], "_")
            ));
            let _ = std::fs::create_dir_all(&tmp_dir);
            let main_file = tmp_dir.join("main.cinch");
            let driver_src = format!("import {mod_name}\n");
            let res = std::fs::write(&main_file, driver_src)
                .map_err(|e| crate::Error::plain(e.to_string()))
                .and_then(|_| crate::driver::check_project_for_codegen_verify(&main_file, &profile));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            res
        };
        match checked {
            Ok(p) => (p, prefix, Some(mod_name.trim_end_matches('.').to_string())),
            Err(e) => {
                eprintln!("cinch verify-codegen: check failed: {e}");
                return 1;
            }
        }
    } else {
        let path_str = path_str.unwrap();
        let path = std::path::Path::new(path_str);
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cinch verify-codegen: cannot read `{}`: {e}", path.display());
                return 2;
            }
        };
        match crate::driver::check_sources_profile(&src, path_str, &profile) {
            Ok(p) => (p, "Main.".to_string(), None),
            Err(e) => {
                eprintln!("cinch verify-codegen: check failed: {e}");
                return 1;
            }
        }
    };
    let ir = match &emit_mod {
        Some(selected_module) => {
            let mod_list = vec![selected_module.clone()];
            match crate::codegen::emit_library_ir_for_modules(&profile, &program, &mod_list) {
                Ok(ir) => ir,
                Err(e) => {
                    eprintln!("cinch verify-codegen: codegen failed: {e}");
                    return 1;
                }
            }
        }
        None => match crate::codegen::emit_for(&profile, &program) {
            Ok(ir) => ir,
            Err(e) => {
                eprintln!("cinch verify-codegen: codegen failed: {e}");
                return 1;
            }
        },
    };
    let reports = translate_val::validate_program_codegen_for_word_bits(
        &program,
        &ir,
        &prefix,
        profile.word_size as u16,
    );
    let mut verified = 0usize;
    let mut disproved = 0usize;
    for r in &reports {
        println!("  [{}] {} ({}) — {}", r.status.to_uppercase(), r.fn_name, r.stage, r.details);
        if r.status == "verified" {
            verified += 1;
        } else if r.status == "disproved" {
            disproved += 1;
        }
    }
    println!(
        "\nverify-codegen summary: functions={} verified={} disproved={}",
        reports.len(),
        verified,
        disproved
    );
    if disproved > 0 { 1 } else { 0 }
}

// =========================================================================
// Tests
// =========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prim_verify::prelude_bridge::{extract_file_obligations, extract_source_obligations};
    use std::path::PathBuf;

    fn verify_snippet(src: &str, policy: Policy) -> Vec<ObligationReport> {
        let mut engine = VerifierEngine::default_engine(policy);
        let bodies = {
            let sems = engine.semantics_refs();
            extract_source_obligations(src, &sems).expect("snippet should parse")
        };
        let mut reports = Vec::new();
        for b in bodies {
            for ob in b.obligations {
                reports.push(engine.verify(&ob));
            }
        }
        reports
    }

    #[test]
    fn proves_poison_freedom_of_masked_shift_and_simd_splat_with_lrat() {
        let src = r#"
module Test
  prim wrapping-shl-i8: I8 -> U32 -> I8
    llvm {
      %m = and i32 %1, 7
      %s = trunc i32 %m to i8
      %r = shl i8 %0, %s
      ret i8 %r
    }
  prim simd-u8x16-splat: U8 -> U128
    llvm {
      %v0 = insertelement <16 x i8> poison, i8 %0, i64 0
      %v = shufflevector <16 x i8> %v0, <16 x i8> poison, <16 x i32> zeroinitializer
      %r = bitcast <16 x i8> %v to i128
      ret i128 %r
    }
"#;
        let reports = verify_snippet(src, Policy::jpl_strict());
        assert_eq!(reports.len(), 4); // 2 well-defined + 2 functional-equiv
        for r in &reports {
            match &r.status {
                VerificationStatus::Verified { receipt, .. } => {
                    assert_eq!(receipt.tier, TrustTier::KernelCert);
                    assert_eq!(receipt.evidence_format, "lrat/v1");
                }
                other => panic!("expected KernelCert verification for {}, got {other:?}", r.name),
            }
        }
    }

    #[test]
    fn disproves_unmasked_shift_poison_and_sdiv_ub_with_validated_counterexamples() {
        let src = r#"
module Bad
  prim unmasked-shl-i8: I8 -> I8 -> I8
    llvm {
      %r = shl i8 %0, %1
      ret i8 %r
    }
  prim raw-sdiv-i8: I8 -> I8 -> I8
    llvm {
      %r = sdiv i8 %0, %1
      ret i8 %r
    }
"#;
        let reports = verify_snippet(src, Policy::dev_default());
        assert_eq!(reports.len(), 2);
        for r in &reports {
            match &r.status {
                VerificationStatus::Disproved { counterexample, .. } => {
                    assert!(
                        counterexample.validated,
                        "counterexample for {} must be independently confirmed",
                        r.name
                    );
                }
                other => panic!("expected Disproved for {}, got {other:?}", r.name),
            }
        }
    }

    #[test]
    fn catches_u64_to_usize_32bit_refinement_violation_and_proves_i8_to_isize() {
        let src = r#"
module Narrow
  prim u64-to-usize: (x: U64) -> refined (r == x) Usize
    llvm {
      %r = trunc i64 %0 to i32
      ret i32 %r
    } when word-size 32
  prim i8-to-isize: (x: I8) -> refined (InRange (-128) 127 r && r == x) Isize
    llvm {
      %r = sext i8 %0 to i32
      ret i32 %r
    } when word-size 32
"#;
        let reports = verify_snippet(src, Policy::jpl_strict());
        let u64_ref = reports
            .iter()
            .find(|r| r.name.contains("u64-to-usize") && r.name.ends_with("::refinement"))
            .expect("u64-to-usize refinement obligation");
        match &u64_ref.status {
            VerificationStatus::Disproved { counterexample, .. } => {
                assert!(counterexample.validated);
            }
            other => panic!("expected u64-to-usize 32-bit refinement to be disproved, got {other:?}"),
        }

        let i8_ref = reports
            .iter()
            .find(|r| r.name.contains("i8-to-isize") && r.name.ends_with("::refinement"))
            .expect("i8-to-isize refinement obligation");
        assert!(matches!(i8_ref.status, VerificationStatus::Verified { .. }));
    }

    #[test]
    fn tampered_lrat_certificate_is_rejected_by_independent_checker() {
        let src = r#"
module Tamper
  prim wrapping-shl-i8: I8 -> U32 -> I8
    llvm {
      %m = and i32 %1, 7
      %s = trunc i32 %m to i8
      %r = shl i8 %0, %s
      ret i8 %r
    }
"#;
        let sems: Vec<&dyn IrSemantics> = vec![&LlvmSemantics];
        let bodies = extract_source_obligations(src, &sems).unwrap();
        let ob = &bodies[0].obligations[0];

        // A malicious prover fabricates an invalid empty-clause derivation with bogus hint.
        let bogus = Evidence {
            format: bitblast::LRAT_FORMAT_ID.to_string(),
            prover_id: "evil-prover".to_string(),
            payload: "999999 0 1 0\n".to_string(),
        };
        let checker = KernelLratChecker::default();
        assert!(checker.check(ob, &bogus).is_err());
        let engine = VerifierEngine::default_engine(Policy::dev_default());
        assert!(engine.replay_packaged(ob, &bogus).is_err());
        for format in [smt::SMT_ATTESTATION_FORMAT_ID, smt::ALETHE_FORMAT_ID] {
            let attestation = Evidence { format: format.into(), ..bogus.clone() };
            let err = engine.replay_packaged(ob, &attestation).unwrap_err();
            assert!(err.contains("not an independently replayable package certificate"), "{err}");
        }
    }

    #[test]
    fn pluggable_smt_prover_and_policy_differentiation_dev_vs_jpl() {
        // Demonstrates plugging an SMT prover that produces `smt-attestation/v1`:
        // `dev` policy admits it (`TrustTier::SmtVerified`), while `jpl` policy rejects it!
        struct FakeSmtProver;
        impl Prover for FakeSmtProver {
            fn id(&self) -> &str {
                "fake-bitwuzla@test"
            }
            fn supported_theories(&self) -> TheorySet {
                TheorySet::all()
            }
            fn prove(&self, obligation: &Obligation) -> ProverOutcome {
                // Ensure SMT-LIB 2 emitter succeeds on IEEE-754 float obligation.
                let script = emit_smtlib2(obligation);
                assert!(script.contains("(set-logic QF_FPBV)"));
                assert!(script.contains("fp.roundToIntegral"));
                let att = smt::SmtAttestation {
                    solver_id: self.id().to_string(),
                    solver_binary: "fake-bitwuzla".to_string(),
                    emitter_id: smt::SMT_EMITTER_VERSION_ID.to_string(),
                    goal_hash: obligation.goal_hash.clone(),
                    semantics_id: obligation.semantics_id.clone(),
                    verdict: "unsat".to_string(),
                };
                ProverOutcome::Proved(Evidence {
                    format: smt::SMT_ATTESTATION_FORMAT_ID.to_string(),
                    prover_id: self.id().to_string(),
                    payload: serde_json::to_string(&att).unwrap(),
                })
            }
        }

        let src = r#"
module FloatTest
  prim saturating-f64-to-i8: F64 -> I8
    llvm {
      %lo = fcmp ogt double %0, 0xC060200000000000
      %hi = fcmp olt double %0, 0x4060000000000000
      %ok = and i1 %lo, %hi
      %safe = select i1 %ok, double %0, double 0.0
      %v = fptosi double %safe to i8
      %above = fcmp oge double %0, 0x4060000000000000
      %below = fcmp ole double %0, 0xC060200000000000
      %a = select i1 %above, i8 127, i8 %v
      %r = select i1 %below, i8 -128, i8 %a
      ret i8 %r
    }
"#;
        let sems: Vec<&dyn IrSemantics> = vec![&LlvmSemantics];
        let bodies = extract_source_obligations(src, &sems).unwrap();
        let ob = &bodies[0].obligations[0];

        // Dev policy admits `SmtVerified`.
        let mut dev_engine = VerifierEngine::default_engine(Policy::dev_default());
        dev_engine.provers = vec![Box::new(FakeSmtProver)];
        let r_dev = dev_engine.verify(ob);
        assert!(matches!(
            r_dev.status,
            VerificationStatus::Verified {
                receipt: TrustReceipt { tier: TrustTier::SmtVerified, .. },
                ..
            }
        ));

        // JPL strict policy rejects `SmtVerified`!
        let mut jpl_engine = VerifierEngine::default_engine(Policy::jpl_strict());
        jpl_engine.provers = vec![Box::new(FakeSmtProver)];
        let r_jpl = jpl_engine.verify(ob);
        assert!(matches!(r_jpl.status, VerificationStatus::RejectedByPolicy { .. }));
    }

    #[test]
    fn evidence_cache_replays_verified_lrat_without_any_prover_registered() {
        let src = r#"
module CacheTest
  prim simd-bitselect: U128 -> U128 -> U128 -> U128
    llvm {
      %notm = xor i128 %0, -1
      %a = and i128 %0, %1
      %c = and i128 %notm, %2
      %r = or i128 %a, %c
      ret i128 %r
    }
"#;
        let dir = tempfile::tempdir().unwrap();
        let sems: Vec<&dyn IrSemantics> = vec![&LlvmSemantics];
        let bodies = extract_source_obligations(src, &sems).unwrap();
        let equiv_ob = bodies[0]
            .obligations
            .iter()
            .find(|o| o.name.ends_with("::equiv"))
            .unwrap();

        // Phase 1: Prove and populate disk cache.
        let mut producer = VerifierEngine::default_engine(Policy::jpl_strict());
        producer.store = EvidenceStore::with_disk_dir(dir.path().to_path_buf());
        let r1 = producer.verify(equiv_ob);
        assert!(matches!(
            r1.status,
            VerificationStatus::Verified { from_cache: false, .. }
        ));

        // Phase 2: Downstream build with ZERO provers installed replays from cache!
        let mut consumer = VerifierEngine::default_engine(Policy::jpl_strict());
        consumer.provers.clear();
        consumer.store = EvidenceStore::with_disk_dir(dir.path().to_path_buf());
        let r2 = consumer.verify(equiv_ob);
        assert!(matches!(
            r2.status,
            VerificationStatus::Verified { from_cache: true, .. }
        ));
    }

    #[test]
    fn lrat_cache_isolates_legacy_encoding_keys() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = EvidenceStore::with_disk_dir(dir.path().to_path_buf());
        let goal = "sha256:encoding-version";
        let evidence = Evidence { format: bitblast::LRAT_FORMAT_ID.into(),
            prover_id: "legacy-encoding".into(), payload: "not a current certificate".into() };
        store.memory.insert((goal.into(), evidence.format.clone()), evidence.clone());
        store.use_shared_memory = true;
        shared_evidence_cache().lock().unwrap()
            .insert((goal.into(), evidence.format.clone()), evidence.clone());
        let legacy = dir.path().join("sha256_encoding-version.lrat_v1.json");
        std::fs::write(&legacy, serde_json::to_string(&evidence).unwrap()).unwrap();
        assert!(store.get_checked(goal, &evidence.format).unwrap().is_none());
        store.put(goal, &evidence);
        let path = store.disk_path(goal, &evidence.format).unwrap();
        assert_ne!(path, legacy);
        assert!(path.file_name().unwrap().to_string_lossy().contains(bitblast::BITBLAST_VERSION_ID));
        assert!(store.memory.contains_key(&(goal.into(), evidence_cache_format(&evidence.format))));
        assert_eq!(store.get_checked(goal, &evidence.format).unwrap().unwrap().payload, evidence.payload);
        assert_eq!(store.disk_path(goal, "alethe/v1").unwrap(),
            dir.path().join("sha256_encoding-version.alethe_v1.json"));
    }

    #[test]
    fn source_spec_clause_proves_equivalent_llvm_body_and_rejects_wrong_body() {
        let good = r#"
module SpecTest
  spec twice-spec: U32 -> U32
  twice-spec x = wrapping-add-u32 x x

  prim twice: U32 -> U32 spec twice-spec
    llvm {
      %r = shl i32 %0, 1
      ret i32 %r
    }
"#;
        let reports = verify_snippet(good, Policy::jpl_strict());
        let spec_rep = reports
            .iter()
            .find(|r| r.name.contains("::spec("))
            .expect("source spec obligation");
        assert!(
            matches!(
                &spec_rep.status,
                VerificationStatus::Verified {
                    receipt: TrustReceipt { tier: TrustTier::KernelCert, .. },
                    ..
                }
            ),
            "expected shl 1 == wrapping-add-u32 x x to verify, got {spec_rep:?}"
        );

        let bad = good.replace("shl i32 %0, 1", "add i32 %0, 1");
        let bad_reports = verify_snippet(&bad, Policy::jpl_strict());
        let bad_spec = bad_reports
            .iter()
            .find(|r| r.name.contains("::spec("))
            .expect("source spec obligation");
        match &bad_spec.status {
            VerificationStatus::Disproved { counterexample, .. } => {
                assert!(counterexample.validated);
            }
            other => panic!("expected broken body to be disproved, got {other:?}"),
        }
    }

    #[test]
    fn audits_real_prelude_with_zero_disproved_obligations() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let files = [
            manifest_dir.join("prelude/prim/machine.cinch"),
            manifest_dir.join("prelude/prim/wide.cinch"),
            manifest_dir.join("prelude/data/machine.cinch"),
            manifest_dir.join("prelude/data/wide.cinch"),
        ];

        let mut engine = VerifierEngine::default_engine(Policy::jpl_strict());
        let mut verified = 0usize;
        let mut disproved_names = Vec::new();

        for path in &files {
            let bodies = {
                let sems = engine.semantics_refs();
                extract_file_obligations(path, &sems).expect("prelude file should parse")
            };
            for b in bodies {
                for ob in b.obligations {
                    match engine.verify(&ob).status {
                        VerificationStatus::Verified { .. } => verified += 1,
                        VerificationStatus::Disproved { .. } => disproved_names.push(ob.name),
                        _ => {}
                    }
                }
            }
        }

        // Hundreds of real prelude LLVM bodies are mathematically proved with LRAT,
        // and after fixing the 32-bit refinement preconditions and marking raw unchecked
        // division prims `unsafe`, zero obligations are disproved!
        assert!(
            verified >= 500,
            "expected >= 500 kernel-LRAT verified obligations across prelude prims, got {verified}"
        );
        assert!(
            disproved_names.is_empty(),
            "expected zero disproved prelude obligations, got {disproved_names:?}"
        );
    }

    #[test]
    fn acyclic_cfg_br_phi_guards_ub_and_rejects_cycles() {
        // Guarded udiv via acyclic `br i1` + `phi`: well-defined for ALL U8 inputs
        // because the `udiv` in `nonzero:` is guarded by `reach[nonzero] = (%1 != 0)`!
        let src = r#"
module Test
  prim safe-div-u8: U8 -> U8 -> U8
    llvm {
      %z = icmp eq i8 %1, 0
      br i1 %z, label %zero, label %nonzero
    zero:
      br label %done
    nonzero:
      %q = udiv i8 %0, %1
      br label %done
    done:
      %r = phi i8 [ 0, %zero ], [ %q, %nonzero ]
      ret i8 %r
    }
"#;
        let reports = verify_snippet(src, Policy::jpl_strict());
        assert_eq!(reports.len(), 1);
        assert!(
            matches!(
                &reports[0].status,
                VerificationStatus::Verified {
                    receipt: TrustReceipt { tier: TrustTier::KernelCert, .. },
                    ..
                }
            ),
            "expected guarded acyclic CFG udiv to verify with LRAT, got {:?}",
            reports[0]
        );

        // Backward branch (cycle) MUST be rejected!
        let cyclic = r#"
module Test
  prim loop-u8: U8 -> U8
    llvm {
    head:
      br label %head
    }
"#;
        let engine = VerifierEngine::default_engine(Policy::jpl_strict());
        let sems = engine.semantics_refs();
        let bodies = extract_source_obligations(cyclic, &sems).expect("parse");
        assert!(
            bodies[0].skip_reason.as_deref().unwrap_or("").contains("cyclic"),
            "expected cyclic CFG rejection, got {:?}",
            bodies[0].skip_reason
        );
    }

    #[test]
    fn cross_target_equivalence_proves_agreeing_bodies_and_catches_mismatch() {
        let good = r#"
module Test
  prim fast-double: U32 -> U32
    llvm {
      %r = shl i32 %0, 1
      ret i32 %r
    } when arch x86_64
    llvm {
      %r = add i32 %0, %0
      ret i32 %r
    } when arch aarch64
    llvm {
      %r = mul i32 %0, 2
      ret i32 %r
    }
"#;
        let reports = verify_snippet(good, Policy::jpl_strict());
        let ct: Vec<_> = reports
            .iter()
            .filter(|r| r.name.contains("::cross-target("))
            .collect();
        assert_eq!(ct.len(), 3, "expected 3 pairwise cross-target obligations, got {ct:?}");
        for r in &ct {
            assert!(
                matches!(
                    &r.status,
                    VerificationStatus::Verified {
                        receipt: TrustReceipt { tier: TrustTier::KernelCert, .. },
                        ..
                    }
                ),
                "expected cross-target equivalence to verify, got {r:?}"
            );
        }

        let bad = good.replace("add i32 %0, %0", "add i32 %0, 1");
        let bad_reports = verify_snippet(&bad, Policy::jpl_strict());
        assert!(
            bad_reports
                .iter()
                .any(|r| r.name.contains("::cross-target(") && matches!(r.status, VerificationStatus::Disproved { .. })),
            "expected mismatching cross-target body to be disproved, got {bad_reports:?}"
        );
    }

    #[test]
    fn alethe_proof_checker_admits_valid_refutation_at_kernel_cert_and_rejects_bogus() {
        use crate::prim_verify::smt::{AletheCertificate, AletheProofChecker, ALETHE_FORMAT_ID};

        let mut g = sem::SemGraph::new();
        let a = g.param(0, "a", SemTy::Bv(8));
        let goal = g.bv_eq(a, a);
        let ob = Obligation::new(
            "alethe::refl",
            "llvm-sem@21.1",
            sem::ObligationKind::WellDefined,
            vec![SemParam { index: 0, name: "a".to_string(), ty: SemTy::Bv(8), signed: false }],
            g,
            goal,
        );

        let valid_proof = r#"
(assume h1 (not (= p0 p0)))
(step t1 (cl (= p0 p0)) :rule eq_reflexive)
(step t2 (cl) :rule resolution :premises (h1 t1))
"#;
        let cert = AletheCertificate {
            goal_hash: ob.goal_hash.clone(),
            semantics_id: ob.semantics_id.clone(),
            proof: valid_proof.to_string(),
        };
        let ev = Evidence {
            format: ALETHE_FORMAT_ID.to_string(),
            prover_id: "smt-cvc5-alethe".to_string(),
            payload: serde_json::to_string(&cert).unwrap(),
        };
        let checker = AletheProofChecker;
        let receipt = checker.check(&ob, &ev).expect("valid Alethe proof should pass");
        assert_eq!(receipt.tier, TrustTier::KernelCert);
        assert_eq!(receipt.checker_id, "cinch-alethe-checker@1");
        assert!(Policy::jpl_strict().admits(&receipt).is_ok());

        // Bogus resolution (no complementary pivot) MUST fail!
        let bad_proof = r#"
(assume h1 (= p0 p0))
(step t1 (cl (= p0 p0)) :rule eq_reflexive)
(step t2 (cl) :rule resolution :premises (h1 t1))
"#;
        let bad_ev = Evidence {
            format: ALETHE_FORMAT_ID.to_string(),
            prover_id: "malicious".to_string(),
            payload: serde_json::to_string(&AletheCertificate {
                goal_hash: ob.goal_hash.clone(),
                semantics_id: ob.semantics_id.clone(),
                proof: bad_proof.to_string(),
            })
            .unwrap(),
        };
        assert!(checker.check(&ob, &bad_ev).is_err());

        // Goal-hash mismatch MUST fail!
        let wrong_hash_ev = Evidence {
            format: ALETHE_FORMAT_ID.to_string(),
            prover_id: "malicious".to_string(),
            payload: serde_json::to_string(&AletheCertificate {
                goal_hash: "sha256:0000".to_string(),
                semantics_id: ob.semantics_id.clone(),
                proof: valid_proof.to_string(),
            })
            .unwrap(),
        };
        assert!(checker.check(&ob, &wrong_hash_ev).is_err());
    }
}
