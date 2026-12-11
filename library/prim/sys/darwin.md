# prim/sys/darwin

The Darwin half of the syscall layer: libSystem calls bound with foreign import ccall (open, read, write, close, lseek, fstat, mkdir, unlink, rename, fsync, getpid), with the -1 result mapped to a named error read from the thread error slot.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import prim/sys/darwin</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prim/sys/darwin/source/">View source</a><a href="/packages/search/?q=%2Bprim/sys/darwin">Search module</a><a href="/reference-sources/prim/sys/darwin.cinch" download="prim/sys/darwin.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Prim.Sys.Darwin: the Darwin filesystem calls, in Cinch.

This module is the Darwin half of the syscall layer the design says
belongs in the language (design/base-as-a-package.md section 5, and the
user's direction that OS access becomes Cinch as the compiler is
bootstrapped). Every entry point here is a `libSystem` symbol bound with
`foreign import ccall`, so this OS needs no assembly at all: the
references it emits resolve to libSystem and the call is the C call.

Verified on macOS arm64: a program that imports this module creates a
file, writes eleven bytes, reads them back through lseek and read, and
gets `SysNotFound` for a path that does not exist.

# The error vocabulary

A `libSystem` call answers `-1` and sets the calling thread's error
slot. Every wrapper turns that into `Err` of `SysError`, whose
constructors `Effect.Fs` maps one for one onto its own named
vocabulary. The numbers are the POSIX six (2, 13, 17, 20, 21, 22) plus
the fallback, so the same mapping serves the Linux module: the two
modules name the same constructors and swap with one import line.

# What is deliberately not here, and why

* Variadic callees. Apple's arm64 ABI passes variadic arguments on the
  stack, and a `foreign import ccall` declaration has no `...`, so the
  third argument of `open` (the creation mode) or of `ioctl` (the
  winsize pointer) would land in a register the callee never reads.
  Creation therefore goes through `creat`, which is a fixed two
  argument call and is exactly `open` with
  `O_WRONLY | O_CREAT | O_TRUNC`, and the terminal control calls stay
  in the Rust runtime until a variadic import form exists.
* Struct layouts. `struct stat`, `struct dirent` and `struct
  sigaction` are data, not entry points. `sys-fstat-into` fills a
  caller's buffer and the caller that owns the layout reads the
  fields, which is the rule `crate::stack` already follows for the
  signal structs.
* Name resolution and process control. They are the next areas; this
  file is the filesystem's, and a module that declares only what one
  area needs keeps the audit local.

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

What the operating system said, named. The constructors are the
shared vocabulary `Effect.Fs` presents; its mapping is one for one.
data SysError
  | SysNotFound: SysError
  | SysPermissionDenied: SysError
  | SysAlreadyExists: SysError
  | SysNotADirectory: SysError
  | SysIsADirectory: SysError
  | SysInvalidName: SysError
  | SysIoError: SysError

The `libSystem` symbols. A pointer crosses as a word (the address
`bytes-data` answers), and a descriptor, a count and a return value
are words too, so the whole surface is `I64` and no C type is named.
The rows are `{IO r}` because that is what the callers hold; the
effects a C call can have are not this module's to describe.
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
foreign import ccall "__error" c-errno-slot: forall r. [IO r] I64

A 32 bit load through an address for the thread-local error slot.
prim load-i32: I64 -> I32
  unsafe llvm {
    %p = inttoptr i64 %0 to ptr
    %v = load i32, ptr %p, align 4
    ret i32 %v
  }

`O_RDONLY`: read only, fixed by the ABI.
sys-o-rdonly: I64
sys-o-rdonly = 0

`SEEK_SET`: an offset from the start.
sys-seek-set: I64
sys-seek-set = 0

`SEEK_END`: an offset from the end.
sys-seek-end: I64
sys-seek-end = 2

The mode `creat` gives a fresh file: 0o666 (438). The process's umask
narrows it, which is the rule every creating call follows.
sys-create-mode: I64
sys-create-mode = 438

The error number the last failed call left, read through the address
`__error` answers. It has to be read immediately after the call that
failed: nothing in this module calls another system function in
between.
sys-errno: forall r. [IO r] I32
sys-errno = load-i32 (c-errno-slot)

The error number as the named vocabulary. The six numbers are fixed
by POSIX and identical on Linux; anything else is `SysIoError`.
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

`s` as a C string: a fresh buffer one byte longer than the text, the
bytes copied in, the last byte zero. The buffer's address is what a
call takes, and it stays valid while the handle is live.
sys-cpath: String -> Bytes
sys-cpath s =
  let src = string-to-bytes s in
  let out = bytes-new (bytes-len src + 1) in
  let copied = bytes-copy-range out src 0 0 (bytes-len src) in
  case bytes-set out (bytes-len src) 0 of
    _ -> out

`x`, holding a reference to `b` until `x` has been computed. A call
that takes `bytes-data b` is written `sys-held b (call ...)`: the
reference `bytes-data` borrows is released on its return, so without
this later use of `b` the buffer (when that was its last use) would
be freed before the call read or wrote through the address. The read
of `bytes-len` is what keeps it, not the parameter alone (with a body
of just `x` the buffer is freed before the call): the optimizer folds
a `case` only on a known constructor or a constant-foldable
primitive (`seed/src/core.rs`, the driver's `node`), and the
length of a runtime buffer is neither.
`a_buffer_handed_to_a_system_call_outlives_the_call` in
`seed/tests/reclamation.rs` fails if the hold is lost.
sys-held: forall a. Bytes -> a -> a
sys-held b x = case bytes-len b of
  _ -> x

Open `path` for reading: the descriptor.
sys-open-read: forall r. String -> [IO r] Result SysError I64
sys-open-read path =
  let b = sys-cpath path in
  let r = sys-held b (c-open (bytes-data b) sys-o-rdonly) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

Create or truncate `path` for writing: the descriptor. This is
`creat`, the fixed argument form of the creating open.
sys-create: forall r. String -> [IO r] Result SysError I64
sys-create path =
  let b = sys-cpath path in
  let r = sys-held b (c-creat (bytes-data b) sys-create-mode) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

Read up to `count` bytes of `fd` into `buf` at `at`: the count read,
which is 0 at the end of the stream. The kernel writes the bytes; the
address it writes to is the buffer's own.
sys-read: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-read fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  let r = sys-held buf (c-read fd addr count) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

Write up to `count` bytes of `buf` from `at` to `fd`: the count
written, which may be short (a caller that wants the whole buffer
written loops).
sys-write: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-write fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  let r = sys-held buf (c-write fd addr count) in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

Close `fd`.
sys-close: forall r. I64 -> [IO r] Result SysError Unit
sys-close fd =
  let r = c-close fd in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

Move `fd`'s offset: the new offset. `whence` is `sys-seek-set` or
`sys-seek-end`.
sys-lseek: forall r. I64 -> I64 -> I64 -> [IO r] Result SysError I64
sys-lseek fd off whence =
  let r = c-lseek fd off whence in
  case 0 <= r of
    True -> Ok r
    False -> Err (sys-error-of (sys-errno))

Rename `from` onto `dst`, atomically (POSIX `rename`: the target sees
the whole old or the whole new content, never a partial).
sys-rename: forall r. String -> String -> [IO r] Result SysError Unit
sys-rename from dst =
  let f = sys-cpath from in
  let t = sys-cpath dst in
  let r = sys-held f (sys-held t (c-rename (bytes-data f) (bytes-data t))) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

Create the directory `path`. One level only: a missing parent is the
OS's own refusal, and `mkdir -p` is a caller's walk.
sys-mkdir: forall r. String -> I64 -> [IO r] Result SysError Unit
sys-mkdir path mode =
  let b = sys-cpath path in
  let r = sys-held b (c-mkdir (bytes-data b) mode) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

Remove the name `path`. This is `unlink`, so a directory answers the
OS's refusal; removing one is the separate directory call.
sys-unlink: forall r. String -> [IO r] Result SysError Unit
sys-unlink path =
  let b = sys-cpath path in
  let r = sys-held b (c-unlink (bytes-data b)) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

Flush `fd` to the storage device.
sys-fsync: forall r. I64 -> [IO r] Result SysError Unit
sys-fsync fd =
  let r = c-fsync fd in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

Fill `buf` with the raw `struct stat` of `fd`. The layout belongs to
the caller that reads the fields out of it.
sys-fstat-into: forall r. I64 -> Bytes -> [IO r] Result SysError Unit
sys-fstat-into fd buf =
  let r = sys-held buf (c-fstat fd (bytes-data buf)) in
  case 0 <= r of
    True -> Ok ()
    False -> Err (sys-error-of (sys-errno))

This process's own id.
sys-getpid: forall r. [IO r] I64
sys-getpid = c-getpid

</details>

<details class="doc-synopsis"><summary>Synopsis (19 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-SysError">SysError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code></li><li><a class="syn-name" href="#v-sys-close">sys-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-cpath">sys-cpath</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sys-create">sys-create</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-errno">sys-errno</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-errno</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>)</code></li><li><a class="syn-name" href="#v-sys-error-of">sys-error-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code></li><li><a class="syn-name" href="#v-sys-fstat-into">sys-fstat-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-fsync">sys-fsync</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-getpid">sys-getpid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code></li><li><a class="syn-name" href="#v-sys-lseek">sys-lseek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code></li><li><a class="syn-name" href="#v-sys-mkdir">sys-mkdir</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-o-rdonly">sys-o-rdonly</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-open-read">sys-open-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-read">sys-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li><li><a class="syn-name" href="#v-sys-rename">sys-rename</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-seek-end">sys-seek-end</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-seek-set">sys-seek-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-unlink">sys-unlink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-write">sys-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-SysError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code><span class="doc-sig-links"><a href="#t-SysError" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L59" title="View source at line 59">Source</a></span></div>
<div class="doc-body">

What the operating system said, named. The constructors are the
shared vocabulary `Effect.Fs` presents; its mapping is one for one.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SysNotFound"><code><strong class="tok-constructor">SysNotFound</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysPermissionDenied"><code><strong class="tok-constructor">SysPermissionDenied</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysAlreadyExists"><code><strong class="tok-constructor">SysAlreadyExists</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysNotADirectory"><code><strong class="tok-constructor">SysNotADirectory</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIsADirectory"><code><strong class="tok-constructor">SysIsADirectory</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysInvalidName"><code><strong class="tok-constructor">SysInvalidName</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIoError"><code><strong class="tok-constructor">SysIoError</strong> :: prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-sys-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-close" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L205" title="View source at line 205">Source</a></span></div>
<div class="doc-body">

Close `fd`.

</div>
</article>

<article class="doc-entry" id="v-sys-cpath">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sys-cpath" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L139" title="View source at line 139">Source</a></span></div>
<div class="doc-body">

`s` as a C string: a fresh buffer one byte longer than the text, the
bytes copied in, the last byte zero. The buffer's address is what a
call takes, and it stays valid while the handle is live.

</div>
</article>

<article class="doc-entry" id="v-sys-create">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-create" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L174" title="View source at line 174">Source</a></span></div>
<div class="doc-body">

Create or truncate `path` for writing: the descriptor. This is
`creat`, the fixed argument form of the creating open.

</div>
</article>

<article class="doc-entry" id="v-sys-errno">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-errno</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>)</code><span class="doc-sig-links"><a href="#v-sys-errno" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L116" title="View source at line 116">Source</a></span></div>
<div class="doc-body">

The error number the last failed call left, read through the address
`__error` answers. It has to be read immediately after the call that
failed: nothing in this module calls another system function in
between.

</div>
</article>

<article class="doc-entry" id="v-sys-error-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code><span class="doc-sig-links"><a href="#v-sys-error-of" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L121" title="View source at line 121">Source</a></span></div>
<div class="doc-body">

The error number as the named vocabulary. The six numbers are fixed
by POSIX and identical on Linux; anything else is `SysIoError`.

</div>
</article>

<article class="doc-entry" id="v-sys-fstat-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-fstat-into" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L262" title="View source at line 262">Source</a></span></div>
<div class="doc-body">

Fill `buf` with the raw `struct stat` of `fd`. The layout belongs to
the caller that reads the fields out of it.

</div>
</article>

<article class="doc-entry" id="v-sys-fsync">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-fsync" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L253" title="View source at line 253">Source</a></span></div>
<div class="doc-body">

Flush `fd` to the storage device.

</div>
</article>

<article class="doc-entry" id="v-sys-getpid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code><span class="doc-sig-links"><a href="#v-sys-getpid" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L270" title="View source at line 270">Source</a></span></div>
<div class="doc-body">

This process's own id.

</div>
</article>

<article class="doc-entry" id="v-sys-lseek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code><span class="doc-sig-links"><a href="#v-sys-lseek" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L214" title="View source at line 214">Source</a></span></div>
<div class="doc-body">

Move `fd`'s offset: the new offset. `whence` is `sys-seek-set` or
`sys-seek-end`.

</div>
</article>

<article class="doc-entry" id="v-sys-mkdir">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-mkdir" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L234" title="View source at line 234">Source</a></span></div>
<div class="doc-body">

Create the directory `path`. One level only: a missing parent is the
OS's own refusal, and `mkdir -p` is a caller's walk.

</div>
</article>

<article class="doc-entry" id="v-sys-o-rdonly">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-o-rdonly" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L96" title="View source at line 96">Source</a></span></div>
<div class="doc-body">

`O_RDONLY`: read only, fixed by the ABI.

</div>
</article>

<article class="doc-entry" id="v-sys-open-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-open-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L164" title="View source at line 164">Source</a></span></div>
<div class="doc-body">

Open `path` for reading: the descriptor.

</div>
</article>

<article class="doc-entry" id="v-sys-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L185" title="View source at line 185">Source</a></span></div>
<div class="doc-body">

Read up to `count` bytes of `fd` into `buf` at `at`: the count read,
which is 0 at the end of the stream. The kernel writes the bytes; the
address it writes to is the buffer's own.

</div>
</article>

<article class="doc-entry" id="v-sys-rename">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-rename" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L223" title="View source at line 223">Source</a></span></div>
<div class="doc-body">

Rename `from` onto `dst`, atomically (POSIX `rename`: the target sees
the whole old or the whole new content, never a partial).

</div>
</article>

<article class="doc-entry" id="v-sys-seek-end">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-end" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L104" title="View source at line 104">Source</a></span></div>
<div class="doc-body">

`SEEK_END`: an offset from the end.

</div>
</article>

<article class="doc-entry" id="v-sys-seek-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-set" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L100" title="View source at line 100">Source</a></span></div>
<div class="doc-body">

`SEEK_SET`: an offset from the start.

</div>
</article>

<article class="doc-entry" id="v-sys-unlink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-unlink" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L244" title="View source at line 244">Source</a></span></div>
<div class="doc-body">

Remove the name `path`. This is `unlink`, so a directory answers the
OS's refusal; removing one is the separate directory call.

</div>
</article>

<article class="doc-entry" id="v-sys-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/darwin.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-write" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/darwin/source/#L196" title="View source at line 196">Source</a></span></div>
<div class="doc-body">

Write up to `count` bytes of `buf` from `at` to `fd`: the count
written, which may be short (a caller that wants the whole buffer
written loops).

</div>
</article>
