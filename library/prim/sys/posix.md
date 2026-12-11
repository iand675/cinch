# prim/sys/posix

POSIX libc filesystem calls for BSDs, illumos, Solaris, and AIX.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import prim/sys/posix</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prim/sys/posix/source/">View source</a><a href="/packages/search/?q=%2Bprim/sys/posix">Search module</a><a href="/reference-sources/prim/sys/posix.cinch" download="prim/sys/posix.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Prim.Sys.Posix: POSIX libc filesystem calls for BSDs, illumos, Solaris, and AIX.

Covers `freebsd`, `openbsd`, `netbsd`, `dragonfly`, `illumos`, `solaris`,
and `aix`. All seven expose stable POSIX C library entry points (and OpenBSD
enforces calling through libc via `pinsyscalls`/`msyscall`, forbidding raw
userland `syscall` instructions).

Exports the exact same surface and `SysError` vocabulary as `Prim.Sys.Darwin`
and `Prim.Sys.Linux`, so `Prim.Sys` and `Effect.Fs` work identically across
every target in the matrix.

import algebra/arithmetic
import data/bytes
import data/machine
import data/nat
import data/result
import data/string

export SysError, SysNotFound, SysPermissionDenied, SysAlreadyExists
export SysNotADirectory, SysIsADirectory, SysInvalidName, SysIoError
export sys-error-of, sys-errno
export sys-cpath, sys-open-read, sys-create, sys-read, sys-write
export sys-close, sys-lseek, sys-seek-set, sys-seek-end, sys-o-rdonly
export sys-rename, sys-mkdir, sys-unlink, sys-fsync, sys-fstat-into
export sys-getpid

data SysError
  | SysNotFound: SysError
  | SysPermissionDenied: SysError
  | SysAlreadyExists: SysError
  | SysNotADirectory: SysError
  | SysIsADirectory: SysError
  | SysInvalidName: SysError
  | SysIoError: SysError

foreign import ccall "open" c-open: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "creat" c-creat: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "read" c-read: forall r. I64 -> I64 -> I64 -> [IO r] I64
foreign import ccall "write" c-write: forall r. I64 -> I64 -> I64 -> [IO r] I64
foreign import ccall "close" c-close: forall r. I64 -> [IO r] I64
foreign import ccall "lseek" c-lseek: forall r. I64 -> I64 -> I64 -> [IO r] I64
foreign import ccall "rename" c-rename: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "mkdir" c-mkdir: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "unlink" c-unlink: forall r. I64 -> [IO r] I64
foreign import ccall "fsync" c-fsync: forall r. I64 -> [IO r] I64
foreign import ccall "fstat" c-fstat: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "getpid" c-getpid: forall r. [IO r] I64

Thread-local errno accessor symbol per POSIX OS ABI:
  * FreeBSD, DragonFlyBSD: `__error`
  * OpenBSD, NetBSD:       `__errno`
  * illumos, Solaris:      `___errno`
  * AIX:                   `_Errno`
#[when(target/os == Freebsd)]
foreign import ccall "__error" c-errno-slot: forall r. [IO r] I64
#[when(target/os == Dragonfly)]
foreign import ccall "__error" c-errno-slot: forall r. [IO r] I64
#[when(target/os == Openbsd)]
foreign import ccall "__errno" c-errno-slot: forall r. [IO r] I64
#[when(target/os == Netbsd)]
foreign import ccall "__errno" c-errno-slot: forall r. [IO r] I64
#[when(target/os == Illumos)]
foreign import ccall "___errno" c-errno-slot: forall r. [IO r] I64
#[when(target/os == Solaris)]
foreign import ccall "___errno" c-errno-slot: forall r. [IO r] I64
#[when(target/os == Aix)]
foreign import ccall "_Errno" c-errno-slot: forall r. [IO r] I64
#[when(!(target/os == Freebsd) && !(target/os == Dragonfly) && !(target/os == Openbsd) && !(target/os == Netbsd) && !(target/os == Illumos) && !(target/os == Solaris) && !(target/os == Aix))]
c-errno-slot: forall r. [IO r] I64
#[when(!(target/os == Freebsd) && !(target/os == Dragonfly) && !(target/os == Openbsd) && !(target/os == Netbsd) && !(target/os == Illumos) && !(target/os == Solaris) && !(target/os == Aix))]
c-errno-slot = 0

prim load-i32: I64 -> I32
  unsafe llvm {
    %p = inttoptr i64 %0 to ptr
    %v = load i32, ptr %p, align 4
    ret i32 %v
  }

sys-o-rdonly: I64
sys-o-rdonly = 0

sys-seek-set: I64
sys-seek-set = 0

sys-seek-end: I64
sys-seek-end = 2

sys-create-mode: I64
sys-create-mode = 438

sys-errno: forall r. [IO r] I32
sys-errno =
  let slot = c-errno-slot in
  case slot == 0 of
    True -> 5
    False -> load-i32 slot

sys-error-of: I32 -> SysError
sys-error-of e = case e == 2 of
  True -> SysNotFound
  False -> case e == 13 of
    True -> SysPermissionDenied
    False -> case e == 17 of
      True -> SysAlreadyExists
      False -> case e == 20 of
        True -> SysNotADirectory
        False -> case e == 21 of
          True -> SysIsADirectory
          False -> case e == 22 of
            True -> SysInvalidName
            False -> SysIoError

sys-cpath: String -> Bytes
sys-cpath s =
  let src = string-to-bytes s in
  let out = bytes-new (bytes-len src + 1) in
  let copied = bytes-copy-range out src 0 0 (bytes-len src) in
  case bytes-set out (bytes-len src) 0 of
    _ -> out

sys-held: forall a. Bytes -> a -> a
sys-held b x = case bytes-len b of
  _ -> x

sys-open-read: forall r. String -> [IO r] Result SysError I64
sys-open-read path =
  let b = sys-cpath path in
  let r = sys-held b (c-open (bytes-data b) sys-o-rdonly) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

sys-create: forall r. String -> [IO r] Result SysError I64
sys-create path =
  let b = sys-cpath path in
  let r = sys-held b (c-creat (bytes-data b) sys-create-mode) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

sys-read: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-read fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  let r = sys-held buf (c-read fd addr count) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

sys-write: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-write fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  let r = sys-held buf (c-write fd addr count) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

sys-close: forall r. I64 -> [IO r] Result SysError Unit
sys-close fd =
  let r = c-close fd in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

sys-lseek: forall r. I64 -> I64 -> I64 -> [IO r] Result SysError I64
sys-lseek fd off whence =
  let r = c-lseek fd off whence in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

sys-rename: forall r. String -> String -> [IO r] Result SysError Unit
sys-rename from dst =
  let f = sys-cpath from in
  let t = sys-cpath dst in
  let r = sys-held f (sys-held t (c-rename (bytes-data f) (bytes-data t))) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

sys-mkdir: forall r. String -> I64 -> [IO r] Result SysError Unit
sys-mkdir path mode =
  let b = sys-cpath path in
  let r = sys-held b (c-mkdir (bytes-data b) mode) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

sys-unlink: forall r. String -> [IO r] Result SysError Unit
sys-unlink path =
  let b = sys-cpath path in
  let r = sys-held b (c-unlink (bytes-data b)) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

sys-fsync: forall r. I64 -> [IO r] Result SysError Unit
sys-fsync fd =
  let r = c-fsync fd in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

sys-fstat-into: forall r. I64 -> Bytes -> [IO r] Result SysError Unit
sys-fstat-into fd buf =
  let r = sys-held buf (c-fstat fd (bytes-data buf)) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

sys-getpid: forall r. [IO r] I64
sys-getpid = c-getpid

</details>

<details class="doc-synopsis"><summary>Synopsis (19 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-SysError">SysError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code></li><li><a class="syn-name" href="#v-sys-close">sys-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-cpath">sys-cpath</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sys-create">sys-create</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-errno">sys-errno</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-errno</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>)</code></li><li><a class="syn-name" href="#v-sys-error-of">sys-error-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code></li><li><a class="syn-name" href="#v-sys-fstat-into">sys-fstat-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-fsync">sys-fsync</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-getpid">sys-getpid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code></li><li><a class="syn-name" href="#v-sys-lseek">sys-lseek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code></li><li><a class="syn-name" href="#v-sys-mkdir">sys-mkdir</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-o-rdonly">sys-o-rdonly</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-open-read">sys-open-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-read">sys-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li><li><a class="syn-name" href="#v-sys-rename">sys-rename</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-seek-end">sys-seek-end</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-seek-set">sys-seek-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-unlink">sys-unlink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-write">sys-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-SysError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code><span class="doc-sig-links"><a href="#t-SysError" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L27" title="View source at line 27">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SysNotFound"><code><strong class="tok-constructor">SysNotFound</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysPermissionDenied"><code><strong class="tok-constructor">SysPermissionDenied</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysAlreadyExists"><code><strong class="tok-constructor">SysAlreadyExists</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysNotADirectory"><code><strong class="tok-constructor">SysNotADirectory</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIsADirectory"><code><strong class="tok-constructor">SysIsADirectory</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysInvalidName"><code><strong class="tok-constructor">SysInvalidName</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIoError"><code><strong class="tok-constructor">SysIoError</strong> :: prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-sys-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-close" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L158" title="View source at line 158">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-cpath">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sys-cpath" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L114" title="View source at line 114">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-create">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-create" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L134" title="View source at line 134">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-errno">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-errno</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>)</code><span class="doc-sig-links"><a href="#v-sys-errno" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L92" title="View source at line 92">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-error-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code><span class="doc-sig-links"><a href="#v-sys-error-of" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L99" title="View source at line 99">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-fstat-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-fstat-into" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L204" title="View source at line 204">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-fsync">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-fsync" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L197" title="View source at line 197">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-getpid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code><span class="doc-sig-links"><a href="#v-sys-getpid" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L211" title="View source at line 211">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-lseek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code><span class="doc-sig-links"><a href="#v-sys-lseek" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L165" title="View source at line 165">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-mkdir">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-mkdir" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L181" title="View source at line 181">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-o-rdonly">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-o-rdonly" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L80" title="View source at line 80">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-open-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-open-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L126" title="View source at line 126">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L142" title="View source at line 142">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-rename">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-rename" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L172" title="View source at line 172">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-end">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-end" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L86" title="View source at line 86">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-set" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L83" title="View source at line 83">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-unlink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-unlink" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L189" title="View source at line 189">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/posix.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-write" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/posix/source/#L150" title="View source at line 150">Source</a></span></div>
</article>
