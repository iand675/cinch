//! Pinned Go Unicode factual-table reader. The small integer grammar never executes source.
use crate::{ensure, jnums, Json, Result};
use cinch_bootstrap::{json,sha256};
use std::collections::{BTreeMap,HashSet};
use std::path::Path;

pub fn integer(expression:&str) -> Result<i64> {
    struct Parser<'a> { s:&'a [u8], at:usize }
    impl Parser<'_> {
        fn ws(&mut self) {while self.at<self.s.len() && self.s[self.at].is_ascii_whitespace() {self.at+=1;}}
        fn sum(&mut self)->Result<i64> {let mut v=self.unary()?;loop {self.ws();let op=self.s.get(self.at).copied();if op!=Some(b'+') && op!=Some(b'-') {return Ok(v);}self.at+=1;let rhs=self.unary()?;v=if op==Some(b'+') {v.checked_add(rhs)} else {v.checked_sub(rhs)}.ok_or("integer overflow")?;}}
        fn unary(&mut self)->Result<i64> {self.ws();match self.s.get(self.at) {Some(b'+')=>{self.at+=1;self.unary()},Some(b'-')=>{self.at+=1;self.unary()?.checked_neg().ok_or_else(||"integer overflow".into())},Some(b'(')=>{self.at+=1;let value=self.sum()?;self.ws();ensure(self.s.get(self.at)==Some(&b')'),"unbalanced table integer")?;self.at+=1;Ok(value)},_=>self.literal()}}
        fn literal(&mut self)->Result<i64> {
            self.ws();let start=self.at;while self.at<self.s.len() && (self.s[self.at].is_ascii_alphanumeric() || self.s[self.at]==b'_') {self.at+=1;}
            let token=std::str::from_utf8(&self.s[start..self.at]).map_err(|e|e.to_string())?;
            if token=="UpperLower" {return Ok(0x110000);}
            ensure(!token.is_empty(),"missing table integer")?;
            let (base,digits)=if token.starts_with("0x") || token.starts_with("0X") {(16,&token[2..])} else if token.starts_with("0b") || token.starts_with("0B") {(2,&token[2..])} else if token.starts_with("0o") || token.starts_with("0O") {(8,&token[2..])} else {(10,token)};
            ensure(!digits.is_empty() && !digits.ends_with('_') && !digits.contains("__") && (!digits.starts_with('_') || base!=10),"invalid integer literal")?;
            let clean=digits.replace('_',"");
            ensure(!clean.is_empty() && clean.chars().all(|c| c.to_digit(base).is_some()),"unsupported table integer")?;
            ensure(base!=10 || !clean.starts_with('0') || clean.chars().all(|c|c=='0'),"invalid decimal integer literal")?;
            i64::from_str_radix(&clean,base).map_err(|e|e.to_string())
        }
    }
    let mut p=Parser{s:expression.trim().as_bytes(),at:0};let n=p.sum()?;p.ws();ensure(p.at==p.s.len(),&format!("unsupported table integer: {expression}"))?;Ok(n)
}
/// Return the balanced factual literal after an exact declaration (not a regex).
pub fn block<'a>(source:&'a str,declaration:&str) -> Result<&'a str> {
    let start=source.lines().scan(0,|offset,line|{let at=*offset;*offset+=line.len()+1;Some((at,line))}).find(|(_,line)|line.starts_with(declaration)).map(|(at,_)|at).ok_or_else(||format!("missing table block: {declaration}"))?;
    balanced(&source[start..]).map(|(_,body)|body)
}
fn balanced(source:&str) -> Result<(usize,&str)> {
    let start=source.find('{').ok_or("missing literal opening brace")?;let mut depth=1;
    for (i,b) in source.bytes().enumerate().skip(start+1) {match b {b'{'=>depth+=1,b'}'=>{depth-=1;if depth==0 {return Ok((i+1,&source[start+1..i]));}},_=>{}}}
    Err("unbalanced table block".into())
}
fn rows(body:&str) -> Result<Vec<&str>> {
    let mut result=Vec::new();let mut rest=body;
    while let Some(at)=rest.find('{') {let (end,content)=balanced(&rest[at..])?;result.push(content);rest=&rest[at+end..];}Ok(result)
}
fn number_literal(s:&str) -> bool {
    let s=s.trim();if let Some(s)=s.strip_prefix("0x").or_else(||s.strip_prefix("0X")) {!s.is_empty() && s.bytes().all(|b|b.is_ascii_hexdigit())} else {!s.is_empty() && s.bytes().all(|b|b.is_ascii_digit())}
}
pub fn ranges(body:&str,width:u32) -> Result<Vec<Vec<i64>>> {
    let marker=format!("R{width}:");let Some(start)=body.find(&marker) else {return Ok(Vec::new());};
    let (_,content)=balanced(&body[start..])?;let mut result=Vec::new();let mut previous=-1;
    for row in rows(content)? {
        let fields:Vec<_>=row.split(',').map(str::trim).collect();
        if fields.len()!=3 || !fields.iter().all(|v|number_literal(v)) {continue;}
        let values=fields.iter().map(|v|integer(v)).collect::<Result<Vec<_>>>()?;
        ensure(previous<values[0] && values[0]<=values[1] && values[1]<=((1i64<<width)-1) && values[2]>0,"invalid or unordered range")?;
        previous=values[1];result.push(values);
    }
    Ok(result)
}
fn mapping(source:&str,name:&str,strings:bool) -> Result<BTreeMap<String,Json>> {
    let body=block(source,&format!("var {name} = map[string]"))?;let mut result=BTreeMap::new();
    for line in body.lines() {
        let line=line.trim();if !line.starts_with('"') {continue;}
        let Some((key,value))=line.split_once(':') else {continue;};
        let key=json::parse(key.trim()).map_err(|e|e.to_string())?;let key=key.as_str().ok_or("invalid mapping key")?;
        let value=value.split(',').next().ok_or("missing mapping value")?.trim();
        let value=if strings {json::parse(value).map_err(|e|e.to_string())?} else {ensure(identifier(value),"invalid table reference")?;Json::Str(value.into())};
        result.insert(key.to_owned(),value);
    }
    ensure(!result.is_empty(),&format!("empty name map: {name}"))?;Ok(result)
}
fn identifier(s:&str)->bool {let mut bytes=s.bytes();bytes.next().is_some_and(|b|b.is_ascii_alphabetic() || b==b'_') && bytes.all(|b|b.is_ascii_alphanumeric() || b==b'_')}
pub fn case_ranges(body:&str) -> Result<Vec<Vec<i64>>> {
    let mut result=Vec::new();let mut previous=-1;
    for row in rows(body)? {
        let Some((low,rest))=row.split_once(',') else {continue;};let Some((high,delta))=rest.split_once(',') else {continue;};
        if !number_literal(low) || !number_literal(high) {continue;}
        let (_,d)=balanced(delta)?;let values=d.split(',').map(integer).collect::<Result<Vec<_>>>()?;ensure(values.len()==3,"simple case entry must have three deltas")?;
        let low=integer(low)?;let high=integer(high)?;ensure(previous<low && low<=high && high<=0x10ffff,"invalid simple case bounds")?;
        ensure(!values.contains(&0x110000) || values.iter().all(|v|*v==0x110000),"partial alternating-case sentinel")?;
        previous=high;result.push(vec![low,high,values[0],values[1],values[2]]);
    }
    ensure(!result.is_empty(),"empty simple case table")?;Ok(result)
}
fn json_rows(rows:Vec<Vec<i64>>) -> Json {Json::Array(rows.into_iter().map(|r|Json::Array(r.into_iter().map(|n|Json::Int(n.into())).collect())).collect())}
pub fn snapshot(sdk:&Path) -> Result<Json> {
    let read=|name:&str|std::fs::read_to_string(sdk.join(name)).map_err(|e|format!("{name}: {e}"));
    let version=read("VERSION")?;let version=version.lines().next().ok_or("empty SDK VERSION")?;
    ensure(version=="go1.27.4","explicit SDK version review required; expected go1.27.4")?;
    let source=read("src/unicode/tables.go")?;let locale=read("src/unicode/casetables.go")?;
    let unicode=source.lines().find_map(|l|l.strip_prefix("const Version = ")).ok_or("missing Unicode version")?;
    let unicode=json::parse(unicode).map_err(|e|e.to_string())?;ensure(unicode.as_str()==Some("17.0.0"),"explicit Unicode version review required")?;
    let mut tables=BTreeMap::new();let mut aliases=BTreeMap::new();
    for line in source.lines() {
        if let Some(rest)=line.strip_prefix("var ") {if let Some((name,tail))=rest.split_once(" = ") {if identifier(name) && tail.starts_with("&RangeTable{") {
            let body=block(&source,&format!("var {name} = &RangeTable{{"))?;let small=ranges(body,16)?;let wide=ranges(body,32)?;
            let latin=body.lines().find_map(|l|l.trim().strip_prefix("LatinOffset:")).map(|v|integer(v.trim().trim_end_matches(','))).transpose()?.unwrap_or(0);
            ensure(latin>=0 && latin as usize<=small.len() && small[..latin as usize].iter().all(|r|r[1]<=255),&format!("inconsistent Latin-1 offset: {name}"))?;
            tables.insert(name.to_owned(),json::obj([("r16",json_rows(small)),("r32",json_rows(wide)),("latin_offset",Json::Int(latin.into()))]));
        }}}
        let line=line.split("//").next().unwrap_or("").trim();if let Some((name,target))=line.split_once('=') {let name=name.trim();let target=target.trim();if identifier(name) && name.as_bytes()[0].is_ascii_alphabetic() && identifier(target) {aliases.insert(name.to_owned(),target.to_owned());}}
    }
    let target=|name:&str|->Result<String>{let mut name=name;let mut seen=HashSet::new();while !tables.contains_key(name) {ensure(seen.insert(name),"range alias cycle")?;name=aliases.get(name).ok_or_else(||format!("unresolved range alias: {name}"))?;}Ok(name.to_owned())};
    let mut catalogs=BTreeMap::new();for name in ["Categories","Scripts","Properties","FoldCategory","FoldScript"] {let mut map=BTreeMap::new();for (key,value) in mapping(&source,name,false)? {map.insert(key,Json::Str(target(value.as_str().ok_or("invalid range alias")?)?));}catalogs.insert(name.to_owned(),Json::Object(map));}
    let mut exported=BTreeMap::new();for (name,value) in &aliases {if name.as_bytes()[0].is_ascii_uppercase() && (tables.contains_key(name)||tables.contains_key(value)) {exported.insert(name.clone(),Json::Str(target(name)?));}}
    let fold_body=block(&source,"var caseOrbit = []foldPair{")?;let mut orbit=Vec::new();let mut seen=HashSet::new();
    for row in rows(fold_body)? {let r=row.split(',').map(str::trim).collect::<Vec<_>>();if r.len()==2 && r.iter().all(|v|number_literal(v)) {let a=integer(r[0])?;let b=integer(r[1])?;ensure(seen.insert(a),"ambiguous fold-cycle data")?;orbit.push(vec![a,b]);}}
    let ascii_body=block(&source,"var asciiFold = [MaxASCII + 1]uint16{")?;let mut ascii=Vec::new();for line in ascii_body.lines() {let value=line.trim().split(',').next().unwrap_or("");if number_literal(value) {ascii.push(integer(value)? as u64);}}
    ensure(ascii.len()==128,"incomplete fold-cycle data")?;
    let locale=json_rows(case_ranges(block(&locale,"var _TurkishCase = SpecialCase{")?)?);
    let mut sources=BTreeMap::new();for path in ["src/unicode/tables.go","src/unicode/casetables.go","LICENSE","VERSION"] {let bytes=std::fs::read(sdk.join(path)).map_err(|e|e.to_string())?;sources.insert(path.to_owned(),json::obj([("sha256",Json::Str(sha256::digest(&bytes))),("url",Json::Str(format!("https://github.com/golang/go/blob/go1.27.4/{path}")))]));}
    Ok(json::obj([("schema",Json::Int(1)),("unicode_version",unicode),("sdk_version",Json::Str(version.into())),("sources",Json::Object(sources)),("license",Json::Str("unicode17-BSD-LICENSE.txt".into())),("tables",Json::Object(tables)),("catalogs",Json::Object(catalogs)),("category_aliases",Json::Object(mapping(&source,"CategoryAliases",true)?)),("exported_aliases",Json::Object(exported)),("case_ranges",json_rows(case_ranges(block(&source,"var _CaseRanges = []CaseRange{")?)?)),("ascii_fold",jnums(ascii)),("fold_orbit",json_rows(orbit)),("special_cases",json::obj([("Turkish",locale.clone()),("Azeri",locale)]))]))
}
