mod common;

use cinch::check::StageMode;
use cinch::core::{GlobalId, TargetProfile};
use cinch::driver::{CountedProgramView, DriverOptions, Mode, ProductionProofAttachment};
use cinch::prim_verify::sem::Obligation;
use cinch::prim_verify::{Policy, VerificationStatus, VerifierEngine};
use cinch::prim_verify::translate_val::{build_core_physical_assertion_obligation_with_production, CoreActivationContract};
use cinch::runtime_abi::SelectedRuntimeArtifact;
use cinch::source_carriers::CheckedCoreAssertionContext;

struct ActualConsumer {
    attach_runtime: bool,
    artifact: Option<SelectedRuntimeArtifact>,
    root: GlobalId,
    result: Option<Result<Obligation, String>>,
    rejected_untyped_workers: usize,
    checked_record_constructor: bool,
}


impl ProductionProofAttachment for ActualConsumer {
    fn runtime_artifact(&mut self, source: &CheckedCoreAssertionContext<'_>)
        -> cinch::Result<Option<SelectedRuntimeArtifact>> {
        if !self.attach_runtime { return Ok(None); }
        if self.artifact.is_none() {
            self.artifact = Some(cinch::driver::build_native_runtime_artifact(source)
                .map_err(cinch::Error::plain)?);
        }
        Ok(self.artifact.clone())
    }

    fn after_count(&mut self, view: CountedProgramView<'_>) -> cinch::Result<()> {
        let identity = view.origins().entries().iter()
            .find(|origin| origin.original() == &self.root)
            .ok_or_else(|| cinch::Error::plain("actual collector omitted the requested source root"))?
            .residual();
        let (original, slot) = view.source_parameter(identity, 0)
            .map_err(cinch::Error::plain)?
            .ok_or_else(|| cinch::Error::plain("actual first source parameter was erased"))?;
        assert_eq!(view.parameter_type(identity, slot).unwrap(),
            view.source_header().original_local_type(view.original_unit(identity).unwrap(), original).unwrap());
        self.result = Some(build_core_physical_assertion_obligation_with_production(
            &view, identity, None, CoreActivationContract::ExplicitNormalSourceCalls));
        if self.result.as_ref().is_some_and(|result| result.is_ok()) && self.root.0 == "Main.claim" {
            let ambient = build_core_physical_assertion_obligation_with_production(
                &view, identity, None, CoreActivationContract::AllAmbientStates).unwrap();
            let normal = self.result.as_ref().unwrap().as_ref().unwrap();
            let cinch::prim_verify::sem::ObligationKind::Refinement { description } = &normal.kind else {
                panic!("normal-entry report must expose its conditional theorem");
            };
            assert!(description.contains("activation_contract=explicit_normal_source_calls"), "{description}");
            assert!(description.contains("conditional on root fiber idle at entry"), "{description}");
            let cinch::prim_verify::sem::ObligationKind::Refinement { description } = &ambient.kind else {
                panic!("ambient-entry report must expose its original theorem");
            };
            assert!(description.contains("activation_contract=all_ambient_states"), "{description}");
            assert!(!description.contains("activation_contract=explicit_normal_source_calls"), "{description}");
            assert_ne!(normal.semantics_id, ambient.semantics_id,
                "conditional root premises must participate in semantic authority");
            assert_ne!(normal.goal_hash, ambient.goal_hash,
                "even identical returned scalars cannot share a proof across entry domains");
        }
        if self.root.0 == "Main.claim-record" {
            let original = GlobalId("Main.ActualPair".into());
            let constructor = view.origins().entries().iter().find(|origin| origin.original() == &original)
                .expect("actual collector retains the real value-record constructor");
            let definition = view.definition(constructor.residual()).unwrap();
            let checked = view.constructor(constructor.residual()).unwrap();
            assert!(std::ptr::eq(definition, checked.definition()));
            assert!(definition.ctor.is_none());
            assert!(matches!(&definition.body, cinch::core::Core::App(head, arguments)
                if matches!(head.as_ref(), cinch::core::Core::Prim(cinch::core::PrimOp::Value(
                    cinch::core::ValOp::Construct { layout, arity }))
                    if definition.repr.value_result == Some(*layout) && usize::from(*arity) == arguments.len())));
            assert_eq!(checked.runtime_field_type(0).unwrap(), &cinch::types::Ty::Prim(cinch::types::Scalar::U32));
            assert_eq!(checked.runtime_field_type(1).unwrap(), &cinch::types::Ty::Prim(cinch::types::Scalar::U8));
            self.checked_record_constructor = true;
        }
        if self.attach_runtime {
            for worker in &view.program().fns {
                if worker.prim.is_some() || worker.ctor.is_some() { continue; }
                if view.scheme(&worker.id).is_ok() { continue; }
                // A real generated/lifted worker is not allowed to borrow its
                // enclosing declaration's result type as its own assertion ABI.
                let result = build_core_physical_assertion_obligation_with_production(
                    &view, &worker.id, None, CoreActivationContract::ExplicitNormalSourceCalls);
                assert!(result.is_err(), "untyped generated assertion entry was accepted");
                self.rejected_untyped_workers += 1;
            }
        }
        Ok(())
    }
}

fn consume(source: &str, root: &str, attach_runtime: bool,
    artifact: Option<SelectedRuntimeArtifact>) -> ActualConsumer {
    let profile = TargetProfile::native();
    // Keep source acceptance routed through the selected frontend. The native
    // observer below is explicitly a seed component check, not Stage3 parity.
    common::source_frontend::check_sources_profile(source, "Main.cinch", &profile).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Main.cinch");
    std::fs::write(&path, source).unwrap();
    let options = DriverOptions {
        core_only: true,
        opt_level: Some(0),
        emit_modules: vec!["Main".into()],
        ..DriverOptions::default()
    };
    let mut consumer = ActualConsumer {
        attach_runtime, artifact, root: GlobalId(root.into()), result: None,
        rejected_untyped_workers: 0, checked_record_constructor: false,
    };
    common::drive_native_proof_component(Mode::EmitObject, StageMode::Refresh,
        directory.path(), "Main.cinch", None, &profile, &options, &mut consumer).unwrap();
    assert!(consumer.result.is_some(), "actual ownership observer did not execute");
    consumer
}


#[test]
fn actual_production_partial_closure_keeps_residual_source_arrow() {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(|| {
        let source = concat!(
            "module Main where\n",
            "  choose :: Bool -> Unit -> U32\n",
            "  choose first _ = if first then 7 else 9\n",
            "  claim :: Bool -> U32\n",
            "  claim first = let next = choose first in let value = next () in\n",
            "    if first then if eq-u32 value 7 then 1 else 0 else if eq-u32 value 9 then 1 else 0\n",
        );
        let mut actual = consume(source, "Main.claim", true, None);
        let obligation = actual.result.take().unwrap().unwrap();
        let cinch::prim_verify::sem::ObligationKind::Refinement { description } = &obligation.kind else {
            panic!("actual partial closure must retain its visible logical assertion report");
        };
        assert!(description.contains("ResourceModel=explicit_unbounded_resources"), "{description}");
        assert!(description.contains("no physical permission"), "{description}");
        assert!(description.contains("activation_contract=explicit_normal_source_calls"), "{description}");
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "actual partial closure: {status:?}");
        let changed = source.replacen("if first then 7 else 9", "if first then 8 else 9", 1);
        assert_ne!(source, changed);
        let mut mutant = consume(&changed, "Main.claim", true, actual.artifact);
        let obligation = mutant.result.take().unwrap().unwrap();
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status;
        assert!(matches!(status, VerificationStatus::Disproved { .. }), "actual changed partial result: {status:?}");
    }).unwrap().join().unwrap();
}

#[test]
fn actual_production_scalar_and_missing_or_unsupported_domains() {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(|| {
        let scalar = concat!(
            "module Main where\n",
            "  claim :: U8 -> U32\n  claim value = if eq-u8 value value then 1 else 0\n",
            "  make :: Bool -> Unit -> U32\n  make flag = \\_ -> if flag then 1 else 0\n",
        );
        let mut actual = consume(scalar, "Main.claim", true, None);
        let obligation = actual.result.take().unwrap().unwrap();
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "{status:?}");
        assert!(actual.rejected_untyped_workers > 0,
            "the real closure-producing fixture must retain an untyped generated worker");

        let record = concat!(
            "module Main where\n  #[repr(C, value)]\n  record ActualPair where\n",
            "    first :: U32\n    second :: U8\n",
            "  claim-record :: U32 -> U8 -> U32\n  claim-record left right =\n",
            "    let pair = ActualPair left right in\n",
            "    if eq-u32 pair.first left then if eq-u8 pair.second right then 1 else 0 else 0\n",
        );
        let mut fields = consume(record, "Main.claim-record", true, actual.artifact.clone());
        assert!(fields.checked_record_constructor);
        let obligation = fields.result.take().unwrap().unwrap();
        let status = VerifierEngine::default_engine(Policy::jpl_strict()).verify(&obligation).status;
        assert!(matches!(status, VerificationStatus::Verified { .. }), "value record: {status:?}");

        let mut missing = consume(scalar, "Main.claim", false, None);
        let error = missing.result.take().unwrap().unwrap_err();
        assert!(error.contains("selected runtime"), "{error}");

        let mut mutable = consume(concat!(
            "module Main where\n  claim :: Bytes -> U32\n  claim input = 1\n",
        ), "Main.claim", true, actual.artifact);
        let error = mutable.result.take().unwrap().unwrap_err();
        assert!(error.contains("domain") || error.contains("producer"), "{error}");
    }).unwrap().join().unwrap();
}
