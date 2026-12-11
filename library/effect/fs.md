# effect/fs

Filesystem reads/writes, directory and metadata operations, with Path values and named Result errors.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/fs</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/fs/source/">View source</a><a href="/packages/search/?q=%2Beffect/fs">Search module</a><a href="/reference-sources/effect/fs.cinch" download="effect/fs.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/path](data/path.md), [data/result](data/result.md), [data/string](data/string.md), [prim/sys](prim/sys.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Fs: the filesystem capability (P34, the platform layer).

The operations read, write, list, stat and atomically rename
filesystem bytes, under `[IO r]` in the mold of the
runtime's `IO r` operations (decision D45: the filesystem is
consulted at runtime through the capability, never ambient at
compile time; a `stage` body cannot reach it, see Effect.Clock's
header). Paths are `Data.Path` values; content is `Bytes`; every
failure is a NAMED `FsError` value in a `Result` (the house style:
`Text.Parse`'s named vocabulary shape), never a fault.

Read and write issue their calls in Cinch through `Prim.Sys`, the
facade over the platform layer: on a Darwin target it re-exports
`Prim.Sys.Darwin`, which binds `open`/`creat`/`read`/`write`/`close`/
`lseek` with `foreign import ccall`, and on a Linux target it
re-exports `Prim.Sys.Linux`, which carries the same entry points as
`prim` bodies that issue `syscall`. Both answer the same `SysError`
constructors, which map one for one onto the named constructors below
(`NotFound` ... `IoError`). The import line here is the same for every
target: the selection is the compile target's, made in the facade.

The remaining operations (atomic rename, metadata, the directory
listing) still cross through the runtime's `cinch_fs_*` word buffers
(`seed/runtime/src/platform.rs`, the plain `foreign import ccall`
machinery): machine scalars only, so paths and content cross through
word buffers filled and drained one byte at a time below. The error
codes those words return map onto the same named constructors, so the
two routes present one vocabulary.

Named refusals (boundaries this module deliberately does not
cross):
  non-atomic write: `fs-write` creates or truncates and is NOT
    atomic; atomic replacement is write-then-`fs-rename` (the probe
    in seed/tests/platform.rs exercises exactly that);
  partial reads: `fs-read` reads the whole file or fails (there is
    no streaming reader in the bootstrap slice);
  permissions beyond the OS's own: the error vocabulary reports
    what the OS said and nothing is widened;
  recursive listing or deletion: `fs-list` names one directory's
    entries (sorted ascending for determinism), and nothing removes
    files;
  symlinks: the OS resolves them at the call (`fs-metadata` reports
    the target's kind).

Module scheme (design/base-library.md): `Effect.*` is the effect
system's vocabulary.

import algebra/arithmetic
import data/bytes
import data/list
import data/machine
import data/nat
import data/option
import data/path
import data/result
import data/string
import prim/sys
import relation/eq
import relation/ord

export FsError, NotFound, PermissionDenied, AlreadyExists, NotADirectory, IsADirectory, InvalidName, IoError
export FileKind, FileIsFile, FileIsDirectory, FileIsOther
export FileMeta, file-meta-kind, file-meta-size
export fs-read, fs-write, fs-list, fs-metadata, fs-rename


What went wrong, named (the `std::io::ErrorKind` vocabulary the
runtime maps its codes from).
data FsError
  | NotFound: FsError
  | PermissionDenied: FsError
  | AlreadyExists: FsError
  | NotADirectory: FsError
  | IsADirectory: FsError
  | InvalidName: FsError
  | IoError: FsError

What a path names.
data FileKind
  | FileIsFile: FileKind
  | FileIsDirectory: FileKind
  | FileIsOther: FileKind

A file's metadata: its kind and its size in bytes.
data FileMeta
  | FileMeta: FileKind -> U64 -> FileMeta

file-meta-kind: FileMeta -> FileKind
file-meta-kind m = case m of
  FileMeta k _ -> k

file-meta-size: FileMeta -> U64
file-meta-size m = case m of
  FileMeta _ n -> n

The word-buffer bridge (private: the platform ABI's shape, not
the filesystem's vocabulary). All words are `I64` machine words;
a negative result is the negated error code.
foreign import ccall "cinch_buf_new" buf-new: forall r. [IO r] I64
foreign import ccall "cinch_buf_free" buf-free: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_buf_push" buf-push: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_buf_len" buf-len: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_buf_get" buf-get: forall r. I64 -> I64 -> [IO r] I64

The filesystem words still provided by the runtime: metadata, the
directory listing and the atomic rename. Read and write go through
`Prim.Sys`, which issues the calls themselves in Cinch.
foreign import ccall "cinch_fs_rename" raw-fs-rename: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_fs_meta_kind" raw-fs-meta-kind: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_fs_meta_size" raw-fs-meta-size: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_fs_dir_open" raw-fs-dir-open: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_fs_dir_next" raw-fs-dir-next: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_fs_dir_close" raw-fs-dir-close: forall r. I64 -> [IO r] I64

Fill a fresh word buffer from a `Bytes` value (byte at a time:
the boundary is machine scalars). `i` walks the buffer, so each
read is in bounds.
buf-from-bytes: forall r. Bytes -> [IO r] I64
buf-from-bytes b = buf-fill (buf-new) b 0

buf-fill: forall r. I64 -> Bytes -> Nat -> [IO r] I64
buf-fill h b i = case i < bytes-len b of
  False -> h
  True -> case buf-push h (nat-to-i64 (bytes-get b i)) of
    _ -> buf-fill h b (i + 1)

A word buffer's contents as a fresh `Bytes` value, or `None` when
the runtime answers the handle (`buf-len`) or a byte of it
(`buf-get`) with its negated error code; the callers report that as
`IoError`.
buf-to-bytes: forall r. I64 -> [IO r] Option Bytes
buf-to-bytes h =
  let n = buf-len h in
  case 0 <= n of
    True -> buf-copy (bytes-new (nat-from-i64 n)) h 0
    False -> None

Each byte read back is `0..=255` or a negated error code.
buf-copy: forall r. Bytes -> I64 -> Nat -> [IO r] Option Bytes
buf-copy b h i = case i < bytes-len b of
  False -> Some b
  True ->
    let v = buf-get h (nat-to-i64 i) in
    case 0 <= v && v <= 255 of
      True -> case bytes-set b i (nat-from-i64 v) of
        _ -> buf-copy b h (i + 1)
      False -> None

A path's bytes as a fresh word buffer.
path-buf: forall r. Path -> [IO r] I64
path-buf p = buf-from-bytes (string-to-bytes (path-to-string p))

The negated error code as the named vocabulary.
fs-error-code: I64 -> FsError
fs-error-code c = case c of
  -1 -> NotFound
  -2 -> PermissionDenied
  -3 -> AlreadyExists
  -4 -> NotADirectory
  -5 -> IsADirectory
  -6 -> InvalidName
  _ -> IoError

The syscall layer's vocabulary as this home's. The constructors are
the same in the Darwin and the Linux module, so the import above is
the only line that changes with the platform.
fs-error-of-sys: SysError -> FsError
fs-error-of-sys e = case e of
  SysNotFound -> NotFound
  SysPermissionDenied -> PermissionDenied
  SysAlreadyExists -> AlreadyExists
  SysNotADirectory -> NotADirectory
  SysIsADirectory -> IsADirectory
  SysInvalidName -> InvalidName
  SysIoError -> IoError

The whole file at `p`, or the named error (missing paths report
`NotFound`).

The calls are `Prim.Sys`'s: open, the size from `lseek`, one buffer
that large, then a read loop to the buffer's end, then close. The
size is the file's length when the read starts, so a file that grows
while it is being read is read to that length; a file that shrank is
read a second time at its new length, so the answer is exactly what
the kernel produced either way.
fs-read: forall r. Path -> [IO r] Result FsError Bytes
fs-read p =
  case sys-open-read (path-to-string p) of
    Err e -> Err (fs-error-of-sys e)
    Ok fd -> case file-bytes fd of
      r -> case sys-close fd of
        _ -> r

file-bytes: forall r. I64 -> [IO r] Result FsError Bytes
file-bytes fd = case sys-lseek fd 0 sys-seek-end of
  Err e -> Err (fs-error-of-sys e)
  Ok size -> case bytes-of size of
    None -> Err IoError
    Some buf -> case rewind fd of
      Err e -> Err e
      Ok _ -> case read-fill fd buf 0 of
        Err e -> Err e
        Ok got -> case got == size of
          True -> Ok buf
          False -> case rewind fd of
            Err e -> Err e
            Ok _ -> case bytes-of got of
              None -> Err IoError
              Some smaller -> case read-fill fd smaller 0 of
                Err e -> Err e
                Ok _ -> Ok smaller

A fresh buffer of `n` bytes, or `None` for a negative length (which
is a descriptor answer this home reports as `IoError`).
bytes-of: I64 -> Option Bytes
bytes-of n = case 0 <= n of
  True -> Some (bytes-new (nat-from-i64 n))
  False -> None

Back to the start of the file.
rewind: forall r. I64 -> [IO r] Result FsError Unit
rewind fd = case sys-lseek fd 0 sys-seek-set of
  Err e -> Err (fs-error-of-sys e)
  Ok _ -> Ok ()

Fill `buf` from `i` to its end, answering how far the reads got.
Termination rests on `read` returning at most the requested count,
which is the kernel's contract, not a checked fact here.
#[diverges]
read-fill: forall r. I64 -> Bytes -> I64 -> [IO r] Result FsError I64
read-fill fd buf i =
  let len = nat-to-i64 (bytes-len buf) in
  case i < len of
    False -> Ok i
    True -> case sys-read fd buf i (wrapping-sub-i64 len i) of
      Err e -> Err (fs-error-of-sys e)
      Ok 0 -> Ok i
      Ok n -> read-fill fd buf (wrapping-add-i64 i n)

Write `content` to `p`, creating or truncating it (NOT atomic;
atomic replacement is `fs-rename`). The calls are `Prim.Sys`'s:
`creat` (the fixed argument form of the creating open), a write loop
(a write may be short), then close.
fs-write: forall r. Path -> Bytes -> [IO r] Result FsError Unit
fs-write p content =
  case sys-create (path-to-string p) of
    Err e -> Err (fs-error-of-sys e)
    Ok fd -> case write-fill fd content 0 of
      r -> case sys-close fd of
        _ -> r

#[diverges]
write-fill: forall r. I64 -> Bytes -> I64 -> [IO r] Result FsError Unit
write-fill fd buf i =
  let len = nat-to-i64 (bytes-len buf) in
  case i < len of
    False -> Ok ()
    True -> case sys-write fd buf i (wrapping-sub-i64 len i) of
      Err e -> Err (fs-error-of-sys e)
      Ok 0 -> Err IoError
      Ok n -> write-fill fd buf (wrapping-add-i64 i n)

Atomically rename `from` to `to` (POSIX `rename`: the target sees
the whole old or the whole new content, never a partial).
fs-rename: forall r. Path -> Path -> [IO r] Result FsError Unit
fs-rename src dst =
  let fh = path-buf src in
  let th = path-buf dst in
  case raw-fs-rename fh th of
    0 -> case buf-free fh of
      _ -> case buf-free th of
        _ -> Ok ()
    c -> case buf-free fh of
      _ -> case buf-free th of
        _ -> Err (fs-error-code c)

The kind and size of what `p` names.
fs-metadata: forall r. Path -> [IO r] Result FsError FileMeta
fs-metadata p =
  let ph = path-buf p in
  case raw-fs-meta-kind ph of
    k -> case fs-kind k of
      Some kind -> case raw-fs-meta-size ph of
        -- An `Ord` test, so the branch knows `s >= 0` for the size's
        -- conversion (a negative word is the negated error code).
        s -> case s >= 0 of
          True -> case buf-free ph of
            _ -> Ok (FileMeta kind (wrapping-i64-to-u64 s))
          False -> case buf-free ph of
            _ -> Err (fs-error-code s)
      None -> case buf-free ph of
        _ -> Err (fs-error-code k)

fs-kind: I64 -> Option FileKind
fs-kind k = case k of
  0 -> Some FileIsFile
  1 -> Some FileIsDirectory
  2 -> Some FileIsOther
  _ -> None

The names in the directory `p`, sorted ascending (the OS listing
order is not specified; the sorted listing is this home's
observable order).
fs-list: forall r. Path -> [IO r] Result FsError (List String)
fs-list p =
  let ph = path-buf p in
  case raw-fs-dir-open ph of
    dh -> case gt-i64 dh 0 of
      True -> case buf-free ph of
        _ -> dir-names dh (buf-new) Nil
      False -> case buf-free ph of
        _ -> Err (fs-error-code dh)

#[diverges]
dir-names: forall r. I64 -> I64 -> List String -> [IO r] Result FsError (List String)
dir-names dh out acc = case raw-fs-dir-next dh out of
  1 -> case buf-to-bytes out of
    None -> case raw-fs-dir-close dh of
      _ -> case buf-free out of
        _ -> Err IoError
    Some bs -> case string-from-bytes bs of
      Some s -> dir-names dh out (insert-name s acc)
      None -> case raw-fs-dir-close dh of
        _ -> case buf-free out of
          _ -> Err InvalidName
  0 -> case raw-fs-dir-close dh of
    _ -> case buf-free out of
      _ -> Ok acc
  c -> case raw-fs-dir-close dh of
    _ -> case buf-free out of
      _ -> Err (fs-error-code c)

Insertion into the ascending listing.
insert-name: String -> List String -> List String
insert-name x xs = case xs of
  Nil -> Cons x Nil
  Cons y ys -> case x <= y of
    True -> Cons x (Cons y ys)
    False -> Cons y (insert-name x ys)

</details>

<details class="doc-synopsis" open><summary>Synopsis (10 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-FileKind">FileKind</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">FileKind</strong></code></li><li><a class="syn-name" href="#t-FileMeta">FileMeta</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">FileMeta</strong></code></li><li><a class="syn-name" href="#t-FsError">FsError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">FsError</strong></code></li><li><a class="syn-name" href="#v-file-meta-kind">file-meta-kind</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">file-meta-kind</strong> :: (effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a> -&gt; effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileKind" title="FileKind">FileKind</a>)</code></li><li><a class="syn-name" href="#v-file-meta-size">file-meta-size</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">file-meta-size</strong> :: (effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code></li><li><a class="syn-name" href="#v-fs-list">fs-list</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fs-list</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)))</code></li><li><a class="syn-name" href="#v-fs-metadata">fs-metadata</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fs-metadata</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a>))</code></li><li><a class="syn-name" href="#v-fs-read">fs-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fs-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code></li><li><a class="syn-name" href="#v-fs-rename">fs-rename</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fs-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-fs-write">fs-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">fs-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-FileKind">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">FileKind</strong></code><span class="doc-sig-links"><a href="#t-FileKind" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L79" title="View source at line 79">Source</a></span></div>
<div class="doc-body">

What a path names.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-FileIsFile"><code><strong class="tok-constructor">FileIsFile</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileKind" title="FileKind">FileKind</a></code></li><li id="k-FileIsDirectory"><code><strong class="tok-constructor">FileIsDirectory</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileKind" title="FileKind">FileKind</a></code></li><li id="k-FileIsOther"><code><strong class="tok-constructor">FileIsOther</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileKind" title="FileKind">FileKind</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-FileMeta">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">FileMeta</strong></code><span class="doc-sig-links"><a href="#t-FileMeta" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L85" title="View source at line 85">Source</a></span></div>
<div class="doc-body">

A file's metadata: its kind and its size in bytes.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-FileMeta"><code><strong class="tok-constructor">FileMeta</strong> :: (effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileKind" title="FileKind">FileKind</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a>))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-FsError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">FsError</strong></code><span class="doc-sig-links"><a href="#t-FsError" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L69" title="View source at line 69">Source</a></span></div>
<div class="doc-body">

What went wrong, named (the `std::io::ErrorKind` vocabulary the
runtime maps its codes from).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-NotFound"><code><strong class="tok-constructor">NotFound</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li><li id="k-PermissionDenied"><code><strong class="tok-constructor">PermissionDenied</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li><li id="k-AlreadyExists"><code><strong class="tok-constructor">AlreadyExists</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li><li id="k-NotADirectory"><code><strong class="tok-constructor">NotADirectory</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li><li id="k-IsADirectory"><code><strong class="tok-constructor">IsADirectory</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li><li id="k-InvalidName"><code><strong class="tok-constructor">InvalidName</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li><li id="k-IoError"><code><strong class="tok-constructor">IoError</strong> :: effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-file-meta-kind">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">file-meta-kind</strong> :: (effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a> -&gt; effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileKind" title="FileKind">FileKind</a>)</code><span class="doc-sig-links"><a href="#v-file-meta-kind" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L88" title="View source at line 88">Source</a></span></div>
</article>

<article class="doc-entry" id="v-file-meta-size">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">file-meta-size</strong> :: (effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)</code><span class="doc-sig-links"><a href="#v-file-meta-size" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L92" title="View source at line 92">Source</a></span></div>
</article>

<article class="doc-entry" id="v-fs-list">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fs-list</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)))</code><span class="doc-sig-links"><a href="#v-fs-list" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L304" title="View source at line 304">Source</a></span></div>
<div class="doc-body">

The names in the directory `p`, sorted ascending (the OS listing
order is not specified; the sorted listing is this home's
observable order).

</div>
</article>

<article class="doc-entry" id="v-fs-metadata">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fs-metadata</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FileMeta" title="FileMeta">FileMeta</a>))</code><span class="doc-sig-links"><a href="#v-fs-metadata" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L278" title="View source at line 278">Source</a></span></div>
<div class="doc-body">

The kind and size of what `p` names.

</div>
</article>

<article class="doc-entry" id="v-fs-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fs-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))</code><span class="doc-sig-links"><a href="#v-fs-read" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L186" title="View source at line 186">Source</a></span></div>
<div class="doc-body">

The whole file at `p`, or the named error (missing paths report
`NotFound`).

The calls are `Prim.Sys`'s: open, the size from `lseek`, one buffer
that large, then a read loop to the buffer's end, then close. The
size is the file's length when the read starts, so a file that grows
while it is being read is read to that length; a file that shrank is
read a second time at its new length, so the answer is exactly what
the kernel produced either way.

</div>
</article>

<article class="doc-entry" id="v-fs-rename">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fs-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-fs-rename" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L265" title="View source at line 265">Source</a></span></div>
<div class="doc-body">

Atomically rename `from` to `to` (POSIX `rename`: the target sees
the whole old or the whole new content, never a partial).

</div>
</article>

<article class="doc-entry" id="v-fs-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">fs-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/fs.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/fs/#t-FsError" title="FsError">FsError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-fs-write" title="Permalink">#</a><a href="/packages/stdlib/effect/fs/source/#L244" title="View source at line 244">Source</a></span></div>
<div class="doc-body">

Write `content` to `p`, creating or truncating it (NOT atomic;
atomic replacement is `fs-rename`). The calls are `Prim.Sys`'s:
`creat` (the fixed argument form of the creating open), a write loop
(a write may be short), then close.

</div>
</article>
