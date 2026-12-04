//! Mandatory source-unavailable staged consumers of a configured admitted interface set.
//! Run with CINCH_TYPED_MUTATION_STAGED and CINCH_TYPED_MUTATION_INTERFACES set.
mod common;

use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, process::{Command, Output}};

struct InstalledFixture { directory: PathBuf, compiler: PathBuf, manifest: PathBuf }
impl InstalledFixture {
    fn new(tag: &str) -> Self {
        let compiler = required_path("CINCH_TYPED_MUTATION_STAGED");
        let original = required_path("CINCH_TYPED_MUTATION_INTERFACES");
        let mut document: Value = serde_json::from_slice(&std::fs::read(&original).expect("read admitted interface manifest")).expect("parse real interface manifest");
        assert_eq!(document["schema"], 1, "configure the real closed interface manifest, not source inputs");
        let directory = common::project(tag, &[("Main.cinch", "module InstalledTypedConsumer where\n  import Data.Bool\n  subject :: Bool -> Int\n  subject condition = if condition then 1 else 0\n  main :: Unit -> Int\n  main _ = 0\n")]);
        let interfaces = directory.join("interfaces");
        std::fs::create_dir(&interfaces).expect("create isolated portable interface directory");
        let rows = document["interfaces"].as_array_mut().expect("real manifest interface rows");
        let mut has_native_module = false;
        for (index, row) in rows.iter_mut().enumerate() {
            let fields = row.as_array_mut().expect("module/hash/path interface row");
            assert_eq!(fields.len(), 3);
            let source = PathBuf::from(fields[2].as_str().expect("interface file path"));
            let source = if source.is_absolute() { source } else { original.parent().expect("manifest parent").join(source) };
            let bytes = std::fs::read(&source).expect("read real admitted interface bytes");
            let parsed: Value = serde_json::from_slice(&bytes).expect("canonical interface JSON");
            if fields[0] == "Effect.Test.Mutate" {
                assert!(parsed["exports"]["native_module"].is_object(), "configured package must contain actual portable native plugin bodies");
                has_native_module = true;
            }
            let target = interfaces.join(format!("{index}.cinchif"));
            std::fs::write(&target, bytes).expect("install only portable interface bytes, never source files");
            fields[2] = json!(target.to_str().expect("UTF-8 interface path"));
        }
        assert!(has_native_module, "configured admitted package omits real Effect.Test.Mutate");
        let manifest = directory.join("installed-interfaces.json");
        std::fs::write(&manifest, serde_json::to_vec(&document).expect("serialize installed manifest")).expect("write installed interface manifest");
        Self { directory, compiler, manifest }
    }
    fn mutate(&self) -> Output {
        Command::new(&self.compiler).current_dir(&self.directory)
            .arg("--interfaces").arg(&self.manifest)
            .args(["mutate", "--verify", "--json", "--fn", "subject"])
            .arg(self.directory.join("Main.cinch")).output().expect("execute actual configured staged compiler")
    }
}
impl Drop for InstalledFixture { fn drop(&mut self) { common::cleanup(&self.directory); } }
fn required_path(name: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} must explicitly configure the real staged acceptance input; this test never skips")));
    assert!(path.is_file(), "{name} is not a real file: {}", path.display());
    path
}
fn output_text(output: &Output) -> String {
    format!("stdout:\n{}\nstderr:\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}
fn mutate_native_body(value: &mut Value) -> bool {
    match value {
        Value::Array(items) => {
            if items.first().and_then(Value::as_str) == Some("ELitInt") && items.len() == 2 {
                if let Some(number) = items[1].as_str().and_then(|literal| literal.parse::<i128>().ok()) {
                    items[1] = json!(number.checked_add(1).expect("small real source literal").to_string());
                    return true;
                }
            }
            items.iter_mut().any(mutate_native_body)
        }
        Value::Object(fields) => fields.values_mut().any(mutate_native_body),
        _ => false,
    }
}

#[test]
fn installed_staged_default_plugins_execute_without_any_library_source_files() {
    let fixture = InstalledFixture::new("typed-installed-staged");
    let output = fixture.mutate();
    assert!(!output.status.success(), "the real branch mutant must remain visible\n{}", output_text(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("actual mutation JSON: {error}\n{}", output_text(&output)));
    assert_eq!(report["total"], 3);
    assert_eq!(report["survived"], 3);
    assert_eq!(report["killed"], 0);
    assert_eq!(report["equivalent"], 0);
}

#[test]
fn installed_staged_refuses_altered_native_body_under_the_admitted_identity() {
    let fixture = InstalledFixture::new("typed-installed-tamper");
    let manifest: Value = serde_json::from_slice(&std::fs::read(&fixture.manifest).expect("read installed manifest")).expect("parse installed manifest");
    let mut changed = false;
    for row in manifest["interfaces"].as_array().expect("interface rows") {
        if row[0] != "Effect.Test.Property" { continue; }
        let path = Path::new(row[2].as_str().expect("installed interface path"));
        let mut interface: Value = serde_json::from_slice(&std::fs::read(path).expect("read real native helper interface")).expect("parse native helper interface");
        let body = &mut interface["exports"]["native_module"]["declarations"];
        assert!(mutate_native_body(body), "real property helper closure must expose its checked literal body, not marker-only metadata");
        std::fs::write(path, serde_json::to_vec(&interface).expect("serialize tampered body")).expect("alter actual installed helper body");
        changed = true;
    }
    assert!(changed, "admitted native package must retain Property helper closure");
    let output = fixture.mutate();
    assert!(!output.status.success(), "altered native source cannot execute under trusted interface identity\n{}", output_text(&output));
    let text = output_text(&output).to_lowercase();
    assert!(text.contains("hash") || text.contains("digest") || text.contains("identity") || text.contains("contract mismatch"), "expected real admission refusal, not an unrelated failure\n{text}");
    if let Ok(report) = serde_json::from_slice::<Value>(&output.stdout) {
        assert_ne!(report["survived"], 3, "untrusted native body was executed instead of refused");
        assert_ne!(report["killed"], 1, "admission failure is never a killed mutant");
    }
}
