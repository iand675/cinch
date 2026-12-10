//! Module parameters and signatures as module arguments (modules
//! specification section 1; the A5 row of the P16 table): parameter
//! blocks with signature-typed and value-typed parameters, instantiation
//! with dictionary-passing semantics, parameter identity in `.cinchif`,
//! and intact instance coherence. These tests drive the real CLI pipeline.

mod common;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};

fn write_project(files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch_paramtest_{}_{}",
        std::process::id(),
        files.as_ptr() as usize
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (name, src) in files {
        std::fs::write(dir.join(name), src).expect("write module");
    }
    dir
}

fn run_entry(dir: &Path, entry: &str) -> Result<i32, String> {
    common::drive(Mode::Run, dir, entry, None)
}

fn check_entry(dir: &Path, entry: &str) -> Result<(), String> {
    common::check(dir, entry)
}

/// The shared vocabulary: a user-declared `signature` and two explicit
/// dictionaries of it (non-implicit: selected by name at instantiation,
/// never by default resolution).
const API: &str = "signature Stepper\n\
    \x20 step: Int -> Int\n\
    named instance StepUp: Stepper\n\
    \x20 step x = x + 1\n\
    named instance StepDown: Stepper\n\
    \x20 step x = x - 1\n\
    ";

const TALLY: &str = "module (S: Stepper)\n\
    import Api\n\
    bump: Int -> Int\n\
    bump x = step x\n\
    ";

#[test]
fn two_instantiations_observe_different_dictionaries() {
    // `Tally` takes its stepping dictionary as a module argument; the two
    // units observe different dictionaries and compute differently.
    let dir = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Api\n\
             import Tally (StepUp) as Up\n\
             import Tally (api/StepDown) as Down\n\
             main: Int\n\
             main = if Up/bump 1 == 2 && Down/bump 1 == 0 then 0 else 1\n\
             ",
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("two instantiations run");
    assert_eq!(code, 0);
}

#[test]
fn signature_passed_as_a_parameter_sequences_through_it() {
    // The example-12 shape: a `signature` (the sequencing provider class)
    // is the parameter's type, its dictionary is the module argument, and
    // the module's `do` notation composes through it. The two runs show
    // both the Ok flow and the Err short-circuit of `ResultSequencing`.
    let dir = write_project(&[
        (
            "Lib.cinch",
            "data ConfigError\n\
             \x20 | Bad: ConfigError\n\
             fetch: Int -> Result ConfigError Int\n\
             fetch n = if n > 0 then Ok n else Err Bad\n\
             parse: Int -> Result ConfigError Int\n\
             parse n = Ok (n + 1)\n\
             fromOk: Result ConfigError Int -> Int\n\
             fromOk r = case r of\n\
             \x20 Ok v -> v + 100\n\
             \x20 Err _ -> 0\n\
             ",
        ),
        (
            "ImportConfig.cinch",
            "module (Seq: ResultSequencing ConfigError)\n\
             import Lib\n\
             load: Int -> Result ConfigError Int\n\
             load n = do\n\
             \x20 v <- fetch n\n\
             \x20 w <- parse v\n\
             \x20 pure w\n\
             ",
        ),
        (
            "Main.cinch",
            "import Lib\n\
             import ImportConfig (SeqResult) as IC\n\
             main: Int\n\
             main = if fromOk (IC/load 2) == 103 && fromOk (IC/load 0) == 0 then 0 else 1\n\
             ",
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("sequencing parameter run");
    assert_eq!(code, 0);
}

#[test]
fn value_parameter_is_an_ordinary_binding() {
    // A non-signature parameter is an ordinary binding of the module
    // scope, supplied as a static value or literal at instantiation.
    let dir = write_project(&[
        (
            "Lib.cinch",
            "base: Int\n\
             base = 41\n\
             ",
        ),
        (
            "AddK.cinch",
            "module (k: Int)\n\
             bump: Int -> Int\n\
             bump x = x + k\n\
             ",
        ),
        (
            "Main.cinch",
            "import Lib\n\
             import AddK (base) as ByName\n\
             import AddK (1) as ByLit\n\
             main: Int\n\
             main = if ByName/bump 1 == 42 && ByLit/bump 1 == 2 then 0 else 1\n\
             ",
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("value parameter run");
    assert_eq!(code, 0);
}

#[test]
fn wrong_typed_instantiation_is_rejected() {
    // A dictionary of the wrong signature.
    let dir = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Tally (SeqDirect) as X\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("wrong signature");
    assert!(err.contains("does not match module parameter type"), "{err}");

    // A literal where the parameter is a dictionary.
    let dir = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Tally (42) as X\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("literal dictionary");
    assert!(err.contains("is a dictionary"), "{err}");

    // An instance named where a value is wanted.
    let dir = write_project(&[
        ("Api.cinch", API),
        (
            "AddK.cinch",
            "module (k: Int)\n\
             bump: Int -> Int\n\
             bump x = x + k\n\
             ",
        ),
        (
            "Main.cinch",
            "import Api\n\
             import AddK (StepUp) as X\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("dictionary value");
    assert!(err.contains("is a dictionary, but module parameter"), "{err}");

    // The wrong number of arguments.
    let dir = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Tally (StepUp, StepDown) as X\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("arity");
    assert!(err.contains("takes 1 module arguments, got 2"), "{err}");

    // An unknown dictionary name.
    let dir = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Tally (NoSuchInstance) as X\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("unknown instance");
    assert!(err.contains("unknown instance NoSuchInstance"), "{err}");
}

#[test]
fn parameter_identity_is_recorded_and_instantiation_is_representation() {
    // With instantiations: `Tally.cinchif` records the parameter
    // signatures (contract projection), `Main.cinchif` records the units
    // with distinct computed identities (representation).
    let with_units = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Api\n\
             import Tally (StepUp) as Up\n\
             import Tally (StepDown) as Down\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    check_entry(&with_units, "Main.cinch").expect("check with units");
    let tally_text =
        common::project_interface(&with_units, "Main.cinch", "Tally").to_json();
    let tally = cinch::interface::Iface::from_json(&tally_text).expect("parse Tally iface");
    assert_eq!(tally.params, vec!["S :: Api.Stepper".to_string()], "{tally_text}");
    let main_text =
        common::project_interface(&with_units, "Main.cinch", "Main").to_json();
    let main = cinch::interface::Iface::from_json(&main_text).expect("parse Main iface");
    assert_eq!(main.units.len(), 2, "{main_text}");
    let names: Vec<&str> = main.units.iter().map(|u| u.name.as_str()).collect();
    assert!(names.contains(&"Up") && names.contains(&"Down"), "{names:?}");
    for u in &main.units {
        assert_eq!(u.target, "Tally");
    }
    assert_ne!(
        main.units[0].unit_id, main.units[1].unit_id,
        "two instantiations at different dictionaries are distinct units"
    );

    // Without instantiations: the parameterized module's contract hash is
    // unchanged (instantiation is representation, not contract).
    let without_units = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Api\n\
             import Tally\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    check_entry(&without_units, "Main.cinch").expect("check without units");
    let tally2_text =
        common::project_interface(&without_units, "Main.cinch", "Tally").to_json();
    let tally2 =
        cinch::interface::Iface::from_json(&tally2_text).expect("parse Tally iface 2");
    assert_eq!(
        tally.iface_hash(),
        tally2.iface_hash(),
        "instantiation must not change the parameterized module's contract hash"
    );

    // Keep the exported body identical too: checked total bodies are
    // contract inputs. Only the unused instantiation units differ here.
    let one_unit = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Api\n\
             import Tally (StepUp) as Up\n\
             main: Int\n\
             main = 0\n\
             ",
        ),
    ]);
    check_entry(&one_unit, "Main.cinch").expect("check one unit");
    let main1_text =
        common::project_interface(&one_unit, "Main.cinch", "Main").to_json();
    let main1 = cinch::interface::Iface::from_json(&main1_text).expect("parse Main iface 1");
    assert_eq!(main.units.len(), 2);
    assert_eq!(main1.units.len(), 1);
    assert_eq!(
        main.iface_hash(),
        main1.iface_hash(),
        "instantiation is representation: the instantiator's contract hash is unchanged"
    );
}

#[test]
fn direct_use_of_a_parameterized_module_is_rejected() {
    // A parameterized module's functions are reached through an
    // instantiation unit, never directly.
    let dir = write_project(&[
        ("Api.cinch", API),
        ("Tally.cinch", TALLY),
        (
            "Main.cinch",
            "import Api\n\
             import Tally\n\
             main: Int\n\
             main = tally/bump 1\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("direct use");
    assert!(err.contains("reach it through an instantiation"), "{err}");
}

#[test]
fn instances_from_two_instantiations_do_not_merge() {
    // A parameterized module declaring an implicit instance publishes one
    // copy per instantiation; two copies of one class are ambiguous at
    // default resolution and the program is rejected (coherence intact,
    // nothing silently merges them).
    let api = "signature Tag\n\
        \x20 tag: Int -> Int\n\
        named instance TagA: Tag\n\
        \x20 tag x = 1\n\
        named instance TagB: Tag\n\
        \x20 tag x = 2\n\
        ";
    let pub_mod = "module Pub (S :: Tag) where\n\
        \x20 import Api\n\
        \x20 implicit instance LocalTag :: Tag where\n\
        \x20   tag x = 3\n";
    let dir = write_project(&[
        ("Api.cinch", api),
        ("Pub.cinch", pub_mod),
        (
            "Main.cinch",
            "import Api\n\
             import Pub (TagA) as A\n\
             import Pub (TagB) as B\n\
             main: Int\n\
             main = if tag 0 == 3 then 0 else 1\n\
             ",
        ),
    ]);
    let err = check_entry(&dir, "Main.cinch").expect_err("two published instances");
    assert!(err.contains("ambiguous instance"), "{err}");

    // One instantiation publishes one instance: coherent, and the use
    // site resolves through it.
    let dir = write_project(&[
        ("Api.cinch", api),
        ("Pub.cinch", pub_mod),
        (
            "Main.cinch",
            "import Api\n\
             import Pub (TagA) as A\n\
             main: Int\n\
             main = if tag 0 == 3 then 0 else 1\n\
             ",
        ),
    ]);
    let code = run_entry(&dir, "Main.cinch").expect("one published instance");
    assert_eq!(code, 0);
}
