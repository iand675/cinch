use crate::{array, ensure, field, int, numbers, object, string, uint, Json, Result};
use std::collections::{BTreeMap, HashMap};
pub const MAX_CODE: usize = 0x10ffff;
pub const CASE_BIAS: i64 = 0x110000;
#[derive(Debug)]
pub struct Database { pub manifest: Json, pub words: Vec<(String, usize, Vec<u64>)> }
impl Database {
    pub fn words(&self, name: &str) -> &[u64] { &self.words.iter().find(|v| v.0==name).expect("known table").2 }
}
pub fn table_points(table: &Json, mut visit: impl FnMut(usize) -> Result<()>) -> Result<()> {
    for width in ["r16", "r32"] {
        for row in array(field(table,width)?)? {
            let r=array(row)?;
            ensure(r.len()==3,"invalid range record")?;
            let (low,high,stride)=(uint(&r[0])?,uint(&r[1])?,uint(&r[2])?);
            ensure(low<=high && high<=MAX_CODE as u64 && stride>0,"invalid range")?;
            for cp in (low..=high).step_by(stride as usize) { visit(cp as usize)?; }
        }
    }
    Ok(())
}
fn masks(name: &str, categories: &[String]) -> u64 {
    categories.iter().enumerate().filter(|(_,p)| p.as_str()==name || name.len()==1 && p.starts_with(name) || name=="LC" && ["Ll","Lt","Lu"].contains(&p.as_str())).fold(0,|v,(i,_)| v|1<<i)
}
fn case_words(rows: &Json) -> Result<(Vec<u64>,Vec<u64>)> {
    let mut bounds=Vec::new(); let mut deltas=Vec::new();
    for row in array(rows)? {
        let fields=array(row)?;
        ensure(fields.len()==5,"invalid case range record")?;
        let v=[int(&fields[0])?,int(&fields[1])?,int(&fields[2])?,int(&fields[3])?,int(&fields[4])?];
        ensure(v[0]>=0 && v[0]<=v[1] && v[1]<=MAX_CODE as i64,"invalid case bounds")?;
        ensure(v[2..].iter().all(|d| (0..1<<22).contains(&(d+CASE_BIAS))),"case delta overflow")?;
        bounds.push(v[0] as u64 | (v[1] as u64)<<21 | ((v[4]+CASE_BIAS) as u64)<<42);
        deltas.push((v[2]+CASE_BIAS) as u64 | ((v[3]+CASE_BIAS) as u64)<<22);
    }
    Ok((bounds,deltas))
}
pub fn model(data: &Json) -> Result<Database> {
    let tables=object(field(data,"tables")?)?; let catalogs=field(data,"catalogs")?;
    let category_map=object(field(catalogs,"Categories")?)?;
    let categories:Vec<String>=category_map.keys().filter(|n| n.len()==2 && *n!="LC").cloned().collect();
    let scripts:Vec<String>=object(field(catalogs,"Scripts")?)?.keys().cloned().collect();
    let properties:Vec<String>=object(field(catalogs,"Properties")?)?.keys().cloned().collect();
    let mut folds=Vec::new();
    for kind in ["FoldCategory","FoldScript"] { for name in object(field(catalogs,kind)?)?.keys() { folds.push((kind.to_owned(),name.clone())); } }
    ensure(categories.len()==30 && scripts.len()<=255 && properties.len()+folds.len()<=51,"class field overflow")?;
    let default=categories.iter().position(|s| s=="Cn").ok_or("missing Cn")? as u64 | 255<<5;
    let mut classes=vec![default;MAX_CODE+1]; let mut assigned=vec![false;MAX_CODE+1];
    let get_table=|kind:&str,name:&str| -> Result<&Json> {
        let target=string(field(field(catalogs,kind)?,name)?)?;
        tables.get(target).ok_or_else(|| format!("unknown table {target}"))
    };
    for (index,name) in categories.iter().enumerate() {
        table_points(get_table("Categories",name)?,|cp| { ensure(!assigned[cp],"overlapping general categories")?; assigned[cp]=true; classes[cp]=(classes[cp]&!31)|index as u64; Ok(()) })?;
    }
    ensure(assigned.iter().all(|v| *v),"general categories must partition the complete code-point domain")?;
    for (index,name) in scripts.iter().enumerate() { table_points(get_table("Scripts",name)?,|cp| {classes[cp]=(classes[cp]&!(255<<5))|(index as u64)<<5;Ok(())})?; }
    for (index,name) in properties.iter().enumerate() { table_points(get_table("Properties",name)?,|cp| {classes[cp]|=1<<(13+index);Ok(())})?; }
    for (index,(kind,name)) in folds.iter().enumerate() { table_points(get_table(kind,name)?,|cp| {classes[cp]|=1<<(13+properties.len()+index);Ok(())})?; }
    let mut metadata=vec![default]; let mut ids=HashMap::from([(default,0u64)]);
    let mut directory=Vec::new(); let mut runs=Vec::new(); let mut pages:HashMap<Vec<u64>,(usize,usize)>=HashMap::new();
    for page in classes.chunks_exact(256) {
        let mut encoded=Vec::new(); let mut previous=None;
        for (low,&value) in page.iter().enumerate() {
            let id=*ids.entry(value).or_insert_with(|| {let id=metadata.len() as u64;metadata.push(value);id});
            if previous!=Some(id) { if let Some(last)=encoded.last_mut() { *last|=(low-1) as u64; } encoded.push(id<<8); previous=Some(id); }
        }
        *encoded.last_mut().expect("nonempty class page")|=255;
        let (offset,count)=if let Some(&position)=pages.get(&encoded) {position} else {
            let position=(runs.len(),encoded.len());
            runs.extend_from_slice(&encoded);
            pages.insert(encoded,position);
            position
        };
        ensure(count<=256 && offset<1<<23,"class directory overflow")?; directory.push(((offset as u64)<<9)|count as u64);
    }
    ensure(metadata.len()<=65536 && runs.iter().all(|v| *v<1<<24),"class metadata overflow")?;
    let names:Vec<String>=tables.keys().cloned().collect(); let mut records=Vec::new(); let mut info=Vec::new(); let mut descriptors=Vec::new();
    for name in &names {
        let table=&tables[name]; let r16=array(field(table,"r16")?)?; let r32=array(field(table,"r32")?)?; let latin=uint(field(table,"latin_offset")?)?;
        ensure(records.len()<1usize<<32 && r16.len()<1024 && r32.len()<1024 && latin<4096,"range metadata overflow")?;
        info.push(records.len() as u64 | (r16.len() as u64)<<32 | (r32.len() as u64)<<42 | latin<<52);
        for row in r16.iter().chain(r32) {
            let r=array(row)?;
            ensure(r.len()==3,"invalid range record")?;
            let r=[uint(&r[0])?,uint(&r[1])?,uint(&r[2])?];
            ensure(r.iter().all(|v|*v<1<<21),"range record overflow")?;
            records.push(r[0]|r[1]<<21|r[2]<<42);
        }
        let mut descriptor=None;
        for (key,target) in category_map { if string(target)?==name {descriptor=Some(masks(key,&categories));break;} }
        if descriptor.is_none() {for (i,key) in scripts.iter().enumerate() {if string(field(field(catalogs,"Scripts")?,key)?)?==name {descriptor=Some(1<<60|i as u64);break;}}}
        if descriptor.is_none() {for (i,key) in properties.iter().enumerate() {if string(field(field(catalogs,"Properties")?,key)?)?==name {descriptor=Some(2<<60|(13+i) as u64);break;}}}
        if descriptor.is_none() {for (i,(kind,key)) in folds.iter().enumerate() {if string(field(field(catalogs,kind)?,key)?)?==name {descriptor=Some(2<<60|(13+properties.len()+i) as u64);break;}}}
        descriptors.push(descriptor.ok_or_else(||format!("missing table descriptor {name}"))?);
    }
    let (bounds,deltas)=case_words(field(data,"case_ranges")?)?;
    let orbit=array(field(data,"fold_orbit")?)?.iter().map(|v| {
        let v=array(v)?;
        ensure(v.len()==2,"invalid fold edge")?;
        Ok(uint(&v[0])?|uint(&v[1])?<<21)
    }).collect::<Result<Vec<_>>>()?;
    let (locale_bounds,locale_deltas)=case_words(field(field(data,"special_cases")?,"Turkish")?)?;
    let counts=cinch_bootstrap::json::obj([("code_points",Json::Int(classes.len() as i128)),("distinct_metadata",Json::Int(metadata.len() as i128)),("unique_pages",Json::Int(pages.len() as i128)),("page_directory",Json::Int(directory.len() as i128)),("class_runs",Json::Int(runs.len() as i128)),("range_records",Json::Int(records.len() as i128)),("tables",Json::Int(names.len() as i128)),("case_ranges",Json::Int(bounds.len() as i128)),("fold_orbit",Json::Int(orbit.len() as i128))]);
    let js=|values:&[String]| Json::Array(values.iter().cloned().map(Json::Str).collect());
    let manifest=cinch_bootstrap::json::obj([("categories",js(&categories)),("scripts",js(&scripts)),("properties",js(&properties)),("folds",Json::Array(folds.iter().map(|(a,b)|Json::Array(vec![Json::Str(a.clone()),Json::Str(b.clone())])).collect())),("table_names",js(&names)),("table_ids",Json::Object(names.iter().enumerate().map(|(i,n)|(n.clone(),Json::Int(i as i128))).collect())),("category_masks",Json::Object(category_map.keys().map(|n|(n.clone(),Json::Int(masks(n,&categories) as i128))).collect::<BTreeMap<_,_>>())),("counts",counts)]);
    let words=vec![("class-directory".into(),32,directory),("class-runs".into(),32,runs),("class-metadata".into(),64,metadata),("table-info".into(),64,info),("table-descriptor".into(),64,descriptors),("range-records".into(),64,records),("case-bounds".into(),64,bounds),("case-deltas".into(),64,deltas),("fold-orbit".into(),64,orbit),("ascii-fold".into(),32,numbers(field(data,"ascii_fold")?)?),("turkic-bounds".into(),64,locale_bounds),("turkic-deltas".into(),64,locale_deltas)];
    Ok(Database{manifest,words})
}
