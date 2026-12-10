//! Source handler checks executed by the compiled Cinch elaborator.
//! The pinned Native reference has separate known limitations: type-parameter
//! labels and explicit Region syntax, and accepts some continuation aliases.
//! No aggregate Native/Cinch parity claim is made by this test.
//! Source effect declarations retain checked owner labels and operation slots.
mod common;
#[test]
fn source_handlers_preserve_declarations_effects_and_resumptions() {
    let dir = common::project("source_handlers", &[
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.SourceEffects.cinch")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "source-handlers").expect("build actual Cinch source effect checker");
    for (name, body, wanted) in [
        ("cannot erase a different region", "effect State (r: Region)\n    get: [State r] Int\n  run: forall (r: Region) (s: Region). ( [State s] Int) -> Unit -> Int\n  run action u = handle action u with (handler State r\n    return x -> x\n    get ignored resume k -> k 1)", 4),
        ("hidden operation through function", "effect Signal\n    signal: [Signal] Int\n  hidden: [Signal] Int\n  hidden = signal\n  run: Unit -> Int\n  run = handle hidden with (handler Signal\n    return x -> x\n    signal ignored resume k -> k 1)", 0),
        ("non-tail hidden operation through function", "effect Signal\n    signal: [Signal] Int\n  hidden: [Signal] Int\n  hidden = signal\n  run: Unit -> Int\n  run = handle hidden with (handler Signal\n    return x -> x\n    signal ignored resume k -> k 1 + 1)", 4),
        ("polymorphic result cannot specialize", "effect Magic\n    magic: forall a. [Magic] a\n  run: Unit -> Int\n  run u = handle (if magic u then 1 else 2) with (handler Magic\n    return x -> x\n    magic ignored resume k -> k (123: Int))", 4),
        ("handle and resume", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> k 1)", 0),
        ("abort operation", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> 7)", 0),
        ("first class handler value", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = let h = (handler Signal\n    return x -> x\n    signal u resume k -> k 1) in handle signal u with h", 0),
        ("resume once in each branch", "effect Signal\n    signal: [Signal] Int\n  run: Bool -> Int\n  run choose = handle signal () with (handler Signal\n    return x -> x\n    signal u resume k -> if choose then k 1 else k 2)", 0),
        ("resume twice", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> let x = k 1 in k x)", 4),
        ("resume escapes", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> let saved = k in saved 1)", 4),
        ("wrong resume argument", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> k ())", 4),
        ("missing operation", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x)", 4),
        ("duplicate operation", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> k 1\n    signal u resume k -> k 2)", 4),
        ("too many operation patterns", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u extra resume k -> k 1)", 4),
        ("too few operation patterns", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal resume k -> k 1)", 4),
        ("handle expects handler", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with 0", 4),
        ("preserve unrelated effects", "effect Signal\n    signal: [Signal] Int\n  effect Other\n    outside: [Other] Int\n  run: [Other] Int\n  run = handle (signal + outside) with (handler Signal\n    return x -> x\n    signal resume k -> k 1)", 0),
        ("cannot erase unrelated effect", "effect Signal\n    signal: [Signal] Int\n  effect Other\n    outside: [Other] Int\n  run: Unit -> Int\n  run u = handle (signal u + outside u) with (handler Signal\n    return x -> x\n    signal u resume k -> k 1)", 4),
        ("preserve return clause effect", "effect Signal\n    signal: [Signal] Int\n  effect Other\n    outside: [Other] Int\n  run: [Other] Int\n  run = handle signal with (handler Signal\n    return x -> outside\n    signal resume k -> k 1)", 0),
        ("cannot erase return clause effect", "effect Signal\n    signal: [Signal] Int\n  effect Other\n    outside: [Other] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> outside u\n    signal u resume k -> k 1)", 4),
        ("preserve operation clause effect", "effect Signal\n    signal: [Signal] Int\n  effect Other\n    outside: [Other] Int\n  run: [Other] Int\n  run = handle signal with (handler Signal\n    return x -> x\n    signal resume k -> let n = outside in k n)", 0),
        ("cannot erase operation clause effect", "effect Signal\n    signal: [Signal] Int\n  effect Other\n    outside: [Other] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> let n = outside u in k n)", 4),
        ("reperformed handled effect remains", "effect Signal\n    signal: [Signal] Int\n  run: [Signal] Int\n  run = handle signal with (handler Signal\n    return x -> x\n    signal resume k -> signal)", 0),
        ("cannot erase reperformed effect", "effect Signal\n    signal: [Signal] Int\n  run: Unit -> Int\n  run u = handle signal u with (handler Signal\n    return x -> x\n    signal u resume k -> signal u)", 4),
        ("polymorphic failure and note", "effect Parse\n    fail: forall a. Int -> [Parse] a\n    note: Int -> [Parse] Unit\n  run: Int -> Int\n  run n = handle fail n with (handler Parse\n    return x -> x\n    fail error resume k -> error\n    note error resume k -> k ())", 0),
        ("region parameter", "effect State (r: Region)\n    get: [State r] Int\n  run: forall (r: Region). Unit -> Int\n  run u = handle get u with (handler State r\n    return x -> x\n    get ignored resume k -> k 1)", 0),
        ("type parameter", "effect State a\n    put: a -> [State a] Unit\n  run: Int -> Unit\n  run n = handle put n with (handler State Int\n    return x -> x\n    put value resume k -> k ())", 0),
    ] {
        let source = format!("{body}\nmain: Int\nmain = 0\n");
        std::fs::write(dir.join("source.cinch"), &source).unwrap();
        let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
        let report = common::read_output(&dir, "effect-source-report.txt");
        assert_eq!(result.status.code(), Some(wanted), "{name}; project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
        println!("checked source effect case passed: {name}");
    }
    common::cleanup(&dir);
}
