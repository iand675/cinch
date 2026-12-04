//! Source-level byte/dictionary semantics, through both actual frontends.
//! CINCH_TYPED_MUTATION_STAGED and CINCH_TYPED_MUTATION_INTERFACES are mandatory;
//! an absent staged compiler is an error, never a seed fallback or skipped test.
mod common;

use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;
use std::{path::PathBuf, process::{Command, Output}};

const FINITE: &str = include_str!("../prelude/Data/Finite.cinch");
const COMMUTATIVE: &str = include_str!("../prelude/Algebra/Commutative.cinch");
const PROPERTY: &str = include_str!("../prelude/Effect/Test/Property.cinch");
const MUTATE: &str = include_str!("../prelude/Effect/Test/Mutate.cinch");

struct Frontends {
    seed: PathBuf,
    staged: common::external_frontend::Frontend,
}

impl Frontends {
    fn required() -> Self {
        let required = |name: &str| {
            let path = std::env::var_os(name).filter(|value| !value.is_empty())
                .unwrap_or_else(|| panic!("{name} is required; refusing a skipped or seed-only native evaluator test"));
            PathBuf::from(path).canonicalize()
                .unwrap_or_else(|error| panic!("{name} must name a real matching input: {error}"))
        };
        let seed = PathBuf::from(env!("CARGO_BIN_EXE_cinch")).canonicalize().expect("actual seed compiler");
        let compiler = required("CINCH_TYPED_MUTATION_STAGED");
        let interfaces = required("CINCH_TYPED_MUTATION_INTERFACES");
        assert_ne!(compiler, seed, "staged input must not select the seed executable");
        Self { seed, staged: common::external_frontend::Frontend { compiler, interfaces } }
    }

    fn seed_check(&self, fixture: &Fixture) -> Result<i32, String> {
        common::drive_native_opts(Mode::Check, &fixture.directory, "Main.cinch", None, &DriverOptions::default())
    }

    fn staged_check(&self, fixture: &Fixture) -> Result<i32, String> {
        common::external_frontend::drive(&self.staged, Mode::Check, &fixture.directory, "Main.cinch", None)
    }

    fn mutate(&self, fixture: &Fixture, staged: bool) -> Output {
        let mut command = Command::new(if staged { &self.staged.compiler } else { &self.seed });
        command.current_dir(&fixture.directory);
        if staged {
            command.arg("--interfaces").arg(&self.staged.interfaces);
        }
        command.args(["mutate", "--verify", "--json", "--fn", "subject"])
            .arg(fixture.directory.join("Main.cinch"))
            .output().expect("execute actual native plugin consumer")
    }
}

struct Fixture { directory: PathBuf }
impl Fixture {
    fn new(tag: &str, source: &str) -> Self {
        Self { directory: common::project(tag, &[
            ("Data.Finite.cinch", FINITE),
            ("Algebra.Commutative.cinch", COMMUTATIVE),
            ("Effect.Test.Property.cinch", PROPERTY),
            ("Effect.Test.Mutate.cinch", MUTATE),
            ("Main.cinch", source),
        ]) }
    }

    fn run_seed(&self) {
        let result = common::drive_native_opts(Mode::Run, &self.directory, "Main.cinch", None, &DriverOptions::default());
        assert_eq!(result, Ok(0), "real source byte captures must pass ordinary checking, ownership lowering and native execution");
    }
}
impl Drop for Fixture {
    fn drop(&mut self) { common::cleanup(&self.directory); }
}

fn sample_source(implementation: &str) -> String {
    format!(r#"
module NativeDictionarySample where
  import Data.Bool
  import Data.String
  import Data.Int
  import Data.Nat
  import Data.Option
  import Effect.Test.Property

  data Tick where
    Tick :: String -> Int -> Tick

  signature Stable a where
    stable :: a -> a
    law stable-id :: (x :: a) -> Eq (stable x) x

  implicit instance Sample_Tick :: Sample Tick where
    sample =
      let suffix = pack ['!'] in
      gen-map (\draw ->
        Tick (string-concat (pack ['o', 'k']) suffix) (nat-to-int draw)) (gen-nat 3)

  implicit instance Stable_Tick :: Stable Tick where
    {implementation}

  main :: Unit -> Int
  main _ =
    let generator = (sample :: Gen Tick) in
    case gen-run-replay [0] generator of
      Some (Tick first-label first, _) -> case gen-run-replay [1] generator of
        Some (Tick second-label second, _) -> if first-label == "ok!" && second-label == "ok!" && first == 0 && second == 1 then 0 else 91
        None -> 92
      None -> 93
"#)
}

#[test]
fn strict_sample_field_retains_allocated_string_across_actual_generator_callbacks() {
    let frontends = Frontends::required();
    let good = Fixture::new("native-dictionary-live-sample", &sample_source("stable (Tick label value) = Tick label value"));
    good.run_seed();
    frontends.staged_check(&good).expect("staged checker must accept the genuine sampled unary law");

    let bad = Fixture::new("native-dictionary-counterexample", &sample_source(
        "stable (Tick label value) = if value < 2 then Tick label value else Tick label (value + 1)"));
    for (name, result) in [("seed", frontends.seed_check(&bad)), ("staged", frontends.staged_check(&bad))] {
        let diagnostic = result.expect_err("discarding captured session handles must not hide the actual counterexample");
        assert!(diagnostic.contains("native generated counterexample:"), "{name} did not reach the actual generated-law path: {diagnostic}");
        let trial = diagnostic.split("trial=").nth(1).expect("actual generated trial field")
            .chars().take_while(char::is_ascii_digit).collect::<String>().parse::<usize>().expect("numeric actual trial");
        assert!((1..200).contains(&trial), "{name} must retain the allocated String beyond the first callback: {diagnostic}");
        assert!(diagnostic.contains("ok!"), "{name} lost the actual String.pack/concat result: {diagnostic}");
    }
}

const BYTE_ORDER_PLUGIN: &str = r#"
module NativeByteOrder where
  import Data.Bool
  import Data.Bytes
  import Data.List
  import Data.Machine
  import Data.Nat
  import Effect.Test.Mutate
  export observed-order, ordered-drop

  observed-order :: Unit -> Nat
  observed-order _ =
    let buffer = bytes-new 1 in
    if 0 < bytes-len buffer then
      let make = \_ -> let written = bytes-set buffer 0 1 in (\next -> next) in
      make () (bytes-get buffer 0)
    else 99

  #[mutator]
  ordered-drop :: MutateCtx -> CoreExpr -> List Mutant
  ordered-drop _ expression = case (expression, core-value wrapping-add-u8) of
    (CCall _ (CGlobal _ actual) [left, _], CGlobal _ expected) ->
      if symbol-equal actual expected && observed-order () == 1 then
        [mutant "native partial application precedes the next byte read" left]
      else []
    _ -> []

module NativeByteOrderConsumer where
  import Data.Bool
  import Data.Machine
  import NativeByteOrder as Native

  #[check_mutations(mutators = [Native.ordered-drop])]
  subject :: U8 -> U8
  subject value = wrapping-add-u8 value 1

  proof subject-changes :: (value :: U8) -> Eq (ne-u8 (subject value) value) True
  proof subject-changes value = by bv_decide

  main :: Unit -> Int
  main _ = if Native.observed-order () == 1 then 0 else 94
"#;

#[test]
fn native_partial_application_precedes_the_next_argument_byte_read() {
    let frontends = Frontends::required();
    let fixture = Fixture::new("native-dictionary-cbv", BYTE_ORDER_PLUGIN);
    fixture.run_seed();
    for staged in [false, true] {
        let output = frontends.mutate(&fixture, staged);
        let details = format!("stdout:\n{}\nstderr:\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(output.status.success(), "{} consumer failed: {details}", if staged { "staged" } else { "seed" });
        let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("actual mutation JSON: {error}; {details}"));
        for (field, expected) in [("total", 1), ("killed", 1), ("survived", 0), ("equivalent", 0)] {
            assert_eq!(report[field].as_u64(), Some(expected), "{field}: {details}");
        }
    }
}
