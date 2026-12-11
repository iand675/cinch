# prim/sys/bsd

Direct inline-assembly syscalls for FreeBSD, NetBSD, and DragonFlyBSD (`freebsd`, `netbsd`, `dragonfly`).

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import prim/sys/bsd</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prim/sys/bsd/source/">View source</a><a href="/packages/search/?q=%2Bprim/sys/bsd">Search module</a><a href="/reference-sources/prim/sys/bsd.cinch" download="prim/sys/bsd.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Prim.Sys.Bsd: direct inline-assembly syscalls for FreeBSD, NetBSD, and
DragonFlyBSD (`freebsd`, `netbsd`, `dragonfly`).

Mirrors `Prim.Sys.Linux` with zero libc dependency in the syscall path:
  * x86_64 (FreeBSD, NetBSD, DragonFlyBSD): `syscall` with number in `rax`,
    args in `rdi/rsi/rdx/r10`, Carry Flag (CF=1) error -> `neg rax`.
  * aarch64 (FreeBSD): `svc #0` with number in `x8`, args in `x0..x3`,
    Carry Flag (C=1) error -> `neg x0, x0`.
  * aarch64 (NetBSD): `svc #0` (`SYS_syscall`) with number in `x0`, args in
    `x1..x4`, Carry Flag (C=1) error -> `neg x0, x0`.
  * i386 (FreeBSD, NetBSD): `int $0x80` with number in `eax`, stack args,
    Carry Flag (CF=1) error -> `negl %eax`.
  * armv7 (FreeBSD `{r7}`, NetBSD `{r12}`): `svc #0`, Carry Flag error ->
    `rsbcs r0, r0, #0`.

Note: OpenBSD 7.5+ enforces `pinsyscalls(2)` / `msyscall`, terminating any
process that executes a raw syscall instruction outside `libc.so`, so
OpenBSD intentionally routes through `Prim.Sys.Posix` (just as Darwin routes
through `Prim.Sys.Darwin` / `libSystem`).

import algebra/arithmetic
import data/bytes
import data/machine
import data/nat
import data/result
import data/string

export SysError, SysNotFound, SysPermissionDenied, SysAlreadyExists
export SysNotADirectory, SysIsADirectory, SysInvalidName, SysIoError
export sys-error-of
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

Per-BSD syscall numbers (`<sys/syscall.h>`).
Common across FreeBSD, NetBSD, DragonFlyBSD:
  read=3, write=4, close=6, unlink=10, getpid=20, fsync=95, rename=128, mkdir=136
nr-read: I64
nr-read = 3

nr-write: I64
nr-write = 4

nr-close: I64
nr-close = 6

nr-unlink: I64
nr-unlink = 10

nr-getpid: I64
nr-getpid = 20

nr-fsync: I64
nr-fsync = 95

nr-rename: I64
nr-rename = 128

nr-mkdir: I64
nr-mkdir = 136

`lseek`: FreeBSD=478, NetBSD/DragonFlyBSD=199.
#[when(target/os == Freebsd)]
nr-lseek: I64
#[when(target/os == Freebsd)]
nr-lseek = 478
#[when(!(target/os == Freebsd))]
nr-lseek: I64
#[when(!(target/os == Freebsd))]
nr-lseek = 199

`openat`: FreeBSD/DragonFlyBSD=499, NetBSD=468.
#[when(target/os == Netbsd)]
nr-openat: I64
#[when(target/os == Netbsd)]
nr-openat = 468
#[when(!(target/os == Netbsd))]
nr-openat: I64
#[when(!(target/os == Netbsd))]
nr-openat = 499

`unlinkat`: FreeBSD/DragonFlyBSD=503, NetBSD=471.
#[when(target/os == Netbsd)]
nr-unlinkat: I64
#[when(target/os == Netbsd)]
nr-unlinkat = 471
#[when(!(target/os == Netbsd))]
nr-unlinkat: I64
#[when(!(target/os == Netbsd))]
nr-unlinkat = 503

`fstatat`: FreeBSD=552, NetBSD=466, DragonFlyBSD=493.
#[when(target/os == Freebsd)]
nr-fstatat: I64
#[when(target/os == Freebsd)]
nr-fstatat = 552
#[when(target/os == Netbsd)]
nr-fstatat: I64
#[when(target/os == Netbsd)]
nr-fstatat = 466
#[when(target/os == Dragonfly)]
nr-fstatat: I64
#[when(target/os == Dragonfly)]
nr-fstatat = 493
#[when(!(target/os == Freebsd) && !(target/os == Netbsd) && !(target/os == Dragonfly))]
nr-fstatat: I64
#[when(!(target/os == Freebsd) && !(target/os == Netbsd) && !(target/os == Dragonfly))]
nr-fstatat = 552

`AT_FDCWD`: FreeBSD/NetBSD=-100, DragonFlyBSD=0xfffafdcd (4294639053 / -328243).
#[when(target/os == Dragonfly)]
sys-at-fdcwd: I64
#[when(target/os == Dragonfly)]
sys-at-fdcwd = -328243
#[when(!(target/os == Dragonfly))]
sys-at-fdcwd: I64
#[when(!(target/os == Dragonfly))]
sys-at-fdcwd = -100

sys-o-rdonly: I64
sys-o-rdonly = 0

`O_WRONLY | O_CREAT | O_TRUNC` = 0x0001 | 0x0200 | 0x0400 = 1537 on all BSDs.
sys-o-create: I64
sys-o-create = 1537

sys-create-mode: I64
sys-create-mode = 438

sys-seek-set: I64
sys-seek-set = 0

sys-seek-end: I64
sys-seek-end = 2

------------------------------------------------------------------
Generic direct BSD syscall primitives (0..4 args)
------------------------------------------------------------------

prim bsd-syscall0: I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "syscall\0A jnc 1f\0A neg rax\0A 1:", "={rax},{rax},~{rcx},~{r11},~{flags},~{memory}"(i64 %0)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x8},~{cc},~{memory}"(i64 %0)
    ret i64 %r
  } when os freebsd when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x0},~{cc},~{memory}"(i64 %0)
    ret i64 %r
  } when os netbsd when arch aarch64
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "int $$0x80\0A jnc 1f\0A negl %eax\0A 1:", "={eax},{eax},~{edx},~{ecx},~{cc},~{memory}"(i32 %n)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i386
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r7},~{cc},~{memory}"(i32 %n)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os freebsd when arch armv7
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r12},~{cc},~{memory}"(i32 %n)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os netbsd when arch armv7
  llvm {
    ret i64 -78
  }

prim bsd-syscall1: I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "syscall\0A jnc 1f\0A neg rax\0A 1:", "={rax},{rax},{rdi},~{rcx},~{r11},~{flags},~{memory}"(i64 %0, i64 %1)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x8},{x0},~{cc},~{memory}"(i64 %0, i64 %1)
    ret i64 %r
  } when os freebsd when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x0},{x1},~{cc},~{memory}"(i64 %0, i64 %1)
    ret i64 %r
  } when os netbsd when arch aarch64
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %r32 = call i32 asm sideeffect "pushl %ebx\0A pushl $$0\0A int $$0x80\0A addl $$8, %esp\0A jnc 1f\0A negl %eax\0A 1:", "={eax},{eax},{ebx},~{edx},~{cc},~{memory}"(i32 %n, i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i386
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r7},{r0},~{cc},~{memory}"(i32 %n, i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os freebsd when arch armv7
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r12},{r0},~{cc},~{memory}"(i32 %n, i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os netbsd when arch armv7
  llvm {
    ret i64 -78
  }

prim bsd-syscall2: I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "syscall\0A jnc 1f\0A neg rax\0A 1:", "={rax},{rax},{rdi},{rsi},~{rcx},~{r11},~{flags},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x8},{x0},{x1},~{cc},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when os freebsd when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x0},{x1},{x2},~{cc},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when os netbsd when arch aarch64
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "pushl %ecx\0A pushl %ebx\0A pushl $$0\0A int $$0x80\0A addl $$12, %esp\0A jnc 1f\0A negl %eax\0A 1:", "={eax},{eax},{ebx},{ecx},~{edx},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i386
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r7},{r0},{r1},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os freebsd when arch armv7
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r12},{r0},{r1},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os netbsd when arch armv7
  llvm {
    ret i64 -78
  }

prim bsd-syscall3: I64 -> I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "syscall\0A jnc 1f\0A neg rax\0A 1:", "={rax},{rax},{rdi},{rsi},{rdx},~{rcx},~{r11},~{flags},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x8},{x0},{x1},{x2},~{cc},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when os freebsd when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x0},{x1},{x2},{x3},~{cc},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when os netbsd when arch aarch64
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %a2 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "pushl %edx\0A pushl %ecx\0A pushl %ebx\0A pushl $$0\0A int $$0x80\0A addl $$16, %esp\0A jnc 1f\0A negl %eax\0A 1:", "={eax},{eax},{ebx},{ecx},{edx},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i386
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %a2 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r7},{r0},{r1},{r2},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os freebsd when arch armv7
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %a2 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r12},{r0},{r1},{r2},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os netbsd when arch armv7
  llvm {
    ret i64 -78
  }

prim bsd-syscall4: I64 -> I64 -> I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "syscall\0A jnc 1f\0A neg rax\0A 1:", "={rax},{rax},{rdi},{rsi},{rdx},{r10},~{rcx},~{r11},~{flags},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3, i64 %4)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x8},{x0},{x1},{x2},{x3},~{cc},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3, i64 %4)
    ret i64 %r
  } when os freebsd when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "svc #0\0A b.cc 1f\0A neg x0, x0\0A 1:", "={x0},{x0},{x1},{x2},{x3},{x4},~{cc},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3, i64 %4)
    ret i64 %r
  } when os netbsd when arch aarch64
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %a2 = trunc i64 %3 to i32
    %a3 = trunc i64 %4 to i32
    %r32 = call i32 asm sideeffect "pushl %esi\0A pushl %edx\0A pushl %ecx\0A pushl %ebx\0A pushl $$0\0A int $$0x80\0A addl $$20, %esp\0A jnc 1f\0A negl %eax\0A 1:", "={eax},{eax},{ebx},{ecx},{edx},{esi},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i386
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %a2 = trunc i64 %3 to i32
    %a3 = trunc i64 %4 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r7},{r0},{r1},{r2},{r3},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os freebsd when arch armv7
  unsafe llvm {
    %n = trunc i64 %0 to i32
    %a0 = trunc i64 %1 to i32
    %a1 = trunc i64 %2 to i32
    %a2 = trunc i64 %3 to i32
    %a3 = trunc i64 %4 to i32
    %r32 = call i32 asm sideeffect "svc #0\0A rsbcs r0, r0, #0", "={r0},{r12},{r0},{r1},{r2},{r3},~{cc},~{memory}"(i32 %n, i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when os netbsd when arch armv7
  llvm {
    ret i64 -78
  }

sys-error-of: I64 -> SysError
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

bsd-result: I64 -> Result SysError I64
bsd-result r = case lt-i64 r 0 of
  True -> Err (sys-error-of (wrapping-neg-i64 r))
  False -> Ok r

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
  bsd-result (sys-held b (bsd-syscall4 nr-openat sys-at-fdcwd (bytes-data b) sys-o-rdonly 0))

sys-create: forall r. String -> [IO r] Result SysError I64
sys-create path =
  let b = sys-cpath path in
  bsd-result (sys-held b (bsd-syscall4 nr-openat sys-at-fdcwd (bytes-data b) sys-o-create sys-create-mode))

sys-read: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-read fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  bsd-result (sys-held buf (bsd-syscall3 nr-read fd addr count))

sys-write: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-write fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  bsd-result (sys-held buf (bsd-syscall3 nr-write fd addr count))

sys-close: forall r. I64 -> [IO r] Result SysError Unit
sys-close fd = case bsd-result (bsd-syscall1 nr-close fd) of
  Err e -> Err e
  Ok _ -> Ok ()

sys-lseek: forall r. I64 -> I64 -> I64 -> [IO r] Result SysError I64
sys-lseek fd offset whence = bsd-result (bsd-syscall3 nr-lseek fd offset whence)

sys-rename: forall r. String -> String -> [IO r] Result SysError Unit
sys-rename old new =
  let ob = sys-cpath old in
  let nb = sys-cpath new in
  let r = sys-held ob (sys-held nb (bsd-syscall2 nr-rename (bytes-data ob) (bytes-data nb))) in
  case bsd-result r of
    Err e -> Err e
    Ok _ -> Ok ()

sys-mkdir: forall r. String -> I64 -> [IO r] Result SysError Unit
sys-mkdir path mode =
  let b = sys-cpath path in
  case bsd-result (sys-held b (bsd-syscall2 nr-mkdir (bytes-data b) mode)) of
    Err e -> Err e
    Ok _ -> Ok ()

sys-unlink: forall r. String -> I64 -> [IO r] Result SysError Unit
sys-unlink path flags =
  let b = sys-cpath path in
  case bsd-result (sys-held b (bsd-syscall3 nr-unlinkat sys-at-fdcwd (bytes-data b) flags)) of
    Err e -> Err e
    Ok _ -> Ok ()

sys-fsync: forall r. I64 -> [IO r] Result SysError Unit
sys-fsync fd = case bsd-result (bsd-syscall1 nr-fsync fd) of
  Err e -> Err e
  Ok _ -> Ok ()

sys-fstat-into: forall r. String -> Bytes -> I64 -> [IO r] Result SysError Unit
sys-fstat-into path buf flags =
  let b = sys-cpath path in
  let r = sys-held b (sys-held buf (bsd-syscall4 nr-fstatat sys-at-fdcwd (bytes-data b) (bytes-data buf) flags)) in
  case bsd-result r of
    Err e -> Err e
    Ok _ -> Ok ()

sys-getpid: forall r. [IO r] I64
sys-getpid = bsd-syscall0 nr-getpid

</details>

<details class="doc-synopsis" open><summary>Synopsis (18 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-SysError">SysError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code></li><li><a class="syn-name" href="#v-sys-close">sys-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-cpath">sys-cpath</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sys-create">sys-create</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-error-of">sys-error-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code></li><li><a class="syn-name" href="#v-sys-fstat-into">sys-fstat-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))))</code></li><li><a class="syn-name" href="#v-sys-fsync">sys-fsync</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-getpid">sys-getpid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code></li><li><a class="syn-name" href="#v-sys-lseek">sys-lseek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code></li><li><a class="syn-name" href="#v-sys-mkdir">sys-mkdir</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-o-rdonly">sys-o-rdonly</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-open-read">sys-open-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-read">sys-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li><li><a class="syn-name" href="#v-sys-rename">sys-rename</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-seek-end">sys-seek-end</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-seek-set">sys-seek-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-unlink">sys-unlink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-write">sys-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-SysError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code><span class="doc-sig-links"><a href="#t-SysError" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L36" title="View source at line 36">Source</a></span></div>
<div class="doc-body">
<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SysNotFound"><code><strong class="tok-constructor">SysNotFound</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysPermissionDenied"><code><strong class="tok-constructor">SysPermissionDenied</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysAlreadyExists"><code><strong class="tok-constructor">SysAlreadyExists</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysNotADirectory"><code><strong class="tok-constructor">SysNotADirectory</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIsADirectory"><code><strong class="tok-constructor">SysIsADirectory</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysInvalidName"><code><strong class="tok-constructor">SysInvalidName</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIoError"><code><strong class="tok-constructor">SysIoError</strong> :: prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-sys-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-close" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L407" title="View source at line 407">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-cpath">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sys-cpath" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L375" title="View source at line 375">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-create">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-create" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L392" title="View source at line 392">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-error-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code><span class="doc-sig-links"><a href="#v-sys-error-of" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L355" title="View source at line 355">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-fstat-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))))</code><span class="doc-sig-links"><a href="#v-sys-fstat-into" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L443" title="View source at line 443">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-fsync">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-fsync" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L438" title="View source at line 438">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-getpid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code><span class="doc-sig-links"><a href="#v-sys-getpid" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L451" title="View source at line 451">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-lseek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code><span class="doc-sig-links"><a href="#v-sys-lseek" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L412" title="View source at line 412">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-mkdir">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-mkdir" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L424" title="View source at line 424">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-o-rdonly">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-o-rdonly" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L130" title="View source at line 130">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-open-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-open-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L387" title="View source at line 387">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L397" title="View source at line 397">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-rename">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-rename" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L415" title="View source at line 415">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-end">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-end" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L143" title="View source at line 143">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-seek-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-set" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L140" title="View source at line 140">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-unlink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-unlink" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L431" title="View source at line 431">Source</a></span></div>
</article>

<article class="doc-entry" id="v-sys-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/bsd.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-write" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/bsd/source/#L402" title="View source at line 402">Source</a></span></div>
</article>
