# prim/sys/windows

Windows UCRT/MSVCRT filesystem calls, in Cinch.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import prim/sys/windows</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prim/sys/windows/source/">View source</a><a href="/packages/search/?q=%2Bprim/sys/windows">Search module</a><a href="/reference-sources/prim/sys/windows.cinch" download="prim/sys/windows.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Prim.Sys.Windows: Windows UCRT/MSVCRT filesystem calls, in Cinch.

Binds the standard Windows C runtime file descriptor layer (`_open`,
`_creat`, `_read`, `_write`, `_close`, `_lseeki64`, `rename`, `_mkdir`,
`_unlink`, `_commit`, `_fstat64`, `_getpid`, `_errno`) via `foreign import ccall`.
Opens in binary mode (`_O_BINARY = 0x8000`) so byte streams are never
altered by CRLF translation.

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

foreign import ccall "_open" c-open: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "_creat" c-creat: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "_read" c-read: forall r. I64 -> I64 -> I64 -> [IO r] I64
foreign import ccall "_write" c-write: forall r. I64 -> I64 -> I64 -> [IO r] I64
foreign import ccall "_close" c-close: forall r. I64 -> [IO r] I64
foreign import ccall "_lseeki64" c-lseek: forall r. I64 -> I64 -> I64 -> [IO r] I64
foreign import ccall "rename" c-rename: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "_mkdir" c-mkdir: forall r. I64 -> [IO r] I64
foreign import ccall "_unlink" c-unlink: forall r. I64 -> [IO r] I64
foreign import ccall "_commit" c-commit: forall r. I64 -> [IO r] I64
foreign import ccall "_fstat64" c-fstat: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "_getpid" c-getpid: forall r. [IO r] I64
foreign import ccall "_errno" c-errno-slot: forall r. [IO r] I64

prim load-i32: I64 -> I32
  unsafe llvm {
    %p = inttoptr i64 %0 to ptr
    %v = load i32, ptr %p, align 4
    ret i32 %v
  }

`_O_RDONLY | _O_BINARY` (0x0000 | 0x8000).
sys-o-rdonly: I64
sys-o-rdonly = 32768

sys-seek-set: I64
sys-seek-set = 0

sys-seek-end: I64
sys-seek-end = 2

`_S_IREAD | _S_IWRITE` (0x0100 | 0x0080 = 384).
sys-create-mode: I64
sys-create-mode = 384

sys-errno: forall r. [IO r] I32
sys-errno = load-i32 (c-errno-slot)

Windows UCRT uses the same POSIX errno codes for ENOENT(2), EACCES(13),
EEXIST(17), ENOTDIR(20), EISDIR(21), EINVAL(22).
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
  let r = sys-held b (c-mkdir (bytes-data b)) in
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
  let r = c-commit fd in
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
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-SysError">SysError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code></li><li><a class="syn-name" href="#v-sys-close">sys-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-cpath">sys-cpath</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sys-create">sys-create</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-errno">sys-errno</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-errno</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>)</code></li><li><a class="syn-name" href="#v-sys-error-of">sys-error-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code></li><li><a class="syn-name" href="#v-sys-fstat-into">sys-fstat-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-fsync">sys-fsync</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-getpid">sys-getpid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code></li><li><a class="syn-name" href="#v-sys-lseek">sys-lseek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code></li><li><a class="syn-name" href="#v-sys-mkdir">sys-mkdir</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-o-rdonly">sys-o-rdonly</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-open-read">sys-open-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-read">sys-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li><li><a class="syn-name" href="#v-sys-rename">sys-rename</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-seek-end">sys-seek-end</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-seek-set">sys-seek-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-unlink">sys-unlink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-write">sys-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-SysError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code><span class="doc-sig-links"><a href="#t-SysError" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L24" title="View source at line 24">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SysNotFound"><code><strong class="tok-constructor">SysNotFound</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysPermissionDenied"><code><strong class="tok-constructor">SysPermissionDenied</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysAlreadyExists"><code><strong class="tok-constructor">SysAlreadyExists</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysNotADirectory"><code><strong class="tok-constructor">SysNotADirectory</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIsADirectory"><code><strong class="tok-constructor">SysIsADirectory</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysInvalidName"><code><strong class="tok-constructor">SysInvalidName</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIoError"><code><strong class="tok-constructor">SysIoError</strong> :: prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-sys-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-close" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L132" title="View source at line 132">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-cpath">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sys-cpath" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L88" title="View source at line 88">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-create">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-create" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L108" title="View source at line 108">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-errno">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-errno</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>)</code><span class="doc-sig-links"><a href="#v-sys-errno" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L68" title="View source at line 68">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-error-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code><span class="doc-sig-links"><a href="#v-sys-error-of" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L73" title="View source at line 73">Source</a></span></div>
<div class="doc-body">

Windows UCRT uses the same POSIX errno codes for ENOENT(2), EACCES(13),
EEXIST(17), ENOTDIR(20), EISDIR(21), EINVAL(22).

</div>
</article>

<article class="doc-entry" id="v-sys-fstat-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-fstat-into" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L178" title="View source at line 178">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-fsync">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-fsync" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L171" title="View source at line 171">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-getpid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code><span class="doc-sig-links"><a href="#v-sys-getpid" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L185" title="View source at line 185">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-lseek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code><span class="doc-sig-links"><a href="#v-sys-lseek" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L139" title="View source at line 139">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-mkdir">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-mkdir" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L155" title="View source at line 155">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-o-rdonly">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-o-rdonly" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L55" title="View source at line 55">Source</a></span></div>
<div class="doc-body">

`_O_RDONLY | _O_BINARY` (0x0000 | 0x8000).

</div>
</article>

<article class="doc-entry" id="v-sys-open-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-open-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L100" title="View source at line 100">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L116" title="View source at line 116">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-rename">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-rename" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L146" title="View source at line 146">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-end">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-end" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L61" title="View source at line 61">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-set" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L58" title="View source at line 58">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-unlink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-unlink" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L163" title="View source at line 163">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/windows.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-write" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/windows/source/#L124" title="View source at line 124">Source</a></span></div>
</article>
