//! `parMap` inside the compiler's own source set.
//!
//! `parMap` lowers through `Data.Array`'s `array-from-list` and
//! `array-to-list` (`Cinch.Infer.par-map-array-call`), and `Data.Array` is
//! not in the embedded base package. `tooling/bootstrap.py`'s
//! `collect_compiler_sources` therefore bundles it under `COMPILER_PRELUDE`
//! beside the `Text` toolkit. Without that, a `parMap` anywhere in the
//! compiler fails at resolve with "missing source module or checked
//! interface: Data.Array", which is the gap this test holds shut.
//!
//! The source set is read from disk at run time, the way
//! `bootstrap_ladder.rs` reads the ladder, so this cannot hold a stale copy of
//! a module another stream is editing. The probe is a `parMap` over a
//! compiler-owned value: `Cinch.Manifest.ManifestSurvey`, whose fields
//! are all structurally shareable. The parallel suite covers rejection of
//! elements containing a buffer-backed `String`.

mod common;
#[path = "common/compiler_sources.rs"]
mod compiler_sources;

use std::path::Path;

/// Every top-level `compiler/Cinch.*.cinch` module plus the generated host/ABI
/// modules and stdlib closure, matching `bootstrap.rs`'s `collect_compiler_sources`.
/// `Data.Array` is included, because that is the change under test; the negative
/// control below removes it.
fn build_compiler_sources(with_array: bool) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let mut files = compiler_sources::compiler_sources(root);
    if !with_array {
        files.remove("data/array.cinch");
    }
    files.into_iter().collect()
}

/// The probe maps the manifest survey records in their defining module of the
/// compiler, with `Data.Array` imported so the lowering's two conversions
/// resolve by their bare names, as `Cinch.Infer` calls them.
fn probe_src() -> &'static str {
    common::cinch_corpus::source("par_map_in_compiler_sources", "probe")
}

fn with_probe(sources: Vec<(String, String)>) -> Vec<(String, String)> {
    sources
        .into_iter()
        .map(|(name, src)| {
            if name != "cinch/manifest.cinch" {
                return (name, src);
            }
            // `Cinch.Manifest` is a leaf of the ladder's data flow, so a
            // probe here cannot perturb another module's checking.
            let src = src.replacen(common::cinch_corpus::source("par_map_in_compiler_sources", "with_probe"), common::cinch_corpus::source("par_map_in_compiler_sources", "with_probe_2"), 1);
            let src = src.replacen(
                "  export manifest-field, manifest-items\n",
                &format!("{PROBE}\n  export manifest-field, manifest-items, probe\n", PROBE = probe_src()),
                1,
            );
            assert!(src.contains("probe rows"), "the probe did not land in Cinch.Manifest");
            assert!(src.contains(common::cinch_corpus::source("par_map_in_compiler_sources", "with_probe_3")), "the Data.Array import did not land");
            (name, src)
        })
        .collect()
}

fn check_project(tag: &str, sources: &[(String, String)]) -> Result<(), String> {
    let refs: Vec<(&str, &str)> = sources
        .iter()
        .map(|(name, src)| (name.as_str(), src.as_str()))
        .collect();
    let dir = common::project(tag, &refs);
    if !sources.iter().any(|(name, _)| name == "data/array.cinch") {
        let _ = std::fs::remove_file(dir.join("data/array.cinch"));
    }
    let outcome = common::check_diagnostics_no_prelude_discovery(&dir, "Main.cinch");
    common::cleanup(&dir);
    outcome
}

/// The acceptance case: a `parMap` over a compiler-shaped type compiles
/// inside the compiler's own source set.
#[test]
fn par_map_over_a_compiler_row_list_compiles_in_the_compiler_source_set() {
    let sources = with_probe(build_compiler_sources(true));
    let modules = sources.len();
    check_project("par-map-compiler-sources", &sources).unwrap_or_else(|error| {
        panic!("a parMap inside the compiler's own source set was refused ({modules} modules): {error}")
    });
}

/// The negative control: without `Data.Array` in the set the same probe fails,
/// and it fails on the missing module rather than on anything else. This is
/// what makes the test above a witness rather than a coincidence.
///
/// The refusal is the resolver's, because the probe's own `import data/array`
/// is the first thing that misses. With the import removed the failure moves
/// to the lowering itself ("the prelude's Data.Array.array-from-list is
/// unavailable (parMap lowers through it)"), which is the same gate one layer
/// further in; that message is recorded in the lane's report rather than
/// asserted here, because keeping the import is what makes this control differ
/// from the positive case in exactly one respect.
#[test]
fn the_same_par_map_without_data_array_names_the_missing_module() {
    let sources = with_probe(build_compiler_sources(false));
    let message = match check_project("par-map-no-array", &sources) {
        Ok(()) => panic!("the probe compiled without Data.Array in the source set"),
        Err(message) => message,
    };
    assert!(
        message.contains("missing source module or checked interface: Data.Array")
            || message.contains("module Data.Array is imported, but "),
        "the refusal does not name the missing module: {message:?}"
    );
}
