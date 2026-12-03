use crate::{
    drive::library_project,
    engine::{utf16_offset, utf16_position, Engine, Expansion, Failure},
};
use std::{fs, path::Path};
fn expand(here: &Path, body: &str, name: &str) -> Result<Expansion, Failure> {
    let source = format!("import syntax \"../syntax/{name}.syntax.json\" as {name}\n{body}");
    Engine::new(source, &here.join("examples/Test.cinch"))?.expand()
}
fn require(condition: bool, reason: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(reason.into())
    }
}
fn contains(text: &str, needle: &str) -> Result<(), String> {
    require(
        text.contains(needle),
        &format!("missing {needle:?} in {text}"),
    )
}
pub fn run_tests(here: &Path) -> Result<usize, String> {
    let mut count = 0;
    macro_rules! case {
        ($name:literal,$body:block) => {{
            let result = (|| -> Result<(), String> { $body })();
            result.map_err(|e| format!("engine::{}: {e}", $name))?;
            count += 1;
            println!("ok engine::{}", $name);
        }};
    }
    macro_rules! ex {
        ($body:expr) => {
            expand(here, $body, "html").map_err(|e| e.to_string())?
        };
        ($body:expr,$name:expr) => {
            expand(here, $body, $name).map_err(|e| e.to_string())?
        };
    }
    case!("html_is_a_library_not_a_builtin", {
        let r = ex!("html!{<div title={\"<not a tag>\"}>hello {name}</div>}");
        for s in [
            "Ui.element \"div\"",
            "Ui.child (name)",
            "Ui.attribute \"title\" (\"<not a tag>\")",
        ] {
            contains(&r.fragment.text, s)?
        }
        require(
            r.trace.iter().any(|t| t.get_str("rule") == Some("element")),
            "missing element trace",
        )
    });
    case!("second_library_and_fresh_name_avoidance", {
        let r = ex!(
            "__syntax_1_once = 9\nonce!{ {f x} as y in {y + y} }",
            "once"
        );
        contains(&r.fragment.text, "let __syntax_2_once = (f x)")?;
        require(
            r.fragment.text.matches("f x").count() == 1,
            "duplicated evaluation",
        )
    });
    case!("tag_mismatch_and_unfinished_code", {
        for s in ["html!{<div></span>}", "html!{<div>{hello", "html!{<div>"] {
            require(expand(here, s, "html").is_err(), s)?
        }
        Ok(())
    });
    case!("nested_comments_strings_characters_and_tick_names", {
        contains(
            &ex!("html!{<p>{let x = \"}\" in {- { {- } -} -} f 'name '}' x}</p>}")
                .fragment
                .text,
            "f 'name '}' x",
        )
    });
    case!("nested_extension_inside_host_expression", {
        let r = ex!("html!{<div>{if ok then html!{<b>yes</b>} else html!{<i>no</i>}}</div>}");
        require(
            !r.fragment.text.contains("html!{"),
            "nested extension survived",
        )?;
        contains(&r.fragment.text, "if ok then (Ui.fragment")
    });
    case!("strings_and_comments_do_not_activate_syntax", {
        let s = "\"html!{<bad>}\" -- html!{broken\n{- html!{broken -}\n";
        contains(&ex!(s).fragment.text, s)
    });
    case!("source_map_round_trip_and_unicode", {
        let r = ex!("html!{<p>🦊 {person.name}</p>}");
        let offset = r.source[..r.source.find("person").unwrap()].chars().count();
        let original = utf16_position(&r.source, offset);
        let generated = r
            .generated_position(original.0, original.1)
            .ok_or("missing copied origin")?;
        require(
            r.original_position(generated.0, generated.1) == original,
            "source map round trip failed",
        )?;
        require(utf16_offset("🦊abc", 0, 2) == 1, "UTF16 astral scalar")
    });
    case!("no_ambient_grammar", {
        let s = "html!{<p>hello</p>}";
        let r = Engine::new(s.into(), &here.join("examples/Test.cinch"))
            .map_err(|e| e.to_string())?
            .expand()
            .map_err(|e| e.to_string())?;
        require(r.fragment.text == s, "ambient grammar activated")
    });
    case!("duplicate_imports_refused", {
        let s = "import syntax \"../syntax/html.syntax.json\" as h\n".repeat(2);
        let e = Engine::new(s, &here.join("examples/T.cinch")).unwrap_err();
        contains(&e.message, "duplicate")
    });
    case!("macro_policy_cannot_be_laundered", {
        let e = expand(here, "#[no-macros]\nanswer = html!{<p>x</p>}", "html").unwrap_err();
        contains(&e.message, "no-macros")
    });
    case!("left_recursion_is_bounded", {
        let scratch = crate::Scratch::new("syntax-recursion").map_err(|e| e.to_string())?;
        fs::write(
            scratch.path.join("bad.json"),
            r#"{"version":1,"entry":"root","rules":{"root":{"pattern":{"ref":"root"}}}}"#,
        )
        .map_err(|e| e.to_string())?;
        let r = Engine::new(
            "import syntax \"bad.json\" as bad\nbad!{}".into(),
            &scratch.path.join("T.cinch"),
        )
        .and_then(|mut e| e.expand());
        contains(&r.unwrap_err().message, "left recursion")
    });
    case!("import_in_multiline_string_is_inert", {
        let e = Engine::new(
            "\"start\nimport syntax \"missing.json\" as h\nend\"".into(),
            &here.join("examples/T.cinch"),
        )
        .map_err(|e| e.to_string())?;
        require(
            e.grammars.is_empty(),
            "import in multiline host string activated",
        )
    });
    case!("import_in_raw_markup_is_inert", {
        let r = ex!("html!{<p>\nimport syntax \"missing.json\" as evil\n</p>}");
        require(r.imports.len() == 1, "raw markup import activated")?;
        contains(&r.fragment.text, "missing.json")
    });
    case!("module_scope_is_never_silently_widened", {
        let s="module A where\n  import syntax \"../syntax/html.syntax.json\" as html\n  x = html!{<p>a</p>}\nmodule B where\n  y = 0\n";
        let e = Engine::new(s.into(), &here.join("examples/T.cinch")).unwrap_err();
        contains(&e.message, "one module")
    });
    case!("html_fragments_and_self_closing_components", {
        let r = ex!("html!{<><input disabled/><Button onClick={\\() -> 7}/></>}");
        contains(&r.fragment.text, "Ui.attribute \"disabled\" True")?;
        contains(&r.fragment.text, "Ui.component-Button")
    });
    case!("input_budget_is_checked_before_parsing", {
        let e = Engine::new("x".repeat(1_000_001), &here.join("examples/T.cinch")).unwrap_err();
        contains(&e.message, "input budget")
    });
    case!(
        "declarative_projection_generates_participant_specific_apis",
        {
            let path = here.join("libraries/Checkout.cinch");
            let s = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let a = Engine::new(s.clone(), &path)
                .and_then(|mut e| e.expand())
                .map_err(|e| e.to_string())?;
            for n in [
                "send-Checkout-Buyer-Order ::",
                "receive-Checkout-Shop-Order ::",
                "choose-Checkout-Approved ::",
                "offer-Checkout-Shop ::",
            ] {
                contains(&a.fragment.text, n)?
            }
            require(
                !a.fragment.text.contains("send-Checkout-Bank-Order ::"),
                "unprojected participant API leaked",
            )?;
            let b = Engine::new(s, &path)
                .and_then(|mut e| e.expand())
                .map_err(|e| e.to_string())?;
            require(
                a.fragment.text == b.fragment.text,
                "nondeterministic projection",
            )
        }
    );
    case!("projection_checks_roles_and_names_before_emitting_code", {
        let path = here.join("libraries/Checkout.cinch");
        let s = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        for (old, new, reason) in [
            (
                "Bank -> Shop : Receipt",
                "Intruder -> Shop : Receipt",
                "not declared",
            ),
            ("Buyer; Shop; Bank;", "Buyer; Buyer; Bank;", "duplicate"),
        ] {
            let e = Engine::new(s.replace(old, new), &path)
                .and_then(|mut e| e.expand())
                .unwrap_err();
            contains(&e.message, reason)?
        }
        Ok(())
    });
    case!("only_declared_library_dependencies_are_expanded", {
        for (file, names) in [
            ("Html", vec!["Ui"]),
            ("Choreography", vec!["LocalWire", "Checkout"]),
        ] {
            let path = here.join(format!("examples/{file}.cinch"));
            let e = Engine::new(fs::read_to_string(&path).map_err(|e| e.to_string())?, &path)
                .map_err(|e| e.to_string())?;
            let libs = library_project(here, &e).map_err(|e| e.to_string())?;
            require(
                libs.iter()
                    .map(|(p, _)| p.file_stem().unwrap().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    == names,
                "library dependency order",
            )?;
            if file == "Choreography" {
                contains(
                    &libs.last().unwrap().1.fragment.text,
                    "send-Checkout-Buyer-Order",
                )?
            }
        }
        Ok(())
    });
    case!("runtime_imports_in_host_strings_and_markup_are_inert", {
        for(s,names)in[("import Ui\n\"start\nimport Checkout\nend\"\n",vec!["Ui"]),("import syntax \"../syntax/html.syntax.json\" as html\nhtml!{<p>\nimport Checkout\n</p>}",vec![])]{let e=Engine::new(s.into(),&here.join("examples/T.cinch")).map_err(|e|e.to_string())?;require(e.runtime_imports==names,"runtime imports leaked from host strings or markup")?}
        Ok(())
    });
    case!("canonical_expansions", {
        for directory in ["examples", "libraries"] {
            for path in
                crate::drive::files(&here.join(directory), "cinch").map_err(|e| e.to_string())?
            {
                let source = fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let a = Engine::new(source.clone(), &path)
                    .and_then(|mut e| e.expand())
                    .map_err(|e| e.to_string())?;
                let b = Engine::new(source, &path)
                    .and_then(|mut e| e.expand())
                    .map_err(|e| e.to_string())?;
                require(
                    a.fragment.text == b.fragment.text && a.manifest() == b.manifest(),
                    "noncanonical repeated expansion",
                )?;
                require(
                    a.fragment.text.chars().count() == a.fragment.origins.len()
                        && a.fragment.origins.len() == a.fragment.copied.len(),
                    "source map shape",
                )?
            }
        }
        Ok(())
    });
    Ok(count)
}
