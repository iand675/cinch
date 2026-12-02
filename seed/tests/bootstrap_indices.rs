//! Index binding and substitution run with identities supplied after compilation.
mod common;

#[test]
fn index_substitution_preserves_scope_and_binding_identity() {
    let dir = common::project(
        "indices",
        &[
            (
                "Cinch.Index.cinch",
                include_str!("../../compiler/Cinch.Index.cinch"),
            ),
            (
                "Main.cinch",
                include_str!("../../compiler/programs/Run.Indices.cinch"),
            ),
        ],
    );
    let exe =
        common::build(&dir, "Main.cinch", "indices").expect("build Cinch index substitutions");
    let run = |name: &str, input: &str, expected: i32| {
        std::fs::write(dir.join("case.txt"), input).unwrap();
        let output = std::process::Command::new(&exe)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected),
            "case {name}; project {}\n{}\n{}",
            dir.display(),
            common::read_output(&dir, "indices-report.txt"),
            String::from_utf8_lossy(&output.stderr)
        );
    };
    for nonce in [0, 1, 7, 20, 257, 4096] {
        run(
            &format!("nonce {nonce}"),
            &format!(r#"{{"mode":"selftest","nonce":{nonce}}}"#),
            0,
        );
    }
    // Complete terms and scopes are decoded only after the Cinch program
    // has been compiled. Neither its inputs nor the expected outcomes are
    // available to Cinch's compile-time evaluator.
    let packets = [
        (
            "same spelling, different identity",
            r#"{"mode":"equal","left":["bound",1,"x"],"right":["bound",2,"x"]}"#,
            4,
        ),
        (
            "same identity, different spelling",
            r#"{"mode":"equal","left":["bound",1,"x"],"right":["bound",1,"renamed"]}"#,
            0,
        ),
        (
            "alpha binders",
            r#"{"mode":"equal","left":["lambda",1,"x",["bound",1,"x"]],"right":["lambda",2,"y",["bound",2,"y"]]}"#,
            0,
        ),
        (
            "free versus bound",
            r#"{"mode":"equal","left":["lambda",1,"x",["bound",2,"y"]],"right":["lambda",2,"y",["bound",2,"y"]]}"#,
            4,
        ),
        (
            "nested binder correspondence",
            r#"{"mode":"equal","left":["lambda",1,"x",["lambda",2,"y",["bound",1,"x"]]],"right":["lambda",3,"z",["lambda",3,"z",["bound",3,"z"]]]}"#,
            4,
        ),
        (
            "global identity",
            r#"{"mode":"equal","left":["global","Left.f"],"right":["global","Right.f"]}"#,
            4,
        ),
        (
            "rigid is not bound",
            r#"{"mode":"equal","left":["rigid",1,"x",0],"right":["bound",1,"x"]}"#,
            4,
        ),
        (
            "rigid level",
            r#"{"mode":"equal","left":["rigid",1,"x",0],"right":["rigid",1,"x",1]}"#,
            4,
        ),
        (
            "simultaneous swap",
            r#"{"mode":"substitute","pairs":[[1,["bound",2,"y"]],[2,["bound",1,"x"]]],"term":["apply",["bound",1,"x"],["bound",2,"y"]],"result":["apply",["bound",2,"y"],["bound",1,"x"]]}"#,
            0,
        ),
        (
            "capture avoided",
            r#"{"mode":"substitute","pairs":[[1,["bound",2,"free"]]],"term":["lambda",2,"local",["add",["bound",1,"x"],["bound",2,"local"]]],"result":["lambda",3,"new",["add",["bound",2,"free"],["bound",3,"new"]]]}"#,
            0,
        ),
        (
            "captured result rejected",
            r#"{"mode":"substitute","pairs":[[1,["bound",2,"free"]]],"term":["lambda",2,"local",["add",["bound",1,"x"],["bound",2,"local"]]],"result":["lambda",2,"local",["add",["bound",2,"free"],["bound",2,"local"]]]}"#,
            4,
        ),
        (
            "shadowed replacement masked",
            r#"{"mode":"substitute","pairs":[[1,["int",7]]],"term":["lambda",1,"x",["bound",1,"x"]],"result":["lambda",3,"z",["bound",3,"z"]]}"#,
            0,
        ),
        (
            "meta replacement capture avoided",
            r#"{"mode":"substitute-metas","pairs":[[1,["bound",2,"free"]]],"term":["lambda",2,"local",["meta",1]],"result":["lambda",3,"new",["bound",2,"free"]]}"#,
            0,
        ),
        (
            "known scope",
            r#"{"mode":"scope","bound":[1],"rigid":[2],"globals":["Left.f"],"term":["apply",["global","Left.f"],["add",["bound",1,"x"],["rigid",2,"r",0]]]}"#,
            0,
        ),
        (
            "missing rigid scope",
            r#"{"mode":"scope","bound":[1,2],"rigid":[],"globals":[],"term":["rigid",2,"r",0]}"#,
            4,
        ),
        (
            "missing global scope",
            r#"{"mode":"scope","bound":[],"rigid":[],"globals":["Left.f"],"term":["global","Right.f"]}"#,
            4,
        ),
        (
            "unresolved meta",
            r#"{"mode":"scope","bound":[1],"rigid":[1],"globals":[],"term":["meta",1]}"#,
            4,
        ),
        (
            "negative identity",
            r#"{"mode":"equal","left":["bound",-1,"x"],"right":["bound",1,"x"]}"#,
            2,
        ),
        (
            "unknown term tag",
            r#"{"mode":"equal","left":["trust-me",1],"right":["int",1]}"#,
            2,
        ),
        (
            "large integer retained",
            r#"{"mode":"equal","left":["int",340282366920938463463374607431768211456],"right":["int",340282366920938463463374607431768211456]}"#,
            0,
        ),
        (
            "large integers do not wrap",
            r#"{"mode":"equal","left":["int",340282366920938463463374607431768211456],"right":["int",340282366920938463481821351505477763072]}"#,
            4,
        ),
        (
            "large binding identities stay distinct",
            r#"{"mode":"equal","left":["bound",340282366920938463463374607431768211456,"x"],"right":["bound",340282366920938463481821351505477763072,"x"]}"#,
            4,
        ),
        (
            "large identity capture avoidance",
            r#"{"mode":"substitute","pairs":[[340282366920938463463374607431768211456,["bound",340282366920938463481821351505477763072,"free"]]],"term":["lambda",340282366920938463481821351505477763072,"local",["bound",340282366920938463463374607431768211456,"x"]],"result":["lambda",1,"fresh",["bound",340282366920938463481821351505477763072,"free"]]}"#,
            0,
        ),
    ];
    for (name, input, expected) in packets {
        run(name, input, expected);
    }
    common::cleanup(&dir);
}

#[test]
fn checked_structural_products_replay_and_refuse_forged_graphs() {
    let dir = common::project(
        "structural_products",
        &[("Main.cinch", include_str!("../../compiler/programs/Run.StructuralAlpha.cinch"))],
    );
    let exe = common::build_executable(&dir, "Main.cinch", "structural-products")
        .expect("build the actual Cinch structural checker and evaluator");
    let output = std::process::Command::new(exe).current_dir(&dir).output().unwrap();
    assert_eq!(
        output.status.code(), Some(0),
        "structural alpha/product replay case failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr),
    );
    common::cleanup(&dir);
}

#[test]
fn checked_source_tuple_join_preserves_unbounded_reassembly() {
    use common::source_frontend::check_sources;

    let source = r#"module Main where
  append :: (xs :: List Bytes) -> (ys :: List Bytes) -> List Bytes
  append xs ys = case xs of
    Nil -> ys
    Cons x rest -> Cons x (append rest ys)

  pair :: (xs :: List Bytes) -> (ys :: List Bytes) -> (List Bytes, List Bytes)
  pair xs ys = (xs, ys)
  tuple-left :: (chunks :: (List Bytes, List Bytes)) -> List Bytes
  tuple-left chunks = case chunks of (xs, ys) -> xs
  tuple-right :: (chunks :: (List Bytes, List Bytes)) -> List Bytes
  tuple-right chunks = case chunks of (xs, ys) -> ys
  join :: (chunks :: (List Bytes, List Bytes)) -> List Bytes
  join chunks = case chunks of (xs, ys) -> append xs ys

  proof pair-left :: (xs :: List Bytes) -> (ys :: List Bytes) -> Eq (tuple-left (pair xs ys)) xs
  proof pair-left xs ys = refl
  proof pair-right :: (xs :: List Bytes) -> (ys :: List Bytes) -> Eq (tuple-right (pair xs ys)) ys
  proof pair-right xs ys = refl
  proof join-pair :: (xs :: List Bytes) -> (ys :: List Bytes) -> Eq (join (pair xs ys)) (append xs ys)
  proof join-pair xs ys = refl
  proof pair-constructor :: (xs :: List Bytes) -> (ys :: List Bytes) -> Eq (pair xs ys) (xs, ys)
  proof pair-constructor xs ys = refl

  proof append-assoc :: (xs :: List Bytes) -> (ys :: List Bytes) -> (zs :: List Bytes) ->
    Eq (append (append xs ys) zs) (append xs (append ys zs))
  proof append-assoc xs ys zs = case xs of
    Nil -> refl
    Cons x rest -> by rewrite [append-assoc rest ys zs]

  proof reassemble :: (xs :: List Bytes) -> (ys :: List Bytes) -> (zs :: List Bytes) ->
    Eq (join (pair (join (pair xs ys)) zs)) (join (pair xs (join (pair ys zs))))
  proof reassemble xs ys zs = append-assoc xs ys zs
  main :: Int
  main = 0
"#;
    if let Err(error) = check_sources(source, "<tuple-reassembly>") {
        panic!("actual unbounded tuple reassembly must check: {error}");
    }
    for (name, original, replacement) in [
        ("join-order", "join chunks = case chunks of (xs, ys) -> append xs ys",
            "join chunks = case chunks of (xs, ys) -> append ys xs"),
        ("pair-order", "pair xs ys = (xs, ys)", "pair xs ys = (ys, xs)"),
        ("projection", "tuple-left chunks = case chunks of (xs, ys) -> xs",
            "tuple-left chunks = case chunks of (xs, ys) -> ys"),
    ] {
        let changed = source.replace(original, replacement);
        let error = match check_sources(&changed, name) {
            Ok(_) => panic!("changed actual {name} implementation was accepted"),
            Err(error) => error.to_string(),
        };
        assert!(
            error.contains("proof") || error.contains("mismatch")
                || error.contains("could not") || error.contains("equality"),
            "expected a failed equality proof for {name}, got {error}",
        );
    }
}
