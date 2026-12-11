# crypto/kdf

HKDF and PBKDF2 key derivation with checked lengths, binary inputs and HMAC-SHA-256.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import crypto/kdf</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/crypto/kdf/source/">View source</a><a href="/packages/search/?q=%2Bcrypto/kdf">Search module</a><a href="/reference-sources/crypto/kdf.cinch" download="crypto/kdf.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/bits](algebra/bits.md), [data/bytes](data/bytes.md), [data/bytes/build](data/bytes/build.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/result](data/result.md), [text/digest](text/digest.md).

<details class="doc-notes"><summary>Module notes</summary>

HKDF (RFC 5869) and PBKDF2 (RFC 8018) over a fixed-width keyed PRF. The supplied default is HMAC-SHA-256. Passwords, keys, salt and info are arbitrary bytes. Intermediate and returned buffers use ordinary Bytes storage.

</details>

<details class="doc-synopsis" open><summary>Synopsis (8 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-KdfError">KdfError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">KdfError</strong></code></li><li><a class="syn-name" href="#t-KdfPrf">KdfPrf</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">KdfPrf</strong></code></li><li><a class="syn-name" href="#v-hkdf-expand">hkdf-expand</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hkdf-expand</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))))</code></li><li><a class="syn-name" href="#v-hkdf-extract">hkdf-extract</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hkdf-extract</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-hkdf-key">hkdf-key</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hkdf-key</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))))</code></li><li><a class="syn-name" href="#v-kdf-hmac-sha256">kdf-hmac-sha256</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">kdf-hmac-sha256</strong> :: crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a></code></li><li><a class="syn-name" href="#v-kdf-prf">kdf-prf</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">kdf-prf</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a>)))</code></li><li><a class="syn-name" href="#v-pbkdf2-key">pbkdf2-key</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">pbkdf2-key</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-KdfError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">KdfError</strong></code><span class="doc-sig-links"><a href="#t-KdfError" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L31" title="View source at line 31">Source</a></span></div>
<div class="doc-body">

Parameter and callback failures. No partially derived key is returned.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-KdfInvalidLength"><code><strong class="tok-constructor">KdfInvalidLength</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a>)</code></li><li id="k-KdfInvalidIterations"><code><strong class="tok-constructor">KdfInvalidIterations</strong> :: crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a></code></li><li id="k-KdfShortKey"><code><strong class="tok-constructor">KdfShortKey</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a>))</code></li><li id="k-KdfDigestSize"><code><strong class="tok-constructor">KdfDigestSize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a>))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-KdfPrf">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">KdfPrf</strong></code><span class="doc-sig-links"><a href="#t-KdfPrf" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L18" title="View source at line 18">Source</a></span></div>
<div class="doc-body">

A deterministic keyed function with a nonzero, fixed output width.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Prf"><code><strong class="tok-constructor">Prf</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a>))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-hkdf-expand">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hkdf-expand</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))))</code><span class="doc-sig-links"><a href="#v-hkdf-expand" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L53" title="View source at line 53">Source</a></span></div>
<div class="doc-body">

Expand an extracted key using arbitrary context bytes. Output is limited
to 255 digest blocks; a zero-byte request returns a fresh empty buffer.

</div>
</article>

<article class="doc-entry" id="v-hkdf-extract">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hkdf-extract</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-hkdf-extract" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

Extract a pseudorandom key from secret input material. An empty salt
selects the RFC default of one digest-width block of zero bytes.

</div>
</article>

<article class="doc-entry" id="v-hkdf-key">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hkdf-key</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))))</code><span class="doc-sig-links"><a href="#v-hkdf-key" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L71" title="View source at line 71">Source</a></span></div>
<div class="doc-body">

Extract then expand. Reject excessive output before invoking the PRF.

</div>
</article>

<article class="doc-entry" id="v-kdf-hmac-sha256">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">kdf-hmac-sha256</strong> :: crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a></code><span class="doc-sig-links"><a href="#v-kdf-hmac-sha256" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L27" title="View source at line 27">Source</a></span></div>
<div class="doc-body">

The runtime's RFC 2104 HMAC with SHA-256.

</div>
</article>

<article class="doc-entry" id="v-kdf-prf">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">kdf-prf</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; ((<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a>)))</code><span class="doc-sig-links"><a href="#v-kdf-prf" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L23" title="View source at line 23">Source</a></span></div>
<div class="doc-body">

The callback takes key then message and must return a fresh digest while
preserving its inputs. A zero output width is rejected at construction.

</div>
</article>

<article class="doc-entry" id="v-pbkdf2-key">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">pbkdf2-key</strong> :: (crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfPrf" title="KdfPrf">KdfPrf</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/kdf.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/kdf/#t-KdfError" title="KdfError">KdfError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))))</code><span class="doc-sig-links"><a href="#v-pbkdf2-key" title="Permalink">#</a><a href="/packages/stdlib/crypto/kdf/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

Derive a positive-length key with at least one iteration. At most
2^32-1 digest blocks can be numbered by PBKDF2's big-endian counter.

</div>
</article>
