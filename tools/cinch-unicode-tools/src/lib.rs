//! Reproducible Unicode 17 import, packed tables and independent UTF-8 consumers.
//! All generation reads pinned factual JSON; no host Unicode database or Python is used.
pub mod importer;
pub mod model;
pub mod render;
pub use model::{model, Database};
pub use render::{generated_names, generated_tables, render_words, suffix};
pub use cinch_bootstrap::json::Json;
use std::path::{Path, PathBuf};

pub type Result<T, E = String> = std::result::Result<T, E>;
pub fn root() -> PathBuf { cinch_bootstrap::sys::find_repo_root() }
pub fn read_json(path: &Path) -> Result<Json> { cinch_bootstrap::json::parse(&std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| e.to_string()) }
pub(crate) fn object(v: &Json) -> Result<&std::collections::BTreeMap<String,Json>> { v.as_object().ok_or_else(|| "expected JSON object".into()) }
pub(crate) fn array(v: &Json) -> Result<&[Json]> { v.as_array().map(Vec::as_slice).ok_or_else(|| "expected JSON array".into()) }
pub(crate) fn field<'a>(v: &'a Json, key: &str) -> Result<&'a Json> { v.get(key).ok_or_else(|| format!("missing {key}")) }
pub(crate) fn string(v: &Json) -> Result<&str> { v.as_str().ok_or_else(|| "expected JSON string".into()) }
pub(crate) fn uint(v: &Json) -> Result<u64> { v.as_u64().ok_or_else(|| "expected unsigned integer".into()) }
pub(crate) fn int(v: &Json) -> Result<i64> { v.as_i64().ok_or_else(|| "expected signed integer".into()) }
pub(crate) fn strings(v: &Json) -> Result<Vec<String>> { array(v)?.iter().map(|v| Ok(string(v)?.to_owned())).collect() }
pub(crate) fn jstr(s: &str) -> String { Json::Str(s.to_owned()).to_python_default() }
pub(crate) fn numbers(v: &Json) -> Result<Vec<u64>> { array(v)?.iter().map(uint).collect() }
pub(crate) fn jnums(v: impl IntoIterator<Item=u64>) -> Json { Json::Array(v.into_iter().map(|x| Json::Int(x.into())).collect()) }
pub(crate) fn ensure(ok: bool, message: &str) -> Result<()> { if ok { Ok(()) } else { Err(message.into()) } }
pub fn hex(value: &str) -> Result<Vec<u8>> {
    let compact: String = value.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    ensure(compact.len()%2 == 0, "odd hexadecimal fixture")?;
    compact.as_bytes().chunks_exact(2).map(|pair| {
        let a=(pair[0] as char).to_digit(16).ok_or("invalid hexadecimal fixture")?;
        let b=(pair[1] as char).to_digit(16).ok_or("invalid hexadecimal fixture")?;
        Ok((a*16+b) as u8)
    }).collect()
}
