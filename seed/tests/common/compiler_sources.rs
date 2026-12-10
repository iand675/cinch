//! Read the exact sources used by the bootstrap, including generated host and ABI modules.
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::Path;

const TOOLKIT: &[&str] = &["Lex", "Scan", "Parse", "Json", "Builder", "StringBuilder"];
const COMPILER_PRELUDE: &[&str] = &["Data.Array", "Data.Bytes.Word", "Text.Fnv"];
const RUNTIME_ABIS: &[u64] = &[5, 6, 7, 8, 9, 10];

fn runtime_abi_source(root: &Path, abi: u64) -> String {
    assert!(RUNTIME_ABIS.contains(&abi), "unsupported compiler runtime ABI: {abi}");
    let mut source = String::from_utf8(cinch_bootstrap::bootstrap::runtime_abi_source_for_root(root, abi as i64)
        .expect("generate same RuntimeABI from actual runtime source")).expect("RuntimeABI UTF-8");
    source.push_str(&cinch_bootstrap::bootstrap::runtime_abi_manifest::cinch_selected_runtime_declarations(None, None));
    source
}

fn host_source() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        "windows" => "windows",
        "freebsd" => "freebsd",
        other => panic!("unsupported build host for target profiles: {other:?}"),
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        "x86_64" | "x86" => "x86_64",
        other => panic!("unsupported build host architecture: {other:?}"),
    };
    let libc = match os {
        "darwin" => "libSystem",
        "linux" => "glibc",
        "windows" => "msvcrt",
        _ => "none",
    };
    let vendor = match os {
        "darwin" => "apple",
        "windows" => "pc",
        _ => "unknown",
    };
    let family = match os {
        "darwin" => "darwin",
        "linux" => "linux-gnu",
        "windows" => "windows-msvc",
        other => other,
    };
    format!(
        "-- The machine this compiler was built on. The staged builder renders\n\
         -- this module from the build host before hashing the complete sources,\n\
         -- because `--target` defaults to the host and a compiled program cannot\n\
         -- ask Rust for its own triple. Nothing derives the target from it.\n\
         module Cinch.Host where\n  export host-triple, host-os, host-arch, host-libc\n  host-triple :: String\n  host-triple = \"{arch}-{vendor}-{family}\"\n  host-os :: String\n  host-os = \"{os}\"\n  host-arch :: String\n  host-arch = \"{arch}\"\n  host-libc :: String\n  host-libc = \"{libc}\"\n"
    )
}

fn source_hash(files: &BTreeMap<String, String>) -> String {
    let mut h = Sha256::new();
    for (name, data) in files {
        h.update(name.as_bytes());
        h.update(b"\0");
        h.update(data.len().to_string().as_bytes());
        h.update(b"\0");
        h.update(data.as_bytes());
    }
    format!("{:x}", h.finalize())
}

/// Format JSON identically to Python's `json.dumps(value, sort_keys=True)`.
fn py_json_dumps_sorted(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap(),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(py_json_dumps_sorted).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}: {}",
                        serde_json::to_string(k).unwrap(),
                        py_json_dumps_sorted(v)
                    )
                })
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn resolve_stdlib_closure(root: &Path, mut files: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let manifest_text = std::fs::read_to_string(root.join("seed/prelude/package.toml"))
        .expect("read package.toml");
    let manifest: Value = cinch::manifest::parse_manifest_json(&manifest_text)
        .expect("parse package.toml");
    let mut base: HashSet<String> = manifest["modules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            row["name"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| {
                    row["path"]
                        .as_str()
                        .map(|p| p.strip_suffix(".cinch").unwrap_or(p).to_owned())
                })
        })
        .collect();
    base.insert("Prelude.Generated".to_owned());

    let import_re =
        Regex::new(r"^\s*import\s+([A-Z][A-Za-z0-9_]*(?:\.[A-Z][A-Za-z0-9_]*)*)\b").unwrap();
    let prelude = root.join("seed/prelude");
    let mut seen: HashSet<String> = files
        .keys()
        .filter_map(|name| name.strip_suffix(".cinch").map(str::to_owned))
        .collect();
    let mut queue: VecDeque<String> = files.values().cloned().collect();

    while let Some(src) = queue.pop_front() {
        for line in src.lines() {
            if line.trim_start().starts_with("--") {
                continue;
            }
            let Some(caps) = import_re.captures(line) else {
                continue;
            };
            let module = &caps[1];
            if base.contains(module) || seen.contains(module) {
                continue;
            }
            let candidate = prelude.join(format!("{}.cinch", module.replace('.', "/")));
            if candidate.is_file() {
                seen.insert(module.to_owned());
                let data = std::fs::read_to_string(&candidate)
                    .unwrap_or_else(|e| panic!("read {}: {e}", candidate.display()));
                files.insert(format!("{module}.cinch"), data.clone());
                queue.push_back(data);
            }
        }
    }
    files
}

pub fn compiler_sources(root: &Path) -> BTreeMap<String, String> {
    let lock_text = std::fs::read_to_string(root.join("compiler/pins/library-provider.lock.json"))
        .expect("read library-provider.lock.json");
    let lock: Value = serde_json::from_str(&lock_text).expect("parse library-provider.lock.json");
    let runtime_abi = lock["runtime_abi"]
        .as_u64()
        .expect("runtime_abi integer in library-provider.lock.json");

    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(root.join("compiler")).expect("read compiler/") {
        let path = entry.expect("compiler entry").path();
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name.starts_with("Cinch.") && name.ends_with(".cinch") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
                files.insert(name.to_owned(), text);
            }
        }
    }
    files.insert("Cinch.RuntimeAbi.cinch".into(), runtime_abi_source(root, runtime_abi));
    files.insert("Cinch.Host.cinch".into(), host_source());
    for module in TOOLKIT {
        let path = root.join(format!("seed/prelude/Text/{module}.cinch"));
        files.insert(
            format!("Text.{module}.cinch"),
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())),
        );
    }
    for module in COMPILER_PRELUDE {
        let path = root.join(format!("seed/prelude/{}.cinch", module.replace('.', "/")));
        files.insert(
            format!("{module}.cinch"),
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display())),
        );
    }
    files.insert(
        "Main.cinch".into(),
        std::fs::read_to_string(root.join("compiler/programs/Run.Pipeline.cinch"))
            .expect("read Run.Pipeline.cinch"),
    );

    let mut files = resolve_stdlib_closure(root, files);

    let header = "module Main where\n";
    let main_src = files.get("Main.cinch").expect("Main.cinch");
    assert_eq!(
        main_src.matches(header).count(),
        1,
        "the compiler entry must have one Main module header"
    );
    let modules: Vec<String> = files
        .keys()
        .filter(|name| name.ends_with(".cinch") && name.as_str() != "Main.cinch")
        .map(|name| name.strip_suffix(".cinch").unwrap().to_owned())
        .collect();
    let mut imports = String::new();
    for (i, name) in modules.iter().enumerate() {
        imports.push_str(&format!("  import {name} as CompilerSource{i}\n"));
    }
    let updated_main = main_src.replacen(header, &format!("{header}{imports}"), 1);
    files.insert("Main.cinch".into(), updated_main);

    let epoch_input = format!("{}\n{}", source_hash(&files), py_json_dumps_sorted(&lock));
    let epoch = format!("{:x}", Sha256::digest(epoch_input.as_bytes()));
    let host = files.get("Cinch.Host.cinch").expect("Cinch.Host.cinch").clone();
    let host = format!(
        "{}  compiler-epoch :: String\n  compiler-epoch = \"{epoch}\"\n",
        host.replace(
            "  export host-triple, host-os, host-arch, host-libc\n",
            "  export host-triple, host-os, host-arch, host-libc, compiler-epoch\n",
        )
    );
    files.insert("Cinch.Host.cinch".into(), host);
    files
}
