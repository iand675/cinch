//! Runtime identities in effectful constructor fields must follow their family
//! arguments during construction, pattern matching, and interface imports.
mod common;

use cinch::driver::Mode;

const ACTION: &str = r#"export Action, pack, apply
data Action r
  | Wrapped: ( [IO r] Nat) -> Action r
pack: forall r. ( [IO r] Nat) -> Action r
pack work = Wrapped work
apply: forall r. Action r -> [IO r] Nat
apply action = case action of
  Wrapped work -> work
"#;

/// A callback retains its runtime identity through a separately checked module.
#[test]
fn region_callback_constructs_destructures_and_crosses_an_interface() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Action.cinch"), ACTION).unwrap();
    std::fs::write(
        dir.path().join("Main.cinch"),
        r#"import Action
main: [IO r] Int
main = let work = pack 42 in
  if apply work == 42 then 0 else 1
"#,
    )
    .unwrap();
    // First produce an interface, then consume the cached contract at runtime.
    assert_eq!(
        common::drive(Mode::Check, dir.path(), "Main.cinch", None).unwrap(),
        0
    );
    assert_eq!(
        common::drive(Mode::Run, dir.path(), "Main.cinch", None).unwrap(),
        0
    );
}

/// Destructuring a callback must never authorize it under a different runtime.
#[test]
fn callback_cannot_be_relabelled_as_another_runtime() {
    let source = format!("{ACTION}\n  import Action\n  bad: forall r s. Action s -> [IO r] Nat\n  bad action = apply action\n  main: Int\n  main = 0\n");
    let result = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || common::source_frontend::check_sources(&source, "different-runtime.cinch"))
        .unwrap()
        .join()
        .unwrap();
    assert!(result.is_err(), "a distinct runtime identity was erased");
}

/// Runtime identities cannot simultaneously serve as computational Nat indices.
#[test]
fn callback_region_cannot_be_a_numeric_family_index() {
    let source = "data Indexed (r: Nat)\n  | Action: ( [IO r] Nat) -> Indexed r\nmain: Int\nmain = 0\n";
    let result = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || common::source_frontend::check_sources(source, "indexed-runtime.cinch"))
        .unwrap()
        .join()
        .unwrap();
    assert!(
        result.is_err(),
        "a numeric index was accepted as a runtime identity"
    );
}

/// An unannotated family parameter that only appears as a field's effect
/// region is a region, so a signature quantifying it with plain `forall r.`
/// builds the value from a lambda (the `ByteReader` shape in `effect/stream`).
#[test]
fn unannotated_region_parameter_builds_from_a_lambda() {
    let source = "data Reader r\n  | Step: (Nat -> [IO r] (Nat, Reader r)) -> Reader r\n\
read-at: forall r. Nat -> Nat -> [IO r] (Nat, Reader r)\nread-at base n = (base + n, Step (\\m -> (m, done)))\n\
#[diverges]\ndone: forall r. Reader r\ndone = Step (\\n -> (n, done))\n\
reader: forall r. Nat -> Reader r\nreader base = Step (\\n -> read-at base n)\n\
main: Int\nmain = 0\n";
    let result = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || common::source_frontend::check_sources(source, "region-param.cinch"))
        .unwrap()
        .join()
        .unwrap();
    assert!(result.is_ok(), "{:?}", result.err());
}

/// A parameter passed only to another family's region parameter is a region
/// too: `Wrap r` mentions `r` only through the imported `Src r`, and a
/// signature quantifying it with plain `forall r.` rebuilds the value.
#[test]
fn region_parameter_through_an_imported_family_rebuilds_its_value() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("Src.cinch"),
        r#"export Src, Pull
data Src r
  | Pull: (Nat -> [IO r] Nat) -> Src r
"#,
    )
    .unwrap();
    std::fs::write(
        dir.path().join("Main.cinch"),
        r#"import Src
data Wrap r
  | Wrapped: Nat -> Src r -> Wrap r
rewrap: forall r. Wrap r -> Nat -> Wrap r
rewrap w n = case w of
  Wrapped _ s -> Wrapped n s
run: forall r. Wrap r -> [IO r] Nat
run w = case w of
  Wrapped n s -> case s of
    Pull f -> f n
main: [IO r] Int
main = if run (rewrap (Wrapped 0 (Pull (\n -> n + 1))) 41) == 42 then 42 else 1
"#,
    )
    .unwrap();
    assert_eq!(
        common::drive(Mode::Run, dir.path(), "Main.cinch", None).unwrap(),
        42
    );
}
