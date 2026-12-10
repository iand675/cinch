//! Real source admission and certificate tampering, not a handcrafted Core graph.
use cinch::core::{GlobalId, TargetProfile};
use cinch::source_carriers::CheckedSourceProgram;
use cinch::structural::{check_checked_structural, derive_checked_structural};
use serde_json::{json, Value};
use std::collections::HashMap;

fn checked(source: &str) -> CheckedSourceProgram {
    let prelude = cinch::driver::parse_prelude(&[]).unwrap();
    let parsed = cinch::driver::parse_source(source, "Main.cinch", &prelude.base,
        &prelude.exported_fixities).unwrap();
    cinch::check::check_program_multi_full_with_source(&prelude.modules, &parsed.modules,
        &HashMap::new(), &cinch::check::StagingCx::default(), &[], &TargetProfile::native())
        .unwrap().0
}
const SOURCE: &str = "pair: forall a b. a -> b -> (a, b)\n\
         pair left right = (left, right)\n\
         project: forall a b. (a, b) -> a\n\
         project parts = case parts of (left, right) -> left\n\
         join: forall a. List a -> List a -> List a\n\
         join left right = case left of [] -> right; first : rest -> first : join rest right\n\
         reassemble: forall a. (List a, List a) -> List a\n\
         reassemble parts = case parts of (left, right) -> join left right\n\
         rebuild: forall a. (List a, List a) -> (List a, List a)\n\
         rebuild parts = case parts of\n\
         \x20 (left, right) -> case left of\n\
         \x20   [] -> ([], right)\n\
         \x20   first : rest -> let stepped = rebuild (rest, right) in case stepped of (done, other) -> (first : done, other)\n\
         triple: Nat -> Int -> Bytes -> (Nat, Int, Bytes)\n\
         triple first second third = (first, second, third)\n\
         bytes-reassembly: (List Bytes, List Bytes) -> List Bytes\n\
         bytes-reassembly parts = reassemble parts\n\
         ";
fn has_tag(document: &Value, tag: &str) -> bool {
    match document {
        Value::Array(values) => values.first().and_then(Value::as_str) == Some(tag)
            || values.iter().any(|value| has_tag(value, tag)),
        _ => false,
    }
}
fn change_first(document: &mut Value, tag: &str, change: &mut impl FnMut(&mut Vec<Value>)) -> bool {
    if let Value::Array(values) = document {
        if values.first().and_then(Value::as_str) == Some(tag) { change(values); return true; }
        return values.iter_mut().any(|value| change_first(value, tag, change));
    }
    false
}

#[test]
fn actual_tuples_join_and_reassembly_retain_checked_source_authority() {
    let program = checked(SOURCE);
    let context = program.context();
    for name in ["pair", "project", "join", "reassemble", "rebuild", "triple", "bytes-reassembly"] {
        let identity = GlobalId(format!("Main.{name}").into());
        let certificate = derive_checked_structural(&context, &identity)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(std::ptr::eq(certificate.context().program(), program.program()));
        assert!(std::ptr::eq(certificate.definition(), context.definition(&identity).unwrap()));
        assert!(std::ptr::eq(certificate.scheme(), context.scheme(&identity).unwrap()));
        check_checked_structural(&context, &identity, certificate.document()).unwrap();
        let transported: Value = serde_json::from_str(&certificate.document().to_string()).unwrap();
        check_checked_structural(&context, &identity, &transported).unwrap();
        if matches!(name, "pair" | "triple" | "rebuild") { assert!(has_tag(certificate.document(), "tuple")); }
        // Source tuple projection is a real tuple case selection in native
        // checked Core, not a manufactured Core::Proj replacement body.
        if matches!(name, "project" | "reassemble" | "rebuild") { assert!(has_tag(certificate.document(), "case")); }
        if matches!(name, "join" | "reassemble" | "rebuild" | "bytes-reassembly") {
            assert!(has_tag(certificate.document(), "case-list"));
            assert!(certificate.recursive_calls() > 0, "{name} must carry an inductive descent argument");
        }
        if name == "rebuild" { assert!(has_tag(certificate.document(), "let")); }
        if name == "reassemble" {
            assert_eq!(certificate.document()[6].as_array().unwrap().len(), 1);
            assert_eq!(certificate.document()[6][0][1], "Main.join");
        }
    }
}

#[test]
fn malformed_and_tampered_tuple_and_inductive_documents_are_rejected() {
    let program = checked(SOURCE);
    let context = program.context();
    let identity = GlobalId("Main.rebuild".into());
    let certificate = derive_checked_structural(&context, &identity).unwrap();
    let document = certificate.document();
    let mut mutants = vec![Value::Null, json!(["structural-function-v1"]), json!({"body": document})];
    let mut identity_mutant = document.clone(); identity_mutant[1] = json!("Main.other"); mutants.push(identity_mutant);
    let mut parameters = document.clone(); parameters[3] = json!([]); mutants.push(parameters);
    let mut type_ids = document.clone(); type_ids[2] = json!([0, 0]); mutants.push(type_ids);
    let mut arity = document.clone();
    assert!(change_first(&mut arity, "tuple", &mut |fields| { fields.pop(); })); mutants.push(arity);
    let mut carrier = document.clone(); carrier[4] = json!(["con", "Bytes", "Type"]); mutants.push(carrier);
    let mut binder = document.clone();
    assert!(change_first(&mut binder, "bind", &mut |fields| { fields[1] = json!(999999); })); mutants.push(binder);
    let mut call = document.clone();
    assert!(change_first(&mut call, "call", &mut |fields| { fields[1] = json!("Main.join"); })); mutants.push(call);
    let mut pattern = document.clone();
    assert!(change_first(&mut pattern, "case-list", &mut |fields| { fields[3] = fields[4].clone(); })); mutants.push(pattern);
    let mut projection = document.clone();
    assert!(change_first(&mut projection, "local", &mut |fields| { *fields = vec![json!("project"), json!(-1), json!(["local", 0])]; })); mutants.push(projection);
    let mut dependency = derive_checked_structural(&context, &GlobalId("Main.reassemble".into())).unwrap().document().clone();
    dependency[6] = json!([]);
    assert!(check_checked_structural(&context, &GlobalId("Main.reassemble".into()), &dependency).is_err());
    for (number, mutant) in mutants.iter().enumerate() {
        assert!(check_checked_structural(&context, &identity, mutant).is_err(), "accepted mutant {number}");
    }
}

#[test]
fn changed_actual_body_dependency_carrier_and_tuple_arity_cannot_reuse_a_certificate() {
    let original = checked(SOURCE);
    let context = original.context();
    let identity = GlobalId("Main.reassemble".into());
    let document = derive_checked_structural(&context, &identity).unwrap().document().clone();
    for source in [SOURCE.replace("-> join left right", "-> join right left"),
        SOURCE.replace("[] -> right; first", "[] -> []; first")] {
        let changed = checked(&source);
        assert!(check_checked_structural(&changed.context(), &identity, &document).is_err());
    }
    let triple_id = GlobalId("Main.triple".into());
    let triple = derive_checked_structural(&context, &triple_id).unwrap().document().clone();
    for source in [SOURCE.replace("Nat -> Int -> Bytes -> (Nat, Int, Bytes)", "Int -> Int -> Bytes -> (Int, Int, Bytes)"),
        SOURCE.replace("Nat -> Int -> Bytes -> (Nat, Int, Bytes)", "Nat -> Int -> Bytes -> (Nat, Int)")
            .replace("(first, second, third)", "(first, second)")] {
        let changed = checked(&source);
        assert!(check_checked_structural(&changed.context(), &triple_id, &triple).is_err());
    }
}

#[test]
fn actual_non_descending_and_cross_component_recursive_calls_are_rejected() {
    for body in ["loop parts", "loop (right, rest)"] {
        let source = format!("loop: forall a. (List a, List a) -> (List a, List a)\nloop parts = case parts of (left, right) -> case left of [] -> ([], right); first : rest -> {body}\n");
        let program = checked(&source);
        assert!(derive_checked_structural(&program.context(), &GlobalId("Main.loop".into())).is_err());
    }
}

#[test]
fn mathematical_numbers_in_actual_tuple_bodies_keep_all_digits() {
    let digits = "12345678901234567890123456789012345678901234567890";
    let source = format!("huge: Nat -> (Nat, Nat)\nhuge input = ({digits}, input)\n");
    let program = checked(&source);
    let context = program.context();
    let identity = GlobalId("Main.huge".into());
    let certificate = derive_checked_structural(&context, &identity).unwrap();
    let mut document = certificate.document().clone();
    assert!(change_first(&mut document, "number", &mut |fields| {
        assert_eq!(fields[2].to_string(), digits);
        fields[2] = json!(0);
    }));
    assert!(check_checked_structural(&context, &identity, &document).is_err());
}
