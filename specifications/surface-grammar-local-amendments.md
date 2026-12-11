# Surface grammar local amendments

Source: local draft in this repository (added after the documentation export)  
Added: 2026-10-24

---

[Documentation overview](../overview.md)

Draft 0.1. The exported [Surface syntax and grammar](surface-syntax-and-grammar.md)
is the normative draft 0.2 grammar. This page collects the amendments the
implementation has adopted where the draft EBNF is silent or has been
superseded, so the deltas are auditable in one place. Each entry names its
decision record in `compiler/CONFORMANCE.md` where applicable.

# 1 Type grammar

- **Tuple types.** The draft has tuple expressions `(e1, e2)` and tuple
  patterns but no tuple types, which leaves tuples untypeable. The type
  grammar gains `tuple_type = "(", type, ",", type, { ",", type }, ")"` for
  arity 2 and above. Tuples are structural products; they are not `Sigma`
  (dependent pairs keep their own syntax and arrive with the dependent core).
- **Effect rows as type arguments.** `Thunk {e} a` and `Lazy {e} r a`
  (laziness and reclamation specification) apply an effect row as the first
  argument of a type constructor. In the argument position `{e}`, a lone
  lowercase identifier is the row variable; labels are constructor paths as
  elsewhere in rows. See [Lazy computation and reclamation
  specification](lazy-computation-and-reclamation-specification.md).
- **Effect label arguments.** An effect label takes at most one region
  argument in this draft: `Eval r`. The draft's `effect_label = con_path,
  { atomic_term }` is restricted accordingly for now.

# 2 Binding forms

- **`~` memo bindings.** `~ pattern = term` inside `let` and `where` blocks
  introduces a memo binding (laziness and reclamation specification,
  section 5). The bare `~` is reserved punctuation; symbol operators such as
  `~>` and `<~>` remain valid. In the draft, `lazy`-style deferral had no
  binding form; this replaces the interim reserved word `lazy`, which is
  therefore not a keyword.
- **`~` patterns are not irrefutable patterns.** The draft's `pattern`
  production admits `~p`-style irrefutable patterns only in Haskell; this
  grammar reserves `~` for the binding form. Whether argument positions gain
  irrefutable patterns is an open decision in the laziness specification.

# 3 Records

- The draft's `record_decl` and `field_decl` are adopted with named-field
  construction `R { x = e }` and postfix projection `e.x`. Record patterns
  `R { x = p }` bind fields by name; fields may be listed in any order.
  `codata` shares the record syntax but is reserved for the codata chapter.
  `erased` fields are parsed and rejected until the erasure slice lands.
- Field names are overloaded across records: `e.x` reads the field of
  the record `e`'s type names, never a record chosen by the field name.
  When that type is not yet known, the access is a compiler-solved
  `HasField "x" r a` obligation, solved once the definition fixes `r`
  (surface syntax v2 proposal, native optics, states when it is solved
  and what an unresolved one reports).

# 4 Reserved words and punctuation

- Reserved punctuation adds bare `~` to the draft's list (which already has
  `$`, `=`, `|`, `!`, `@`, and the multi-character forms). Maximal munch of
  symbol runs still applies: `~>` is an operator, `~` is not.
- `delay`, `force` and `demand` remain ordinary names; they are builtin
  forms in the bootstrap compiler only where no user definition shadows
  them, and the language-level story is the prelude's (laziness and
  reclamation specification, section 2).

# 5 Attribute annotations

- `#[...]` attributes (attribute annotations specification) prefix
  declarations, constructor and field declarations, function clauses,
  `case` alternatives, guards, and the branches of `if`. Grammar:
  `attribute = "#[", attribute_name, [ attribute_args ], "]"` where the
  name may be dotted and arguments are literals or a `name = literal`
  list. `#` is otherwise unused in the token grammar (comments are
  `--`), so `#[` is unambiguous. The forms are adopted here ahead of the
  implementation slice: the compiler currently rejects `#[` at the
  lexer.

# 6 Bitwise and arithmetic operators

- New operator spellings over the class stack (decision D90/D91):
  `&`, `|`, `^`, `<<`, `>>` are wrappers over the `Bits` class;
  `%` and `/` are the `Rem` and `Div` class methods, whose instances
  cover the mathematical `Nat` and `Int` only (machine integers keep the
  explicit checked/wrapping/saturating families, primitive types
  specification sections 4 and 8). The divisor is a `NonZero a`, so
  division and remainder are total (2026-10-30).
- Precedence follows the Rust reference table, laid onto the draft's
  0-9 scale; the new binary operators are left associative like Rust's:

  ```
  infixl 9 *, /, %
  infixl 8 +, -
  infixl 7 <<, >>
  infixl 6 &
  infixl 5 ^
  infixl 4 |
  infix  3 ==, /=, <, <=, >, >=
  infixr 2 &&
  infixr 1 ||
  ```

  The relative order of the pre-existing operators is unchanged, so no
  previously valid program re-parses differently.
- Bitwise NOT has no operator spelling: both candidate symbols are
  reserved punctuation (`!` and `~`), so `bitNot` remains the spelling.
- A bare `|` is reserved punctuation (the guard and effect-row
  separator) but doubles as the operator `|` in operator-name position:
  fixity declarations, parenthesized operator definitions, and infix
  application. Elsewhere it keeps its contextual role.

# 7 Capability supply clauses

- The runtime capability supply `with (io = e) in body` (runtime
  capabilities specification) adds `with (...) in` to the grammar: a
  `with` followed by a parenthesized binding list is closed by `in`.
  Layout resolves which `in` belongs to which construct by nesting: a
  supply clause's `in` is the token immediately after the clause's
  closing `)`, so `let x = with (io = e) in x in y` interleaves
  correctly, and a `let`'s `in` is unaffected by supplies around it.
- Known ambiguity: a `handle` operand written as a parenthesized
  expression immediately before a `let`-closing `in` (as in `let x =
  handle e with (h) in x`) is indistinguishable from a supply clause at
  the layout layer, which cannot see inside the parens. The paren group
  is read as a supply clause; write the handler operand unparenthesized
  or bind it first. A `with (...)` group without `name = e` bindings is
  rejected by the parser with a supply-binding diagnostic.

# 8 Identifiers, dashes, and minus

- Identifiers may continue with `!` or `?` after their first character,
  in any position and in any run (`print!`, `empty?`, `read!?`, `a!b`);
  a sigil is an identifier character for the dash glue below and for
  the minus contract (`x!-y` is one name, `x!-1` subtracts). Neither
  sigil starts an identifier, so in symbol position a `!` or `?` is an
  operator run as before (`!=`, `?`, `(!)`), and keywords compare whole
  spellings (`if?` is a name, `if` is reserved) (D422).
- A `!` tight before a token tree opener (`(`, `[`, `{`) is not part of
  the name: that is `macro_call`'s bang, so `name!(...)` invokes a macro
  and a name ending in `!` invokes by spelling one more bang
  (`print!!(...)`). Documented consequence: because a sigil binds
  rightwards into the name, an operator beginning with one needs a
  space before it (`x != y` is the operator; `x!=y` is the name `x!`
  then `=`).
- Identifiers may contain dashes: a `-` tight on both sides between
  identifier characters is identifier glue (`int-digits-into`, `x-y`).
  Digits do not continue an identifier, so `1-2` and `x-1` are
  subtraction (`x-1`: the `-` cannot glue `1`, so it is the operator).
- A `-` tight only to what follows (space before, digits after) is the
  sign of a negative literal: `f -42`, `x = -3`, and `(-42)` all treat
  `-42` as one atom. A signed literal is one atom everywhere an atom is
  expected; no `negate` is needed to write a negative number.
- Otherwise `-` is the binary minus (spaced `x - 1`; tight-left before
  digits `x-1`).
- Prefix `-` in a prefix position (after `(`, `,`, `=`, `->`, `then`,
  `else`, `of`, or an operator) negates any expression through the
  `Neg` class method, not only literals.
- Prelude function names use dash style (`nat-to-string`,
  `int-digits-into`); type and class names stay capitalized. Intrinsic
  symbol names (`cinch.prim.*`) are symbol identity, not surface
  API, and are unchanged.

# 9 Binding groups and recursion

- `let b1; b2; ... in e` binds a group; each binding uses the `where`
  declaration grammar (pattern equations, `~` memo bindings, local
  function equations). The group form replaces nested single `let`s.
- `letrec` admits a binding group whose names occur in their own or
  siblings' bodies only under a lambda, a `~` memo body, or a `delay`.
  These are the language's explicit suspension positions, so recursion
  never introduces implicit laziness. An eager cycle is a compile error
  naming the variable and the missing guard ("unguarded recursion; wrap
  the use in `delay` or a lambda").
- Tail recursion MUST run in constant stack: self and mutual tail calls
  in a recursive group compile to jumps or tail-marked calls
  (design/recursive-bindings-and-tail-calls.md section 3); a group that
  cannot be tail-marked falls back to ordinary calls and the compiler
  report says so.

# 10 Collection literals

- `[a, b, c]` desugars to `from-list` at the expected type's `FromList
  c e` instance (elements typed by the literal); unconstrained, it
  defaults to the prelude `List`.
- `{k => v, k2 => v2}` desugars to `from-map` over a `List (k, v)` of
  pairs at the expected type's `FromMap m k v` instance.
- Instances opt in per container; the slice also introduces the
  prelude `Map k v` (ordered map over `Ord k`).
- The desugar is a compile-time macro expansion: when the elements are
  compile-time known (stage constants), the construction is evaluated
  at compile time and the result is emitted as a constant value (no
  runtime `from-list`/`from-map` call); otherwise the expansion is the
  ordinary runtime class call. The fold boundary (which literals folded
  and which stayed runtime) is a compiler report item.

# 11 Module exports and imports

- `export name, ...` declarations re-export names, including imported
  ones (`export Config.parse`, `export module Data` re-exports
  everything imported from `Data`). Without `export` declarations a
  module exports its declared names as before; imports are private
  until re-exported.
- Import renaming: `import Foo as F` renames the module alias;
  `import Foo (x as y, z)` renames and selects members;
  `import Foo hiding (x, y)` brings in the whole surface except the
  named members, which are then out of scope bare and under the
  qualifier. `hiding` is a contextual word (an ordinary name outside
  this position), a hidden name MUST be a member of the module's
  surface, a hidden operator's fixity is not imported, and an import
  MUST NOT both select and hide. Duplicate unrenamed imported names
  are a compile error naming both sources; renaming one or hiding one
  is the fix.
- File-type import converters (the TypeScript loader analogy):
  `import data "config.json" as config` binds the converted value of a
  non-source file; the extension selects the converter. Built-ins:
  `json` (to a `Json`-shaped value or a decoded record at the declared
  type), `txt` (to `String`), `bytes` (to `Bytes`). Plugins are
  stage modules registered per extension, running under the P9 staging
  discipline (budget, capability limits, secrets redaction), with
  provenance and the converter identity plus file content hash recorded
  in the manifest (the import's contract covers the conversion, not the
  file bytes). A converter failure is a build error naming the file and
  converter.

# 12 Tick syntax: symbols and names

The tick lexeme `'` has Template Haskell's correspondence (a name
quote) and Lisp's (a quoted symbol); it is one spelling in three
contexts, decided 2026-10-26 at the user's direction.

- **`'foo` in expression or pattern position** is a `Symbol` literal
  (primitive-types specification section 9): interned at compile time,
  identity-tested in patterns. Dash names work (`'int-digits-into`).
- **`'foo` in a staging or macro name position** is a value `Name` (the
  `Name` macro signature member of decision D46); **`''T`** is a type
  `Name`. These feed `quoteDecls` token trees and macro APIs that want
  names rather than values.
- **Char literal precedence**: `'a'` (one character between ticks) is a
  `Char` literal and wins; `'a` followed by anything else is a symbol;
  `'foo` is always a symbol. The rule is lexical and deterministic:
  tick, one character, tick means `Char`.
- One lexeme, no dual spelling: there is no `:name` keyword form.

The runtime value form of a name is the interned `Symbol`; the staging
form is a `Name`. A macro that reifies a `Name` into a symbol literal
gets the interned constant for the same spelling.

# 13 Rejected for now (see compiler/CONFORMANCE.md)

The remaining named rejections are the design refusals: constructor
matches against families applied to rigid indices (D35), `~`
irrefutable patterns in function argument positions, superclass
entailment (a class constraint entails nothing), and the parameterized-
module composition forms (D116). Everything else the draft EBNF once
listed here has landed with its own amendment or spec section (handlers
and `do`, quotations, macros, `rewrite`, `upgrade`, `foreign`,
concurrency forms); if a form parses to a rejection today, the error
names it and this list is the place to record why.

# 14 Decision provenance and later amendments (2026-10-28)

Dated provenance for the sections above (decisions in
`compiler/CONFORMANCE.md`), plus decision clusters this page had not
yet recorded. The dash identifier/minus contract (D102, D128-D129) and
`range_literal` (D262-D267) carry their dated notes on
[Surface syntax and grammar](surface-syntax-and-grammar.md) because
they amend its normative EBNF.

- Section 1 records D1 (tuple types) and the lazy chapter's type
  arguments (D2 carry-forward); section 2 the `~` memo binding (D15-D19
  usage rules); section 3 record forms (D8 evaluation order);
  section 4 the reserved-word list (D2/D102). Sections 5 and 10's
  attribute syntax ride the attribute chapter (D48-D54). Section 6 is
  D90-D91 (2026-10-26); section 7 is D21-D22 (2026-10-24); sections
  8-11 are P19 (D102-D110, D128-D149, 2026-10-26); section 12 is
  D123/D232-D237 (2026-10-26/27); section 13 names D35 and D116.
- **`do` `let` groups (D24 as amended by D262-D267), 2026-10-28.**
  `do_statement = "let", local_block` binds one whole local block
  group (never binding a name twice, the letrec rule) through the
  shared elaboration: only simple value bindings sequence under CPS,
  with D24's error for parameterized/`~` bindings and the `cps_let`
  error for destructuring. `let ... in` keeps its
  replace-nested-singles shadowing.
- **`Name` type and reification (D268-D270), 2026-10-28.** `Name` is a
  compile-time builtin type and macro signature member: hygienic name
  splices in `quoteDecls` name positions (the chosen name binds at the
  insertion site as written while template binders rename apart) and
  `name-to-sym`/`sym-to-name` reification (tick quotes and bare names
  in `Name` arguments; holes accept `Name`, `Symbol`, and single-name
  `Syntax`). This completes section 12's staging half.
- **Nested `let` depth limit (D268), 2026-10-28.** Nested `let`/
  `letrec` elaboration carries a named depth limit of 128; the
  diagnostic fires at the 129th.
- **Contextual `unsafe` (D221, D238-D239), 2026-10-28.** `unsafe` is
  recognized contextually and stays usable as an identifier (the prim
  chapter's per-body prefix); the tree-sitter grammar resolves `unsafe`
  and attributes by one-token lookahead to match. Accepted grammar
  divergences recorded by the tooling slice: tabs in indentation are
  whitespace in the grammar (the compiler rejects), `#[` name adjacency
  is not enforced, and do-let groups follow the normative EBNF here.
- **Cinch naming (D278-D281), 2026-10-28.** The language is Cinch:
  sources `.cinch`, interfaces `.cinchif`, runtime externs `cinch_*`;
  section 8's intrinsic symbols are `cinch.prim.*`.
- **Sigil identifiers (D422), 2026-11-11.** Section 8 admits `!` and `?`
  as identifier continuation characters: after the first character, in
  any position and any run (`print!`, `empty?`, `read!?`, `a!b`), never
  as the first character, so a sigil in symbol position is still an
  operator run (`!=`, `?`, `(!)`) and the reserved punctuation is
  unchanged. A `!` tight before `(`, `[` or `{` stays `macro_call`'s
  bang, so `name!(...)` invokes a macro and `print!!(...)` invokes the
  macro `print!`. Keywords compare whole spellings, so `if?` is a name
  and `if` is reserved. Because a sigil binds rightwards, an operator
  beginning with one needs a space before it (`x != y` operates;
  `x!=y` is the name `x!` then `=`). Identity spelling is unchanged
  (`print!` is `print$21`, `empty?` is `empty$3f`), and the Core text
  format already admits `$` in a name segment. Both lexers, the
  tree-sitter scanner, the five editor syntaxes and the Core spelling
  table pin the rule
  (`seed/tests/syntax_sigil_identifiers.rs`,
  `seed/tests/bootstrap_lexer.rs`,
  `seed/tests/bootstrap_export_types.rs`).

# 15 Default method implementations

An equation in a `signature` block for one of its declared methods is that
method's default. The surface grammar's `declaration_block` already admits
the equation; this section gives it a meaning.

```haskell
signature Monoid a where
  mempty :: a
  mconcat :: using (s :: Semigroup a) => List a -> a
  mconcat xs = case xs of
    Nil -> mempty
    Cons y ys -> y <> mconcat ys
```

- **Taking and overriding.** An instance that defines the method uses its
  own equations. An instance that omits it takes the default, checked at
  the instance's types exactly as if the instance had written it, so each
  instance gets code specialized to its own type. An instance that omits a
  method with no default is refused, as before.
- **What a default may use.** The class's own methods (through the
  instance being defined) and the method's own `using` constraints: a
  default that needs another class states it on the method, as `mconcat`
  states `Semigroup a` above, and every caller and instance then supplies
  it. There are no superclasses, so this is the only way a default reaches
  another class's methods.
- **Scope.** A default resolves names in the class's module, where it was
  written: it may call that module's private helpers, and an instance in
  another module need not import what the default uses.
- **Checked at the class.** Each default is type-checked once at its
  method's general scheme when the class's module is checked, so a broken
  default is reported at the class, in the class's file, even if no
  instance takes it.
- **Part of the class's contract.** An instance elsewhere inlines the
  default, so the class's interface records each default's identity (the
  hash of its generic elaboration) beside the method's scheme. A changed
  default changes the class's interface and rechecks the instances that
  depend on it; an unchanged one leaves them alone.
- **At any carrier.** A default is written against the method's general
  type. Where an instance's method type has more arrows than the default
  binds (`Monoid (t -> u)` makes `mconcat`'s `List a -> a` into
  `List (t -> u) -> t -> u`), the taken default is eta-expanded to the
  instance's arity: the same function. At a refinement instance (whose own
  equations check at the container's types), a taken default checks at the
  refined type instead: it composes the instance's own methods, which exist
  there and preserve the refinement by construction.
- **Rejected.** An equation for a name the block does not declare as a
  method (the default needs the method's signature in the same block).

# 16 Guards and match coverage

A `case` alternative may carry a guard, `pattern | guard -> body`. The
first alternative whose pattern matches and whose guard evaluates to
`True` runs; a failing guard falls through to the later alternatives in
source order.

- **A guarded alternative covers nothing.** Coverage is checked over the
  unguarded alternatives alone: a match is accepted only when they cover
  every constructor and value of the scrutinee (an integer, `Nat` or
  `Symbol` column needs a catch-all, since its literals never exhaust the
  type). The checker does not reason about guard expressions, so
  `x | x < n` followed by `x | x >= n` is rejected; the last case is
  written unguarded. Function equations follow the same rule, so a
  literal equation ladder ends in a catch-all equation.
- **The always-true guard.** Cinch has no `otherwise`; the literal guard
  `True` is the always-true spelling and counts as unguarded. Any other
  expression, even one that is constantly true, is a guard.
- **The diagnostic.** A match that fails coverage is a compile error
  naming the uncovered constructor or value (for example "non-exhaustive
  patterns: constructor None is not covered by an unguarded row") and
  suggesting an unguarded final alternative. A well-typed match
  therefore never runs out of alternatives at runtime; there is no
  fall-through fault (`design/no-faults.md` section 3).
