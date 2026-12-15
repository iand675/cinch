//! `cinch-migrate`: mechanical Draft 0.2 -> Draft 0.3 surface-syntax
//! source migrator for Cinch.
//!
//! The tool is line/lexeme oriented rather than AST driven: the source it
//! consumes is the *old* syntax, so it cannot reuse the new parser, and the
//! rewrites in `design/surface-syntax-v2-proposal.md` §9 are local enough
//! that a faithful line scanner keeps comments, blank lines and every byte
//! of formatting the syntax change does not require. The new parser
//! (`dasl-m1-seed/seed/src/parser.rs`) is the source of truth for each
//! emitted form; `tests` pins the shapes that were probed against it.
//!
//! Rewrites implemented (old -> new):
//!
//! * root `module X.Y where` + body indent  -> dropped, body dedented;
//!   `module X.Y` (nested / multi-module file) -> `module x/y`
//! * `::` -> tight `:` (signatures, binders, field/ctor types, ascriptions);
//!   a line-leading `::` joins the header it continues
//! * `record R p where` + fields -> `data R p = { f: T, ... }`
//! * `data X p where` + GADT block -> `data X p` + `| C: T` branches
//! * `codata C p where` + observations -> `codata C p = { obs: T, ... }`
//! * `type family F p where` + equations -> `type family F p { F x = ...; }`
//! * `where` dropped from `signature`/`instance`/`effect`/`machine`/`prim`/
//!   `type family`/`handler` headers (and from `handle ... with (handler E where`)
//! * `implicit instance N p :: S where` -> `instance N p: S`
//!   `instance N :: S where` -> `named instance N: S`
//! * `using (cs) =>` -> `(cs) =>`
//! * `A ->{E} B` -> `A -> [E] B`; `Unit ->{E} B` -> `[E] B`;
//!   `{E | e}` -> `[E, ..e]`, `{|e}`/`{e}` -> `[..e]`
//! * `refine (x :: T) with P` -> `{ x: T | P }`
//! * `refined (P) T` -> `{ <binder>: T | P }`, where the binder is the one
//!   free name of `P` that no earlier named parameter of the same signature
//!   binds and no application supplies (a predicate with no such unique name
//!   is reported instead of guessed)
//! * `proof n :: T` -> `proof n: T`; `proof n pats = e` -> `n pats = e`
//! * module paths in `module`/`import`/`export module` renamed through the
//!   map, dotted qualification `M.f` -> `m/f`
//!
//! Constructs with no mechanical translation are left recognisably untouched
//! and reported as `MIGRATE:` items (`lines::rewrite_line`).

mod blocks;
mod cli;
mod colons;
mod convert;
mod imports;
mod lines;
mod mask;
mod rename;

fn main() {
    cli::run();
}

#[cfg(test)]
mod tests {
    use crate::convert::convert_file;
    use crate::rename::{kebab_seg, RenameMap};

    fn map() -> RenameMap {
        let mut m = RenameMap::default();
        m.modules.insert("Data.List".into(), "data/list".into());
        m.modules.insert("Data.Time.DateTime".into(), "data/time/date-time".into());
        m.modules
            .insert("Effect.Buffered.Internal.Cell".into(), "effect/buffered/internal/cell".into());
        m.modules.insert("Data.Core".into(), "data/core".into());
        m
    }

    fn conv(src: &str) -> String {
        convert_file(src, "seed/prelude/Test.cinch", &map()).0
    }

    #[test]
    fn kebab_segments() {
        assert_eq!(kebab_seg("Data"), "data");
        assert_eq!(kebab_seg("DateTime"), "date-time");
        assert_eq!(kebab_seg("Lsp"), "lsp");
        assert_eq!(kebab_seg("Sha256"), "sha256");
        assert_eq!(kebab_seg("SimdExt"), "simd-ext");
    }

    #[test]
    fn drops_root_module_and_dedents() {
        let src = "-- head\nmodule Data.List where\n\n  x: Int\n  x = 0\n";
        assert_eq!(conv(src), "-- head\n\nx: Int\nx = 0\n");
    }

    #[test]
    fn parameterized_root_keeps_header() {
        let src = "module Data.List (ord :: Int) where\n\n  x: Int\n  x = 0\n";
        let out = conv(src);
        assert!(out.starts_with("module (ord: Int)\n"), "{out}");
        assert!(out.contains("\nx: Int\nx = 0\n"), "{out}");
    }

    #[test]
    fn colon_rewrite_is_tight_and_skips_comments_and_strings() {
        let src = "module M where\n\n  f :: Int -> Int  -- a :: b\n  f x = (x :: Int)\n  s = \"a :: b\"\n";
        let out = conv(src);
        assert!(out.contains("f: Int -> Int  -- a :: b"), "{out}");
        assert!(out.contains("f x = (x: Int)"), "{out}");
        assert!(out.contains("\"a :: b\""), "{out}");
    }

    #[test]
    fn leading_colon_joins_its_header() {
        let src = "module M where\n\n  foreign import ccall \"f\" g\n    :: forall (r :: Region) a. Int -> a\n";
        let out = conv(src);
        assert!(out.contains("foreign import ccall \"f\" g: forall (r: Region) a. Int -> a"), "{out}");
    }

    #[test]
    fn record_becomes_data_record() {
        let src = "module M where\n\n  record R a where\n    -- field\n    x :: a\n    y :: Int\n";
        let out = conv(src);
        assert_eq!(out, "\ndata R a = {\n  -- field\n  x: a,\n  y: Int,\n}\n");
    }

    #[test]
    fn data_where_becomes_pipe_branches() {
        let src = "module M where\n\n  data Option a where\n    -- | none\n    None :: Option a\n    Some :: a -> Option a\n";
        let out = conv(src);
        assert_eq!(
            out,
            "\ndata Option a\n  -- | none\n  | None: Option a\n  | Some: a -> Option a\n"
        );
    }

    #[test]
    fn multiline_ctor_signature_keeps_layout() {
        let src = "module M where\n\n  data X where\n    A ::\n      Int ->\n      X\n";
        let out = conv(src);
        assert_eq!(out, "\ndata X\n  | A:\n    Int ->\n    X\n");
    }

    #[test]
    fn header_where_is_dropped() {
        let src = "module M where\n\n  signature Eq a where\n    (==) :: a -> a -> Bool\n  effect Log (r :: Region) where\n    log :: Int\n  machine Vsr where\n    state = S\n";
        let out = conv(src);
        assert!(out.contains("signature Eq a\n"), "{out}");
        assert!(out.contains("effect Log (r: Region)\n"), "{out}");
        assert!(out.contains("machine Vsr\n"), "{out}");
    }

    #[test]
    fn using_becomes_haskell_constraints() {
        let src = "module M where\n\n  f :: forall a. using (bits :: Bits a) => a -> a\n";
        let out = conv(src);
        assert!(out.contains("f: forall a. (bits: Bits a) => a -> a"), "{out}");
    }

    #[test]
    fn effect_arrows_become_prefix_rows() {
        let src = "module M where\n\n  f :: Int ->{IO r} Int\n  g :: Unit ->{IO r, Cancel r} Int\n  h :: Int ->{|e} Int\n  k :: Int ->{IO r | e} Int\n";
        let out = conv(src);
        assert!(out.contains("f: Int -> [IO r] Int"), "{out}");
        assert!(out.contains("g: [IO r, Cancel r] Int"), "{out}");
        assert!(out.contains("h: Int -> [..e] Int"), "{out}");
        assert!(out.contains("k: Int -> [IO r, ..e] Int"), "{out}");
    }

    #[test]
    fn refine_becomes_brace_refinement() {
        let src = "module M where\n\n  type NonZero a = refine (n :: a) with NonZero n\n";
        let out = conv(src);
        assert!(out.contains("type NonZero a = { n: a | NonZero n }"), "{out}");
    }

    #[test]
    fn refined_binds_the_predicates_unbound_variable() {
        // `lim16-n` is bound by an earlier parameter, so `r` is the binder;
        // `Finite x` has a single free name and needs no telescope.
        let src = "module M where\n\n  f :: (lim16-n :: Nat) -> (lim :: refined (r == lim16-n) I64) -> Int\n  g :: Int -> refined (Finite x) F32 -> Int\n";
        let out = conv(src);
        assert!(
            out.contains("(lim16-n: Nat) -> (lim: { r: I64 | r == lim16-n })"),
            "{out}"
        );
        assert!(out.contains("{ x: F32 | Finite x }"), "{out}");
    }

    #[test]
    fn unbound_extra_predicate_name_is_reported() {
        // Two names no parameter binds: the migrator must not pick the first.
        let src = "module M where\n\n  f :: (lim :: refined (r == lim16-n) I64) -> Int\n";
        let (out, rep) = convert_file(src, "seed/prelude/B.cinch", &map());
        assert!(out.contains("refined (r == lim16-n) I64"), "{out}");
        assert!(
            rep.iter().any(|r| r.contains(":3: MIGRATE:") && r.contains("r, lim16-n")),
            "{rep:?}"
        );
    }

    #[test]
    fn refined_skips_a_bound_parameter_and_a_measured_name() {
        // `b` and `i` are bound by named parameters and `bytes-len` is
        // applied, so the only name left for the refinement is `r`.
        let src = "module M where\n\n  string-byte-index-from :: using (i <= bytes-len b) => (b :: Bytes) -> (i :: Nat) -> Nat -> refined (i <= r && r <= bytes-len b) Nat\n";
        let out = conv(src);
        assert!(
            out.contains("(b: Bytes) -> (i: Nat) -> Nat -> { r: Nat | i <= r && r <= bytes-len b }"),
            "{out}"
        );
    }

    #[test]
    fn refined_binds_the_result_name_the_parameters_leave_free() {
        let src = "module M where\n\n  bytes-new :: (extra :: Nat) -> refined (extra <= bytes-len out) Bytes\n";
        let out = conv(src);
        assert!(out.contains("(extra: Nat) -> { out: Bytes | extra <= bytes-len out }"), "{out}");
    }

    #[test]
    fn parameter_refinement_keeps_its_own_binder() {
        let src = "module M where\n\n  add-finite-f32 :: (x :: refined (Finite x) F32) -> refined (NotNaN r) F32\n";
        let out = conv(src);
        assert!(out.contains("(x: { x: F32 | Finite x })"), "{out}");
        assert!(out.contains("{ r: F32 | NotNaN r }"), "{out}");
    }

    #[test]
    fn ambiguous_refinement_is_reported_not_guessed() {
        let src = "module M where\n\n  h :: refined (u <= r && s <= r) Nat\n";
        let (out, rep) = convert_file(src, "seed/prelude/A.cinch", &map());
        // Left as it was: a guess here would silently bind the wrong name.
        assert!(out.contains("refined (u <= r && s <= r) Nat"), "{out}");
        assert!(!out.contains("{ "), "{out}");
        assert!(
            rep.iter().any(|r| r.contains(":3: MIGRATE:") && r.contains("u, r, s")),
            "{rep:?}"
        );
    }

    #[test]
    fn refinement_after_its_brace_keeps_a_space() {
        let src = "module M where\n\n  raw-div-u8 :: U8 -> refined (r /= 0) U8 -> U8\n";
        let out = conv(src);
        assert!(out.contains("{ r: U8 | r /= 0 } -> U8"), "{out}");
    }

    #[test]
    fn proof_signature_and_equation() {
        let src = "module M where\n\n  proof f :: (x :: Int) -> x == x\n  proof f x = refl\n";
        let out = conv(src);
        assert!(out.contains("proof f: (x: Int) -> x == x"), "{out}");
        assert!(out.contains("\nf x = refl"), "{out}");
    }

    #[test]
    fn instance_forms() {
        let src = "module M where\n\n  implicit instance Semigroup_Sum :: Semigroup Sum where\n    (<>) x y = x\n  instance FeAdd :: Add Fe where\n    add x y = x\n";
        let out = conv(src);
        assert!(out.contains("instance Semigroup_Sum: Semigroup Sum\n"), "{out}");
        assert!(out.contains("named instance FeAdd: Add Fe\n"), "{out}");
    }

    #[test]
    fn instance_with_constraints_and_params() {
        let src = "module M where\n\n  implicit instance Commutative_Pair t u :: using (ct :: Commutative t) => Commutative (t, u) where\n    comm x = x\n";
        let out = conv(src);
        assert!(
            out.contains("instance Commutative_Pair t u: (ct: Commutative t) => Commutative (t, u)\n"),
            "{out}"
        );
    }

    #[test]
    fn import_paths_and_qualified_references() {
        let src = "module M where\n\n  import Data.Time.DateTime as DT\n  import Data.List\n\n  f :: Int\n  f = DT.time-part (List.map id Nil)\n";
        let out = conv(src);
        assert!(out.contains("import data/time/date-time as DT"), "{out}");
        assert!(out.contains("import data/list"), "{out}");
        assert!(out.contains("DT/time-part (list/map id Nil)"), "{out}");
    }

    #[test]
    fn export_module_path_is_renamed() {
        let src = "module M where\n\n  export module Data.List\n";
        assert!(conv(src).contains("export module data/list"));
    }

    #[test]
    fn handler_expression_where_is_dropped() {
        let src = "module M where\n\n  f = handle body () with (handler Throw e where\n    return x -> Ok x)\n";
        let out = conv(src);
        assert!(out.contains("(handler Throw e\n"), "{out}");
        assert!(!out.contains("handler Throw e where"), "{out}");
    }

    #[test]
    fn prim_fragment_is_never_rewritten_but_its_tail_is() {
        let src = "module M where\n\n  prim add :: I64 ->{MVar} I64 where\n    unsafe llvm {\n      %p = inttoptr i64 %0 to ptr :: x\n      ret i64 %p\n    } uses (helper :: I64 -> I64)\n";
        let out = conv(src);
        assert!(out.contains("prim add: I64 -> [MVar] I64\n"), "{out}");
        assert!(out.contains("%p = inttoptr i64 %0 to ptr :: x"), "{out}");
        assert!(out.contains("} uses (helper: I64 -> I64)"), "{out}");
    }

    #[test]
    fn retired_constructs_are_reported_not_rewritten() {
        let src = "module M where\n\n  contract safety s for M where\n    always = True\n  rewrite r forall (x :: U32). where\n    match x\n";
        let (out, rep) = convert_file(src, "seed/prelude/S.cinch", &map());
        assert!(out.contains("contract safety s for M where"), "{out}");
        assert!(rep.iter().any(|r| r.contains(":3: contract:")), "{rep:?}");
        assert!(rep.iter().any(|r| r.contains(":5: rewrite:")), "{rep:?}");
    }

    #[test]
    fn blank_lines_and_comments_survive_record_conversion() {
        let src = "module M where\n\n  record R where\n    -- one\n\n    a :: Int\n";
        assert_eq!(conv(src), "\ndata R = {\n  -- one\n\n  a: Int,\n}\n");
    }

    #[test]
    fn multi_module_file_keeps_blocks() {
        let src = "module Defaults where\n  export A\n  signature Identity a where\n    seed :: a -> a\nmodule Main where\n  main :: Int\n  main = 0\n";
        let out = conv(src);
        assert!(out.contains("module defaults\n"), "{out}");
        assert!(out.contains("module main\n"), "{out}");
        assert!(out.contains("  signature Identity a\n"), "{out}");
    }

    #[test]
    fn import_when_clause_is_reported_and_dropped() {
        let src = "module M where\n\n  import Engine.Reactor.Darwin when os darwin\n";
        let (out, rep) = convert_file(src, "seed/prelude/R.cinch", &map());
        assert_eq!(out, "\nimport engine/reactor/darwin\n");
        assert!(rep.iter().any(|r| r.contains("when")), "{rep:?}");
    }

    #[test]
    fn comment_text_is_never_rewritten() {
        let src = "module M where\n\n  -- a :: b, ->{E}, using (x :: T) =>, record R where\n  f :: Int ->{IO r} Int  -- trailing :: note\n  f x = x\n";
        let out = conv(src);
        assert!(out.contains("-- a :: b, ->{E}, using (x :: T) =>, record R where"), "{out}");
        assert!(out.contains("-- trailing :: note"), "{out}");
        assert!(out.contains("f: Int -> [IO r] Int"), "{out}");
    }

    #[test]
    fn keyword_binders_and_uppercase_forall_binders_are_reported() {
        let src = "module M where\n\n  f :: forall (R :: Region) a. Carrier R a -> Carrier R a\n  meta :: Int\n  meta = 0\n  entry-meta :: Int\n  entry-meta = 1\n  h x = let snapshot = x in snapshot\n";
        let (_, rep) = convert_file(src, "seed/prelude/K.cinch", &map());
        assert!(rep.iter().any(|r| r.contains("uppercase binder")), "{rep:?}");
        assert!(rep.iter().any(|r| r.contains("contextual keyword")), "{rep:?}");
        // A kebab identifier that merely ends in a keyword is not reported.
        assert!(!rep.iter().any(|r| r.contains(":7:")), "{rep:?}");
        // A `let` binder may legally spell a contextual keyword.
        assert!(!rep.iter().any(|r| r.contains(":9:")), "{rep:?}");
    }
}
