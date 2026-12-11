# data/reflect

Reflection handles for relational metaprogramming: module paths, source spans and the rule-site capability a `meta table` column or `meta fn` parameter names.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/reflect</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/reflect/source/">View source</a><a href="/packages/search/?q=%2Bdata/reflect">Search module</a><a href="/reference-sources/data/reflect.cinch" download="data/reflect.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/bytes](data/bytes.md), [data/core](data/core.md), [data/int](data/int.md), [data/nat](data/nat.md), [data/string](data/string.md), [data/symbol](data/symbol.md), [prim/machine](prim/machine.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Reflect: the reflection handles of relational metaprogramming
(design/relational-metaprogramming-proposal.md section 3.1, item 2).

A `meta table` column, a built-in table's row field and a `meta fn`
parameter name these types. The compiler builds and reads the values
when a table row crosses into Cinch code, so the constructors stay
private to this module: a handle names something the compiler
reflected, and source code reads it through the views below and
compares it. The one builder, `module-path`, names a module by its
path text, which is how a rule compares a module column to a module
it knows by name (`m.path == module-path "app/main"`).

A rule's closure code runs where the compiler supplies a `RuleSite`
capability: the rule's module and the span of the expression being
computed. `current-module` and `current-span` read it, so a builder
defined in another module (`decl/here`, `hide/symbol`) records where
the calling rule asked for its row.

`Eq` is structural and `Ord` is the order the relational engine sorts
rows by: text handles order by their UTF-8 bytes, a `Span` by line and
then column, and the numbered handles by number.

import data/bool
import data/bytes
import data/core
import data/int
import data/nat
import data/string
import data/symbol
import relation/eq
import relation/ord
import prim/machine (eq-i64, ne-i64, lt-i64, le-i64, gt-i64, ge-i64)

export ModulePath, TypeId, TypeExpr, Scheme, Span, ExpId, AttrArg
export CoreExprId, CoreVarId, CoreBlockId, ExprPattern, ExprTemplate
export MetaDyn, DynUnit, DynBool, DynInt, DynNat, DynString, DynSymbol, DynBytes, DynList, DynRecord
export module-path, module-path-name, type-expr-text, symbol-name, span-line, span-column
export RuleSite, current-module, current-span


A module path such as `app/main`.
data ModulePath
  | ModulePath: String -> ModulePath

A resolved nominal type identity.
data TypeId
  | TypeId: String -> TypeId

A Cinch type as data, as reflection tables give it and `quote-type { T }`
builds it: its canonical text, every type named by its declaration
(`data/string.String`, `Main.Point`) and no source positions, so a quoted
and a reflected type compare equal. A `$(e)` splice in a type position
takes one; no builder turns arbitrary text into one.
data TypeExpr
  | TypeExpr: String -> TypeExpr

A rendered type scheme.
data Scheme
  | Scheme: String -> Scheme

A source position: line, then column.
data Span
  | Span: Nat -> Nat -> Span

A checked expression's identifier.
data ExpId
  | ExpId: Nat -> ExpId

An attribute argument, held as the canonical text of the relational
value it carries.
data AttrArg
  | AttrArg: String -> AttrArg

Core IR expression, variable and block identifiers.
data CoreExprId
  | CoreExprId: Nat -> CoreExprId

data CoreVarId
  | CoreVarId: Nat -> CoreVarId

data CoreBlockId
  | CoreBlockId: Nat -> CoreBlockId

The two sides of a kernel-checked lemma's equation, as `meta/lemmas`
reflects them: the left side as the pattern a rewrite matches and the
right side as the template it rewrites to. Each holds the lemma's
symbol; the compiler reads the side's term from the lemma itself, so a
side can only be one a checked proof states.
data ExprPattern
  | ExprPattern: String -> ExprPattern

data ExprTemplate
  | ExprTemplate: String -> ExprTemplate

The value of a column whose type the relational vocabulary leaves open
(`MetaDyn`: a wrapper's static meta, a rewrite rule's side conditions
and target, a derive request's options). A rule writes one with the
constructor of the value's kind, and reads one by matching on it.
data MetaDyn
  | DynUnit: MetaDyn
  | DynBool: Bool -> MetaDyn
  | DynInt: Int -> MetaDyn
  | DynNat: Nat -> MetaDyn
  | DynString: String -> MetaDyn
  | DynSymbol: Symbol -> MetaDyn
  | DynBytes: Bytes -> MetaDyn
  | DynList: List MetaDyn -> MetaDyn
  | DynRecord: List (String, MetaDyn) -> MetaDyn

Where a rule's code runs: the module that declares the rule, and the
span of the subterm being evaluated (for `insert T (decl/here d)`, the
builder call). The compiler supplies it with `with` around each piece
of a rule body that runs as Cinch code; a helper that needs it states
`(site: RuleSite) =>`.
#[capability]
data RuleSite = { module: ModulePath, span: Span }

current-module: (site: RuleSite) => ModulePath
current-module = site.module

current-span: (site: RuleSite) => Span
current-span = site.span


module-path: String -> ModulePath
module-path s = ModulePath s

module-path-name: ModulePath -> String
module-path-name p = case p of
  ModulePath s -> s

symbol-name: Symbol -> String
symbol-name s = sym-name s

span-line: Span -> Nat
span-line s = case s of
  Span line _ -> line

span-column: Span -> Nat
span-column s = case s of
  Span _ column -> column


Each handle's three-way comparison, as the raw -1/0/1 immediate the
`string-compare` and `nat-cmp` conventions use.
compare-module-path: ModulePath -> ModulePath -> I64
compare-module-path x y = string-compare (module-path-name x) (module-path-name y)

type-id-name: TypeId -> String
type-id-name t = case t of
  TypeId s -> s

compare-type-id: TypeId -> TypeId -> I64
compare-type-id x y = string-compare (type-id-name x) (type-id-name y)

type-expr-text: TypeExpr -> String
type-expr-text t = case t of
  TypeExpr s -> s

compare-type-expr: TypeExpr -> TypeExpr -> I64
compare-type-expr x y = string-compare (type-expr-text x) (type-expr-text y)

scheme-text: Scheme -> String
scheme-text t = case t of
  Scheme s -> s

compare-scheme: Scheme -> Scheme -> I64
compare-scheme x y = string-compare (scheme-text x) (scheme-text y)

attr-arg-text: AttrArg -> String
attr-arg-text a = case a of
  AttrArg s -> s

compare-attr-arg: AttrArg -> AttrArg -> I64
compare-attr-arg x y = string-compare (attr-arg-text x) (attr-arg-text y)

compare-span: Span -> Span -> I64
compare-span x y = case nat-cmp (span-line x) (span-line y) of
  0 -> nat-cmp (span-column x) (span-column y)
  ordered -> ordered

exp-id-number: ExpId -> Nat
exp-id-number i = case i of
  ExpId n -> n

compare-exp-id: ExpId -> ExpId -> I64
compare-exp-id x y = nat-cmp (exp-id-number x) (exp-id-number y)

core-expr-id-number: CoreExprId -> Nat
core-expr-id-number i = case i of
  CoreExprId n -> n

compare-core-expr-id: CoreExprId -> CoreExprId -> I64
compare-core-expr-id x y = nat-cmp (core-expr-id-number x) (core-expr-id-number y)

core-var-id-number: CoreVarId -> Nat
core-var-id-number i = case i of
  CoreVarId n -> n

compare-core-var-id: CoreVarId -> CoreVarId -> I64
compare-core-var-id x y = nat-cmp (core-var-id-number x) (core-var-id-number y)

core-block-id-number: CoreBlockId -> Nat
core-block-id-number i = case i of
  CoreBlockId n -> n

compare-core-block-id: CoreBlockId -> CoreBlockId -> I64
compare-core-block-id x y = nat-cmp (core-block-id-number x) (core-block-id-number y)

expr-pattern-lemma: ExprPattern -> String
expr-pattern-lemma p = case p of
  ExprPattern s -> s

compare-expr-pattern: ExprPattern -> ExprPattern -> I64
compare-expr-pattern x y = string-compare (expr-pattern-lemma x) (expr-pattern-lemma y)

expr-template-lemma: ExprTemplate -> String
expr-template-lemma t = case t of
  ExprTemplate s -> s

compare-expr-template: ExprTemplate -> ExprTemplate -> I64
compare-expr-template x y = string-compare (expr-template-lemma x) (expr-template-lemma y)


instance Eq_ModulePath: Eq ModulePath
  (==) x y = eq-i64 (compare-module-path x y) 0
  (/=) x y = ne-i64 (compare-module-path x y) 0

instance Ord_ModulePath: Ord ModulePath
  (<) x y = lt-i64 (compare-module-path x y) 0
  (<=) x y = le-i64 (compare-module-path x y) 0
  (>) x y = gt-i64 (compare-module-path x y) 0
  (>=) x y = ge-i64 (compare-module-path x y) 0

instance Eq_TypeId: Eq TypeId
  (==) x y = eq-i64 (compare-type-id x y) 0
  (/=) x y = ne-i64 (compare-type-id x y) 0

instance Ord_TypeId: Ord TypeId
  (<) x y = lt-i64 (compare-type-id x y) 0
  (<=) x y = le-i64 (compare-type-id x y) 0
  (>) x y = gt-i64 (compare-type-id x y) 0
  (>=) x y = ge-i64 (compare-type-id x y) 0

instance Eq_TypeExpr: Eq TypeExpr
  (==) x y = eq-i64 (compare-type-expr x y) 0
  (/=) x y = ne-i64 (compare-type-expr x y) 0

instance Ord_TypeExpr: Ord TypeExpr
  (<) x y = lt-i64 (compare-type-expr x y) 0
  (<=) x y = le-i64 (compare-type-expr x y) 0
  (>) x y = gt-i64 (compare-type-expr x y) 0
  (>=) x y = ge-i64 (compare-type-expr x y) 0

instance Eq_Scheme: Eq Scheme
  (==) x y = eq-i64 (compare-scheme x y) 0
  (/=) x y = ne-i64 (compare-scheme x y) 0

instance Ord_Scheme: Ord Scheme
  (<) x y = lt-i64 (compare-scheme x y) 0
  (<=) x y = le-i64 (compare-scheme x y) 0
  (>) x y = gt-i64 (compare-scheme x y) 0
  (>=) x y = ge-i64 (compare-scheme x y) 0

instance Eq_AttrArg: Eq AttrArg
  (==) x y = eq-i64 (compare-attr-arg x y) 0
  (/=) x y = ne-i64 (compare-attr-arg x y) 0

instance Ord_AttrArg: Ord AttrArg
  (<) x y = lt-i64 (compare-attr-arg x y) 0
  (<=) x y = le-i64 (compare-attr-arg x y) 0
  (>) x y = gt-i64 (compare-attr-arg x y) 0
  (>=) x y = ge-i64 (compare-attr-arg x y) 0

instance Eq_Span: Eq Span
  (==) x y = eq-i64 (compare-span x y) 0
  (/=) x y = ne-i64 (compare-span x y) 0

instance Ord_Span: Ord Span
  (<) x y = lt-i64 (compare-span x y) 0
  (<=) x y = le-i64 (compare-span x y) 0
  (>) x y = gt-i64 (compare-span x y) 0
  (>=) x y = ge-i64 (compare-span x y) 0

instance Eq_ExpId: Eq ExpId
  (==) x y = eq-i64 (compare-exp-id x y) 0
  (/=) x y = ne-i64 (compare-exp-id x y) 0

instance Ord_ExpId: Ord ExpId
  (<) x y = lt-i64 (compare-exp-id x y) 0
  (<=) x y = le-i64 (compare-exp-id x y) 0
  (>) x y = gt-i64 (compare-exp-id x y) 0
  (>=) x y = ge-i64 (compare-exp-id x y) 0

instance Eq_CoreExprId: Eq CoreExprId
  (==) x y = eq-i64 (compare-core-expr-id x y) 0
  (/=) x y = ne-i64 (compare-core-expr-id x y) 0

instance Ord_CoreExprId: Ord CoreExprId
  (<) x y = lt-i64 (compare-core-expr-id x y) 0
  (<=) x y = le-i64 (compare-core-expr-id x y) 0
  (>) x y = gt-i64 (compare-core-expr-id x y) 0
  (>=) x y = ge-i64 (compare-core-expr-id x y) 0

instance Eq_CoreVarId: Eq CoreVarId
  (==) x y = eq-i64 (compare-core-var-id x y) 0
  (/=) x y = ne-i64 (compare-core-var-id x y) 0

instance Ord_CoreVarId: Ord CoreVarId
  (<) x y = lt-i64 (compare-core-var-id x y) 0
  (<=) x y = le-i64 (compare-core-var-id x y) 0
  (>) x y = gt-i64 (compare-core-var-id x y) 0
  (>=) x y = ge-i64 (compare-core-var-id x y) 0

instance Eq_CoreBlockId: Eq CoreBlockId
  (==) x y = eq-i64 (compare-core-block-id x y) 0
  (/=) x y = ne-i64 (compare-core-block-id x y) 0

instance Ord_CoreBlockId: Ord CoreBlockId
  (<) x y = lt-i64 (compare-core-block-id x y) 0
  (<=) x y = le-i64 (compare-core-block-id x y) 0
  (>) x y = gt-i64 (compare-core-block-id x y) 0
  (>=) x y = ge-i64 (compare-core-block-id x y) 0

instance Eq_ExprPattern: Eq ExprPattern
  (==) x y = eq-i64 (compare-expr-pattern x y) 0
  (/=) x y = ne-i64 (compare-expr-pattern x y) 0

instance Ord_ExprPattern: Ord ExprPattern
  (<) x y = lt-i64 (compare-expr-pattern x y) 0
  (<=) x y = le-i64 (compare-expr-pattern x y) 0
  (>) x y = gt-i64 (compare-expr-pattern x y) 0
  (>=) x y = ge-i64 (compare-expr-pattern x y) 0

instance Eq_ExprTemplate: Eq ExprTemplate
  (==) x y = eq-i64 (compare-expr-template x y) 0
  (/=) x y = ne-i64 (compare-expr-template x y) 0

instance Ord_ExprTemplate: Ord ExprTemplate
  (<) x y = lt-i64 (compare-expr-template x y) 0
  (<=) x y = le-i64 (compare-expr-template x y) 0
  (>) x y = gt-i64 (compare-expr-template x y) 0
  (>=) x y = ge-i64 (compare-expr-template x y) 0


Structural equality: the same constructor holding equal values.
meta-dyn-eq: MetaDyn -> MetaDyn -> Bool
meta-dyn-eq x y = case (x, y) of
  (DynUnit, DynUnit) -> True
  (DynBool a, DynBool b) -> a == b
  (DynInt a, DynInt b) -> a == b
  (DynNat a, DynNat b) -> a == b
  (DynString a, DynString b) -> a == b
  (DynSymbol a, DynSymbol b) -> a == b
  (DynBytes a, DynBytes b) -> a == b
  (DynList a, DynList b) -> meta-dyn-list-eq a b
  (DynRecord a, DynRecord b) -> meta-dyn-fields-eq a b
  _ -> False

meta-dyn-list-eq: List MetaDyn -> List MetaDyn -> Bool
meta-dyn-list-eq xs ys = case (xs, ys) of
  (Nil, Nil) -> True
  (Cons x xt, Cons y yt) -> if meta-dyn-eq x y then meta-dyn-list-eq xt yt else False
  _ -> False

meta-dyn-fields-eq: List (String, MetaDyn) -> List (String, MetaDyn) -> Bool
meta-dyn-fields-eq xs ys = case (xs, ys) of
  (Nil, Nil) -> True
  (Cons (kx, x) xt, Cons (ky, y) yt) ->
    if kx == ky then (if meta-dyn-eq x y then meta-dyn-fields-eq xt yt else False) else False
  _ -> False

instance Eq_MetaDyn: Eq MetaDyn
  (==) x y = meta-dyn-eq x y
  (/=) x y = if meta-dyn-eq x y then False else True

</details>

<details class="doc-synopsis"><summary>Synopsis (22 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-AttrArg">AttrArg</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">AttrArg</strong></code></li><li><a class="syn-name" href="#t-CoreBlockId">CoreBlockId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreBlockId</strong></code></li><li><a class="syn-name" href="#t-CoreExprId">CoreExprId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreExprId</strong></code></li><li><a class="syn-name" href="#t-CoreVarId">CoreVarId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreVarId</strong></code></li><li><a class="syn-name" href="#t-ExpId">ExpId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExpId</strong></code></li><li><a class="syn-name" href="#t-ExprPattern">ExprPattern</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprPattern</strong></code></li><li><a class="syn-name" href="#t-ExprTemplate">ExprTemplate</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprTemplate</strong></code></li><li><a class="syn-name" href="#t-MetaDyn">MetaDyn</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">MetaDyn</strong></code></li><li><a class="syn-name" href="#t-ModulePath">ModulePath</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ModulePath</strong></code></li><li><a class="syn-name" href="#t-RuleSite">RuleSite</a><code class="syn-sig"><span class="tok-keyword">record</span> <strong class="doc-decl-name tok-constructor">RuleSite</strong></code></li><li><a class="syn-name" href="#t-Scheme">Scheme</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Scheme</strong></code></li><li><a class="syn-name" href="#t-Span">Span</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Span</strong></code></li><li><a class="syn-name" href="#t-TypeExpr">TypeExpr</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeExpr</strong></code></li><li><a class="syn-name" href="#t-TypeId">TypeId</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeId</strong></code></li><li><a class="syn-name" href="#v-current-module">current-module</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">current-module</strong> :: (site: data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-RuleSite" title="RuleSite">RuleSite</a>) =&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code></li><li><a class="syn-name" href="#v-current-span">current-span</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">current-span</strong> :: (site: data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-RuleSite" title="RuleSite">RuleSite</a>) =&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code></li><li><a class="syn-name" href="#v-module-path">module-path</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">module-path</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a>)</code></li><li><a class="syn-name" href="#v-module-path-name">module-path-name</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">module-path-name</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-span-column">span-column</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">span-column</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-span-line">span-line</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">span-line</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-symbol-name">symbol-name</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">symbol-name</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-type-expr-text">type-expr-text</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">type-expr-text</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-AttrArg">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">AttrArg</strong></code><span class="doc-sig-links"><a href="#t-AttrArg" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L71" title="View source at line 71">Source</a></span></div>
<div class="doc-body">

An attribute argument, held as the canonical text of the relational
value it carries.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-AttrArg"><code><strong class="tok-constructor">AttrArg</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-CoreBlockId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreBlockId</strong></code><span class="doc-sig-links"><a href="#t-CoreBlockId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L82" title="View source at line 82">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-CoreBlockId"><code><strong class="tok-constructor">CoreBlockId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-CoreExprId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreExprId</strong></code><span class="doc-sig-links"><a href="#t-CoreExprId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

Core IR expression, variable and block identifiers.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-CoreExprId"><code><strong class="tok-constructor">CoreExprId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-CoreVarId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">CoreVarId</strong></code><span class="doc-sig-links"><a href="#t-CoreVarId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L79" title="View source at line 79">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-CoreVarId"><code><strong class="tok-constructor">CoreVarId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ExpId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExpId</strong></code><span class="doc-sig-links"><a href="#t-ExpId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L66" title="View source at line 66">Source</a></span></div>
<div class="doc-body">

A checked expression's identifier.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ExpId"><code><strong class="tok-constructor">ExpId</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ExprPattern">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprPattern</strong></code><span class="doc-sig-links"><a href="#t-ExprPattern" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L89" title="View source at line 89">Source</a></span></div>
<div class="doc-body">

The two sides of a kernel-checked lemma's equation, as `meta/lemmas`
reflects them: the left side as the pattern a rewrite matches and the
right side as the template it rewrites to. Each holds the lemma's
symbol; the compiler reads the side's term from the lemma itself, so a
side can only be one a checked proof states.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ExprPattern"><code><strong class="tok-constructor">ExprPattern</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ExprTemplate">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ExprTemplate</strong></code><span class="doc-sig-links"><a href="#t-ExprTemplate" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ExprTemplate"><code><strong class="tok-constructor">ExprTemplate</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-MetaDyn">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">MetaDyn</strong></code><span class="doc-sig-links"><a href="#t-MetaDyn" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L99" title="View source at line 99">Source</a></span></div>
<div class="doc-body">

The value of a column whose type the relational vocabulary leaves open
(`MetaDyn`: a wrapper's static meta, a rewrite rule's side conditions
and target, a derive request's options). A rule writes one with the
constructor of the value's kind, and reads one by matching on it.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-DynUnit"><code><strong class="tok-constructor">DynUnit</strong> :: data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a></code></li><li id="k-DynBool"><code><strong class="tok-constructor">DynBool</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynInt"><code><strong class="tok-constructor">DynInt</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynNat"><code><strong class="tok-constructor">DynNat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynString"><code><strong class="tok-constructor">DynString</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynSymbol"><code><strong class="tok-constructor">DynSymbol</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynBytes"><code><strong class="tok-constructor">DynBytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynList"><code><strong class="tok-constructor">DynList</strong> :: (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li><li id="k-DynRecord"><code><strong class="tok-constructor">DynRecord</strong> :: (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>, data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>) -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (1)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-ModulePath">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ModulePath</strong></code><span class="doc-sig-links"><a href="#t-ModulePath" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L42" title="View source at line 42">Source</a></span></div>
<div class="doc-body">

A module path such as `app/main`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ModulePath"><code><strong class="tok-constructor">ModulePath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-RuleSite">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">record</span> <strong class="doc-decl-name tok-constructor">RuleSite</strong></code><span class="doc-sig-links"><a href="#t-RuleSite" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L116" title="View source at line 116">Source</a></span></div>
<div class="doc-body">

Where a rule's code runs: the module that declares the rule, and the
span of the subterm being evaluated (for `insert T (decl/here d)`, the
builder call). The compiler supplies it with `with` around each piece
of a rule body that runs as Cinch code; a helper that needs it states
`(site: RuleSite) =>`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-RuleSite"><code><strong class="tok-constructor">RuleSite</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-RuleSite" title="RuleSite">RuleSite</a>))</code></li></ul></div>
<div class="doc-children"><h4>Fields</h4><ul><li><code>module</code></li><li><code>span</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Scheme">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Scheme</strong></code><span class="doc-sig-links"><a href="#t-Scheme" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

A rendered type scheme.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Scheme"><code><strong class="tok-constructor">Scheme</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-Span">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Span</strong></code><span class="doc-sig-links"><a href="#t-Span" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

A source position: line, then column.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Span"><code><strong class="tok-constructor">Span</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>))</code></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-TypeExpr">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeExpr</strong></code><span class="doc-sig-links"><a href="#t-TypeExpr" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

A Cinch type as data, as reflection tables give it and `quote-type { T }`
builds it: its canonical text, every type named by its declaration
(`data/string.String`, `Main.Point`) and no source positions, so a quoted
and a reflected type compare equal. A `$(e)` splice in a type position
takes one; no builder turns arbitrary text into one.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TypeExpr"><code><strong class="tok-constructor">TypeExpr</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="t-TypeId">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TypeId</strong></code><span class="doc-sig-links"><a href="#t-TypeId" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

A resolved nominal type identity.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TypeId"><code><strong class="tok-constructor">TypeId</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a>)</code></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li><li><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/data/reflect/#instances">data/reflect</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-current-module">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">current-module</strong> :: (site: data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-RuleSite" title="RuleSite">RuleSite</a>) =&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code><span class="doc-sig-links"><a href="#v-current-module" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L118" title="View source at line 118">Source</a></span></div>
</article>

<article class="doc-entry" id="v-current-span">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">current-span</strong> :: (site: data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-RuleSite" title="RuleSite">RuleSite</a>) =&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code><span class="doc-sig-links"><a href="#v-current-span" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L121" title="View source at line 121">Source</a></span></div>
</article>

<article class="doc-entry" id="v-module-path">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">module-path</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a>)</code><span class="doc-sig-links"><a href="#v-module-path" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L125" title="View source at line 125">Source</a></span></div>
</article>

<article class="doc-entry" id="v-module-path-name">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">module-path-name</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-module-path-name" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L128" title="View source at line 128">Source</a></span></div>
</article>

<article class="doc-entry" id="v-span-column">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">span-column</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-span-column" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L139" title="View source at line 139">Source</a></span></div>
</article>

<article class="doc-entry" id="v-span-line">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">span-line</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-span-line" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L135" title="View source at line 135">Source</a></span></div>
</article>

<article class="doc-entry" id="v-symbol-name">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">symbol-name</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-symbol-name" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L132" title="View source at line 132">Source</a></span></div>
</article>

<article class="doc-entry" id="v-type-expr-text">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">type-expr-text</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-type-expr-text" title="Permalink">#</a><a href="/packages/stdlib/data/reflect/source/#L156" title="View source at line 156">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Eq_AttrArg"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_AttrArg</code></span></li>
<li id="i-Eq_CoreBlockId"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_CoreBlockId</code></span></li>
<li id="i-Eq_CoreExprId"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_CoreExprId</code></span></li>
<li id="i-Eq_CoreVarId"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_CoreVarId</code></span></li>
<li id="i-Eq_ExpId"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_ExpId</code></span></li>
<li id="i-Eq_ExprPattern"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_ExprPattern</code></span></li>
<li id="i-Eq_ExprTemplate"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_ExprTemplate</code></span></li>
<li id="i-Eq_MetaDyn"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-MetaDyn" title="MetaDyn">MetaDyn</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_MetaDyn</code></span></li>
<li id="i-Eq_ModulePath"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_ModulePath</code></span></li>
<li id="i-Eq_Scheme"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_Scheme</code></span></li>
<li id="i-Eq_Span"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_Span</code></span></li>
<li id="i-Eq_TypeExpr"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_TypeExpr</code></span></li>
<li id="i-Eq_TypeId"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Eq_TypeId</code></span></li>
<li id="i-Ord_AttrArg"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-AttrArg" title="AttrArg">AttrArg</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_AttrArg</code></span></li>
<li id="i-Ord_CoreBlockId"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreBlockId" title="CoreBlockId">CoreBlockId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_CoreBlockId</code></span></li>
<li id="i-Ord_CoreExprId"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreExprId" title="CoreExprId">CoreExprId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_CoreExprId</code></span></li>
<li id="i-Ord_CoreVarId"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-CoreVarId" title="CoreVarId">CoreVarId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_CoreVarId</code></span></li>
<li id="i-Ord_ExpId"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExpId" title="ExpId">ExpId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_ExpId</code></span></li>
<li id="i-Ord_ExprPattern"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprPattern" title="ExprPattern">ExprPattern</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_ExprPattern</code></span></li>
<li id="i-Ord_ExprTemplate"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ExprTemplate" title="ExprTemplate">ExprTemplate</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_ExprTemplate</code></span></li>
<li id="i-Ord_ModulePath"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_ModulePath</code></span></li>
<li id="i-Ord_Scheme"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Scheme" title="Scheme">Scheme</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_Scheme</code></span></li>
<li id="i-Ord_Span"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_Span</code></span></li>
<li id="i-Ord_TypeExpr"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeExpr" title="TypeExpr">TypeExpr</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_TypeExpr</code></span></li>
<li id="i-Ord_TypeId"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-TypeId" title="TypeId">TypeId</a></code> <span class="doc-inst-meta">Implicit · <code>data/reflect.Ord_TypeId</code></span></li>
</ul>
