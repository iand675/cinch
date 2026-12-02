use crate::*;
use cinch_bootstrap::sys;
use std::{collections::{BTreeMap,BTreeSet},fs,path::{Path,PathBuf},process::{Command,Stdio},io::Read,time::{Duration,Instant}};
const DEFAULTS:&str=include_str!("../data/stdlib-surface-defaults.json");
pub fn declarations(root:&Path)->Result<BTreeMap<String,Vec<String>>>{let mut files=io(fs::read_dir(root.join("api")))?.map(|e|e.map(|e|e.path())).collect::<std::io::Result<Vec<_>>>().map_err(|e|e.to_string())?;files.sort();let mut found:BTreeMap<String,BTreeSet<String>>=BTreeMap::new();for source in files{let name=source.file_name().unwrap().to_string_lossy();if !name.starts_with("go1")||!name.ends_with(".txt"){continue;}for line in io(fs::read_to_string(source))?.lines(){let Some(line)=line.strip_prefix("pkg ")else{continue;};let Some((package,declaration))=line.split_once(", ")else{continue;};let Some(package)=package.split_whitespace().next()else{continue;};if package.contains(','){continue;}let declaration=if let Some((body,issue))=declaration.rsplit_once(" #"){if !issue.is_empty()&&issue.bytes().all(|c|c.is_ascii_digit()){body}else{declaration}}else{declaration};found.entry(package.into()).or_default().insert(declaration.into());}}Ok(found.into_iter().map(|(k,v)|(k,v.into_iter().collect())).collect())}
fn command(go:&Path,args:&[&str])->Result<String>{let mut command=Command::new(go);command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).env("GOCACHE",std::env::var_os("GOCACHE").unwrap_or_else(||"/tmp/cinch-go-surface-cache".into())).env("GOTELEMETRY","off");let mut child=io(command.spawn())?;let stdout=child.stdout.take().unwrap();let stderr=child.stderr.take().unwrap();let reader=|mut stream:Box<dyn Read+Send>|std::thread::spawn(move||{let mut bytes=Vec::new();stream.read_to_end(&mut bytes).map(|_|bytes)});let out=reader(Box::new(stdout));let err=reader(Box::new(stderr));let start=Instant::now();let status=loop{if let Some(status)=io(child.try_wait())?{break status;}if start.elapsed()>=Duration::from_secs(120){let _=child.kill();let _=child.wait();let _=out.join();let _=err.join();return Err(format!("reference SDK command timed out: {} {}",go.display(),args.join(" ")));}std::thread::sleep(Duration::from_millis(10));};let stdout=io(out.join().map_err(|_|"SDK stdout reader panicked")?)?;let stderr=io(err.join().map_err(|_|"SDK stderr reader panicked")?)?;if !status.success(){return Err(format!("reference SDK command exited {}: {}",status.code().unwrap_or(1),String::from_utf8_lossy(&stderr)));}String::from_utf8(stdout).map_err(|e|e.to_string())}
pub fn inventory(packages:&[String],exported:&BTreeMap<String,Vec<String>>,previous:&Json)->Result<Vec<Json>>{
 let defaults=json::parse(DEFAULTS).map_err(|e|e.to_string())?;
 let homes=map(field(&defaults,"homes")?)?;
 let evidence=map(field(&defaults,"evidence")?)?;
 let old=previous.get("packages").and_then(Json::as_array).into_iter().flatten()
  .map(|p|text(field(p,"reference_package")?).map(|name|(name.to_owned(),p)))
  .collect::<Result<BTreeMap<_,_>>>()?;
 let mut packages:Vec<_>=packages.iter().filter(|p|!p.split('/').any(|segment|segment=="internal"||segment=="vendor")).collect();
 packages.sort();
 let mut entries=Vec::new();
 for name in packages{
  let mut entry=old.get(name.as_str()).map(|p|(*p).clone()).unwrap_or_else(||json::obj([
   ("reference_package",s(name)),
   ("status",s(if homes.contains_key(name){"partial"}else{"unreviewed"})),
   ("cinch_modules",homes.get(name).cloned().unwrap_or_else(||array([]))),
   ("remaining",array([])),
  ]));
  if let Some(home)=homes.get(name){
   let modules:BTreeSet<String>=list(field(&entry,"cinch_modules")?)?.iter().chain(list(home)?)
    .map(|v|text(v).map(str::to_owned)).collect::<Result<_>>()?;
   set(&mut entry,"cinch_modules",array(modules.iter().map(s)));
   if entry.get_str("status")==Some("unreviewed"){set(&mut entry,"status",s("partial"));}
  }
  set(&mut entry,"reference_declarations",n(exported.get(name).map(Vec::len).unwrap_or(0)));
  if let Some(proof)=evidence.get(name){
   let proof=list(proof)?;
   set(&mut entry,"tests",proof[0].clone());
   set(&mut entry,"benchmarks",proof[1].clone());
  }
  entries.push(entry);
 }
 Ok(entries)
}
pub fn check(previous:&Json,entries:&[Json])->Result<()>{let old=list(field(previous,"packages")?)?.iter().map(|p|text(field(p,"reference_package")?).map(|name|(name.to_owned(),p))).collect::<Result<BTreeMap<_,_>>>()?;let names: BTreeSet<_>=entries.iter().map(|p|p.get_str("reference_package").unwrap()).collect();if old.keys().map(String::as_str).collect::<BTreeSet<_>>()!=names{return Err("reference package set changed".into());}for entry in entries{let name=text(field(entry,"reference_package")?)?;if field(old[name],"reference_declarations")?!=field(entry,"reference_declarations")?{return Err(name.into());}}Ok(())}
pub fn declarations_main(argv:&[String])->Result<i32>{let mut args=Args::new(argv);let root=PathBuf::from(args.required("--sdk")?);args.finish()?;let found=declarations(&root)?;let json=Json::Object(found.into_iter().map(|(name,v)|(name,array(v.iter().map(s)))).collect());println!("{}",json.to_pretty());Ok(0)}
pub fn main(argv:&[String])->Result<i32>{let mut args=Args::new(argv);if args.flag("--help"){println!("audit-stdlib-surface --go PATH [--output JSON] [--package NAME] [--check]");return Ok(0);}let go=abs(args.required("--go")?);let output=args.value("--output")?.map(PathBuf::from).unwrap_or_else(||sys::find_repo_root().join("design/stdlib-surface.json"));let package=args.value("--package")?;let check_only=args.flag("--check");args.finish()?;let sdk=PathBuf::from(command(&go,&["env","GOROOT"])?.trim());let exported=declarations(&sdk)?;if let Some(name)=package{println!("{}",json::obj([("package",s(&name)),("declarations",array(exported.get(&name).into_iter().flatten().map(s)))]).to_pretty());return Ok(0);}let packages=command(&go,&["list","std"])?.lines().map(str::to_owned).collect::<Vec<_>>();let old=if output.exists(){read(&output)?}else{json::obj([])};let entries=inventory(&packages,&exported,&old)?;if check_only{check(&old,&entries)?;println!("Inventory matches {} public packages",entries.len());return Ok(0);}let report=json::obj([("format",n(1)),("reference_sdk",s(command(&go,&["version"])?.trim())),("scope",s("All public reference packages; internal/vendor implementation packages excluded. Language/runtime-specific packages remain open until an idiomatic mapping is reviewed.")),("completion_rule",s("A package is complete only after operation-level capability mapping, implemented public declarations, runtime/error tests and relevant benchmarks have been reviewed. Module presence alone is partial coverage.")),("packages",array(entries.iter().cloned()))]);write(&output,&report)?;println!("Recorded {} packages: {} complete, {} partial, {} unreviewed",entries.len(),entries.iter().filter(|p|p.get_str("status")==Some("complete")).count(),entries.iter().filter(|p|p.get_str("status")==Some("partial")).count(),entries.iter().filter(|p|p.get_str("status")==Some("unreviewed")).count());Ok(0)}
