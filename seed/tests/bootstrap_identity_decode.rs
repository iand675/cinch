//! The object loader checks canonical spelling, while the exporter accepts escaped plain bytes.
mod common;

#[test]
fn global_identity_boundaries_and_utf8() {
    let empty = "!empty encoded defining identity|-";
    let invalid = "!invalid encoded defining identity|-";
    let cases = [
        ("i.A$2e$c3$a9$e2$86$92$f0$90$8d$88", "A.é→𐍈|A.é→𐍈"),
        ("m.A$2eB.f$2dg", "A.B.f-g|-"),
        ("i.$41", "A|-"),
        ("i.", "!empty encoded defining identity|"),
        ("m..x", empty),
        ("m.A.", empty),
        ("m.A", "!source defining identity has no member|-"),
        ("m.$ff.", invalid),
        ("m.A.a.b", invalid),
        ("m.$2.x", invalid),
        ("m.$c3.$a9", invalid),
        ("i.$c0$af", invalid),
        ("i.$ed$a0$80", invalid),
        ("i.$f4$90$80$80", invalid),
        ("i.$e2$86", invalid),
        ("i.$2E", invalid),
        ("i.é", invalid),
        ("i.a$", invalid),
        ("#effect.m.X.y", "X.y|-"),
        ("#kernel.ForeignIO", "IO|-"),
        ("main", "Main.main|-"),
    ];
    let rows = cases
        .iter()
        .map(|(name, _)| format!("inspect \"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let source = r#"module Main where
  import Cinch.ExportType (export-global)
  import Cinch.Nominal (raw-interface-global)
  import Data.String
  import Data.Path (path-from-string)
  import Effect.Fs (fs-write)

  inspect :: String -> String
  inspect name =
    let exported = (case export-global name of Ok text -> text; Err message -> string-concat "!" message) in
    let admitted = (case raw-interface-global name of Some text -> text; None -> "-") in
    string-concat-all [exported, "|", admitted, "\n"]

  report :: String
  report = string-concat-all [ROWS]
  main :: Unit ->{IO r} Int
  main u = with (io = newIO ()) in case fs-write (path-from-string "report.txt") (string-to-bytes report) of Ok done -> 0; Err error -> 1
"#
    .replace("ROWS", &rows);
    let dir = common::project(
        "identity_decode",
        &[
            ("Cinch.ExportType.cinch", include_str!("../../compiler/Cinch.ExportType.cinch")),
            ("Cinch.Nominal.cinch", include_str!("../../compiler/Cinch.Nominal.cinch")),
            ("Main.cinch", &source),
        ],
    );
    let exe = common::build_executable(&dir, "Main.cinch", "decode").expect("build identity readers");
    let run = std::process::Command::new(exe)
        .current_dir(&dir)
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let report = common::read_output(&dir, "report.txt");
    assert_eq!(report.lines().count(), cases.len());
    for ((name, expected), actual) in cases.iter().zip(report.lines()) {
        assert_eq!(*expected, actual, "decoding {name}");
    }
    common::cleanup(&dir);
}
