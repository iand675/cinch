# prim/sys/linux

The Linux half of the syscall layer: prim bodies that issue syscall with the pinned number per architecture (x86_64 and aarch64), with the kernel negative result mapped to the same named errors as the Darwin module.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import prim/sys/linux</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/prim/sys/linux/source/">View source</a><a href="/packages/search/?q=%2Bprim/sys/linux">Search module</a><a href="/reference-sources/prim/sys/linux.cinch" download="prim/sys/linux.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [data/bytes](data/bytes.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/result](data/result.md), [data/string](data/string.md).

<details class="doc-notes"><summary>Module notes</summary>

Prim.Sys.Linux: the Linux filesystem calls, in Cinch, on the `syscall`
instruction.

This module is the Linux half of the syscall layer the design says
belongs in the language (design/base-as-a-package.md section 5). Unlike
Darwin, Linux has a stable syscall ABI, so there is no C library in the
path: every entry here is a `prim` whose `unsafe llvm` body issues
`syscall` (x86_64) or `svc #0` (aarch64) with the number pinned in the
body itself.

# NOT EXECUTED ON ANY MACHINE AS OF THIS WRITING

The development machine is macOS arm64, so this module has been
checked, emitted, assembled and linked but never run: its bodies would
issue Linux syscall numbers to the Darwin kernel and trap. Treat the
numbers below as unverified until a Linux machine runs a program that
imports this module. The arch that emitted here is aarch64
(`cinch emit-ir` on a program that imports the module shows
`call i64 asm sideeffect "mov x0, ... svc #0 ..."`).

# One file, two architectures

A prim body can be gated on the compile target: `when arch aarch64`,
`when os linux`, or both as one body's conjunction, and the checker
selects the matching body against the target profile (pinned by
`seed/tests/prim.rs`'s `platform_gated_asm_bodies_select_per_arch`
and `clauses_on_one_body_are_a_conjunction`). That is why the two
architectures live in one module here: the architecture is expressible
in the body, so no per-architecture split is needed. `Prim.Sys.Darwin`
is a separate module because its implementation differs in kind (a
libSystem call rather than a `syscall` instruction), not because a
`when` clause cannot see the operating system.

Every primitive also carries a portable baseline body (the `llvm` one
after the two `when` bodies) that answers the kernel's `ENOSYS`, 38
negated. On an architecture with no pinned numbers that is what a call
reports: "this route is not implemented here", which is a named `Err`
rather than a wrong number sent to a kernel. The baseline is also what
keeps this module checkable, and therefore part of the prelude, on a
target such as wasm32 that has neither body.

# The clobbers are the point

`syscall` destroys `rcx` and `r11` on x86_64 and the number register on
aarch64, so every constraint string names them (`~{rcx}`, `~{r11}`,
`~{x8}`) beside `~{memory}`. The `asm { ... }` body form takes its
constraints from the parameter classes only and cannot name a clobber,
which is why these bodies are written as `unsafe llvm` with the
constraints spelled out. `\0A` is the newline separator inside a `llvm`
body and survives the lexer because that body is verbatim text.

# The error convention

The kernel answers `-errno` in the return register, so the wrapper
compares the raw value (there is no error slot to read on this path)
and maps the six POSIX-fixed numbers onto `SysError`, whose
constructors `Effect.Fs` maps onto its own named vocabulary. The
constructor names are the same as `Prim.Sys.Darwin`'s, so the two
modules swap with one import line.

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

What the kernel said, named. The same constructors as the Darwin
module's, so a caller's mapping is written once.
data SysError
  | SysNotFound: SysError
  | SysPermissionDenied: SysError
  | SysAlreadyExists: SysError
  | SysNotADirectory: SysError
  | SysIsADirectory: SysError
  | SysInvalidName: SysError
  | SysIoError: SysError

`AT_FDCWD`: the "relative to the working directory" descriptor,
minus one hundred on Linux.
sys-at-fdcwd: I64
sys-at-fdcwd = -100

`O_RDONLY`.
sys-o-rdonly: I64
sys-o-rdonly = 0

`O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC` = 1 + 0o100 + 0o1000 +
0o2000000.
sys-o-create: I64
sys-o-create = 524865

The mode a fresh file gets: 0o666 (438), narrowed by the umask.
sys-create-mode: I64
sys-create-mode = 438

`SEEK_SET`.
sys-seek-set: I64
sys-seek-set = 0

`SEEK_END`.
sys-seek-end: I64
sys-seek-end = 2

`AT_SYMLINK_NOFOLLOW`, for the metadata call.
sys-at-symlink-nofollow: I64
sys-at-symlink-nofollow = 0x100

`AT_REMOVEDIR`, for the directory removal the caller spells itself.
sys-at-removedir: I64
sys-at-removedir = 0x200

------------------------------------------------------------------
The syscalls, one prim per call shape.
------------------------------------------------------------------

prim linux-openat: I64 -> I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #56\0A svc #0", "={x0},{x0},{x1},{x2},{x3},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 257\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A mov r10, $4\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},{r10},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 56\0A ecall", "={x10},{x10},{x11},{x12},{x13},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 56\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},{$r7},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 286\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},{r6},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 286\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},{r6},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 288\0A svc 0", "={r2},{r2},{r3},{r4},{r5},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "movl $$295, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},{esi},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},{r3},~{memory}"(i32 322, i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4288\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4288\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5247\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5247\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-read: I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #63\0A svc #0", "={x0},{x0},{x1},{x2},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 0\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 63\0A ecall", "={x10},{x10},{x11},{x12},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 63\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 3\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 3\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 3\0A svc 0", "={r2},{r2},{r3},{r4},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "movl $$3, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},~{memory}"(i32 3, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4003\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4003\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5000\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5000\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-write: I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #64\0A svc #0", "={x0},{x0},{x1},{x2},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 1\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 64\0A ecall", "={x10},{x10},{x11},{x12},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 64\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 4\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 4\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 4\0A svc 0", "={r2},{r2},{r3},{r4},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "movl $$4, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},~{memory}"(i32 4, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4004\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4004\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5001\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5001\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-close: I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #57\0A svc #0", "={x0},{x0},~{x8},~{memory}"(i64 %0)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 3\0A mov rdi, $1\0A syscall\0A mov $0, rax", "={rax},{rdi},~{rcx},~{r11},~{memory}"(i64 %0)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 57\0A ecall", "={x10},{x10},~{x17},~{memory}"(i64 %0)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 57\0A syscall 0", "={$r4},{$r4},~{$r11},~{memory}"(i64 %0)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 6\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 6\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 6\0A svc 0", "={r2},{r2},~{r1},~{memory}"(i64 %0)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "movl $$6, %eax\0A int $$0x80", "={eax},{ebx},~{memory}"(i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},~{memory}"(i32 6, i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4006\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4006\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5003\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5003\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-lseek: I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #62\0A svc #0", "={x0},{x0},{x1},{x2},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 8\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 62\0A ecall", "={x10},{x10},{x11},{x12},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 62\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 19\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 19\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 19\0A svc 0", "={r2},{r2},{r3},{r4},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "movl $$19, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},~{memory}"(i32 19, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4019\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4019\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5008\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5008\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-renameat: I64 -> I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #38\0A svc #0", "={x0},{x0},{x1},{x2},{x3},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 264\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A mov r10, $4\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},{r10},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 38\0A ecall", "={x10},{x10},{x11},{x12},{x13},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 38\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},{$r7},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 293\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},{r6},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 293\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},{r6},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 295\0A svc 0", "={r2},{r2},{r3},{r4},{r5},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "movl $$302, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},{esi},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},{r3},~{memory}"(i32 329, i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4295\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4295\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5254\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5254\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-mkdirat: I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #34\0A svc #0", "={x0},{x0},{x1},{x2},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 258\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 34\0A ecall", "={x10},{x10},{x11},{x12},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 34\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 287\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 287\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 289\0A svc 0", "={r2},{r2},{r3},{r4},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "movl $$296, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},~{memory}"(i32 323, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4289\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4289\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5248\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5248\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-unlinkat: I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #35\0A svc #0", "={x0},{x0},{x1},{x2},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 263\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 35\0A ecall", "={x10},{x10},{x11},{x12},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 35\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 292\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 292\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 294\0A svc 0", "={r2},{r2},{r3},{r4},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "movl $$301, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},~{memory}"(i32 328, i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4294\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4294\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5253\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5253\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-newfstatat: I64 -> I64 -> I64 -> I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #79\0A svc #0", "={x0},{x0},{x1},{x2},{x3},~{x8},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 262\0A mov rdi, $1\0A mov rsi, $2\0A mov rdx, $3\0A mov r10, $4\0A syscall\0A mov $0, rax", "={rax},{rdi},{rsi},{rdx},{r10},~{rcx},~{r11},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 79\0A ecall", "={x10},{x10},{x11},{x12},{x13},~{x17},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 79\0A syscall 0", "={$r4},{$r4},{$r5},{$r6},{$r7},~{$r11},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 291\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},{r6},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 291\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},{r4},{r5},{r6},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 293\0A svc 0", "={r2},{r2},{r3},{r4},{r5},~{r1},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "movl $$300, %eax\0A int $$0x80", "={eax},{ebx},{ecx},{edx},{esi},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},{r1},{r2},{r3},~{memory}"(i32 327, i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4293\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %a1 = trunc i64 %1 to i32
    %a2 = trunc i64 %2 to i32
    %a3 = trunc i64 %3 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4293\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0, i32 %a1, i32 %a2, i32 %a3)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5252\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5252\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},{$5},{$6},{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0, i64 %1, i64 %2, i64 %3)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-fsync: I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #82\0A svc #0", "={x0},{x0},~{x8},~{memory}"(i64 %0)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 74\0A mov rdi, $1\0A syscall\0A mov $0, rax", "={rax},{rdi},~{rcx},~{r11},~{memory}"(i64 %0)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 82\0A ecall", "={x10},{x10},~{x17},~{memory}"(i64 %0)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 82\0A syscall 0", "={$r4},{$r4},~{$r11},~{memory}"(i64 %0)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 118\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 118\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},{r3},~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 118\0A svc 0", "={r2},{r2},~{r1},~{memory}"(i64 %0)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "movl $$118, %eax\0A int $$0x80", "={eax},{ebx},~{memory}"(i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},{r0},~{memory}"(i32 118, i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4118\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %a0 = trunc i64 %0 to i32
    %r32 = call i32 asm sideeffect "li $$2, 4118\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i32 %a0)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5072\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5072\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},{$4},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

prim linux-getpid: I64 -> I64
  unsafe llvm {
    %r = call i64 asm sideeffect "mov x8, #172\0A svc #0", "={x0},r,~{x8},~{memory}"(i64 %0)
    ret i64 %r
  } when arch aarch64
  unsafe llvm {
    %r = call i64 asm sideeffect inteldialect "mov rax, 39\0A syscall\0A mov $0, rax", "={rax},r,~{rcx},~{r11},~{memory}"(i64 %0)
    ret i64 %r
  } when arch x86_64
  unsafe llvm {
    %r = call i64 asm sideeffect "li a7, 172\0A ecall", "={x10},r,~{x17},~{memory}"(i64 %0)
    ret i64 %r
  } when arch riscv64
  unsafe llvm {
    %r = call i64 asm sideeffect "li.d $$r11, 172\0A syscall 0", "={$r4},r,~{$r11},~{memory}"(i64 %0)
    ret i64 %r
  } when arch loongarch64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 20\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},r,~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0)
    ret i64 %r
  } when arch powerpc64
  unsafe llvm {
    %r = call i64 asm sideeffect "li 0, 20\0A sc\0A bns+ 1f\0A neg 3, 3\0A 1:", "={r3},r,~{r0},~{cr0},~{xer},~{ctr},~{memory}"(i64 %0)
    ret i64 %r
  } when arch powerpc64le
  unsafe llvm {
    %r = call i64 asm sideeffect "lghi %r1, 20\0A svc 0", "={r2},r,~{r1},~{memory}"(i64 %0)
    ret i64 %r
  } when arch s390x
  unsafe llvm {
    %r32 = call i32 asm sideeffect "movl $$20, %eax\0A int $$0x80", "={eax},~{memory}"()
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch i686
  unsafe llvm {
    %r32 = call i32 asm sideeffect "svc #0", "={r0},{r7},~{memory}"(i32 20)
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch armv6
  unsafe llvm {
    %r32 = call i32 asm sideeffect "li $$2, 4020\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"()
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mips
  unsafe llvm {
    %r32 = call i32 asm sideeffect "li $$2, 4020\0A syscall\0A beqz $$7, 1f\0A nop\0A subu $$2, $$0, $$2\0A 1:", "={$2},~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"()
    %r = sext i32 %r32 to i64
    ret i64 %r
  } when arch mipsel
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5038\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},r,~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0)
    ret i64 %r
  } when arch mips64
  unsafe llvm {
    %r = call i64 asm sideeffect "li $$2, 5038\0A syscall\0A beqz $$7, 1f\0A nop\0A dsubu $$2, $$0, $$2\0A 1:", "={$2},r,~{$7},~{$1},~{$3},~{$8},~{$9},~{$10},~{$11},~{$12},~{$13},~{$14},~{$15},~{$24},~{$25},~{memory}"(i64 %0)
    ret i64 %r
  } when arch mips64el
  llvm {
    ret i64 -38
  }

------------------------------------------------------------------
The wrappers, the same shape as Prim.Sys.Darwin's.
------------------------------------------------------------------

The kernel's negative return as the named vocabulary. The six numbers
are fixed by POSIX; anything else is `SysIoError`.
sys-error-of: I64 -> SysError
sys-error-of r = case r == -2 of
  True -> SysNotFound
  False -> case r == -13 of
    True -> SysPermissionDenied
    False -> case r == -17 of
      True -> SysAlreadyExists
      False -> case r == -20 of
        True -> SysNotADirectory
        False -> case r == -21 of
          True -> SysIsADirectory
          False -> case r == -22 of
            True -> SysInvalidName
            False -> SysIoError

A return value as a result: a negative answer is an error number and
anything else is the value.
linux-result: I64 -> Result SysError I64
linux-result r = case 0 <= r of
  True -> Ok r
  False -> Err (sys-error-of r)

`s` as a C string, the same shape as the Darwin module's.
sys-cpath: String -> Bytes
sys-cpath s =
  let src = string-to-bytes s in
  let out = bytes-new (bytes-len src + 1) in
  let copied = bytes-copy-range out src 0 0 (bytes-len src) in
  case bytes-set out (bytes-len src) 0 of
    _ -> out

`x`, holding a reference to `b` until `x` has been computed, the
same helper as the Darwin module's (whose comment says why a call
through `bytes-data b` is written `sys-held b (call ...)` and what
keeps the read of `b` from being optimized away).
sys-held: forall a. Bytes -> a -> a
sys-held b x = case bytes-len b of
  _ -> x

Open `path` for reading: the descriptor.
sys-open-read: forall r. String -> [IO r] Result SysError I64
sys-open-read path =
  let b = sys-cpath path in
  linux-result (sys-held b (linux-openat sys-at-fdcwd (bytes-data b) sys-o-rdonly 0))

Create or truncate `path` for writing: the descriptor.
sys-create: forall r. String -> [IO r] Result SysError I64
sys-create path =
  let b = sys-cpath path in
  linux-result (sys-held b (linux-openat sys-at-fdcwd (bytes-data b) sys-o-create sys-create-mode))

Read up to `count` bytes of `fd` into `buf` at `at`: the count read.
sys-read: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-read fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  linux-result (sys-held buf (linux-read fd addr count))

Write up to `count` bytes of `buf` from `at` to `fd`: the count
written.
sys-write: forall r. I64 -> Bytes -> I64 -> I64 -> [IO r] Result SysError I64
sys-write fd buf at count =
  let addr = wrapping-add-i64 (bytes-data buf) at in
  linux-result (sys-held buf (linux-write fd addr count))

Close `fd`.
sys-close: forall r. I64 -> [IO r] Result SysError Unit
sys-close fd = case linux-result (linux-close fd) of
  Err e -> Err e
  Ok _ -> Ok ()

Move `fd`'s offset.
sys-lseek: forall r. I64 -> I64 -> I64 -> [IO r] Result SysError I64
sys-lseek fd off whence = linux-result (linux-lseek fd off whence)

Rename `from` onto `dst`, atomically.
sys-rename: forall r. String -> String -> [IO r] Result SysError Unit
sys-rename from dst =
  let f = sys-cpath from in
  let t = sys-cpath dst in
  let r = sys-held f (sys-held t (linux-renameat sys-at-fdcwd (bytes-data f) sys-at-fdcwd (bytes-data t))) in
  case linux-result r of
    Err e -> Err e
    Ok _ -> Ok ()

Create the directory `path`, one level.
sys-mkdir: forall r. String -> I64 -> [IO r] Result SysError Unit
sys-mkdir path mode =
  let b = sys-cpath path in
  case linux-result (sys-held b (linux-mkdirat sys-at-fdcwd (bytes-data b) mode)) of
    Err e -> Err e
    Ok _ -> Ok ()

Remove the name `path` with `unlinkat`'s flag word: 0 removes a file
or a link, `sys-at-removedir` (0x200) an empty directory. The flag is
spelled out so the caller owns the choice.
sys-unlink: forall r. String -> I64 -> [IO r] Result SysError Unit
sys-unlink path flags =
  let b = sys-cpath path in
  case linux-result (sys-held b (linux-unlinkat sys-at-fdcwd (bytes-data b) flags)) of
    Err e -> Err e
    Ok _ -> Ok ()

Flush `fd` to the storage device.
sys-fsync: forall r. I64 -> [IO r] Result SysError Unit
sys-fsync fd = case linux-result (linux-fsync fd) of
  Err e -> Err e
  Ok _ -> Ok ()

Fill `buf` with the raw `struct stat` of `path`. The layout belongs
to the caller that reads the fields out of it.
sys-fstat-into: forall r. String -> Bytes -> I64 -> [IO r] Result SysError Unit
sys-fstat-into path buf flags =
  let b = sys-cpath path in
  let r = sys-held b (sys-held buf (linux-newfstatat sys-at-fdcwd (bytes-data b) (bytes-data buf) flags)) in
  case linux-result r of
    Err e -> Err e
    Ok _ -> Ok ()

This process's own id.
sys-getpid: forall r. [IO r] I64
sys-getpid = linux-getpid 0

</details>

<details class="doc-synopsis" open><summary>Synopsis (18 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#t-SysError">SysError</a><code class="syn-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code></li><li><a class="syn-name" href="#v-sys-close">sys-close</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-cpath">sys-cpath</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code></li><li><a class="syn-name" href="#v-sys-create">sys-create</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-error-of">sys-error-of</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code></li><li><a class="syn-name" href="#v-sys-fstat-into">sys-fstat-into</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))))</code></li><li><a class="syn-name" href="#v-sys-fsync">sys-fsync</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code></li><li><a class="syn-name" href="#v-sys-getpid">sys-getpid</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code></li><li><a class="syn-name" href="#v-sys-lseek">sys-lseek</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code></li><li><a class="syn-name" href="#v-sys-mkdir">sys-mkdir</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-o-rdonly">sys-o-rdonly</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-open-read">sys-open-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-sys-read">sys-read</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li><li><a class="syn-name" href="#v-sys-rename">sys-rename</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-seek-end">sys-seek-end</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-seek-set">sys-seek-set</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-sys-unlink">sys-unlink</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code></li><li><a class="syn-name" href="#v-sys-write">sys-write</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code></li></ul>
</details>

# Types

<article class="doc-entry" id="t-SysError">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">data</span> <strong class="doc-decl-name tok-constructor">SysError</strong></code><span class="doc-sig-links"><a href="#t-SysError" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L78" title="View source at line 78">Source</a></span></div>
<div class="doc-body">

What the kernel said, named. The same constructors as the Darwin
module's, so a caller's mapping is written once.

<div class="doc-children"><h4>Constructors</h4><ul><li id="k-SysNotFound"><code><strong class="tok-constructor">SysNotFound</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysPermissionDenied"><code><strong class="tok-constructor">SysPermissionDenied</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysAlreadyExists"><code><strong class="tok-constructor">SysAlreadyExists</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysNotADirectory"><code><strong class="tok-constructor">SysNotADirectory</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIsADirectory"><code><strong class="tok-constructor">SysIsADirectory</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysInvalidName"><code><strong class="tok-constructor">SysInvalidName</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li><li id="k-SysIoError"><code><strong class="tok-constructor">SysIoError</strong> :: prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a></code></li></ul></div>
</div>
</article>

# Values

<article class="doc-entry" id="v-sys-close">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-close</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-close" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L983" title="View source at line 983">Source</a></span></div>
<div class="doc-body">

Close `fd`.

</div>
</article>

<article class="doc-entry" id="v-sys-cpath">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-cpath</strong> :: (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a>)</code><span class="doc-sig-links"><a href="#v-sys-cpath" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L941" title="View source at line 941">Source</a></span></div>
<div class="doc-body">

`s` as a C string, the same shape as the Darwin module's.

</div>
</article>

<article class="doc-entry" id="v-sys-create">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-create</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-create" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L964" title="View source at line 964">Source</a></span></div>
<div class="doc-body">

Create or truncate `path` for writing: the descriptor.

</div>
</article>

<article class="doc-entry" id="v-sys-error-of">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-error-of</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a>)</code><span class="doc-sig-links"><a href="#v-sys-error-of" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L918" title="View source at line 918">Source</a></span></div>
<div class="doc-body">

The kernel's negative return as the named vocabulary. The six numbers
are fixed by POSIX; anything else is `SysIoError`.

</div>
</article>

<article class="doc-entry" id="v-sys-fstat-into">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fstat-into</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))))</code><span class="doc-sig-links"><a href="#v-sys-fstat-into" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L1028" title="View source at line 1028">Source</a></span></div>
<div class="doc-body">

Fill `buf` with the raw `struct stat` of `path`. The layout belongs
to the caller that reads the fields out of it.

</div>
</article>

<article class="doc-entry" id="v-sys-fsync">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-fsync</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>))</code><span class="doc-sig-links"><a href="#v-sys-fsync" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L1021" title="View source at line 1021">Source</a></span></div>
<div class="doc-body">

Flush `fd` to the storage device.

</div>
</article>

<article class="doc-entry" id="v-sys-getpid">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-getpid</strong> :: forall (r: <span class="tok-constructor">Region</span>). ([<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)</code><span class="doc-sig-links"><a href="#v-sys-getpid" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L1037" title="View source at line 1037">Source</a></span></div>
<div class="doc-body">

This process's own id.

</div>
</article>

<article class="doc-entry" id="v-sys-lseek">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-lseek</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))))</code><span class="doc-sig-links"><a href="#v-sys-lseek" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L989" title="View source at line 989">Source</a></span></div>
<div class="doc-body">

Move `fd`'s offset.

</div>
</article>

<article class="doc-entry" id="v-sys-mkdir">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-mkdir</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-mkdir" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L1003" title="View source at line 1003">Source</a></span></div>
<div class="doc-body">

Create the directory `path`, one level.

</div>
</article>

<article class="doc-entry" id="v-sys-o-rdonly">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-o-rdonly</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-o-rdonly" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L93" title="View source at line 93">Source</a></span></div>
<div class="doc-body">

`O_RDONLY`.

</div>
</article>

<article class="doc-entry" id="v-sys-open-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-open-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-sys-open-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L958" title="View source at line 958">Source</a></span></div>
<div class="doc-body">

Open `path` for reading: the descriptor.

</div>
</article>

<article class="doc-entry" id="v-sys-read">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-read</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-read" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L970" title="View source at line 970">Source</a></span></div>
<div class="doc-body">

Read up to `count` bytes of `fd` into `buf` at `at`: the count read.

</div>
</article>

<article class="doc-entry" id="v-sys-rename">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-rename</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-rename" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L993" title="View source at line 993">Source</a></span></div>
<div class="doc-body">

Rename `from` onto `dst`, atomically.

</div>
</article>

<article class="doc-entry" id="v-sys-seek-end">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-end</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-end" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L110" title="View source at line 110">Source</a></span></div>
<div class="doc-body">

`SEEK_END`.

</div>
</article>

<article class="doc-entry" id="v-sys-seek-set">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-seek-set</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-sys-seek-set" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L106" title="View source at line 106">Source</a></span></div>
<div class="doc-body">

`SEEK_SET`.

</div>
</article>

<article class="doc-entry" id="v-sys-unlink">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-unlink</strong> :: forall (r: <span class="tok-constructor">Region</span>). (data/string.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/string/" title="String">String</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/reference/04-types-and-kinds/" title="Unit">Unit</a>)))</code><span class="doc-sig-links"><a href="#v-sys-unlink" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L1013" title="View source at line 1013">Source</a></span></div>
<div class="doc-body">

Remove the name `path` with `unlinkat`'s flag word: 0 removes a file
or a link, `sys-at-removedir` (0x200) an empty directory. The flag is
spelled out so the caller owns the choice.

</div>
</article>

<article class="doc-entry" id="v-sys-write">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">sys-write</strong> :: forall (r: <span class="tok-constructor">Region</span>). (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bytes/" title="Bytes">Bytes</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; [<a class="doc-type-link tok-constructor" href="/reference/09-effects-and-capabilities/" title="IO">IO</a> r] (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/result/#t-Result" title="Result">Result</a> prim/sys/linux.<a class="doc-type-link tok-constructor" href="/packages/stdlib/prim/sys/#t-SysError" title="SysError">SysError</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>)))))</code><span class="doc-sig-links"><a href="#v-sys-write" title="Permalink">#</a><a href="/packages/stdlib/prim/sys/linux/source/#L977" title="View source at line 977">Source</a></span></div>
<div class="doc-body">

Write up to `count` bytes of `buf` from `at` to `fd`: the count
written.

</div>
</article>
