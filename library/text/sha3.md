# text/sha3

SHA3-224/256/384/512, SHAKE128/256 and cSHAKE128/256 over a register-resident Keccak permutation, with persistent sponges, output readers and checkpoints.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import text/sha3</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/text/sha3/source/">View source</a><a href="/packages/search/?q=%2Btext/sha3">Search module</a><a href="/reference-sources/text/sha3.cinch" download="text/sha3.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/bits](algebra/bits.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/result](data/result.md), [data/string](data/string.md), [prim/wide](prim/wide.md), [text/binary](text/binary.md).

<details class="doc-notes"><summary>Module notes</summary>

SHA3-224/256/384/512 digests, SHAKE128/256 and cSHAKE128/256 extendable output, persistent sponges and checkpoints. Keccak-f[1600] runs as a register-resident twenty-four-round loop over twenty-five private 64-bit lanes with native constant rotates and a constant round-table lookup. A sponge is sequential across rounds, so single-message hashing is scalar rather than SIMD. Updates absorb checked rate-sized blocks directly from the input buffer and copy pending tails into private storage. Retaining a state or reader branches the computation; buffers returned or accepted are never aliased by a state.

</details>

<details class="doc-synopsis"><summary>Synopsis (37 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Sha3State">Sha3State</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Sha3State</strong></code></li><li><a class="syn-name" href="#t-Sha3StateError">Sha3StateError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Sha3StateError</strong></code></li><li><a class="syn-name" href="#t-ShakeReader">ShakeReader</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ShakeReader</strong></code></li><li><a class="syn-name" href="#v-cshake128-state">cshake128-state</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">cshake128-state</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))</code></li><li><a class="syn-name" href="#v-cshake256-state">cshake256-state</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">cshake256-state</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))</code></li><li><a class="syn-name" href="#v-sha3-state-append">sha3-state-append</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-append</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-sha3-state-append-save">sha3-state-append-save</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-append-save</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-sha3-state-block-size">sha3-state-block-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-block-size</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-sha3-state-error-message">sha3-state-error-message</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-error-message</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-sha3-state-load">sha3-state-load</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-load</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a> text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>)))</code></li><li><a class="syn-name" href="#v-sha3-state-reset">sha3-state-reset</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-reset</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>)</code></li><li><a class="syn-name" href="#v-sha3-state-save">sha3-state-save</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-save</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sha3-state-size">sha3-state-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-size</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-sha3-state-sum">sha3-state-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-sum</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sha3-state-update">sha3-state-update</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state-update</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))</code></li><li><a class="syn-name" href="#v-sha3-state224">sha3-state224</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state224</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code></li><li><a class="syn-name" href="#v-sha3-state256">sha3-state256</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state256</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code></li><li><a class="syn-name" href="#v-sha3-state384">sha3-state384</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state384</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code></li><li><a class="syn-name" href="#v-sha3-state512">sha3-state512</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-state512</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code></li><li><a class="syn-name" href="#v-sha3-sum224">sha3-sum224</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-sum224</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-sha3-sum256">sha3-sum256</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-sum256</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-sha3-sum384">sha3-sum384</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-sum384</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-sha3-sum512">sha3-sum512</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sha3-sum512</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-shake-read">shake-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake-read</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a>)))</code></li><li><a class="syn-name" href="#v-shake-reader-read">shake-reader-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake-reader-read</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a>)))</code></li><li><a class="syn-name" href="#v-shake128-state">shake128-state</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake128-state</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code></li><li><a class="syn-name" href="#v-shake128-sum">shake128-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake128-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-shake128-x2-sum">shake128-x2-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake128-x2-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-shake128-x4-batch">shake128-x4-batch</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake128-x4-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-shake128-x4-sum">shake128-x4-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake128-x4-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-shake128-x8-batch">shake128-x8-batch</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake128-x8-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-shake256-state">shake256-state</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake256-state</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code></li><li><a class="syn-name" href="#v-shake256-sum">shake256-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake256-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-shake256-x2-sum">shake256-x2-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake256-x2-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-shake256-x4-batch">shake256-x4-batch</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake256-x4-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li><li><a class="syn-name" href="#v-shake256-x4-sum">shake256-x4-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake256-x4-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-shake256-x8-batch">shake256-x8-batch</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">shake256-x8-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Sha3State">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Sha3State</strong></code><span class="doc-sig-links"><a href="#t-Sha3State" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L41" title="View source at line 41">Source</a></span></div>
<div class="doc-body">

An absorbing sponge: variant code, lanes to restore on reset, copied pending bytes and current lanes.
Codes 1-4 are SHA3-224/256/384/512, 5-6 SHAKE128/256 and 7-8 cSHAKE128/256.
Pending bytes are always fewer than one rate-sized block.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Sponge"><code><strong class="tok-constructor">Sponge</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> -&gt; (text/sha3.<span class="tok-constructor">KeccakLanes</span> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (text/sha3.<span class="tok-constructor">KeccakLanes</span> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))))</code><div class="doc-child-prose">Private fields in the order variant, initial lanes, pending bytes, lanes.</div></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Sha3StateError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Sha3StateError</strong></code><span class="doc-sig-links"><a href="#t-Sha3StateError" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L686" title="View source at line 686">Source</a></span></div>
<div class="doc-body">

A checkpoint's identifier, exact byte length or pending length is invalid.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-InvalidSha3StateIdentifier"><code><strong class="tok-constructor">InvalidSha3StateIdentifier</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a></code></li><li id="k-InvalidSha3StateSize"><code><strong class="tok-constructor">InvalidSha3StateSize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a>))</code></li><li id="k-InvalidSha3StateTail"><code><strong class="tok-constructor">InvalidSha3StateTail</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-ShakeReader">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ShakeReader</strong></code><span class="doc-sig-links"><a href="#t-ShakeReader" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

A squeezing sponge for extendable output: variant code, bytes already read from the current block, lanes.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Squeeze"><code><strong class="tok-constructor">Squeeze</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (text/sha3.<span class="tok-constructor">KeccakLanes</span> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a>)))</code><div class="doc-child-prose">Private fields; the current output block is the rate prefix of the lanes.</div></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-cshake128-state">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">cshake128-state</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))</code><span class="doc-sig-links"><a href="#v-cshake128-state" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L105" title="View source at line 105">Source</a></span></div>
<div class="doc-body">

cSHAKE128 with a function name and customization string. With both empty it is exactly SHAKE128.

</div>
</article>

<article class="doc-entry" id="v-cshake256-state">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">cshake256-state</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))</code><span class="doc-sig-links"><a href="#v-cshake256-state" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L109" title="View source at line 109">Source</a></span></div>
<div class="doc-body">

cSHAKE256 with a function name and customization string. With both empty it is exactly SHAKE256.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-append">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-append</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-sha3-state-append" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L582" title="View source at line 582">Source</a></span></div>
<div class="doc-body">

Append the digest to a copied prefix, preserving the state and caller buffer.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-append-save">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-append-save</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-sha3-state-append-save" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L682" title="View source at line 682">Source</a></span></div>
<div class="doc-body">

Append the complete checkpoint to a copied prefix without mutating either input.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-block-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-block-size</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-sha3-state-block-size" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L525" title="View source at line 525">Source</a></span></div>
<div class="doc-body">

Rate in bytes: the block size absorbed per permutation.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-error-message">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-error-message</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-sha3-state-error-message" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L695" title="View source at line 695">Source</a></span></div>
<div class="doc-body">

Render identifier, size and pending-length errors.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-load">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-load</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3StateError" title="Sha3StateError">Sha3StateError</a> text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>)))</code><span class="doc-sig-links"><a href="#v-sha3-state-load" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L716" title="View source at line 716">Source</a></span></div>
<div class="doc-body">

Restore a checkpoint for the template's variant, copying only live pending bytes.
Identifier checks precede the exact-size check, which precedes the pending-length check.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-reset">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-reset</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>)</code><span class="doc-sig-links"><a href="#v-sha3-state-reset" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L517" title="View source at line 517">Source</a></span></div>
<div class="doc-body">

Return to the variant's initial lanes, keeping any cSHAKE customization; the supplied state is unchanged.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-save">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-save</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sha3-state-save" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L656" title="View source at line 656">Source</a></span></div>
<div class="doc-body">

Return 573 checkpoint bytes: ASCII kec, the variant byte, initial lanes, current lanes,
the pending length byte and the pending bytes zero-padded to the largest rate (168).

</div>
</article>

<article class="doc-entry" id="v-sha3-state-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-size</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-sha3-state-size" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L521" title="View source at line 521">Source</a></span></div>
<div class="doc-body">

Digest size of a fixed variant, or the default output length (32 or 64) of an extendable one.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-sum</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sha3-state-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L578" title="View source at line 578">Source</a></span></div>
<div class="doc-body">

Return the fixed-size digest, or the default-length output of an extendable variant, without changing the state.

</div>
</article>

<article class="doc-entry" id="v-sha3-state-update">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state-update</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a>))</code><span class="doc-sig-links"><a href="#v-sha3-state-update" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L459" title="View source at line 459">Source</a></span></div>
<div class="doc-body">

Absorb a complete chunk without mutating any previous state or retaining the input buffer.
Empty chunks preserve the supplied state.

</div>
</article>

<article class="doc-entry" id="v-sha3-state224">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state224</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code><span class="doc-sig-links"><a href="#v-sha3-state224" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L81" title="View source at line 81">Source</a></span></div>
<div class="doc-body">

Initial SHA3-224 state.

</div>
</article>

<article class="doc-entry" id="v-sha3-state256">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state256</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code><span class="doc-sig-links"><a href="#v-sha3-state256" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

Initial SHA3-256 state.

</div>
</article>

<article class="doc-entry" id="v-sha3-state384">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state384</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code><span class="doc-sig-links"><a href="#v-sha3-state384" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L89" title="View source at line 89">Source</a></span></div>
<div class="doc-body">

Initial SHA3-384 state.

</div>
</article>

<article class="doc-entry" id="v-sha3-state512">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-state512</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code><span class="doc-sig-links"><a href="#v-sha3-state512" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">

Initial SHA3-512 state.

</div>
</article>

<article class="doc-entry" id="v-sha3-sum224">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-sum224</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-sha3-sum224" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L434" title="View source at line 434">Source</a></span></div>
<div class="doc-body">

Compute a fresh 28-byte SHA3-224 digest.

</div>
</article>

<article class="doc-entry" id="v-sha3-sum256">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-sum256</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-sha3-sum256" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L438" title="View source at line 438">Source</a></span></div>
<div class="doc-body">

Compute a fresh 32-byte SHA3-256 digest.

</div>
</article>

<article class="doc-entry" id="v-sha3-sum384">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-sum384</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-sha3-sum384" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L442" title="View source at line 442">Source</a></span></div>
<div class="doc-body">

Compute a fresh 48-byte SHA3-384 digest.

</div>
</article>

<article class="doc-entry" id="v-sha3-sum512">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sha3-sum512</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-sha3-sum512" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L446" title="View source at line 446">Source</a></span></div>
<div class="doc-body">

Compute a fresh 64-byte SHA3-512 digest.

</div>
</article>

<article class="doc-entry" id="v-shake-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake-read</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a>)))</code><span class="doc-sig-links"><a href="#v-shake-read" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L587" title="View source at line 587">Source</a></span></div>
<div class="doc-body">

Finalize a copy of the sponge and read its first output bytes; the reader continues the stream.
Fixed-size variants may be read past their digest size, which yields their underlying sponge output.

</div>
</article>

<article class="doc-entry" id="v-shake-reader-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake-reader-read</strong> :: (text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-ShakeReader" title="ShakeReader">ShakeReader</a>)))</code><span class="doc-sig-links"><a href="#v-shake-reader-read" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L592" title="View source at line 592">Source</a></span></div>
<div class="doc-body">

Read the next output bytes, permuting whenever a rate-sized block is exhausted.

</div>
</article>

<article class="doc-entry" id="v-shake128-state">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake128-state</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code><span class="doc-sig-links"><a href="#v-shake128-state" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L97" title="View source at line 97">Source</a></span></div>
<div class="doc-body">

Initial SHAKE128 state, with 128-bit security and a 168-byte rate.

</div>
</article>

<article class="doc-entry" id="v-shake128-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake128-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-shake128-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L450" title="View source at line 450">Source</a></span></div>
<div class="doc-body">

Read exactly the requested number of SHAKE128 output bytes for a complete input.

</div>
</article>

<article class="doc-entry" id="v-shake128-x2-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake128-x2-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-shake128-x2-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L402" title="View source at line 402">Source</a></span></div>
<div class="doc-body">

Return two independent SHAKE128 outputs, using 2-way SIMD Keccak when inputs share a length.

</div>
</article>

<article class="doc-entry" id="v-shake128-x4-batch">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake128-x4-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-shake128-x4-batch" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L418" title="View source at line 418">Source</a></span></div>
<div class="doc-body">

Return concatenated 4-way SHAKE128 output (`4 * count` bytes) from `4 * in-len` packed input bytes.

</div>
</article>

<article class="doc-entry" id="v-shake128-x4-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake128-x4-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-shake128-x4-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L410" title="View source at line 410">Source</a></span></div>
<div class="doc-body">

Return four independent SHAKE128 outputs, using 4-way SIMD Keccak when inputs share a length.

</div>
</article>

<article class="doc-entry" id="v-shake128-x8-batch">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake128-x8-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-shake128-x8-batch" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L426" title="View source at line 426">Source</a></span></div>
<div class="doc-body">

Return concatenated 8-way SHAKE128 output (`8 * count` bytes) from `8 * in-len` packed input bytes.

</div>
</article>

<article class="doc-entry" id="v-shake256-state">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake256-state</strong> :: text/sha3.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/sha3/#t-Sha3State" title="Sha3State">Sha3State</a></code><span class="doc-sig-links"><a href="#v-shake256-state" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L101" title="View source at line 101">Source</a></span></div>
<div class="doc-body">

Initial SHAKE256 state, with 256-bit security and a 136-byte rate.

</div>
</article>

<article class="doc-entry" id="v-shake256-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake256-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-shake256-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L454" title="View source at line 454">Source</a></span></div>
<div class="doc-body">

Read exactly the requested number of SHAKE256 output bytes for a complete input.

</div>
</article>

<article class="doc-entry" id="v-shake256-x2-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake256-x2-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-shake256-x2-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L406" title="View source at line 406">Source</a></span></div>
<div class="doc-body">

Return two independent SHAKE256 outputs, using 2-way SIMD Keccak when inputs share a length.

</div>
</article>

<article class="doc-entry" id="v-shake256-x4-batch">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake256-x4-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-shake256-x4-batch" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L422" title="View source at line 422">Source</a></span></div>
<div class="doc-body">

Return concatenated 4-way SHAKE256 output (`4 * count` bytes) from `4 * in-len` packed input bytes.

</div>
</article>

<article class="doc-entry" id="v-shake256-x4-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake256-x4-sum</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-shake256-x4-sum" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L414" title="View source at line 414">Source</a></span></div>
<div class="doc-body">

Return four independent SHAKE256 outputs, using 4-way SIMD Keccak when inputs share a length.

</div>
</article>

<article class="doc-entry" id="v-shake256-x8-batch">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">shake256-x8-batch</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a></code><span class="doc-sig-links"><a href="#v-shake256-x8-batch" title="Permalink">#</a><a href="/packages/stdlib/text/sha3/source/#L430" title="View source at line 430">Source</a></span></div>
<div class="doc-body">

Return concatenated 8-way SHAKE256 output (`8 * count` bytes) from `8 * in-len` packed input bytes.

</div>
</article>
