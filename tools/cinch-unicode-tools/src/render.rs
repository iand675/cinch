use crate::{array, ensure, field, hex, int, jstr, object, read_json, string, strings, uint, Database, Json, Result};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

pub fn suffix(mut index: usize) -> String {
    let mut bytes=Vec::new(); index+=1;
    while index>0 {let digit=(index-1)%26;index=(index-1)/26;bytes.push(b'a'+digit as u8);}
    bytes.reverse();String::from_utf8(bytes).expect("ASCII suffix")
}
pub fn render_words(name: &str, bits: usize, values: &[u64]) -> Result<String> {
    ensure(!values.is_empty(),&format!("empty generated word table: {name}"))?;
    let prefix=format!("unicode-data-{name}");
    let mut out=format!("  -- | Read one immutable {name} entry; an out-of-range index returns zero.\n  {prefix} :: U32 -> U{bits}\n  {prefix} index = if lt-u32 index {} then\n    let page = wrapping-shr-u32 index 6 in\n    {prefix}-route page index\n    else 0\n\n  -- | Route a bounded {name} index without constructing a runtime table.\n  {prefix}-route :: U32 -> U32 -> U{bits}\n  {prefix}-route page index =\n",values.len());
    fn route(out:&mut String,prefix:&str,start:usize,end:usize,indent:usize) {
        let pad=" ".repeat(indent);
        if end-start==1 {writeln!(out,"{pad}let local = wrapping-sub-u32 index {} in\n{pad}{prefix}-page-{} local",start*64,suffix(start)).unwrap();}
        else {let mid=(start+end)/2;writeln!(out,"{pad}if lt-u32 page {mid} then").unwrap();route(out,prefix,start,mid,indent+2);writeln!(out,"{pad}else").unwrap();route(out,prefix,mid,end,indent+2);}
    }
    route(&mut out,&prefix,0,values.len().div_ceil(64),4);
    for (i,page) in values.chunks(64).enumerate() {
        let s=suffix(i);
        write!(out,"\n  -- | Immutable {name} page {i}; scalar cases permit constant-data lowering without vector spills.\n  {prefix}-page-{s} :: U32 -> U{bits}\n  {prefix}-page-{s} index = case index of\n").unwrap();
        for (index,value) in page.iter().enumerate() {writeln!(out,"    {index} -> {value}").unwrap();}
        out.push_str("    other -> 0\n");
    }
    Ok(out)
}
pub fn local_words(source: &str, class_only: bool) -> Result<String> {
    if source.contains("  table-add ::") {return Ok(source.to_owned());}
    let mut definitions=String::new();
    for (name,function) in [("add","wrapping-add-u32"),("sub","wrapping-sub-u32"),("and","bit-and-u32")] {
        write!(definitions,"  -- | Apply exact private 32-bit {name} semantics.\n  table-{name} :: U32 -> U32 -> U32\n  table-{name} a b = {function} a b\n\n").unwrap();
    }
    definitions.push_str("  -- | Shift a private 32-bit table word with wrapping machine shift semantics.\n  table-shr :: U32 -> U32 -> U32\n  table-shr a b = wrapping-shr-u32 a b\n\n");
    for (name,function) in [("lt","lt-u32"),("le","le-u32")] {write!(definitions,"  -- | Compare private unsigned table positions without allocating.\n  table-{name} :: U32 -> U32 -> Bool\n  table-{name} a b = {function} a b\n\n").unwrap();}
    let mut result=String::new();
    // A documentation line starts each generator definition group, as in the original transform.
    let mut starts=vec![0];
    if class_only { for (at,_) in source.match_indices("  -- |") { if at>0 && source.as_bytes()[at-1]==b'\n' {starts.push(at);} } }
    starts.push(source.len());
    for pair in starts.windows(2) {
        let mut chunk=source[pair[0]..pair[1]].to_owned();
        let name=chunk.lines().find_map(|line| {let rest=line.strip_prefix("  ")?;let (name,_)=rest.split_once(" ::")?;Some(name)});
        if !class_only || name.is_some_and(|n|n=="class-search" || n.starts_with("unicode-data-class")) {
            for (old,new) in [("wrapping-add-u32","table-add"),("wrapping-sub-u32","table-sub"),("wrapping-shr-u32","table-shr"),("bit-and-u32","table-and"),("lt-u32","table-lt"),("le-u32","table-le")] {chunk=chunk.replace(old,new);}
        }
        result.push_str(&chunk);
    }
    result=result.replace("let middle = table-shr (table-add low high) 1 in","let total = table-add low high in let middle = table-shr total 1 in")
        .replace("else class-search (table-add middle 1) high byte","else let next = table-add middle 1 in class-search next high byte")
        .replace("let index = class-search start (table-add start count) low in","let limit = table-add start count in let index = class-search start limit low in");
    let at=result.find("  -- | Number of complete preserved simple-case").ok_or("missing generated case-count insertion point")?;
    result.insert_str(at,&definitions); Ok(result)
}
pub fn generated_tables(database:&Database,inline_class_ops:bool) -> Result<String> {
    let exports=database.words.chunks(4).map(|rows|format!("  export {}",rows.iter().map(|(n,_,_)|format!("unicode-data-{n}")).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("\n");
    let counts=field(&database.manifest,"counts")?;
    let mut source=include_str!("../templates/tables.cinch.in").replace("__EXPORTS__",&exports)
        .replace("__CASE_COUNT__",&uint(field(counts,"case_ranges")?)?.to_string())
        .replace("__FOLD_COUNT__",&uint(field(counts,"fold_orbit")?)?.to_string())
        .replace("__TABLE_COUNT__",&uint(field(counts,"tables")?)?.to_string());
    source.push('\n');
    for (index,(name,bits,words)) in database.words.iter().enumerate() {if index>0 {source.push('\n');}source.push_str(&render_words(name,*bits,words)?);}
    if inline_class_ops {local_words(&source,true)} else {Ok(source)}
}
fn lookup(name:&str,entries:&BTreeMap<String,String>) -> String {
    let mut out=format!("  -- | Resolve one exact immutable {name} name without normalizing punctuation or case.\n  {name} :: String -> Option UnicodeRangeTable\n  {name} name =\n");
    fn tree(out:&mut String,rows:&[(&String,&String)],indent:usize) {
        let pad=" ".repeat(indent);
        if rows.is_empty() {writeln!(out,"{pad}None").unwrap();return;}
        let mid=rows.len()/2;let (key,value)=rows[mid];
        writeln!(out,"{pad}let order = string-compare name {} in\n{pad}if lt-i64 order 0 then",jstr(key)).unwrap();tree(out,&rows[..mid],indent+2);
        writeln!(out,"{pad}else if eq-i64 order 0 then unicode-builtin-range-table {value}\n{pad}else").unwrap();tree(out,&rows[mid+1..],indent+2);
    }
    tree(&mut out,&entries.iter().collect::<Vec<_>>(),4);out
}
fn literal_keys(name:&str,values:&[String]) -> String {
    let mut out=format!("  -- | Select a shared immutable {name} literal through bounded shallow pages.\n  {name}-key :: U32 -> String\n  {name}-key index =\n");
    for (i,_) in values.chunks(64).enumerate() {let prefix=if i==0 {"if"} else {"else if"};writeln!(out,"    {prefix} lt-u32 index {} then\n      let local = wrapping-sub-u32 index {} in {name}-keys-{} local",(i+1)*64,i*64,(b'a'+i as u8) as char).unwrap();}
    out.push_str("    else \"\"\n");
    for (i,page) in values.chunks(64).enumerate() {
        let s=(b'a'+i as u8) as char;write!(out,"\n  -- | One complete shallow page of immutable {name} key literals.\n  {name}-keys-{s} :: U32 -> String\n  {name}-keys-{s} index = case index of\n").unwrap();
        for (j,value) in page.iter().enumerate() {writeln!(out,"    {j} -> {}",jstr(value)).unwrap();}out.push_str("    other -> \"\"\n");
    }
    out
}
fn names(name:&str,values:&[String]) -> String {
    let n=values.len();
    let mut out=format!("  -- | Count the exact {name} catalog keys, including documented aliases.\n  {name}-count :: Nat\n  {name}-count = {n}\n\n  -- | Read one sorted immutable {name} key; invalid indices return None.\n  {name}-name :: Nat -> Option String\n  {name}-name index = if index < {n} then Some ({name}-key (wrapping-i64-to-u32 (nat-to-i64 index))) else None\n");
    out.push_str(&literal_keys(name,values));
    write!(out,"\n  -- | Collect the catalog keys in sorted order with bounded traversal stack.\n  {name}-names-from :: Nat -> List String -> List String\n  {name}-names-from count out = if count > 0 && count <= {n} then\n    let index = count - 1 in let key = {name}-key (wrapping-i64-to-u32 (nat-to-i64 index)) in\n    {name}-names-from index (Cons key out)\n    else out\n\n  -- | Observe every {name} key without exposing or copying range-table storage.\n  {name}-names :: Unit -> List String\n  {name}-names unit = {name}-names-from {n} Nil\n").unwrap();out
}
pub fn generated_names(data:&Json,layout:&Json) -> Result<String> {
    let ids=field(layout,"table_ids")?;let catalogs=field(data,"catalogs")?;
    let mut out=String::from("-- | Exact immutable Unicode 17.0.0 named table catalogs and aliases.\n-- Generated by tooling/generate_unicode_names.py. Original data provenance\n-- and licensing are preserved beside tooling/data/unicode17-tables.json.\n-- This String-facing catalog stays outside the numeric classification core.\nmodule Data.Unicode.Names where\n  import Data.Unicode.Range\n  import Data.Unicode.Tables\n  import Data.List\n  import Data.Machine\n  import Data.Nat\n  import Data.Option\n  import Data.String\n\n");
    let catalogs=[("unicode-category",field(catalogs,"Categories")?),("unicode-script",field(catalogs,"Scripts")?),("unicode-property",field(catalogs,"Properties")?),("unicode-fold-category",field(catalogs,"FoldCategory")?),("unicode-fold-script",field(catalogs,"FoldScript")?),("unicode-table",field(data,"exported_aliases")?)];
    for (name,_) in &catalogs {writeln!(out,"  export {name}, {name}-count, {name}-name, {name}-names").unwrap();}
    out.push_str("  export unicode-category-canonical, unicode-category-alias-count, unicode-category-alias-at\n  export unicode-category-of-code, unicode-script-of-code\n\n");
    for (name,entries) in catalogs {
        let entries=object(entries)?;let mut mapped=BTreeMap::new();for (key,target) in entries {mapped.insert(key.clone(),uint(field(ids,string(target)?)?)?.to_string());}
        out.push_str(&lookup(name,&mapped));out.push('\n');out.push_str(&names(name,&entries.keys().cloned().collect::<Vec<_>>()));out.push('\n');
    }
    let aliases=object(field(data,"category_aliases")?)?;
    out.push_str("  -- | Resolve an exact standard category alias to its canonical abbreviated name.\n  unicode-category-canonical :: String -> Option String\n  unicode-category-canonical name =\n");
    for (i,(key,value)) in aliases.iter().enumerate() {writeln!(out,"    {} name == {} then Some {}",if i==0 {"if"} else {"else if"},jstr(key),jstr(string(value)?)).unwrap();}
    write!(out,"    else None\n\n  -- | Number of immutable category-alias observations.\n  unicode-category-alias-count :: Nat\n  unicode-category-alias-count = {}\n\n  -- | Observe one sorted alias and its canonical category name; invalid indices return None.\n  unicode-category-alias-at :: Nat -> Option (String, String)\n  unicode-category-alias-at index =\n",aliases.len()).unwrap();
    for (i,(key,value)) in aliases.iter().enumerate() {writeln!(out,"    {} index == {i} then Some ({}, {})",if i==0 {"if"} else {"else if"},jstr(key),jstr(string(value)?)).unwrap();}out.push_str("    else None\n");
    for (name,field_name,expression,comment) in [("category","categories","wrapping-u64-to-u32 (bit-and-u64 word 31)","Observe the primary category, including Cs and Cn; values outside the Unicode code-point domain return None."),("script","scripts","wrapping-u64-to-u32 (bit-and-u64 (wrapping-shr-u64 word 5) 255)","Observe the primary script; values outside the code-point domain or without a named script return None.")] {
        let values=strings(field(layout,field_name)?)?;
        write!(out,"\n  -- | {comment}\n  unicode-{name}-of-code :: I32 -> Option String\n  unicode-{name}-of-code cp = if ge-i32 cp 0 && le-i32 cp 1114111 then\n    let raw = wrapping-i32-to-u32 cp in let word = unicode-data-class raw in\n    let index = {expression} in\n    if lt-u32 index {} then Some (primary-{name}-key index) else None\n    else None\n",values.len()).unwrap();
        out.push_str(&literal_keys(&format!("primary-{name}"),&values));
    }
    Ok(out)
}
fn fixture(root:&Path,name:&str) -> Result<Json> {read_json(&root.join("seed/tests/fixtures").join(name))}
fn template(root:&Path,name:&str) -> Result<String> {std::fs::read_to_string(root.join("seed/tests/fixtures").join(name)).map_err(|e|e.to_string())}
fn hashes(rows:&[Json],field_name:&str) -> Result<Vec<u64>> {rows.iter().map(|r|uint(field(r,field_name)?)).collect()}
pub fn rendered_utf8(root:&Path) -> Result<String> {
    let data=fixture(root,"utf8-vectors.json")?;let rows=array(field(&data,"rows")?)?;
    let mut fields=String::new();let mut offsets=Vec::new();
    for (i,row) in rows.iter().enumerate() {
        if i%64==0 {offsets.push(fields.len() as u64);}
        for key in ["input","replacement","repair","each"] {fields.push_str(string(field(row,key)?)?);fields.push('\0');}
        for b in uint(field(row,"hash")?)?.to_le_bytes() {write!(fields,"{b:02x}").unwrap();}fields.push('\0');
    }
    let words=[render_words("utf8-scalars",64,&hashes(array(field(&data,"scalar_chunks")?)?,"hash")?)?,render_words("utf8-pairs",64,&hashes(array(field(&data,"pair_chunks")?)?,"hash")?)?,render_words("utf8-offsets",32,&offsets)?].join("\n");
    Ok(template(root,"utf8-consumer.cinch.in")?.replace("__ROW_GROUPS__",&offsets.len().to_string()).replace("__ROWS__",&jstr(&fields).replace("\\u0000","\\u{0}")).replace("__EXPECTED__",&words))
}
pub fn text_literal(encoded:&str) -> Result<String> {
    let bytes=hex(encoded)?;let text=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;let mut out=String::from("\"");for c in text.chars() {write!(out,"\\u{{{:X}}}",c as u32).unwrap();}out.push('"');Ok(out)
}
fn arguments(row:&Json) -> Result<String> {
    ["first","first_width","last","last_width","count","full","valid"].iter().map(|key|{let v=field(row,key)?;Ok(match v {Json::Bool(true)=>"True".into(),Json::Bool(false)=>"False".into(),Json::Int(n)=>n.to_string(),_=>return Err("invalid text observation".into())})}).collect::<Result<Vec<_>>>().map(|v|v.join(" "))
}
pub fn text_groups(root:&Path) -> Result<Vec<String>> {
    let data=fixture(root,"utf8-text-vectors.json")?;let mut groups=(0..array(field(&data,"rows")?)?.len().div_ceil(16)).map(|i|format!("rows-{}",suffix(i))).collect::<Vec<_>>();
    for i in 0..array(field(&data,"long")?)?.len() {groups.push(format!("long-{}",suffix(i)));}Ok(groups)
}
pub fn rendered_utf8_text(root:&Path) -> Result<String> {
    let data=fixture(root,"utf8-text-vectors.json")?;let mut source=include_str!("../templates/utf8-text.cinch.in").to_owned();
    let mut groups=Vec::new();let mut checks=Vec::new();
    for row in array(field(&data,"rows")?)? {checks.push(format!("check {} {}",text_literal(string(field(row,"input")?)?)?,arguments(row)?));}
    for (i,batch) in checks.chunks(16).enumerate() {let name=format!("rows-{}",suffix(i));write!(source,"\n  -- | Check independent short-text rows and both conversion aliases.\n  {name} :: Unit -> Bool\n  {name} unit = all-checks [{}]\n",batch.join(", ")).unwrap();groups.push(name);}
    for (i,row) in array(field(&data,"long")?)?.iter().enumerate() {let name=format!("long-{}",suffix(i));write!(source,"\n  -- | Build large valid text at runtime and check its exact independent observations.\n  {name} :: Unit -> Bool\n  {name} unit = let text = string-repeat {} {} in check text {}\n",uint(field(row,"repeats")?)?,text_literal(string(field(row,"pattern")?)?)?,arguments(field(row,"observation")?)?).unwrap();groups.push(name);}
    source.push_str("\n  -- | Select one poisoned-memory fixture group, preserving the same public pipeline.\n  selected :: String -> Bool\n  selected name =\n");
    for (i,name) in groups.iter().enumerate() {writeln!(source,"    {} name == \"{name}\" then {name} ()",if i==0 {"if"} else {"else if"}).unwrap();}source.push_str("    else False\n");
    let mut calls=Vec::new();for (i,batch) in groups.chunks(8).enumerate() {let name=format!("block-{}",suffix(i));write!(source,"\n  -- | Check a shallow bounded batch of independent fixture groups.\n  {name} :: Unit -> Bool\n  {name} unit = all-checks [{}]\n",batch.iter().map(|g|format!("{g} ()")).collect::<Vec<_>>().join(", ")).unwrap();calls.push(format!("{name} ()"));}
    write!(source,"\n  -- | Check all rows normally or one exact group with poisoned frees.\n  main :: Unit ->{{IO r}} Int\n  main unit = with (io = newIO ()) in case process-args () of\n    Err error -> 2\n    Ok args -> case args of\n      Nil -> if all-checks [{}] then 0 else 1\n      Cons name Nil -> if selected name then 0 else 1\n      other -> 2\n",calls.join(", ")).unwrap();Ok(source)
}
pub fn rendered_utf8_span(root:&Path) -> Result<String> {
    let data=fixture(root,"utf8-span-vectors.json")?;let rows=array(field(&data,"rows")?)?;let mut fields=String::new();let mut offsets=Vec::new();
    for (i,row) in rows.iter().enumerate() {if i%8==0 {offsets.push(fields.len() as u64);}fields.push_str(string(field(row,"input")?)?);fields.push('\0');}
    let words=format!("{}\n{}",render_words("span-hashes",64,&hashes(rows,"hash")?)?,render_words("span-offsets",32,&offsets)?);
    Ok(template(root,"utf8-span-consumer.cinch.in")?.replace("__ROWS_COUNT__",&rows.len().to_string()).replace("__GROUPS__",&offsets.len().to_string()).replace("__INPUTS__",&jstr(&fields).replace("\\u0000","\\u{0}")).replace("__WORDS__",&words))
}
pub fn rendered_unicode_kernel(root:&Path) -> Result<String> {
    let data=fixture(root,"unicode-vectors.json")?;let rows=array(field(&data,"scalar_chunks")?)?;
    for row in rows {ensure(uint(field(row,"end")?)?-uint(field(row,"start")?)?==2048,"incorrect Unicode chunk width")?;}
    let words=[("numeric","numeric_hash"),("char","char_hash"),("metadata","metadata_hash")].iter().map(|(name,key)|render_words(&format!("expected-{name}"),64,&hashes(rows,key)?)).collect::<Result<Vec<_>>>()?.join("\n");
    Ok(template(root,"unicode-kernel-consumer.cinch.in")?.replace("__CHUNK_COUNT__",&rows.len().to_string()).replace("__EXPECTED__",&words))
}
fn hash_word(hash:&mut u64,value:u32) {for b in value.to_le_bytes() {*hash=(*hash^b as u64).wrapping_mul(1099511628211);}}
fn case_hash(rows:&Json) -> Result<u64> {let mut h=14695981039346656037;for row in array(rows)? {for value in array(row)? {hash_word(&mut h,int(value)? as u32);}}Ok(h)}
pub fn rendered_unicode_catalog(root:&Path) -> Result<String> {
    let data=fixture(root,"unicode-vectors.json")?;let exported=fixture(root,"unicode-catalog-vectors.json")?;
    let mut source=include_str!("../templates/unicode-catalog.cinch.in").to_owned();let mut checks=Vec::new();let mut counters=BTreeMap::new();
    for (rows,is_exported) in [(array(field(&data,"ranges")?)?,false),(array(field(&exported,"tables")?)?,true)] {
        for row in rows {
            let cat=if is_exported {"table"} else {string(field(row,"catalog")?)?};let counter=counters.entry(cat.to_owned()).or_insert(0);let index=*counter;*counter+=1;
            let kind=match cat {"category"=>0,"script"=>1,"property"=>2,"fold_category"=>3,"fold_script"=>4,"table"=>5,_=>return Err(format!("unknown catalog {cat}"))};
            let small=array(field(row,"r16")?)?;let wide=array(field(row,"r32")?)?;let latin=uint(field(row,"latin_offset")?)?;let mut h=14695981039346656037;
            for value in [small.len() as u32,wide.len() as u32,latin as u32] {hash_word(&mut h,value);}
            for span in small.iter().chain(wide) {for value in array(span)? {hash_word(&mut h,uint(value)? as u32);}}
            checks.push(format!("catalog-row {kind} {index} {} {} {} {latin} {h}",jstr(string(field(row,"name")?)?),small.len(),wide.len()));
        }
    }
    for (i,(alias,canonical)) in object(field(&data,"category_aliases")?)?.iter().enumerate() {let a=jstr(alias);let c=jstr(string(canonical)?);checks.push(format!("(case unicode-category-alias-at {i} of None -> False; Some pair -> case pair of (key,value) -> key == {a} && value == {c})"));checks.push(format!("(case unicode-category-canonical {a} of None -> False; Some actual -> actual == {c})"));}
    for (key,expression) in [("case_ranges","unicode-case-ranges ()"),("turkish_ranges","unicode-special-case-ranges unicode-turkish-case"),("azeri_ranges","unicode-special-case-ranges unicode-azeri-case")] {checks.push(format!("eq-u64 (cases-hash ({expression}) 14695981039346656037) {}",case_hash(field(&data,key)?)?));}
    let mut calls=Vec::new();for (i,batch) in checks.chunks(16).enumerate() {let name=format!("catalog-batch-{}",suffix(i));calls.push(format!("{name} ()"));write!(source,"  -- | Check a bounded batch of independent catalog/range/alias observations.\n  {name} :: Unit -> Bool\n  {name} unit = all-checks [{}]\n\n",batch.join(", ")).unwrap();}
    write!(source,"  -- | Complete exact current named-table observations and checked caller metadata.\n  main :: Int\n  main = if contracts () && all-checks [{}] then 0 else 1\n",calls.join(", ")).unwrap();Ok(source)
}
pub fn rendered_unicode_edges(root:&Path) -> Result<String> {
    let data=fixture(root,"unicode-vectors.json")?;let scalar=template(root,"unicode-kernel-consumer.cinch.in")?;
    let extract=|start:&str,end:&str| -> Result<&str> {let a=scalar.find(start).ok_or("missing kernel fixture start")?;let b=scalar.find(end).ok_or("missing kernel fixture end")?;Ok(&scalar[a..b])};
    let mut source=include_str!("../templates/unicode-edges-start.cinch.in").to_owned();source.push_str(extract("  -- | Turn one public predicate","  -- | Observe every public char classification")?);source.push_str(extract("  -- | Observe every byte of a U32","  -- | Observe every byte of a complete packed")?);source.push_str(include_str!("../templates/unicode-edges-end.cinch.in"));
    let mut checks=Vec::new();
    for row in array(field(&data,"numeric_edges")?)? {
        let input=int(field(row,"input")?)? as u32;let mut values=vec![input.to_string()];for v in array(field(row,"words")?)? {values.push(int(v)?.to_string());}checks.push(format!("numeric-edge {}",values.join(" ")));
        for pair in array(field(row,"selectors")?)? {let pair=array(pair)?;checks.push(format!("selector-edge {} {input} {}",int(&pair[0])? as u32,int(&pair[1])? as u32));}
    }
    for row in array(field(&data,"special")?)? {
        let name=string(field(row,"name")?)?;let kind=match name {"turkish"=>0,"azeri"=>1,"empty"=>2,"identity"=>3,"alternating"=>4,"custom"=>5,_=>return Err(format!("unknown locale {name}"))};
        let mut values=vec![kind.to_string()];for key in ["input","upper","lower","title"] {values.push((int(field(row,key)?)? as u32).to_string());}checks.push(format!("special-edge {}",values.join(" ")));
    }
    let mut calls=Vec::new();for (i,batch) in checks.chunks(16).enumerate() {let name=format!("edge-batch-{}",suffix(i));write!(source,"\n  -- | Check one shallow batch of independent public numeric/locale observations.\n  {name} :: Unit -> Bool\n  {name} unit = all-checks [{}]\n",batch.join(", ")).unwrap();calls.push(format!("{name} ()"));}
    write!(source,"\n  -- | Verify all independent boundary observations and checked refusal contracts.\n  main :: Int\n  main = if contracts () && eq-u64 (rule-hash 0 14695981039346656037) {} && all-checks [{}] then 0 else 1\n",case_hash(field(&data,"case_ranges")?)?,calls.join(", ")).unwrap();Ok(source)
}
