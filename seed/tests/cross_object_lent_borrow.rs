//! Stage 0 + Stage 3 integration tests for cross-object borrowed-parameter ABI
//! (`lent` / `#tail` workers) and reverse-caller worklist borrow inference
//! (Ullrich & de Moura, IFL 2019; Reinking et al., PLDI 2021).
mod common;

use cinch::driver::Mode;
use std::process::Command;

fn decode_llvm_escapes(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                let b = ((h << 4) | l) as u8;
                if b.is_ascii_graphic() || b == b' ' {
                    out.push(b as char);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn build_and_run_leak_checked(tag: &str, main_src: &str) {
    let dir = common::project(tag, &[("Main.cinch", main_src)]);
    let bin = dir.join("prog");
    common::drive(Mode::Build, &dir, "Main.cinch", Some(bin.clone()))
        .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));
    let output = Command::new(&bin)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .unwrap_or_else(|e| panic!("{tag}: run failed: {e}"));
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    common::cleanup(&dir);
    assert!(
        output.status.success(),
        "{tag}: exited with {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        output.status.code()
    );
    assert!(
        stderr.contains("live=0") && stderr.contains("leaked=0"),
        "{tag}: leak check did not report live=0 leaked=0:\n{stderr}"
    );
}

#[test]
fn cross_object_lent_calls_and_dynamic_dicts_zero_leaks() {
    let src = r#"module Main where
  import Data.Hash
  import Data.HashMap
  import Data.Int
  import Data.List
  import Data.Nat
  import Data.Option
  import Data.String
  import Relation.Eq
  import Text.Show

  data KeyPair a b where
    KeyPair :: a -> b -> KeyPair a b

  implicit instance Eq_KeyPair a b :: using (ea :: Eq a, eb :: Eq b) => Eq (KeyPair a b) where
    (==) x y = case (x, y) of
      (KeyPair a1 b1, KeyPair a2 b2) -> a1 == a2 && b1 == b2
    (/=) x y = not (x == y)

  implicit instance Hash_KeyPair a b :: using (ha :: Hash a, hb :: Hash b) => Hash (KeyPair a b) where
    hash x = case x of
      KeyPair a b -> hash a + hash b

  -- 1. CUse -> Data.String.string-concat-all#tail, string-length#tail, string-compare#tail
  cat-wrap :: List String -> String
  cat-wrap xs = string-concat-all xs

  same-str :: String -> String -> Bool
  same-str a b = string-compare a b == 0

  -- Multi-hop wrapper chain to exercise reverse-caller worklist propagation.
  same-str-hop1 :: String -> String -> Bool
  same-str-hop1 a b = same-str a b

  same-str-hop2 :: String -> String -> Bool
  same-str-hop2 a b = same-str-hop1 a b && string-length a == string-length b

  -- 2. CMethod -> Eq_String.==, Ord_String.<
  eq-str-method :: String -> String -> Bool
  eq-str-method a b = a == b && not (a < b)

  -- 3. CQualifiedUse -> HashMap String monomorphic specialization AND
  --    generic polymorphic KeyPair String String (passing dynamically allocated
  --    Eq_KeyPair / Hash_KeyPair dictionaries as `givens` into `#tail` workers!)
  lookup-len :: String -> HashMap String String -> Nat
  lookup-len k m = case hash-map-lookup k m of
    Some v -> string-length v
    None -> 0

  lookup-two :: String -> String -> HashMap String String -> Nat
  lookup-two k1 k2 m = lookup-len k1 m + lookup-len k2 m

  lookup-pair-len :: KeyPair String String -> HashMap (KeyPair String String) String -> Nat
  lookup-pair-len k m = case hash-map-lookup k m of
    Some v -> string-length v
    None -> 0

  build-map :: Nat -> HashMap String String -> HashMap String String
  build-map n acc =
    if n == 0 then acc
    else
      let k = string-concat "key-" (nat-to-string n) in
      let v = string-concat-all ["val-", nat-to-string n, "-tail"] in
      build-map (n - 1) (hash-map-insert k v acc)

  build-pair-map :: Nat -> HashMap (KeyPair String String) String -> HashMap (KeyPair String String) String
  build-pair-map n acc =
    if n == 0 then acc
    else
      let k = KeyPair (string-concat "a-" (nat-to-string n)) (string-concat "b-" (nat-to-string n)) in
      let v = string-concat-all ["pv-", nat-to-string n] in
      build-pair-map (n - 1) (hash-map-insert k v acc)

  sum-lookups :: Nat -> HashMap String String -> Nat -> Nat
  sum-lookups n m acc =
    if n == 0 then acc
    else
      let k = string-concat "key-" (nat-to-string n) in
      -- Fresh temporary key passed to borrowed lookup-len + static literal lookup.
      let a = lookup-two k "key-1" m in
      let b = lookup-len (string-concat "key-" (nat-to-string n)) m in
      sum-lookups (n - 1) m (acc + a + b)

  -- 4. Partial application of lent external function + stack-allocated temporary list
  partial-cmp :: String -> Bool
  partial-cmp probe =
    let f = string-compare "hello" in
    f probe == 0

  frame-list-len :: String -> String -> Nat
  frame-list-len a b =
    let xs = Cons a (Cons b Nil) in
    list-length xs + string-length (cat-wrap xs)

  -- 5. Loop exercising dynamic dictionaries, fresh temps, and repeated borrowed calls
  stress :: Nat -> HashMap String String -> HashMap (KeyPair String String) String -> Nat -> Nat
  stress i m pm acc =
    if i == 0 then acc
    else
      let s1 = string-concat "alpha-" (nat-to-string i) in
      let s2 = string-concat "alpha-" (nat-to-string i) in
      let ok1 = if same-str-hop2 s1 s2 && eq-str-method s1 s2 then 1 else 0 in
      let ok2 = if partial-cmp "hello" && not (partial-cmp s1) then 1 else 0 in
      let fl = frame-list-len s1 s2 in
      let lk = lookup-len "key-5" m in
      let pk = KeyPair "a-3" "b-3" in
      let plk = lookup-pair-len pk pm in
      stress (i - 1) m pm (acc + ok1 + ok2 + fl + lk + plk)

  main :: Int
  main =
    let m = build-map 64 hash-map-empty in
    let pm = build-pair-map 16 hash-map-empty in
    let s1 = sum-lookups 64 m 0 in
    let s2 = stress 200 m pm 0 in
    if s1 > 0 && s2 > 0 then 0 else 1
"#;
    build_and_run_leak_checked("cross_object_lent_zero_leaks", src);
}

#[test]
fn stage3_emits_external_lent_tail_and_borrow_workers() {
    let src = r#"module Main where
  import Data.HashMap
  import Data.List
  import Data.Nat
  import Data.Option
  import Data.String
  import Text.Show

  cat-twice :: List String -> String
  cat-twice xs = string-concat (string-concat-all xs) (string-concat-all xs)

  same-str :: String -> String -> Bool
  same-str a b = string-compare a b == 0

  len-sum :: List String -> Nat
  len-sum xs = list-length xs + list-length xs

  lookup-twice :: String -> HashMap String String -> Nat
  lookup-twice k m =
    let n1 = case hash-map-lookup k m of Some v -> string-length v; None -> 0 in
    let n2 = case hash-map-lookup k m of Some v -> string-length v; None -> 0 in
    n1 + n2

  main :: Int
  main =
    let k = string-concat "k" (nat-to-string 7) in
    let m = hash-map-insert k "value" hash-map-empty in
    let xs = [k, "world"] in
    let r = cat-twice xs in
    let ok = same-str r r in
    let total = len-sum xs + lookup-twice k m + string-length r in
    if ok && total > 0 then 0 else 1
"#;
    let dir = common::project("cross_object_lent_ir", &[("Main.cinch", src)]);
    let ir_path = dir.join("out.ll");
    common::drive(Mode::EmitIr, &dir, "Main.cinch", Some(ir_path.clone()))
        .expect("emit-ir succeeds");
    let raw_ir = std::fs::read_to_string(&ir_path).expect("read emitted IR");
    let decoded = decode_llvm_escapes(&raw_ir);

    if common::external_frontend::configured()
        .expect("check frontend")
        .is_some()
    {
        // Stage 3 self-hosted compiler must call library `#tail` lent workers directly.
        assert!(
            decoded.contains("Data.String.string-concat-all#tail"),
            "Stage 3 IR missing Data.String.string-concat-all#tail call"
        );
        assert!(
            decoded.contains("Data.List.list-length@O#tail"),
            "Stage 3 IR missing Data.List.list-length@O#tail call"
        );
        assert!(
            decoded.contains("Data.HashMap.hash-map-lookup-str@O#tail"),
            "Stage 3 IR missing Data.HashMap.hash-map-lookup-str@O#tail call"
        );
        // Local wrappers over borrowed library calls must infer `#b` borrow workers.
        for fn_sig in [
            "cat$2dtwice#b\"",
            "same$2dstr#b\"",
            "len$2dsum#b\"",
            "lookup$2dtwice#b\"",
        ] {
            assert!(
                raw_ir.contains(fn_sig),
                "Stage 3 IR missing borrowed worker {fn_sig}"
            );
        }
    }

    // Also verify build + leak-checked execution on both Stage 0 and Stage 3.
    let bin = dir.join("prog");
    common::drive(Mode::Build, &dir, "Main.cinch", Some(bin.clone())).expect("build succeeds");
    let output = Command::new(&bin)
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run succeeds");
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    common::cleanup(&dir);
    assert!(output.status.success(), "program failed:\n{stderr}");
    assert!(
        stderr.contains("live=0") && stderr.contains("leaked=0"),
        "leak check did not report live=0 leaked=0:\n{stderr}"
    );
}
