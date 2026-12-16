//! Exercise the complete foreign-export path from Cinch to a real C++ host.
mod common;
use cinch::cxx::{self, Bindings};
use std::{path::Path, process::Command};

fn example() -> Bindings {
    serde_json::from_str(include_str!("../../examples/cxx/exports/bindings.json")).unwrap()
}
fn copy_example(from: &Path, to: &Path, files: &[&str]) {
    for file in files {
        std::fs::create_dir_all(to.join(file).parent().unwrap()).unwrap();
        std::fs::copy(from.join(file), to.join(file)).unwrap();
    }
}
fn run(command: &mut Command) -> std::process::Output {
    let output = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(
        output.status.success(),
        "{command:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn cpp_classes_call_cinch_keep_independent_state_and_destroy_once() {
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../examples/cxx/exports"
    ));
    copy_example(
        source,
        dir.path(),
        &[
            "bindings.json",
            "logic.cinch",
            "Lifecycle.cpp",
            "host.cpp",
            "host.c",
        ],
    );
    let out = dir.path().join("build");
    assert_eq!(
        cxx::cli(&[
            "build".into(),
            dir.path()
                .join("bindings.json")
                .to_string_lossy()
                .into_owned(),
            "--out-dir".into(),
            out.to_string_lossy().into_owned()
        ]),
        0
    );
    let host = out.join("host");
    run(
        Command::new(std::env::var("CINCH_CXX").unwrap_or_else(|_| "c++".into()))
            .arg("-std=c++17")
            .arg(dir.path().join("host.cpp"))
            .arg("-I")
            .arg(&out)
            .arg("-L")
            .arg(&out)
            .arg("-lhost-api")
            .arg(format!("-Wl,-rpath,{}", out.display()))
            .arg("-o")
            .arg(&host),
    );
    let host_run = run(Command::new(&host).env("CINCH_ALLOC_STATS", "1"));
    let stderr = String::from_utf8_lossy(&host_run.stderr);
    let stats = stderr
        .lines()
        .find(|line| line.starts_with("cinch-alloc:"))
        .expect("the exported heap computation must exercise allocation");
    assert!(
        stats.split_whitespace().any(|word| word == "live=0"),
        "{stats}"
    );
    assert!(!stats.contains(" peak=0 "), "{stats}");
    if cfg!(target_os = "linux") {
        let dynamic = run(Command::new("readelf")
            .arg("-d")
            .arg(out.join("libhost-api.so")));
        assert!(!String::from_utf8_lossy(&dynamic.stdout).contains("TEXTREL"));
        let symbols = run(Command::new("nm")
            .args(["-D", "--defined-only"])
            .arg(out.join("libhost-api.so")));
        let symbols = String::from_utf8_lossy(&symbols.stdout);
        assert!(symbols.contains("cinch_export_host_api_Counter_add"));
        assert!(
            !symbols.lines().any(|line| line.ends_with(" cinch_alloc")),
            "each library must keep its runtime private"
        );
    }
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(out.join("build/host-api-library.manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["link"]["shared"], true);
    assert_eq!(
        manifest["link"]["native_objects"].as_array().unwrap().len(),
        2
    );
    assert_eq!(
        manifest["link"]["native_objects"][0]["hash"]
            .as_str()
            .unwrap(),
        cinch::interface::content_hash_bytes(&std::fs::read(out.join("native-0.o")).unwrap())
    );
    let c_host = out.join("c-host");
    run(Command::new("cc")
        .arg(dir.path().join("host.c"))
        .arg("-I")
        .arg(&out)
        .arg("-L")
        .arg(&out)
        .arg("-lhost-api")
        .arg(format!("-Wl,-rpath,{}", out.display()))
        .arg("-o")
        .arg(&c_host));
    run(&mut Command::new(&c_host));
    // Failed relinks must preserve the working library for a running host.
    let library = out.join(if cfg!(target_os = "macos") {
        "libhost-api.dylib"
    } else {
        "libhost-api.so"
    });
    let good_bytes = std::fs::read(&library).unwrap();
    let bad = out.join("bad.o");
    std::fs::write(&bad, "invalid object bytes").unwrap();
    let opts = cinch::driver::DriverOptions {
        shared: true,
        native_objects: vec![bad],
        ..Default::default()
    };
    assert!(cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &out.join("host-api-library.cinch"),
        Some(&library),
        &opts
    )
    .is_err());
    assert_eq!(std::fs::read(&library).unwrap(), good_bytes);
    run(&mut Command::new(&host));
}

#[test]
fn export_metadata_rejects_unsafe_or_ambiguous_shapes_before_output() {
    let json = serde_json::to_value(
        serde_json::from_str::<serde_json::Value>(include_str!(
            "../../examples/cxx/exports/bindings.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let mut invalid = json.clone();
    invalid["export_classes"][0]["fields"][0]["type"] = "I8".into();
    invalid["export_classes"][0]["fields"][0]["initial"] = 1000.into();
    assert!(cxx::generate(&serde_json::from_value::<Bindings>(invalid).unwrap()).is_err());
    let mut invalid = json.clone();
    invalid["export_classes"][0]["methods"][0]["name"] = "get_count".into();
    assert!(cxx::generate(&serde_json::from_value::<Bindings>(invalid).unwrap()).is_err());
    let mut invalid = json.clone();
    invalid["export_classes"][0]["methods"][0]["name"] = "create".into();
    assert!(cxx::generate(&serde_json::from_value::<Bindings>(invalid).unwrap()).is_err());
    let mut invalid = json;
    invalid["exports"][0]["function"] = "logic/add; injected".into();
    assert!(cxx::generate(&serde_json::from_value::<Bindings>(invalid).unwrap()).is_err());
    let mut named = example();
    named.exports[0].symbol = Some("native_add".into());
    let generated = cinch::cxx::exports::extra_files(&named).unwrap();
    assert!(generated["host-api/exports.cinch"].contains("foreign export ccall \"native_add\""));
    assert!(generated["host-api.h"].contains("native_add("));
    let (api, _) = cxx::generate(&example()).unwrap();
    assert!(api.contains("getCounterCount"));
}

#[test]
fn shared_build_rejects_main_and_linker_options_as_native_objects() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Main.cinch");
    std::fs::write(&path, common::cinch_corpus::source("cxx_exports", "shared_build_rejects_main_and_linker_options_as_native_objects")).unwrap();
    let opts = cinch::driver::DriverOptions {
        shared: true,
        ..Default::default()
    };
    let error = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &path,
        Some(&dir.path().join("libbad.so")),
        &opts,
    )
    .unwrap_err();
    assert!(error.to_string().contains("without main"), "{error}");
    let opts = cinch::driver::DriverOptions {
        native_objects: vec!["-Wl,-shared".into()],
        ..Default::default()
    };
    let error =
        cinch::driver::driver_opts(cinch::driver::Mode::Build, &path, None, &opts).unwrap_err();
    assert!(error.to_string().contains("not a linker option"), "{error}");
}

#[test]
#[ignore = "requires CINCH_GODOT, CINCH_GODOT_CPP and SCons; builds and runs a real GDExtension"]
fn godot_registers_classes_calls_cinch_and_releases_instances() {
    let godot = std::env::var("CINCH_GODOT").expect("CINCH_GODOT executable");
    let sdk = std::env::var("CINCH_GODOT_CPP").expect("CINCH_GODOT_CPP checkout");
    let dir = tempfile::tempdir().unwrap();
    let source = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/godot"));
    copy_example(
        source,
        dir.path(),
        &[
            "bindings.json",
            "game-logic.cinch",
            "value-logic.cinch",
            "mover.cinch",
            "tool.cinch",
            "resource-logic.cinch",
            "mover.tscn",
            "signal_receiver.gd",
            "addons/cinch_verify/plugin.cfg",
            "addons/cinch_verify/verify.gd",
            "Lifecycle.cpp",
            "project.godot",
            "main.tscn",
            "test.gd",
        ],
    );
    let out = dir.path().join("build");
    assert_eq!(
        cxx::cli(&[
            "build".into(),
            dir.path()
                .join("bindings.json")
                .to_string_lossy()
                .into_owned(),
            "--out-dir".into(),
            out.to_string_lossy().into_owned(),
            "--godot-cpp".into(),
            sdk.clone()
        ]),
        0
    );
    run(Command::new(&godot)
        .args(["--headless", "--editor", "--import", "--path"])
        .arg(dir.path()));
    let output = run(Command::new(&godot)
        .args(["--headless", "--path"])
        .arg(dir.path())
        .args(["--script", "test.gd", "--quit-after", "120"])
        .env("CINCH_ALLOC_STATS", "1"));
    assert_godot_clean(&output, "CINCH_GODOT_OK");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stats = stderr
        .lines()
        .find(|line| line.starts_with("cinch-alloc:"))
        .expect("rich callbacks must exercise the Cinch heap");
    assert!(
        stats.split_whitespace().any(|word| word == "live=0"),
        "{stats}"
    );
    let project = dir.path().join("project.godot");
    let mut config = std::fs::read_to_string(&project).unwrap();
    config.push_str(
        "\n[editor_plugins]\nenabled=PackedStringArray(\"res://addons/cinch_verify/plugin.cfg\")\n",
    );
    std::fs::write(project, config).unwrap();
    let output = run(Command::new(&godot)
        .args(["--headless", "--editor", "--path"])
        .arg(dir.path())
        .args(["--quit-after", "200"]));
    assert_godot_clean(&output, "CINCH_GODOT_EDITOR_OK");
    for script in ["mover.cinch", "tool.cinch", "resource-logic.cinch"] {
        assert_eq!(
            std::fs::read(dir.path().join(script)).unwrap(),
            std::fs::read(source.join(script)).unwrap(),
            "opening and saving {script} must preserve Cinch layout"
        );
    }
    // Native-only projects also need the language, source validation, and highlighting.
    let native = tempfile::tempdir().unwrap();
    copy_example(
        source,
        native.path(),
        &[
            "bindings.json",
            "game-logic.cinch",
            "value-logic.cinch",
            "Lifecycle.cpp",
            "project.godot",
            "main.tscn",
            "addons/cinch_verify/plugin.cfg",
        ],
    );
    let path = native.path().join("bindings.json");
    let mut spec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    spec["export_classes"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c.get("script").is_none());
    std::fs::write(&path, spec.to_string()).unwrap();
    assert_eq!(
        cxx::cli(&[
            "build".into(),
            path.to_string_lossy().into_owned(),
            "--out-dir".into(),
            native.path().join("build").to_string_lossy().into_owned(),
            "--godot-cpp".into(),
            sdk
        ]),
        0
    );
    std::fs::write(
        native.path().join("addons/cinch_verify/verify.gd"),
        r#"@tool
extends EditorPlugin
func _enter_tree():
    call_deferred("verify")
func verify():
    assert(ClassDB.class_exists("CinchSpinner"))
    var helper = load("res://game-logic.cinch")
    assert(helper is Script and helper.reload() == OK)
    assert(not helper.can_instantiate())
    EditorInterface.edit_script(helper)
    for i in 5:
        await get_tree().process_frame
    var edit = EditorInterface.get_script_editor().get_current_editor().get_base_editor()
    assert(edit.get_syntax_highlighter().is_class("CinchHighlighter"))
    assert(edit.is_indent_using_spaces())
    print("CINCH_GODOT_NATIVE_EDITOR_OK")
    get_tree().quit(0)
"#,
    )
    .unwrap();
    let project = native.path().join("project.godot");
    let config=std::fs::read_to_string(&project).unwrap()+"\n[editor_plugins]\nenabled=PackedStringArray(\"res://addons/cinch_verify/plugin.cfg\")\n";
    std::fs::write(project, config).unwrap();
    let output = run(Command::new(&godot)
        .args(["--headless", "--editor", "--path"])
        .arg(native.path())
        .args(["--quit-after", "200"]));
    assert_godot_clean(&output, "CINCH_GODOT_NATIVE_EDITOR_OK");
}

fn assert_godot_clean(output: &std::process::Output, marker: &str) {
    let log = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        log.contains(marker) && !log.contains("ERROR:") && !log.contains("leaked"),
        "{log}"
    );
}

#[test]
fn godot_scripts_check_values_ownership_and_source_metadata_without_an_sdk() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/godot"));
    let mut spec = cxx::load(&root.join("bindings.json")).unwrap();
    // The library compilation the build links: the bindings, a copy of each
    // implementation and script source, and the export entries.
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in cxx::library_files(&spec, root).unwrap() {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    cinch::driver::driver_opts(
        cinch::driver::Mode::Check,
        &dir.path().join(cxx::library_entry(&spec.module)),
        None,
        &cinch::driver::DriverOptions::default(),
    )
    .unwrap();
    // Native Variant owners are linear too: copying gives a new owner; dropping is mandatory.
    let (api, _) = cxx::generate(&spec).unwrap();
    let bad = common::cinch_corpus::fill(&common::cinch_corpus::source("cxx_exports", "godot_scripts_check_values_ownership_and_source_metadata_without_an_sdk"), &[("_n_api", &(api).to_string())]);
    assert!(cinch::driver::check_sources(&bad, "<godot ownership>").is_err());
    spec.godot = None;
    assert!(cxx::generate(&spec)
        .unwrap_err()
        .to_string()
        .contains("require godot"));
}

#[test]
fn godot_script_paths_are_project_local_and_unique_before_output() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("script.cinch"), "\n").unwrap();
    let original = serde_json::json!({"module":"api", "godot":{}, "export_classes":[{"name":"Script", "cpp":"State", "base":"godot::Node", "script":"script.cinch"}]});
    for script in [
        "../outside.cinch",
        "/absolute.cinch",
        "wrong.cpp",
        "dir/../script.cinch",
    ] {
        let mut spec = original.clone();
        spec["export_classes"][0]["script"] = script.into();
        let path = dir.path().join("bindings.json");
        std::fs::write(&path, spec.to_string()).unwrap();
        let out = dir.path().join("generated");
        assert_ne!(
            cxx::cli(&[
                path.to_string_lossy().into_owned(),
                "--out-dir".into(),
                out.to_string_lossy().into_owned()
            ]),
            0
        );
        assert!(!out.exists());
    }
    let mut duplicate = original.clone();
    let mut second = original["export_classes"][0].clone();
    second["name"] = "Second".into();
    second["cpp"] = "SecondState".into();
    duplicate["export_classes"]
        .as_array_mut()
        .unwrap()
        .push(second);
    let path = dir.path().join("bindings.json");
    std::fs::write(&path, duplicate.to_string()).unwrap();
    assert_ne!(
        cxx::cli(&[
            path.to_string_lossy().into_owned(),
            "--out-dir".into(),
            dir.path().join("generated").to_string_lossy().into_owned()
        ]),
        0
    );
}

#[test]
fn generating_from_a_relative_spec_path_works_without_a_source_parent_component() {
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../examples/cxx/exports"
    ));
    run(Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(root)
        .args(["cxx", "bindings.json", "--out-dir"])
        .arg(dir.path()));
    assert!(dir.path().join("host-api.hpp").is_file());
}
