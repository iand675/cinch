# meta/compiler

Row builders for the writable `compiler/*` sinks, so a rule writes `diag/warning` instead of spelling the eight columns of a diagnostic row.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import meta/compiler</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/meta/compiler/source/">View source</a><a href="/packages/search/?q=%2Bmeta/compiler">Search module</a><a href="/reference-sources/meta/compiler.cinch" download="meta/compiler.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bool](data/bool.md), [data/char](data/char.md), [data/core](data/core.md), [data/list](data/list.md), [data/reflect](data/reflect.md), [data/string](data/string.md), [data/symbol](data/symbol.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

`compiler/Diagnostic` rows. A diagnostic starts with a severity builder
(code, span, message) and gains notes, a code flow, a target symbol and
a suggested edit from the modifiers.

</details>

<details class="doc-synopsis" open><summary>Synopsis (11 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-LintTarget">LintTarget</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">LintTarget</strong></code></li><li><a class="syn-name" href="#t-Scope">Scope</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Scope</strong></code></li><li><a class="syn-name" href="#c-DeclRow">DeclRow</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">DeclRow</strong> <span class="tok-variable">row</span> <span class="tok-variable">payload</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-DeclRow-decl-row">decl-row</a><code class="syn-sig"><strong class="tok-variable">decl-row</strong> :: forall (row: <span class="tok-constructor">Type</span>) (payload: <span class="tok-constructor">Type</span>). (dict: meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> row payload) =&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; (payload -&gt; row)))</code></li><li><a class="syn-name" href="#c-FlowStep">FlowStep</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FlowStep</strong> <span class="tok-variable">step</span></code></li><li class="syn-sub"><a class="syn-name" href="#m-FlowStep-flow-step">flow-step</a><code class="syn-sig"><strong class="tok-variable">flow-step</strong> :: forall (step: <span class="tok-constructor">Type</span>). (dict: meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> step) =&gt; (step -&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-kebab-case">kebab-case</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">kebab-case</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-local">local</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">local</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code></li><li><a class="syn-name" href="#v-package">package</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">package</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code></li><li><a class="syn-name" href="#v-pascal-case">pascal-case</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">pascal-case</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-world">world</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">world</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-LintTarget">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">LintTarget</strong></code><span class="doc-sig-links"><a href="#t-LintTarget" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">

The declarations a `compiler/AllowLint` or `compiler/DenyLint` row
applies to: every declaration, the declarations of one module, or one
declaration.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Everywhere"><code><strong class="tok-constructor">Everywhere</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#t-LintTarget" title="LintTarget">LintTarget</a></code></li><li id="k-InModule"><code><strong class="tok-constructor">InModule</strong> :: (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#t-LintTarget" title="LintTarget">LintTarget</a>)</code></li><li id="k-OnSymbol"><code><strong class="tok-constructor">OnSymbol</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/symbol/" title="Symbol">Symbol</a> -&gt; meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#t-LintTarget" title="LintTarget">LintTarget</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Scope">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Scope</strong></code><span class="doc-sig-links"><a href="#t-Scope" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/#L43" title="View source at line 43">Source</a></span></div>
<div class="doc-body">

The scope a query reads: the rule's own module, its package, or the
whole program.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Local"><code><strong class="tok-constructor">Local</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code></li><li id="k-Package"><code><strong class="tok-constructor">Package</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code></li><li id="k-World"><code><strong class="tok-constructor">World</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code></li></ul></div>
</div>
</article>

# Signatures

<article class="doc-entry" id="c-DeclRow">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">DeclRow</strong> <span class="tok-variable">row</span> <span class="tok-variable">payload</span></code><span class="doc-sig-links"><a href="#c-DeclRow" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/#L64" title="View source at line 64">Source</a></span></div>
<div class="doc-body">

The three declaration sinks share their columns, `{ module, decl,
origin }`, and differ in the kind of declaration each takes: a
`compiler/TypeDecl` row takes a `TypeDeclAst`, a `compiler/InstanceDecl`
row an `InstanceDeclAst`, a `compiler/ValueDecl` row a `ValueDeclAst`.
`decl/here` builds whichever row the `insert` asks for, and only from
that row's kind of declaration.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-DeclRow-decl-row"><div class="doc-method-row"><code><strong class="tok-variable">decl-row</strong> :: forall (row: <span class="tok-constructor">Type</span>) (payload: <span class="tok-constructor">Type</span>). (dict: meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> row payload) =&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-ModulePath" title="ModulePath">ModulePath</a> -&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a> -&gt; (payload -&gt; row)))</code><span class="doc-sig-links"><a href="#m-DeclRow-decl-row" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/#L65">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (3)</summary><ul><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> <span class="tok-constructor">CompilerInstanceDecl</span> <span class="tok-constructor">InstanceDeclAst</span></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> <span class="tok-constructor">CompilerTypeDecl</span> <span class="tok-constructor">TypeDeclAst</span></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> <span class="tok-constructor">CompilerValueDecl</span> <span class="tok-constructor">ValueDeclAst</span></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li></ul></details>
</div>
</article>

<article class="doc-entry" id="c-FlowStep">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">FlowStep</strong> <span class="tok-variable">step</span></code><span class="doc-sig-links"><a href="#c-FlowStep" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/#L80" title="View source at line 80">Source</a></span></div>
<div class="doc-body">

One step of a diagnostic's code flow: a span and what happens there.
`diag/path` takes the steps as written, or the provenance path
`shortest-witness` returns.

<div class="doc-children"><h4>Methods</h4><ul><li id="m-FlowStep-flow-step"><div class="doc-method-row"><code><strong class="tok-variable">flow-step</strong> :: forall (step: <span class="tok-constructor">Type</span>). (dict: meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> step) =&gt; (step -&gt; (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#m-FlowStep-flow-step" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/#L81">Source</a></span></div></li></ul></div>
<details class="doc-instances"><summary>Instances (2)</summary><ul><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li><li><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> <span class="tok-constructor">WitnessStep</span></code> <span class="doc-inst-meta">implicit · <a href="/packages/stdlib/meta/compiler/#instances">meta/compiler</a></span></li></ul></details>
</div>
</article>

# Values

<article class="doc-entry" id="v-kebab-case">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">kebab-case</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-kebab-case" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/" title="View source">Source</a></span></div>
</article>

<article class="doc-entry" id="v-local">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">local</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code><span class="doc-sig-links"><a href="#v-local" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/" title="View source">Source</a></span></div>
</article>

<article class="doc-entry" id="v-package">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">package</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code><span class="doc-sig-links"><a href="#v-package" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/" title="View source">Source</a></span></div>
</article>

<article class="doc-entry" id="v-pascal-case">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">pascal-case</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-pascal-case" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/" title="View source">Source</a></span></div>
</article>

<article class="doc-entry" id="v-world">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">world</strong> :: meta/compiler.<a class="doc-type-link tok-constructor" href="/reference/13-concurrency-and-runtime/" title="Scope">Scope</a></code><span class="doc-sig-links"><a href="#v-world" title="Permalink">#</a><a href="/packages/stdlib/meta/compiler/source/" title="View source">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-DeclRow_InstanceDecl"><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> <span class="tok-constructor">CompilerInstanceDecl</span> <span class="tok-constructor">InstanceDeclAst</span></code> <span class="doc-inst-meta">Implicit · <code>meta/compiler.DeclRow_InstanceDecl</code></span></li>
<li id="i-DeclRow_TypeDecl"><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> <span class="tok-constructor">CompilerTypeDecl</span> <span class="tok-constructor">TypeDeclAst</span></code> <span class="doc-inst-meta">Implicit · <code>meta/compiler.DeclRow_TypeDecl</code></span></li>
<li id="i-DeclRow_ValueDecl"><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-DeclRow" title="DeclRow">DeclRow</a> <span class="tok-constructor">CompilerValueDecl</span> <span class="tok-constructor">ValueDeclAst</span></code> <span class="doc-inst-meta">Implicit · <code>meta/compiler.DeclRow_ValueDecl</code></span></li>
<li id="i-FlowStep_Pair"><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> (data/reflect.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/reflect/#t-Span" title="Span">Span</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code> <span class="doc-inst-meta">Implicit · <code>meta/compiler.FlowStep_Pair</code></span></li>
<li id="i-FlowStep_Witness"><code>meta/compiler.<a class="doc-type-link tok-constructor" href="/packages/stdlib/meta/compiler/#c-FlowStep" title="FlowStep">FlowStep</a> <span class="tok-constructor">WitnessStep</span></code> <span class="doc-inst-meta">Implicit · <code>meta/compiler.FlowStep_Witness</code></span></li>
</ul>
