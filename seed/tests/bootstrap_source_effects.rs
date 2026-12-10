//! Source effect declarations retain checked owner labels and operation slots.
mod common;
#[test]
fn source_effect_declarations_and_calls_retain_checked_contracts() {
    let dir = common::project("source_effects", &[
        ("Cinch.Check.cinch", include_str!("../../compiler/Cinch.Check.cinch")),
        ("Cinch.Resolve.cinch", include_str!("../../compiler/Cinch.Resolve.cinch")),
        ("Cinch.Inputs.cinch", include_str!("../../compiler/Cinch.Inputs.cinch")),
        ("Cinch.Contracts.cinch", include_str!("../../compiler/Cinch.Contracts.cinch")),
        ("Cinch.Load.cinch", include_str!("../../compiler/Cinch.Load.cinch")),
        ("Cinch.Interface.cinch", include_str!("../../compiler/Cinch.Interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceEffects.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-effects").expect("build actual Cinch source effect checker");
    for (name, body, wanted) in [
        ("direct do named binding", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do { x <- 41; x + 1 }", 0),
        ("direct do layout", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do\n    x <- 41\n    x + 1", 0),
        ("direct do shadowing", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do { x <- 1; x <- x + 1; x }", 0),
        ("direct do effects retained", "effect Marker\n    marker: [Marker] Unit\n  value: [Marker] Int\n  value = do { marker; 42 }", 0),
        ("direct do effects cannot escape", "effect Marker\n    marker: [Marker] Unit\n  value: Unit -> Int\n  value u = do { marker u; 42 }", 4),
        ("blocking foreign effect cannot escape", r#"effect Marker
    marker: [Marker] Unit
  foreign import ccall "fix_block_inc" blockingInc: I64 -> [IO, Blocking] I64
  work: I64 -> [IO] I64
  work value = blockingInc value"#, 4),
        ("direct do pure let polymorphism", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do { let { identity x = x }; if identity True then identity 42 else 0 }", 0),
        ("direct do binding is monomorphic", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do { identity <- (\\x -> x); if identity True then identity 42 else 0 }", 4),
        ("direct do let remains pure", "effect Marker\n    marker: [Marker] Unit\n  value: [Marker] Int\n  value = do { let { ignored = marker }; 42 }", 4),
        ("direct do binding cannot escape scope", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = (do { x <- 41; x }) + x", 4),
        ("direct do refutable binding rejected", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do { True <- False; 42 }", 4),
        ("direct do must end in expression", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do { x <- 41 }", 4),
        ("direct do empty block rejected", "effect Marker\n    marker: [Marker] Unit\n  value: Int\n  value = do {}", 4),
        ("inferred open effect row", "call: forall e. ( [..e] Unit) -> [..e] Unit\n  call f = f ()", 0),
        ("explicit open effect row", "call: forall (e: Row). ( [..e] Unit) -> [..e] Unit\n  call f = f ()", 0),
        ("open effect row with labels", "effect Signal\n    signal: [Signal] Unit\n  call: forall e. ( [..e] Unit) -> [Signal, ..e] Unit\n  call f = do { signal (); f () }", 0),
        ("open effect row cannot erase tail", "call: forall e. ( [..e] Unit) -> Unit\n  call f = f ()", 4),
        ("open effect row cannot substitute identity", "call: forall e f. ( [..e] Unit) -> [..f] Unit\n  call f = f ()", 4),
        ("open effect row explicit Type refused", "call: forall (e: Type). ( [..e] Unit) -> [..e] Unit\n  call f = f ()", 4),
        ("open effect row explicit Region refused", "call: forall (e: Region). ( [..e] Unit) -> [..e] Unit\n  call f = f ()", 4),
        ("open effect row unbound refused", "call: ( [..e] Unit) -> [..e] Unit\n  call f = f ()", 4),
        ("open effect row conflicting type use refused", "call: forall e. e -> ( [..e] Unit) -> [..e] Unit\n  call x f = f ()", 4),
        ("open effect row cannot hide named effect", "effect Signal\n    signal: [Signal] Unit\n  call: forall e. ( [..e] Unit) -> [..e] Unit\n  call f = do { signal (); f () }", 4),
        ("simple operation", "effect Signal\n    signal: [Signal] Unit\n  call: [Signal] Unit\n  call = signal", 0),
        ("polymorphic parse operation", "effect Parse\n    fail: forall a. Int -> [Parse] a\n    note: Int -> [Parse] Unit\n  call: [Parse] Int\n  call = fail 1", 0),
        ("curried operation", "effect Log\n    log: Int -> [Log] Unit\n  call: [Log] Unit\n  call = log 1", 0),
        ("first class operation", "effect Signal\n    signal: [Signal] Unit\n  keep: ( [Signal] Unit) -> ( [Signal] Unit)\n  keep f = f\n  value: [Signal] Unit\n  value = keep signal", 0),
        ("two source effects", "effect A\n    a: [A] Unit\n  effect B\n    b: [B] Unit\n  call: [A, B] Unit\n  call = let ignored = a in b", 0),
        ("declared region parameter", "effect State (r: Region)\n    get: [State r] Int\n  call: forall (r: Region). [State r] Int\n  call = get", 0),
        ("effect and operation quantifiers", "effect State (r: Region)\n    get: forall a. a -> [State r] a\n  call: forall (r: Region). Int -> [State r] Int\n  call n = get n", 0),
        ("type parameter", "effect State a\n    put: a -> [State a] Unit\n  call: Int -> [State Int] Unit\n  call n = put n", 0),
        ("dependent operation result", "effect Need\n    need: (n: Nat) -> [Need] { out: Nat | out == n }\n  keep: (n: Nat) -> [Need] { out: Nat | out == n }\n  keep n = need n", 0),
        ("pure operation rejected", "effect Signal\n    signal: Unit -> Unit", 4),
        ("wrong owner label", "effect Signal\n    #[diverges]\n    signal: Unit", 4),
        ("extra operation effect", "effect Signal\n    #[diverges]\n    signal: [Signal] Unit", 4),
        ("row on earlier arrow", "effect Signal\n    signal: [Signal] Unit -> Unit", 4),
        ("operation cannot also be defined", "effect Signal\n    signal: [Signal] Unit\n  signal = u", 4),
        ("call cannot erase effect", "effect Signal\n    signal: [Signal] Unit\n  bad: Unit -> Unit\n  bad u = signal u", 4),
        ("effect is not a value type", "effect Signal\n    signal: [Signal] Unit\n  bad: Signal\n  bad = 0", 4),
        ("data is not an effect", "data Token\n    | Token: Token\n  effect Signal\n    | signal: [Token] Unit", 4),
        ("wrong region kind", "effect State (r: Region)\n    get: [State Int] Int", 4),
        ("duplicate operation quantifier", "effect State a\n    get: forall a. a -> [State a] a", 4),
        ("wrong region identity", "effect State (r: Region)\n    get: [State r] Int\n  bad: forall (r: Region) (s: Region). ( [State r] Int) -> [State s] Int\n  bad f = f", 4),
    ] {
        // This runner independently requires a retained source effect declaration.
        // Row-only callbacks still need that fixture invariant, even when pure.
        let body = if name.starts_with("inferred open") || name.starts_with("explicit open") || name.starts_with("open effect row") {
            format!("effect FixtureMarker\n    fixture-marker: [FixtureMarker] Unit\n  {body}")
        } else { body.to_owned() };
        let source = format!("{body}\nmain: Int\nmain = 0\n");
        if name.starts_with("direct do") || name.starts_with("inferred open") || name.starts_with("explicit open") || name.starts_with("open effect row") {
            let reference = cinch::driver::check_sources(&source, "native-direct-do-oracle.cinch");
            assert_eq!(reference.is_ok(), wanted == 0, "Native reference {name}: {reference:?}");
        }
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "effect-source-report.txt");
        assert_eq!(result.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        if name == "blocking foreign effect cannot escape" {
            assert!(report.contains("performed effects exceed the declared row") && report.contains("Blocking"), "{report}");
        }
        println!("checked source effect case passed: {name}");
    }
    common::cleanup(&dir);
}
