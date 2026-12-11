# effect/io

A worked configuration-reading API over real filesystem bytes; parse-config treats a nonempty payload as configuration.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/io</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/io/source/">View source</a><a href="/packages/search/?q=%2Beffect/io">Search module</a><a href="/reference-sources/effect/io.cinch" download="effect/io.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [data/path](data/path.md), [data/result](data/result.md), [effect/fs](effect/fs.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Io: the `[IO r]` worked vocabulary.

The worked vocabulary of the sequencing chapter's `loadConfig`
sketch (runtime capabilities, effects and sequencing
specification), provided over the filesystem like Effect.Fs's
operations. A `Path` (Data.Path, the platform layer's real path
type: this module's placeholder `Path :: Nat -> Path` over the
runtime's input source is replaced by it) names bytes to read;
`read-config-bytes` performs the read under `[IO r]`
and reports a missing or unreadable file as a `ConfigError`.
`parse-config` is pure over the read bytes: the bootstrap's config
document is the payload, and an empty document is not a config.

import data/path
import data/result
import effect/fs
export Path, ConfigError, BadConfig, Config, read-config-bytes, parse-config


The worked vocabulary of the sequencing chapter's `loadConfig`
sketch (runtime capabilities, effects and sequencing
specification), provided over the filesystem like Effect.Fs's
operations. A `Path` (Data.Path) names bytes to read;
`read-config-bytes` performs the read under the `[IO r]`
capability and reports a missing or unreadable file as a
`ConfigError`. `parse-config` is pure over the read bytes: the
bootstrap's config document is the payload, and an empty
document is not a config.
data ConfigError
  | BadConfig: ConfigError

data Config
  | Config: Bytes -> Config

read-config-bytes: forall r. Path -> [IO r] Result ConfigError Bytes
read-config-bytes p = case fs-read p of
  Err e -> Err BadConfig
  Ok b -> Ok b

parse-config: Bytes -> Result ConfigError Config
parse-config b = case bytes-len b of
  0 -> Err BadConfig
  _ -> Ok (Config b)

</details>

<details class="doc-synopsis" open><summary>Synopsis (5 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Config">Config</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Config</strong></code></li><li><a class="syn-name" href="#t-ConfigError">ConfigError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ConfigError</strong></code></li><li><a class="syn-name" href="#t-Path">Path</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Path</strong></code></li><li><a class="syn-name" href="#v-parse-config">parse-config</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">parse-config</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-ConfigError" title="ConfigError">ConfigError</a> effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-Config" title="Config">Config</a>))</code></li><li><a class="syn-name" href="#v-read-config-bytes">read-config-bytes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">read-config-bytes</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-ConfigError" title="ConfigError">ConfigError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Config">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Config</strong></code><span class="doc-sig-links"><a href="#t-Config" title="Permalink">#</a><a href="/packages/stdlib/effect/io/source/#L33" title="View source at line 33">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Config"><code><strong class="tok-constructor">Config</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-Config" title="Config">Config</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-ConfigError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ConfigError</strong></code><span class="doc-sig-links"><a href="#t-ConfigError" title="Permalink">#</a><a href="/packages/stdlib/effect/io/source/#L29" title="View source at line 29">Source</a></span></div>
<div class="doc-body">

The worked vocabulary of the sequencing chapter's `loadConfig`
sketch (runtime capabilities, effects and sequencing
specification), provided over the filesystem like Effect.Fs's
operations. A `Path` (Data.Path) names bytes to read;
`read-config-bytes` performs the read under the `[IO r]`
capability and reports a missing or unreadable file as a
`ConfigError`. `parse-config` is pure over the read bytes: the
bootstrap's config document is the payload, and an empty
document is not a config.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-BadConfig"><code><strong class="tok-constructor">BadConfig</strong> :: effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-ConfigError" title="ConfigError">ConfigError</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Path">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Path</strong></code><span class="doc-sig-links"><a href="#t-Path" title="Permalink">#</a><a href="/packages/stdlib/data/path/source/#L47" title="View source at line 47">Source</a></span></div>
<div class="doc-body">

The path text (POSIX; UTF-8 at the boundary).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Path"><code><strong class="tok-constructor">Path</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a>)</code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-parse-config">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">parse-config</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-ConfigError" title="ConfigError">ConfigError</a> effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-Config" title="Config">Config</a>))</code><span class="doc-sig-links"><a href="#v-parse-config" title="Permalink">#</a><a href="/packages/stdlib/effect/io/source/#L40" title="View source at line 40">Source</a></span></div>
</article>

<article class="doc-entry" id="v-read-config-bytes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">read-config-bytes</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/io.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/io/#t-ConfigError" title="ConfigError">ConfigError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-read-config-bytes" title="Permalink">#</a><a href="/packages/stdlib/effect/io/source/#L35" title="View source at line 35">Source</a></span></div>
</article>
