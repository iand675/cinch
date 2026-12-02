//! Import real Go table syntax from a tiny independent SDK tree, including exact provenance.
use cinch_unicode_tools::{importer,Json};
use std::path::PathBuf;
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path=std::env::temp_dir().join(format!("cinch-unicode-import-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(path.join("src/unicode")).unwrap();Self(path)
    }
    fn write(&self,name:&str,text:&str) {std::fs::write(self.0.join(name),text).unwrap();}
}
impl Drop for Fixture {fn drop(&mut self) {let _=std::fs::remove_dir_all(&self.0);}}
fn source() -> String {
    let ascii=(0..128).map(|n|format!("\t{n},\n")).collect::<String>();
    format!("const Version = \"17.0.0\"\nvar _Lu = &RangeTable{{\n R16: []Range16{{{{0x0041, 0x005a, 1}}}},\n R32: []Range32{{{{0x10000, 0x10002, 2}}}},\n LatinOffset: 1,\n}}\nvar (\n Lu = _Lu // canonical alias\n Upper = Lu\n)\nvar Categories = map[string]*RangeTable{{\n \"Lu\": Lu,\n}}\nvar Scripts = map[string]*RangeTable{{\n \"Latin\": _Lu,\n}}\nvar Properties = map[string]*RangeTable{{\n \"Uppercase\": _Lu,\n}}\nvar FoldCategory = map[string]*RangeTable{{\n \"L\": _Lu,\n}}\nvar FoldScript = map[string]*RangeTable{{\n \"Latin\": _Lu,\n}}\nvar CategoryAliases = map[string]string{{\n \"Uppercase_Letter\": \"Lu\",\n}}\nvar _CaseRanges = []CaseRange{{\n {{0x41, 0x5a, d{{0, 32, 0}}}},\n {{0x100, 0x101, d{{UpperLower, UpperLower, UpperLower}}}},\n}}\nvar caseOrbit = []foldPair{{\n {{0x41, 0x61}},\n {{0x61, 0x41}},\n}}\nvar asciiFold = [MaxASCII + 1]uint16{{\n{ascii}}}\n")
}
fn sdk() -> Fixture {
    let fixture=Fixture::new();fixture.write("VERSION","go1.27.4\ntime reviewed\n");fixture.write("LICENSE","independent test license\n");fixture.write("src/unicode/tables.go",&source());fixture.write("src/unicode/casetables.go","var _TurkishCase = SpecialCase{\n {0x49, 0x49, d{0, 0x131 - 0x49, 0}},\n}\n");fixture
}
#[test]
fn pinned_sdk_import_preserves_facts_aliases_signed_expressions_and_source_hashes() {
    let fixture=sdk();let data=importer::snapshot(&fixture.0).unwrap();let table=data.get("tables").unwrap().get("_Lu").unwrap();
    assert_eq!(table.get("r16").unwrap().to_canonical(),"[[65,90,1]]");assert_eq!(table.get("r32").unwrap().to_canonical(),"[[65536,65538,2]]");assert_eq!(table.get("latin_offset").unwrap().as_u64(),Some(1));
    assert_eq!(data.get("catalogs").unwrap().get("Categories").unwrap().get_str("Lu"),Some("_Lu"));assert_eq!(data.get("exported_aliases").unwrap().get_str("Lu"),Some("_Lu"));
    assert!(data.get("exported_aliases").unwrap().get("Upper").is_none()); // Direct-source exported-alias admission is intentional.
    assert_eq!(data.get("case_ranges").unwrap().to_canonical(),"[[65,90,0,32,0],[256,257,1114112,1114112,1114112]]");
    assert_eq!(data.get("special_cases").unwrap().get("Turkish"),data.get("special_cases").unwrap().get("Azeri"));
    assert_eq!(data.get("special_cases").unwrap().get("Turkish").unwrap().to_canonical(),"[[73,73,0,232,0]]");
    for path in ["src/unicode/tables.go","src/unicode/casetables.go","LICENSE","VERSION"] {
        let meta=data.get("sources").unwrap().get(path).unwrap();assert_eq!(meta.get_str("sha256").unwrap(),cinch_bootstrap::sha256::digest(&std::fs::read(fixture.0.join(path)).unwrap()));assert_eq!(meta.get_str("url").unwrap(),format!("https://github.com/golang/go/blob/go1.27.4/{path}"));
    }
    assert_eq!(data.get("ascii_fold").unwrap().as_array().unwrap().len(),128);
    assert_eq!(data.get("category_aliases").unwrap().get_str("Uppercase_Letter"),Some("Lu"));assert_eq!(data.get("schema"),Some(&Json::Int(1)));
}
#[test]
fn import_rejects_unreviewed_editions_alias_cycles_and_incomplete_folds() {
    let fixture=sdk();fixture.write("VERSION","go1.28\n");assert!(importer::snapshot(&fixture.0).is_err());fixture.write("VERSION","go1.27.4\n");
    fixture.write("src/unicode/tables.go",&source().replace("17.0.0","18.0.0"));assert!(importer::snapshot(&fixture.0).is_err());
    fixture.write("src/unicode/tables.go",&source().replace("Lu = _Lu","Lu = Upper"));assert!(importer::snapshot(&fixture.0).is_err());
    fixture.write("src/unicode/tables.go",&source().replace("\t127,\n",""));assert!(importer::snapshot(&fixture.0).is_err());
    fixture.write("src/unicode/tables.go",&source().replace("{0x61, 0x41}","{0x41, 0x42}"));assert!(importer::snapshot(&fixture.0).is_err());
    fixture.write("src/unicode/tables.go",&source().replace("LatinOffset: 1","LatinOffset: 2"));assert!(importer::snapshot(&fixture.0).is_err());
}
