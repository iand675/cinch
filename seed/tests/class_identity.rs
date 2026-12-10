mod common;

#[test]
fn a_local_data_type_can_shadow_a_legacy_signature_spelling() {
    let dir = common::project("class_data_spelling", &[("Main.cinch", r#"data Bits
  | BitState: Int -> Bits
unwrap: Bits -> Int
unwrap state = case state of BitState value -> value
main: Int
main = unwrap (BitState 37)
"#)]);
    assert_eq!(common::run(&dir, "Main.cinch"), 37);
    common::cleanup(&dir);
}

#[test]
fn distinct_declaring_classes_with_the_same_name_select_their_own_instances() {
    let dir = common::project("class_identity", &[("Main.cinch", r#"module A
  signature Foo a
    foo: a -> a
  instance FooInt: Foo Int
    foo x = x + 1
module B
  signature Foo a
    foo: a -> a
  instance FooInt: Foo Int
    foo x = x + 40
module main
  import A as Alpha
  import B as Beta
  main: Int
  main = Alpha/foo 1 + Beta/foo 1
"#)]);
    assert_eq!(common::run(&dir, "Main.cinch"), 43);
    common::cleanup(&dir);
}

#[test]
fn evidence_for_another_declaring_class_is_rejected() {
    let source = r#"module A
  signature Foo a
    foo: a -> a
  accept: (dict: Foo Int) => Int -> Int
  accept x = foo x
module B
  signature Foo a
    foo: a -> a
  named instance Dict: Foo Int
    foo x = x + 40
module main
  import A as Alpha
  import B as Beta
  main: Int
  main = Alpha/accept @{dict = Beta/Dict} 1
"#;
    let dir = common::project("wrong_class_evidence", &[("Main.cinch", source)]);
    assert!(common::check(&dir, "Main.cinch").is_err());
    common::cleanup(&dir);
}
