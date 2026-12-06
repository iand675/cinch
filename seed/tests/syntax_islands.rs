//! End-to-end verification of declarative syntax islands (`import syntax` + `<alias>!{...}`)
//! routed through `common::drive_with_profile` / `common::source_frontend` so every test
//! runs against both the Rust seed and Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const MALLEABLE_HTML_SYNTAX: &str =
    include_str!("../../experiments/malleable-syntax/syntax/html.syntax.json");
const MALLEABLE_ONCE_SYNTAX: &str =
    include_str!("../../experiments/malleable-syntax/syntax/once.syntax.json");
const MALLEABLE_MACHINE_SYNTAX: &str =
    include_str!("../../experiments/malleable-syntax/syntax/machine.syntax.json");
const MALLEABLE_UI_LIB: &str =
    include_str!("../../experiments/malleable-syntax/libraries/Ui.cinch");
const MALLEABLE_HTML_EXAMPLE: &str =
    include_str!("../../experiments/malleable-syntax/examples/Html.cinch");
const MALLEABLE_REACTIVE_EXAMPLE: &str =
    include_str!("../../experiments/malleable-syntax/examples/Reactive.cinch");

const WEB_HTML_SYNTAX: &str = include_str!("../../packages/web/syntax/html.syntax.json");
const WEB_LIVE_SYNTAX: &str = include_str!("../../packages/web/syntax/live.syntax.json");

fn fresh_project_dir(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch_syntax_islands_{tag}_{}_{}",
        std::process::id(),
        id
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, content) in files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create project parent dir");
        }
        std::fs::write(&path, content).expect("write project file");
    }
    dir
}

fn build_and_run_leaks_clean(dir: &Path, entry: &str, exe_name: &str) {
    let exe = dir.join(exe_name);
    common::drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        dir,
        entry,
        Some(exe.clone()),
        &TargetProfile::native(),
    )
    .unwrap_or_else(|e| panic!("build {entry} in {}: {e}", dir.display()));

    let output = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "64M")
        .output()
        .unwrap_or_else(|e| panic!("run {exe_name}: {e}"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{entry} exited {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "expected leaked=0 for {entry}, got stderr:\n{stderr}"
    );
}

#[test]
fn malleable_html_and_reactive_examples_compile_and_run_clean() {
    let dir_html = fresh_project_dir(
        "malleable_html",
        &[
            ("syntax/html.syntax.json", MALLEABLE_HTML_SYNTAX),
            ("syntax/once.syntax.json", MALLEABLE_ONCE_SYNTAX),
            ("examples/Ui.cinch", MALLEABLE_UI_LIB),
            ("examples/Html.cinch", MALLEABLE_HTML_EXAMPLE),
        ],
    );
    build_and_run_leaks_clean(&dir_html, "examples/Html.cinch", "malleable-html-bin");
    common::cleanup(&dir_html);

    let dir_reactive = fresh_project_dir(
        "malleable_reactive",
        &[
            ("syntax/html.syntax.json", MALLEABLE_HTML_SYNTAX),
            ("syntax/machine.syntax.json", MALLEABLE_MACHINE_SYNTAX),
            ("examples/Ui.cinch", MALLEABLE_UI_LIB),
            ("examples/Reactive.cinch", MALLEABLE_REACTIVE_EXAMPLE),
        ],
    );
    build_and_run_leaks_clean(
        &dir_reactive,
        "examples/Reactive.cinch",
        "malleable-reactive-bin",
    );
    common::cleanup(&dir_reactive);
}

#[test]
fn web_html_and_live_syntax_descriptors_expand_compile_and_run() {
    let stub_web_html = r#"module Web.Html where
  import Algebra.Semigroup
  import Data.List
  import Data.String
  export attr, bool-attr, html-el, html-text, html-raw, html-node, html-frag, html-comment, html-attr, html-bool-attr, html-on, render

  attr :: String -> String -> String
  attr k v = " " <> k <> "=\"" <> v <> "\""

  bool-attr :: String -> String
  bool-attr k = " " <> k

  html-el :: String -> List String -> List String -> String
  html-el tag attrs children =
    "<" <> tag <> string-concat-all attrs <> ">" <> string-concat-all children <> "</" <> tag <> ">"

  html-text :: String -> String
  html-text s = s

  html-raw :: String -> String
  html-raw s = s

  html-node :: String -> String
  html-node s = s

  html-frag :: List String -> String
  html-frag xs = string-concat-all xs

  html-comment :: String -> String
  html-comment s = "<!--" <> s <> "-->"

  html-attr :: String -> String -> String
  html-attr k v = " " <> k <> "=\"" <> v <> "\""

  html-bool-attr :: String -> String
  html-bool-attr k = " " <> k

  html-on :: String -> String -> String
  html-on ev cb = " on:" <> ev <> "=" <> cb

  render :: String -> String
  render s = s
"#;

    let stub_web_live = r#"module Web.Live.Template where
  import Algebra.Semigroup
  import Data.Bool
  import Data.List
  import Data.String
  export live-el, live-text, live-dyn-text, live-raw, live-node, live-frag, live-comment
  export live-attr, live-bool-attr, live-dyn-attr, live-event, live-when, live-each

  live-el :: String -> List String -> List String -> String
  live-el tag attrs children =
    "<" <> tag <> string-concat-all attrs <> ">" <> string-concat-all children <> "</" <> tag <> ">"

  live-text :: String -> String
  live-text s = s

  live-dyn-text :: String -> String
  live-dyn-text s = s

  live-raw :: String -> String
  live-raw s = s

  live-node :: String -> String
  live-node s = s

  live-frag :: List String -> String
  live-frag xs = string-concat-all xs

  live-comment :: String -> String
  live-comment s = "<!--" <> s <> "-->"

  live-attr :: String -> String -> String
  live-attr k v = " " <> k <> "=\"" <> v <> "\""

  live-bool-attr :: String -> String
  live-bool-attr k = " " <> k

  live-dyn-attr :: String -> String -> String
  live-dyn-attr k v = " " <> k <> "=\"" <> v <> "\""

  live-event :: String -> String -> String
  live-event ev name = " phx-" <> ev <> "=\"" <> name <> "\""

  live-when :: Bool -> String -> String -> String
  live-when cond yes no = if cond then yes else no

  live-each :: forall a. List a -> (a -> String) -> String
  live-each xs f = string-concat-all (map f xs)
"#;

    let main_src = r#"module Main where
  import Algebra.Semigroup
  import Data.Bool
  import Data.Int
  import Data.List
  import Data.Nat
  import Data.String
  import Text.Show
  import Web.Html as Html
  import Web.Live.Template as Live
  import syntax "../syntax/html.syntax.json" as html
  import syntax "../syntax/live.syntax.json" as live

  badge :: String -> String
  badge label = html!{<span class="badge" hidden>#{label} &amp; &#x1f98a;</span>}

  panel :: Nat -> List String -> String
  panel count items =
    let rendered = live!{
      <section id="panel" data-n={nat-to-string count}>
        @if {count > 0} {
          <ul>
            @for item in {items} {
              <li phx-click="select">#{item}</li>
            }
          </ul>
        } @else {
          <p>Empty</p>
        }
        {Live.live-node (html!{<em>{badge "ready"}</em>})}
      </section>
    } in
    rendered

  main :: Int
  main =
    let h = badge "Hi" in
    let p = panel 2 ["one", "two"] in
    let b = string-has-substring "Hi" h && string-has-substring "\u{1f98a}" h in
    let lp = string-has-substring "<li phx-click=\"select\">one</li>" p && string-has-substring "<em><span class=\"badge\" hidden>" p in
    if b && lp then 0 else 1
"#;
    let dir = fresh_project_dir(
        "web_descriptors",
        &[
            ("syntax/html.syntax.json", WEB_HTML_SYNTAX),
            ("syntax/live.syntax.json", WEB_LIVE_SYNTAX),
            ("app/Web.Html.cinch", stub_web_html),
            ("app/Web.Live.Template.cinch", stub_web_live),
            ("app/Main.cinch", main_src),
        ],
    );
    build_and_run_leaks_clean(&dir, "app/Main.cinch", "web-descriptors-bin");
    common::cleanup(&dir);
}

#[test]
fn multi_module_isolation_and_multiline_layout_preservation() {
    let dir = fresh_project_dir(
        "multi_module",
        &[
            ("syntax/html.syntax.json", MALLEABLE_HTML_SYNTAX),
            ("app/Ui.cinch", MALLEABLE_UI_LIB),
            (
                "app/ModA.cinch",
                r#"module ModA where
  import Data.String
  import Ui
  import syntax "../syntax/html.syntax.json" as html
  export render-a
  render-a :: String -> String
  render-a name =
    let inner = html!{
      <div>
        <span>{name}</span>
      </div>
    } in
    render inner
"#,
            ),
            (
                "app/ModB.cinch",
                r#"module ModB where
  import Data.String
  import Ui
  import syntax "../syntax/html.syntax.json" as h
  export render-b
  render-b :: String -> String
  render-b label = render (h!{<p>{label}</p>})
"#,
            ),
            (
                "app/Main.cinch",
                r#"module Main where
  import Data.Bool
  import Data.Int
  import Data.String
  import ModA
  import ModB
  main :: Int
  main =
    let html = 7 in
    let a = render-a "Ada" in
    let b = render-b "Ok" in
    let has-a = string-has-substring "<div>" a && string-has-substring "<span>Ada</span>" a && string-has-substring "</div>" a in
    if html == 7 && has-a && b == "<p>Ok</p>" then 0 else 1
"#,
            ),
        ],
    );
    build_and_run_leaks_clean(&dir, "app/Main.cinch", "multi-mod-bin");
    common::cleanup(&dir);
}

#[test]
fn syntax_islands_reject_negative_cases() {
    // 1. #[no-macros] refuses import syntax
    let dir_nomacro = fresh_project_dir(
        "neg_no_macros",
        &[
            ("html.syntax.json", MALLEABLE_HTML_SYNTAX),
            ("Ui.cinch", MALLEABLE_UI_LIB),
            (
                "Main.cinch",
                r#"#[no-macros]
module Main where
  import Ui
  import syntax "html.syntax.json" as html
  main :: Int
  main = 0
"#,
            ),
        ],
    );
    let err = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir_nomacro,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect_err("expected #[no-macros] to refuse import syntax");
    assert!(err.contains("no-macros"), "unexpected error: {err}");
    common::cleanup(&dir_nomacro);

    // 2. Duplicate alias in the same module
    let dir_dup = fresh_project_dir(
        "neg_dup_alias",
        &[
            ("html.syntax.json", MALLEABLE_HTML_SYNTAX),
            ("Ui.cinch", MALLEABLE_UI_LIB),
            (
                "Main.cinch",
                r#"module Main where
  import Ui
  import syntax "html.syntax.json" as html
  import syntax "html.syntax.json" as html
  main :: Int
  main = 0
"#,
            ),
        ],
    );
    let err = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir_dup,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect_err("expected duplicate syntax alias to fail");
    assert!(
        err.to_lowercase().contains("duplicate") || err.contains("html"),
        "unexpected duplicate error: {err}"
    );
    common::cleanup(&dir_dup);

    // 3. Missing syntax file
    let dir_missing = fresh_project_dir(
        "neg_missing_file",
        &[(
            "Main.cinch",
            r#"module Main where
  import syntax "does-not-exist.syntax.json" as ghost
  main :: Int
  main = 0
"#,
        )],
    );
    let err = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir_missing,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect_err("expected missing syntax file to fail");
    assert!(!err.trim().is_empty(), "empty error message");
    common::cleanup(&dir_missing);

    // 4. Malformed island payload
    let dir_bad_island = fresh_project_dir(
        "neg_bad_island",
        &[
            ("html.syntax.json", MALLEABLE_HTML_SYNTAX),
            ("Ui.cinch", MALLEABLE_UI_LIB),
            (
                "Main.cinch",
                r#"module Main where
  import Ui
  import syntax "html.syntax.json" as html
  bad = html!{<div><span></div>}
  main :: Int
  main = 0
"#,
            ),
        ],
    );
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir_bad_island,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect_err("expected mismatched HTML closing tag inside island to fail");
    common::cleanup(&dir_bad_island);
}

#[test]
fn cinch_authored_syntax_declarations_and_module_imports_work_end_to_end() {
    // 1. Author two syntax islands directly in a Cinch module (no JSON files),
    //    use one inside its defining module, and import both in `Main` using
    //    `import syntax TagDsl as tag` and `import syntax TagDsl (kv as pair)`.
    let dsl_mod = r#"module TagDsl where
  import Algebra.Semigroup
  import Data.String
  export mk-tag, mk-pair, self-tagged

  mk-tag :: String -> String -> String
  mk-tag name body = "<" <> name <> ">" <> body <> "</" <> name <> ">"

  mk-pair :: String -> Int -> String
  mk-pair k v = k <> "=" <> int-to-string v

  syntax tag where
    entry root

    helpers
      mk = TagDsl.mk-tag

    rule root = "<" name:(quote (/[a-z][a-z0-9-]*/ raw label "tag")) ">" body:host "</" close:(quote (/[a-z][a-z0-9-]*/ label "closing tag")) ">" "}"
      where equal name close
      => "(${@mk} ${name} (${body}))"

  syntax kv where
    entry root

    helpers
      pair = TagDsl.mk-pair

    rule root = k:(quote (/[a-z][a-z0-9_-]*/ label "key")) "=" v:host "}"
      => "(${@pair} ${k} (${v}))"

  self-tagged :: String -> String
  self-tagged msg = tag!{<b>{msg}</b>}
"#;

    let main_src = r#"module Main where
  import TagDsl as TagDsl
  import syntax TagDsl as tag
  import syntax TagDsl (kv as pair)

  main :: Int
  main =
    let a = TagDsl.self-tagged "ok" in
    let b = tag!{<p>{"hi"}</p>} in
    let c = pair!{count={42}} in
    if a == "<b>ok</b>" && b == "<p>hi</p>" && c == "count=42" then 0 else 1
"#;

    let dir = fresh_project_dir("cinch_authored_dsl", &[("TagDsl.cinch", dsl_mod), ("Main.cinch", main_src)]);
    build_and_run_leaks_clean(&dir, "Main.cinch", "cinch_authored_dsl_bin");
    common::cleanup(&dir);

    // 2. Negative case: importing a non-existent syntax name from a Cinch module fails.
    let dir_bad = fresh_project_dir(
        "cinch_authored_missing_name",
        &[
            ("TagDsl.cinch", dsl_mod),
            (
                "Main.cinch",
                r#"module Main where
  import TagDsl as TagDsl
  import syntax TagDsl (nonexistent)
  main :: Int
  main = 0
"#,
            ),
        ],
    );
    let err = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir_bad,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect_err("expected missing syntax name in module to fail");
    assert!(err.contains("nonexistent"), "unexpected error: {err}");
    common::cleanup(&dir_bad);

    // 3. Negative case: mismatched closing tag in Cinch-authored `where equal` fails.
    let dir_mismatch = fresh_project_dir(
        "cinch_authored_mismatch",
        &[
            ("TagDsl.cinch", dsl_mod),
            (
                "Main.cinch",
                r#"module Main where
  import TagDsl as TagDsl
  import syntax TagDsl (tag)
  bad :: String
  bad = tag!{<b>{"oops"}</i>}
  main :: Int
  main = 0
"#,
            ),
        ],
    );
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir_mismatch,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect_err("expected mismatched closing tag to fail");
    common::cleanup(&dir_mismatch);
}

