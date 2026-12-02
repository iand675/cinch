//! Source proof binders and applications are checked by compiled Cinch.
mod common;

#[test]
fn source_proofs_stay_erased_scoped_and_distinct_from_runtime_values() {
    let dir = common::project("source_proofs", &[
        ("Cinch.Parse.cinch", include_str!("../../compiler/Cinch.Parse.cinch")),
        ("Cinch.Check.cinch", include_str!("../../compiler/Cinch.Check.cinch")),
        ("Cinch.Infer.cinch", include_str!("../../compiler/Cinch.Infer.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceProofs.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-proofs").expect("build source proof checker");
    let take = "take :: forall (p :: Prop). (h :: p) -> Int\n  take h = 1\n  ";
    let cases = [
        ("named polymorphic proof", "", "take :: forall (p :: Prop). (h :: p) -> Int\n  take h = 1", true),
        ("unnamed proof arrow", "", "take :: forall (p :: Prop). p -> Int\n  take h = 1", true),
        ("wildcard erased evidence", "", "take :: forall (p :: Prop). (h :: p) -> Int\n  take _ = 1", true),
        ("forward actual proof", take, "forward :: forall (p :: Prop). (h :: p) -> Int\n  forward evidence = take evidence", true),
        ("proof lambda", take, "forward :: forall (p :: Prop). (h :: p) -> Int\n  forward = \\evidence -> take evidence", true),
        ("explicit truth domain", "", "take :: (h :: True) -> Int\n  take h = 1", true),
        ("erased call retains declared divergence", "take :: forall (p :: Prop). (h :: p) ->{Diverge} Int\n  take h = take h\n  ", "forward :: forall (p :: Prop). (h :: p) ->{Diverge} Int\n  forward h = take h", true),
        ("erased call cannot hide divergence", "take :: forall (p :: Prop). (h :: p) ->{Diverge} Int\n  take h = take h\n  ", "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad h = take h", false),
        ("different proposition", "not-p :: forall (p :: Prop). (h :: Not p) -> Int\n  not-p h = 1\n  ", "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad h = not-p h", false),
        ("literal is not proof", take, "bad :: Int\n  bad = take 1", false),
        ("runtime local is not proof", take, "bad :: Int -> Int\n  bad x = take x", false),
        ("computed operand cannot be erased", take, "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad h = take (let discarded = 1 in h)", false),
        ("proof cannot be an integer", "", "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad h = h", false),
        ("proof cannot be condition", "", "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad h = if h then 1 else 0", false),
        ("proof identity cannot be inspected", "", "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad True = 1", false),
        ("runtime shadow removes proof access", take, "bad :: forall (p :: Prop). (h :: p) -> Int\n  bad h = let h = 1 in take h", false),
        ("proof result needs total proof language", "", "bad :: forall (p :: Prop). (h :: p) -> p\n  bad h = h", false),
        ("proof cannot supply runtime index", "data At (n :: Int) where\n    Mark :: At n\n  ", "bad :: forall (p :: Prop). (h :: p) -> At h\n  bad h = Mark", false),
    ];
    for (name, prefix, body, accepted) in cases {
        let source = format!("module Main where\n  {prefix}{body}\n  main :: Int\n  main = 0\n");
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "source-proofs-report.txt");
        assert_eq!(output.status.code(), Some(if accepted {0} else {4}),
            "case {name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
    }
    common::cleanup(&dir);
}

#[test]
fn byte_comparison_evidence_keeps_its_observation_world() {
    use common::source_frontend::check_sources;
    let prefix = r#"module Main where
  import Data.Bytes (bytes-len, bytes-set, bytes-compare)
  keep :: (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  keep a b h = 1
  proof relay :: forall (p :: Prop). (h :: p) -> p
  proof relay h = h
"#;
    let cases = [
        ("current observation", "good :: (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  good a b h = keep a b h", true),
        ("current returned proof", "good :: (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  good a b h = keep a b (relay h)", true),
        ("direct store", "bad :: using (0 < bytes-len a) => (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  bad a b h = let changed = bytes-set a 0 1 in keep a b h", false),
        ("possible input alias", "bad :: using (0 < bytes-len c) => (a :: Bytes) -> (b :: Bytes) -> (c :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  bad a b c h = let changed = bytes-set c 0 1 in keep a b h", false),
        ("local alias", "bad :: using (0 < bytes-len a) => (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  bad a b h = let alias = a in let changed = bytes-set alias 0 1 in keep a b h", false),
        ("unknown mutable callback", "bad :: (touch :: Bytes -> Unit) -> (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  bad touch a b h = let changed = touch a in keep a b h", false),
        ("proof returned through callee", "bad :: using (0 < bytes-len a) => (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  bad a b h = let changed = bytes-set a 0 1 in keep a b (relay h)", false),
        ("proof let capture", "bad :: using (0 < bytes-len a) => (a :: Bytes) -> (b :: Bytes) -> (h :: Eq (bytes-compare a b) 0) -> Int
  bad a b h = let prior = relay h in let changed = bytes-set a 0 1 in keep a b prior", false),
    ];
    for (name, body, accepted) in cases {
        let source = format!("{prefix}  {body}\n  main :: Int\n  main = 0\n");
        let result = check_sources(&source, "byte-observation-world.cinch");
        assert_eq!(result.is_ok(), accepted, "{name}: {result:?}\n{source}");
    }
}
