// Included by driver.rs. Production and proof consumers use the same actual
// runtime builder from the existing bootstrap library.
fn runtime_build_profile(profile: &crate::core::TargetProfile) -> cinch_bootstrap::json::Json {
    use cinch_bootstrap::json::{self, Json};
    json::obj([
        ("runtime_abi", Json::Int(crate::interface::RUNTIME_ABI_VERSION as i128)),
        ("target", Json::Str(profile.triple.clone())),
        ("word_size", Json::Int(profile.word_size as i128)),
        ("endian", Json::Str(profile.endian.clone())),
        ("reclaim", Json::Bool(profile.reclaim)),
        // The production CPK ABI carries self-describing heap blocks; the
        // actual offsets/kinds still come from RuntimeAbi's shared layout.
        ("self_describing", Json::Bool(true)),
    ])
}

fn captured_runtime_sources(repo: &Path) -> std::result::Result<BTreeMap<String, Vec<u8>>, String> {
    let prefix = format!("{}/runtime/", cinch_bootstrap::bootstrap::SEED_TREE);
    Ok(cinch_bootstrap::bootstrap::collect_seed_sources(repo)?.into_iter()
        .filter(|(name, _)| name.starts_with(&prefix)).collect())
}

/// Produce a genuine native runtime for this actual checked consumer. This is
/// an explicit production operation, never part of a proof-query hot path.
/// The owned output survives exactly as long as the returned shared artifact.
pub fn build_native_runtime_artifact(context: &crate::source_carriers::CheckedCoreAssertionContext<'_>)
    -> std::result::Result<crate::runtime_abi::SelectedRuntimeArtifact, String> {
    crate::runtime_abi::RuntimeAbi::from_checked_source(context)?;
    build_native_runtime_artifact_for_profile(context.target().ok_or("runtime production has no actual selected profile")?)
}

/// The selected production view supplies its actual profile; no second source
/// check or reconstructed checked-program wrapper is needed for this adapter.
pub fn build_native_runtime_artifact_for_profile(profile: &crate::core::TargetProfile)
    -> std::result::Result<crate::runtime_abi::SelectedRuntimeArtifact, String> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().ok_or("seed package has no repository root")?;
    let sources = captured_runtime_sources(repo)?;
    let output = tempfile::Builder::new().prefix("cinch-physical-runtime-").tempdir()
        .map_err(|error| error.to_string())?;
    let authority = cinch_bootstrap::runtime_build::build_native_runtime(repo, &sources,
        &runtime_build_profile(profile), &output.path().join("libcinchruntime.a"))?;
    crate::runtime_abi::SelectedRuntimeArtifact::from_actual_build_for_profile(authority, profile, output)
}
