//! Command line: batch conversion of a tree, or one snippet over stdin.

use std::fs;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};

use crate::convert::convert_file;
use crate::rename::{kebab_seg, RenameMap};

fn usage() -> ! {
    eprintln!(
        "usage: cinch-migrate --map <MODULE_RENAME_MAP.json> --root <repo-root> --out <out-dir> \
         [--report <file>] [paths...]\n       cinch-migrate --map <map> --stdin [<path>] [--report <file>]\n\
         \n       --stdin converts one snippet: the bytes on stdin, or <path> itself when\n       stdin is empty. The converted snippet goes to stdout; report entries go to\n       stderr (and to --report when given)."
    );
    std::process::exit(2)
}

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut map_path = None;
    let mut root = PathBuf::from(".");
    let mut out_dir: Option<PathBuf> = None;
    let mut report_path: Option<PathBuf> = None;
    let mut stdin_path: Option<String> = None;
    let mut paths: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--map" => {
                i += 1;
                map_path = args.get(i).cloned();
            }
            "--root" => {
                i += 1;
                root = PathBuf::from(args.get(i).cloned().unwrap_or_default());
            }
            "--out" => {
                i += 1;
                out_dir = args.get(i).map(PathBuf::from);
            }
            "--report" => {
                i += 1;
                report_path = args.get(i).map(PathBuf::from);
            }
            "--stdin" => {
                i += 1;
                // The path is the snippet's repo-relative name, used for the
                // report and the rename map; without one a neutral name does.
                stdin_path = Some(match args.get(i) {
                    Some(v) if !v.starts_with('-') => v.clone(),
                    _ => {
                        i -= 1;
                        "stdin.cinch".to_string()
                    }
                });
            }
            "--stdout" => {}
            "-h" | "--help" => usage(),
            other => paths.push(other.to_string()),
        }
        i += 1;
    }
    let Some(map_path) = map_path else { usage() };
    let map = match RenameMap::load(Path::new(&map_path)) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("cinch-migrate: {e}");
            std::process::exit(1);
        }
    };

    let mut report: Vec<String> = Vec::new();

    // Single-snippet mode: read stdin, convert, write stdout.
    if let Some(rel) = stdin_path {
        let mut src = String::new();
        // A terminal on stdin carries no piped snippet, so reading it would
        // block until end of input and then convert nothing: take the file
        // named by `--stdin <path>` instead.
        if !std::io::stdin().is_terminal() {
            if let Err(e) = std::io::stdin().read_to_string(&mut src) {
                eprintln!("cinch-migrate: cannot read stdin: {e}");
                std::process::exit(1);
            }
        }
        // An empty stdin with a path that exists on disk means the snippet
        // was named rather than piped: `--stdin <path> < file` and
        // `--stdin <path>` then both convert that file.
        if src.trim().is_empty() {
            if let Ok(text) = fs::read_to_string(&rel) {
                src = text;
            }
        }
        if src.is_empty() {
            eprintln!(
                "cinch-migrate: no snippet: pipe one on stdin, or name a file on disk with `--stdin <path>`"
            );
            std::process::exit(1);
        }
        let (out, mut rep) = convert_file(&src, &rel, &map);
        report.append(&mut rep);
        print!("{out}");
        write_report(report_path.as_deref(), &report);
        // Without --report the entries would otherwise be lost in this mode.
        if report_path.is_none() {
            for entry in &report {
                eprintln!("{entry}");
            }
        }
        return;
    }

    let Some(out_dir) = out_dir else { usage() };

    let mut files: Vec<PathBuf> = Vec::new();
    if paths.is_empty() {
        files.push(root.clone());
    } else {
        for p in &paths {
            files.push(root.join(p));
        }
    }
    let mut sources: Vec<PathBuf> = Vec::new();
    for f in &files {
        collect_cinch(f, &mut sources);
    }
    sources.sort();

    let mut converted = 0usize;
    let mut failed = 0usize;
    for src_path in &sources {
        let rel = match src_path.strip_prefix(&root) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => src_path.to_string_lossy().replace('\\', "/"),
        };
        let text = match fs::read_to_string(src_path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("cinch-migrate: cannot read {}: {e}", src_path.display());
                failed += 1;
                continue;
            }
        };
        let (out, mut rep) = convert_file(&text, &rel, &map);
        report.append(&mut rep);
        let target = map
            .files
            .get(&rel)
            .cloned()
            .unwrap_or_else(|| derive_target(&rel, &map));
        let dest = out_dir.join(&target);
        if let Some(parent) = dest.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("cinch-migrate: cannot create {}: {e}", parent.display());
                failed += 1;
                continue;
            }
        }
        match fs::write(&dest, out) {
            Ok(()) => converted += 1,
            Err(e) => {
                eprintln!("cinch-migrate: cannot write {}: {e}", dest.display());
                failed += 1;
            }
        }
    }
    eprintln!("cinch-migrate: converted {converted} file(s), {failed} failure(s)");
    write_report(report_path.as_deref(), &report);
}

fn derive_target(rel: &str, map: &RenameMap) -> String {
    // Kebab-case each path segment below the file's package root.
    let parts: Vec<&str> = rel.split('/').collect();
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    for (i, p) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            let stem = p.strip_suffix(".cinch").unwrap_or(p);
            out.push(format!("{}.cinch", kebab_seg(stem)));
        } else {
            out.push(kebab_seg(p));
        }
    }
    let _ = map;
    out.join("/")
}

fn collect_cinch(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("cinch") {
            out.push(path.to_path_buf());
        }
        return;
    }
    let Ok(rd) = fs::read_dir(path) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for e in entries {
        if e.is_dir() {
            collect_cinch(&e, out);
        } else if e.extension().and_then(|x| x.to_str()) == Some("cinch") {
            out.push(e);
        }
    }
}

fn write_report(path: Option<&Path>, report: &[String]) {
    if let Some(p) = path {
        let mut text = report.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        if let Err(e) = fs::write(p, text) {
            eprintln!("cinch-migrate: cannot write report {}: {e}", p.display());
        }
    }
}
