use crate::engine::{Engine, Expansion, Failure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub fn compiler(root: &Path) -> Result<PathBuf, Failure> {
    let executable = std::env::var_os("CINCH_EXPERIMENT_COMPILER")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("CINCH_BOOTSTRAP_BUILD")
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("build/bootstrap"))
                .join("stage0/cinch")
        });
    if !cinch_bootstrap::sys::is_executable(&executable) {
        return Err(Failure::new(0, format!(
            "selected native Cinch compiler is unavailable: {}; provide CINCH_EXPERIMENT_COMPILER or a checked CINCH_BOOTSTRAP_BUILD",
            executable.display()
        )));
    }
    Ok(executable)
}
pub fn files(directory: &Path, extension: &str) -> Result<Vec<PathBuf>, Failure> {
    let mut out = vec![];
    for e in fs::read_dir(directory)? {
        let p = e?.path();
        if p.extension().and_then(|x| x.to_str()) == Some(extension) {
            out.push(p)
        }
    }
    out.sort();
    Ok(out)
}
pub fn library_project(here: &Path, engine: &Engine) -> Result<Vec<(PathBuf, Expansion)>, Failure> {
    let index: BTreeMap<_, _> = files(&here.join("libraries"), "cinch")?
        .into_iter()
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), p))
        .collect();
    fn visit(
        name: &str,
        index: &BTreeMap<String, PathBuf>,
        active: &mut Vec<String>,
        done: &mut BTreeSet<String>,
        ordered: &mut Vec<(PathBuf, Expansion)>,
    ) -> Result<(), Failure> {
        if done.contains(name) || !index.contains_key(name) {
            return Ok(());
        }
        if active.iter().any(|n| n == name) {
            let mut cycle = active.clone();
            cycle.push(name.into());
            return Err(Failure::new(
                0,
                format!("library import cycle: {}", cycle.join(" -> ")),
            ));
        }
        active.push(name.into());
        let path = &index[name];
        let mut library = Engine::new(fs::read_to_string(path)?, path)?;
        for dependency in &library.runtime_imports {
            visit(dependency, index, active, done, ordered)?
        }
        ordered.push((path.clone(), library.expand()?));
        active.pop();
        done.insert(name.into());
        Ok(())
    }
    let mut ordered = vec![];
    let (mut active, mut done) = (vec![], BTreeSet::new());
    for dependency in &engine.runtime_imports {
        visit(dependency, &index, &mut active, &mut done, &mut ordered)?
    }
    Ok(ordered)
}
pub fn prepare(
    here: &Path,
    path: &Path,
) -> Result<(PathBuf, BTreeMap<PathBuf, (PathBuf, Expansion)>), Failure> {
    let path = path.canonicalize()?;
    let mut engine = Engine::new(fs::read_to_string(&path)?, &path)?;
    let expansion = engine.expand()?;
    let directory = here.join(".generated").join(path.file_stem().unwrap());
    fs::create_dir_all(&directory)?;
    for p in files(&directory, "cinch")? {
        fs::remove_file(p)?
    }
    let mut origins = BTreeMap::new();
    for (library, expansion) in library_project(here, &engine)? {
        let target = directory.join(library.file_name().unwrap());
        fs::write(&target, &expansion.fragment.text)?;
        fs::write(
            target.with_extension("origins.json"),
            format!("{}\n", expansion.manifest().to_pretty()),
        )?;
        origins.insert(target, (library, expansion));
    }
    let output = directory.join("Main.cinch");
    fs::write(&output, &expansion.fragment.text)?;
    fs::write(
        output.with_extension("origins.json"),
        format!("{}\n", expansion.manifest().to_pretty()),
    )?;
    origins.insert(output.clone(), (path, expansion));
    Ok((output, origins))
}
fn mapped_position(expansion: &Expansion, line: usize, col: usize) -> (usize, usize) {
    let offset = expansion
        .fragment
        .text
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(|s| s.chars().count())
        .sum::<usize>()
        + col.saturating_sub(1);
    let Some(origin) = expansion
        .fragment
        .origins
        .get(offset.min(expansion.fragment.origins.len().saturating_sub(1)))
    else {
        return (line, col);
    };
    let (mut l, mut c) = (1, 1);
    for ch in expansion.source.chars().take(*origin) {
        if ch == '\n' {
            l += 1;
            c = 1
        } else {
            c += 1
        }
    }
    (l, c)
}
fn location(s: &str) -> Option<(usize, usize, usize)> {
    let (a, tail) = s.split_once(':')?;
    let (b, _) = tail.split_once(':')?;
    let n = a.len() + b.len() + 2;
    Some((a.parse().ok()?, b.parse().ok()?, n))
}
pub fn map_diagnostic(
    diagnostic: &str,
    generated: &Path,
    original: &Path,
    expansion: &Expansion,
) -> String {
    let prefix = format!("{}: ", generated.display());
    let marker = format!("(in {})", generated.display());
    let in_file = diagnostic.contains(&marker);
    let mut out = String::new();
    for line in diagnostic.split_inclusive('\n') {
        let mut current = line.to_owned();
        if let Some(p) = current.find(&prefix) {
            let at = p + prefix.len();
            if let Some((l, c, n)) = location(&current[at..]) {
                let (l, c) = mapped_position(expansion, l, c);
                current.replace_range(p..at + n, &format!("{}: {l}:{c}:", original.display()));
            }
        }
        if in_file && current.starts_with("cinch: ") {
            if let Some((l, c, n)) = location(&current[7..]) {
                let (l, c) = mapped_position(expansion, l, c);
                current.replace_range(..7 + n, &format!("cinch: {l}:{c}:"));
            }
        }
        out.push_str(&current.replace(&marker, &format!("(in {})", original.display())));
    }
    out
}
pub fn drive(here: &Path, mode: &str, path: &Path) -> Result<(i32, String, String), Failure> {
    let root = here
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| Failure::new(0, "invalid experiment root"))?;
    let executable = compiler(root)?;
    let (generated, origins) = prepare(here, path)?;
    let result = Command::new(executable)
        .arg(mode)
        .arg(generated)
        .output()?;
    let mut diagnostic = String::from_utf8_lossy(&result.stderr).into_owned();
    for (generated, (original, expansion)) in origins {
        diagnostic = map_diagnostic(&diagnostic, &generated, &original, &expansion);
    }
    Ok((
        result.status.code().unwrap_or(1),
        String::from_utf8_lossy(&result.stdout).into_owned(),
        diagnostic,
    ))
}
