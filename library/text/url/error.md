# text/url/error

Structured URL failures with original byte offsets, context, diagnostics and explicit causes.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import text/url/error</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/text/url/error/source/">View source</a><a href="/packages/search/?q=%2Btext/url/error">Search module</a><a href="/reference-sources/text/url/error.cinch" download="text/url/error.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Byte-preserving URL failures and typed contextual errors. URL failures own their diagnostic byte detail and expose copied buffers. Contextual errors retain a typed cause, an operation and a copied original input. Temporary and timeout classification is explicit for custom causes; pure parsing and escaping failures use false for both classifications.

</details>

<details class="doc-synopsis" open><summary>Synopsis (18 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-UrlError">UrlError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">UrlError</strong> <span class="tok-variable">cause</span></code></li><li><a class="syn-name" href="#t-UrlFailure">UrlFailure</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">UrlFailure</strong></code></li><li><a class="syn-name" href="#t-UrlFailureKind">UrlFailureKind</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">UrlFailureKind</strong></code></li><li><a class="syn-name" href="#v-url-error">url-error</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error</strong> :: forall (cause: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (cause -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause))))))</code></li><li><a class="syn-name" href="#v-url-error-cause">url-error-cause</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-cause</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; cause)</code></li><li><a class="syn-name" href="#v-url-error-input">url-error-input</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-input</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-url-error-message">url-error-message</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-message</strong> :: ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-url-error-operation">url-error-operation</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-operation</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-url-error-render">url-error-render</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-render</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((cause -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code></li><li><a class="syn-name" href="#v-url-error-temporary">url-error-temporary</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-temporary</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-url-error-timeout">url-error-timeout</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-error-timeout</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code></li><li><a class="syn-name" href="#v-url-failure">url-failure</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-failure</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>)))</code></li><li><a class="syn-name" href="#v-url-failure-detail">url-failure-detail</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-failure-detail</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-url-failure-kind">url-failure-kind</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-failure-kind</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a>)</code></li><li><a class="syn-name" href="#v-url-failure-message">url-failure-message</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-failure-message</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li><li><a class="syn-name" href="#v-url-failure-offset">url-failure-offset</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-failure-offset</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code></li><li><a class="syn-name" href="#v-url-failure-shift">url-failure-shift</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-failure-shift</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>))</code></li><li><a class="syn-name" href="#v-url-quote-bytes">url-quote-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">url-quote-bytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-UrlError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">UrlError</strong> <span class="tok-variable">cause</span></code><span class="doc-sig-links"><a href="#t-UrlError" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L157" title="View source at line 157">Source</a></span></div>
<div class="doc-body">

A typed cause and the original input for one named URL operation.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Context"><code><strong class="tok-constructor">Context</strong> :: forall cause. (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (cause -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause)))))</code><div class="doc-child-prose">Private original input snapshot and explicit temporary/timeout classification.</div></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-UrlFailure">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">UrlFailure</strong></code><span class="doc-sig-links"><a href="#t-UrlFailure" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L51" title="View source at line 51">Source</a></span></div>
<div class="doc-body">

An immutable failure class, component-relative byte offset and exact copied byte detail.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Failure"><code><strong class="tok-constructor">Failure</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>)))</code><div class="doc-child-prose">Private owned diagnostic payload; getters never expose its mutable storage.</div></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-UrlFailureKind">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">UrlFailureKind</strong></code><span class="doc-sig-links"><a href="#t-UrlFailureKind" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L22" title="View source at line 22">Source</a></span></div>
<div class="doc-body">

A precise class of malformed URL, percent escape or query input.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-UrlInvalidEscape"><code><strong class="tok-constructor">UrlInvalidEscape</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlInvalidHost"><code><strong class="tok-constructor">UrlInvalidHost</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlControlByte"><code><strong class="tok-constructor">UrlControlByte</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlMissingScheme"><code><strong class="tok-constructor">UrlMissingScheme</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlInvalidRequest"><code><strong class="tok-constructor">UrlInvalidRequest</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlEmptyRequest"><code><strong class="tok-constructor">UrlEmptyRequest</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlPathColon"><code><strong class="tok-constructor">UrlPathColon</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlInvalidPort"><code><strong class="tok-constructor">UrlInvalidPort</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlMissingBracket"><code><strong class="tok-constructor">UrlMissingBracket</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlInvalidIpLiteral"><code><strong class="tok-constructor">UrlInvalidIpLiteral</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlInvalidUserinfo"><code><strong class="tok-constructor">UrlInvalidUserinfo</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlQuerySemicolon"><code><strong class="tok-constructor">UrlQuerySemicolon</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li><li id="k-UrlTooManyParameters"><code><strong class="tok-constructor">UrlTooManyParameters</strong> :: text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-url-error">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error</strong> :: forall (cause: <span class="tok-constructor">Type</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (cause -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause))))))</code><span class="doc-sig-links"><a href="#v-url-error" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L162" title="View source at line 162">Source</a></span></div>
<div class="doc-body">

Wrap any typed cause with copied input and caller-supplied temporary/timeout flags.

</div>
</article>

<article class="doc-entry" id="v-url-error-cause">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-cause</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; cause)</code><span class="doc-sig-links"><a href="#v-url-error-cause" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L174" title="View source at line 174">Source</a></span></div>
<div class="doc-body">

Unwrap the original typed cause without erasing its type or information.

</div>
</article>

<article class="doc-entry" id="v-url-error-input">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-input</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-url-error-input" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L170" title="View source at line 170">Source</a></span></div>
<div class="doc-body">

Return a fresh copy of the original operation input, without requiring valid UTF-8.

</div>
</article>

<article class="doc-entry" id="v-url-error-message">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-message</strong> :: ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-url-error-message" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L192" title="View source at line 192">Source</a></span></div>
<div class="doc-body">

Render a URL parsing or escaping context with its structured built-in failure.

</div>
</article>

<article class="doc-entry" id="v-url-error-operation">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-operation</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-url-error-operation" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L166" title="View source at line 166">Source</a></span></div>
<div class="doc-body">

Observe the operation name associated with the failure.

</div>
</article>

<article class="doc-entry" id="v-url-error-render">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-render</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((cause -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>))</code><span class="doc-sig-links"><a href="#v-url-error-render" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L186" title="View source at line 186">Source</a></span></div>
<div class="doc-body">

Render any typed contextual error using its supplied cause formatter.

</div>
</article>

<article class="doc-entry" id="v-url-error-temporary">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-temporary</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-url-error-temporary" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L178" title="View source at line 178">Source</a></span></div>
<div class="doc-body">

Observe explicit temporary classification; pure parsing failures are not temporary.

</div>
</article>

<article class="doc-entry" id="v-url-error-timeout">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-error-timeout</strong> :: forall (cause: <span class="tok-constructor">Type</span>). ((text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlError" title="UrlError">UrlError</a> cause) -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a>)</code><span class="doc-sig-links"><a href="#v-url-error-timeout" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L182" title="View source at line 182">Source</a></span></div>
<div class="doc-body">

Observe explicit timeout classification; pure parsing failures do not time out.

</div>
</article>

<article class="doc-entry" id="v-url-failure">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-failure</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>)))</code><span class="doc-sig-links"><a href="#v-url-failure" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L61" title="View source at line 61">Source</a></span></div>
<div class="doc-body">

Construct a byte-precise failure without losing non-UTF-8 detail.

</div>
</article>

<article class="doc-entry" id="v-url-failure-detail">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-failure-detail</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-url-failure-detail" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L73" title="View source at line 73">Source</a></span></div>
<div class="doc-body">

Return a fresh copy of the exact offending bytes, including non-UTF-8 bytes.

</div>
</article>

<article class="doc-entry" id="v-url-failure-kind">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-failure-kind</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailureKind" title="UrlFailureKind">UrlFailureKind</a>)</code><span class="doc-sig-links"><a href="#v-url-failure-kind" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L65" title="View source at line 65">Source</a></span></div>
<div class="doc-body">

Observe the named failure class.

</div>
</article>

<article class="doc-entry" id="v-url-failure-message">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-failure-message</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-url-failure-message" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L139" title="View source at line 139">Source</a></span></div>
<div class="doc-body">

Render a named failure while retaining its raw detail separately for programmatic handling.

</div>
</article>

<article class="doc-entry" id="v-url-failure-offset">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-failure-offset</strong> :: (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a>)</code><span class="doc-sig-links"><a href="#v-url-failure-offset" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L69" title="View source at line 69">Source</a></span></div>
<div class="doc-body">

Observe the zero-based byte position within the component being processed.

</div>
</article>

<article class="doc-entry" id="v-url-failure-shift">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-failure-shift</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a> -&gt; text/url/error.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/url/error/#t-UrlFailure" title="UrlFailure">UrlFailure</a>))</code><span class="doc-sig-links"><a href="#v-url-failure-shift" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L77" title="View source at line 77">Source</a></span></div>
<div class="doc-body">

Rebase a component-relative failure into a larger original byte interval.

</div>
</article>

<article class="doc-entry" id="v-url-quote-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">url-quote-bytes</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)</code><span class="doc-sig-links"><a href="#v-url-quote-bytes" title="Permalink">#</a><a href="/packages/stdlib/text/url/error/source/#L128" title="View source at line 128">Source</a></span></div>
<div class="doc-body">

Produce an ASCII byte-exact quoted diagnostic; non-ASCII bytes use hexadecimal escapes.

</div>
</article>
