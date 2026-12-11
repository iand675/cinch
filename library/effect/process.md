# effect/process

One-shot and live subprocesses, command arguments/environment additions, pipes, exit codes, and this process's arguments.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import effect/process</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/effect/process/source/">View source</a><a href="/packages/search/?q=%2Beffect/process">Search module</a><a href="/reference-sources/effect/process.cinch" download="effect/process.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/list](data/list.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [data/path](data/path.md), [data/result](data/result.md), [data/string](data/string.md), [relation/eq](relation/eq.md).

<details class="doc-notes"><summary>Module notes</summary>

Effect.Process: subprocesses over real pipes (P34, the platform
layer: the shape that drives `clang` and `lld`), one shot and live.

A `Command` names a program, its arguments and its environment
additions; `process-run` runs it with the given input on its stdin,
captures its stdout and reports its exit code, and `process-spawn`
starts a LIVE `Child` whose three stdio pipes the caller drives
(`child-write-stdin`, `child-close-stdin`, `child-read`,
`child-wait`, `child-close`), all under `[IO r]` in the
mold of the runtime's `IO r` operations (decision D45: subprocesses
run at runtime through the capability, never ambient at compile
time; a `stage` body reaches a subprocess only through staging's own
recorded `StageProcess` capability, and this home has no staging
path). Failures are NAMED `ProcessError` values in a `Result` (the
house style), never faults.

Two boundary conventions live here, both in
`seed/runtime/src/platform.rs`: the one-shot `cinch_proc_*`/
`cinch_buf_*` externs are plain `foreign import ccall` declarations
whose paths, arguments and output cross through runtime word buffers
one byte at a time (see Effect.Fs's bridge), while the live-child
`cinch.runtime.process*` units take `Bytes` words for the program,
the NUL-separated argument and environment words and every payload
(a long-lived child is a value stream, not a byte-at-a-time bridge).
Those units are pure at the boundary, as every `cinch.runtime.*`
intrinsic is; the `IO r` discipline lives in this module's wrappers,
exactly as the primitive-type home wraps `bytesNew`.

This module also closes the argv gap that made a real bootstrap tool
impossible: `cinch_argv_*` (`cinch_argv_init`, then
`cinch_argv_count`/`cinch_argv_get`) is THIS process's own command
line, captured by the generated entry glue BEFORE any program code
runs (the native `@main` of `seed/src/codegen.rs`), and
`process-args` is the binding a program reads it with. The capture
mirrors the operating system exactly: word 0 is the program name and
the count includes it, so `process-args` reports the words AFTER the
program name, in the order they were given. An index outside the
capture is the boundary's own defined out-of-bounds fault (the
`bytesGet` convention), which only a caller walking past the count
can reach, not `process-args`.

Named refusals (boundaries this module deliberately does not
cross):
  the process's own environment: the command line is captured, the
    environment is not. It is the SAME SIZE to add (one sibling
    `cinch_env_count`/`cinch_env_get` pair over `environ`, or the
    entry's third parameter `envp`, plus one `Effect.Env`-style
    binding), and it is refused here only because environment access
    is its own home's vocabulary, not the process home's; a caller
    that needs it gets it from the same entry glue;
  a non-UTF-8 word: a command line is OS bytes, so `process-args`
    reports `ProcessInvalidArgument` instead of substituting or
    dropping text (the `fs-list` refusal, one vocabulary up);
  the live child's pipes are separate: a caller reads stdout and
    stderr on its own schedule, so a child that fills one pipe while
    the caller reads the other blocks until it is drained (there is
    no select or multiplexing here), and `child-wait` blocks, so the
    caller drains what it needs before it waits;
  stderr capture of the one-shot shape: `process-run`'s child
    inherits this process's stderr (only stdout is captured), while a
    spawned child's stderr is its own pipe;
  killing by signal: an exit code is the child's own (a signal death
    reports 128 + the signal number, the shell convention), and the
    only signal this module sends is the kill a `child-close` of an
    unreaped child does;
  a stdin payload larger than the pipe buffer while the child does
    not read: the write blocks (the worked drivers consume theirs);
  no pseudo-terminal: a child's stdio here are pipes, never a
    terminal; the terminal-backed child is its own home, `Effect.Pty`
    (`pty-spawn` and its siblings);
  an empty argument is not expressible: the argument list crosses
    NUL-separated, so an empty word between separators is refused
    (`ProcessInvalidArgument`) rather than dropped.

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
import relation/eq

export ProcessError, ProcessNotFound, ProcessPermissionDenied, ProcessInvalidArgument, ProcessIoError
export Command, command, command-with-env
export process-run
export process-args
export Child, child-handle, Stream, Stdout, Stderr
export process-spawn, child-write-stdin, child-close-stdin, child-read, child-wait, child-close, child-pid, child-kill


What went wrong before the child's own exit code could exist.
data ProcessError
  | ProcessNotFound: ProcessError
  | ProcessPermissionDenied: ProcessError
  | ProcessInvalidArgument: ProcessError
  | ProcessIoError: ProcessError

A program with its arguments and its environment additions
(`KEY=VALUE` pairs, added to this process's own environment).
data Command
  | Command: Path -> List String -> List (String, String) -> Command

A command without environment additions.
command: Path -> List String -> Command
command prog args = Command prog args Nil

A command with environment additions.
command-with-env: Path -> List String -> List (String, String) -> Command
command-with-env prog args env = Command prog args env

The word-buffer bridge (private; see Effect.Fs's header).
foreign import ccall "cinch_buf_new" buf-new: forall r. [IO r] I64
foreign import ccall "cinch_buf_free" buf-free: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_buf_push" buf-push: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_buf_len" buf-len: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_buf_get" buf-get: forall r. I64 -> I64 -> [IO r] I64

The subprocess words.
foreign import ccall "cinch_proc_new" raw-proc-new: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_proc_arg" raw-proc-arg: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_proc_env" raw-proc-env: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_proc_stdin" raw-proc-stdin: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_proc_run" raw-proc-run: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_proc_read_out" raw-proc-read-out: forall r. I64 -> I64 -> [IO r] I64
foreign import ccall "cinch_proc_wait" raw-proc-wait: forall r. I64 -> [IO r] I64
foreign import ccall "cinch_proc_free" raw-proc-free: forall r. I64 -> [IO r] I64

buf-from-bytes: forall r. Bytes -> [IO r] I64
buf-from-bytes b = buf-fill (buf-new) b 0

`i` walks the buffer, so each read is in bounds.
buf-fill: forall r. I64 -> Bytes -> Nat -> [IO r] I64
buf-fill h b i = case i < bytes-len b of
  False -> h
  True -> case buf-push h (nat-to-i64 (bytes-get b i)) of
    _ -> buf-fill h b (i + 1)

A word buffer's contents as a fresh `Bytes` value, or `None` when
the runtime answers the handle (`buf-len`) or a byte of it
(`buf-get`) with its negated error code; the caller reports that as
`ProcessIoError`.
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

path-buf: forall r. Path -> [IO r] I64
path-buf p = buf-from-bytes (string-to-bytes (path-to-string p))

The negated error code as the named vocabulary.
proc-error-code: I64 -> ProcessError
proc-error-code c = case c of
  -1 -> ProcessNotFound
  -2 -> ProcessPermissionDenied
  -6 -> ProcessInvalidArgument
  _ -> ProcessIoError

u64-to-nat: U64 -> Nat
u64-to-nat w = case checked-u64-to-i64 w of
  Some i -> if 0 <= i then nat-from-i64 i else 0
  None ->
    let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 w 32)) in
    let lo = u32-to-nat (wrapping-u64-to-u32 w) in
    nat-add (nat-mul hi 4294967296) lo

nat-to-u64: Nat -> U64
nat-to-u64 n = case checked-nat-to-i64 n of
  Some i -> if lt-i64 i 0 then 0 else wrapping-i64-to-u64 i
  None ->
    let hi = nat-div n 4294967296 in
    let lo = nat-rem n 4294967296 in
    case (checked-nat-to-i64 hi, checked-nat-to-i64 lo) of
      (Some h, Some l) ->
        if gt-i64 h 4294967295 then max-bound-u64
        else if lt-i64 h 0 then 0
        else if lt-i64 l 0 then 0
        else bit-or-u64 (wrapping-shl-u64 (wrapping-i64-to-u64 h) 32) (wrapping-i64-to-u64 l)
      _ -> max-bound-u64

Run `cmd` with `input` on its stdin: the child's exit code and
its captured stdout (raw bytes), or the named error.
#[diverges]
process-run: forall r. Command -> String -> [IO r] Result ProcessError (U64, Bytes)
process-run cmd input = case cmd of
  Command prog args env ->
    let ph = path-buf prog in
    case raw-proc-new ph of
      h -> case buf-free ph of
        _ -> case gt-i64 h 0 of
          True -> process-started h args env input
          False -> Err (proc-error-code h)

#[diverges]
process-started: forall r. I64 -> List String -> List (String, String) -> String -> [IO r] Result ProcessError (U64, Bytes)
process-started h args env input = case add-args h args of
  0 -> case add-env h env of
    0 -> let ib = buf-from-bytes (string-to-bytes input) in
      case raw-proc-stdin h ib of
        0 -> case buf-free ib of
          _ -> case raw-proc-run h of
            0 -> process-collect h
            c -> process-fail h c
        c -> case buf-free ib of
          _ -> process-fail h c
    c -> process-fail h c
  c -> process-fail h c

Free the handle and report the negated code.
process-fail: forall r. I64 -> I64 -> [IO r] Result ProcessError (U64, Bytes)
process-fail h c = case raw-proc-free h of
  _ -> Err (proc-error-code c)

Drain the stdout pipe to its end, reap the child and release the
handle (the one-shot shape).
#[diverges]
process-collect: forall r. I64 -> [IO r] Result ProcessError (U64, Bytes)
process-collect h =
  let out = buf-new in
  case raw-proc-read-out h out of
    n -> case ge-i64 n 0 of
      True -> case raw-proc-wait h of
        -- The test is an `Ord` comparison so its branch knows `e >= 0`,
        -- the exit code's conversion evidence.
        e -> case e >= 0 of
          True -> case buf-to-bytes out of
            r -> case raw-proc-free h of
              _ -> case buf-free out of
                _ -> case r of
                  Some bs -> Ok (wrapping-i64-to-u64 e, bs)
                  None -> Err ProcessIoError
          False -> case buf-free out of
            _ -> process-fail h e
      False -> case buf-free out of
        _ -> process-fail h n

The arguments as repeated words (the first failure stops the
setup and reports).
add-args: forall r. I64 -> List String -> [IO r] I64
add-args h args = case args of
  Nil -> 0
  Cons a more ->
    let ab = buf-from-bytes (string-to-bytes a) in
    case raw-proc-arg h ab of
      0 -> case buf-free ab of
        _ -> add-args h more
      c -> case buf-free ab of
        _ -> c

The environment additions as `KEY=VALUE` words.
add-env: forall r. I64 -> List (String, String) -> [IO r] I64
add-env h kvs = case kvs of
  Nil -> 0
  Cons kv rest -> case kv of
    (k, v) ->
      let eb = buf-from-bytes (string-to-bytes (string-concat k (string-concat "=" v))) in
      case raw-proc-env h eb of
        0 -> case buf-free eb of
          _ -> add-env h rest
        c -> case buf-free eb of
          _ -> c

---------------------------------------------------------------------------
The process's own command line (argv)
---------------------------------------------------------------------------

The command-line capture (the `cinch_argv_*` externs of
`seed/runtime/src/platform.rs`). The generated entry glue
stashes the process's `argc`/`argv` before any program code runs,
so a compiled program reads its own arguments here, and the count
never changes afterwards. The capture is raw, not the one-shot
boundary's `Result`: word 0 is the program name, the count includes
it, and an index takes evidence that it is below the count (the
`bytes-get` shape).
foreign import ccall "cinch.runtime.processArgCount" raw-arg-count: Unit -> Nat

The count as a name an obligation can mention (a fact term is a
name or a pure application to names, never to `()`); it is the
same number on every read, since the capture is taken once.
arg-count: Nat
arg-count = raw-arg-count ()

foreign import ccall "cinch.runtime.processArg" raw-arg: (i < arg-count) => (i: Nat) -> Bytes

The arguments this process was invoked with, the program name
(word 0) excluded, decoded as text. An empty command line is
`Ok Nil`, and a word that is not valid UTF-8 is `Err
ProcessInvalidArgument` (a command line is OS bytes: the `fs-list`
refusal, one vocabulary up). Words that carry a space, a `-` or
nothing at all arrive intact: this reads the operating system's
own `argv` words, so there is no splitting, quoting or trimming
between the shell's exec and this list.
`process-args` is an effectful computation, so it takes the `Unit`
an effectful value always takes in this tree (`main :: Unit ->{IO
r} Int`'s shape): `process-args ()`.
process-args: forall r. [IO r] Result ProcessError (List String)
process-args = case arg-count == 0 of
  True -> Ok Nil
  False -> args-down (arg-count - 1) Nil

The words `1 ..= i` consed from the last one down, so the list
comes out ascending without a reverse. (Word 0 is the program
name, which the surface excludes.) `i` stays below the count.
args-down: forall r. (i < arg-count) => (i: Nat) -> List String -> [IO r] Result ProcessError (List String)
args-down i acc = case i == 0 of
  True -> Ok acc
  False -> case string-from-bytes (raw-arg i) of
    Some s -> args-down (i - 1) (Cons s acc)
    None -> Err ProcessInvalidArgument

---------------------------------------------------------------------------
The live child (the piped ABI)
---------------------------------------------------------------------------

A live child with three stdio pipes of its own.
data Child
  | Child: I64 -> Child

Which of the child's two output pipes a read takes.
data Stream
  | Stdout: Stream
  | Stderr: Stream

The child's handle word, for the layers above this one.
child-handle: Child -> I64
child-handle c = case c of
  Child h -> h

The live-child words (`seed/runtime/src/platform.rs`'s piped
section). The program text, the NUL-separated argument and
environment words and every payload cross as `Bytes`, and each
result is the boundary word as a `Result` whose `Err` payload is
the named code's own number (the POSITIVE code here, unlike the
one-shot words above, whose codes arrive negated).
foreign import ccall "cinch.runtime.processSpawn" raw-process-spawn: Bytes -> Bytes -> Bytes -> Bytes -> Result I64 I64
foreign import ccall "cinch.runtime.processWriteStdin" raw-process-write-stdin: I64 -> Bytes -> Result I64 Nat
foreign import ccall "cinch.runtime.processCloseStdin" raw-process-close-stdin: I64 -> Result I64 Unit
foreign import ccall "cinch.runtime.processRead" raw-process-read: I64 -> I64 -> Nat -> Result I64 Bytes
foreign import ccall "cinch.runtime.processWait" raw-process-wait: I64 -> Result I64 Nat
foreign import ccall "cinch.runtime.processClose" raw-process-close: I64 -> Result I64 Unit
foreign import ccall "cinch.runtime.processPid" raw-process-pid: I64 -> Result I64 I64
foreign import ccall "cinch.runtime.processKill" raw-process-kill: I64 -> I64 -> Result I64 Unit

The boundary code as the named vocabulary (the constructors the
one-shot words use; only the sign of the code differs, and the
piped units carry the positive one).
pipe-error-code: I64 -> ProcessError
pipe-error-code c = case c of
  1 -> ProcessNotFound
  2 -> ProcessPermissionDenied
  6 -> ProcessInvalidArgument
  _ -> ProcessIoError

Start `cmd` with its three stdio pipes, running in `dir` (`None`
inherits this process's own directory): the live child, or the
named error. The child inherits this process's environment plus
`cmd`'s additions.
process-spawn: forall r. Option Path -> Command -> [IO r] Result ProcessError Child
process-spawn dir cmd = case cmd of
  Command prog args env ->
    let program = string-to-bytes (path-to-string prog) in
    let argument-words = nul-words args in
    let directory = dir-bytes dir in
    let env-words = nul-words (key-value-words env) in
    case raw-process-spawn program argument-words directory env-words of
      Err c -> Err (pipe-error-code c)
      Ok h -> Ok (Child h)

The working directory as its byte path (the empty buffer is the
boundary's "inherit this process's directory").
dir-bytes: Option Path -> Bytes
dir-bytes dir = case dir of
  None -> bytes-new 0
  Some p -> string-to-bytes (path-to-string p)

The environment additions as `KEY=VALUE` words.
key-value-words: List (String, String) -> List String
key-value-words kvs = case kvs of
  Nil -> Nil
  Cons kv rest -> case kv of
    (k, v) -> Cons (string-concat k (string-concat "=" v)) (key-value-words rest)

A list of words as one NUL-separated `Bytes` buffer (the encoding
the runtime's `cinch_process_spawn` documents: one word per
NUL-separated run of bytes, one trailing separator adding no word,
and an empty word refused there).
nul-words: List String -> Bytes
nul-words xs = words-from 0 xs

The words from offset `i`, each followed by its NUL: the buffer is
made once, at the end of the list, sized to the words and their
separators, and the result's refinement (`i <= bytes-len out`) is
the bound each copy and separator proves.
words-from: (i: Nat) -> List String -> { out: Bytes | i <= bytes-len out }
words-from i xs = case xs of
  Nil -> bytes-new i
  Cons s rest ->
    let src = string-to-bytes s in
    let out = words-from (i + bytes-len src + 1) rest in
    let u = bytes-copy-range out src i 0 (bytes-len src) in
    case bytes-set out (i + bytes-len src) 0 of
      _ -> out

Write `bs` to the child's stdin: the byte count, or the named
error.
child-write-stdin: forall r. Child -> Bytes -> [IO r] Result ProcessError U64
child-write-stdin c bs = case c of
  Child h -> case raw-process-write-stdin h bs of
    Err e -> Err (pipe-error-code e)
    Ok n -> Ok (nat-to-u64 n)

Close the child's stdin, which is how it sees the end of its
input: the unit, or the named error.
child-close-stdin: forall r. Child -> [IO r] Result ProcessError Unit
child-close-stdin c = case c of
  Child h -> case raw-process-close-stdin h of
    Err e -> Err (pipe-error-code e)
    Ok u -> Ok u

Read up to `max` bytes of one of the child's output pipes: `Ok` of
what one platform call produced (empty at that pipe's end), or the
named error.
child-read: forall r. Child -> Stream -> U64 -> [IO r] Result ProcessError Bytes
child-read c s max = case c of
  Child h -> case raw-process-read h (stream-word s) (u64-to-nat max) of
    Err e -> Err (pipe-error-code e)
    Ok b -> Ok b

The runtime's pipe selector.
stream-word: Stream -> I64
stream-word s = case s of
  Stdout -> 0
  Stderr -> 1

Wait for the child: its exit code (128 + the signal number for a
signal death, the shell convention), or the named error.
child-wait: forall r. Child -> [IO r] Result ProcessError U64
child-wait c = case c of
  Child h -> case raw-process-wait h of
    Err e -> Err (pipe-error-code e)
    Ok code -> Ok (nat-to-u64 code)

Close the child: a child no wait reaped is killed and reaped
first, and the handle is gone afterwards (a second close is the
named error).
child-close: forall r. Child -> [IO r] Result ProcessError Unit
child-close c = case c of
  Child h -> case raw-process-close h of
    Err e -> Err (pipe-error-code e)
    Ok u -> Ok u

| Return the OS process ID of a live child process.
child-pid: forall r. Child -> [IO r] Result ProcessError U64
child-pid c = case c of
  Child h -> case raw-process-pid h of
    Err e -> Err (pipe-error-code e)
    Ok pid -> case checked-i64-to-u64 pid of
      Some p -> Ok p
      None -> Err ProcessIoError

| Send a POSIX signal number (e.g. `9` for SIGKILL, `15` for SIGTERM) to a live child process.
child-kill: forall r. Child -> U64 -> [IO r] Result ProcessError Unit
child-kill c sig = case c of
  Child h -> case checked-u64-to-i64 sig of
    None -> Err ProcessInvalidArgument
    Some s -> case raw-process-kill h s of
      Err e -> Err (pipe-error-code e)
      Ok u -> Ok u

</details>

<details class="doc-synopsis" open><summary>Synopsis (17 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-Child">Child</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Child</strong></code></li><li><a class="syn-name" href="#t-Command">Command</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Command</strong></code></li><li><a class="syn-name" href="#t-ProcessError">ProcessError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ProcessError</strong></code></li><li><a class="syn-name" href="#t-Stream">Stream</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Stream</strong></code></li><li><a class="syn-name" href="#v-child-close">child-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-child-close-stdin">child-close-stdin</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-close-stdin</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-child-handle">child-handle</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-handle</strong> :: (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code></li><li><a class="syn-name" href="#v-child-kill">child-kill</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-kill</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-child-pid">child-pid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-pid</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-child-read">child-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Stream" title="Stream">Stream</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-child-wait">child-wait</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-wait</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-child-write-stdin">child-write-stdin</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">child-write-stdin</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)))</code></li><li><a class="syn-name" href="#v-command">command</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">command</strong> :: (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a>))</code></li><li><a class="syn-name" href="#v-command-with-env">command-with-env</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">command-with-env</strong> :: (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)) -&gt; effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a>)))</code></li><li><a class="syn-name" href="#v-process-args">process-args</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">process-args</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)))</code></li><li><a class="syn-name" href="#v-process-run">process-run</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">process-run</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code></li><li><a class="syn-name" href="#v-process-spawn">process-spawn</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">process-spawn</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a>) -&gt; (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a>)))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-Child">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Child</strong></code><span class="doc-sig-links"><a href="#t-Child" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L334" title="View source at line 334">Source</a></span></div>
<div class="doc-body">

A live child with three stdio pipes of its own.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Child"><code><strong class="tok-constructor">Child</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a>)</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Command">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Command</strong></code><span class="doc-sig-links"><a href="#t-Command" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L106" title="View source at line 106">Source</a></span></div>
<div class="doc-body">

A program with its arguments and its environment additions
(`KEY=VALUE` pairs, added to this process's own environment).

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Command"><code><strong class="tok-constructor">Command</strong> :: (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a>)))</code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-ProcessError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">ProcessError</strong></code><span class="doc-sig-links"><a href="#t-ProcessError" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L98" title="View source at line 98">Source</a></span></div>
<div class="doc-body">

What went wrong before the child's own exit code could exist.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-ProcessNotFound"><code><strong class="tok-constructor">ProcessNotFound</strong> :: effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a></code></li><li id="k-ProcessPermissionDenied"><code><strong class="tok-constructor">ProcessPermissionDenied</strong> :: effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a></code></li><li id="k-ProcessInvalidArgument"><code><strong class="tok-constructor">ProcessInvalidArgument</strong> :: effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a></code></li><li id="k-ProcessIoError"><code><strong class="tok-constructor">ProcessIoError</strong> :: effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a></code></li></ul></div>
</div>
</article>

<article class="doc-entry" id="t-Stream">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">Stream</strong></code><span class="doc-sig-links"><a href="#t-Stream" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L338" title="View source at line 338">Source</a></span></div>
<div class="doc-body">

Which of the child's two output pipes a read takes.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-Stdout"><code><strong class="tok-constructor">Stdout</strong> :: effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Stream" title="Stream">Stream</a></code></li><li id="k-Stderr"><code><strong class="tok-constructor">Stderr</strong> :: effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Stream" title="Stream">Stream</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-child-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-child-close" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L464" title="View source at line 464">Source</a></span></div>
<div class="doc-body">

Close the child: a child no wait reaped is killed and reaped
first, and the handle is gone afterwards (a second close is the
named error).

</div>
</article>

<article class="doc-entry" id="v-child-close-stdin">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-close-stdin</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-child-close-stdin" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L432" title="View source at line 432">Source</a></span></div>
<div class="doc-body">

Close the child's stdin, which is how it sees the end of its
input: the unit, or the named error.

</div>
</article>

<article class="doc-entry" id="v-child-handle">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-handle</strong> :: (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code><span class="doc-sig-links"><a href="#v-child-handle" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L343" title="View source at line 343">Source</a></span></div>
<div class="doc-body">

The child's handle word, for the layers above this one.

</div>
</article>

<article class="doc-entry" id="v-child-kill">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-kill</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-child-kill" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L480" title="View source at line 480">Source</a></span></div>
<div class="doc-body">

Send a POSIX signal number (e.g. `9` for SIGKILL, `15` for SIGTERM) to a live child process.

</div>
</article>

<article class="doc-entry" id="v-child-pid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-pid</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-child-pid" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L471" title="View source at line 471">Source</a></span></div>
<div class="doc-body">

Return the OS process ID of a live child process.

</div>
</article>

<article class="doc-entry" id="v-child-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Stream" title="Stream">Stream</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-child-read" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L441" title="View source at line 441">Source</a></span></div>
<div class="doc-body">

Read up to `max` bytes of one of the child's output pipes: `Ok` of
what one platform call produced (empty at that pipe's end), or the
named error.

</div>
</article>

<article class="doc-entry" id="v-child-wait">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-wait</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-child-wait" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L455" title="View source at line 455">Source</a></span></div>
<div class="doc-body">

Wait for the child: its exit code (128 + the signal number for a
signal death, the shell convention), or the named error.

</div>
</article>

<article class="doc-entry" id="v-child-write-stdin">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">child-write-stdin</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>)))</code><span class="doc-sig-links"><a href="#v-child-write-stdin" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L424" title="View source at line 424">Source</a></span></div>
<div class="doc-body">

Write `bs` to the child's stdin: the byte count, or the named
error.

</div>
</article>

<article class="doc-entry" id="v-command">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">command</strong> :: (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a>))</code><span class="doc-sig-links"><a href="#v-command" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L110" title="View source at line 110">Source</a></span></div>
<div class="doc-body">

A command without environment additions.

</div>
</article>

<article class="doc-entry" id="v-command-with-env">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">command-with-env</strong> :: (data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a> -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>) -&gt; ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>, data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)) -&gt; effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a>)))</code><span class="doc-sig-links"><a href="#v-command-with-env" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L114" title="View source at line 114">Source</a></span></div>
<div class="doc-body">

A command with environment additions.

</div>
</article>

<article class="doc-entry" id="v-process-args">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">process-args</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/list/#t-List" title="List">List</a> data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a>)))</code><span class="doc-sig-links"><a href="#v-process-args" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L314" title="View source at line 314">Source</a></span></div>
<div class="doc-body">

The arguments this process was invoked with, the program name
(word 0) excluded, decoded as text. An empty command line is
`Ok Nil`, and a word that is not valid UTF-8 is `Err
ProcessInvalidArgument` (a command line is OS bytes: the `fs-list`
refusal, one vocabulary up). Words that carry a space, a `-` or
nothing at all arrive intact: this reads the operating system's
own `argv` words, so there is no splitting, quoting or trimming
between the shell's exec and this list.
`process-args` is an effectful computation, so it takes the `Unit`
an effectful value always takes in this tree (`main :: Unit ->{IO
r} Int`'s shape): `process-args ()`.

</div>
</article>

<article class="doc-entry" id="v-process-run">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">process-run</strong> :: forall (r: <span class="tok-constructor">Region</span>). (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>, <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>))))</code><span class="doc-sig-links"><a href="#v-process-run" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L202" title="View source at line 202">Source</a></span></div>
<div class="doc-body">

Run `cmd` with `input` on its stdin: the child's exit code and
its captured stdout (raw bytes), or the named error.

</div>
</article>

<article class="doc-entry" id="v-process-spawn">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">process-spawn</strong> :: forall (r: <span class="tok-constructor">Region</span>). ((data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> data/path.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/path/" title="Path">Path</a>) -&gt; (effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Command" title="Command">Command</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-ProcessError" title="ProcessError">ProcessError</a> effect/process.<a class="doc-type-link tok-constructor" href="/packages/stdlib/effect/process/#t-Child" title="Child">Child</a>)))</code><span class="doc-sig-links"><a href="#v-process-spawn" title="Permalink">#</a><a href="/packages/stdlib/effect/process/source/#L376" title="View source at line 376">Source</a></span></div>
<div class="doc-body">

Start `cmd` with its three stdio pipes, running in `dir` (`None`
inherits this process's own directory): the live child, or the
named error. The child inherits this process's environment plus
`cmd`'s additions.

</div>
</article>
