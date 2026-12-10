# 18. Compile-time rules, queries, and macros

Every growing codebase accumulates rules that ordinary type signatures do not express: sensitive helpers that public routes must not call, repetitive boilerplate instances, or plugin variants that separate modules need to extend. In Cinch, compile-time rules read your project's checked declarations like database tables, emit custom compiler errors during `cinch check`, and generate typed Cinch code. Every generated declaration still passes through the normal type, effect, and ownership checker, so compile-time code can never bypass safety.

Prerequisites: [modules](08-modules.md) for imports and package boundaries, and [signatures and instances](09-signatures-and-instances.md) for typeclasses. The full specification is in [metaprogramming and relational rules](../reference/14-staging-and-macros.md).

<a id="define-a-macro-and-use-it"></a>
# Query declarations and enforce rules with meta

As Cinch compiles your package, it records your functions, attributes, and call sites in built-in read-only tables. You can write a `meta lint` rule that queries those tables and turns any match into a real compiler error during `cinch check`.

Suppose you mark sensitive helpers with `#[pii]` and want the compiler to forbid calling them from functions marked `#[public-route]`. You declare the two attributes, query `package/meta/calls` and `package/meta/attrs`, and insert an error into `compiler/Diagnostic` whenever a public route calls a PII helper directly:

<!-- cinch:reject contains="public route cannot call #[pii] helper" -->
```cinch
import meta/compiler (diag)

meta attr pii () on Function
meta attr public-route () on Function

meta lint forbid-direct-pii = do
  route-attr <- package/meta/attrs { name = "public-route" }
  call <- package/meta/calls { caller = route-attr.target }
  pii-attr <- package/meta/attrs { target = call.callee, name = "pii" }
  insert compiler/Diagnostic (
    diag/error "pii-in-route" call.span
      "public route cannot call #[pii] helper directly; redact first"
  )

#[pii]
read-ssn: Int -> String
read-ssn _ = "000-00-0000"

#[public-route]
handle-profile: Int -> String
handle-profile id = read-ssn id

main: Int
main = 0
```

Each line inside `do` joins rows across tables, just like a SQL query or logic rule:

- `route-attr <- package/meta/attrs { name = "public-route" }` matches every declaration tagged `#[public-route]`.
- `call <- package/meta/calls { caller = route-attr.target }` finds every call site inside that function.
- `pii-attr <- package/meta/attrs { target = call.callee, name = "pii" }` filters to calls targeting a `#[pii]` function.
- `insert compiler/Diagnostic (...)` turns each match into a compiler error at the call site's source span.

When built-in compiler tables are not enough, you can define your own compile-time tables with `meta table` (shown later in this chapter) and populate fixed rows with `fact`.

# Accumulate facts across callers with meta lattice

Checking direct calls only catches one hop. If `handle-profile` calls `load-user`, and `load-user` calls `read-ssn`, a single-hop check misses it. Worse, two helpers might call each other recursively. If a rule simply appended entries to a list in a loop, mutual recursion would spin forever or depend on file order.

A **lattice** solves this problem cleanly. Instead of collecting duplicates in a list, a `meta lattice` stores one value per key that only moves upward toward a stable fixed point. For reachability, a `BoolOr` cell starts at `False` and flips to `True` with `join-cell` whenever a path exists; once every reachable cell stops changing, the compiler knows the exact answer regardless of which module compiled first.

<!-- cinch:check -->
```cinch
import meta/compiler (diag)

meta attr pii () on Function
meta attr public-route () on Function

meta lattice ReachesPii (fn: Symbol): BoolOr

meta rule seed-pii = do
  a <- package/meta/attrs { name = "pii" }
  join-cell ReachesPii a.target True

meta rule propagate-pii = do
  c <- package/meta/calls
  True <- package/ReachesPii[c.callee]
  join-cell ReachesPii c.caller True

meta lint check-route-pii = do
  r <- package/meta/attrs { name = "public-route" }
  True <- package/ReachesPii[r.target]
  insert compiler/Diagnostic (
    diag/error "pii-reach" r.span
      "public route transitively reaches a #[pii] function"
  )
```

Cinch runs propagation rules like `seed-pii` and `propagate-pii` until nothing changes, and only then runs rules that count or negate rows (such as `none?` or `count`). Because the final lattice value depends only on which facts hold and not on file order, mutually recursive functions always produce the same result.

<a id="quote-typed-code-and-splice-it"></a>
# Generate typed declarations with quote-decls

When you want a rule to generate a constant or function, write a typed code template with `quote-value` (or `quote-decls` for multiple declarations) and insert it into `compiler/ValueDecl` using `decl/here`. A template is a declaration block; a `$(...)` slot splices a name into it, so one template can emit a family of declarations:

<!-- cinch:run exit=0 -->
```cinch
import meta/compiler (decl)

meta gen-answer: Sym -> ValueDeclAst
meta gen-answer name = quote-value
  $(name): Int
  $(name) = 42

meta rule emit-answer = do
  insert compiler/ValueDecl (decl/here (gen-answer 'answer))

main: Int
main = if answer == 42 then 0 else 1
```

Every emitted declaration is checked by the ordinary Cinch type, effect, and ownership checker after expansion. If a template splices the wrong type, the error points directly back to both the template and the splice site:

<!-- cinch:reject contains="type mismatch" -->
```cinch
import meta/compiler (decl)

meta gen-broken: Sym -> ValueDeclAst
meta gen-broken name = quote-value
  $(name): Int
  $(name) = "not an int"

meta rule emit-broken = do
  insert compiler/ValueDecl (decl/here (gen-broken 'broken))

main: Int
main = 0
```

# Templates are hygienic

Generated code never accidentally captures variables from the surrounding module, and free names inside a template resolve in the module where the rule was written:

<!-- cinch:run exit=0 -->
```cinch
import meta/compiler (decl)

x: Int
x = 41

meta gen-hygienic: Sym -> ValueDeclAst
meta gen-hygienic name = quote-value
  $(name): Int
  $(name) = let x = 1 in x + 41

meta rule emit-hygienic = do
  insert compiler/ValueDecl (decl/here (gen-hygienic 'result))

main: Int
main = if result == 42 then 0 else 1
```

Here `result` evaluates to `42`: the template's own `let x = 1` shadows the module's `x` only inside the generated declaration, and the module's `x` (`41`) is never captured by the template.

Rules must also avoid self-contradictions. If a rule checks that a row is absent with `none?` and then inserts that same row, neither "present" nor "absent" is consistent. Cinch orders rules into dependency layers (called **stratification**) and rejects any cycle through `none?` or recursive declaration generation with `E-META-STRATIFY` or `E-META-GEN-CYCLE`:

<!-- cinch:reject contains="E-META-" -->
```cinch
meta table Step = { n: Nat }

meta rule bad-cycle = do
  guard (none? (package/Step { n = 1 }))
  insert package/Step { n = 1 }

main: Int
main = 0
```

# Compile-time input is a capability

Pure `meta rule` queries have no ambient access to the filesystem, network, clock, or random numbers, so builds stay deterministic and cacheable. When you need compile-time data from a configuration tool or external schema, `snapshot` runs the declared source into a `meta table` and pins its content digest in the build lockfile:

```cinch
import meta/compiler (decl)

meta table BuildConfig = { env_name: String, value_expr: ExprAst }

snapshot "config" (env = "CINCH_CONFIG_TOOL") into BuildConfig

meta rule emit-build-config = do
  cfg <- local/BuildConfig
  insert compiler/ValueDecl (decl/here (quote-value
    configured-flag: Bool
    configured-flag = $(cfg.value_expr)))
```

Because `snapshot` records the fetched content, re-running a build with the same inputs produces identical tables and generated code.

<a id="where-the-boundary-still-holds"></a>
# Extend variants with open data

Sometimes a plugin or subsystem needs to add constructors to a shared enum without editing a central file. Declare the type with `open data` and a sealing scope (`package` or `world`), and add constructors from other modules with `extend`:

<!-- cinch:run exit=0 -->
```cinch
open data Command (scope = package)
  | Ping

extend Command
  | Status

describe: Command -> Int
describe cmd = case cmd of
  Ping -> 1
  Status -> 2

main: Int
main = if describe Status == 2 then 0 else 1
```

At the end of the package (for `scope = package`) or at final link time (for `scope = world`), the compiler seals the variant set so pattern matching like `describe` remains exhaustive.

<a id="cinch_stage_mode-selects-where-compile-time-input-comes-from"></a>
# Inspect tables and rules with cinch meta

Because compile-time rules operate on structured tables rather than opaque macro scripts, you can inspect schemas, run ad-hoc queries, trace why a rule fired, and diff rule outputs between commits directly from the CLI:

```sh
# List every meta table, column, and constraint in scope
cinch meta schema --json

# Run an ad-hoc read-only query against the package's converged tables
cinch meta query 'do { f <- package/meta/functions; guard (f.name == "main"); pure f }' --format table

# Print rows in a table or explain why a specific row or wrapper exists
cinch meta inspect package/meta/functions
cinch meta explain ReachesPii handle-profile

# View dependency strata and rule timings, or diff rule outputs across commits
cinch meta graph --strata && \
  cinch meta stats && \
  cinch meta diff HEAD~1..HEAD
```

# What the compiler enforces

- `meta rule` and `meta lint` execute in a deterministic sandbox with no ambient filesystem, clock, or network access; external inputs arrive only via `snapshot`.
- Rules run in dependency layers so cycles through `none?` or recursive declaration generation fail with `E-META-STRATIFY` or `E-META-GEN-CYCLE`.
- Columns in `meta table` and `meta lattice` only store plain serializable data (primitives, compiler symbols, and finite records or lists, rather than functions or mutable references), so tables can be hashed, compared, and saved into build interfaces.
- Code templates (`quote-value`, `quote-decls`) enforce lexical hygiene, and every emitted declaration passes normal type, effect, and ownership checking with expansion provenance attached.
- Package manifests control which `compiler/*` tables a `meta` module can write (`E-META-CAPABILITY`).
- `open data` seals its constructors at the declared `package` or `world` boundary so `case` matches stay exhaustive.

# Diagnostics you will meet

| You wrote | The compiler says |
| --- | --- |
| A template that emits a mismatched type | `type mismatch` with template and expansion provenance |
| A rule with cyclic negation (`none?`) or cyclic generation | `E-META-STRATIFY` or `E-META-GEN-CYCLE` |
| Generating declarations or diagnostics without manifest permission | `E-META-CAPABILITY` |
| Storing a function closure in a `meta table` | rejected because table columns must hold plain serializable data |
| Two conflicting writes to a `#[key]` table or `Const` lattice cell | `E-META-CONFLICT` |

# Exercises

**Exercise 1.** You want to forbid any function tagged `#[no-alloc]` from calling an allocating helper, even through two intermediate wrapper functions. Should you query `package/meta/calls` once, or use a `meta lattice`? Explain why.

<details><summary>Answer</summary>

Use a `meta lattice` (such as `BoolOr`) over functions. Querying `package/meta/calls` once only catches direct one-hop calls. A lattice propagates the flag backward across arbitrarily deep call chains and terminates cleanly even if two helpers call each other recursively.

</details>

**Exercise 2.** Why does Cinch typecheck code emitted by `quote-decls` *after* expansion, instead of trusting the rule author?

<details><summary>Answer</summary>

A `meta rule` can splice expressions, fields, or identifiers built dynamically from tables. Checking emitted declarations through the standard type, effect, and ownership pipeline ensures generated code upholds every safety guarantee in the language, and expansion provenance points any error straight back to the template that emitted it.

</details>

Next: [laws, rewrites, and performance](19-rewrites-and-performance.md).
