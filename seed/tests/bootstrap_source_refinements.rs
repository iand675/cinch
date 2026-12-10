//! Refinement source is supplied after compilation; checked Core retains evidence.
mod common;

#[test]
fn source_refinements_check_actual_values_and_preserve_effects() {
    let dir = common::project("source_refinements", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceRefinements.cinch")),
    ]);
    let exe = common::build_refinement_checker(&dir, "source-refinements").expect("build the Cinch source refinement checker");
    let cases = [
        ("opaque cannot replace builtin Nat", "opaque type Nat :: Type", 4, "cannot redefine a builtin type"),
        ("opaque cannot replace builtin Scope", "opaque type Scope :: Type", 4, "cannot redefine a builtin type"),
        ("opaque abstract identity", "opaque type Handle a: Type\n  keep: forall a. Handle a -> Handle a\n  keep x = x", 0, ""),
        ("opaque carrier is not a literal", "opaque type Handle: Type\n  bad: Handle\n  bad = 0", 4, "type mismatch"),
        ("opaque carrier cannot justify empty case", "opaque type Handle: Type\n  bad: Handle -> Nat\n  bad h = case h of {}", 4, "non-exhaustive"),
        ("opaque identities remain distinct", "opaque type First: Type\n  opaque type Second: Type\n  bad: First -> Second\n  bad x = x", 4, "type mismatch"),
        ("opaque application checks parameter kind", "opaque type Handle a: Type\n  bad: Handle 0 -> Nat\n  bad h = 0", 4, "kind"),
        ("opaque value parameter", "opaque type Mark (n: Nat): Type\n  keep: forall (n: Nat). Mark n -> Mark n\n  keep x = x", 0, ""),
        ("opaque higher kind parameter", "opaque type Wrap (f: Type -> Type): Type\n  keep: forall (f: Type -> Type). Wrap f -> Wrap f\n  keep x = x", 0, ""),
        ("bare structural NonZero", "positive: { n: Nat | NonZero n }\n  positive = 1", 0, ""),
        ("parenthesized structural NonZero", "positive: { n: Nat | NonZero n }\n  positive = 1", 0, ""),
        ("bare structural NonZero signed", "negative: { n: Int | NonZero n }\n  negative = -1", 0, ""),
        ("bare NonZero cannot accept zero", "bad: { n: Nat | NonZero n }\n  bad = 0", 4, "refinement predicate is not established"),
        ("bare NonZero does not capture argument", "bad: (n: Nat) -> { n: Nat | NonZero n }\n  bad n = 0", 4, "refinement predicate is not established"),
        ("bare NonZero rejects Boolean carrier", "bad: { n: Bool | NonZero n }\n  bad = True", 4, "`NonZero` decides numeric values (`Nat`, `Int`, machine integers, `F32`, `F64`), not `Bool`"),
        ("certified refined argument dependent result", "below: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  use: { r: Nat | r < 3 }\n  use = below 3", 0, ""),
        ("certified argument witness survives result let", "below: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  use: { r: Nat | r < 3 }\n  use = let value = below 3 in value", 0, ""),
        ("certified argument result projects to carrier", "below: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  use: Nat\n  use = below 3", 0, ""),
        ("certified argument witness survives ordinary let", "below: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  use: Nat\n  use = let value = below 3 in value", 0, ""),
        ("certified argument cannot accept zero", "below: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  bad: Nat\n  bad = below 0", 4, "refinement predicate is not established"),
        ("certified argument retains call effect", "#[diverges]\nbelow: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  #[diverges]\n  use: { r: Nat | r < 3 }\n  use unit = below 3", 0, ""),
        ("certified argument cannot erase call effect", "#[diverges]\nbelow: (d: { n: Nat | n > 0 }) -> { out: Nat | out < d }\n  below d = 0\n  bad: Nat\n  bad = below 3", 4, "effect"),
        ("call result reversed bound", "under: (limit: Nat) -> { out: Nat | limit >= out }\n  under limit = 0\n  use: { r: Nat | r <= 4 }\n  use = under 4", 0, ""),
        ("call bound cannot strengthen from implementation", "under: (limit: Nat) -> { out: Nat | limit >= out }\n  under limit = 0\n  bad: { r: Nat | r < 4 }\n  bad = under 4", 4, "does not flow to the target"),
        ("call bound cannot use another argument identity", "under: (limit: Nat) -> { out: Nat | limit >= out }\n  under limit = 0\n  bad: (a: Nat) -> (b: Nat) -> { out: Nat | out <= a }\n  bad a b = under b", 4, "refinement predicate is not established"),
        ("effectful result weakening retains row", "#[diverges]\nnext: { r: Nat | r > 0 }\n  next unit = 1\n  #[diverges]\n  use: { out: Nat | out >= 0 }\n  use unit = next unit", 0, ""),
        ("effectful result weakening cannot erase row", "#[diverges]\nnext: { r: Nat | r > 0 }\n  next unit = 1\n  bad: Unit -> { out: Nat | out >= 0 }\n  bad unit = next unit", 4, "effect"),
        ("named refined parameter dependent result", "keep: (n: { r: Nat | r > 0 }) -> { out: Nat | out == n }\n  keep n = n", 0, ""),
        ("named refined parameter dependent call", "keep: (n: { r: Nat | r > 0 }) -> { out: Nat | out == n }\n  keep n = n\n  use: (m: { r: Nat | r > 0 }) -> { out: Nat | out == m }\n  use m = keep m", 0, ""),
        ("dependent arithmetic retains projection", "copy: (n: Nat) -> { out: Nat | out == n }\n  copy n = n\n  use: (m: { r: Nat | r > 0 }) -> { out: Nat | out == m + 1 }\n  use m = copy (m + 1)", 0, ""),
        ("dependent refined argument cannot borrow another identity", "bad: (n: { r: Nat | r > 0 }) -> (m: { r: Nat | r > 0 }) -> { out: Nat | out == n }\n  bad n m = m", 4, "refinement predicate is not established"),
        ("mixed Nat Int contract", "keep: (n < i) => (n: Nat) -> (i: Int) -> { out: Int | out > n }\n  keep n i = i", 0, ""),
        ("mixed Nat Int contract cannot strengthen", "bad: (n <= i) => (n: Nat) -> (i: Int) -> { out: Int | out > n }\n  bad n i = i", 4, "refinement predicate is not established"),
        ("fixed integer comparison contract", "keep: (n > 0) => (n: I64) -> { out: I64 | out > 0 }\n  keep n = n", 0, ""),
        ("fixed integer needs evidence", "bad: (n: I64) -> { out: I64 | out > 0 }\n  bad n = n", 4, "refinement predicate is not established"),
        ("fixed integer arithmetic needs result evidence", "bad: (n: I64) -> { out: I64 | out > n + 1 }\n  bad n = n", 4, "refinement predicate is not established"),
        ("type arithmetic is mathematical at the signed limit", "need: (n + 1 > n) => (n: I64) -> I64\n  need n = n\n  edge: I64\n  edge = need (9223372036854775807: I64)", 0, ""),
        ("type arithmetic cannot use wrapping at the signed limit", "need: (n + 1 <= n) => (n: I64) -> I64\n  need n = n\n  bad: I64\n  bad = need (9223372036854775807: I64)", 4, "precondition is not established"),
        ("generic result proof", "keep: forall a. a -> { out: a | True }\n  keep x = x", 0, ""),
        ("generic refined identity", "keep: forall a. { out: a | True } -> { out: a | True }\n  keep x = x", 0, ""),
        ("non-comparison point needs explicit projection", "bad: forall a. { out: a | True } -> a\n  bad x = x", 4, "type mismatch"),
        ("literal", "one: { r: Nat | r > 0 }\n  one = 1", 0, ""),
        ("integer literal", "one: { r: Int | r < 0 }\n  one = -1", 0, ""),
        ("global preserves result", "one: { r: Nat | r > 0 }\n  one = 1\n  use: { out: Nat | out > 0 }\n  use = one", 0, ""),
        ("global numeric projection", "one: { r: Nat | r > 0 }\n  one = 1\n  use: Nat\n  use = one", 0, ""),
        ("positive successor", "next: Nat -> { r: Nat | r > 0 }\n  next n = n + 1", 0, ""),
        ("branch evidence", "positive: Nat -> { r: Nat | r > 0 }\n  positive n = if n > 0 then n else 1", 0, ""),
        ("case branches", "choose: Bool -> { r: Nat | r > 0 }\n  choose flag = case flag of True -> 1; False -> 2", 0, ""),
        ("guard evidence", "positive: Int -> { r: Int | r > 0 }\n  positive n | n > 0 = n\n  positive _ = 1", 0, ""),
        ("let within expected result", "positive: Nat -> { r: Nat | r > 0 }\n  positive n = let one = (1: Nat) in one", 0, ""),
        ("local preserves refinement", "keep: { r: Nat | r > 0 } -> { out: Nat | out > 0 }\n  keep n = n", 0, ""),
        ("comparison weakening", "weaken: { r: Nat | r > 0 } -> { out: Nat | out >= 0 }\n  weaken n = n", 0, ""),
        ("numeric parameter projection", "plain: { r: Nat | r > 0 } -> Nat\n  plain n = n", 0, ""),
        ("refined arithmetic", "next: Nat -> { r: Nat | r > 0 }\n  next n = n + 1\n  previous: Nat -> Nat\n  previous n = let value = next n in value - 1", 0, ""),
        ("refined comparison", "positive: { r: Nat | r > 0 } -> Bool\n  positive n = n > 0", 0, ""),
        ("refined equality", "zero: { r: Nat | r > 0 } -> Bool\n  zero n = n == 0", 0, ""),
        ("higher order result", "apply: (Nat -> { r: Nat | r > 0 }) -> Nat -> { out: Nat | out > 0 }\n  apply f n = f n", 0, ""),
        ("declared assumption", "keep: (n > 0) => (n: Nat) -> { r: Nat | r > 0 }\n  keep n = n", 0, ""),
        ("dependent result", "next: (n: Nat) -> { r: Nat | r > n }\n  next n = n + 1", 0, ""),
        ("effectful caller retains row", "#[diverges]\nnext: { r: Nat | r > 0 }\n  next unit = 1\n  #[diverges]\n  use: Nat\n  use unit = next unit", 0, ""),
        ("own operator gives no mathematical fact", "infix 3 >\n  (>): Nat -> Nat -> Bool\n  (>) x y = True\n  bad: Nat -> { r: Nat | r > 0 }\n  bad n = if n > 0 then n else 1", 4, "refinement predicate is not established"),
        // A defined nullary index stays bound to its global even when the result is positive.
        ("global name is not a result binder", "zeroGlobal: Nat\n  zeroGlobal = 0\n  bad: { zeroGlobal: Nat | zeroGlobal > 0 }\n  bad = 1", 4, "checked-call Main.zeroGlobal"),
        ("argument name is not a result binder", "bad: (r: Nat) -> { out: Nat | r > 0 }\n  bad n = 1", 4, "refinement predicate is not established"),
        ("scalar annotation enters typed checking", "one: Int\n  one = (1: { r: Int | r > 0 })", 0, ""),
        ("annotation cannot erase failure", "bad: Int\n  bad = (0: { r: Int | r > 0 })", 4, "refinement predicate is not established"),
        ("ignored annotation stays strict", "bad: Int\n  bad = let ignored = (0: { r: Int | r > 0 }) in 0", 4, "refinement predicate is not established"),
        ("zero rejected", "bad: { r: Nat | r > 0 }\n  bad = 0", 4, "refinement predicate is not established"),
        ("negative rejected", "bad: { r: Int | r > 0 }\n  bad = -1", 4, "refinement predicate is not established"),
        ("unproved parameter", "bad: Nat -> { r: Nat | r > 0 }\n  bad n = n", 4, "refinement predicate is not established"),
        ("bad branch", "bad: Nat -> { r: Nat | r > 0 }\n  bad n = if n > 0 then n else 0", 4, "refinement predicate is not established"),
        ("wrong identity", "bad: Nat -> Nat -> { r: Nat | r > 0 }\n  bad n m = if m > 0 then n else 1", 4, "refinement predicate is not established"),
        ("shadowed identity", "bad: Nat -> { r: Nat | r > 0 }\n  bad n = if n > 0 then (let n = (0: Nat) in n) else 1", 4, "refinement predicate is not established"),
        ("branch cannot escape", "bad: Nat -> { r: Nat | r > 0 }\n  bad n = let ignored = if n > 0 then n else 1 in n", 4, "refinement predicate is not established"),
        ("unused false definition", "bad: { r: Nat | r > 0 }\n  bad = 0\n  safe: Nat\n  safe = 1", 4, "refinement predicate is not established"),
        ("strict argument", "need: { r: Nat | r > 0 } -> Nat\n  need n = n\n  bad: Nat\n  bad = let ignored = need 0 in 0", 4, "refinement predicate is not established"),
        ("weak cannot strengthen", "bad: { r: Nat | r >= 0 } -> { out: Nat | out > 0 }\n  bad n = n", 4, "refinement predicate is not established"),
        ("unproved float refinement rejected", "bad: F64 -> { r: F64 | r > 0 }\n  bad n = n", 4, "refinement predicate is not established"),
        ("ambiguous result names", "bad: { r: Nat | r > 0 && other > 1 }\n  bad = 2", 4, "more than one unbound value name"),
        ("unknown call stays opaque", "bad: { r: Nat | measure r > 0 }\n  bad = 1", 4, "index application has no actual defining total body declaration"),
        ("effect cannot erase", "#[diverges]\nnext: { r: Nat | r > 0 }\n  next unit = 1\n  bad: Unit -> Nat\n  bad unit = next unit", 4, "effect"),
    ];
    for (name, body, wanted, diagnostic) in cases {
        let source = format!("{body}\nmain: Int\nmain = 0\n");
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if wanted != 0 { assert!(report.contains(diagnostic) || (diagnostic == "refinement predicate is not established" && report.contains("does not flow to the target")), "{name}: expected {diagnostic}: {report}"); }
        else { assert!(report.is_empty(), "{name}: {report}"); }
    }
    // The monomorphic wrapper cannot be checked in a total-body retry that
    // omits its polymorphic callee. An independent body still proves its range.
    for (wrapper, upper, wanted) in [
        ("hidden n", 4, 0),
        ("hidden n", 9, 4),
        ("let temporary = hidden n in if n < 8 then temporary else 6", 4, 0),
        ("if n < 8 then hidden n else 6", 9, 4),
    ] {
        let source = format!(r#"hidden: forall a. a -> Nat
hidden value = 6
wrap: Nat -> Nat
wrap n = {wrapper}
bounds: Nat -> Nat
bounds n = if n < 128 then 1 else {upper}
use-bounds: Nat -> {{ out: Nat | out >= 1 && out <= 4 }}
use-bounds n = bounds n
main: Int
main = 0
"#);
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "refinement-report.txt");
        assert_eq!(output.status.code(), Some(wanted), "{source}\n{report}");
        if wanted == 0 {
            assert!(report.is_empty(), "{report}");
        } else {
            assert!(report.contains("undischarged refinement obligation"), "{report}");
        }
    }
    // The full closed kernel vocabulary must survive source checking. A
    // known label is still an effect: neither erasure nor a different label
    // can satisfy its caller's row, and unknown/unsaturated labels are refused.
    for effect in ["Diverge", "Blocking", "Global", "Fail", "Reentrant", "ThreadAffine"] {
        for (name, caller, wanted) in [
            ("propagated", format!("{{{effect}}}"), 0),
            ("erased", String::new(), 4),
            ("distinct", format!("{{{}}}", if effect == "Global" { "Blocking" } else { "Global" }), 4),
        ] {
            let source = format!("next: [{effect}] Int\nnext = 42\nuse: Unit ->{caller} Int\nuse unit = next unit\nmain: Int\nmain = 0\n");
            std::fs::write(dir.join("source.cinch"), &source).unwrap();
            let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
            let report = common::read_output(&dir, "refinement-report.txt");
            assert_eq!(output.status.code(), Some(wanted), "{effect} {name}: {source}\n{report}");
            if wanted == 0 { assert!(report.is_empty(), "{effect}: {report}"); }
            else { assert!(report.contains("effect"), "{effect} {name}: {report}"); }
        }
    }
    for label in ["Global Int"] {
        let source = format!("bad: [{label}] Int\nbad = 42\nmain: Int\nmain = 0\n");
        std::fs::write(dir.join("source.cinch"), source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        assert_eq!(output.status.code(), Some(4), "invalid effect {label}: {}", common::read_output(&dir, "refinement-report.txt"));
    }
    common::cleanup(&dir);
}
