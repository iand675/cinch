//! Private (non-exported) constructors remain in module interfaces marked `"private": true`
//! so downstream compiler analyses (such as `Share`, layout, and exhaustiveness) can reason
//! about opaque types across interface boundaries while keeping surface privacy intact.

mod common;

use std::process::Command;

const OPAQUE_MOD: &str = r#"module OpaqueMod where
  import Data.Bytes
  export Vault, Mixed, PublicCtor, NonShare, make-vault, read-vault, make-non-share

  data Leaf where
    MkLeaf :: Int -> Leaf

  data Branch where
    MkBranch :: Leaf -> Branch

  data Vault where
    MkVault :: Int -> Branch -> Vault

  data Mixed where
    PublicCtor :: Int -> Mixed
    SecretCtor :: Int -> Mixed

  data NonShare where
    MkNonShare :: Bytes -> NonShare

  make-vault :: Int -> Vault
  make-vault n = MkVault n (MkBranch (MkLeaf n))

  read-vault :: Vault -> Int
  read-vault v = case v of
    MkVault a (MkBranch (MkLeaf b)) -> a + b

  make-non-share :: Unit -> NonShare
  make-non-share _ = MkNonShare (bytes-new 0)
"#;

#[test]
fn private_constructors_emitted_in_interface_and_hidden_from_surface() {
    let dir = common::project("private_ctor_iface", &[("OpaqueMod.cinch", OPAQUE_MOD)]);
    common::check(&dir, "OpaqueMod.cinch").expect("check OpaqueMod");
    let iface = common::project_interface(&dir, "OpaqueMod.cinch", "OpaqueMod");

    // Unexported local helper types must not appear as public exported types.
    assert!(
        iface.exports.types.iter().all(|t| t.name != "Leaf" && t.name != "Branch"),
        "local helper types must not be exported in exports.types"
    );

    // Vault has one constructor, marked private: true, with transitive helper nominals.
    let vault = iface
        .exports
        .types
        .iter()
        .find(|t| t.name == "Vault")
        .expect("Vault type export");
    assert_eq!(vault.ctors.len(), 1, "Vault ctors: {:?}", vault.ctors);
    let mk_vault = &vault.ctors[0];
    assert_eq!(mk_vault.name, "MkVault");
    assert_eq!(mk_vault.symbol, "OpaqueMod.MkVault");
    assert!(mk_vault.private, "MkVault must be marked private: true");
    let resolved = mk_vault
        .resolved
        .as_ref()
        .expect("MkVault must carry a resolved scheme");
    let branch_nom = resolved
        .nominals
        .iter()
        .find(|n| n.identity == "OpaqueMod.Branch")
        .expect("MkVault resolved.nominals must include unexported helper OpaqueMod.Branch");
    assert!(
        branch_nom.usage.is_some(),
        "unexported helper OpaqueMod.Branch must carry usage metadata"
    );
    let leaf_nom = resolved
        .nominals
        .iter()
        .find(|n| n.identity == "OpaqueMod.Leaf")
        .expect("MkVault resolved.nominals must transitively include OpaqueMod.Leaf");
    assert!(
        leaf_nom.usage.is_some(),
        "transitively referenced helper OpaqueMod.Leaf must carry usage metadata"
    );

    // Mixed exports PublicCtor (private: false) and retains SecretCtor (private: true).
    let mixed = iface
        .exports
        .types
        .iter()
        .find(|t| t.name == "Mixed")
        .expect("Mixed type export");
    assert_eq!(mixed.ctors.len(), 2, "Mixed ctors: {:?}", mixed.ctors);
    let pub_ctor = mixed
        .ctors
        .iter()
        .find(|c| c.name == "PublicCtor")
        .expect("PublicCtor");
    assert!(!pub_ctor.private, "PublicCtor must be public");
    let sec_ctor = mixed
        .ctors
        .iter()
        .find(|c| c.name == "SecretCtor")
        .expect("SecretCtor");
    assert!(sec_ctor.private, "SecretCtor must be private");

    // JSON round-trip preserves private flags and omits "private" on public constructors.
    let json = iface.to_json();
    assert!(json.contains("\"private\":true"), "JSON should serialize private:true");
    let parsed = cinch::interface::Iface::from_json(&json).expect("round-trip Iface");
    assert_eq!(parsed, iface);

    common::cleanup(&dir);

    // Surface privacy enforcement: consumers cannot construct, pattern-match, or import private ctors.
    for (tag, main_src) in [
        (
            "call_private_ctor",
            r#"module Main where
  import OpaqueMod
  main :: Int
  main = read-vault (MkVault 1 (MkBranch (MkLeaf 1)))
"#,
        ),
        (
            "pattern_private_ctor",
            r#"module Main where
  import OpaqueMod
  inspect :: Mixed -> Int
  inspect m = case m of
    PublicCtor n -> n
    SecretCtor n -> n
  main :: Int
  main = inspect (PublicCtor 1)
"#,
        ),
        (
            "explicit_import_private_ctor",
            r#"module Main where
  import OpaqueMod (Vault, MkVault)
  main :: Int
  main = 0
"#,
        ),
    ] {
        let cdir = common::project(
            tag,
            &[("OpaqueMod.cinch", OPAQUE_MOD), ("Main.cinch", main_src)],
        );
        let outcome = common::check(&cdir, "Main.cinch");
        assert!(
            outcome.is_err(),
            "surface privacy check {tag} must reject private constructor access"
        );
        common::cleanup(&cdir);
    }
}

#[test]
fn private_constructor_and_nested_helpers_drive_structural_share() {
    // Positive case: Vault has a private constructor referencing nested unexported
    // helpers (Branch -> Leaf -> Int), so the compiler proves `Share Vault` for `parMap`.
    let pos_main = r#"module Main where
  import Data.Array
  import Data.List
  import OpaqueMod

  sum-ints :: List Int -> Int
  sum-ints xs = case xs of
    [] -> 0
    x : rest -> x + sum-ints rest

  main :: Unit -> Int
  main _ =
    let vs = [make-vault 3, make-vault 7, make-vault 11] in
    let totals = parMap read-vault vs in
    if sum-ints totals == 42 then 0 else 1
"#;
    let pos_dir = common::project(
        "private_ctor_share_ok",
        &[("OpaqueMod.cinch", OPAQUE_MOD), ("Main.cinch", pos_main)],
    );
    let exe = common::build(&pos_dir, "Main.cinch", "vault_par")
        .expect("opaque type with Share private constructors + helpers must compile with parMap");
    let out = Command::new(&exe)
        .env("CINCH_HEAP_LIMIT", "256M")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_THREADS", "2")
        .output()
        .expect("run vault_par");
    assert!(
        out.status.success(),
        "vault_par failed: status={:?}\nstdout={}\nstderr={}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    common::cleanup(&pos_dir);

    // Negative case: NonShare hides a Bytes field inside its private constructor,
    // so `parMap` must reject passing `NonShare` across threads.
    let neg_main = r#"module Main where
  import Data.Array
  import Data.List
  import OpaqueMod

  touch :: NonShare -> Int
  touch _ = 1

  main :: Unit -> Int
  main _ =
    let xs = [make-non-share ()] in
    let _ = parMap touch xs in
    0
"#;
    let neg_dir = common::project(
        "private_ctor_nonshare_err",
        &[("OpaqueMod.cinch", OPAQUE_MOD), ("Main.cinch", neg_main)],
    );
    let neg_outcome = common::check(&neg_dir, "Main.cinch");
    assert!(
        neg_outcome.is_err(),
        "opaque type hiding non-Share Bytes in a private constructor must be rejected by parMap"
    );
    common::cleanup(&neg_dir);
}
