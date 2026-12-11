# crypto/ecdsa

Deterministic (RFC 6979) and hedged P-256 ECDSA signatures in raw and DER form with strict verification.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import crypto/ecdsa</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/crypto/ecdsa/source/">View source</a><a href="/packages/search/?q=%2Bcrypto/ecdsa">Search module</a><a href="/reference-sources/crypto/ecdsa.cinch" download="crypto/ecdsa.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/bits](algebra/bits.md), [crypto/hmac](crypto/hmac.md), [crypto/p256](crypto/p256.md), [crypto/p384](crypto/p384.md), [data/bytes](data/bytes.md), [data/bytes/build](data/bytes/build.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md), [text/sha512](text/sha512.md).

<details class="doc-notes"><summary>Module notes</summary>

ECDSA signatures over P-256 and P-384 (FIPS 186-5), with deterministic nonces (RFC 6979) and DER encoding. A signature over a message digest is the pair (r, s): r is the x-coordinate of k G reduced modulo n and s = (e + r d) / k modulo n, where e is the digest's leftmost 256 (P-256) or 384 (P-384) bits. The nonce k comes from the RFC 6979 HMAC-DRBG over the private key and digest (HMAC-SHA-256 for P-256, HMAC-SHA-384 for P-384), optionally hedged with extra entropy; Effect.Crypto supplies fresh entropy for randomized signing. Verification checks both values are in [1, n - 1] and that the x-coordinate of (e / s) G + (r / s) Q matches r. Signatures are 64 (P-256) or 96 (P-384) fixed-length bytes (r || s) or a DER SEQUENCE of two INTEGERs, parsed strictly.

</details>

<details class="doc-synopsis" open><summary>Synopsis (16 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-EcdsaError">EcdsaError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">EcdsaError</strong></code></li><li><a class="syn-name" href="#v-ecdsa-error-message">ecdsa-error-message</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-error-message</strong> :: (crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-ecdsa-p384-rfc6979-nonce">ecdsa-p384-rfc6979-nonce</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-rfc6979-nonce</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384Scalar" title="P384Scalar">P384Scalar</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-p384-sign">ecdsa-p384-sign</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-p384-sign-der">ecdsa-p384-sign-der</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign-der</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-p384-sign-der-hedged">ecdsa-p384-sign-der-hedged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign-der-hedged</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-ecdsa-p384-sign-hedged">ecdsa-p384-sign-hedged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign-hedged</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-ecdsa-p384-verify">ecdsa-p384-verify</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-verify</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PublicKey" title="P384PublicKey">P384PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-p384-verify-der">ecdsa-p384-verify-der</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-verify-der</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PublicKey" title="P384PublicKey">P384PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-rfc6979-nonce">ecdsa-rfc6979-nonce</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-rfc6979-nonce</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256Scalar" title="P256Scalar">P256Scalar</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-sign">ecdsa-sign</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-sign-der">ecdsa-sign-der</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign-der</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-sign-der-hedged">ecdsa-sign-der-hedged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign-der-hedged</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-ecdsa-sign-hedged">ecdsa-sign-hedged</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign-hedged</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-ecdsa-verify">ecdsa-verify</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-verify</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PublicKey" title="P256PublicKey">P256PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li><li><a class="syn-name" href="#v-ecdsa-verify-der">ecdsa-verify-der</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ecdsa-verify-der</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PublicKey" title="P256PublicKey">P256PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-EcdsaError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">EcdsaError</strong></code><span class="doc-sig-links"><a href="#t-EcdsaError" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L32" title="View source at line 32">Source</a></span></div>
<div class="doc-body">

A signature that cannot be produced or parsed.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-EcdsaInvalidSignature"><code><strong class="tok-constructor">EcdsaInvalidSignature</strong> :: crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-ecdsa-error-message">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-error-message</strong> :: (crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-ecdsa-error-message" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L37" title="View source at line 37">Source</a></span></div>
<div class="doc-body">

Render an error.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-rfc6979-nonce">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-rfc6979-nonce</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384Scalar" title="P384Scalar">P384Scalar</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-rfc6979-nonce" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L168" title="View source at line 168">Source</a></span></div>
<div class="doc-body">

The RFC 6979 nonce for a P-384 key and digest with HMAC-SHA-384, with optional extra entropy appended to the seed.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-sign">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-sign" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L122" title="View source at line 122">Source</a></span></div>
<div class="doc-body">

Sign a digest with a P-384 key and a deterministic RFC 6979 (HMAC-SHA-384) nonce: 96 bytes r || s.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-sign-der">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign-der</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-sign-der" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L156" title="View source at line 156">Source</a></span></div>
<div class="doc-body">

Sign with a P-384 key and DER-encode: SEQUENCE { INTEGER r, INTEGER s }.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-sign-der-hedged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign-der-hedged</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-sign-der-hedged" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L160" title="View source at line 160">Source</a></span></div>
<div class="doc-body">

Hedged P-384 signing, DER-encoded.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-sign-hedged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-sign-hedged</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PrivateKey" title="P384PrivateKey">P384PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-sign-hedged" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L126" title="View source at line 126">Source</a></span></div>
<div class="doc-body">

Sign with a P-384 key using the RFC 6979 nonce hedged by extra entropy; empty entropy gives ecdsa-p384-sign.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-verify">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-verify</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PublicKey" title="P384PublicKey">P384PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-verify" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L140" title="View source at line 140">Source</a></span></div>
<div class="doc-body">

Verify a 96-byte r || s P-384 signature over a digest.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-p384-verify-der">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-p384-verify-der</strong> :: (crypto/p384.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p384/#t-P384PublicKey" title="P384PublicKey">P384PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-p384-verify-der" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L164" title="View source at line 164">Source</a></span></div>
<div class="doc-body">

Verify a DER-encoded P-384 signature; any encoding that is not strict DER fails.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-rfc6979-nonce">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-rfc6979-nonce</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256Scalar" title="P256Scalar">P256Scalar</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-rfc6979-nonce" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L87" title="View source at line 87">Source</a></span></div>
<div class="doc-body">

The RFC 6979 nonce for a P-256 key and digest with HMAC-SHA-256, with optional extra entropy appended to the seed.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-sign">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-sign" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L41" title="View source at line 41">Source</a></span></div>
<div class="doc-body">

Sign a digest with a deterministic RFC 6979 nonce: 64 bytes r || s.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-sign-der">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign-der</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-sign-der" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L75" title="View source at line 75">Source</a></span></div>
<div class="doc-body">

Sign and DER-encode: SEQUENCE { INTEGER r, INTEGER s }.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-sign-der-hedged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign-der-hedged</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-ecdsa-sign-der-hedged" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L79" title="View source at line 79">Source</a></span></div>
<div class="doc-body">

Hedged signing, DER-encoded.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-sign-hedged">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-sign-hedged</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PrivateKey" title="P256PrivateKey">P256PrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/ecdsa.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/ecdsa/#t-EcdsaError" title="EcdsaError">EcdsaError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-ecdsa-sign-hedged" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L45" title="View source at line 45">Source</a></span></div>
<div class="doc-body">

Sign with the RFC 6979 nonce hedged by extra entropy (section 3.6); empty entropy gives ecdsa-sign.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-verify">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-verify</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PublicKey" title="P256PublicKey">P256PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-verify" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L59" title="View source at line 59">Source</a></span></div>
<div class="doc-body">

Verify a 64-byte r || s signature over a digest.

</div>
</article>

<article class="doc-entry" id="v-ecdsa-verify-der">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ecdsa-verify-der</strong> :: (crypto/p256.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/p256/#t-P256PublicKey" title="P256PublicKey">P256PublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)))</code><span class="doc-sig-links"><a href="#v-ecdsa-verify-der" title="Permalink">#</a><a href="/packages/stdlib/crypto/ecdsa/source/#L83" title="View source at line 83">Source</a></span></div>
<div class="doc-body">

Verify a DER signature; any encoding that is not strict DER fails.

</div>
</article>
