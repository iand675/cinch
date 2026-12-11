# crypto/des

DES and Triple DES block ciphers with ECB, CBC and CTR for legacy interoperation, from a generated straight-line round kernel.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import crypto/des</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/crypto/des/source/">View source</a><a href="/packages/search/?q=%2Bcrypto/des">Search module</a><a href="/reference-sources/crypto/des.cinch" download="crypto/des.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/bits](algebra/bits.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md), [text/show](text/show.md).

<details class="doc-notes"><summary>Module notes</summary>

DES and Triple DES (FIPS 46-3, SP 800-67) block ciphers with ECB, CBC and CTR over 64-bit blocks. These ciphers exist for interoperation with legacy formats and protocols: DES keys are far too short, and Triple DES has a 64-bit block, so neither should protect new data. Each block runs a 5-step butterfly initial permutation, sixteen Feistel rounds using combined S-box and P-permutation lookup tables, and the inverse 5-step butterfly final permutation. Table lookups depend on data, so timing is not constant. Triple DES is encrypt-decrypt-encrypt with three independent keys (a 24-byte key). Every returned buffer is fresh; inputs are never retained or mutated.

</details>

<details class="doc-synopsis" open><summary>Synopsis (13 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-DesCipher">DesCipher</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">DesCipher</strong></code></li><li><a class="syn-name" href="#t-DesError">DesError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">DesError</strong></code></li><li><a class="syn-name" href="#v-des-block-size">des-block-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-block-size</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-des-cbc-decrypt">des-cbc-decrypt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-cbc-decrypt</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-des-cbc-encrypt">des-cbc-encrypt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-cbc-encrypt</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-des-cipher">des-cipher</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-cipher</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a>))</code></li><li><a class="syn-name" href="#v-des-ctr-xor">des-ctr-xor</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-ctr-xor</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-des-decrypt-block">des-decrypt-block</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-decrypt-block</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-des-decrypt-ecb">des-decrypt-ecb</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-decrypt-ecb</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-des-encrypt-block">des-encrypt-block</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-encrypt-block</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-des-encrypt-ecb">des-encrypt-ecb</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-encrypt-ecb</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code></li><li><a class="syn-name" href="#v-des-error-message">des-error-message</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">des-error-message</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-triple-des-cipher">triple-des-cipher</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">triple-des-cipher</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a>))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-DesCipher">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">DesCipher</strong></code><span class="doc-sig-links"><a href="#t-DesCipher" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L47" title="View source at line 47">Source</a></span></div>
<div class="doc-body">

A keyed cipher: one schedule for DES, three for Triple DES (applied encrypt, decrypt, encrypt).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SingleDes"><code><strong class="tok-constructor">SingleDes</strong> :: (crypto/des.<span class="tok-constructor">DesSchedule</span> -&gt; crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a>)</code><div class="doc-child-prose">Single DES.</div></li><li id="k-TripleDes"><code><strong class="tok-constructor">TripleDes</strong> :: (crypto/des.<span class="tok-constructor">DesSchedule</span> -&gt; (crypto/des.<span class="tok-constructor">DesSchedule</span> -&gt; (crypto/des.<span class="tok-constructor">DesSchedule</span> -&gt; crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a>)))</code><div class="doc-child-prose">Triple DES with its three schedules in key order.</div></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-DesError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">DesError</strong></code><span class="doc-sig-links"><a href="#t-DesError" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L26" title="View source at line 26">Source</a></span></div>
<div class="doc-body">

A rejected key, input or initialization vector.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-DesInvalidKeySize"><code><strong class="tok-constructor">DesInvalidKeySize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a>)</code></li><li id="k-DesInvalidInputSize"><code><strong class="tok-constructor">DesInvalidInputSize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a>)</code></li><li id="k-DesInvalidIvSize"><code><strong class="tok-constructor">DesInvalidIvSize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a>)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-des-block-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-block-size</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-des-block-size" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L54" title="View source at line 54">Source</a></span></div>
<div class="doc-body">

The block size in bytes.

</div>
</article>

<article class="doc-entry" id="v-des-cbc-decrypt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-cbc-decrypt</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-des-cbc-decrypt" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L273" title="View source at line 273">Source</a></span></div>
<div class="doc-body">

CBC decryption.

</div>
</article>

<article class="doc-entry" id="v-des-cbc-encrypt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-cbc-encrypt</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-des-cbc-encrypt" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L254" title="View source at line 254">Source</a></span></div>
<div class="doc-body">

CBC encryption: each plaintext block is XORed with the previous ciphertext block (the IV first).

</div>
</article>

<article class="doc-entry" id="v-des-cipher">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-cipher</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a>))</code><span class="doc-sig-links"><a href="#v-des-cipher" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L58" title="View source at line 58">Source</a></span></div>
<div class="doc-body">

Key DES with an 8-byte key (parity bits are ignored).

</div>
</article>

<article class="doc-entry" id="v-des-ctr-xor">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-ctr-xor</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-des-ctr-xor" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L293" title="View source at line 293">Source</a></span></div>
<div class="doc-body">

CTR mode: XOR the input (any length) with encryptions of the counter block, which increments as a
big-endian 64-bit integer. Encryption and decryption are the same operation.

</div>
</article>

<article class="doc-entry" id="v-des-decrypt-block">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-decrypt-block</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-des-decrypt-block" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L215" title="View source at line 215">Source</a></span></div>
<div class="doc-body">

Decrypt exactly one 8-byte block.

</div>
</article>

<article class="doc-entry" id="v-des-decrypt-ecb">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-decrypt-ecb</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-des-decrypt-ecb" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L233" title="View source at line 233">Source</a></span></div>
<div class="doc-body">

Decrypt each block independently.

</div>
</article>

<article class="doc-entry" id="v-des-encrypt-block">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-encrypt-block</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-des-encrypt-block" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L211" title="View source at line 211">Source</a></span></div>
<div class="doc-body">

Encrypt exactly one 8-byte block.

</div>
</article>

<article class="doc-entry" id="v-des-encrypt-ecb">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-encrypt-ecb</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))</code><span class="doc-sig-links"><a href="#v-des-encrypt-ecb" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L226" title="View source at line 226">Source</a></span></div>
<div class="doc-body">

Encrypt each block independently.

</div>
</article>

<article class="doc-entry" id="v-des-error-message">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">des-error-message</strong> :: (crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-des-error-message" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

Render an error.

</div>
</article>

<article class="doc-entry" id="v-triple-des-cipher">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">triple-des-cipher</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesError" title="DesError">DesError</a> crypto/des.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/des/#t-DesCipher" title="DesCipher">DesCipher</a>))</code><span class="doc-sig-links"><a href="#v-triple-des-cipher" title="Permalink">#</a><a href="/packages/stdlib/crypto/des/source/#L62" title="View source at line 62">Source</a></span></div>
<div class="doc-body">

Key Triple DES with a 24-byte key: three DES keys in order.

</div>
</article>
