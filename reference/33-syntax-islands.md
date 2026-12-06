# Syntax islands

<span class="support-tag support-tag--current">Current</span> Syntax islands let a Cinch module declare a domain-specific embedded grammar (`syntax <name> where ...`) and let callers invoke it inline as `<alias>!{ ... }`. Expansion runs deterministically before parsing, lowers each island into ordinary Cinch source checked by the full type, effect, ownership, and refinement pipeline, and preserves 1:1 source line numbers for diagnostics.

Both the Rust seed compiler (`seed/src/syntax_island.rs`) and the Stage 3 self-hosted compiler (`compiler/Cinch.SyntaxIsland.cinch`) implement the exact same declarative grammar, module resolution, validation, and expansion engine.

---

# Surface forms

| Form | Meaning |
| --- | --- |
| `syntax <name> where` | Declares a named syntax island inside the current Cinch module. Usable immediately within the same module as `<name>!{...}` and importable by other modules. |
| `import syntax Module.Name as alias` | Imports the syntax named `alias` from `Module.Name` (or `Module.Name`'s sole `syntax` declaration if it defines only one). |
| `import syntax Module.Name (a, b as c)` | Selectively imports named syntax declarations from `Module.Name` with optional local aliases. |
| `import syntax "path/to/foo.syntax.json" as alias` | Backward-compatible path import for standalone v1 JSON syntax descriptors (used by `experiments/malleable-syntax`). |
| `alias!{ ... }` | Invokes the syntax island bound to `alias` in the current module. |

---

# Declaring a syntax island (`syntax <name> where`)

A `syntax` declaration is an indented top-level block inside any Cinch module:

```cinch
module TagDsl where
  import Algebra.Semigroup
  import Data.String
  export mk-tag, mk-pair, self-tagged

  mk-tag :: String -> String -> String
  mk-tag name body = "<" <> name <> ">" <> body <> "</" <> name <> ">"

  mk-pair :: String -> Int -> String
  mk-pair k v = k <> "=" <> int-to-string v

  syntax tag where
    entry root

    helpers
      mk = TagDsl.mk-tag

    rule root = "<" name:(quote (/[a-z][a-z0-9-]*/ raw label "tag")) ">" body:host "</" close:(quote (/[a-z][a-z0-9-]*/ label "closing tag")) ">" "}"
      where equal name close
      => "(${@mk} ${name} (${body}))"

  syntax kv where
    entry root

    helpers
      pair = TagDsl.mk-pair

    rule root = k:(quote (/[a-z][a-z0-9_-]*/ label "key")) "=" v:host "}"
      => "(${@pair} ${k} (${v}))"

  -- Same-module syntax declarations are active immediately:
  self-tagged :: String -> String
  self-tagged msg = tag!{<b>{msg}</b>}
```

## Sections inside `syntax <name> where`

1. **`entry <rule>`** (required): Names the start rule of the grammar (conventionally `root`).
2. **`helpers`** (optional): Indented block of `<key> = <Qualified.fn>` bindings. Templates reference helpers with `${@key}` so expanded Cinch code always targets the intended module/constructor functions cleanly.
3. **`rule <name> = <pattern>`** (one or more): Declares each grammar rule. Long choice/sequence patterns can span multiple indented continuation lines, followed by optional `where ...` constraints and an optional `=> "<template>"` expansion.

## Pattern grammar

| Pattern | Meaning |
| --- | --- |
| `"lit"` | Matches the exact literal token `lit` (skipping leading whitespace unless inside a `raw` regex). |
| `/regex/ [raw] [label "..."]` | Matches a regular expression at the current position. `raw` suppresses automatic leading-whitespace skipping (important for text runs and tag names). `label "..."` customizes parse error messages. |
| `<rule>` | Invokes another named rule in the same `syntax` block. |
| `<cap>:<atom>` | Binds the result of matching `<atom>` to capture name `<cap>` for use in `where` constraints and `=>` templates. |
| `host` | Matches a brace-delimited host Cinch expression `{ expr }` (respecting nested braces, strings, and comments) and captures the inner Cinch source. |
| `p1 p2 ...` | Matches a sequence of items in order. |
| `p1 \| p2` | Ordered choice (PEG-style: tries `p1`, then `p2` if `p1` fails). |
| `(p)` | Parenthesized grouping for choices or sequences. |
| `(many <atom> [min N] [sep "..."] [join "..."] [as list])` | Matches zero or more (or at least `N` with `min N`) occurrences of `<atom>`, optionally separated by literal `sep`, joining their rendered outputs with `join` (or emitting a Cinch list with `as list`). |
| `(quote <atom> [strip] [decode html])` | Matches `<atom>` and wraps the matched text as a Cinch string literal. `strip` removes surrounding quotes (`"..."` / `'...'`); `decode html` decodes HTML entities (`&amp;`, `&lt;`, `&#x...;`, etc.). |

## Static `where` constraints

A rule may attach one or more `where` clauses before `=>` to enforce compile-time structural invariants during expansion:

| Constraint | Meaning |
| --- | --- |
| `where equal <a> <b> ["msg"]` | Requires captures `a` and `b` to match (for example, opening and closing HTML tag names `<p>...</p>`). Fails compilation at the island site if they differ. |
| `where distinct <cap> ["msg"]` | Requires all captured items in a repeated capture `<cap>` to be distinct (for example, duplicate attribute or state names). |
| `where members <cap> <set> ["msg"]` | Requires every captured value in `<cap>` to belong to the captured set `<set>` (for example, checking that every transition target names a declared state). |

## Expansion templates (`=> "..."`)

When a rule has `=> "<template>"`, the template is rendered with:
- `${cap}` — substitutes the expanded text of capture `cap`.
- `${@key}` — substitutes the target function path declared under `helpers` for `key`.

If a rule omits `=>`, it yields the concatenated/matched output of its pattern directly.

---

# Importing and invoking syntax islands

## Module-based imports

Other modules import syntax islands using `import syntax`:

```cinch
module Main where
  import TagDsl as TagDsl
  import syntax TagDsl as tag          -- binds `tag` from `TagDsl`
  import syntax TagDsl (kv as pair)    -- selectively binds `kv` as `pair`

  main :: Int
  main =
    let
      a = TagDsl.self-tagged "ok"
      b = tag!{<p>{"hi"}</p>}
      c = pair!{count={42}}
    in if a == "<b>ok</b>" && b == "<p>hi</p>" && c == "count=42" then 0 else 1
```

Resolution rules for `import syntax Module.Name ...`:
1. **`import syntax Module.Name as alias`**:
   - Looks up a `syntax <alias> where` declaration in `Module.Name`.
   - If no declaration is named `<alias>` and `Module.Name` defines **exactly one** `syntax` declaration, binds that sole declaration to `<alias>`.
   - Otherwise reports a compile-time error listing the missing syntax name.
2. **`import syntax Module.Name (n1, n2 as a2)`**:
   - Looks up each listed name `n` in `Module.Name` and binds it to `n` (or `a2` if `as a2` is given).
   - Importing a name not declared in `Module.Name` fails compilation.
3. **Module lookup order**:
   - First checks modules already present in the active multi-module compilation bundle.
   - Otherwise resolves `Module.Name` on disk relative to the importing file and project root, walking `.cinchpkg` `modules` and `dependencies` roots as well as `<Module.Name>.cinch`, `<Module/Path>.cinch`, and `src/<Module/Path>.cinch`.

## Built-in web package example (`Web.Html` and `Web.Live.Template`)

`packages/web` authors its HTML5 and LiveView template grammars directly inside `Web.Html` (`syntax html where`) and `Web.Live.Template` (`syntax live where`), so applications write:

```cinch
module Main where
  import Web.Html as Html
  import Web.Live.Template as Live
  import syntax Web.Html as html
  import syntax Web.Live.Template as live

  view-page :: String -> Html.HtmlNode
  view-page title = html!{
    <main class="shell">
      <h1>#{title}</h1>
      <hr>
    </main>
  }
```

## Backward-compatible JSON descriptor imports

For standalone experiments (such as `experiments/malleable-syntax`), path-based v1 JSON imports remain supported:

```cinch
import syntax "../syntax/html.syntax.json" as html
```

Both Cinch-authored `syntax <name> where` blocks and `.syntax.json` descriptors compile into the exact same v1 grammar AST and validator.

---

# Isolation, hygiene, and diagnostics

- **Per-module scope:** Syntax aliases are scoped strictly to the module that declares or imports them. Importing `html` in module `A` never makes `html!{...}` active in module `B`.
- **1:1 line-number preservation:** `syntax <name> where` blocks and `import syntax` lines are blanked with line-preserving comments, and multiline `<alias>!{...}` expansions pad newlines to match the original island span. Any downstream parse, type, effect, ownership, or refinement diagnostic reports the exact original source line.
- **Compile-time validation:** Invalid syntax blocks, missing imported syntax names, parse failures inside `<alias>!{...}`, and violated `where` constraints (such as `tag!{<b>{"oops"}</i>}`) are rejected at compile time with file/line/column diagnostics.
