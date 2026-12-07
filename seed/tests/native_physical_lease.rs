mod common;

use std::path::{Path, PathBuf};
use std::io::Read;
use std::process::Command;
use sha2::{Digest, Sha256};

use cinch::core::{ArtifactProfile, Core, GlobalId, PrimOp, ConcOp, TargetProfile};
use cinch::driver::{CountedProgramView, DriverOptions, Mode, ProductionProofAttachment};
use cinch::prim_verify::translate_val::{
    build_core_physical_assertion_obligation_with_production, CoreActivationContract, CorePhysicalProtocolRequest,
};
use cinch::prim_verify::{Policy, VerificationStatus, VerifierEngine};
use cinch::repr::Class;
use cinch::runtime_abi::{CountedPrimitiveOccurrence, RuntimeAbi, SelectedRuntimeArtifact};

const SERVER_COMMIT: &str = "17f5a544b29ef38d63438065fff554cbca78dc70";
const SERVER_ARCHIVE_SHA256: &str = "cf058117a1a251a8d12b314f0aee83654af1d7a7ad1ad05a0553bb483c06f133";

fn compiler_stack(body: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024)
        .spawn(body).unwrap().join().unwrap();
}

#[derive(Clone, Copy, Debug)]
enum Expected { Verified, Disproved }

struct ProductionProbe {
    checks: Vec<(&'static str, Expected, bool)>,
    artifact: Option<SelectedRuntimeArtifact>,
    observed: bool,
    task_controls: bool,
}

fn find_retained_node<'a>(expression: &'a Core, predicate: &impl Fn(&Core) -> bool) -> Option<&'a Core> {
    if predicate(expression) {
        return Some(expression);
    }
    let find = |child| find_retained_node(child, predicate);
    match expression {
        Core::App(head, arguments) => find(head).or_else(|| arguments.iter().find_map(find)),
        Core::Let(_, _, value, body) | Core::Join { body: value, rest: body, .. } =>
            find(value).or_else(|| find(body)),
        Core::If(test, yes, no) => find(test).or_else(|| find(&yes.body)).or_else(|| find(&no.body)),
        Core::Case { scrut, alts } => find(scrut).or_else(|| alts.iter().find_map(|alt| find(&alt.body))),
        Core::Lam { env, .. } | Core::InstDict(_, env, _) | Core::Reuse { args: env, .. } => {
            env.iter().find_map(find)
        }
        Core::Jump { args: env, .. } => env.iter().find_map(find),
        Core::DeclsQuote { holes, .. } => holes.iter().find_map(find),
        Core::DictProj(child, ..) | Core::Proj(child, _) | Core::Demand(child, _)
        | Core::LazyInit(_, child) | Core::BoxInit(_, child, _) | Core::BoxGet(child, _)
        | Core::BoxClear(child, _) | Core::RefSet(_, child, _) | Core::Dup(_, _, child)
        | Core::Drop(_, _, child) => find(child),
        Core::Release(rel) => find(&rel.body),
        Core::Quote { holes, body, .. } => holes.iter().find_map(find)
            .or_else(|| body.as_deref().and_then(find)),
        _ => None,
    }
}

fn find_concurrent_call(expression: &Core, operation: ConcOp) -> Option<&Core> {
    find_retained_node(expression, &|expression| matches!(expression, Core::App(head, _) if
        matches!(&**head, Core::Prim(PrimOp::Conc(actual)) if *actual == operation)))
}

impl ProductionProofAttachment for ProductionProbe {
    fn runtime_artifact(&mut self, source: &cinch::source_carriers::CheckedCoreAssertionContext<'_>)
        -> cinch::Result<Option<SelectedRuntimeArtifact>> {
        let artifact = match &self.artifact {
            Some(artifact) => artifact.clone(),
            None => cinch::driver::build_native_runtime_artifact(source)
                .map_err(cinch::Error::plain)?,
        };
        self.artifact = Some(artifact.clone());
        Ok(Some(artifact))
    }

    fn after_count(&mut self, view: CountedProgramView<'_>) -> cinch::Result<()> {
        self.observed = true;
        let artifact = view.source_header().runtime_artifact().expect("actual selected runtime");
        eprintln!("actual post-count profile {:?}; runtime archive {:x?}",
            view.profile(), artifact.archive_digest());
        if self.task_controls {
            let actual = view.program().fns.iter().find_map(|caller|
                find_concurrent_call(&caller.body, ConcOp::Spawn).map(|site|
                    CountedPrimitiveOccurrence::from_call(&view, caller, site).unwrap()))
                .expect("actual counted spawn occurrence");
            let abi = RuntimeAbi::from_counted_program(&view).unwrap();
            assert_eq!(abi.concurrent_occurrence(&actual).unwrap(), Some(ConcOp::Spawn));
            assert_eq!(actual.parameter_class(1), Some(Class::Obj));
            assert!(actual.consumes_parameter(1));
            let ordinary = view.program().fns.iter().find(|definition|
                definition.prim.is_none() && definition.ctor.is_none()).expect("actual normal body");
            assert!(abi.concurrent_operation(ordinary).unwrap().is_none());
            // These are rejected identity/arity controls, never evaluated
            // callback bodies or a source of positive emission authority.
            let mut copied_site = actual.site().clone();
            assert!(CountedPrimitiveOccurrence::from_call(&view, actual.caller(), &copied_site).is_err());
            if let Core::App(_, arguments) = &mut copied_site { arguments.pop(); }
            assert!(CountedPrimitiveOccurrence::from_call(&view, actual.caller(), &copied_site).is_err());
            let mut wrong_profile = view.profile().clone();
            wrong_profile.rc_debug = !wrong_profile.rc_debug;
            assert!(RuntimeAbi::from_selected_runtime(&wrong_profile, artifact).is_err());
            let mut cooperative = view.profile().clone();
            cooperative.artifact = ArtifactProfile::CoreWasm;
            if let Ok(abi) = RuntimeAbi::from_selected_runtime(&cooperative, artifact) {
                assert!(abi.concurrent_occurrence(&actual).is_err());
            }
            let (literal_caller, literal_site) = view.program().fns.iter().find_map(|caller| {
                let original = view.original_unit(&caller.id).ok()?;
                if !original.0.starts_with("Main.")
                    || view.source_header().checked_closure_type(original).is_err() {
                    return None;
                }
                find_retained_node(&caller.body, &|node|
                    matches!(node, Core::ConstBig { nat: true, digits } if digits == "2"))
                    .map(|site| (caller, site))
            }).expect("actual retained source callback must contain its checked Nat literal 2");
            assert_eq!(view.native_literal_immediate(literal_caller, literal_site).unwrap(), Some(5));
            let copied_literal = literal_site.clone();
            assert!(view.native_literal_immediate(literal_caller, &copied_literal).is_err());
            let detached_literal = Core::ConstBig { nat: true, digits: "3".into() };
            assert!(view.native_literal_immediate(literal_caller, &detached_literal).is_err());
            let copied_caller: cinch::core::FnDef = literal_caller.clone();
            assert!(view.native_literal_immediate(&copied_caller, literal_site).is_err());
            eprintln!("actual native literal producer controls passed: {} literal 2 => word 5; copied/detached/caller/profile controls rejected",
                literal_caller.id);
        }
        for (original, expected, protocol) in &self.checks {
            let identity = GlobalId((*original).into());
            let mut copies = Vec::new();
            for origin in view.origins().entries().iter().filter(|origin| origin.original() == &identity) {
                copies.push(view.definition(origin.residual()).expect("actual retained assertion definition"));
            }
            assert!(!copies.is_empty(), "actual collector omitted checked assertion {original}");
            for actual in copies {
                let request = protocol.then(|| CorePhysicalProtocolRequest {
                    owner_constructor: GlobalId("Net.Http.Server.ServerHandle".into()),
                });
                let obligation = build_core_physical_assertion_obligation_with_production(
                    &view, &actual.id, request.as_ref(), CoreActivationContract::ExplicitNormalSourceCalls)
                    .unwrap_or_else(|error| panic!("{original} / {}: unsupported is not acceptance or a countermodel: {error}", actual.id.0));
                let cinch::prim_verify::sem::ObligationKind::Refinement { description } = &obligation.kind else {
                    panic!("actual production assertion must retain its conditional report");
                };
                assert!(description.contains("activation_contract=explicit_normal_source_calls"), "{description}");
                assert!(description.contains("all original Source arguments retained"), "{description}");
                eprintln!("actual conditional obligation {original} / {}: {}; {description}",
                    actual.id.0, obligation.semantics_id);
                let report = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation);
                assert!(report.kind.contains("activation_contract=explicit_normal_source_calls"), "{}", report.kind);
                assert_eq!(report.goal_hash, obligation.goal_hash);
                if let VerificationStatus::Verified { receipt, .. } = &report.status {
                    assert_eq!(receipt.semantics_id, obligation.semantics_id);
                    assert_eq!(receipt.goal_hash, obligation.goal_hash);
                }
                eprintln!("actual conditional verdict {original} / {}: {:?}", actual.id.0, report.status);
                let status = report.status;
                let correct = match expected {
                    Expected::Verified => matches!(status, VerificationStatus::Verified { .. }),
                    Expected::Disproved => matches!(status, VerificationStatus::Disproved { .. }),
                };
                assert!(correct, "{original} / {}: {status:?}", actual.id.0);
            }
        }
        // Stop AFTER the real production count, not a second checker or a
        // fabricated Program. This sentinel is not interpreted as proof success.
        Err(cinch::Error::plain("native physical observer completed"))
    }
}

fn production_project(root: &Path, checks: Vec<(&'static str, Expected, bool)>,
    artifact: Option<SelectedRuntimeArtifact>, task_controls: bool) -> SelectedRuntimeArtifact {
    // The selected frontend checks the complete canonical input first. The
    // observer below is a separate native post-count component gate; it is
    // not a Source-stage proof callback or a claim of Stage3 parity.
    common::source_frontend::check_project_sources_profile(root,
        &Default::default(), &TargetProfile::native())
        .unwrap_or_else(|error| panic!("selected Source frontend rejected actual input: {error}"));
    let mut modules: Vec<_> = checks.iter().map(|(name, _, _)|
        name.rsplit_once('.').expect("assertion has an actual module").0.to_owned()).collect();
    modules.sort_unstable();
    modules.dedup();
    // Ordinary object roots retain the named declarations, exactly as the
    // production assertion consumer does; a closed executable without main
    // would legitimately discard every assertion before the callback.
    let options = DriverOptions { core_only: true, opt_level: Some(0),
        emit_modules: modules, ..DriverOptions::default() };
    let mut observer = ProductionProbe { checks, artifact, observed: false, task_controls };
    let result = common::drive_native_proof_component(Mode::EmitObject,
        cinch::check::StageMode::Refresh, root.parent().unwrap(),
        root.file_name().unwrap().to_str().unwrap(), None, &TargetProfile::native(),
        &options, &mut observer);
    assert!(observer.observed, "canonical source/pipeline failed BEFORE actual post-count observation: {result:?}");
    observer.artifact.expect("actual runtime artifact producer must have run")
}

fn production_source(source: &str, checks: Vec<(&'static str, Expected, bool)>,
    artifact: Option<SelectedRuntimeArtifact>, task_controls: bool) -> SelectedRuntimeArtifact {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("Main.cinch");
    std::fs::write(&root, source).unwrap();
    production_project(&root, checks, artifact, task_controls)
}

#[test]
fn actual_allocator_liveness_and_historical_scalar() {
    compiler_stack(|| {
        let source = concat!(
            "module Main where\n  import Data.Bool\n  import Data.Machine\n  import Engine.Types\n  import Prim.Atomic\n",
            "  roundtrip :: U8 ->{IO, MVar} U32\n  roundtrip value =\n",
            "    let base = engine-dma-alloc 4096 4096 in\n",
            "    if eq-u64 base 0 then 1 else\n",
            "      let address = wrapping-u64-to-i64 base in\n",
            "      let written = raw-store-u8 address value in\n",
            "      let saved = raw-load-u8 address in\n",
            "      let freed = engine-dma-free base 4096 in\n",
            "      if eq-u8 saved value then 1 else 0\n",
            "  stale :: U8 ->{IO, MVar} U32\n  stale value =\n",
            "    let base = engine-dma-alloc 4096 4096 in\n",
            "    if eq-u64 base 0 then 1 else\n",
            "      let address = wrapping-u64-to-i64 base in\n",
            "      let freed = engine-dma-free base 4096 in\n",
            "      let written = raw-store-u8 address value in\n      1\n",
            "  forged :: I64 ->{MVar} U32\n  forged address =\n",
            "    let written = raw-store-u8 address 7 in\n    1\n",
            "  pointerProbe :: Bool -> U8 ->{IO, MVar} U32\n  pointerProbe corrupt value =\n",
            "    let destination = engine-dma-alloc 4096 4096 in\n",
            "    if eq-u64 destination 0 then 1 else\n",
            "      let slot = engine-dma-alloc 4096 4096 in\n",
            "      if eq-u64 slot 0 then let freed = engine-dma-free destination 4096 in 1 else\n",
            "        let slot-address = wrapping-u64-to-i64 slot in\n",
            "        let stored = raw-store-u64 slot-address destination in\n",
            "        let changed = if corrupt then raw-store-u8 slot-address 255 else () in\n",
            "        let loaded = raw-load-u64 slot-address in\n",
            "        let written = raw-store-u8 (wrapping-u64-to-i64 loaded) value in\n",
            "        let freed-slot = engine-dma-free slot 4096 in\n",
            "        let freed-target = engine-dma-free destination 4096 in 1\n",
            "  pointerSafe :: U8 ->{IO, MVar} U32\n  pointerSafe value = pointerProbe False value\n",
            "  pointerTamper :: U8 ->{IO, MVar} U32\n  pointerTamper value = pointerProbe True value\n",
        );
        production_source(source, vec![
            ("Main.roundtrip", Expected::Verified, false),
            ("Main.stale", Expected::Disproved, false),
            ("Main.forged", Expected::Disproved, false),
            ("Main.pointerSafe", Expected::Verified, false),
            ("Main.pointerTamper", Expected::Disproved, false),
        ], None, false);
    });
}

/// Resolve the exact immutable original package through the ordinary loader.
/// The archive digest identifies reproduction input; it grants no permission
/// and cannot stand in for the selected runtime's opaque artifact admission.
fn frozen_server_package() -> (tempfile::TempDir, PathBuf) {
    let archive = std::env::var_os("DASL_HTTP_LIFETIME_ARCHIVE").map(PathBuf::from)
        .unwrap_or_else(|| panic!("set DASL_HTTP_LIFETIME_ARCHIVE to the original {SERVER_COMMIT} prelude archive ({SERVER_ARCHIVE_SHA256})"));
    let mut input = std::fs::File::open(&archive).unwrap();
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let length = input.read(&mut buffer).unwrap();
        if length == 0 { break; }
        hash.update(&buffer[..length]);
    }
    assert_eq!(format!("{:x}", hash.finalize()), SERVER_ARCHIVE_SHA256,
        "the actual original Server reproduction package changed");
    let directory = tempfile::tempdir().unwrap();
    let extracted = Command::new("tar").arg("-xf").arg(&archive)
        .arg("-C").arg(directory.path()).status().unwrap();
    assert!(extracted.success());
    let package = directory.path().join("seed/prelude");
    assert!(package.join(".cinchpkg").is_file());
    (directory, package)
}

fn write_frozen_root(package: &Path) -> PathBuf {
    let root = package.join("NativePhysicalLease.cinch");
    let source = concat!(
        "module NativePhysicalLease where\n  import Data.Bool\n  import Data.Machine\n  import Data.Result\n",
        "  import Engine.Types\n  import Prim.Atomic\n",
        "  import Net.Http.Router\n  import Net.Http.Server\n  import Net.Http.Types\n",
        "  retiredAlias :: Unit ->{IO, MVar} U32\n  retiredAlias _ =\n",
        "    case router-freeze (router-builder-new ()) of\n",
        "      Err _ -> 1\n      Ok router ->\n",
        "        let result = (case http-server-new-embedded (http-server-config-default ()) router of\n",
        "          Err _ -> 1\n          Ok owner ->\n",
        "            let alias = owner in\n",
        "            let live-port = http-server-port alias in\n",
        "            let closed = http-server-destroy owner in\n",
        "            let work = http-server-worker-tick alias 0 0 in\n",
        "            let port = http-server-port alias in\n",
        "            let again = http-server-destroy alias in\n",
        "            if eq-u32 work 0 then if eq-u16 port 0 then 1 else 0 else 0) in\n",
        "        let released = router-destroy router in\n        result\n",
        "  dateHeader :: Unit ->{IO, MVar} U32\n  dateHeader _ =\n",
        "    let output = engine-dma-alloc 4096 4096 in\n",
        "    if eq-u64 output 0 then 1 else\n",
        "      case router-freeze (router-builder-new ()) of\n",
        "        Err _ -> let freed = engine-dma-free output 4096 in 1\n",
        "        Ok router ->\n",
        "          let result = (case http-server-new-embedded (http-server-config-default ()) router of\n",
        "            Err _ -> 1\n            Ok owner ->\n",
        "              let count = http-server-write-date-header-dma owner (wrapping-u64-to-i64 output) 0 64 in\n",
        "              let closed = http-server-destroy owner in 1) in\n",
        "          let released = router-destroy router in\n",
        "          let freed = engine-dma-free output 4096 in result\n",
        "  nullOutput :: Unit ->{IO, MVar} U32\n  nullOutput _ =\n",
        "    case router-freeze (router-builder-new ()) of\n",
        "      Err _ -> 1\n      Ok router ->\n",
        "        let result = (case http-server-new-embedded (http-server-config-default ()) router of\n",
        "          Err _ -> 1\n          Ok owner ->\n",
        "            let count = http-server-serialize-h1-dma owner 0 0 4096 (tier1-response-empty ()) True in\n",
        "            let closed = http-server-destroy owner in 1) in\n",
        "        let released = router-destroy router in result\n",
    );
    std::fs::write(&root, source).unwrap();
    root
}

fn write_frozen(package: &Path, mut server: String) -> PathBuf {
    let root = write_frozen_root(package);
    server.push_str(concat!(
        "\n  native-physical-count-claim :: U64 ->{MVar} U32\n",
        "  native-physical-count-claim before =\n",
        "    let life = atomic-u64-new before in\n",
        "    let acquired = server-lease-acquire life in\n",
        "    let after = atomic-u64-load life Acquire in\n",
        "    if ne-u64 (bit-and-u64 before 0x8000000000000000) 0 || eq-u64 before 0x7fffffffffffffff then\n",
        "      if acquired then 0 else if eq-u64 after before then 1 else 0\n",
        "    else if acquired then if eq-u64 after (wrapping-add-u64 before 1) then 1 else 0 else 0\n",
    ));
    std::fs::write(package.join("Net/Http/Server.cinch"), server).unwrap();
    root
}

fn run_frozen(package: &Path, server: String,
    checks: Vec<(&'static str, Expected, bool)>,
    artifact: Option<SelectedRuntimeArtifact>) -> SelectedRuntimeArtifact {
    let root = write_frozen(package, server);
    production_project(&root, checks, artifact, false)
}

#[test]
fn actual_server_lifetime_source_and_release_mutant() {
    compiler_stack(|| {
        let (_directory, package) = frozen_server_package();
        let server = std::fs::read_to_string(package.join("Net/Http/Server.cinch")).unwrap();
        let artifact = run_frozen(&package, server.clone(), vec![
            ("NativePhysicalLease.retiredAlias", Expected::Verified, true),
            ("Net.Http.Server.native-physical-count-claim", Expected::Verified, false),
            ("NativePhysicalLease.dateHeader", Expected::Verified, true),
            ("NativePhysicalLease.nullOutput", Expected::Disproved, false),
        ], None);

        let before = "let result = server-live-port live in\n      let _release = server-lease-release life live in\n      result";
        let after = "let result = server-live-port live in\n      result";
        let mutant = server.replacen(before, after, 1);
        assert_ne!(server, mutant, "release control must alter the actual public wrapper body");
        run_frozen(&package, mutant, vec![
            ("NativePhysicalLease.retiredAlias", Expected::Disproved, true),
        ], Some(artifact.clone()));
        for (old, new, claim) in [
            ("|| eq-u64 before server-active-mask", "", "Net.Http.Server.native-physical-count-claim"),
            ("ne-u64 (bit-and-u64 before server-retired-bit) 0 || ", "", "Net.Http.Server.native-physical-count-claim"),
            ("AcqRel Acquire then True", "Relaxed Relaxed then True", "NativePhysicalLease.retiredAlias"),
            ("if eq-u64 before 0 then server-live-destroy live else ()",
             "if eq-u64 before 1 then server-live-destroy live else ()", "NativePhysicalLease.retiredAlias"),
            ("(wrapping-add-u64 before 1) AcqRel Acquire", "(wrapping-add-u64 before 2) AcqRel Acquire",
             "NativePhysicalLease.retiredAlias"),
            ("atomic-u64-fetch-sub life 1 AcqRel", "atomic-u64-fetch-sub life 2 AcqRel",
             "NativePhysicalLease.retiredAlias"),
            ("if eq-u64 before (bit-or-u64 server-retired-bit 1) then server-live-destroy live else ()",
             "if eq-u64 before (bit-or-u64 server-retired-bit 2) then server-live-destroy live else ()",
             "NativePhysicalLease.retiredAlias"),
            ("let result = h1-write-date-header-dma tx-base pos cap live.srv-clock in",
             "let escaped = raw-store-u64 tx-base live.srv-clock.ccc-base in\n      let result = h1-write-date-header-dma tx-base pos cap live.srv-clock in",
             "NativePhysicalLease.dateHeader"),
        ] {
            let mutant = server.replacen(old, new, 1);
            assert_ne!(server, mutant, "control must alter the actual checked implementation: {old}");
            run_frozen(&package, mutant, vec![(claim, Expected::Disproved,
                claim != "Net.Http.Server.native-physical-count-claim")], Some(artifact.clone()));
        }
    });
}

#[test]
fn actual_native_task_producers_and_cleanup_acknowledgements() {
    compiler_stack(|| {
        let source = r#"
module Main where
  work :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, Diverge} Result LoadError U32
  work _ = withScope $ \scope -> do
    task <- spawn scope (\() -> Ok 7)
    joinAllOrCancel scope task
  concurrent :: Unit ->{Async r, Cancel r, Diverge} U32
  concurrent _ = with (io = newIO ()) in case work () of
    Err _ -> 0
    Ok value -> case value of
      7 -> 1
      _ -> 0
  workChoice :: forall r. using (io :: Io r) => Bool ->{Async r, Cancel r, Diverge} Result LoadError U32
  workChoice first = withScope $ \scope -> do
    task <- spawn scope (if first then (\() -> Ok 7) else (\() -> Ok 9))
    joinAllOrCancel scope task
  conditionalCallback :: Bool ->{Async r, Cancel r, Diverge} U32
  conditionalCallback first = with (io = newIO ()) in case workChoice first of
    Err _ -> 0
    Ok value -> if first then (case value of
      7 -> 1
      _ -> 0) else (case value of
      9 -> 1
      _ -> 0)
  data Envelope where
    EmptyEnvelope :: Envelope
    Envelope :: U32 -> Envelope -> Envelope
  workPair :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, Diverge} Result LoadError (Envelope, U32)
  workPair _ = withScope $ \scope -> do
    first <- spawn scope (\() -> Ok (Envelope 7 EmptyEnvelope))
    second <- spawn scope (\() -> Ok (11 :: U32))
    joinAllOrCancel scope first second
  pairConsumer :: Unit ->{Async r, Cancel r, Diverge} U32
  pairConsumer _ = with (io = newIO ()) in case workPair () of
    Err _ -> 0
    Ok pair -> case pair of
      (envelope, number) -> case envelope of
        EmptyEnvelope -> 0
        Envelope value rest -> case rest of
          Envelope _ _ -> 0
          EmptyEnvelope -> case value of
            7 -> case number of
              11 -> 1
              _ -> 0
            _ -> 0
  cancelWork :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, Diverge, IO r} Result LoadError (U32, U32)
  cancelWork _ = withScope $ \scope -> do
    first <- spawn scope (\() -> Err (LoadError 2))
    task <- spawn scope (\() -> case ioSleep 0 of
      _ -> if pollCancel () then Ok (0 :: U32) else Ok (1 :: U32))
    joinAllOrCancel scope first task
  cancellation :: Unit ->{Async r, Cancel r, Diverge, IO r} U32
  cancellation _ = with (io = newIO ()) in case cancelWork () of
    Err error -> case error of
      LoadError code -> if code == 2 then 1 else 0
    Ok _ -> 0
"#;
        let artifact = production_source(source, vec![
            ("Main.concurrent", Expected::Verified, false),
            ("Main.conditionalCallback", Expected::Verified, false),
            ("Main.pairConsumer", Expected::Verified, false),
            ("Main.cancellation", Expected::Verified, false),
        ], None, true);
        let changed_callback = source.replacen("spawn scope (\\() -> Ok 7)",
            "spawn scope (\\() -> Ok 8)", 1);
        assert_ne!(source, changed_callback, "change the actual callback body");
        production_source(&changed_callback, vec![
            ("Main.concurrent", Expected::Disproved, false),
        ], Some(artifact.clone()), false);
        let changed_aggregate = source.replacen("Envelope 7 EmptyEnvelope",
            "Envelope 8 EmptyEnvelope", 1);
        assert_ne!(source, changed_aggregate, "change the actual counted callback payload");
        production_source(&changed_aggregate, vec![
            ("Main.pairConsumer", Expected::Disproved, false),
        ], Some(artifact.clone()), false);
        let changed_error = source.replacen("Err (LoadError 2)", "Err (LoadError 3)", 1);
        assert_ne!(source, changed_error, "change the actual first-failure callback result");
        production_source(&changed_error, vec![
            ("Main.cancellation", Expected::Disproved, false),
        ], Some(artifact), false);
    });
}

#[test]
#[cfg(unix)]
fn actual_original_null_output_ordinary_native_counterexample() {
    use std::os::unix::process::ExitStatusExt;
    compiler_stack(|| {
        let (_directory, package) = frozen_server_package();
        let root = write_frozen_root(&package);
        let mut source = std::fs::read_to_string(&root).unwrap();
        source.push_str("\n  main :: Unit ->{IO, MVar} Int\n  main _ = if eq-u32 (nullOutput ()) 1 then 0 else 1\n");
        // Change only the public caller's destination: the complete original
        // package and every Server method remain byte-identical. A valid
        // destination must return normally before a null signal is evidence.
        let caller = source.find("  nullOutput ::").unwrap();
        let mut control = source[..caller].to_owned();
        control.push_str(&source[caller..]
            .replacen("  nullOutput _ =\n", "  nullOutput _ =\n    let output = engine-dma-alloc 4096 4096 in\n", 1)
            .replacen("http-server-serialize-h1-dma owner 0 0 4096",
                "http-server-serialize-h1-dma owner (wrapping-u64-to-i64 output) 0 4096", 1)
            .replacen("let released = router-destroy router in result",
                "let released = router-destroy router in\n        let freed = engine-dma-free output 4096 in result", 1));
        assert_ne!(source, control, "change the actual public caller buffer, not the method");
        std::fs::write(&root, control).unwrap();
        let valid_executable = package.join("valid-output-native");
        let valid_built = common::build_executable_with_profile(&package,
            root.file_name().unwrap().to_str().unwrap(), &valid_executable,
            &TargetProfile::native()).unwrap();
        assert_eq!(valid_built, 0, "actual valid-output caller must pass the canonical build");
        let valid = Command::new(&valid_executable).output().unwrap();
        assert!(valid.status.success(), "valid caller failed: {:?}, stderr {}",
            valid.status, String::from_utf8_lossy(&valid.stderr));
        std::fs::write(&root, source).unwrap();
        let executable = package.join("null-output-native");
        // The ordinary canonical producer, no proof context, model, bypass,
        // modified original method, or untrusted runtime-record admission.
        let built = common::build_executable_with_profile(&package,
            root.file_name().unwrap().to_str().unwrap(), &executable,
            &TargetProfile::native()).unwrap();
        assert_eq!(built, 0, "actual original source must pass the canonical build first");
        let output = Command::new(&executable).output().unwrap();
        assert!(matches!(output.status.signal(), Some(10 | 11)),
            "expected the actual caller-buffer null access, not an arbitrary failure: status {:?}, stderr {}",
            output.status, String::from_utf8_lossy(&output.stderr));
    });
}

#[test]
fn actual_conditional_task_capture_admission() {
    compiler_stack(|| {
        for choice in [
            "if flag then (\\() -> Ok 7) else (\\() -> Ok (bytes-len bytes))",
            "case flag of True -> (\\() -> Ok 7); False -> (\\() -> Ok (bytes-len bytes))",
        ] {
            for aliased in [false, true] {
                let (binding, callback) = if aliased {
                    (format!("let callback = ({choice}) in "), "callback".to_owned())
                } else { (String::new(), format!("({choice})")) };
                let source = format!(
                    "module Main where\n  work :: forall r. using (io :: Io r) => Bool -> Bytes ->{{Async r, Cancel r, Diverge}} Result LoadError Nat\n  work flag bytes = {binding}withScope $ \\scope -> do\n    task <- spawn scope {callback}\n    joinAllOrCancel scope task\n");
                let error = common::source_frontend::check_sources(&source, "conditional-task.cinch")
                    .expect_err("one actual callback alternative captures unshareable Bytes");
                assert!(error.contains("without shareable evidence"), "{error}");
                let safe = source.replace("bytes-len bytes", "9");
                common::source_frontend::check_sources(&safe, "conditional-task.cinch")
                    .unwrap_or_else(|error| panic!("shareable callback alternatives: {error}"));
            }
        }
        let parent_only = "module Main where\n  work :: forall r. using (io :: Io r) => Bytes ->{Async r, Cancel r, Diverge} Result LoadError Nat\n  work bytes = let callback = if bytes-len bytes == 0 then (\\() -> Ok 7) else (\\() -> Ok 9) in withScope $ \\scope -> do\n    task <- spawn scope callback\n    joinAllOrCancel scope task\n";
        common::source_frontend::check_sources(parent_only, "parent-discriminator.cinch")
            .expect("parent-only discriminator is not a transferred callback capture");
    });
}
