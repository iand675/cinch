//! Native replacements for test_unicode_tables.py and test_utf8_unicode_catalog.py.
use cinch_unicode_tools::{importer,model,read_json,render,root,Json};
use std::collections::HashSet;
use std::sync::LazyLock;
fn a(v:&Json)->&[Json] {v.as_array().unwrap()}
fn n(v:&Json)->u64 {v.as_u64().unwrap()}
fn s(v:&Json)->&str {v.as_str().unwrap()}
fn f<'a>(v:&'a Json,key:&str)->&'a Json {v.get(key).unwrap()}
fn facts()->&'static (Json,cinch_unicode_tools::Database) {
    static VALUE:LazyLock<(Json,cinch_unicode_tools::Database)>=LazyLock::new(||{let data=read_json(&root().join("tooling/data/unicode17-tables.json")).unwrap();let db=model(&data).unwrap();(data,db)});
    &VALUE
}
#[test]
fn source_snapshot_has_full_versioned_catalogs_and_license() {
    let (data,_)=facts();assert_eq!(s(f(data,"unicode_version")),"17.0.0");assert_eq!(s(f(data,"sdk_version")),"go1.27.4");assert_eq!(f(data,"tables").as_object().unwrap().len(),259);
    let catalogs=f(data,"catalogs");assert_eq!(catalogs.as_object().unwrap().len(),5);
    for (kind,count) in [("Categories",38),("Scripts",174),("Properties",39),("FoldCategory",6),("FoldScript",3)] {assert_eq!(f(catalogs,kind).as_object().unwrap().len(),count);}
    assert_eq!(f(data,"category_aliases").as_object().unwrap().len(),42);
    let license=std::fs::read_to_string(root().join("tooling/data/unicode17-BSD-LICENSE.txt")).unwrap();assert!(license.contains("Copyright 2009 The Go Authors."));assert!(license.contains("Redistributions of source code must retain"));
    for source in f(data,"sources").as_object().unwrap().values() {assert_eq!(s(f(source,"sha256")).len(),64);}
}
#[test]
fn literal_integer_parser_rejects_executable_expressions() {
    for (text,expected) in [("0x130 - 0x69",199),("-232",-232),("UpperLower",1114112),("+12",12),("(UpperLower - 3) + -2",1114107),("0b10 + 0o7 + 1_000",1009)] {assert_eq!(importer::integer(text).unwrap(),expected);}
    for text in ["True","False","2 * 3","1 / 2","f()","__import__(\"os\")","[1][0]","1 << 2","1.0","1e2","0x","01","1__2","1_","","(1","1)","UpperLower.foo"] {assert!(importer::integer(text).is_err(),"accepted {text}");}
}
#[test]
fn original_range_metadata_is_preserved() {
    let (data,db)=facts();let words=db.words("range-records");let info=db.words("table-info");let names=a(f(&db.manifest,"table_names"));assert_eq!(names.len(),259);assert_eq!(info.len(),259);
    for (index,name) in names.iter().enumerate() {
        let table=f(f(data,"tables"),s(name));let value=info[index];let start=(value&0xffffffff) as usize;let small=a(f(table,"r16"));let wide=a(f(table,"r32"));
        assert_eq!((value>>32)&1023,small.len() as u64);assert_eq!((value>>42)&1023,wide.len() as u64);assert_eq!(value>>52,n(f(table,"latin_offset")));
        for (offset,row) in small.iter().chain(wide).enumerate() {let word=words[start+offset];assert_eq!([word&2097151,(word>>21)&2097151,word>>42],a(row).iter().map(n).collect::<Vec<_>>().as_slice(),"table {} range {offset}",s(name));}
    }
}
#[test]
fn compact_pages_cover_the_complete_codepoint_domain() {
    let (_,db)=facts();let directory=db.words("class-directory");let runs=db.words("class-runs");let metadata=db.words("class-metadata");assert_eq!(directory.len(),0x110000/256);
    for &info in directory {let start=(info>>9) as usize;let count=(info&511) as usize;assert!(count>0 && count<=256);let page=&runs[start..start+count];assert_eq!(page.last().unwrap()&255,255);let ends=page.iter().map(|w|w&255).collect::<Vec<_>>();assert!(ends.windows(2).all(|v|v[0]<v[1]));assert!(page.iter().all(|w|(w>>8)<metadata.len() as u64));}
    assert!(metadata.len()<=65536);assert!(metadata.iter().all(|w|w&31<30));
}
#[test]
fn case_words_roundtrip_all_signed_deltas_and_fold_edges() {
    let (data,db)=facts();let expected=a(f(data,"case_ranges"));assert_eq!(db.words("case-bounds").len(),expected.len());assert_eq!(db.words("case-deltas").len(),expected.len());
    for ((&b,&d),row) in db.words("case-bounds").iter().zip(db.words("case-deltas")).zip(expected) {let actual=[(b&2097151) as i64,((b>>21)&2097151) as i64,(d&4194303) as i64-1114112,((d>>22)&4194303) as i64-1114112,(b>>42) as i64-1114112];assert_eq!(actual,a(row).iter().map(|v|v.as_i64().unwrap()).collect::<Vec<_>>().as_slice());}
    assert_eq!(db.words("fold-orbit").len(),a(f(data,"fold_orbit")).len());for (&packed,row) in db.words("fold-orbit").iter().zip(a(f(data,"fold_orbit"))) {assert_eq!([packed&2097151,packed>>21],a(row).iter().map(n).collect::<Vec<_>>().as_slice());}
    // The second packed case set must retain the original Turkic metadata too.
    for ((&b,&d),row) in db.words("turkic-bounds").iter().zip(db.words("turkic-deltas")).zip(a(f(f(data,"special_cases"),"Turkish"))) {assert_eq!([(b&2097151) as i64,((b>>21)&2097151) as i64,(d&4194303) as i64-1114112,((d>>22)&4194303) as i64-1114112,(b>>42) as i64-1114112],a(row).iter().map(|v|v.as_i64().unwrap()).collect::<Vec<_>>().as_slice());}
}
fn bounded_pages(source:&str) {
    assert!(!source.contains("extractelement"));for page in source.split("index = case index of").skip(1) {let body=page.split("\n  -- |").next().unwrap();let count=body.lines().filter(|line|line.split_whitespace().next().is_some_and(|s|!s.is_empty() && s.bytes().all(|b|b.is_ascii_digit()))).count();assert!(count<=64,"deep generated page: {count}");}
}
#[test]
fn generated_sources_are_fresh_and_every_case_page_is_shallow() {
    let (_,db)=facts();let source=render::generated_tables(db,true).unwrap();assert_eq!(source,std::fs::read_to_string(root().join("seed/prelude/Data/Unicode/Tables.cinch")).unwrap());
    assert!(!source.lines().any(|line|line.trim_start().starts_with("data ")));bounded_pages(&source);
    assert_eq!(db.manifest.to_pretty()+"\n",std::fs::read_to_string(root().join("tooling/data/unicode17-layout.json")).unwrap());
}
#[test]
fn generated_catalog_is_fresh() {
    let (data,db)=facts();assert_eq!(render::generated_names(data,&db.manifest).unwrap(),std::fs::read_to_string(root().join("seed/prelude/Data/Unicode/Names.cinch")).unwrap());
}
#[test]
fn complete_scalar_and_pair_chunks() {
    let data=read_json(&root().join("seed/tests/fixtures/utf8-vectors.json")).unwrap();assert_eq!(s(f(&data,"sdk_version")),"go1.27.4");
    for (field,count,width) in [("scalar_chunks",544,2048),("pair_chunks",256,256)] {let rows=a(f(&data,field));assert_eq!(rows.len(),count);for (i,row) in rows.iter().enumerate() {assert_eq!((n(f(row,"start")),n(f(row,"end"))),((i*width) as u64,((i+1)*width) as u64));assert!(f(row,"hash").as_u64().is_some());}}
}
#[test]
fn malformed_and_alignment_records() {
    let data=read_json(&root().join("seed/tests/fixtures/utf8-vectors.json")).unwrap();let rows=a(f(&data,"rows"));let inputs:HashSet<_>=rows.iter().map(|row|cinch_unicode_tools::hex(s(f(row,"input"))).unwrap()).collect();assert_eq!(inputs.len(),12773);
    for value in [&b""[..],&b"\x80"[..],&b"\xc0\x80\x80"[..],&b"\xed\xa0\x80"[..],&b"\xf4\x90\x80\x80"[..],&b"\xf0\x9f"[..],&b"\xf0\x9f\x98\x80"[..]] {assert!(inputs.contains(value));}
    let replacements:HashSet<_>=rows.iter().map(|r|cinch_unicode_tools::hex(s(f(r,"replacement"))).unwrap()).collect();assert!(replacements.contains(&b"\xff\0\x80"[..]));assert!(replacements.contains(&b""[..]));assert!(rows.iter().any(|r|f(r,"repair")!=f(r,"each")));
    for row in rows {for key in ["input","replacement","repair","each"] {cinch_unicode_tools::hex(s(f(row,key))).unwrap();}}
}
#[test]
fn checked_in_text_consumer_is_reproducible() {
    let data=read_json(&root().join("seed/tests/fixtures/utf8-text-vectors.json")).unwrap();assert_eq!(s(f(&data,"sdk_version")),"go1.27.4");assert_eq!((a(f(&data,"rows")).len(),a(f(&data,"long")).len()),(752,52));
    assert_eq!(render::rendered_utf8_text(&root()).unwrap(),std::fs::read_to_string(root().join("seed/tests/fixtures/utf8-text-consumer.cinch")).unwrap());
    let groups=render::text_groups(&root()).unwrap();assert_eq!(groups.len(),99);assert_eq!(groups.first().unwrap(),"rows-a");assert_eq!(groups.last().unwrap(),"long-az");
}
#[test]
fn rendered_pages_are_bounded() {
    let source=render::rendered_utf8(&root()).unwrap();assert!(!source.contains("__ROWS__"));assert!(!source.contains("__EXPECTED__"));bounded_pages(&source);
}
#[test]
fn importer_bounds_and_alias_literals_are_not_executed() {
    assert_eq!(importer::ranges("R16: []Range16{{0x41, 0x5a, 1}, {0x61, 0x7a, 1}}",16).unwrap(),vec![vec![65,90,1],vec![97,122,1]]);
    for body in ["R16: []Range16{{10, 9, 1}}","R16: []Range16{{0, 9, 0}}","R16: []Range16{{0, 10, 1}, {10, 11, 1}}","R16: []Range16{{65535, 65536, 1}}"] {assert!(importer::ranges(body,16).is_err());}
    assert_eq!(importer::case_ranges("{0x100, 0x101, d{UpperLower, UpperLower, UpperLower}}").unwrap(),vec![vec![256,257,1114112,1114112,1114112]]);
    assert!(importer::case_ranges("{0x100, 0x101, d{UpperLower, 0, UpperLower}}").is_err());assert!(importer::block("var x = []T{{1}","var x =").is_err());
}
#[test]
fn scalar_word_formatter_boundary_routing() {
    let source=render::render_words("test",32,&(0..65).collect::<Vec<_>>()).unwrap();assert!(source.contains("if lt-u32 page 1 then"));assert!(source.contains("let local = wrapping-sub-u32 index 64 in\n      unicode-data-test-page-b local"));bounded_pages(&source);
    assert!(render::render_words("empty",64,&[]).is_err());assert_eq!(render::suffix(0),"a");assert_eq!(render::suffix(25),"z");assert_eq!(render::suffix(26),"aa");assert_eq!(render::suffix(701),"zz");assert_eq!(render::suffix(702),"aaa");
}
