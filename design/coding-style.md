# Cinch Coding Style Guide

This guide defines the idiomatic style for writing Cinch code across `compiler/`, `seed/prelude/`, `packages/`, and `examples/`.

---

## 1. Reuse the standard library first

Before writing any helper—especially for characters, UTF-8, byte scanning, string building, encoding, hashing, collections, or parsing—check `seed/prelude/` first. Do not reinvent stdlib primitives or write manual ASCII/UTF-8 byte-math ladders.

### Commonly reinvented modules (check these before writing helpers)

| Domain | Modules to reuse |
| --- | --- |
| Characters & Unicode | `Data.Char` (`is-ascii-digit`, `is-ascii-hex-digit`, `is-ascii-alpha`, `is-ascii-alpha-numeric`, `is-ascii-space`, `is-ascii-upper`, `is-ascii-lower`, `to-upper-ascii`, `to-lower-ascii`, `digit-value`, `hex-digit-value`), `Data.Ascii`, `Data.Unicode` |
| UTF-8 & Strings | `Text.Utf8`, `Data.Bytes.Utf8`, `Data.String`, `Text.Strconv`, `Text.Show` |
| Builders & Buffers | `Text.Builder`, `Text.StringBuilder`, `Data.Bytes.Build`, `Data.BytesBuilder`, `Data.Bytes.View`, `Data.Bytes.Search`, `Data.Bytes.Split`, `Data.Bytes.Fields` |
| Scanning & Parsing | `Text.Scan`, `Text.Parse`, `Text.Lex`, `Text.Regex` |
| Web & Wire Formats | `Text.Json`, `Text.Url`, `Text.Uri`, `Text.Cookie`, `Text.Mime`, `Text.Multipart`, `Text.Html`, `Text.Base64`, `Text.Hex`, `Net.Http.Types` |
| Collections | `Data.List`, `Data.Vector`, `Data.HashMap`, `Data.Map`, `Data.Set`, `Data.NonEmpty`, `Data.Mutable.*` |
| Crypto & Hashing | `Crypto.Hmac`, `Text.Sha256`, `Text.Fnv`, `Text.Crc32`, `Data.Hash` |
| Abstractions | `Algebra.Semigroup`, `Algebra.Monoid`, `Category.Functor`, `Category.Applicative`, `Category.Monad`, `Category.Foldable`, `Category.Traversable`, `Category.Alternative`, `Effect.Sequencing`, `Function.Combinators` |

### Avoid large `if-else` chains

Replace sprawling `if ... else if ...` chains—especially for byte/character classification, token dispatch, or status/tag mapping—with `Data.Char` predicates or `case` expressions with pattern matches and guards.

```cinch
-- Avoid
classify-byte :: Nat -> TokenKind
classify-byte b =
  if b == 32 || b == 9 || b == 10 || b == 13 then Space
  else if b >= 48 && b <= 57 then Digit
  else if (b >= 65 && b <= 90) || (b >= 97 && b <= 122) then Alpha
  else if b == 45 then Dash
  else Other

-- Prefer (with `import Data.Char as Char`)
classify-char :: Char -> TokenKind
classify-char c = case c of
  '-'                       -> Dash
  _ | Char.is-ascii-space c -> Space
  _ | Char.is-ascii-digit c -> Digit
  _ | Char.is-ascii-alpha c -> Alpha
  _                         -> Other
```

---

## 2. Naming: rely on qualified modules, not type prefixes

Do **not** prefix function names, record fields, or enum constructors with the enclosing type name or an abbreviated type tag (`hm-`, `wr-`, `ts-`, `hash-map-`, etc.). Use qualified module imports to disambiguate instead.

- **Functions:** Name operations by what they do (`empty`, `insert`, `lookup`, `delete`, `render`, `encode`, `decode`), not `hash-map-empty` or `html-render`. Callers import qualified:
  ```cinch
  import Data.HashMap as HashMap
  import Web.Html as Html

  let m = HashMap.insert "k" 1 HashMap.empty
  ```
- **Record fields:** Use plain, semantic field names (`status`, `headers`, `body`, `etag`, `title`, `done`) rather than abbreviated prefixes (`wr-status`, `td-title`, `ts-items`). Cinch's dot-projection (`resp.status`, `item.title`) already scopes field access by the receiver's type.
- **Enum / ADT constructors:** Use clean domain names (`Get`, `Post`, `Put`, `Delete`; `Pending`, `Running`, `Closed`; `Text`, `Element`, `Fragment`), not `HttpMethodGet` or `ChanStateOpen`. Qualify by module when two modules export the same constructor name (`Http.Get`, `Channel.Open`).

---

## 3. Embrace Haskell idioms, typeclasses, `Foldable`, `do` blocks, and combinators

Write declarative, compositional code using Cinch's standard algebraic and categorical abstractions rather than hand-rolled recursive loops and boilerplate plumbing.

- **Typeclasses:** Implement and use `Eq`, `Ord`, `Show`, `Hash`, `Semigroup` (`<>`), `Monoid` (`mempty`), `Functor` (`map`, `<$>`), `Applicative` (`pure`, `<*>`, `lift-a2`), `Monad` (`>>=`, `join`, `>=>`, `<=<`), `Foldable`, `Traversable`, and `Alternative` wherever a type has a lawful instance.
  - Place instances in the type's home module (no orphan instances).
  - Remember Cinch's explicit-constraint rule: a class constraint entails nothing, so state the exact constraints a function needs (e.g., `using (f :: Functor m, a :: Applicative m)`).
- **`Foldable` combinators:** Import `Category.Foldable` and use `any`, `all`, `elem`, `not-elem`, `find`, `fold-map`, `foldr`, `foldl`, `sum`, `product`, `null`, and `length` instead of writing bespoke recursive list/container traversals (`any-done`, `all-valid`, `find-header`, etc.).
  ```cinch
  -- Avoid hand-rolled recursive predicate checks
  -- Prefer:
  has-done :: List TodoItem -> Bool
  has-done = Foldable.any (\item -> item.done)
  ```
- **`do` blocks for `Option` / `Result` sequencing:** Prefer `do` blocks backed by `OptionSequencing` or `ResultSequencing` (from `Effect.Sequencing`)—or `<$>` / `>>=` for short pipelines—over nested pyramids of `case ... of Some x -> case ... of Some y -> ...` or `Ok x -> case ... of Ok y -> ...`.
  ```cinch
  -- Prefer `do` with ResultSequencing / OptionSequencing over nested case destructures
  load-config :: using (seq :: ResultSequencing ConfigError) => String -> Result ConfigError Config
  load-config raw = do
    doc  <- parse-toml raw
    host <- require-string "host" doc
    port <- require-port "port" doc
    pure (Config { host = host, port = port })
  ```
- **Function combinators & `$`:**
  - Import `Function.Combinators` (`identity`, `const`, `compose`, `flip`, `on`, `(|>)`, `fst`, `snd`, `curry`, `uncurry`) instead of writing trivial lambdas like `(\x -> x)` or `(\x _ -> x)`.
  - Use `$` (right-associative low-precedence application) and `|>` (forward pipeline) to eliminate deep chains of trailing parentheses.
- **Unparenthesized nested `case`:** Do not wrap unrelated nested `case` expressions in defensive outer parentheses; rely on clean layout indentation (and if a valid layout-indented nested `case` fails to parse, fix the parser rather than littering code with parens).

---

## 4. Choose linear and ownership annotations intentionally

Cinch's multiplicity system (`%0`, `%1`, `%aff`, `%many`) and borrows exist to make resource bugs and accidental aliasing/duplication impossible at compile time. Think deliberately about the multiplicity of every parameter instead of leaving everything at the default `%many`:

| Multiplicity | When to use it |
| --- | --- |
| `%1` (Linear) | Resources that **must** be consumed, closed, flushed, replied to, or transitioned exactly once (sockets, file/slab handles, one-shot reply channels, transaction tokens, state-machine tokens, builders being finalized). |
| `%aff` (Affine) | Values that may be used at most once and safely dropped on error/early-exit paths (thunks, optional one-shot capabilities, cancellable handles). |
| `%0` (Erased) | Proof witnesses, phantom indices, and type-level tags that carry static guarantees with zero runtime cost. |
| `%many` (Unrestricted) | Pure, freely copyable/reusable data (numbers, immutable config, shared strings/ASTs). |

Guidelines:
- Prefer **returning** the updated/transformed linear value (`State %1 -> Event -> State`) or threading it through a state transition rather than dropping linearity to `%many`.
- Use **borrows** when a function only inspects a resource without taking ownership or consuming it, so callers can inspect and then still consume the `%1` handle.
- If a function takes a handle whose leak or double-close would be a bug, annotate it `%1` so the compiler enforces cleanup on every control-flow path.

---

## 5. Use grouped `let` blocks and `where` blocks to reduce noise

Avoid chains of single-binding `let ... in let ... in let ... in` expressions. Group sequential bindings in a single `let ... in` layout block, and move local helper definitions or named sub-expressions into a `where` block attached to the equation.

```cinch
-- Avoid
render-card :: User -> HtmlNode
render-card u =
  let name = escape-html u.name in
  let role = show-role u.role in
  let badge = mk-badge role in
  let body = mk-body name badge in
  wrap-card body

-- Prefer: single `let` block
render-card :: User -> HtmlNode
render-card u =
  let
    name  = escape-html u.name
    role  = show-role u.role
    badge = mk-badge role
    body  = mk-body name badge
  in wrap-card body

-- Or `where` for named helpers & top-down readability
render-card :: User -> HtmlNode
render-card u = wrap-card $ mk-body name badge
  where
    name  = escape-html u.name
    badge = mk-badge $ show-role u.role
```

Use `where` when reading the main expression first makes the function's intent clearer; use a single `let` block when sequential dataflow steps are the point of the function.

---

## 6. Compiler code (`compiler/`)

Self-hosted compiler modules should follow these same idioms rather than falling back to raw, unabstracted plumbing everywhere:
- Use typeclass instances (`Eq`, `Ord`, `Show`, `Hash`, `Semigroup`, `Monoid`, `Functor`, `Foldable`, `Traversable`) for compiler IRs, spans, names, diagnostics, and environments where tasteful and lawful.
- Use Cinch's effect system and `do` sequencing (`OptionSequencing`, `ResultSequencing`, `Effect.Throw`, `Effect.Reader`, etc.) where relevant instead of manually threading raw error/state tuples through every helper.

---

## 7. Zero-cost abstraction discipline

Higher-level abstractions (`Foldable`, `Functor`/`Monad`, `do` blocks, combinators, typeclass instances, effects) should **not** silently regress generated code quality:
- When introducing a new abstraction or adopting one on a hot path, check the generated Core / LLVM IR (`cinch core emit` / `cinch emit-ir`) or benchmark to confirm that specialization/inlining/lowering produces code comparable to the by-hand mechanism.
- If the abstraction leaves avoidable overhead (unspecialized dictionaries, intermediate allocations, un-inlined closures), improve the compiler's specialization/inlining/codegen rather than abandoning the abstraction silently.
- If the compiler codegen truly cannot eliminate the overhead without a deeper change, **raise it explicitly to the user** so they can decide between improving codegen vs. using a lower-level form.

---

## 8. Additional style guidelines

### Exhaustive pattern matching over catch-all wildcards
When matching on a closed ADT/enum, list every constructor explicitly instead of using `_ -> ...` as a shortcut. That way, adding a new constructor causes the compiler to point to every call site that must handle it.

### Make illegal states unrepresentable
Prefer small domain ADTs, newtypes, and refinement types (`refine`, `Data.NonZero`, `Data.Ascii`) over bare `Bool` flags or raw `Int`/`Nat`/`String` parameters.

### Record update syntax
Use record update syntax when modifying one or two fields of a record instead of manually copying every unchanged field into a fresh constructor call.

### Structured error ADTs
Define a typed error ADT per subsystem (`ParseError`, `CodecError`, `RouteError`, etc.) rather than returning raw `Result String a`.

### Total functions & proofs over sentinel defaults
Avoid silent fallback defaults like `None -> 0`, `Err _ -> 1`, or `None -> ""` in domain logic; propagate `Option`/`Result` or carry a static refinement/proof that the failure case is impossible.

### Pure kernels, thin effectful shells
Keep protocol logic, state machines, parsers, and codecs **pure** (no `{IO, MVar}` effect rows). Push I/O, clocks, randomness, and mutable state to thin outer shells, and keep effect rows minimal (`{MVar}` instead of `{IO, MVar}` when no I/O is performed).

### Use builders and views on hot paths (avoid quadratic concatenation)
Do not accumulate strings or byte buffers with repeated `acc <> chunk` inside a recursive loop. Use `Text.Builder` / `Data.Bytes.Build` / `Data.Bytes.View` for linear-time construction and zero-copy slicing.

### Explicit exports and clean module boundaries
Always declare an explicit `export` list on every non-`Main` module so internal helpers do not leak into the public API and qualified imports stay focused. Keep modules cohesive around one data type or responsibility.
