# effect/reader

Zero-overhead lexical reader capabilities (Read and TaggedRead), with ask, asks, local, and type-changing with-reader scoping that preserve purity.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/reader</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/reader/source/">View source</a><a href="/packages/search/?q=%2Beffect/reader">Search module</a><a href="/reference-sources/effect/reader.cinch" download="effect/reader.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

<details class="doc-notes"><summary>Module notes</summary>

Effect.Reader: zero-overhead lexical reader capabilities.

A `Read a` capability is a first-class lexical capability supplied via
`with (r = Read val) in ...`, `run-reader val (\() -> ...)`, or
explicitly with `f @{r = Read val}`. Because it is a lexical value
(not an algebraic effect), functions taking `using (r :: Read a) =>`
remain pure (`->{}`), keep full LLVM pure-function attributes, and
compose directly with `parMap`, `STM`, and `Prop` proofs.

Multiple readers of distinct types coexist naturally; multiple readers
of the same payload type can be distinguished with `TaggedRead tag a`.
export Read, TaggedRead
export ask, asks, local, with-reader, run-reader
export ask-tagged, asks-tagged, local-tagged, with-tagged-reader, run-tagged-reader

| A lexical read-only environment capability carrying a value of type `a`.
#[capability]
data Read a
  | Read: a -> Read a

| A tag-indexed lexical reader capability for carrying multiple environments
of the same payload type `a` simultaneously.
#[capability]
data TaggedRead tag a
  | TaggedRead: a -> TaggedRead tag a

| Read the current lexical environment value.
ask: forall a. (r: Read a) => a
ask = case r of
  Read x -> x

| Project a value from the current lexical environment.
asks: forall a b. (r: Read a) => (a -> b) -> b
asks f = case r of
  Read x -> f x

| Run an action with a lexically transformed environment of the same type.
local: forall a b (e: Row). (r: Read a) => (a -> a) -> ((inner: Read a) => [..e] b) -> [..e] b
local f action = case r of
  Read x -> with (env = Read (f x)) in action

| Run an action with a lexically transformed environment of a new type.
with-reader: forall a b c (e: Row). (r: Read a) => (a -> b) -> ((inner: Read b) => [..e] c) -> [..e] c
with-reader f action = case r of
  Read x -> with (env = Read (f x)) in action

| Supply an initial reader environment and run an action.
run-reader: forall a b (e: Row). a -> ((inner: Read a) => [..e] b) -> [..e] b
run-reader val action = with (env = Read val) in action

| Read the current lexical environment value for a specific tag.
ask-tagged: forall tag a. (r: TaggedRead tag a) => a
ask-tagged = case r of
  TaggedRead x -> x

| Project a value from a tagged lexical environment.
asks-tagged: forall tag a b. (r: TaggedRead tag a) => (a -> b) -> b
asks-tagged f = case r of
  TaggedRead x -> f x

| Run an action with a lexically transformed tagged environment.
local-tagged: forall tag a b (e: Row). (r: TaggedRead tag a) => (a -> a) -> ((inner: TaggedRead tag a) => [..e] b) -> [..e] b
local-tagged f action = case r of
  TaggedRead x -> with (env = TaggedRead (f x)) in action

| Run an action with a lexically transformed tagged environment of a new type.
with-tagged-reader: forall tag1 tag2 a b c (e: Row). (r: TaggedRead tag1 a) => (a -> b) -> ((inner: TaggedRead tag2 b) => [..e] c) -> [..e] c
with-tagged-reader f action = case r of
  TaggedRead x -> with (env = TaggedRead (f x)) in action

| Supply an initial tagged reader environment and run an action.
run-tagged-reader: forall tag a b (e: Row). a -> ((inner: TaggedRead tag a) => [..e] b) -> [..e] b
run-tagged-reader val action = with (env = TaggedRead val) in action

</details>

<details class="doc-synopsis" open><summary>Synopsis (12 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Read">Read</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Read</strong> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#t-TaggedRead">TaggedRead</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TaggedRead</strong> <span class="tok-variable">tag</span> <span class="tok-variable">a</span></code></li><li><a class="syn-name" href="#v-ask">ask</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ask</strong> :: forall (a: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; a</code></li><li><a class="syn-name" href="#v-ask-tagged">ask-tagged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ask-tagged</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; a</code></li><li><a class="syn-name" href="#v-asks">asks</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">asks</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ((a -&gt; b) -&gt; b)</code></li><li><a class="syn-name" href="#v-asks-tagged">asks-tagged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">asks-tagged</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ((a -&gt; b) -&gt; b)</code></li><li><a class="syn-name" href="#v-local">local</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">local</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ((a -&gt; a) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ([..e] b)) -&gt; [..e] b))</code></li><li><a class="syn-name" href="#v-local-tagged">local-tagged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">local-tagged</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ((a -&gt; a) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ([..e] b)) -&gt; [..e] b))</code></li><li><a class="syn-name" href="#v-run-reader">run-reader</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">run-reader</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (a -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ([..e] b)) -&gt; [..e] b))</code></li><li><a class="syn-name" href="#v-run-tagged-reader">run-tagged-reader</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">run-tagged-reader</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (a -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ([..e] b)) -&gt; [..e] b))</code></li><li><a class="syn-name" href="#v-with-reader">with-reader</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-reader</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ((a -&gt; b) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> b) =&gt; ([..e] c)) -&gt; [..e] c))</code></li><li><a class="syn-name" href="#v-with-tagged-reader">with-tagged-reader</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">with-tagged-reader</strong> :: forall (tag1: <span class="tok-constructor">Type</span>) (tag2: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag1 a) =&gt; ((a -&gt; b) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag2 b) =&gt; ([..e] c)) -&gt; [..e] c))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Read">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Read</strong> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-Read" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

A lexical read-only environment capability carrying a value of type `a`.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Read"><code><strong class="tok-constructor">Read</strong> :: forall a. (a -&gt; effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-TaggedRead">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">TaggedRead</strong> <span class="tok-variable">tag</span> <span class="tok-variable">a</span></code><span class="doc-sig-links"><a href="#t-TaggedRead" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">

A tag-indexed lexical reader capability for carrying multiple environments
of the same payload type `a` simultaneously.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-TaggedRead"><code><strong class="tok-constructor">TaggedRead</strong> :: forall tag a. (a -&gt; effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-ask">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ask</strong> :: forall (a: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; a</code><span class="doc-sig-links"><a href="#v-ask" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L28" title="View source at line 28">Source</a></span></div>
<div class="doc-body">

Read the current lexical environment value.

</div>
</article>

<article class="doc-entry" id="v-ask-tagged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ask-tagged</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; a</code><span class="doc-sig-links"><a href="#v-ask-tagged" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L52" title="View source at line 52">Source</a></span></div>
<div class="doc-body">

Read the current lexical environment value for a specific tag.

</div>
</article>

<article class="doc-entry" id="v-asks">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">asks</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ((a -&gt; b) -&gt; b)</code><span class="doc-sig-links"><a href="#v-asks" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L33" title="View source at line 33">Source</a></span></div>
<div class="doc-body">

Project a value from the current lexical environment.

</div>
</article>

<article class="doc-entry" id="v-asks-tagged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">asks-tagged</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ((a -&gt; b) -&gt; b)</code><span class="doc-sig-links"><a href="#v-asks-tagged" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L57" title="View source at line 57">Source</a></span></div>
<div class="doc-body">

Project a value from a tagged lexical environment.

</div>
</article>

<article class="doc-entry" id="v-local">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">local</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ((a -&gt; a) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ([..e] b)) -&gt; [..e] b))</code><span class="doc-sig-links"><a href="#v-local" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L38" title="View source at line 38">Source</a></span></div>
<div class="doc-body">

Run an action with a lexically transformed environment of the same type.

</div>
</article>

<article class="doc-entry" id="v-local-tagged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">local-tagged</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ((a -&gt; a) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ([..e] b)) -&gt; [..e] b))</code><span class="doc-sig-links"><a href="#v-local-tagged" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

Run an action with a lexically transformed tagged environment.

</div>
</article>

<article class="doc-entry" id="v-run-reader">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">run-reader</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (a -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ([..e] b)) -&gt; [..e] b))</code><span class="doc-sig-links"><a href="#v-run-reader" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L48" title="View source at line 48">Source</a></span></div>
<div class="doc-body">

Supply an initial reader environment and run an action.

</div>
</article>

<article class="doc-entry" id="v-run-tagged-reader">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">run-tagged-reader</strong> :: forall (tag: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (a -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag a) =&gt; ([..e] b)) -&gt; [..e] b))</code><span class="doc-sig-links"><a href="#v-run-tagged-reader" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L72" title="View source at line 72">Source</a></span></div>
<div class="doc-body">

Supply an initial tagged reader environment and run an action.

</div>
</article>

<article class="doc-entry" id="v-with-reader">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-reader</strong> :: forall (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> a) =&gt; ((a -&gt; b) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-Read" title="Read">Read</a> b) =&gt; ([..e] c)) -&gt; [..e] c))</code><span class="doc-sig-links"><a href="#v-with-reader" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L43" title="View source at line 43">Source</a></span></div>
<div class="doc-body">

Run an action with a lexically transformed environment of a new type.

</div>
</article>

<article class="doc-entry" id="v-with-tagged-reader">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">with-tagged-reader</strong> :: forall (tag1: <span class="tok-constructor">Type</span>) (tag2: <span class="tok-constructor">Type</span>) (a: <span class="tok-constructor">Type</span>) (b: <span class="tok-constructor">Type</span>) (c: <span class="tok-constructor">Type</span>) (e: <span class="tok-constructor">Row</span>). (r: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag1 a) =&gt; ((a -&gt; b) -&gt; (((inner: effect/reader.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/reader/#t-TaggedRead" title="TaggedRead">TaggedRead</a> tag2 b) =&gt; ([..e] c)) -&gt; [..e] c))</code><span class="doc-sig-links"><a href="#v-with-tagged-reader" title="Permalink">#</a><a href="/packages/stdlib/effect/reader/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

Run an action with a lexically transformed tagged environment of a new type.

</div>
</article>
