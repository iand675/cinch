# crypto/hpke

Hybrid public key encryption (RFC 9180) over DHKEM X25519 and P-256, HKDF and AES-GCM or ChaCha20-Poly1305, in all four modes.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import crypto/hpke</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/crypto/hpke/source/">View source</a><a href="/packages/search/?q=%2Bcrypto/hpke">Search module</a><a href="/reference-sources/crypto/hpke.cinch" download="crypto/hpke.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/bits](algebra/bits.md), [crypto/aes](crypto/aes.md), [crypto/chacha20-poly1305](crypto/chacha20-poly1305.md), [crypto/cipher](crypto/cipher.md), [crypto/hmac](crypto/hmac.md), [crypto/kdf](crypto/kdf.md), [crypto/ml-kem](crypto/ml-kem.md), [crypto/p256](crypto/p256.md), [crypto/p384](crypto/p384.md), [crypto/x25519](crypto/x25519.md), [data/bytes](data/bytes.md), [data/bytes/build](data/bytes/build.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md), [effect/sequencing](effect/sequencing.md), [text/sha3](text/sha3.md), [text/sha512](text/sha512.md).

<details class="doc-notes"><summary>Module notes</summary>

Hybrid public key encryption (RFC 9180 / draft-ietf-hpke-pq / X-Wing): a key encapsulation, a key schedule and an AEAD combined into contexts that seal or open a sequence of messages and export secrets.

</details>

<details class="doc-synopsis"><summary>Synopsis (32 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-HpkeAead">HpkeAead</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeAead</strong></code></li><li><a class="syn-name" href="#t-HpkeContext">HpkeContext</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeContext</strong></code></li><li><a class="syn-name" href="#t-HpkeError">HpkeError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeError</strong></code></li><li><a class="syn-name" href="#t-HpkeKdf">HpkeKdf</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeKdf</strong></code></li><li><a class="syn-name" href="#t-HpkeKem">HpkeKem</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeKem</strong></code></li><li><a class="syn-name" href="#t-HpkePrivateKey">HpkePrivateKey</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkePrivateKey</strong></code></li><li><a class="syn-name" href="#t-HpkePublicKey">HpkePublicKey</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkePublicKey</strong></code></li><li><a class="syn-name" href="#t-HpkeSuite">HpkeSuite</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeSuite</strong></code></li><li><a class="syn-name" href="#v-hpke-aead-id">hpke-aead-id</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-aead-id</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hpke-derive-key-pair">hpke-derive-key-pair</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-derive-key-pair</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>)))</code></li><li><a class="syn-name" href="#v-hpke-enc-size">hpke-enc-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-enc-size</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hpke-error-message">hpke-error-message</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-error-message</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-hpke-export">hpke-export</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-export</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-hpke-kdf-id">hpke-kdf-id</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-kdf-id</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hpke-kem-id">hpke-kem-id</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-kem-id</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hpke-key-kem">hpke-key-kem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-key-kem</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a>)</code></li><li><a class="syn-name" href="#v-hpke-open">hpke-open</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-open</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))</code></li><li><a class="syn-name" href="#v-hpke-open-once">hpke-open-once</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-open-once</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))))))))</code></li><li><a class="syn-name" href="#v-hpke-private-key">hpke-private-key</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-private-key</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>)))</code></li><li><a class="syn-name" href="#v-hpke-private-key-bytes">hpke-private-key-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-private-key-bytes</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-hpke-public-key">hpke-public-key</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-public-key</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>)))</code></li><li><a class="syn-name" href="#v-hpke-public-key-bytes">hpke-public-key-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-public-key-bytes</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-hpke-public-key-of">hpke-public-key-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-public-key-of</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>)</code></li><li><a class="syn-name" href="#v-hpke-seal">hpke-seal</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-seal</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))</code></li><li><a class="syn-name" href="#v-hpke-seal-once">hpke-seal-once</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-seal-once</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))))))))</code></li><li><a class="syn-name" href="#v-hpke-sequence">hpke-sequence</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-sequence</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-hpke-setup-recipient">hpke-setup-recipient</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-setup-recipient</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))))</code></li><li><a class="syn-name" href="#v-hpke-setup-sender">hpke-setup-sender</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-setup-sender</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>))))))))</code></li><li><a class="syn-name" href="#v-hpke-suite">hpke-suite</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-suite</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a>)))</code></li><li><a class="syn-name" href="#v-hpke-suite-aead">hpke-suite-aead</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-suite-aead</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a>)</code></li><li><a class="syn-name" href="#v-hpke-suite-kdf">hpke-suite-kdf</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-suite-kdf</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a>)</code></li><li><a class="syn-name" href="#v-hpke-suite-kem">hpke-suite-kem</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">hpke-suite-kem</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a>)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-HpkeAead">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeAead</strong></code><span class="doc-sig-links"><a href="#t-HpkeAead" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L76" title="View source at line 76">Source</a></span></div>
<div class="doc-body">

An authenticated cipher.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkeAes128Gcm"><code><strong class="tok-constructor">HpkeAes128Gcm</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a></code></li><li id="k-HpkeAes256Gcm"><code><strong class="tok-constructor">HpkeAes256Gcm</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a></code></li><li id="k-HpkeChaCha20Poly1305"><code><strong class="tok-constructor">HpkeChaCha20Poly1305</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a></code></li><li id="k-HpkeExportOnly"><code><strong class="tok-constructor">HpkeExportOnly</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkeContext">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeContext</strong></code><span class="doc-sig-links"><a href="#t-HpkeContext" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L154" title="View source at line 154">Source</a></span></div>
<div class="doc-body">

Fields in the order listed above.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkeContext"><code><strong class="tok-constructor">HpkeContext</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkeError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeError</strong></code><span class="doc-sig-links"><a href="#t-HpkeError" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L108" title="View source at line 108">Source</a></span></div>
<div class="doc-body">

Why an HPKE operation failed.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkeInvalidKey"><code><strong class="tok-constructor">HpkeInvalidKey</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeInvalidEncapsulation"><code><strong class="tok-constructor">HpkeInvalidEncapsulation</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeDerivationFailed"><code><strong class="tok-constructor">HpkeDerivationFailed</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeInconsistentPsk"><code><strong class="tok-constructor">HpkeInconsistentPsk</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeExportOnlyAead"><code><strong class="tok-constructor">HpkeExportOnlyAead</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeOpenFailed"><code><strong class="tok-constructor">HpkeOpenFailed</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeMessageLimit"><code><strong class="tok-constructor">HpkeMessageLimit</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeExportTooLong"><code><strong class="tok-constructor">HpkeExportTooLong</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li><li id="k-HpkeKeyMismatch"><code><strong class="tok-constructor">HpkeKeyMismatch</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkeKdf">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeKdf</strong></code><span class="doc-sig-links"><a href="#t-HpkeKdf" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L67" title="View source at line 67">Source</a></span></div>
<div class="doc-body">

A key derivation function.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkeHkdfSha256"><code><strong class="tok-constructor">HpkeHkdfSha256</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a></code></li><li id="k-HpkeHkdfSha384"><code><strong class="tok-constructor">HpkeHkdfSha384</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a></code></li><li id="k-HpkeHkdfSha512"><code><strong class="tok-constructor">HpkeHkdfSha512</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkeKem">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeKem</strong></code><span class="doc-sig-links"><a href="#t-HpkeKem" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L52" title="View source at line 52">Source</a></span></div>
<div class="doc-body">

A key encapsulation mechanism.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkeDhkemX25519"><code><strong class="tok-constructor">HpkeDhkemX25519</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a></code></li><li id="k-HpkeDhkemP256"><code><strong class="tok-constructor">HpkeDhkemP256</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a></code></li><li id="k-HpkeDhkemP384"><code><strong class="tok-constructor">HpkeDhkemP384</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a></code></li><li id="k-HpkeMlKem768"><code><strong class="tok-constructor">HpkeMlKem768</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a></code></li><li id="k-HpkeMlKem1024"><code><strong class="tok-constructor">HpkeMlKem1024</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a></code></li><li id="k-HpkeMlKem768X25519"><code><strong class="tok-constructor">HpkeMlKem768X25519</strong> :: crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkePrivateKey">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkePrivateKey</strong></code><span class="doc-sig-links"><a href="#t-HpkePrivateKey" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L144" title="View source at line 144">Source</a></span></div>
<div class="doc-body">

KEM and serialized key.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkePrivateKey"><code><strong class="tok-constructor">HpkePrivateKey</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkePublicKey">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkePublicKey</strong></code><span class="doc-sig-links"><a href="#t-HpkePublicKey" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L149" title="View source at line 149">Source</a></span></div>
<div class="doc-body">

KEM and serialized key.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkePublicKey"><code><strong class="tok-constructor">HpkePublicKey</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-HpkeSuite">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">HpkeSuite</strong></code><span class="doc-sig-links"><a href="#t-HpkeSuite" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L89" title="View source at line 89">Source</a></span></div>
<div class="doc-body">

KEM, KDF and AEAD.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-HpkeSuite"><code><strong class="tok-constructor">HpkeSuite</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a>)))</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-hpke-aead-id">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-aead-id</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hpke-aead-id" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L178" title="View source at line 178">Source</a></span></div>
<div class="doc-body">

The AEAD identifier.

</div>
</article>

<article class="doc-entry" id="v-hpke-derive-key-pair">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-derive-key-pair</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>)))</code><span class="doc-sig-links"><a href="#v-hpke-derive-key-pair" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L357" title="View source at line 357">Source</a></span></div>
<div class="doc-body">

Derive a key pair from input keying material (DeriveKeyPair):
X25519 expands 32B via HKDF-SHA256; P-256/P-384 try up to 256 candidates;
ML-KEM-768/1024 use a 64B seed directly or derive 64B via SHAKE256;
X-Wing uses a 32B seed directly or derives 32B via SHAKE256.

</div>
</article>

<article class="doc-entry" id="v-hpke-enc-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-enc-size</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hpke-enc-size" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L186" title="View source at line 186">Source</a></span></div>
<div class="doc-body">

The encapsulated key (ciphertext) size in bytes.

</div>
</article>

<article class="doc-entry" id="v-hpke-error-message">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-error-message</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-hpke-error-message" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L129" title="View source at line 129">Source</a></span></div>
<div class="doc-body">

A readable description of an error.

</div>
</article>

<article class="doc-entry" id="v-hpke-export">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-export</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-hpke-export" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L748" title="View source at line 748">Source</a></span></div>
<div class="doc-body">

Export a secret of a length for an exporter context (at most 255 hash outputs).

</div>
</article>

<article class="doc-entry" id="v-hpke-kdf-id">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-kdf-id</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hpke-kdf-id" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L171" title="View source at line 171">Source</a></span></div>
<div class="doc-body">

The KDF identifier.

</div>
</article>

<article class="doc-entry" id="v-hpke-kem-id">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-kem-id</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hpke-kem-id" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L161" title="View source at line 161">Source</a></span></div>
<div class="doc-body">

The KEM identifier.

</div>
</article>

<article class="doc-entry" id="v-hpke-key-kem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-key-kem</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a>)</code><span class="doc-sig-links"><a href="#v-hpke-key-kem" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L473" title="View source at line 473">Source</a></span></div>
<div class="doc-body">

The KEM a private key belongs to.

</div>
</article>

<article class="doc-entry" id="v-hpke-open">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-open</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))</code><span class="doc-sig-links"><a href="#v-hpke-open" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L721" title="View source at line 721">Source</a></span></div>
<div class="doc-body">

Open the next message: the plaintext and the context for the message after it.

</div>
</article>

<article class="doc-entry" id="v-hpke-open-once">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-open-once</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)))))))))</code><span class="doc-sig-links"><a href="#v-hpke-open-once" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L768" title="View source at line 768">Source</a></span></div>
<div class="doc-body">

Single-shot opening: set up a recipient context and open one message.

</div>
</article>

<article class="doc-entry" id="v-hpke-private-key">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-private-key</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>)))</code><span class="doc-sig-links"><a href="#v-hpke-private-key" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L411" title="View source at line 411">Source</a></span></div>
<div class="doc-body">

A private key from its serialized form.

</div>
</article>

<article class="doc-entry" id="v-hpke-private-key-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-private-key-bytes</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-hpke-private-key-bytes" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L465" title="View source at line 465">Source</a></span></div>
<div class="doc-body">

The serialized private key.

</div>
</article>

<article class="doc-entry" id="v-hpke-public-key">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-public-key</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>)))</code><span class="doc-sig-links"><a href="#v-hpke-public-key" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L422" title="View source at line 422">Source</a></span></div>
<div class="doc-body">

A public key from its serialized form (P-256/P-384 keys must be uncompressed).

</div>
</article>

<article class="doc-entry" id="v-hpke-public-key-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-public-key-bytes</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-hpke-public-key-bytes" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L469" title="View source at line 469">Source</a></span></div>
<div class="doc-body">

The serialized public key.

</div>
</article>

<article class="doc-entry" id="v-hpke-public-key-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-public-key-of</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>)</code><span class="doc-sig-links"><a href="#v-hpke-public-key-of" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L438" title="View source at line 438">Source</a></span></div>
<div class="doc-body">

The public key of a private key.

</div>
</article>

<article class="doc-entry" id="v-hpke-seal">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-seal</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))</code><span class="doc-sig-links"><a href="#v-hpke-seal" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L712" title="View source at line 712">Source</a></span></div>
<div class="doc-body">

Seal the next message: the ciphertext (with tag) and the context for the message after it.

</div>
</article>

<article class="doc-entry" id="v-hpke-seal-once">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-seal-once</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))))))))</code><span class="doc-sig-links"><a href="#v-hpke-seal-once" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L755" title="View source at line 755">Source</a></span></div>
<div class="doc-body">

Single-shot sealing: set up a sender context and seal one message; the encapsulated key and ciphertext.

</div>
</article>

<article class="doc-entry" id="v-hpke-sequence">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-sequence</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-hpke-sequence" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L678" title="View source at line 678">Source</a></span></div>
<div class="doc-body">

The sequence number of the next message.

</div>
</article>

<article class="doc-entry" id="v-hpke-setup-recipient">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-setup-recipient</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>)))))))</code><span class="doc-sig-links"><a href="#v-hpke-setup-recipient" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L638" title="View source at line 638">Source</a></span></div>
<div class="doc-body">

Set up a recipient context from the encapsulated key; a sender public key selects an authenticated mode and
a (key, identifier) pair a PSK mode.

</div>
</article>

<article class="doc-entry" id="v-hpke-setup-sender">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-setup-sender</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePublicKey" title="HpkePublicKey">HpkePublicKey</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)) -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkePrivateKey" title="HpkePrivateKey">HpkePrivateKey</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeError" title="HpkeError">HpkeError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>, crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeContext" title="HpkeContext">HpkeContext</a>))))))))</code><span class="doc-sig-links"><a href="#v-hpke-setup-sender" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L620" title="View source at line 620">Source</a></span></div>
<div class="doc-body">

Set up a sender context to a recipient's public key with an ephemeral private key; a sender key selects an
authenticated mode and a (key, identifier) pair a PSK mode. Returns the encapsulated key and the context.

</div>
</article>

<article class="doc-entry" id="v-hpke-suite">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-suite</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a> -&gt; (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a>)))</code><span class="doc-sig-links"><a href="#v-hpke-suite" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L92" title="View source at line 92">Source</a></span></div>
<div class="doc-body">

Combine algorithms into a suite.

</div>
</article>

<article class="doc-entry" id="v-hpke-suite-aead">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-suite-aead</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeAead" title="HpkeAead">HpkeAead</a>)</code><span class="doc-sig-links"><a href="#v-hpke-suite-aead" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L104" title="View source at line 104">Source</a></span></div>
<div class="doc-body">

The suite's AEAD.

</div>
</article>

<article class="doc-entry" id="v-hpke-suite-kdf">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-suite-kdf</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKdf" title="HpkeKdf">HpkeKdf</a>)</code><span class="doc-sig-links"><a href="#v-hpke-suite-kdf" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L100" title="View source at line 100">Source</a></span></div>
<div class="doc-body">

The suite's KDF.

</div>
</article>

<article class="doc-entry" id="v-hpke-suite-kem">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">hpke-suite-kem</strong> :: (crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeSuite" title="HpkeSuite">HpkeSuite</a> -&gt; crypto/hpke.<a class="doc-type-link tok-constructor" href="/packages/stdlib/crypto/hpke/#t-HpkeKem" title="HpkeKem">HpkeKem</a>)</code><span class="doc-sig-links"><a href="#v-hpke-suite-kem" title="Permalink">#</a><a href="/packages/stdlib/crypto/hpke/source/#L96" title="View source at line 96">Source</a></span></div>
<div class="doc-body">

The suite's KEM.

</div>
</article>
