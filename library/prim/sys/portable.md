# prim/sys/portable

The floor under Prim.Sys: the same entry names and the same named errors as the real backends, with every entry point answering Err SysIoError. It is what a target with no backend yet gets, and it keeps the prelude surface from being empty there.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import prim/sys/portable</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prim/sys/portable/source/">View source</a><a href="/packages/search/?q=%2Bprim/sys/portable">Search module</a><a href="/reference-sources/prim/sys/portable.cinch" download="prim/sys/portable.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Prim.Sys.Portable: the filesystem entry points on a target that has no
syscall backend of its own.

`Prim.Sys` selects `Prim.Sys.Darwin` on a Darwin target and
`Prim.Sys.Linux` on a Linux target. Every other target reaches this
module instead, and it answers the same names with the same types and
the same `SysError` constructors, so the facade's surface is the same
shape everywhere and `Effect.Fs` checks for every target.

Nothing here issues a call. Every entry point answers `Err SysIoError`,
which is the honest report for "this target has no filesystem layer in
this build": a program that asks for a file gets a named error, never a
wrong answer and never a link failure. The bodies are pure Cinch with
no `prim` and no `foreign import`, so this module needs no target
support at all, and it stays checkable on every profile.

A target that grows a real backend gets its own module beside Darwin's
and Linux's, and the facade selects it; this module stays the floor.

import algebra/arithmetic
import data/bytes
import data/machine
import data/nat
import data/result
import data/string

export SysError, SysNotFound, SysPermissionDenied, SysAlreadyExists
export SysNotADirectory, SysIsADirectory, SysInvalidName, SysIoError
export sys-error-of
export sys-open-read, sys-create, sys-read, sys-write, sys-close
export sys-lseek, sys-seek-set, sys-seek-end

What the operating system said, named. The same constructors as the
Darwin and the Linux modules, so a caller's mapping is written once.
data SysError
  | SysNotFound: SysError
  | SysPermissionDenied: SysError
  | SysAlreadyExists: SysError
  | SysNotADirectory: SysError
  | SysIsADirectory: SysError
  | SysInvalidName: SysError
  | SysIoError: SysError

There is no error slot to read and no number to map: every call this
module answers already failed at the boundary.
sys-error-of: I64 -> SysError
sys-error-of r = SysIoError

sys-seek-set: I64
sys-seek-set = 0

sys-seek-end: I64
sys-seek-end = 2

sys-open-read: forall r. String -> [IO r] Result SysError I64
sys-open-read path = Err SysIoError

sys-create: forall r. String -> [IO r] Result SysError I64
sys-create path = Err SysIoError

sys-read: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-read fd buf at count = Err SysIoError

sys-write: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-write fd buf at count = Err SysIoError

sys-close: forall r. I64 -> [IO r] Result SysError Unit
sys-close fd = Err SysIoError

sys-lseek: forall r. I64 -> I64 -> I64 -> [IO r] Result SysError I64
sys-lseek fd off whence = Err SysIoError

</details>

<details class="doc-synopsis" open><summary>Synopsis (10 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-SysError">SysError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code></li><li><a class="syn-name" href="#v-sys-close">sys-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-create">sys-create</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-error-of">sys-error-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code></li><li><a class="syn-name" href="#v-sys-lseek">sys-lseek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code></li><li><a class="syn-name" href="#v-sys-open-read">sys-open-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-read">sys-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li><li><a class="syn-name" href="#v-sys-seek-end">sys-seek-end</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-seek-set">sys-seek-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-write">sys-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-SysError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code><span class="doc-sig-links"><a href="#t-SysError" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L35" title="View source at line 35">Source</a></span></div>
<div class="doc-body">

What the operating system said, named. The same constructors as the
Darwin and the Linux modules, so a caller's mapping is written once.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SysNotFound"><code><strong class="tok-constructor">SysNotFound</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysPermissionDenied"><code><strong class="tok-constructor">SysPermissionDenied</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysAlreadyExists"><code><strong class="tok-constructor">SysAlreadyExists</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysNotADirectory"><code><strong class="tok-constructor">SysNotADirectory</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIsADirectory"><code><strong class="tok-constructor">SysIsADirectory</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysInvalidName"><code><strong class="tok-constructor">SysInvalidName</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIoError"><code><strong class="tok-constructor">SysIoError</strong> :: prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-sys-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-close" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L67" title="View source at line 67">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-create">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-create" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L58" title="View source at line 58">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-error-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code><span class="doc-sig-links"><a href="#v-sys-error-of" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L46" title="View source at line 46">Source</a></span></div>
<div class="doc-body">

There is no error slot to read and no number to map: every call this
module answers already failed at the boundary.

</div>
</article>

<article class="doc-entry" id="v-sys-lseek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code><span class="doc-sig-links"><a href="#v-sys-lseek" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L70" title="View source at line 70">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-open-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-open-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L55" title="View source at line 55">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L61" title="View source at line 61">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-end">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-end" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L52" title="View source at line 52">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-set" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L49" title="View source at line 49">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/portable.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-write" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/portable/source/#L64" title="View source at line 64">Source</a></span></div>
</article>
