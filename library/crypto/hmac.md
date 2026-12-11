# crypto/hmac

Prepared HMAC-SHA-256/SHA-512 keys, persistent messages and full-tag verification.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import crypto/hmac</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/crypto/hmac/source/">View source</a><a href="/packages/search/?q=%2Bcrypto/hmac">Search module</a><a href="/reference-sources/crypto/hmac.cinch" download="crypto/hmac.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/bits](algebra/bits.md), [crypto/constant-time](crypto/constant-time.md), [data/bytes](data/bytes.md), [data/bytes/build](data/bytes/build.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [text/digest](text/digest.md).

<details class="doc-notes"><summary>Module notes</summary>

RFC 2104 HMAC with SHA-256 and SHA-512. A prepared key owns its pads. Persistent states snapshot written chunks; finalization traverses the entire retained message. Whole-tag verification uses public-length constant-time equality.

</details>

<details class="doc-synopsis" open><summary>Synopsis (13 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-HmacAlgorithm">HmacAlgorithm</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HmacAlgorithm</strong></code></li><li><a class="syn-name" href="#t-HmacKey">HmacKey</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HmacKey</strong></code></li><li><a class="syn-name" href="#t-HmacState">HmacState</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HmacState</strong></code></li><li><a class="syn-name" href="#v-hmac-append">hmac-append</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-append</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-hmac-block-size">hmac-block-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-block-size</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hmac-key">hmac-key</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-key</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a>))</code></li><li><a class="syn-name" href="#v-hmac-reset">hmac-reset</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-reset</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>)</code></li><li><a class="syn-name" href="#v-hmac-size">hmac-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-size</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hmac-state">hmac-state</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-state</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>)</code></li><li><a class="syn-name" href="#v-hmac-sum">hmac-sum</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-sum</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-hmac-tag">hmac-tag</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-tag</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-hmac-update">hmac-update</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-update</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>))</code></li><li><a class="syn-name" href="#v-hmac-verify">hmac-verify</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hmac-verify</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-HmacAlgorithm">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HmacAlgorithm</strong></code><span class="doc-sig-links"><a href="#t-HmacAlgorithm" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

Hash algorithm used for both inner and outer digests.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HmacSha256"><code><strong class="tok-constructor">HmacSha256</strong> :: crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a></code></li><li id="k-HmacSha512"><code><strong class="tok-constructor">HmacSha512</strong> :: crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HmacKey">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HmacKey</strong></code><span class="doc-sig-links"><a href="#t-HmacKey" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L23" title="View source at line 23">Source</a></span></div>
<div class="doc-body">

An owned pair of block-sized inner and outer key pads.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Key"><code><strong class="tok-constructor">Key</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a>)))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HmacState">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HmacState</strong></code><span class="doc-sig-links"><a href="#t-HmacState" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L27" title="View source at line 27">Source</a></span></div>
<div class="doc-body">

A prepared key and privately owned message fragments, newest first.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-State"><code><strong class="tok-constructor">State</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-hmac-append">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-append</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-hmac-append" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">

Append the tag to a copied prefix.

</div>
</article>

<article class="doc-entry" id="v-hmac-block-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-block-size</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hmac-block-size" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

Digest compression block length in bytes.

</div>
</article>

<article class="doc-entry" id="v-hmac-key">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-key</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a>))</code><span class="doc-sig-links"><a href="#v-hmac-key" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L45" title="View source at line 45">Source</a></span></div>
<div class="doc-body">

Normalize an arbitrary key and precompute its two pads. The caller
can mutate the original key after preparation.

</div>
</article>

<article class="doc-entry" id="v-hmac-reset">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-reset</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>)</code><span class="doc-sig-links"><a href="#v-hmac-reset" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L97" title="View source at line 97">Source</a></span></div>
<div class="doc-body">

Start a new empty message while retaining the prepared key.

</div>
</article>

<article class="doc-entry" id="v-hmac-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-size</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacAlgorithm" title="HmacAlgorithm">HmacAlgorithm</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hmac-size" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L31" title="View source at line 31">Source</a></span></div>
<div class="doc-body">

Full authentication tag length in bytes.

</div>
</article>

<article class="doc-entry" id="v-hmac-state">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-state</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>)</code><span class="doc-sig-links"><a href="#v-hmac-state" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L80" title="View source at line 80">Source</a></span></div>
<div class="doc-body">

Begin a persistent message under a prepared key.

</div>
</article>

<article class="doc-entry" id="v-hmac-sum">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-sum</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-hmac-sum" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L89" title="View source at line 89">Source</a></span></div>
<div class="doc-body">

Return the full tag without consuming the state.

</div>
</article>

<article class="doc-entry" id="v-hmac-tag">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-tag</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-hmac-tag" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L66" title="View source at line 66">Source</a></span></div>
<div class="doc-body">

Compute an independent full-width tag with a reusable prepared key.

</div>
</article>

<article class="doc-entry" id="v-hmac-update">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-update</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacState" title="HmacState">HmacState</a>))</code><span class="doc-sig-links"><a href="#v-hmac-update" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L84" title="View source at line 84">Source</a></span></div>
<div class="doc-body">

Append a snapshot of one message chunk without changing earlier states.

</div>
</article>

<article class="doc-entry" id="v-hmac-verify">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hmac-verify</strong> :: (crypto/hmac.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hmac/#t-HmacKey" title="HmacKey">HmacKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-hmac-verify" title="Permalink">#</a><a href="/packages/stdlib/crypto/hmac/source/#L76" title="View source at line 76">Source</a></span></div>
<div class="doc-body">

Verify a full tag. Unequal lengths fail; equal-length comparisons visit every byte.

</div>
</article>
