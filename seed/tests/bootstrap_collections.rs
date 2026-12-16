//! Collection literals use real FromList dictionaries and expected element types.
mod common;
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) }
    }
    out.push('"'); out
}
#[test]
fn compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries() {
    let dir = common::project("collection_consumer", &[
        ("cinch/ast.cinch", include_str!("../../compiler/cinch/ast.cinch")),
        ("cinch/report.cinch", include_str!("../../compiler/cinch/report.cinch")),
        ("cinch/check.cinch", include_str!("../../compiler/cinch/check.cinch")),
        ("cinch/resolve.cinch", include_str!("../../compiler/cinch/resolve.cinch")),
        ("cinch/builtin.cinch", include_str!("../../compiler/cinch/builtin.cinch")),
        ("cinch/contracts.cinch", include_str!("../../compiler/cinch/contracts.cinch")),
        ("cinch/load.cinch", include_str!("../../compiler/cinch/load.cinch")),
        ("cinch/interface.cinch", include_str!("../../compiler/cinch/interface.cinch")),
        ("cinch/inputs.cinch", include_str!("../../compiler/cinch/inputs.cinch")),
        ("Main.cinch", include_str!("../../compiler/programs/Run.Collections.cinch")),
    ]);

    let (_, interfaces) = cinch::driver::check_sources_ifaces(common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries"), "collection-base.cinch").unwrap();
    for (module, identity) in [
        ("Data.List", "Data.List.FromList_List"),
        ("Data.Bytes", "Data.Bytes.FromList_Bytes"),
        ("Data.Map", "Data.Map.FromMap_Map"),
        ("Data.HashMap", "Data.HashMap.FromMap_HashMap"),
        ("Data.Int", "Data.Int.Enum_Int"),
        ("Data.Nat", "Data.Nat.Enum_Nat"),
    ] {
        let iface = interfaces.iter().find(|i| i.module == module).unwrap();
        assert!(iface.exports.instances.iter().find(|i| i.id == identity).unwrap().resolved.is_some(), "actual {identity} factory must carry its complete defining scheme");
    }
    let mut rows = Vec::new();
    let folder = dir.join("interfaces"); std::fs::create_dir_all(&folder).unwrap();
    for iface in interfaces.iter().filter(|i| i.module != "Main") {
        let path = folder.join(format!("{}.cinchif", iface.module));
        std::fs::write(&path, iface.to_json()).unwrap();
        rows.push(format!("[{},{},{}]", quote(&iface.module), quote(&iface.iface_hash()), quote(&path.display().to_string())));
    }
    rows.sort();
    std::fs::write(dir.join("interfaces.json"), format!("{{\"schema\":1,\"interfaces\":[{}]}}", rows.join(","))).unwrap();
    let bag = common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_2");
    let choices = common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_3");
    let cases = vec![
        ("expected Int list", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_12").to_string(), true),
        ("expected Nat list", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_13").to_string(), true),
        ("negative Nat element", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_14").to_string(), false),
        ("machine byte collection", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_15").to_string(), true),
        ("out of range byte", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_16").to_string(), false),
        ("inferred default List Int", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_4").to_string(), true),
        ("polymorphic empty list", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_5").to_string(), true),
        ("generalized local empty list", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_17").to_string(), true),
        ("nested expected list", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_18").to_string(), true),
        ("tuple element expectation", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_19").to_string(), true),
        ("nested tuple element expectation", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_20").to_string(), true),
        ("constructor element expectation", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_6").to_string(), true),
        ("polymorphic application element", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_7").to_string(), true),
        ("incompatible element types", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_21").to_string(), false),
        ("custom container", format!("{bag}answer :: Bag\n  answer = [1, 2]"), true),
        ("ambiguous numeric element defaults Int", format!("{choices}bad :: Bag\n  bad = [1]"), false),
        ("custom container chooses Bool evidence", format!("{choices}answer :: Bag\n  answer = [True]"), true),
        ("application numeric ambiguity also defaults Int", format!("{choices}identity: forall a. a -> a\n  identity x = x\n  bad: Bag\n  bad = [identity 1]"), false),
        ("explicit Nat selects matching collection dictionary", format!("{choices}answer :: Bag\n  answer = [(1 :: Nat)]"), true),
        ("application preserves explicit element type", format!("{choices}identity: forall a. a -> a\n  identity x = x\n  answer: Bag\n  answer = [identity (1: Nat)]"), true),
        ("numeric ambiguity selects actual Int dictionary", format!("{choices}implicit instance BagInt: FromList Bag Int where\n    from-list items = Bag 2\n  answer: Bag\n  answer = [1]"), true),
        ("refined numeric element", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_22").to_string(), true),
        ("refined numeric element rejected", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_23").to_string(), false),
        ("empty custom container remains ambiguous", format!("{choices}bad :: Bag\n  bad = []"), false),
        ("lexical dictionary chooses differing element type", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_24").to_string(), true),
        ("lexical dictionary also determines inferred container", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_25").to_string(), true),
        ("lexical dictionary is not bypassed", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_26").to_string(), false),
        ("list pattern", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_27").to_string(), true),
        ("non exhaustive list pattern", "bad: List Nat -> Nat\n  bad [x] = x".to_string(), false),
        ("duplicate list pattern binding", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_8").to_string(), false),
        ("element effects are retained", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_9").to_string(), true),
        ("element effects cannot disappear", common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_10").to_string(), false),
    ];
    let mut requests = Vec::new();
    let mut oracle_errors = Vec::new();
    for (name, body, accepted) in cases {
        let source = common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_collections", "compiled_cinch_elaborates_collection_literals_and_preserves_actual_dictionaries_11"), &[("_n_body", &(body).to_string())]);
        let actual = cinch::driver::check_sources(&source, "native-collection-oracle.cinch");
        if actual.is_ok() != accepted { oracle_errors.push(format!("{name}: {}", actual.err().map_or("accepted".into(), |e| e.message))); }
        let element = if name == "numeric ambiguity selects actual Int dictionary" { "Int" } else if accepted && name.starts_with("lexical dictionary") { "Bool" } else { "" };
        requests.push(format!("{{\"name\":{},\"source\":{},\"element\":{},\"wanted\":{}}}", quote(name), quote(&source), quote(element), if accepted { 0 } else { 4 }));
    }
    assert!(oracle_errors.is_empty(), "Native oracle differences: {oracle_errors:#?}");
    std::fs::write(dir.join("cases.json"), format!("[{}]", requests.join(","))).unwrap();
    let exe = common::build(&dir, "Main.cinch", "collections").expect("compile independent Cinch collection elaborator");
    let result = std::process::Command::new(&exe).current_dir(&dir).output().unwrap();
    let report = common::read_output(&dir, "collection-report.txt");
    assert_eq!(result.status.code(), Some(0), "project {}\n{report}\n{}", dir.display(), String::from_utf8_lossy(&result.stderr));
    common::cleanup(&dir);
}
