//! Consumer semantics for `Text.User` and `Effect.User`:
//!   1. Canonical documentation on every declaration in both modules.
//!   2. Pure parsing and lookup of `/etc/passwd`, `/etc/group`, and Linux
//!      `/proc/self/status` records (`parse-passwd`, `parse-group`,
//!      `parse-proc-status`, `lookup-user-in`, `lookup-user-id-in`,
//!      `lookup-group-in`, `lookup-group-id-in`, `user-group-ids-in`,
//!      `user-error-message`, and structural equality).
//!   3. Hermetic file-backed lookups against temporary passwd and group files
//!      (`user-lookup-in-file`, `user-lookup-id-in-file`,
//!      `user-lookup-group-in-file`, `user-lookup-group-id-in-file`,
//!      `user-group-ids-in-file`, and missing-file `UserIoError`).
//!   4. Live operating system lookups (`user-current`, `user-lookup`,
//!      `user-lookup-id`, `user-lookup-group`, `user-lookup-group-id`,
//!      `user-group-ids`) cross-checked against host `id` and `HOME`.

mod common;

use std::path::Path;
use std::process::Command;

const TEXT_USER: &str = include_str!("../prelude/text/user.cinch");
const EFFECT_USER: &str = include_str!("../prelude/effect/user.cinch");

fn run_user_program(tag: &str, main_src: &str) -> i32 {
    let dir = common::project(
        tag,
        &[
            ("text/user.cinch", TEXT_USER),
            ("effect/user.cinch", EFFECT_USER),
            ("Main.cinch", main_src),
        ],
    );
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    code
}

fn cinch_str(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn cinch_path(p: &Path) -> String {
    cinch_str(&p.to_string_lossy())
}

fn cmd_stdout(prog: &str, args: &[&str]) -> String {
    let out = Command::new(prog)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("failed to run {prog} {args:?}: {e}"));
    assert!(
        out.status.success(),
        "{prog} {args:?} exited with {:?}",
        out.status
    );
    String::from_utf8(out.stdout)
        .expect("UTF-8 command output")
        .trim()
        .to_string()
}

/// Every declaration in `Text.User` carries canonical non-legacy documentation.
#[test]
fn text_user_declarations_have_canonical_documentation() {
    common::assert_documented("Text.User", TEXT_USER);
}

/// Every declaration in `Effect.User` carries canonical non-legacy documentation.
#[test]
fn effect_user_declarations_have_canonical_documentation() {
    common::assert_documented("Effect.User", EFFECT_USER);
}

/// Pure parsing and lookup over passwd, group, and `/proc/self/status` text.
#[test]
fn user_pure_passwd_group_and_proc_status_parsing() {
    let main_src = common::cinch_corpus::source("lib_user", "user_pure_passwd_group_and_proc_status_parsing");

    let code = run_user_program("user-pure", main_src);
    assert_eq!(code, 0, "user-pure: check bitmask {code}");
}

/// Hermetic file-backed lookups against custom temporary passwd and group files.
#[test]
fn user_hermetic_file_lookups() {
    let scratch = std::env::temp_dir().join(format!("cinch_user_hermetic_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).expect("create scratch dir");

    let passwd_file = scratch.join("passwd");
    let group_file = scratch.join("group");
    let missing_file = scratch.join("missing");

    std::fs::write(
        &passwd_file,
        concat!(
            "# synthetic passwd\n",
            "root:x:0:0:root:/root:/bin/bash\n",
            "alice:x:1000:1000:Alice Example,Room 1:/home/alice:/bin/zsh\r\n",
            "bob:x:1001:1001:Bob Builder:/home/bob\n",
            "soren:x:1002:1002:Søren Kierkegaard,Copenhagen:/home/soren:/bin/sh\n",
        ),
    )
    .expect("write synthetic passwd");

    std::fs::write(
        &group_file,
        concat!(
            "# synthetic group\n",
            "root:x:0:\n",
            "staff:x:50:alice,bob\r\n",
            "wheel:x:10:alice,,soren\n",
            "alice:x:1000:alice\n",
            "docker:x:990:alice\n",
        ),
    )
    .expect("write synthetic group");

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_user", "user_hermetic_file_lookups"), &[("passwd", &(cinch_path(&passwd_file)).to_string()), ("group", &(cinch_path(&group_file)).to_string()), ("missing", &(cinch_path(&missing_file)).to_string())]);

    let code = run_user_program("user-hermetic", &main_src);
    let _ = std::fs::remove_dir_all(&scratch);
    assert_eq!(code, 0, "user-hermetic: check bitmask {code}");
}

/// Live OS checks matching the running process's host identity (`id -u`, `id -un`, `id -g`, `id -G`, `HOME`).
#[test]
fn user_live_system_lookups() {
    let uid = cmd_stdout("id", &["-u"]);
    let uname = cmd_stdout("id", &["-un"]);
    let gid = cmd_stdout("id", &["-g"]);
    let gname = cmd_stdout("id", &["-gn"]);
    let gids_raw = cmd_stdout("id", &["-G"]);
    let gids_list = format!(
        "[{}]",
        gids_raw
            .split_whitespace()
            .map(cinch_str)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let home = std::env::var("HOME").unwrap_or_default();

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_user", "user_live_system_lookups"), &[("exp_home", &(cinch_str(&home)).to_string()), ("exp_uid", &(cinch_str(&uid)).to_string()), ("exp_uname", &(cinch_str(&uname)).to_string()), ("exp_gid", &(cinch_str(&gid)).to_string()), ("exp_gname", &(cinch_str(&gname)).to_string()), ("exp_gids", &(gids_list).to_string())]);

    let code = run_user_program("user-live", &main_src);
    assert_eq!(code, 0, "user-live: check bitmask {code}");
}
