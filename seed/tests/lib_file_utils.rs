//! `Effect.FileUtils` mutating operations and the pure `Data.Path`
//! Pathname operations (P40, the Ruby `FileUtils`/`Pathname` parity
//! target of design/stdlib-parity-ruby.md).
//!
//! The tree probe builds a real tree on disk through the capability:
//! `mkdir-p` creates a nested chain and is idempotent on the existing
//! directory, `cp` copies a file's contents, `mv` moves one, `rm-r`
//! removes a subtree, and `temp-file` creates two distinct empty files
//! under the platform temp directory (the emptiness and existence are
//! asserted from Rust on the paths the program records). The symlink
//! case is constructed from the RUST side (`std::os::unix::fs::symlink`
//! here) because the slice has no symlink-creation operation; the
//! program then `rm-r`s the link and Rust asserts the link is gone
//! while its target directory and the file inside it are untouched.
//!
//! Each check is a top-level `check-*` function returning 0 or its bit
//! and `main` sums them, so a nonzero exit code is a bitmask naming the
//! failed checks (bit 2^(k-1) for check k). The error probe exercises
//! one named `FileUtilsError` per check; the permission case is a third
//! probe, skipped when the process is privileged enough that the OS
//! would not refuse (a container running as root).
//!
//! The pure `Data.Path` operations are a table of hand-computed cases
//! across four small programs (basename/dirname, extname/stem and
//! absoluteness, normalize, relative-to), including `/a/b/../c` and a
//! leading `..` case.

mod common;

use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const FILE_UTILS: &str = include_str!("../prelude/effect/file-utils.cinch");

/// A vendored `Effect.Random` used while the module is still landing in
/// the prelude (its owner vendors the same copy beside `Main.cinch`); if
/// the prelude copy exists it is preferred, so once the module is
/// embedded the test exercises the real one. The surface used is
/// `random-hex :: using (io :: Io r) => Nat ->{IO r} String`.
fn random_standin_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "random_standin")
}

/// The prelude `Effect.Random` source when it is present, else the
/// vendored stand-in (the module is landing in the prelude in parallel).
fn random_source() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("prelude/effect/random.cinch");
    std::fs::read_to_string(&p).unwrap_or_else(|_| random_standin_src().to_string())
}

/// Compile and run a project (the module under test plus `Main.cinch`)
/// in a fresh temp directory, returning the exit code. The prelude is
/// large, so the compile runs on a thread with a generous stack (as
/// `tests/lib_find.rs` does).
fn run_main(name: &str, main_src: &str) -> i32 {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "cinch_fileutils_{}_{}_{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp project dir");
    for (file, src) in [
        ("FileUtils.cinch", FILE_UTILS.to_string()),
        ("Random.cinch", random_source()),
        ("Main.cinch", main_src.to_string()),
    ] {
        std::fs::write(dir.join(file), src).expect("write module");
    }
    match common::drive(Mode::Run, &dir, "Main.cinch", None) {
        Ok(code) => code,
        Err(e) => panic!("{name}: compilation failed: {e}"),
    }
}

/// A fresh empty scratch directory (each probe owns its tree).
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cinch_fileutils_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

/// A path as a Cinch string literal.
fn lit(p: &Path) -> String {
    let mut out = String::from("\"");
    for ch in p.to_string_lossy().chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn tree_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "tree_main")
}

#[test]
fn file_utils_builds_a_tree_and_removes_a_subtree() {
    let root = scratch("tree");
    // The symlink and its target come from Rust (no symlink-creation
    // operation exists in the capability).
    std::fs::create_dir_all(root.join("targetdir")).expect("target dir");
    std::fs::write(root.join("targetdir/keep.txt"), "keep").expect("target file");
    std::os::unix::fs::symlink(root.join("targetdir"), root.join("link")).expect("symlink");

    let src = tree_main_src().replace("__DIR__", &lit(&root));
    let code = run_main("tree", &src);
    assert_eq!(
        code, 0,
        "file-utils tree: bitmask {code} (1 mkdir-p, 2 cp, 4 mv, 8 rm-r, 16 symlink, 32 temp-file)"
    );

    // On-disk assertions, independent of the program's own bitmask.
    assert!(root.join("chain/a/b").is_dir(), "mkdir-p created the chain");
    assert_eq!(std::fs::read_to_string(root.join("copy.txt")).unwrap(), "hello");
    assert_eq!(std::fs::read_to_string(root.join("mdst.txt")).unwrap(), "move");
    assert!(!root.join("msrc.txt").exists(), "mv left the source behind");
    assert!(!root.join("tree").exists(), "rm-r left the subtree behind");

    // rm-r removed the LINK, not what it pointed at.
    assert!(
        std::fs::symlink_metadata(root.join("link")).is_err(),
        "rm-r did not remove the symlink"
    );
    assert!(root.join("targetdir").is_dir(), "rm-r followed the symlink to its target");
    assert_eq!(std::fs::read_to_string(root.join("targetdir/keep.txt")).unwrap(), "keep");

    // temp-file: two distinct empty regular files under the platform
    // temp directory.
    let recorded = std::fs::read_to_string(root.join("temp-paths.txt")).expect("temp-paths");
    let mut lines = recorded.lines();
    let p1 = PathBuf::from(lines.next().expect("first temp path"));
    let p2 = PathBuf::from(lines.next().expect("second temp path"));
    assert_ne!(p1, p2, "temp-file returned the same path twice");
    assert!(p1.starts_with(std::env::temp_dir()), "temp file outside the temp dir: {p1:?}");
    assert!(p2.starts_with(std::env::temp_dir()), "temp file outside the temp dir: {p2:?}");
    assert!(p1.is_file() && p2.is_file(), "temp-file did not create a regular file");
    assert_eq!(std::fs::metadata(&p1).unwrap().len(), 0, "temp-file is not empty");
    let name = p1.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("cinch-"), "temp name has no prefix: {name}");
    assert_eq!(name.len(), "cinch-".len() + 32, "temp name is not 16 hex bytes: {name}");
    let _ = std::fs::remove_file(&p1);
    let _ = std::fs::remove_file(&p2);
    let _ = std::fs::remove_dir_all(&root);
}

fn errors_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "errors_main")
}

#[test]
fn file_utils_reports_the_named_errors() {
    let root = scratch("errors");
    let src = errors_main_src().replace("__DIR__", &lit(&root));
    let code = run_main("errors", &src);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        code, 0,
        "file-utils errors: bitmask {code} (1 NotFound, 2 AlreadyExists, 4 IsADirectory, \
         8 NotADirectory, 16 IoError)"
    );
}

fn perm_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "perm_main")
}

/// Set a directory mode (the permission probe).
fn chmod(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(p).expect("metadata").permissions();
    perms.set_mode(mode);
    std::fs::set_permissions(p, perms).expect("set mode");
}

#[test]
fn cp_into_an_unwritable_directory_is_permission_denied() {
    let root = scratch("perm");
    std::fs::create_dir_all(root.join("ro")).expect("ro dir");
    std::fs::write(root.join("psrc.txt"), "data").expect("source file");
    chmod(&root.join("ro"), 0o000);
    // A privileged process (a root container) is not refused by the OS,
    // so the permission case cannot be observed and is skipped.
    let privileged = std::fs::write(root.join("ro/probe"), "x").is_ok();
    let _ = std::fs::remove_file(root.join("ro/probe"));
    if privileged {
        chmod(&root.join("ro"), 0o755);
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let src = perm_main_src().replace("__DIR__", &lit(&root));
    let code = run_main("perm", &src);
    chmod(&root.join("ro"), 0o755);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(code, 0, "permission probe: 0 expected (2 means the write succeeded): {code}");
}

fn path_basename_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "path_basename_main")
}

fn path_ext_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "path_ext_main")
}

fn path_norm_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "path_norm_main")
}

fn path_rel_main_src() -> &'static str {
    common::cinch_corpus::source("lib_file_utils", "path_rel_main")
}

#[test]
fn path_basename_and_dirname_table() {
    let code = run_main("path-basename", path_basename_main_src());
    assert_eq!(
        code, 0,
        "path basename/dirname: bitmask {code} (1,2,4 basename; 8,16,32,64 dirname; 128 basename)"
    );
}

#[test]
fn path_extname_stem_and_absoluteness_table() {
    let code = run_main("path-ext", path_ext_main_src());
    assert_eq!(
        code, 0,
        "path extname/stem/absolute: bitmask {code} (1..8 extname, 16 stem, 32..128 absolute)"
    );
}

#[test]
fn path_normalize_table() {
    let code = run_main("path-normalize", path_norm_main_src());
    assert_eq!(
        code, 0,
        "path normalize: bitmask {code} (1 /a/b/../c, 2 double pop, 4 leading .. kept, \
         8 absolute ... dropped, 16 dot, 32 trailing slash, 64 dot, 128 root)"
    );
}

#[test]
fn path_relative_to_and_corner_cases_table() {
    let code = run_main("path-relative", path_rel_main_src());
    assert_eq!(
        code, 0,
        "path relative-to/corners: bitmask {code} (1,2,4 relative-to, 8,16 normalize, 32 extname, \
         64 dirname, 128 basename)"
    );
}
