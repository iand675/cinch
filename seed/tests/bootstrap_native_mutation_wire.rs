//! Exercise the actual Cinch declaration codec and its strict admission rules.
mod common;

#[test]
fn portable_native_module_codec_retains_private_constructors_instances_and_lexical_bodies() {
    let dir = common::project("native_mutation_wire", &[
        ("Cinch.MutationWire.cinch", include_str!("../../compiler/Cinch.MutationWire.cinch")),
        ("Main.cinch", r#"
module Main where
  import Cinch.Ast
  import Cinch.Document
  import Cinch.MutationWire
  import Cinch.Nominal (interface-global)
  import Text.Lex (Span)

  sp :: Span
  sp = Span 0 0 1 1
  global :: String -> Option String
  global name = Some name
  array :: List Json -> Json
  array values = case values of [] -> JArrEnd; first : rest -> JArr first (array rest)
  field :: String -> Json -> Json
  field key doc = case doc of JObj name value rest -> if name == key then value else field key rest; other -> JNull
  replace-field :: String -> Json -> Json -> Json
  replace-field key value doc = case doc of
    JObj name old rest -> if key == name then JObj name value rest else JObj name old (replace-field key value rest)
    other -> JObj key value JObjEnd
  parameter :: TypeParam
  parameter = TypeParam sp "a" (Some (TName sp "Type")) True
  secret :: String
  secret = interface-global "Wire.Secret"
  sample-class :: String
  sample-class = interface-global "Wire.Sample"
  declaration-list :: List Decl
  declaration-list = [
    DData sp secret [parameter] [(interface-global "Wire.MkSecret", TFun sp (TName sp "a") (TApp sp (TName sp secret) (TArg sp (TName sp "a") (TArgsEnd sp))))],
    DClass sp sample-class [parameter] (decl-spine sp [DMethod sp "sample" (interface-global "Wire.Sample.sample") (TName sp "a")]),
    DInstance sp True (interface-global "Wire.sample-int") [] (TApp sp (TName sp sample-class) (TArg sp (TName sp "Int") (TArgsEnd sp)))
      (decl-spine sp [DFun sp "sample" [([], ELet sp (EBinding sp "value" (ELitInt sp "7") (EBindingsEnd sp)) (EVar sp "value"))]])
    ]
  encode :: List Decl -> Option Json
  encode declarations = case declarations of
    [] -> Some JArrEnd
    first : rest -> case (native-declaration-document global first, encode rest) of
      (Some row, Some more) -> Some (JArr row more)
      other -> None
  document :: Json -> Json
  document declarations = JObj "module" (JStr "Wire") (JObj "source_hash" (JStr "checked-source")
    (JObj "exports" (JObj "values" JArrEnd (JObj "native_module"
      (JObj "schema" (JNum 1) (JObj "module" (JStr "Wire") (JObj "source_hash" (JStr "checked-source")
        (JObj "declarations" declarations (JObj "bindings" JArrEnd (JObj "unsupported" JArrEnd JObjEnd)))))) JObjEnd)) JObjEnd))
  roundtrip :: Int
  roundtrip = case encode declaration-list of
    None -> 1
    Some syntax -> case native-source-closure sp (document syntax) of
      Err error -> 2
      Ok declarations -> case declarations of
        [DData at name [p] [(ctor, ty)], DClass cls class-name params members, DInstance inst True instance-name [] inst-target body] ->
          if name /= secret || ctor /= interface-global "Wire.MkSecret" || p.name /= "a" || not p.is-implicit then 3 else
          case decls-of body of
            [DFun fn "sample" [([], ELocalGroup local (ELocalStrict bind (PVar pat "value") (ELitInt lit "7") (ELocalEnd end)) (EVar use "value"))]] ->
              (case encode declarations of Some again -> if json-eq syntax again then 0 else 4; None -> 5)
            other -> 6
        other -> 7
  refusals :: Int
  refusals = case encode declaration-list of
    None -> 8
    Some syntax -> let doc = document syntax in let exports = field "exports" doc in let table = field "native_module" exports in
      let stale = replace-field "exports" (replace-field "native_module" (replace-field "source_hash" (JStr "altered") table) exports) doc in
      let foreign-doc = replace-field "exports" (replace-field "native_module" (replace-field "module" (JStr "Other") table) exports) doc in
      let malformed = replace-field "exports" (replace-field "native_module" (replace-field "declarations" (array [array [JStr "DData", JStr secret]]) table) exports) doc in
      let unknown = replace-field "exports" (replace-field "native_module" (replace-field "trusted" (JBool True) table) exports) doc in
      if native-module-valid stale || native-module-valid foreign-doc || native-module-valid malformed || native-module-valid unknown then 9 else 0
  big-items :: Int -> Expr
  big-items n = if n <= 0 then EArgsEnd sp else EArg sp (ELitInt sp "1") (big-items (n - 1))
  big-list-decl :: Decl
  big-list-decl = DInstance sp True (interface-global "Wire.big-list-inst") [] (TApp sp (TName sp sample-class) (TArg sp (TName sp "Int") (TArgsEnd sp)))
    (decl-spine sp [DFun sp "sample" [([], EList sp (big-items 300))]])
  json-depth :: Json -> Int
  json-depth doc = case doc of
    JArr first rest -> let d1 = 1 + json-depth first in let d2 = json-depth rest in if d1 > d2 then d1 else d2
    JObj k v rest -> let d1 = 1 + json-depth v in let d2 = json-depth rest in if d1 > d2 then d1 else d2
    other -> 0
  big-roundtrip :: Int
  big-roundtrip = case native-declaration-document global big-list-decl of
    None -> 10
    Some row ->
      if json-depth row >= 32 then 11 else
      case native-source-closure sp (document (JArr row JArrEnd)) of
        Err error -> 12
        Ok [decoded] -> case native-declaration-document global decoded of
          Some again -> if json-eq row again then 0 else 13
          None -> 14
        other -> 15
  main :: Unit -> Int
  main unit = roundtrip + refusals + big-roundtrip
"#),
    ]);
    let exe = common::build(&dir, "Main.cinch", "native-mutation-wire").expect("compile actual native module codec");
    let result = std::process::Command::new(exe).current_dir(&dir).output().unwrap();
    assert_eq!(result.status.code(), Some(0), "{}\nProject: {}", String::from_utf8_lossy(&result.stderr), dir.display());
    common::cleanup(&dir);
}
