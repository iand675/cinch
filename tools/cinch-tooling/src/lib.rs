pub mod module_build;
pub mod verification;
pub mod profile;
pub mod layout;
pub mod bench;
pub mod editors;
mod editor_data;
mod editor_regex;
pub mod html_entities;
pub mod surface_audit;
pub mod pem;

use cinch_bootstrap::{json::{self, Json}, sys};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Command, Stdio}, time::Instant};
pub type Result<T, E = String> = std::result::Result<T, E>;
pub fn s(value: impl ToString) -> Json { Json::Str(value.to_string()) }
pub fn n(value: usize) -> Json { Json::Int(value as i128) }
pub fn array(values: impl IntoIterator<Item=Json>) -> Json { Json::Array(values.into_iter().collect()) }
pub fn field<'a>(value: &'a Json, key: &str) -> Result<&'a Json> { value.get(key).ok_or_else(|| format!("missing {key}")) }
pub fn list(value: &Json) -> Result<&Vec<Json>> { value.as_array().ok_or_else(|| "expected array".into()) }
pub fn map(value: &Json) -> Result<&BTreeMap<String, Json>> { value.as_object().ok_or_else(|| "expected object".into()) }
pub fn text(value: &Json) -> Result<&str> { value.as_str().ok_or_else(|| "expected string".into()) }
pub fn set(value: &mut Json, key: &str, item: Json) { value.as_object_mut().expect("JSON object").insert(key.into(), item); }
pub fn read(path: &Path) -> Result<Json> { json::parse(&fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| e.to_string()) }
pub fn write(path: &Path, value: &Json) -> Result<()> { if let Some(p) = path.parent() { fs::create_dir_all(p).map_err(|e| e.to_string())?; } fs::write(path, value.to_pretty() + "\n").map_err(|e| e.to_string()) }
pub fn path(path: &Path) -> String { path.to_string_lossy().into_owned() }
pub fn abs(path: impl AsRef<Path>) -> PathBuf { sys::resolve_path(path.as_ref()) }
pub fn io<T>(result: std::io::Result<T>) -> Result<T> { result.map_err(|e| e.to_string()) }
pub fn remove(path: &Path) -> Result<()> { match fs::remove_file(path) { Ok(()) => Ok(()), Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()), Err(e) => Err(e.to_string()) } }
pub fn command(argv: &[String], cwd: &Path, env: Option<&BTreeMap<String,String>>) -> Command { let mut c = Command::new(&argv[0]); c.args(&argv[1..]).current_dir(cwd); if let Some(env) = env { c.env_clear().envs(env); } c }
pub fn capture(argv: &[String], cwd: &Path, env: Option<&BTreeMap<String,String>>) -> Result<(i32,String)> { let out = io(command(argv,cwd,env).output())?; let mut bytes = out.stdout; bytes.extend(out.stderr); Ok((out.status.code().unwrap_or(1),String::from_utf8_lossy(&bytes).into_owned())) }
pub fn call(argv: &[String], cwd: &Path, env: Option<&BTreeMap<String,String>>, log: Option<&Path>) -> Result<(i32,f64)> { let started=Instant::now(); let mut c=command(argv,cwd,env); if let Some(log)=log { if let Some(p)=log.parent() {io(fs::create_dir_all(p))?;} let f=io(fs::OpenOptions::new().create(true).append(true).open(log))?; c.stdout(Stdio::from(io(f.try_clone())?)).stderr(Stdio::from(f)); } Ok((io(c.status())?.code().unwrap_or(1),started.elapsed().as_secs_f64())) }
pub fn now() -> String { Command::new("date").args(["-u","+%Y-%m-%dT%H:%M:%SZ"]).output().ok().filter(|x|x.status.success()).map(|x|String::from_utf8_lossy(&x.stdout).trim().to_string()).unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs().to_string()) }
pub fn round(value:f64, digits:i32)->Json { let scale=10f64.powi(digits); Json::Float((value*scale).round()/scale) }
pub fn number(value:&Json)->f64 { match value {Json::Int(x)=>*x as f64,Json::Float(x)=>*x,_=>0.0} }
pub struct Args { pub values:Vec<String> }
impl Args {
 pub fn new(values:&[String])->Self {Self{values:values.to_vec()}}
 pub fn flag(&mut self,key:&str)->bool {if let Some(i)=self.values.iter().position(|x|x==key){self.values.remove(i);true}else{false}}
 pub fn value(&mut self,key:&str)->Result<Option<String>> {if let Some(i)=self.values.iter().position(|x|x==key){self.values.remove(i);if i>=self.values.len(){return Err(format!("{key} requires a value"));}Ok(Some(self.values.remove(i)))}else{Ok(None)}}
 pub fn required(&mut self,key:&str)->Result<String>{self.value(key)?.ok_or_else(||format!("{key} is required"))}
 pub fn usize(&mut self,key:&str,default:usize)->Result<usize>{self.value(key)?.map(|v|v.parse().map_err(|_|format!("invalid {key}: {v}"))).unwrap_or(Ok(default))}
 pub fn many(&mut self,key:&str)->Vec<String>{if let Some(i)=self.values.iter().position(|x|x==key){self.values.remove(i);let mut out=Vec::new();while i<self.values.len()&&!self.values[i].starts_with('-'){out.push(self.values.remove(i));}out}else{Vec::new()}}
 pub fn finish(&self)->Result<()>{if self.values.is_empty(){Ok(())}else{Err(format!("unexpected arguments: {}",self.values.join(" ")))}}
}
