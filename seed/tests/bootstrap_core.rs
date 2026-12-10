//! The compiled Cinch elaborator retains the actual checked terms. Each
//! input is supplied after compilation, preventing constant evaluation of
//! the test source from substituting for the runtime frontend.
mod common;

#[test]
fn typed_terms_retain_instantiation_patterns_and_polymorphic_scope() {
    let dir = common::project("typed_core", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/type.cinch", include_str!("../../compiler/cinch/type.cinch")),
        ("cinch/core.cinch", include_str!("../../compiler/cinch/core.cinch")),
        ("cinch/dictionary.cinch", include_str!("../../compiler/cinch/dictionary.cinch")),
        ("cinch/infer.cinch", include_str!("../../compiler/cinch/infer.cinch")),
        ("cinch/nominal.cinch", include_str!("../../compiler/cinch/nominal.cinch")),
        ("cinch/parse.cinch", include_str!("../../compiler/cinch/parse.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Core.cinch")),
    ]);
    let exe = common::build_executable(&dir, "Main.cinch", "core").expect("build Cinch typed-core reader");
    let mut cases = vec![
        ("evidence", "main: Int\nmain = 0\n", None),
        ("data", "export Empty, Box, Wrap, main\ndata Empty a\ndata Box a\n  | Hide: a -> Box a\n  | Keep: Box a\ndata Wrap (f: Type -> Type) a\n  | Wrap: f a -> Wrap f a\nmain: Int\nmain = 0\n", None),
        ("shadow", "main: Int\nmain = let x = 1 in (\\x -> x) x\n", None),
        ("as", "keep: (Int, Bool) -> (Int, Bool)\nkeep whole@(x, flag) = whole\nmain: Int\nmain = 0\n", None),
        ("rejected", "bad: (Int, Bool) -> (Int, Bool)\nbad whole@(whole, flag) = whole\nmain: Int\nmain = 0\n", Some("duplicate pattern binder")),
        ("rejected", "bad: (Int, Bool) -> (Int, Bool)\nbad (x, flag) as whole = whole\nmain: Int\nmain = 0\n", Some("declaration needs")),
        ("scope", "main: Int\nmain = 0\n", None),
        ("polymorphic", "identity: forall a. a -> a\nidentity x = x\nmain: Int\nmain = if identity True then identity 0 else 1\n", None),
        ("constructor", "data Box a\n  | Box: a -> Box a\nunbox: forall a. Box a -> a\nunbox (Box x) = x\nmain: Int\nmain = unbox (Box 0)\n", None),
        ("nested", "main: Int\nmain = let outer = \\x -> let local = \\y -> (x, y) in local in case outer 7 True of (n, flag) -> if flag then n else 0\n", None),
        ("private", "ignore: forall a. a -> Int\nignore x = 0\nmain: Int\nmain = ignore (\\z -> z)\n", None),
        ("guard", "choose: Int -> Int\nchoose x | x > 0 = x\nchoose _ = 0\nmain: Int\nmain = choose 2\n", None),
        ("rejected", "main: Int\nmain = 0\nbad: forall a. a -> a\nbad x = 1\n", Some("type mismatch")),
        ("rejected", "data Choice\n  | First: Int -> Choice\n  | Second: Choice\nget: Choice -> Int\nget = \\(First x) -> x\nmain: Int\nmain = 0\n", Some("non-exhaustive")),
        ("rejected", "main: Int\nmain = (\\x x -> x) 1 2\n", Some("duplicate pattern binder")),
        ("and", "identity: forall a. a -> a\nidentity x = x\nmain: Int\nmain = if False && identity True then 0 else 1\n", None),
        ("or", "identity: forall a. a -> a\nidentity x = x\nmain: Int\nmain = if True || identity False then 0 else 1\n", None),
        ("rejected", "main: Int\nmain = if 1 && True then 0 else 1\n", Some("type mismatch")),
        ("bodies", "duplicate: forall a. (copier: Copy a) => a -> (a, a)\nduplicate x = (x, x)\ncloneInt: Int -> (Int, Int)\ncloneInt x = duplicate x\nmain: Int\nmain = 0\n", None),
        ("bodies", "data Box a\n  | Box: a -> Box a\nunbox: forall a. Box a -> a\nunbox (Box x) = x\nmain: Int\nmain = let b = Box 1 in case unbox b of n -> if n > 0 then n else 0\n", None),
    ];
    // Bigger than an individual compiler module, with fresh inference cells
    // in every body. The source is still supplied only after compilation.
    let mut many = String::from("main: Int\nmain = 0\n");
    for index in 0..1500 {
        many.push_str(&format!("  f{index}: Int -> Int\n  f{index} x = x + 0\n"));
    }
    cases.push(("many", many.as_str(), None));
    cases.push(("bodies", many.as_str(), None));
    for (index, (mode, source, diagnostic)) in cases.into_iter().enumerate() {
        std::fs::write(dir.join("case.txt"), mode).unwrap();
        std::fs::write(dir.join("source.cinch"), source).unwrap();
        let output = std::process::Command::new(&exe).current_dir(&dir).output().expect("run typed-core reader");
        let report = common::read_output(&dir, "core-report.txt");
        assert_eq!(output.status.code(), Some(0), "core case {index} ({mode}); project {}\n{source}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&output.stderr));
        if let Some(message) = diagnostic {
            assert!(report.contains(message), "case {index} must refuse with {message}: {report}");
        } else {
            assert!(report.is_empty(), "case {index}: {report}");
        }
    }
    common::cleanup(&dir);
}
