//! Exercise the actual Cinch declaration codec and its strict admission rules.
mod common;

#[test]
fn portable_native_module_codec_retains_private_constructors_instances_and_lexical_bodies() {
    let dir = common::project("native_mutation_wire", &[
        ("cinch/mutation-wire.cinch", include_str!("../../compiler/cinch/mutation-wire.cinch")),
        ("Main.cinch", common::cinch_corpus::source("bootstrap_native_mutation_wire", "portable_native_module_codec_retains_private_constructors_instances_and_lexical_bodies")),
    ]);
    let exe = common::build(&dir, "Main.cinch", "native-mutation-wire").expect("compile actual native module codec");
    let result = std::process::Command::new(exe).current_dir(&dir).output().unwrap();
    assert_eq!(result.status.code(), Some(0), "{}\nProject: {}", String::from_utf8_lossy(&result.stderr), dir.display());
    common::cleanup(&dir);
}
