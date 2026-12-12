//! Refinement types (P28; decision D151, `design/refinement-types.md`):
//! decidable-predicate refinements whose witness is `Prop`-erased, so
//! the runtime representation IS the container. The acceptance matrix:
//! the surface spelling (exercised positively and negatively), the
//! erased representation (an IR observation: no wrapper allocation, the
//! projection is the identity), discharge in the `Dec`/`decide` world
//! (the total constructor's `Option`, direct construction with an
//! erased `Dec` argument, no forged and no stale witness),
//! preservation-checked instance transfer through the P18 law layer
//! (checked samples, rejections naming the preservation law, and the
//! honest `not checked` boundary), and the four refinements with their
//! constructors (`NonEmpty` replacing the bespoke type, `Sorted`,
//! `NonZero`, `Ascii`).

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
mod common;
use common::source_frontend::run_source;
use std::path::PathBuf;

#[test]
fn signature_preconditions_keep_quantified_value_parameters_in_scope() {
    for (name, declaration) in [
        ("quantified-value", "probe: forall (limit: Nat). (x <= limit) => (x: Nat) -> Nat\n  probe x = x"),
        ("display-name-collision", "probe: forall (arg0: Nat). (arg0-r <= arg0) => (arg0-r: Nat) -> Nat\n  probe arg0-r = arg0-r"),
        ("quantified-only-context", "probe: forall (limit: Nat). (limit > 0) => Nat -> Nat\n  probe x = x"),
        ("quantified-result-proof", "probe: forall (limit: Nat). (x <= limit) => (x: Nat) -> { out: Nat | out <= limit }\n  probe x = x"),
        ("quantified-refined-argument", "probe: forall (limit: Nat). { value: Nat | value <= limit } -> { out: Nat | out <= limit }\n  probe x = unrefine x"),
        ("quantified-refined-argument-alias", "probe: forall (limit: Nat). { value: Nat | value <= limit } -> { out: Nat | out <= limit }\n  probe x = let alias = x in unrefine alias"),
        ("quantified-refined-argument-shadow", "probe: forall (limit: Nat). { value: Nat | value <= limit } -> { out: Nat | out <= limit }\n  probe limit = unrefine limit"),
    ] {
        let source = format!("{declaration}\nmain: Int\nmain = 0\n");
        expect_checks(name, &source);
    }
    expect_err("unbound-precondition-value", "probe: forall (limit: Nat). (x <= missing) => (x: Nat) -> Nat\nprobe x = x\nmain: Int\nmain = 0\n", &["missing"]);
    expect_err("wrong-quantified-kind", "probe: forall (limit: Type). (x <= limit) => (x: Nat) -> Nat\nprobe x = x\nmain: Int\nmain = 0\n", &["kind"]);
    expect_err("quantified-premise-cannot-strengthen", "probe: forall (limit: Nat). (x <= limit) => (x: Nat) -> { out: Nat | out < limit }\nprobe x = x\nmain: Int\nmain = 0\n", &["x < limit", "needs `Dec` evidence"]);
    expect_err("quantified-refined-argument-cannot-strengthen", "probe: forall (limit: Nat). { value: Nat | value <= limit } -> { out: Nat | out < limit }\nprobe x = let alias = x in unrefine alias\nmain: Int\nmain = 0\n", &["needs `Dec` evidence"]);
    expect_err("quantified-result-cannot-be-captured-by-pattern", "probe: forall (limit: Nat). (x: Nat) -> { out: Nat | out <= limit }\nprobe limit = limit\nmain: Int\nmain = 0\n", &["needs `Dec` evidence"]);
}

#[test]
fn decision_reads_byte_length_through_a_refinement_projection() {
    expect_run("refined-buffer-length", r#"import data/bytes
main: Int
main = let buffer = bytes-new 3 in case decide (bytes-len buffer == 3) of
  Yes evidence -> 42
  No evidence -> 0
"#, 42);
}

/// Assert that checking the program fails with errors containing every
/// `needle`.
fn expect_err(name: &str, src: &str, needles: &[&str]) {
    match common::source_frontend::check_sources(src, name) {
        Ok(_) => panic!("{name}: expected an error, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            for n in needles {
                assert!(
                    msg.contains(n),
                    "{name}: error {msg:?} does not contain {n:?}"
                );
            }
        }
    }
}

/// Assert that the program checks.
fn expect_checks(name: &str, src: &str) {
    if let Err(e) = common::source_frontend::check_sources(src, name) {
        panic!("{name}: compilation failed: {e}");
    }
}

/// A program that must compile and run to `expected`.
fn expect_run(name: &str, src: &str, expected: i32) {
    match run_source(src) {
        Ok(code) => assert_eq!(code, expected, "{name}: expected exit {expected}, got {code}"),
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// The emitted LLVM IR of one checked source (every IR test carries a
/// `main`, which code generation requires).
fn ir_of(name: &str, src: &str) -> String {
    common::source_frontend::emit_ir(src).unwrap_or_else(|e| panic!("{name}: emit failed: {e}"))
}

/// The body of one unit's define (its lines between `{` and `}`).
fn body_of(ir: &str, unit: &str) -> String {
    let worker = format!("cinch.typed.m.{unit}");
    let specialized = format!("{worker}.r");
    let mut lines = ir.lines();
    while let Some(line) = lines.next() {
        let Some(signature) = line.strip_prefix("define ") else { continue };
        let Some((head, _)) = signature.split_once('(') else { continue };
        let Some((_, name)) = head.rsplit_once('@') else { continue };
        let name = name.trim_matches('"');
        if name == unit || name == worker || name.strip_prefix(&specialized)
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
        {
            return lines.by_ref().take_while(|line| *line != "}").collect::<Vec<_>>().join("\n");
        }
    }
    panic!("no LLVM definition for {unit}")
}

/// Number LLVM locals by first appearance so distinct SSA numbering leaves
/// instructions, constants, globals and operand relationships comparable.
fn canonical_locals(body: &str) -> String {
    let locals = regex::Regex::new(r"(?m)%([a-zA-Z0-9_.$-]+)|^([a-zA-Z0-9_.$-]+):").unwrap();
    let mut names = std::collections::HashMap::new();
    locals.replace_all(body, |caps: &regex::Captures<'_>| {
        let token = caps.get(1).or_else(|| caps.get(2)).unwrap().as_str();
        let next = names.len();
        let id = names.entry(token.to_string()).or_insert(next);
        if caps.get(1).is_some() { format!("%v{id}") } else { format!("v{id}:") }
    }).into_owned()
}

/// Write one source (and any extra `(file, source)` modules beside it)
/// to a fresh temporary project and return its directory.
fn write_project_files(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cinch-refinements-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project");
    for (file, src) in files {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    dir
}

/// Write one source to a fresh temporary project and return its
/// directory.
fn write_project(name: &str, src: &str) -> PathBuf {
    write_project_files(name, &[("Main.cinch", src)])
}

/// The artifact manifest of one checked source (the law rows and their
/// honest statuses).
fn manifest_of(name: &str, src: &str) -> String {
    let dir = write_project(name, src);
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .unwrap_or_else(|e| panic!("{name}: check run failed: {e}"));
    std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .unwrap_or_else(|e| panic!("{name}: manifest missing: {e}"))
}

// ------------------------------------------------------ the surface spelling

#[test]
fn surface_spelling_declares_the_refinement() {
    // The headline spelling (`design/refinement-types.md`): `type R p =
    // refine (x :: T) with P`, the dependent binder taking `::` or `:`.
    expect_run(
        "spelling",
        r#"
import data/non-empty

type Small = { n: Nat | n < 5 }
type SmallColon = { n : Nat | n < 5 }

main: Int
main = case non-empty (Cons (1: Int) (Cons 2 Nil)) of
  None -> 1
  Some ne ->
    let s = Small 3 (decide (3 < 5)) in
    let c = SmallColon 3 (decide (3 < 5)) in
    if unrefine s == 3 && unrefine c == 3 then 0 else 2
"#,
        0,
    );
}

#[test]
fn surface_spelling_refuses_a_wrong_predicate_naming_it() {
    // A predicate over the wrong container is refused naming the
    // predicate and its admissible operand.
    expect_err(
        "wrong-pred-operand",
        r#"
type Bad = { xs: List Nat | NonZero xs }

main: Int
main = 0
"#,
        &["`NonZero` decides numeric values", "List Nat"],
    );
    // A comparison over a non-numeric container is refused naming the
    // form.
    expect_err(
        "wrong-pred-form",
        r#"
type Bad = { xs: List Nat | xs < 5 }

main: Int
main = 0
"#,
        &["comparison or index equality"],
    );
    // A predicate that does not speak about the refined binder is
    // refused naming the binder.
    expect_err(
        "wrong-pred-binder",
        r#"
type Bad = { xs: List Nat | NotNull (Cons 1 Nil) }

main: Int
main = 0
"#,
        &["must mention the refined binder"],
    );
    // A predicate that never names the refined binder states nothing about
    // the refined value, so it is refused rather than read through
    // `pred_binder`'s first-free-name fallback (which let a *parameter*
    // stand in as the refined value and made a callee's own check prove the
    // substituted constant).
    expect_err(
        "binder-free-constant",
        r#"
type Bad = { n: Nat | 3 < 5 }

main: Int
main = 0
"#,
        &["must mention the refined binder"],
    );
    // The same hole through a result refinement that names a parameter
    // instead of its own binder: `f i = 0` was accepted because the checker
    // read `i` as the refined value.
    expect_err(
        "binder-free-parameter",
        r#"
f: (i: Nat) -> { r: Nat | i < 5 }
f i = 0

main: Int
main = 0
"#,
        &["must mention the refined binder"],
    );
    // A `type` alias is not a refinement: refused naming the form.
    expect_err(
        "type-alias",
        "type T = Int\n\nmain: Int\nmain = 0\n",
        &["a `type` declaration is a refinement"],
    );
}

#[test]
fn unprovable_discharge_rejects_naming_it() {
    // A disproved discharge names the discharge (no refined value can be
    // constructed here).
    expect_err(
        "disproved-discharge",
        r#"
type Small = { n: Nat | n < 5 }

bad: Small
bad = Small 9 (decide (9 < 5))

main: Int
main = 0
"#,
        &["the discharge `9 < 5` is disproved"],
    );
    // A witness of the wrong proposition names both propositions.
    expect_err(
        "wrong-witness",
        r#"
type Small = { n: Nat | n < 5 }

bad: Nat -> Small
bad k = case decide (3 < 9) of
  Yes w -> Small k w
  No _ -> Small k (decide (3 < 9))

main: Int
main = 0
"#,
        &["is evidence of `3 < 9`, not of `k < 5`"],
    );
    // A discharge that only a runtime decision can settle is refused at
    // a construction that erases its witness, naming the discharge and
    // the way to discharge it.
    expect_err(
        "unresolved-discharge",
        r#"
type Small = { n: Nat | n < 5 }

bad: Nat -> Small
bad k = Small k (decide (k < 5))

main: Int
main = 0
"#,
        &["the discharge `k < 5` is not decided at this construction"],
    );
}

// -------------------------------------------------- the erased representation

#[test]
fn erased_representation_is_the_container() {
    // The projection is the identity function at runtime (no wrapper
    // allocation, no load: the container IS the value), and the
    // transparent constructor's unit is its container's own
    // construction, byte for byte.
    let ir = ir_of(
        "erasure",
        r#"
import data/non-empty

proj: forall a. NonEmpty a -> List a
proj ne = unrefine ne

list1: List Int
list1 = Cons (1: Int) Nil

ne1: NonEmpty Int
ne1 = NonEmpty (Cons (1: Int) Nil) (decide (NotNull (Cons (1: Int) Nil)))

main: Int
main = case (proj ne1, list1) of
  (Cons actual _, Cons expected _) -> if actual == expected then 0 else 1
  _ -> 2
"#,
    );
    let proj = body_of(&ir, "Main.proj");
    assert!(
        !proj.contains("cinch_alloc") && !proj.contains("call") && !proj.contains("inttoptr"),
        "the projection runs at zero cost, got:\n{proj}"
    );
    assert!(
        proj.contains("ret "),
        "the projection returns its argument, got:\n{proj}"
    );
    let ne1 = body_of(&ir, "Main.ne1");
    let list1 = body_of(&ir, "Main.list1");
    assert!(
        ne1.matches("@cinch_alloc").count() <= 1 && !ne1.contains("NonEmpty"),
        "a refined value's construction allocates no wrapper, got:\n{ne1}"
    );
    assert_eq!(
        canonical_locals(&ne1), canonical_locals(&list1),
        "the refined construction IS the container's construction (the witness erases)"
    );
}

// ------------------------------------------------------------- the discharge

#[test]
fn total_constructor_returns_option() {
    // The total API: `non-empty` discharges at runtime and returns
    // `Option` (refinement types design: `from-list : List a -> Option
    // (NonEmpty a)`). The checks are top-level because a `case` in a
    // `let` binder's right-hand side must indent past the binder's
    // column under the layout rules.
    expect_run(
        "total-ctor",
        r#"
import category/foldable
import data/non-empty

check1: Int
check1 = case non-empty (Cons (1: Int) Nil) of
  None -> 1
  Some ne -> if length ne == 1 then 0 else 2

check2: Int
check2 = case non-empty (Nil: List Int) of
  None -> 0
  Some _ -> 4

main: Int
main = check1 + check2
"#,
        0,
    );
}

#[test]
fn direct_construction_checks_and_erases() {
    // Direct construction with the `Dec` discharge: checked at the
    // construction, erased from the runtime form.
    expect_run(
        "direct",
        r#"
import data/non-empty

type Small = { n: Nat | n < 5 }

ne: NonEmpty Int
ne = NonEmpty (Cons (7: Int) (Cons 8 Nil)) (decide (NotNull (Cons (7: Int) (Cons 8 Nil))))

small: Small
small = Small 3 (decide (3 < 5))

main: Int
main =
  case unrefine ne of
    Nil -> 1
    Cons h t -> if h == 7 && unrefine small == 3 then 0 else 2
"#,
        0,
    );
}

#[test]
fn forged_witness_cannot_be_constructed() {
    // `Fin 7 refl` for `Fin 3` is refused (dependent.rs); the refinement
    // constructor refuses a forged witness exactly so.
    expect_err(
        "forged-refl",
        r#"
type Small = { n: Nat | n < 5 }

bad: Small
bad = Small 9 refl

main: Int
main = 0
"#,
        &["9 < 5"],
    );
    // A `Dec` argument that does not decide its discharge cannot forge
    // the construction either: the discharge itself is refuted.
    expect_err(
        "forged-dec",
        r#"
type Small = { n: Nat | n < 5 }

bad: (d: Dec (3 < 9)) -> Small
bad d = Small 9 d

main: Int
main = 0
"#,
        &["`9 < 5` is false"],
    );
}

#[test]
fn stale_witness_cannot_be_constructed() {
    // The evidence-invalidation interplay (decisions D192-D197): a
    // witness about mutable state dies on the write, so a refined
    // construction cannot consume it afterward.
    expect_err(
        "stale-witness",
        r#"
type Small = { n: Nat | n < 5 }

prog: forall region. Mut region Nat -> Option Small
prog m =
  case decide (copyOut m < 5) of
    Yes w ->
      let u = refSet m 9 in
      Some (Small (copyOut m) w)
    No _ -> None

main: Int
main = 0
"#,
        &["stale evidence", "invalidated by the write"],
    );
    // The same witness used before the write constructs the refinement.
    expect_checks(
        "witness-before-write",
        r#"
type Small = { n: Nat | n < 5 }

prog: forall region. Mut region Nat -> Option Small
prog m =
  case decide (copyOut m < 5) of
    Yes w -> Some (Small (copyOut m) w)
    No _ -> None

main: Int
main = 0
"#,
    );
}

// -------------------------------------------- preservation-checked transfer

#[test]
fn semigroup_nonempty_passes_its_law_samples() {
    // `Semigroup (NonEmpty a)` transfers (the container's own `<>`): the
    // class law AND the preservation law decide over samples, and the
    // manifest reports both honestly.
    let m = manifest_of(
        "semigroup-nonempty",
        r#"
import data/non-empty

main: Int
main = 0
"#,
    );
    let assoc = m
        .find("Semigroup.assoc")
        .or_else(|| m.find("\"assoc\""))
        .unwrap_or_else(|| panic!("the assoc law row is in the manifest: {m}"));
    let row = &m[assoc.saturating_sub(200)..((assoc + 300).min(m.len()))];
    assert!(
        row.contains("Semigroup") && row.contains("checked ("),
        "{row}"
    );
    let pres = m
        .find("NonEmpty.preserve-<>")
        .unwrap_or_else(|| panic!("the preservation row is in the manifest: {m}"));
    let row = &m[pres.saturating_sub(200)..((pres + 300).min(m.len()))];
    assert!(
        row.contains("Data.NonEmpty.Semigroup_NonEmpty") && row.contains("checked ("),
        "{row}"
    );
}

#[test]
fn monoid_over_nonempty_is_rejected_naming_the_preservation_law() {
    // `Monoid` cannot transfer to `NonEmpty`: `mempty` is empty, so the
    // preservation law rejects the instance naming it (the design
    // note's `Semigroup` yes / `Monoid` no).
    expect_err(
        "monoid-nonempty",
        r#"
import data/non-empty
import algebra/monoid

instance Monoid_NonEmpty x: Monoid (NonEmpty x)
  mempty = Nil

main: Int
main = 0
"#,
        &["preservation law `Data.NonEmpty.NonEmpty.preserve-mempty`"],
    );
}

#[test]
fn sorted_reverse_append_is_rejected_naming_the_preservation_law() {
    // A deliberately non-preserving method: reverse-append produces
    // unsorted outputs from sorted inputs, so the preservation law
    // rejects the instance naming it (its associativity holds: only
    // preservation refutes it). The prelude's own `Semigroup Sorted`
    // (the merge) is shadowed out of the project so the reverse
    // instance is the only one over the carrier (the coherence rule).
    let sorted = include_str!("../prelude/data/sorted.cinch");
    let sorted_no_instance: String = sorted
        .lines()
        .filter(|l| {
            !l.contains("Semigroup_Sorted") && !l.contains("(<>) p q = merge p q")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let dir = write_project_files(
        "sorted-reverse",
        &[
            ("Sorted.cinch", &sorted_no_instance),
            (
                "Main.cinch",
                r#"
import data/sorted
import algebra/semigroup


instance Semigroup_SortedReverse: Semigroup Sorted
  (<>) p q = (<>) q p

main: Int
main = 0
"#,
            ),
        ],
    );
    match common::drive(Mode::Check, &dir, "Main.cinch", None) {
        Ok(_) => panic!("sorted-reverse: expected a preservation rejection, but the program checked"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("preservation law `Data.Sorted.Sorted.preserve-<>`"),
                "sorted-reverse: error {msg:?} does not name the preservation law"
            );
        }
    }
}

#[test]
fn unprovable_transfers_report_not_checked_honestly() {
    // The honest boundary (the P18 law tier): a refined result inside
    // another type former is not decided at samples (`Traversable`'s
    // `traverse : ... -> f (NonEmpty b)`), so it reports `not checked`,
    // never a false pass.
    let m = manifest_of(
        "not-checked",
        r#"
import data/non-empty
import algebra/monoid

main: Int
main = 0
"#,
    );
    let pres = m
        .find("NonEmpty.preserve-traverse")
        .unwrap_or_else(|| panic!("the nested preservation row is in the manifest: {m}"));
    let row = &m[pres.saturating_sub(200)..((pres + 300).min(m.len()))];
    assert!(
        row.contains("Traversable_NonEmpty") && row.contains("not checked"),
        "{row}"
    );
    // A unit law names `<>`, Algebra.Semigroup's method, which a class
    // constraint does not entail; the law's own context supplies the
    // `Semigroup (NonZero Int)` dictionary, so the check reads that
    // instance's product and identity and is decided at samples (the
    // same resolution `laws.rs` asserts for its own `Monoid_Ticket`,
    // where a wrong identity is a counterexample).
    assert!(
        m.contains(
            "{\"class\":\"Algebra.Monoid.Monoid\",\"instance\":\"Data.NonZero.Monoid_NonZero\",\"law\":\"left-unit\",\"status\":\"checked ("
        ),
        "the unit law over `<>` resolves the instance's Semigroup sibling and is decided at samples: {m}"
    );
}

#[test]
fn nonzero_multiplicative_transfer_checks() {
    // `NonZero`'s multiplicative transfer: the product of non-zeros is
    // non-zero and 1 is non-zero, so both the `Semigroup` and the
    // `Monoid` preservation laws decide `checked` (the contrast with
    // `Monoid (NonEmpty a)`, whose identity violates its predicate).
    let m = manifest_of(
        "nonzero-transfer",
        r#"
import data/non-zero

main: Int
main = 0
"#,
    );
    for law in ["NonZero.preserve-<>", "NonZero.preserve-mempty"] {
        let at = m
            .find(law)
            .unwrap_or_else(|| panic!("the {law} row is in the manifest: {m}"));
        let row = &m[at.saturating_sub(200)..((at + 300).min(m.len()))];
        assert!(row.contains("checked ("), "{row}");
    }
}

// --------------------------------------------------- the four refinements

#[test]
fn the_four_refinements_exist_with_their_constructors() {
    // `NonEmpty` (over `List`), `Sorted` (over `List Nat`), `NonZero`
    // (over `Int`), `Ascii` (over `String`): each with its total
    // constructor discharging at runtime and its transparent
    // constructor discharging statically.
    expect_run(
        "four",
        r#"
import category/foldable
import data/non-empty
import data/sorted
import data/non-zero
import data/ascii
import data/string

check1: Int
check1 = case non-empty (Cons (1: Int) Nil) of
  None -> 1
  Some ne -> if length ne == 1 then 0 else 2

check2: Int
check2 = case to-sorted (Cons 1 (Cons 2 (Cons 3 Nil))) of
  None -> 4
  Some s -> if length (unrefine s) == 3 then 0 else 8

check3: Int
check3 = case non-zero (0 - 3) of
  None -> 16
  Some z -> if unrefine z == 0 - 3 then 0 else 32

check4: Int
check4 = case string-from-bytes (bytes-from-list (Cons 65 (Cons 66 Nil))) of
  None -> 512
  Some s -> case to-ascii s of
    None -> 64
    Some a -> if string-length (unrefine a) == 2 then 0 else 128

main: Int
main = check1 + check2 + check3 + check4
"#,
        0,
    );
    // The negative half: each total constructor refuses its non-values.
    expect_run(
        "four-negative",
        r#"
import data/non-empty
import data/sorted
import data/non-zero
import data/ascii
import data/string

check1: Int
check1 = case non-empty (Nil: List Int) of
  None -> 0
  Some _ -> 1

check2: Int
check2 = case to-sorted (Cons 2 (Cons 1 Nil)) of
  None -> 0
  Some _ -> 2

check3: Int
check3 = case non-zero 0 of
  None -> 0
  Some _ -> 4

check4: Int
check4 = case string-from-bytes (bytes-from-list (Cons 195 (Cons 169 Nil))) of
  None -> 1024
  Some s -> case to-ascii s of
    None -> 0
    Some _ -> 8

main: Int
main = check1 + check2 + check3 + check4
"#,
        0,
    );
}

#[test]
fn the_bespoke_nonempty_type_is_gone() {
    // The old data type's constructor shape (a head and a tail) does
    // not type: the refinement's constructor takes the list and its
    // witness.
    expect_err(
        "bespoke-ctor",
        r#"
import data/non-empty

main: Int
main = case NonEmpty (1: Int) (Cons 2 Nil) of
  ne -> 0
"#,
        &["type mismatch", "List"],
    );
    // And it has no constructor patterns: matching goes through
    // `unrefine` to the container's constructors.
    expect_err(
        "bespoke-pattern",
        r#"
import data/non-empty

f: NonEmpty Int -> Int
f ne = case ne of
  NonEmpty h t -> h

main: Int
main = 0
"#,
        &["transparent constructor", "no constructor patterns"],
    );
}

#[test]
fn refined_values_project_explicitly() {
    // No silent subtyping (the design note's conservative first answer):
    // a refined value is not its base type; the projection is explicit.
    expect_err(
        "no-silent-subtyping",
        r#"
import data/non-empty

f: List Int -> Int
f xs = 0

g: NonEmpty Int -> Int
g ne = f ne

main: Int
main = 0
"#,
        &["NonEmpty"],
    );
    // With the explicit projection the same program checks and runs.
    expect_run(
        "explicit-projection",
        r#"
import data/non-empty

f: List Int -> Int
f xs = length xs

g: NonEmpty Int -> Int
g ne = f (unrefine ne)

main: Int
main = case non-empty (Cons (1: Int) (Cons 2 Nil)) of
  None -> 1
  Some ne -> if g ne == 2 then 0 else 2
"#,
        0,
    );
}


#[test]
fn anonymous_byte_refinement_keeps_outer_telescope_values() {
    expect_checks("outer-before-refined-byte-value", r#"
import data/bytes
keep: (n: Nat) -> { bytes: Bytes | n <= bytes-len bytes } -> { out: Bytes | n <= bytes-len out }
keep n bytes = bytes
main: Int
main = 0
"#);
    expect_err("byte-contract-cannot-strengthen-outer-bound", r#"
import data/bytes
keep: (n: Nat) -> { bytes: Bytes | n <= bytes-len bytes } -> { out: Bytes | n + 1 <= bytes-len out }
keep n bytes = bytes
main: Int
main = 0
"#, &["refinement"]);
    expect_err("outer-nat-is-not-a-byte-carrier", r#"
import data/bytes
keep: (n: Nat) -> { bytes: Bytes | bytes-len n <= bytes-len bytes } -> Bytes
keep n bytes = bytes
main: Int
main = 0
"#, &["byte-length"]);
}


#[test]
fn anonymous_refinement_display_does_not_capture_an_outer_r() {
    use cinch::types::{IdxCmp, ITerm, PTerm, Ty};
    let predicate = PTerm::Cmp(IdxCmp::Le, Box::new(ITerm::Var("r".into())), Box::new(ITerm::Var("$it".into())));
    let refined = Ty::Adt("refined".into(), vec![Ty::Prp(Box::new(predicate)), Ty::Nat]);
    let text = refined.to_string();
    assert_eq!(text, "{{ r: Nat | r <= r-r }}");
    expect_checks("roundtrip-capture-free-refinement", &format!(r#"
keep: (r: Nat) -> {text} -> {text}
keep r value = value
main: Int
main = 0
"#));
    expect_err("roundtrip-preserves-outer-bound", &format!(r#"
forge: (r: Nat) -> Nat -> {text}
forge r value = value
main: Int
main = 0
"#), &["refinement"]);
}

#[test]
fn inline_effectful_refined_arguments_keep_the_checked_value() {
    let prefix = "import data/bytes\naccept-end: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Bytes\naccept-end b j = b\n";
    let signature = "  slice: forall r. ((source: Bytes) -> [IO r] { p: Nat | p <= bytes-len source }) -> (b: Bytes) -> [IO r] Bytes\n";
    let body = "  slice provider b u = accept-end b (provider b u)\n  main: Int\n  main = 0\n";
    let source = format!("{prefix}{signature}{body}");
    expect_checks("inline checked IO result", &source);
    expect_checks("explicit strict binding", &source.replace("accept-end b (provider b u)", "let value = provider b u in accept-end b value"));
    expect_err("IO cannot disappear", &source.replace("-> [IO r] Bytes", "-> Unit -> Bytes"), &[]);
    expect_err("wrong buffer bound", &source.replace("p <= bytes-len source", "p <= bytes-len source + 1"), &[]);
}

#[test]
fn separate_effectful_refined_arguments_do_not_share_a_value_identity() {
    let source = r#"import data/bytes
same: (a == b) => (a: Nat) -> (b: Nat) -> Nat
same a b = a
compare: forall r. ( [IO r] { p: Nat | p < 10 }) -> [IO r] Nat
compare provider = same (provider) (provider)
main: Int
main = 0
"#;
    expect_err("separate effectful readings", source, &[]);
}

#[test]
fn inline_refined_argument_evaluates_after_the_function_prefix_once() {
    expect_run("strict refined argument order", r#"import data/bytes
import effect/io
finish: forall r. Bytes -> Nat -> [IO r] Nat
finish b n = if 0 < bytes-len b then (if bytes-get b 0 == 2 then n else 99) else 99
start: forall r. Bytes -> [IO r] (Nat -> [IO r] Nat)
start b = let written = if 0 < bytes-len b then bytes-set b 0 1 else () in finish b
argument: forall r. Bytes -> [IO r] { p: Nat | p < 10 }
argument b = if 0 < bytes-len b then
  let previous = bytes-get b 0 in
  let written = bytes-set b 0 (if previous == 1 then 2 else 99) in
  (7: Nat)
  else (7: Nat)
main: [IO r] Int
main = let b = bytes-new 1 in
  nat-to-int ((start b) (argument b))
"#, 7);
}

#[test]
fn later_argument_write_invalidates_an_inline_result_contract() {
    let source = r#"accept: forall r. (j < m) => (m: Mut r Nat) -> (j: Nat) -> Unit -> Nat
accept m j u = j
use: forall r. (m: Mut r Nat) -> ( [IO r] { p: Nat | p < m }) -> ( [IO r] Unit) -> [IO r] Nat
use m provider writer = accept m (provider) (writer)
main: Int
main = 0
"#;
    expect_checks("fresh inline result contract", &source.replace("(writer u)", "()"));
    expect_err("inline contract staleness", source, &["stale evidence"]);
}

#[test]
fn anonymous_numeric_literals_use_the_checked_refinement_binder() {
    expect_checks("anonymous-numerals", r#"positive: { n: Nat | NonZero n }
positive = 7
parenthesized: { n: Nat | NonZero n }
parenthesized = 3
negative: { n: Int | NonZero n }
negative = -5
main: Int
main = 0
"#);
    expect_err("anonymous-zero", "bad: { n: Nat | NonZero n }\nbad = 0\n", &["predicate", "false"]);
    expect_err("anonymous-capture", "bad: (n: Nat) -> { n: Nat | NonZero n }\nbad n = 0\n", &["predicate", "false"]);
    expect_err("anonymous-wrong-carrier", "bad: { n: Bool | NonZero n }\nbad = True\n", &["NonZero", "Bool"]);
    expect_err("anonymous-negative-natural", "bad: { n: Nat | NonZero n }\nbad = -1\n", &["out of range", "Nat"]);
    expect_err("anonymous-machine-overflow", "bad: { n: U8 | NonZero n }\nbad = 256\n", &["out of range", "U8"]);
}

#[test]
fn numeric_literals_use_actual_scoped_refinement_facts() {
    expect_checks("scoped-numeral-facts", r#"capped: (limit: Nat) -> { out: Nat | out <= limit }
capped limit = 0
positive-bound: (limit > 0) => (limit: Nat) -> { out: Nat | out < limit }
positive-bound limit = 0
negative-bound: (limit >= 0) => (limit: I64) -> { out: I64 | out < limit }
negative-bound limit = -1
main: Int
main = 0
"#);
    expect_err("unproved-strict-numeral", "bad: (limit: Nat) -> { out: Nat | out < limit }\nbad limit = 0\n", &["predicate", "cannot be decided"]);
    expect_err("ignored-unproved-numeral", "bad: (limit: Nat) -> Int\nbad limit = let ignored = (0: { out: Nat | out < limit }) in 0\n", &["predicate", "cannot be decided"]);
    expect_err("scoped-negative-natural", "bad: (limit: Nat) -> { out: Nat | out <= limit }\nbad limit = -1\n", &["out of range", "Nat"]);
    expect_err("scoped-machine-overflow", "bad: (limit: U8) -> { out: U8 | out >= limit }\nbad limit = 256\n", &["out of range", "U8"]);
}

#[test]
fn logical_literal_preconditions_are_propositions_without_runtime_boolean_coercions() {
    for (name, body, accepted) in [
        ("closed truth", "value: (True) => Int\n  value = 7\n  use: Int\n  use = value", true),
        ("unused false precondition", "never: (False) => Int\n  never = 7", true),
        ("false precondition cannot be discharged", "never: (False) => Int\n  never = 7\n  bad: Int\n  bad = never", false),
        ("actual false hypothesis discharges a nullary premise", "never: (False) => Int\n  never = 7\n  from-false: False -> Int\n  from-false h = never", true),
        ("unrelated true hypothesis cannot discharge false", "never: (False) => Int\n  never = 7\n  forge: True -> Int\n  forge h = never", false),
        ("quantified nullary declaration is valid", "unknown: forall (limit: Nat). (limit > 0) => Nat\n  unknown = limit", true),
        ("unresolved quantified index is not assumed", "unknown: forall (limit: Nat). (limit > 0) => Nat\n  unknown = limit\n  bad: Nat\n  bad = unknown", false),
        ("obligation-bearing functions retain direct-call rule", "identity: (True) => Int -> Int\n  identity x = x\n  alias: Int -> Int\n  alias = identity", false),
        ("logical context and erased proof", "wrap: (True) => True -> Dec True\n  wrap h = Yes h", true),
        ("compound truth", "value: (True && Not False) => Int\n  value = 7\n  use: Int\n  use = value", true),
        ("effect context and truth", "wrap: forall r. (io: Io r, True) => True -> [IO r] Int\n  wrap h = 7", true),
        ("runtime Boolean parameter is not a proposition", "bad: forall (flag: Bool). (flag) => Int\n  bad = 0", false),
        ("runtime Boolean binding is not a proposition", "flag: Bool\n  flag = True\n  bad: (flag) => Int\n  bad = 0", false),
        ("refinement-former shorthand is unchanged", "bad: { out: Nat | True }\n  bad = 0", false),
    ] {
        let source = format!("{body}\nmain: Int\nmain = 0\n");
        let result = common::source_frontend::check_sources(&source, "literal-precondition.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {result:?}\n{source}");
    }
}


#[test]
fn signature_predicates_keep_checked_index_carrier_kinds() {
    for (name, body, accepted) in [
        ("numeric argument", "good: (n > 0) => (n: Nat) -> Nat\n  good n = 0", true),
        ("proof remains usable as proof", "good: (h: True) -> Dec True\n  good h = Yes h", true),
        ("numeric argument after erased proof", "good: (n > 0) => (h: True) -> (n: Nat) -> Nat\n  good h n = 0", true),
        ("numeric argument before erased proof", "good: (n > 0) => (n: Nat) -> (h: True) -> Nat\n  good n h = 0", true),
        ("checked byte-length measure", "good: (j <= bytes-len b) => (b: Bytes) -> (j: Nat) -> Nat\n  good b j = j", true),
        ("checked mutable numeric place", "good: forall r. (j < m) => (m: Mut r Nat) -> (j: Nat) -> Nat\n  good m j = j", true),
        ("erased proof is not a number", "bad: (h > 0) => (h: True) -> Nat\n  bad h = 0", false),
        ("function is not a number", "bad: (f > 0) => (f: Unit -> Nat) -> Nat\n  bad f = 0", false),
        ("Boolean is not a number", "bad: (flag > 0) => (flag: Bool) -> Nat\n  bad flag = 0", false),
        ("Bytes needs an actual numeric measure", "bad: (b > 0) => (b: Bytes) -> Nat\n  bad b = 0", false),
        ("proof ordering without literals is invalid", "bad: (h > h) => (h: True) -> Nat\n  bad h = 0", false),
        ("proof arithmetic is invalid", "bad: (h + h > 0) => (h: True) -> Nat\n  bad h = 0", false),
    ] {
        let source = format!("import data/bytes\n{body}\nmain: Int\nmain = 0\n");
        let result = common::source_frontend::check_sources(&source, "signature-index-carriers.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {}\n{source}",
            result.as_ref().err().map(ToString::to_string).unwrap_or_else(|| "accepted".into()));
    }
}

#[test]
fn the_refined_former_needs_a_free_refined_binder() {
    // The `refined P T` former has no stated binder: its refined value is
    // the predicate's free name absent from the enclosing scope. A predicate
    // with no free name states nothing about the refined value.
    expect_err(
        "former-binder-free-constant",
        r#"
v: refined (3 < 5) Nat
v = 3

main: Int
main = 0
"#,
        &["must mention the refined binder"],
    );
    // The same through a signature: `i` is already a parameter, so it cannot
    // be the former's refined value either.
    expect_err(
        "former-binder-free-parameter",
        r#"
f: (i: Nat) -> refined (i < 5) Nat
f i = 0

main: Int
main = 0
"#,
        &["must mention the refined binder"],
    );
    // And through an alias whose own parameter is the only free name.
    expect_err(
        "former-alias-parameter",
        r#"
type Bad (i: Nat) = refined (i < 5) Nat

main: Int
main = 0
"#,
        &["must mention the refined binder"],
    );
    // The former still takes a free name absent from the enclosing scope, and
    // a predicate that names both the refined value and a parameter is fine
    // (`out` is the refined value, `n` the parameter).
    expect_checks(
        "former-free-binder",
        r#"
v: refined (0 <= z) Nat
v = 3

f: (n: Nat) -> refined (out == n) Nat
f n = n

main: Int
main = 0
"#,
    );
}

#[test]
fn a_nested_refined_former_in_an_alias_also_needs_a_free_binder() {
    // The alias check must recurse through every type former, not just the
    // right-hand side's own application spine: a former nested inside
    // `Option`, a tuple or a function arrow has no stated binder either, so a
    // predicate whose only free value name is an alias parameter would make
    // that parameter the refined value.
    for (name, declaration) in [
        (
            "nested-option-former",
            "type Bad (i: Nat) (n: Nat) = Option (refined (i < n) Nat)",
        ),
        (
            "nested-tuple-former",
            "type Bad (i: Nat) (n: Nat) = (refined (i < n) Nat, Nat)",
        ),
        (
            "nested-single-parameter",
            "type Bad (i: Nat) = Option (refined (i < 5) Nat)",
        ),
        (
            "nested-arrow-former",
            "type Bad (i: Nat) (n: Nat) = Nat -> refined (i < n) Nat",
        ),
    ] {
        expect_err(
            name,
            &format!("{declaration}\n\nmain: Int\nmain = 0\n"),
            &["must mention the refined binder"],
        );
    }
    // A former under a constraint is inspected too: the constraint's clauses
    // and its body are both recursed.
    for (name, declaration) in [
        (
            "constraint-former",
            "type Bad (i: Nat) = (i > 0) => refined (i < 5) Nat",
        ),
        (
            "constraint-nested-former",
            "type Bad (i: Nat) = (i > 0) => Option (refined (i < 5) Nat)",
        ),
    ] {
        expect_err(
            name,
            &format!("{declaration}\n\nmain: Int\nmain = 0\n"),
            &["must mention the refined binder"],
        );
    }
    // A binder the alias's own right-hand side scopes (a dependent arrow's
    // parameter) is not free for the former either: `k` is bound by the
    // arrow, `i` is an alias parameter, so the former has no free name.
    for (name, declaration) in [
        (
            "rhs-bound-arrow-former",
            "type Bad (i: Nat) = (k: Nat) -> refined (k < i) Nat",
        ),
        (
            "rhs-bound-nested-former",
            "type Bad (i: Nat) = (k: Nat) -> Option (refined (k < i) Nat)",
        ),
    ] {
        expect_err(
            name,
            &format!("{declaration}\n\nmain: Int\nmain = 0\n"),
            &["must mention the refined binder"],
        );
    }
    // A nested former whose predicate keeps a free name for itself is fine:
    // `out` is the refined value and `n` stays a parameter, whether the
    // former sits under a constraint, a tuple or a dependent arrow.
    expect_checks(
        "nested-former-free-binder",
        r#"
type At (n: Nat) = Option (refined (out == n) Nat)
type Pair (lo: Int) (hi: Int) a = (refined (lo <= x && x <= hi) a, Nat)
type Guarded (n: Nat) = (n >= 0) => refined (out == n) Nat
type Arrowed (n: Nat) = (k: Nat) -> refined (out == k) Nat
type GuardedOpt (n: Nat) = (n >= 0) => Option (refined (out == n) Nat)

v: At 3
v = Some 3
w: Pair 0 10 Nat
w = (1, 2)
g: (n: Nat) -> Guarded n
g n = n
a: (n: Nat) -> Arrowed n
a n k = k
o: (n: Nat) -> GuardedOpt n
o n = Some n

main: Int
main = 0
"#,
    );
}
