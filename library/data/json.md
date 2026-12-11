# data/json

The JSON value representation shared by parsers, renderers, codecs, and structured observability.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/json</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/json/source/">View source</a><a href="/packages/search/?q=%2Bdata/json">Search module</a><a href="/reference-sources/data/json.cinch" download="data/json.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Json: the `Json`-shaped value a file converter binds.

With no declared type a JSON file binds this shape; with a declared
record type the converter decodes into it instead (surface grammar
local amendments section 11). An array is a cons spine (`JArr item
tail`, ended by `JArrEnd`) and an object entry is `JObj key value
tail` (ended by `JObjEnd`): the positivity discipline allows only
direct recursive occurrences, so the payloads stay inside the
family.

import data/string
export Json, JNull, JBool, JNum, JFloat, JStr, JArr, JObj, JArrEnd, JObjEnd


The `Json`-shaped value a file converter binds for a JSON file with
no declared type (surface grammar local amendments section 11); with
a declared record type the converter decodes into it instead. An
array is a cons spine (`JArr item tail`, ended by `JArrEnd`) and an
object entry is `JObj key value tail` (ended by `JObjEnd`): the
positivity discipline allows only direct recursive occurrences, so
the payloads stay inside the family.
data Json
  | JNull: Json
  | JBool: Bool -> Json
  | JNum: Int -> Json
  | JFloat: F64 -> Json
  | JStr: String -> Json
  | JArr: Json -> Json -> Json
  | JObj: String -> Json -> Json -> Json
  | JArrEnd: Json
  | JObjEnd: Json

</details>

<details class="doc-synopsis" open><summary>Synopsis (1 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Json">Json</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Json</strong></code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Json">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Json</strong></code><span class="doc-sig-links"><a href="#t-Json" title="Permalink">#</a><a href="/packages/stdlib/data/json/source/#L22" title="View source at line 22">Source</a></span></div>
<div class="doc-body">

The `Json`-shaped value a file converter binds for a JSON file with
no declared type (surface grammar local amendments section 11); with
a declared record type the converter decodes into it instead. An
array is a cons spine (`JArr item tail`, ended by `JArrEnd`) and an
object entry is `JObj key value tail` (ended by `JObjEnd`): the
positivity discipline allows only direct recursive occurrences, so
the payloads stay inside the family.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-JNull"><code><strong class="tok-constructor">JNull</strong> :: data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a></code></li><li id="k-JBool"><code><strong class="tok-constructor">JBool</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JNum"><code><strong class="tok-constructor">JNum</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JFloat"><code><strong class="tok-constructor">JFloat</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JStr"><code><strong class="tok-constructor">JStr</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)</code></li><li id="k-JArr"><code><strong class="tok-constructor">JArr</strong> :: (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>))</code></li><li id="k-JObj"><code><strong class="tok-constructor">JObj</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; (data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a> -&gt; data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a>)))</code></li><li id="k-JArrEnd"><code><strong class="tok-constructor">JArrEnd</strong> :: data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a></code></li><li id="k-JObjEnd"><code><strong class="tok-constructor">JObjEnd</strong> :: data/json.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/json/" title="Json">Json</a></code></li></ul></div>
</div>
</article>
