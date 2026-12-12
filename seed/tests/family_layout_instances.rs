//! Class instances over higher-kinded-data rows, whose methods read fields
//! of type family types: each dictionary built at a concrete instantiation
//! runs methods specialized to that instantiation's layout
//! (design/layouts-and-codegen.md, "Type-family-typed fields"), and code
//! whose instantiation no use can fix is refused.

mod common;

use std::process::Command;

/// `Col ctx n a` is a raw word or a counted block at `ResultCtx` (`I32`,
/// `String`) and a column reference block at `ExprCtx s`.
const ROW_MODULE: &str = r#"import data/option
import data/string

data Nullity | Required | Optional
data ResultCtx | ResultCtx
data ExprCtx s | ExprCtx

data ColRef s (n: Nullity) a = { column: String }

type family Col (ctx: Type) (n: Nullity) (a: Type): Type {
  Col ResultCtx Required a = a;
  Col ResultCtx Optional a = Option a;
  Col (ExprCtx s) n a = ColRef s n a
}

data Account ctx = {
  id: Col ctx Required I32,
  login: Col ctx Required String,
  note: Col ctx Optional String,
  balance: Col ctx Required Int,
}

export Nullity, Required, Optional, ResultCtx, ExprCtx, ColRef, Col, Account
"#;

/// A class with an instance over `Account ctx`, in a module of its own, so
/// the instance is checked before the code that builds its dictionaries.
const LABEL_MODULE: &str = r#"import data/string
import Row

signature Label a
  label: a -> String

instance Label_Account ctx: Label (Account ctx)
  label a = case a.note of
    _ -> "account"

export Label, label
"#;

fn run_cinch(tag: &str, main_src: &str) {
    let dir = common::project(tag, &[("Row.cinch", ROW_MODULE), ("Labels.cinch", LABEL_MODULE), ("Main.cinch", main_src)]);
    let exe = common::build(&dir, "Main.cinch", "program").expect("build program");
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "tag={tag}\nstdout:\n{}\nstderr:\n{stderr}\ndir: {}",
        String::from_utf8_lossy(&out.stdout),
        dir.display()
    );
    assert!(stderr.contains("leaked=0"), "tag={tag}: blocks leaked\nstderr:\n{stderr}");
    common::cleanup(&dir);
}

fn expect_build_error(tag: &str, main_src: &str, expected: &[&str]) {
    let dir = common::project(tag, &[("Row.cinch", ROW_MODULE), ("Labels.cinch", LABEL_MODULE), ("Main.cinch", main_src)]);
    let res = common::build(&dir, "Main.cinch", "program");
    common::cleanup(&dir);
    let err = match res {
        Ok(exe) => panic!("tag={tag}: expected a compile error, but the build produced {}", exe.display()),
        Err(e) => e,
    };
    for sub in expected {
        assert!(err.contains(sub), "tag={tag}: expected an error containing `{sub}`, got:\n{err}");
    }
}

/// Instances whose methods read `Col ctx ...` fields at the instance's own
/// parameter, used at `Account ResultCtx` (a raw `I32` id) and at
/// `Account (ExprCtx Unit)` (a counted column reference): directly, through
/// class-polymorphic functions that take the dictionary as a value, through
/// a method that reaches its own instance's dictionary (`/=` calls `==`),
/// from a function generic over the context whose copies build the
/// dictionary at each caller's context, and from an instance in another
/// module. Every value drops without leaks.
#[test]
fn instance_methods_over_family_typed_fields_run_at_each_instantiation() {
    run_cinch(
        "fl_instances",
        r#"import data/list
import data/option
import data/string
import algebra/semigroup ((<>))
import relation/eq ((==), (/=), Eq)
import Labels
import Row

-- How a context shows an id column.
signature IdText ctx
  id-text: Col ctx Required I32 -> String

instance IdText_Result: IdText ResultCtx
  id-text i = if i == 900 then "900" else "other"

instance IdText_Expr s: IdText (ExprCtx s)
  id-text c = c.column

signature Describe a
  describe: a -> String

instance Describe_Account ctx: (it: IdText ctx) => Describe (Account ctx)
  describe a = id-text a.id

instance Eq_Account ctx: (it: IdText ctx) => Eq (Account ctx)
  (==) x y = id-text x.id == id-text y.id
  (/=) x y = if x == y then False else True

signature Width a
  width: a -> Int

-- Reads a field through a generic function at the instance's parameter.
instance Width_Account ctx: Width (Account ctx)
  width a = case account-id a of
    _ -> 4

account-id: forall ctx. Account ctx -> Col ctx Required I32
account-id a = a.id

-- Class-polymorphic functions: the dictionary arrives as a value.
same: forall a. Eq a => a -> a -> Bool
same x y = x == y

describe-all: forall a. Describe a => List a -> List String
describe-all xs = map describe xs

-- Generic over the context: builds the dictionary at `ctx`, so each copy
-- at a caller's context builds that context's dictionary.
describe-twice: forall ctx. IdText ctx => Account ctx -> String
describe-twice a = describe a <> describe a

result-row: Account ResultCtx
result-row = Account 900 "ada" None 7

other-row: Account ResultCtx
other-row = Account 902 "grace" (Some "n") 123456789012345678901234567890

expr-row: Account (ExprCtx Unit)
expr-row = Account (ColRef { column = "id" }) (ColRef { column = "login" }) (ColRef { column = "note" }) (ColRef { column = "balance" })

main: Int
main =
  if describe result-row /= "900" then 1
  else if describe expr-row /= "id" then 2
  else if not (result-row == result-row) then 3
  else if result-row /= result-row then 4
  else if not (result-row /= other-row) then 5
  else if not (same expr-row expr-row) then 6
  else if same result-row other-row then 7
  else if describe-all ([result-row, other-row]: List (Account ResultCtx)) /= ["900", "other"] then 8
  else if describe-all ([expr-row]: List (Account (ExprCtx Unit))) /= ["id"] then 9
  else if describe-twice result-row /= "900900" || describe-twice expr-row /= "idid" then 10
  else if width result-row /= 4 || width expr-row /= 4 then 11
  else if label other-row /= "account" || label expr-row /= "account" then 12
  else 0
"#,
    );
}

/// A method generic over the family's index through its own type
/// parameter: the dictionary is built once for every call of the method,
/// so no instantiation fixes the field's layout. The instance is refused,
/// naming the method, the field and the family, and saying how to make the
/// index concrete.
#[test]
fn a_method_generic_over_the_family_index_is_refused() {
    expect_build_error(
        "fl_method_own",
        r#"import data/option
import data/string
import relation/eq ((==), (/=))
import Row

signature Reader r
  read-id: forall ctx. r -> Account ctx -> Col ctx Required I32

instance Reader_Unit: Reader Unit
  read-id _ a = a.id

main: Int
main = if read-id () (Account 900 "ada" None 7: Account ResultCtx) == 900 then 0 else 1
"#,
        &[
            "E-FAMILY-LAYOUT",
            "method `Main.Reader_Unit.read-id`",
            "field `id`",
            "type family `Col`",
            "Make the family's index a type parameter of the instance",
        ],
    );
}

/// A rank-n argument over the family's index: each call of the argument
/// chooses the index anew, so its code cannot be specialized to one
/// layout. Refused rather than run with the field read as a counted value
/// (which a raw `I32` id is not).
#[test]
fn a_rank_n_argument_over_the_family_index_is_refused() {
    expect_build_error(
        "fl_rank_n",
        r#"import data/list
import data/option
import data/string
import relation/eq ((==), (/=))
import Row

apply: (forall ctx. Account ctx -> Int) -> Int
apply f = f (Account 900 "ada" None 7: Account ResultCtx)

main: Int
main = if apply (\a -> length [a.id, a.id, a.id]) == 3 then 0 else 1
"#,
        &[
            "E-FAMILY-LAYOUT",
            "type family `Col`",
            "rank-n argument",
            "Take the family's index as an ordinary type parameter",
        ],
    );
}

/// A package defining an HKD row, a class with an instance over it, a
/// family-layout dependent function and an effect-polymorphic one.
const ROWS_PACKAGE: &str = r#"import data/core (Result, Ok, Err)
import data/option
import data/string
import effect/throw (Throw, throw, catch)
import relation/eq ((==))

export Nullity, Required, Optional, ResultCtx, ExprCtx, ColRef, Col, Account, Label, label, account-id, IdText, id-text, attempt

data Nullity | Required | Optional
data ResultCtx | ResultCtx
data ExprCtx s | ExprCtx

data ColRef s (n: Nullity) a = { column: String }

type family Col (ctx: Type) (n: Nullity) (a: Type): Type {
  Col ResultCtx Required a = a;
  Col ResultCtx Optional a = Option a;
  Col (ExprCtx s) n a = ColRef s n a
}

data Account ctx = {
  id: Col ctx Required I32,
  login: Col ctx Required String,
  note: Col ctx Optional String,
  balance: Col ctx Required Int,
}

account-id: forall ctx. Account ctx -> Col ctx Required I32
account-id a = a.id

signature IdText ctx
  id-text: Col ctx Required I32 -> String

instance IdText_Result: IdText ResultCtx
  id-text i = if i == 900 then "900" else "other"

instance IdText_Expr s: IdText (ExprCtx s)
  id-text c = c.column

signature Label a
  label: a -> String

instance Label_Account ctx: (it: IdText ctx) => Label (Account ctx)
  label a = id-text a.id

-- Effect-polymorphic: specialized at each use's error type.
attempt: forall e a. ([Throw e] a) -> Result e a
attempt body = catch body
"#;

/// A program over the package: the package's instance at two contexts, its
/// own instance over the package's row, the package's dependent function,
/// and its effect-polymorphic one.
const ROWS_PROGRAM: &str = r#"module main

import data/core (Result, Ok, Err)
import data/option
import data/string
import effect/throw (throw)
import relation/eq ((==), (/=))
import data/rows

signature Width a
  width: a -> String

instance Width_Account ctx: (it: IdText ctx) => Width (Account ctx)
  width a = id-text (account-id a)

row: Account ResultCtx
row = Account 900 "ada" None 7

expr: Account (ExprCtx Unit)
expr = Account (ColRef { column = "id" }) (ColRef { column = "login" }) (ColRef { column = "note" }) (ColRef { column = "balance" })

failed: Bool
failed = case attempt (throw "no") of
  Err e -> e == "no"
  Ok _ -> False

main: Int
main =
  if label row /= "900" then 1
  else if label expr /= "id" then 2
  else if width row /= "900" then 3
  else if width expr /= "id" then 4
  else if id-text (account-id row) /= "900" then 5
  else if not failed then 6
  else 0
"#;

/// Build the program against the package built as a package object, with
/// `extra` flags, and run it.
fn run_against_package_object(tag: &str, extra: &[&str]) {
    let dir = tempfile::tempdir().expect("project dir");
    let files = [
        ("package.toml", "schema = 2\nname = \"demo/app\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"main.cinch\" },\n]\n"),
        ("main.cinch", ROWS_PROGRAM),
        ("vendor/acme/rows/0.1.0/package.toml", "schema = 2\nname = \"acme/rows\"\nversion = \"0.1.0\"\n\nmodules = [\n  { path = \"data/rows.cinch\" },\n]\n"),
        ("vendor/acme/rows/0.1.0/data/rows.cinch", ROWS_PACKAGE),
    ];
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let package = dir.path().join("vendor/acme/rows/0.1.0");
    let object = package.join("rows.o");
    let mut options = cinch::driver::DriverOptions::default();
    options.emit_modules = vec!["data/rows".to_string()];
    let code = cinch::driver::driver_with_profile_opts(
        cinch::driver::Mode::EmitObject,
        cinch::driver::StageMode::Refresh,
        &package.join("data/rows.cinch"),
        Some(&object),
        &cinch::core::TargetProfile::native(),
        &options,
    )
    .expect("build the package object");
    assert_eq!(code, 0);
    let caches = tempfile::tempdir().expect("cache dir");
    let cpk = package.join("build/package.cpk");
    if extra.contains(&"--dependency-checking") {
        std::fs::remove_file(package.join("data/rows.cinch")).unwrap();
    }
    let mut args: Vec<&str> = vec!["build", "main.cinch", "-o", "bin", "--package-object", object.to_str().unwrap()];
    for flag in extra {
        args.push(if *flag == "<cpk>" { cpk.to_str().unwrap() } else { flag });
    }
    let build = Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir.path())
        .args(&args)
        .env_remove("CINCH_BASE")
        .env_remove("CINCH_STDLIB")
        .env("CINCH_NO_QUERY_CACHE", "1")
        .env("CINCH_SHARED_CACHE", caches.path().join("shared"))
        .env("CINCH_STORE", caches.path().join("store"))
        .output()
        .expect("run cinch");
    assert_eq!(build.status.code(), Some(0), "{tag}: build failed:\n{}", String::from_utf8_lossy(&build.stderr));
    let run = Command::new(dir.path().join("bin")).env("CINCH_LEAK_CHECK", "1").output().expect("run the program");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "{tag}: program failed\n{stderr}");
    assert!(stderr.contains("leaked=0"), "{tag}: blocks leaked\n{stderr}");
}

/// Copies specialized for this program, of the package's instance, of its
/// dependent and effect-polymorphic functions, and of the program's own
/// instance over the package's row, are the program's units: the package
/// object was built before the program existed and cannot hold them.
#[test]
fn specialized_copies_of_a_package_s_code_link_into_the_program() {
    run_against_package_object("package object", &[]);
    run_against_package_object("interface optimisations", &["--interface-optimisations", "<cpk>"]);
}

#[test]
fn specialized_copies_from_checked_templates_link_without_source() {
    for scope in ["whole", "module", "local"] {
        run_against_package_object(scope, &["--dependency-checking", "interface", "--lowering-scope", scope]);
    }
}
