//! Cinch sources kept as files under `tests/cinch/<suite>/<case>.cinch`.
//!
//! A test names its sources by suite (the test file's stem, or `src_<module>`
//! for a library unit test) and case. Sources are read from the crate root at
//! run time, so a test binary carries no Cinch text as string literals and
//! rustc does not compile them. The library's own test modules include this
//! file by path, so both sides share one loader.
//!
//! - `source(suite, case)` is the text of `tests/cinch/<suite>/<case>.cinch`.
//! - `fill(text, values)` renders a case whose `{{name}}` placeholders stand
//!   where a Rust `format!` once interpolated.
//!
//! A case that carries an `-- expect:` directive is also a standalone program
//! run by `tests/cinch_corpus.rs`; the directive is a Cinch comment.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("cinch")
}

/// The text of the case `tests/cinch/<suite>/<case>.cinch`.
///
/// Every case is read once per test process into a static index, so the text
/// is `&'static str` and call sites use it wherever a literal stood.
pub fn source(suite: &str, case: &str) -> &'static str {
    static INDEX: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
        let mut index = BTreeMap::new();
        index_dir(&root(), &root(), &mut index);
        index
    });
    let key = format!("{suite}/{case}");
    INDEX
        .get(&key)
        .unwrap_or_else(|| panic!("no Cinch case {key} under {}", root().display()))
        .as_str()
}

/// Key every `.cinch` file by its path under `tests/cinch/`, without the extension.
fn index_dir(base: &Path, dir: &Path, index: &mut BTreeMap<String, String>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            index_dir(base, &path, index);
        } else if path.extension().is_some_and(|ext| ext == "cinch") {
            let key = path.with_extension("");
            let key = key.strip_prefix(base).expect("under corpus root").to_str().expect("UTF-8 case path");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            index.insert(key.to_owned(), text);
        }
    }
}

/// `text` with every `{{name}}` placeholder replaced by its value. Templated
/// cases use placeholders where a Rust `format!` once interpolated.
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(text.to_owned(), |text, (name, value)| text.replace(&format!("{{{{{name}}}}}"), value))
}
