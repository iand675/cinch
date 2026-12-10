//! The `meta/compiler` and `meta/derive` prelude modules: every builder a
//! rule can name must exist, have the specification's arity, and reach the
//! sink it builds a row for. Each case runs a real rule against a real
//! program, so a builder that only *resolves* (a stub whose row the sink
//! rejects) fails here.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn scratch_dir(tag: &str) -> PathBuf {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch_meta_compiler_{}_{tag}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// The binary locates the real `seed/prelude` from its own path, so these
/// cases exercise the modules as shipped rather than a synthetic base.
fn cinch_cmd(cwd: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(cwd);
    cmd
}

fn run_check(tag: &str, src: &str) -> (bool, String, String) {
    let dir = scratch_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).unwrap();
    let out = cinch_cmd(&dir)
        .args(["check", "Main.cinch"])
        .output()
        .expect("run cinch check");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A builder used as the payload of `insert compiler/Diagnostic` must produce
/// a row the sink accepts, and the diagnostic must carry the code and message
/// the builder was given.
#[test]
fn diag_builders_reach_the_diagnostic_sink() {
    for (tag, ctor) in [
        ("diag-error", "diag/error"),
        ("diag-warning", "diag/warning"),
        ("diag-hint", "diag/hint"),
        ("diag-info", "diag/info"),
    ] {
        let src = format!(
            "\
import meta/compiler (diag)

meta lint report = do
  insert compiler/Diagnostic ({ctor} \"{tag}-code\" 1 \"{tag} message\")

main: Int
main = 0
"
        );
        let (ok, stdout, stderr) = run_check(tag, &src);
        let all = format!("{stdout}{stderr}");
        // `Error` fails the build; the other severities report and exit 0.
        if ctor == "diag/error" {
            assert!(!ok, "{tag}: an Error diagnostic must fail the check:\n{all}");
        } else {
            assert!(ok, "{tag}: check failed:\n{all}");
        }
        assert!(
            all.contains(&format!("[{tag}-code]")),
            "{tag}: the diagnostic code must reach the sink:\n{all}"
        );
        assert!(
            all.contains(&format!("{tag} message")),
            "{tag}: the diagnostic message must reach the sink:\n{all}"
        );
    }
}

/// `diag/note`, `diag/path`, `diag/for-symbol`, and `diag/fix` each thread a
/// field onto the row a `diag/*` builder started, so the pipeline the
/// specification writes must survive to the sink.
#[test]
fn diag_decorators_thread_fields_onto_the_row() {
    let src = "\
import meta/compiler (diag)

meta lint report = do
  insert compiler/Diagnostic (
    diag/warning \"W-NOTES\" 1 \"decorated\"
      |> diag/note 2 \"a note\"
      |> diag/path [(1, \"defined here\"), (1, \"reached here\")]
      |> diag/for-symbol 'main
      |> diag/fix 1 \"replacement\" \"inline it\"
  )

main: Int
main = 0
";
    let (ok, stdout, stderr) = run_check("diag-decorators", src);
    let all = format!("{stdout}{stderr}");
    assert!(ok, "a decorated Warning must not fail the check:\n{all}");
    assert!(
        all.contains("[W-NOTES]") && all.contains("decorated"),
        "the decorated diagnostic must reach the sink:\n{all}"
    );
}

/// `decl/here` turns a `quote-value` template into a `compiler/ValueDecl`
/// row, and the emitted declaration is checked and linked, so the generated
/// `answer` is usable from `main`.
#[test]
fn decl_here_emits_a_usable_value_declaration() {
    let src = "\
import meta/compiler (decl)

meta gen-answer: Sym -> ValueDeclAst
meta gen-answer name = quote-value
  $(name): Int
  $(name) = 42

meta rule emit-answer = do
  insert compiler/ValueDecl (decl/here (gen-answer 'answer))

main: Int
main = if answer == 42 then 0 else 1
";
    let (ok, stdout, stderr) = run_check("decl-here", src);
    assert!(ok, "a generated `answer` must check and link:\n{stdout}{stderr}");
}
