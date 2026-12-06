use crate::*;
use cinch_bootstrap::sys;
use std::{collections::{BTreeMap,BTreeSet},fs,path::Path};
const TOP_DIRS:&[&str]=&["evidence","notes","patches","pins","programs","proposals","repros","seed","status-ui"];
const TOP_FILES:&[&str]=&["AGENTS.md","README.md","CHECKPOINT.md","CONFORMANCE.md","progress.json"];
const CATEGORIES:&[&str]=&["stdlib","current","native","runtime","other"];
const SKIP:&[&str]=&[".git",".jj","node_modules","target","build","dist",".astro",".devenv",".direnv","result"];
pub const DEFAULT_MODULE_MAX_LOC:usize=2000;
const SPECIAL_MODULE_MAX_LOC:&[(&str,usize)]=&[
 ("Cinch.Infer.Expr",2600),
 // Grandfathered monolith ratchets (shrink/remove as Waves 1-6 split each file):
 ("Cinch.Ad",2797),
 ("Cinch.Ast",2272),
 ("Cinch.Core",15639),
 ("Cinch.Export",2087),
 ("Cinch.Infer",21183),
 ("Cinch.Parse",5824),
 ("Cinch.PartialEval",6312),
 ("Cinch.Pipeline",2458),
 ("Cinch.PrimVerify",13492),
 ("Cinch.Resolve",2204),
 ("Cinch.RuntimeIr",18695),
 ("Cinch.TemporalMc",3580),
 ("Cinch.Type",4514),
 ("Cinch.Typing",2641),
];
pub fn category_of(name:&str)->&'static str{for prefix in ["stdlib","current","native","runtime"]{if name.starts_with(&format!("{prefix}-")){return prefix;}}"other"}
fn entries(path:&Path)->Result<Vec<std::path::PathBuf>>{let mut entries=io(fs::read_dir(path))?.map(|e|e.map(|e|e.path())).collect::<std::io::Result<Vec<_>>>().map_err(|e|e.to_string())?;entries.sort();Ok(entries)}
fn module_max_loc(module:&str)->usize{SPECIAL_MODULE_MAX_LOC.iter().find(|(m,_)|*m==module).map(|(_,n)|*n).unwrap_or(DEFAULT_MODULE_MAX_LOC)}
fn parse_cinch_imports_and_facade(text:&str)->(BTreeSet<String>,bool){
 let mut imports=BTreeSet::new();
 let mut is_facade=false;
 for line in text.lines(){
  let trimmed=line.trim_start();
  if trimmed.starts_with("export module Cinch."){is_facade=true;}
  if line.starts_with(char::is_whitespace){
   let mut w=trimmed.split_whitespace();
   if w.next()==Some("import"){
    let mut dep=w.next();
    if dep==Some("qualified"){dep=w.next();}
    if let Some(d)=dep{
     let d=d.trim_end_matches(|c:char|!c.is_alphanumeric()&&c!='_'&&c!='.');
     if d.starts_with("Cinch."){imports.insert(d.to_string());}
    }
   }
  }
 }
 (imports,is_facade)
}
pub fn check_compiler_architecture(root:&Path)->Result<Vec<String>>{
 let compiler=root.join("compiler");
 if !compiler.is_dir(){return Ok(Vec::new());}
 let mut errors=Vec::new();
 let mut mod_imports:BTreeMap<String,BTreeSet<String>>=BTreeMap::new();
 let mut facades:BTreeSet<String>=BTreeSet::new();
 for entry in entries(&compiler)?{
  if !entry.is_file(){continue;}
  let fname=entry.file_name().unwrap().to_string_lossy().into_owned();
  if !fname.starts_with("Cinch.")||!fname.ends_with(".cinch"){continue;}
  let module=fname.trim_end_matches(".cinch").to_string();
  let text=io(fs::read_to_string(&entry))?;
  let loc=text.lines().count();
  let limit=module_max_loc(&module);
  if loc>limit{
   errors.push(format!("compiler/{fname}: {loc} LOC exceeds ceiling of {limit} LOC (split a cohesive submodule per compiler/AGENTS.md)"));
  }
  let (imports,is_facade)=parse_cinch_imports_and_facade(&text);
  if is_facade{facades.insert(module.clone());}
  mod_imports.insert(module,imports);
 }
 for (module,imports) in &mod_imports{
  let is_backend=module.starts_with("Cinch.RuntimeIr.")||module.starts_with("Cinch.Export.")||matches!(module.as_str(),"Cinch.Object"|"Cinch.Mutate"|"Cinch.Ir");
  let is_type_or_core=module.starts_with("Cinch.Type.")||module.starts_with("Cinch.Core.")||module=="Cinch.Nominal";
  let is_infer_or_foreign=module.starts_with("Cinch.Foreign.")||module=="Cinch.Layout"||module.starts_with("Cinch.Infer.");
  let is_pipeline=module=="Cinch.Pipeline"||module.starts_with("Cinch.Pipeline.");
  for dep in imports{
   if facades.contains(dep){
    errors.push(format!("compiler/{module}.cinch: imports legacy facade {dep} (import the exact submodule instead; see compiler/AGENTS.md)"));
   }
   if is_backend&&(dep.starts_with("Cinch.Infer.")||dep.starts_with("Cinch.Check.")){
    errors.push(format!("compiler/{module}.cinch: layer inversion — backend/export module must not import {dep} (depend on Cinch.Elaboration instead)"));
   }
   if is_type_or_core&&(dep=="Cinch.Parse.Decl"||dep=="Cinch.Parse.Expr"){
    errors.push(format!("compiler/{module}.cinch: layer inversion — type/core/nominal module must not import {dep} (use Cinch.Parse.Type or Cinch.Builtin.Names)"));
   }
   if is_infer_or_foreign&&dep.starts_with("Cinch.Tv."){
    errors.push(format!("compiler/{module}.cinch: layer inversion — {module} must not import verify-codegen module {dep}"));
   }
   if !is_pipeline&&(dep=="Cinch.Pipeline"||dep.starts_with("Cinch.Pipeline.")){
    errors.push(format!("compiler/{module}.cinch: layer inversion — L0-L4 module must not import orchestration module {dep}"));
   }
  }
 }
 Ok(errors)
}
pub fn check_layout(root:&Path)->Result<Vec<String>>{let mut errors=Vec::new();let compiler=root.join("compiler");for entry in entries(&compiler)?{let name=entry.file_name().unwrap().to_string_lossy();if entry.is_dir(){if !TOP_DIRS.contains(&name.as_ref()){errors.push(format!("compiler/{name}: unexpected top-level directory"));}}else if !name.ends_with(".cinch")&&!TOP_FILES.contains(&name.as_ref()){errors.push(format!("compiler/{name}: file belongs under evidence/, notes/, patches/ or pins/"));}}for entry in entries(&compiler.join("evidence"))?{let name=entry.file_name().unwrap().to_string_lossy();if entry.is_file(){errors.push(format!("compiler/evidence/{name}: file belongs in a category directory"));}else if CATEGORIES.contains(&name.as_ref()){for file in entries(&entry)?{let relative=file.strip_prefix(root).unwrap().display();if !file.is_file(){errors.push(format!("{relative}: unexpected directory inside a category"));}else{let filename=file.file_name().unwrap().to_string_lossy();let expected=category_of(&filename);if name!=expected{errors.push(format!("{relative}: belongs in evidence/{expected}/"));}}}}else if !name.ends_with("-evidence"){errors.push(format!("compiler/evidence/{name}: category or topic-evidence directory expected"));}}Ok(errors)}
pub fn live_text(rel:&str)->bool{let suffix=Path::new(rel).extension().and_then(|s|s.to_str()).unwrap_or("");if suffix=="json"{rel=="compiler/progress.json"||["compiler/pins/","design/","tooling/data/"].iter().any(|p|rel.starts_with(p))}else{["md","py","sh","nix","yml","yaml","toml","html","css","js","mjs","cinch","rs"].contains(&suffix)}}
fn token_start(line:&str,at:usize)->usize{let mut start=at;for(i,c)in line[..at].char_indices().rev(){if " \t`'\"()[]<>,;".contains(c){break;}start=i;}start}
fn path_byte(b:u8)->bool{b.is_ascii_alphanumeric()||b"_./-".contains(&b)}
pub fn reference_errors(rel:&str,text:&str,root:&Path,organized:&BTreeMap<String,Vec<String>>)->Vec<String>{let mut errors=Vec::new();for(index,line)in text.lines().enumerate(){for(at,_)in line.match_indices("bootstrap/"){let start=token_start(line,at);if line[start..at].starts_with('/') {continue;}let mut end=at+10;while end<line.len()&&path_byte(line.as_bytes()[end]){end+=1;}let target=&line[at..end];let mut prefix=at;while line[..prefix].ends_with("../"){prefix-=3;}if line[..prefix].ends_with("./"){prefix-=2;}let boundary=prefix==0||!line[..prefix].chars().next_back().is_some_and(|c|c.is_alphanumeric()||"_./-".contains(c));if rel!="tools/cinch-tooling/src/layout.rs"&&boundary{errors.push(format!("{rel}:{}: {} names the compiler tree's old directory",index+1,&line[prefix..end]));}if [".json",".patch",".md"].iter().any(|suffix|target.ends_with(suffix))&&!root.join(target).exists(){if let Some(paths)=organized.get(target.rsplit('/').next().unwrap()){errors.push(format!("{rel}:{}: {target} moved to {}",index+1,paths[0]));}}}}errors}
fn visit(root:&Path,directory:&Path,organized:&BTreeMap<String,Vec<String>>,errors:&mut Vec<String>)->Result<()>{for entry in entries(directory)?{let name=entry.file_name().unwrap().to_string_lossy();if entry.is_dir(){if !SKIP.contains(&name.as_ref())&&!name.starts_with("result")&&!io(fs::symlink_metadata(&entry))?.file_type().is_symlink(){visit(root,&entry,organized,errors)?;}}else{let rel=path(entry.strip_prefix(root).unwrap());if ["compiler/evidence/","seed/evidence/","benchmarks/","experiments/"].iter().any(|p|rel.starts_with(p))||!live_text(&rel){continue;}if let Ok(bytes)=fs::read(&entry){errors.extend(reference_errors(&rel,&String::from_utf8_lossy(&bytes),root,organized));}}}Ok(())}
pub fn check_references(root:&Path)->Result<Vec<String>>{let mut organized:BTreeMap<String,Vec<String>>=BTreeMap::new();for directory in ["evidence","notes","patches","pins"]{for file in io(sys::walk_files(&root.join("compiler").join(directory)))?{organized.entry(file.file_name().unwrap().to_string_lossy().into_owned()).or_default().push(path(file.strip_prefix(root).unwrap()));}}let mut errors=Vec::new();visit(root,root,&organized,&mut errors)?;Ok(errors)}
pub fn main(argv:&[String])->Result<i32>{let mut args=Args::new(argv);if args.flag("--help"){println!("check-compiler-layout");return Ok(0);}args.finish()?;let root=sys::find_repo_root();let mut errors=check_layout(&root)?;errors.extend(check_compiler_architecture(&root)?);errors.extend(check_references(&root)?);for error in &errors{eprintln!("{error}");}println!("compiler layout: {} problem(s)",errors.len());Ok(i32::from(!errors.is_empty()))}
