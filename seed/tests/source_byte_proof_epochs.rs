//! Real source proof uses, not runtime assertion-only byte checks.
mod common;
#[path = "common/numeric_provider.rs"]
mod numeric_provider;

use common::source_frontend::check_sources;

const DECLARATIONS: &str = r#"
module Main where
  import Data.Bytes
  import Data.Machine

  data ByteClaim where
    ByteClaim :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim

  data ScalarClaim where
    ScalarClaim :: (saved :: I64) -> Eq saved 0 -> ScalarClaim

  data IdentityClaim where
    IdentityClaim :: (left :: Bytes) -> (right :: Bytes) -> Eq left right -> IdentityClaim

  proof relay :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> Eq (bytes-compare left right) 0
  proof relay left right h = h

  write-first :: Bytes -> Unit
  write-first buffer =
    if 0 < bytes-len buffer then bytes-set-u8 buffer 0 7 else ()

  keep-claim :: (Unit -> ByteClaim) -> (Unit -> ByteClaim)
  keep-claim callback = callback

  main :: Int
  main = 0
"#;

fn source(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n")
}

fn on_compiler_stack(run: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024)
        .spawn(run).unwrap().join().unwrap();
}

// An ordinary parsed-source checker component, not a Source frontend or SDK
// acceptance claim. Keep the same cases below stage-routed independently.
fn check_forward_native_component(source: &str, name: &str) -> Result<(), String> {
    let check = || -> cinch::Result<()> {
        let family = numeric_provider::family()?;
        let source = source.replacen("module Main where", r#"module Main where
  foreign import ccall "cinch.runtime.bytesLen" bytes-len :: Bytes -> Nat
  foreign import ccall "cinch.runtime.bytesNew" bytes-new :: (n :: Nat) -> refined (bytes-len out == n) Bytes
  foreign import ccall "cinch.runtime.bytesGet" bytes-get :: Bytes -> Nat -> Nat
  foreign import ccall "cinch.runtime.bytesSet" bytes-set :: Bytes -> Nat -> Nat -> Unit
"#, 1);
        let user = cinch::driver::parse_source(&source, name, &family.base, &family.exported_fixities)?;
        let mut context = cinch::driver::StagingCx::default();
        context.fixities = family.fixities;
        context.fixities.extend(user.fixities);
        cinch::check::check_program_multi(&family.modules, &user.modules,
            &std::collections::HashMap::new(), &context)?;
        Ok(())
    };
    check().map_err(|error| error.to_string())
}

#[test]
fn actual_unchanged_observers_and_historical_scalars_remain_valid() {
    on_compiler_stack(|| {
        let program = source(r#"
  unchanged :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim
  unchanged left right h =
    let readAgain = bytes-compare left right in
    ByteClaim left right (by simp [h])

  freshCaptured :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim
  freshCaptured left right h =
    let later = \unit -> ByteClaim left right (by simp [h]) in
    later ()

  historicalCaptured :: (saved :: I64) -> Eq saved 0 -> Bytes -> ScalarClaim
  historicalCaptured saved h buffer =
    let later = \unit -> ScalarClaim saved (by simp [h]) in
    let written = write-first buffer in
    later ()

  finishPrefix :: forall r. Unit ->{IO r} Int
  finishPrefix unit = 0

  proofPrefix :: forall r. (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> Unit ->{IO r} (Unit ->{IO r} Int)
  proofPrefix left right h unit =
    let claim = ByteClaim left right (by simp [h]) in
    finishPrefix

  knownPrefix :: forall r. (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> Unit ->{IO r} Int
  knownPrefix left right h unit = proofPrefix left right h unit (write-first left)

  beforeWrite :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> I64
  beforeWrite left right h =
    let claim = ByteClaim left right (by simp [h]) in
    let written = write-first left in
    0

  savedScalar :: Bytes -> Bytes -> Option ScalarClaim
  savedScalar left right =
    let saved = bytes-compare left right in
    case decide (saved == 0) of
      Yes h ->
        let alias = left in
        let written = write-first alias in
        Some (ScalarClaim saved (by simp [h]))
      No _ -> None

  identity :: (left :: Bytes) -> (right :: Bytes) -> Eq left right -> IdentityClaim
  identity left right h =
    let written = write-first left in
    IdentityClaim left right (by simp [h])

  freshObservation :: Bytes -> Bytes -> Option ByteClaim
  freshObservation left right =
    let written = write-first left in
    case decide (bytes-compare left right == 0) of
      Yes h -> Some (ByteClaim left right (by simp [h]))
      No _ -> None

  freshDelayed :: Bytes -> Bytes -> Option ByteClaim
  freshDelayed left right =
    let later = \unit ->
          case decide (bytes-compare left right == 0) of
            Yes h -> Some (ByteClaim left right (by simp [h]))
            No _ -> None
    in
    let written = write-first left in
    later ()
"#);
        check_sources(&program, "Main.cinch").unwrap_or_else(|error|
            panic!("unchanged/historical source consumer must check: {error}"));
    });
}

#[test]
fn actual_source_proofs_cannot_cross_byte_write_epochs() {
    on_compiler_stack(|| {
        let signature = "  stale :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim\n";
        let cases = [
            ("mutation", "  stale left right h =\n    let written = write-first left in\n    ByteClaim left right (by simp [h])\n"),
            ("possible-alias", "  stale left right h =\n    let alias = right in\n    let written = write-first alias in\n    ByteClaim left right (by simp [h])\n"),
            ("proof-let-before-write", "  stale left right h =\n    let copied = h in\n    let written = write-first left in\n    ByteClaim left right (by simp [copied])\n"),
            ("proof-let-after-write", "  stale left right h =\n    let written = write-first left in\n    let copied = h in\n    ByteClaim left right (by simp [copied])\n"),
            ("callee", "  stale left right h =\n    let written = write-first left in\n    ByteClaim left right (relay left right h)\n"),
            ("returned-proof", "  stale left right h =\n    let captured = ByteClaim left right h in\n    let written = write-first left in\n    case captured of\n      ByteClaim oldLeft oldRight oldProof -> ByteClaim oldLeft oldRight (by simp [oldProof])\n"),
            ("delayed-callee", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    let written = write-first left in\n    later ()\n"),
            ("monomorphic-delayed-callee", "  stale left right h =\n    let later :: Unit -> ByteClaim; later unit = ByteClaim left right (by simp [h]) in\n    let written = write-first left in\n    later ()\n"),
            ("delayed-callee-alias", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    let alias = later in\n    let written = write-first left in\n    alias ()\n"),
            ("conditional-delayed-callee", "  stale left right h =\n    let later = if True then (\\unit -> ByteClaim left right (by simp [h])) else (\\unit -> ByteClaim left right (by simp [h])) in\n    let written = write-first left in\n    later ()\n"),
            ("returned-delayed-callee", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    let returned = keep-claim later in\n    let written = write-first left in\n    returned ()\n"),
            ("argument-writes-captured-callee", "  stale left right h =\n    let later = \\unit -> ByteClaim left right (by simp [h]) in\n    later (write-first left)\n"),
        ];
        for (name, body) in cases {
            let program = source(&format!("{signature}{body}"));
            let error = check_sources(&program, "Main.cinch")
                .expect_err(&format!("{name}: stale source proof was accepted"));
            assert!(error.contains("stale evidence"), "{name}: wrong rejection: {error}");
        }
        let unknown = source(r#"
  staleUnknown :: (unknown :: Bytes -> Unit) -> (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim
  staleUnknown unknown left right h =
    let called = unknown left in
    ByteClaim left right (by simp [h])
"#);
        let error = check_sources(&unknown, "Main.cinch").expect_err("pure row is not a byte-content frame");
        assert!(error.contains("stale evidence"), "unknown pure call: {error}");
    });
}

#[test]
fn actual_checked_branch_observation_is_not_a_postwrite_axiom() {
    on_compiler_stack(|| {
        let program = source(r#"
  staleBranch :: Bytes -> Bytes -> Option ByteClaim
  staleBranch left right = case decide (bytes-compare left right == 0) of
    Yes h ->
      let written = write-first left in
      Some (ByteClaim left right (by simp [h]))
    No _ -> None
"#);
        let error = check_sources(&program, "Main.cinch").expect_err("a branch observation must retain its prewrite epoch");
        assert!(error.contains("stale evidence"), "branch observer: {error}");
    });
}

#[test]
fn actual_source_copy_proof_seals_and_body_mutation_is_rejected() {
    on_compiler_stack(|| {
        let body = r#"
  freshCopy :: Bytes -> Bytes
  freshCopy input =
    let size = bytes-len input in
    let out = bytes-new size in
    let copied = bytes-copy-range out input 0 0 size in
    out

  proof copyContents :: (input :: Bytes) -> Eq (bytes-compare (freshCopy input) input) 0
  proof copyContents input = by simp
"#;
        check_sources(&source(body), "Main.cinch")
            .unwrap_or_else(|error| panic!("actual source copy proof must seal: {error}"));
        let changed = body.replace("bytes-copy-range out input 0 0 size", "bytes-copy-range out input 0 0 0");
        assert_ne!(body, changed);
        let error = check_sources(&source(&changed), "Main.cinch")
            .expect_err("changing the actual checked copy body must break its attached source proof");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "body mutant must reach the actual attached proof kernel: {error}");
    });
}

#[test]
fn erased_source_proof_cannot_write_an_existing_runtime_buffer() {
    on_compiler_stack(|| {
        let program = source(r#"
  overwriteRead :: Bytes -> U8
  overwriteRead input =
    if bytes-len input > 0 then
      let written = bytes-set-u8 input 0 7 in
      bytes-get-u8 input 0
    else 7

  proof phantomWrite :: (input :: Bytes) -> Eq (overwriteRead input) 7
  proof phantomWrite input = by simp
"#);
        let error = check_sources(&program, "Main.cinch")
            .expect_err("erased writes to preexisting buffers cannot prove current runtime observations");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "phantom write must fail the actual attached proof kernel: {error}");
    });
}

#[test]
fn source_refined_content_return_keeps_its_capture_epoch() {
    on_compiler_stack(|| {
        let program = source(r#"
  staleRefinement :: (reference :: Bytes) -> (value :: refined (bytes-compare out reference == 0) Bytes) -> refined (bytes-compare out reference == 0) Bytes
  staleRefinement reference value =
    let alias = unrefine value in
    let written = write-first alias in
    value
"#);
        let error = check_sources(&program, "Main.cinch")
            .expect_err("a refined byte-content result is not a fresh postwrite axiom");
        assert!(error.contains("stale evidence"), "wrong refined return rejection: {error}");
    });
}

#[test]
fn recursive_source_proof_is_not_its_own_pending_axiom() {
    on_compiler_stack(|| {
        let program = source(r#"
  proof circular :: (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0
  proof circular left right =
    letrec forged :: Eq (bytes-compare left right) 0; forged = by simp [forged] in forged
"#);
        check_sources(&program, "Main.cinch").expect_err("a recursive pending proof is not evidence");
    });
}

fn forward_scalar_footprint_cases(check: fn(&str, &str) -> Result<(), String>) {
    on_compiler_stack(move || {
        let declarations = r#"
module Main where
  zLater :: Nat -> InRange 1 4 Nat
  aCaller :: Nat -> Nat
  aCaller saved =
    let bytes = bytes-new 1 in
    if bytes-len bytes == zLater saved then
      let written = bytes-set bytes 0 7 in
      sink bytes saved
    else 0

  sink :: using (bytes-len bytes == zLater saved) => (bytes :: Bytes) -> (saved :: Nat) -> Nat
  sink bytes saved = saved

  zLater saved = BODY

  main :: Int
  main = 0
"#;
        check(&declarations.replace("BODY", "if saved < 128 then 1 else 2"), "Main.cinch")
            .unwrap_or_else(|error| panic!("actual forward scalar body must discharge its footprint debt: {error}"));
        check(&declarations.replace("BODY", "if saved < 128 then 1 else zLater saved"), "Main.cinch")
            .unwrap_or_else(|error| panic!("an independently closed scalar SCC must discharge its footprint debt: {error}"));
        let transitive = declarations.replace("BODY", "other saved").replace("  main :: Int",
            "  other :: Nat -> InRange 1 4 Nat\n  other saved = let bytes = bytes-new 1 in if bytes-get bytes 0 == 0 then 1 else 2\n\n  main :: Int");
        let error = check(&transitive, "Main.cinch").expect_err("every actual transitive callee must close");
        assert!(error.contains("deferred byte footprint") && error.contains("did not discharge"),
            "transitive observer: {error}");
        for (case, body) in [
            ("write/read", "let bytes = bytes-new 1 in let written = bytes-set bytes 0 7 in if bytes-get bytes 0 == 0 then 1 else 2"),
            ("read", "let bytes = bytes-new 1 in if bytes-get bytes 0 == 0 then 1 else 2"),
            // Both actual retained branches count, even when the condition
            // is a proof-independent literal.
            ("all-branches", "if False then let bytes = bytes-new 1 in if bytes-get bytes 0 == 0 then 1 else 2 else 1"),
            ("dynamic", "let identity :: Nat -> Nat; identity value = value in if identity saved < 128 then 1 else 2"),
        ] {
            let error = check(&declarations.replace("BODY", body), "Main.cinch")
                .expect_err(&format!("{case}: a signature or shortened body is not a no-byte theorem"));
            assert!(error.contains("deferred byte footprint") && error.contains("did not discharge"),
                "{case}: expected the actual final structural gate, got: {error}");
        }
    });
}

fn forward_scalar_forgery_cases(check: fn(&str, &str) -> Result<(), String>) {
    on_compiler_stack(move || {
        let missing = r#"
module Main where
  missing :: Nat -> Nat
  proof claimed :: (n :: Nat) -> Eq (missing n) n
  claimed n = by simp
  main :: Int
  main = 0
"#;
        check(missing, "Main.cinch").expect_err("a missing body is not footprint evidence");
        let circular = r#"
module Main where
  later :: Nat -> Nat
  proof circular :: (n :: Nat) -> Eq (later n) n
  circular n = by simp [circular n]
  later n = let bytes = bytes-new 1 in bytes-get bytes 0
  main :: Int
  main = 0
"#;
        check(circular, "Main.cinch")
            .expect_err("a cyclic provisional lemma cannot erase its producer's byte reads");
        let raw = r#"
module Main where
  raw :: RawPtr Nat -> Nat
  raw address = copyOut address
  proof rawClaim :: (address :: RawPtr Nat) -> Eq (raw address) 0
  rawClaim address = by simp
  main :: Int
  main = 0
"#;
        let error = check(raw, "Main.cinch")
            .expect_err("a pure scalar signature cannot authorize a raw-memory observer");
        assert!(error.contains("RawPtr") || error.contains("deferred byte footprint")
            || error.contains("source byte proof did not pass"), "raw-memory rejection: {error}");
    });
}

#[test]
fn actual_forward_scalar_footprint_debts_close_before_source_authority() {
    forward_scalar_footprint_cases(check_sources);
}

#[test]
fn actual_forward_scalar_signatures_cannot_forge_missing_or_circular_producers() {
    forward_scalar_forgery_cases(check_sources);
}

#[test]
fn ordinary_native_forward_scalar_footprint_component() {
    forward_scalar_footprint_cases(check_forward_native_component);
}

#[test]
fn ordinary_native_forward_scalar_forgery_component() {
    forward_scalar_forgery_cases(check_forward_native_component);
}

#[test]
fn strict_erased_proof_rhs_cannot_commit_a_runtime_buffer_write() {
    on_compiler_stack(|| {
        let program = source(r#"
  strictGhostRhs :: using (bytes-len input > 0) => (input :: Bytes) -> U8
  strictGhostRhs input =
    let protected :: Eq (bytes-get-u8 input 0) 7
        protected = let written = bytes-set-u8 input 0 7 in by simp
    in bytes-get-u8 input 0

  proof strictGhostRhsResult :: using (bytes-len input > 0) => (input :: Bytes) -> Eq (strictGhostRhs input) 7
  strictGhostRhsResult input = by simp
"#);
        let error = check_sources(&program, "Main.cinch")
            .expect_err("the whole strict erased RHS must be guarded before its actual write");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "strict ghost RHS must reach the actual attached proof kernel: {error}");
    });
}

#[test]
fn generated_pattern_join_reaches_the_actual_proof_checkpoint() {
    fn contains_marker(core: &cinch::core::Core,
        origins: &std::collections::HashMap<cinch::core::LocalId, cinch::core::LocalId>,
        markers: &std::collections::HashSet<cinch::core::LocalId>) -> bool {
        use cinch::core::Core;
        match core {
            Core::Let(local, _, value, body) =>
                origins.get(local).is_some_and(|original| markers.contains(original))
                    || contains_marker(value, origins, markers) || contains_marker(body, origins, markers),
            Core::Join { body, rest, .. } =>
                contains_marker(body, origins, markers) || contains_marker(rest, origins, markers),
            Core::If(condition, yes, no) => contains_marker(condition, origins, markers)
                || contains_marker(&yes.body, origins, markers) || contains_marker(&no.body, origins, markers),
            Core::Case { scrut, alts } => contains_marker(scrut, origins, markers)
                || alts.iter().any(|alt| contains_marker(&alt.body, origins, markers)),
            Core::App(head, args) => contains_marker(head, origins, markers)
                || args.iter().any(|arg| contains_marker(arg, origins, markers)),
            Core::Jump { args, .. } => args.iter().any(|arg| contains_marker(arg, origins, markers)),
            _ => false,
        }
    }
    fn joined_marker(core: &cinch::core::Core,
        origins: &std::collections::HashMap<cinch::core::LocalId, cinch::core::LocalId>,
        markers: &std::collections::HashSet<cinch::core::LocalId>) -> bool {
        use cinch::core::Core;
        match core {
            Core::Join { body, rest, .. } => contains_marker(body, origins, markers)
                || joined_marker(body, origins, markers) || joined_marker(rest, origins, markers),
            Core::Let(_, _, value, body) =>
                joined_marker(value, origins, markers) || joined_marker(body, origins, markers),
            Core::If(condition, yes, no) => joined_marker(condition, origins, markers)
                || joined_marker(&yes.body, origins, markers) || joined_marker(&no.body, origins, markers),
            Core::Case { scrut, alts } => joined_marker(scrut, origins, markers)
                || alts.iter().any(|alt| joined_marker(&alt.body, origins, markers)),
            _ => false,
        }
    }
    on_compiler_stack(|| {
        let program = source(r#"
  joinedCopy :: Bytes -> Bytes
  joinedCopy input =
    let size = bytes-len input in
    let output = bytes-new size in
    let copied = bytes-copy-range output input 0 0 size in
    output

  proof joinedCopyContents :: Bool -> (input :: Bytes) -> Eq (bytes-compare (joinedCopy input) input) 0
  joinedCopyContents flag input | flag = by simp
  joinedCopyContents _ input = by simp
"#);
        let profile = cinch::core::TargetProfile::native();
        let checked = cinch::driver::check_sources_profile_with_source(&program, "Main.cinch", &profile)
            .unwrap_or_else(|error| panic!("the actual generated join proof must seal: {error}"));
        let owner = cinch::core::GlobalId("Main.joinedCopyContents".into());
        let markers = checked.proof_sites().iter().filter(|site| site.owner == owner)
            .map(|site| site.original_marker).collect::<std::collections::HashSet<_>>();
        assert!(!markers.is_empty(), "the source proof must use its actual native checkpoint");
        let context = checked.context();
        assert!(joined_marker(&context.definition(&owner).unwrap().body,
            context.local_origins(&owner).unwrap(), &markers),
            "an actual generated Join target must contain the retained source checkpoint");

        let stale = source(r#"
  staleJoined :: Bool -> (left :: Bytes) -> (right :: Bytes) -> Eq (bytes-compare left right) 0 -> ByteClaim
  staleJoined flag left right h | flag = ByteClaim left right (by simp [h])
  staleJoined _ left right h =
    let written = bytes-set-u8 left 0 7 in
    ByteClaim left right (by simp [h])
"#);
        let error = match cinch::driver::check_sources_profile_with_source(&stale, "Main.cinch", &profile) {
            Ok(_) => panic!("a shared pattern continuation must not refresh its incoming proof epoch"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("stale evidence"), "wrong generated-join stale rejection: {error}");
    });
}

const HKDF_SOURCE_PROOFS: &str = r#"
  proof tls-hkdf-label-out-from-encoded ::
    using (bytes-len label1 <= 255, bytes-len context1 <= 255,
           bytes-len label2 <= 255, bytes-len context2 <= 255) =>
    (out1 :: U16) -> (label1 :: Bytes) -> (context1 :: Bytes) ->
    (out2 :: U16) -> (label2 :: Bytes) -> (context2 :: Bytes) ->
    (h :: Eq (bytes-compare (tls-hkdf-label-encode out1 label1 context1)
                           (tls-hkdf-label-encode out2 label2 context2)) 0) ->
    Eq out1 out2
  tls-hkdf-label-out-from-encoded out1 label1 context1 out2 label2 context2 h = by simp

  proof tls-hkdf-label-content-from-encoded ::
    using (bytes-len label1 <= 255, bytes-len context1 <= 255,
           bytes-len label2 <= 255, bytes-len context2 <= 255) =>
    (out1 :: U16) -> (label1 :: Bytes) -> (context1 :: Bytes) ->
    (out2 :: U16) -> (label2 :: Bytes) -> (context2 :: Bytes) ->
    (h :: Eq (bytes-compare (tls-hkdf-label-encode out1 label1 context1)
                           (tls-hkdf-label-encode out2 label2 context2)) 0) ->
    Eq (bytes-compare label1 label2) 0
  tls-hkdf-label-content-from-encoded out1 label1 context1 out2 label2 context2 h = by simp

  proof tls-hkdf-label-context-from-encoded ::
    using (bytes-len label1 <= 255, bytes-len context1 <= 255,
           bytes-len label2 <= 255, bytes-len context2 <= 255) =>
    (out1 :: U16) -> (label1 :: Bytes) -> (context1 :: Bytes) ->
    (out2 :: U16) -> (label2 :: Bytes) -> (context2 :: Bytes) ->
    (h :: Eq (bytes-compare (tls-hkdf-label-encode out1 label1 context1)
                           (tls-hkdf-label-encode out2 label2 context2)) 0) ->
    Eq (bytes-compare context1 context2) 0
  tls-hkdf-label-context-from-encoded out1 label1 context1 out2 label2 context2 h = by simp
"#;

#[test]
fn actual_whole_tls_source_hkdf_content_proofs_seal() {
    on_compiler_stack(|| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("prelude/Crypto/Tls.cinch");
        let original = include_str!("../prelude/Crypto/Tls.cinch");
        let whole_source = format!("{original}\n{HKDF_SOURCE_PROOFS}");
        let edits = std::collections::BTreeMap::from([(path.display().to_string(), whole_source)]);
        common::source_frontend::check_project_sources_profile(
            &path, &edits, &cinch::core::TargetProfile::native())
            .unwrap_or_else(|error| panic!("whole actual Crypto.Tls source by-simp proofs must seal: {error}"));
    });
}

#[test]
fn actual_whole_tls_source_hkdf_body_mutant_is_disproved() {
    on_compiler_stack(|| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("prelude/Crypto/Tls.cinch");
        let original = include_str!("../prelude/Crypto/Tls.cinch");
        let changed = original.replacen(
            "let b0 = wrapping-u32-to-u8 (wrapping-shr-u32 hdr 24)",
            "let b0 = wrapping-u32-to-u8 (wrapping-shr-u32 hdr 16)", 1);
        assert_ne!(original, changed, "the actual encoder mutation must change its body");
        let whole_source = format!("{changed}\n{HKDF_SOURCE_PROOFS}");
        let edits = std::collections::BTreeMap::from([(path.display().to_string(), whole_source)]);
        let error = common::source_frontend::check_project_sources_profile(
            &path, &edits, &cinch::core::TargetProfile::native())
            .expect_err("losing the actual encoder's high output byte must break source injectivity");
        assert!(error.contains("source byte proof did not pass") && error.contains("Disproved"),
            "the whole source mutant must reach the actual attached proof kernel: {error}");
    });
}
