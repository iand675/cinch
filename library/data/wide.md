# data/wide

Unboxed 128-bit integers with checked, wrapping and saturating arithmetic, bit operations, numeric conversions and explicit overflow policies.

<div class="doc-mod-bar"><div class="doc-mod-bar-primary"><span class="support-tag support-tag--current">cinch/stdlib</span> <code>import data/wide</code></div><div class="doc-mod-bar-links"><a href="/packages/stdlib/data/wide/source/">View source</a><a href="/packages/search/?q=%2Bdata/wide">Search module</a><a href="/reference-sources/data/wide.cinch" download="data/wide.cinch">Download .cinch</a><a href="/packages/stdlib/">All stdlib modules</a></div></div>

**Dependencies:** [algebra/arithmetic](algebra/arithmetic.md), [algebra/bits](algebra/bits.md), [data/int](data/int.md), [data/machine](data/machine.md), [data/nat](data/nat.md), [data/option](data/option.md), [prim/wide](prim/wide.md), [relation/eq](relation/eq.md), [relation/ord](relation/ord.md), [text/show](text/show.md).

<details class="doc-notes"><summary>Module notes</summary>

Data.Wide: the wide scalar types `I128` and `U128` and their
operations (design/wide-scalars.md).

The two types are the primitive types specification's optional
128-bit extension (section 2). Their names are kernel types like every
machine scalar's; their operations live here, in a module a program
imports explicitly (`import Data.Wide`), so the core prelude and every
existing program are unchanged. Names follow decision D6, as in
`Data.Machine`: `wrapping-add-i128`, `eq-u128`.

A wide value is unboxed: an LLVM `i128` in every local, parameter and
result, never a word. Overflow is never implicit, exactly as for the
narrower types: `wrapping` is two's complement wrap modulo 2^128 and
`saturating` clamps to the bounds.

The bounds carry no refinement: the refinement solver's integer sorts
are `i128` ranges, which cannot state `U128`'s maximum (2^128 - 1), so
`max-bound-u128 :: U128` is declared plain until the solver carries a
wider sort (design/wide-scalars.md section 4).

Phase 1 of the design lands in increments. This module carries what
the emitter lowers so far: bounds, the checked, wrapping and saturating
families of addition, subtraction, multiplication and negation, checked
division and remainder, the bitwise operations, checked and wrapping
shifts, rotates, bit inspection, comparison, conversions with every
other numeric type and with `Int` and `Nat`, and the `Eq`, `Ord`,
`Bits` and `Show` instances.

import data/option
import relation/eq
import relation/ord
import algebra/arithmetic
import algebra/bits
import data/int
import data/nat
import data/machine
import text/show
import prim/wide

export ArmAes
export WrappingAddI128, WrappingSubI128, WrappingMulI128, WrappingNegI128
export WrappingAddU128, WrappingSubU128, WrappingMulU128, WrappingNegU128
export SaturatingAddI128, SaturatingSubI128, SaturatingMulI128, SaturatingNegI128
export SaturatingAddU128, SaturatingSubU128, SaturatingMulU128, SaturatingNegU128
export bit-and-i128, bit-and-u128, bit-not-i128, bit-not-u128, bit-or-i128, bit-or-u128, bit-xor-i128, bit-xor-u128, checked-add-i128, checked-add-u128, checked-div-i128, checked-div-u128, checked-f32-to-i128, checked-f32-to-u128, checked-f64-to-i128, checked-f64-to-u128, checked-i128-to-i128, checked-i128-to-i16, checked-i128-to-i32, checked-i128-to-i64, checked-i128-to-i8, checked-i128-to-isize, checked-i128-to-u128, checked-i128-to-u16, checked-i128-to-u32, checked-i128-to-u64, checked-i128-to-u8, checked-i128-to-usize, checked-i16-to-i128, checked-i16-to-u128, checked-i32-to-i128, checked-i32-to-u128, checked-i64-to-i128, checked-i64-to-u128, checked-i8-to-i128, checked-i8-to-u128, checked-int-to-i128, checked-int-to-u128, checked-isize-to-i128, checked-isize-to-u128, checked-mul-i128, checked-mul-u128, checked-nat-to-i128, checked-nat-to-u128, checked-neg-i128, checked-neg-u128, checked-rem-i128, checked-rem-u128, checked-shl-i128, checked-shl-u128, checked-shr-i128, checked-shr-u128, checked-sub-i128, checked-sub-u128, checked-u128-to-i128, checked-u128-to-i16, checked-u128-to-i32, checked-u128-to-i64, checked-u128-to-i8, checked-u128-to-isize, checked-u128-to-u128, checked-u128-to-u16, checked-u128-to-u32, checked-u128-to-u64, checked-u128-to-u8, checked-u128-to-usize, checked-u16-to-i128, checked-u16-to-u128, checked-u32-to-i128, checked-u32-to-u128, checked-u64-to-i128, checked-u64-to-u128, checked-u8-to-i128, checked-u8-to-u128, checked-usize-to-i128, checked-usize-to-u128, count-ones-i128, count-ones-u128, eq-i128, eq-u128, ge-i128, ge-u128, gt-i128, gt-u128, i128-to-f32, i128-to-f64, i128-to-i128, i16-to-i128, i32-to-i128, i64-to-i128, i8-to-i128, int-from-i128, int-from-u128, int-to-i128, isize-to-i128, le-i128, le-u128, leading-zeros-i128, leading-zeros-u128, lt-i128, lt-u128, max-bound-i128, max-bound-u128, min-bound-i128, min-bound-u128, nat-from-u128, nat-to-u128, ne-i128, ne-u128, reverse-bits-i128, reverse-bits-u128, rotate-left-i128, rotate-left-u128, rotate-right-i128, rotate-right-u128, saturating-add-i128, saturating-add-u128, saturating-f32-to-i128, saturating-f32-to-u128, saturating-f64-to-i128, saturating-f64-to-u128, saturating-i128-to-i128, saturating-i128-to-i16, saturating-i128-to-i32, saturating-i128-to-i64, saturating-i128-to-i8, saturating-i128-to-isize, saturating-i128-to-u128, saturating-i128-to-u16, saturating-i128-to-u32, saturating-i128-to-u64, saturating-i128-to-u8, saturating-i128-to-usize, saturating-i16-to-i128, saturating-i16-to-u128, saturating-i32-to-i128, saturating-i32-to-u128, saturating-i64-to-i128, saturating-i64-to-u128, saturating-i8-to-i128, saturating-i8-to-u128, saturating-isize-to-i128, saturating-isize-to-u128, saturating-mul-i128, saturating-mul-u128, saturating-neg-i128, saturating-neg-u128, saturating-sub-i128, saturating-sub-u128, saturating-u128-to-i128, saturating-u128-to-i16, saturating-u128-to-i32, saturating-u128-to-i64, saturating-u128-to-i8, saturating-u128-to-isize, saturating-u128-to-u128, saturating-u128-to-u16, saturating-u128-to-u32, saturating-u128-to-u64, saturating-u128-to-u8, saturating-u128-to-usize, saturating-u16-to-i128, saturating-u16-to-u128, saturating-u32-to-i128, saturating-u32-to-u128, saturating-u64-to-i128, saturating-u64-to-u128, saturating-u8-to-i128, saturating-u8-to-u128, saturating-usize-to-i128, saturating-usize-to-u128, swap-bytes-i128, swap-bytes-u128, trailing-zeros-i128, trailing-zeros-u128, u128-to-f32, u128-to-f64, u128-to-u128, u16-to-i128, u16-to-u128, u32-to-i128, u32-to-u128, u64-to-i128, u64-to-u128, u8-to-i128, u8-to-u128, usize-to-i128, usize-to-u128, wrapping-add-i128, wrapping-add-u128, wrapping-i128-to-i128, wrapping-i128-to-i16, wrapping-i128-to-i32, wrapping-i128-to-i64, wrapping-i128-to-i8, wrapping-i128-to-isize, wrapping-i128-to-u128, wrapping-i128-to-u16, wrapping-i128-to-u32, wrapping-i128-to-u64, wrapping-i128-to-u8, wrapping-i128-to-usize, wrapping-i16-to-i128, wrapping-i16-to-u128, wrapping-i32-to-i128, wrapping-i32-to-u128, wrapping-i64-to-i128, wrapping-i64-to-u128, wrapping-i8-to-i128, wrapping-i8-to-u128, wrapping-isize-to-i128, wrapping-isize-to-u128, wrapping-mul-i128, wrapping-mul-u128, wrapping-neg-i128, wrapping-neg-u128, wrapping-shl-i128, wrapping-shl-u128, wrapping-shr-i128, wrapping-shr-u128, wrapping-sub-i128, wrapping-sub-u128, wrapping-u128-to-i128, wrapping-u128-to-i16, wrapping-u128-to-i32, wrapping-u128-to-i64, wrapping-u128-to-i8, wrapping-u128-to-isize, wrapping-u128-to-u128, wrapping-u128-to-u16, wrapping-u128-to-u32, wrapping-u128-to-u64, wrapping-u128-to-u8, wrapping-u128-to-usize, wrapping-u16-to-i128, wrapping-u16-to-u128, wrapping-u32-to-i128, wrapping-u32-to-u128, wrapping-u64-to-i128, wrapping-u64-to-u128, wrapping-u8-to-i128, wrapping-u8-to-u128, wrapping-usize-to-i128, wrapping-usize-to-u128

export div-u128, rem-u128
export simd-bitselect
export simd-u8x16-splat, simd-u8x16-add, simd-u8x16-sub, simd-u8x16-cmpeq, simd-u8x16-cmplt, simd-u8x16-cmpgt, simd-u8x16-movemask
export simd-u16x8-splat, simd-u16x8-add, simd-u16x8-sub, simd-u16x8-mul, simd-u16x8-shl, simd-u16x8-shr, simd-i16x8-ashr, simd-u16x8-cmpeq, simd-u16x8-cmplt, simd-i16x8-cmplt, simd-i16x8-smin, simd-i16x8-smax
export simd-u32x4-splat, simd-u32x4-add, simd-u32x4-sub, simd-u32x4-mul, simd-u32x4-shl, simd-u32x4-shr, simd-i32x4-ashr, simd-u32x4-rotl, simd-u32x4-rotr, simd-i32x4-smin, simd-i32x4-smax, simd-u32x4-cmpeq, simd-u32x4-cmplt, simd-u32x4-pack
export simd-u64x2-splat, simd-u64x2-add, simd-u64x2-sub, simd-u64x2-shl, simd-u64x2-shr, simd-u64x2-rotl, simd-u64x2-rotr, simd-u64x2-pack
export aes-enc-round, aes-enc-last, aes-dec-round, aes-dec-last, clmul-u64, cpu-has-aes, cpu-has-clmul

I128 (128 bits).
min-bound-i128: I128
min-bound-i128 = -170141183460469231731687303715884105728
max-bound-i128: I128
max-bound-i128 = 170141183460469231731687303715884105727
prim wrapping-add-i128: I128 -> I128 -> I128
  llvm {
    %r = add i128 %0, %1
    ret i128 %r
  } justify verify
prim wrapping-sub-i128: I128 -> I128 -> I128
  llvm {
    %r = sub i128 %0, %1
    ret i128 %r
  } justify verify
prim wrapping-mul-i128: I128 -> I128 -> I128
  llvm {
    %r = mul i128 %0, %1
    ret i128 %r
  } justify verify
spec wrapping-neg-i128-spec: I128 -> I128
wrapping-neg-i128-spec x = wrapping-sub-i128 0 x
prim wrapping-neg-i128: I128 -> I128 spec wrapping-neg-i128-spec
  llvm {
    %r = sub i128 0, %0
    ret i128 %r
  } justify verify
prim saturating-add-i128: I128 -> I128 -> I128
  llvm {
    %r = call i128 @llvm.sadd.sat.i128(i128 %0, i128 %1)
    ret i128 %r
  } justify verify
prim saturating-sub-i128: I128 -> I128 -> I128
  llvm {
    %r = call i128 @llvm.ssub.sat.i128(i128 %0, i128 %1)
    ret i128 %r
  } justify verify
prim saturating-mul-i128: I128 -> I128 -> I128
  llvm {
    %res = call { i128, i1 } @llvm.smul.with.overflow.i128(i128 %0, i128 %1)
    %val = extractvalue { i128, i1 } %res, 0
    %ov = extractvalue { i128, i1 } %res, 1
    %sa = icmp slt i128 %0, 0
    %sb = icmp slt i128 %1, 0
    %same = icmp eq i1 %sa, %sb
    %bound = select i1 %same, i128 170141183460469231731687303715884105727, i128 -170141183460469231731687303715884105728
    %r = select i1 %ov, i128 %bound, i128 %val
    ret i128 %r
  } justify verify
prim ov-add-i128: I128 -> I128 -> Bool
  llvm {
    %res = call { i128, i1 } @llvm.sadd.with.overflow.i128(i128 %0, i128 %1)
    %ov = extractvalue { i128, i1 } %res, 1
    %r = zext i1 %ov to i8
    ret i8 %r
  } justify verify
prim ov-sub-i128: I128 -> I128 -> Bool
  llvm {
    %res = call { i128, i1 } @llvm.ssub.with.overflow.i128(i128 %0, i128 %1)
    %ov = extractvalue { i128, i1 } %res, 1
    %r = zext i1 %ov to i8
    ret i8 %r
  } justify verify
prim ov-mul-i128: I128 -> I128 -> Bool
  llvm {
    %res = call { i128, i1 } @llvm.smul.with.overflow.i128(i128 %0, i128 %1)
    %ov = extractvalue { i128, i1 } %res, 1
    %r = zext i1 %ov to i8
    ret i8 %r
  } justify verify
Signed 128-bit division/remainder: precondition rules out LLVM immediate UB
(`%1 == 0` or `%0 == MIN && %1 == -1`), so no `unsafe` trust boundary is needed.
prim raw-sdiv-i128: (a: I128) -> { r: I128 | r /= 0 && Not (a == -170141183460469231731687303715884105728 && r == -1) } -> I128
  llvm {
    %r = sdiv i128 %0, %1
    ret i128 %r
  } justify verify
prim raw-srem-i128: (a: I128) -> { r: I128 | r /= 0 && Not (a == -170141183460469231731687303715884105728 && r == -1) } -> I128
  llvm {
    %r = srem i128 %0, %1
    ret i128 %r
  } justify verify
prim bit-and-i128: I128 -> I128 -> I128
  llvm {
    %r = and i128 %0, %1
    ret i128 %r
  } justify verify
prim bit-or-i128: I128 -> I128 -> I128
  llvm {
    %r = or i128 %0, %1
    ret i128 %r
  } justify verify
prim bit-xor-i128: I128 -> I128 -> I128
  llvm {
    %r = xor i128 %0, %1
    ret i128 %r
  } justify verify
spec bit-not-i128-spec: I128 -> I128
bit-not-i128-spec x = bit-xor-i128 x (-1)
prim bit-not-i128: I128 -> I128 spec bit-not-i128-spec
  llvm {
    %r = xor i128 %0, -1
    ret i128 %r
  } justify verify
prim wrapping-shl-i128: I128 -> U32 -> I128
  llvm {
    %m = and i32 %1, 127
    %s = zext i32 %m to i128
    %r = shl i128 %0, %s
    ret i128 %r
  } justify verify
prim wrapping-shr-i128: I128 -> U32 -> I128
  llvm {
    %m = and i32 %1, 127
    %s = zext i32 %m to i128
    %r = ashr i128 %0, %s
    ret i128 %r
  } justify verify
prim rotate-left-i128: I128 -> U32 -> I128
  llvm {
    %s = zext i32 %1 to i128
    %r = call i128 @llvm.fshl.i128(i128 %0, i128 %0, i128 %s)
    ret i128 %r
  } justify verify
prim rotate-right-i128: I128 -> U32 -> I128
  llvm {
    %s = zext i32 %1 to i128
    %r = call i128 @llvm.fshr.i128(i128 %0, i128 %0, i128 %s)
    ret i128 %r
  } justify verify
prim count-ones-i128: I128 -> { r: U32 | 0 <= r && r <= 128 }
  llvm {
    %c = call i128 @llvm.ctpop.i128(i128 %0)
    %r = trunc i128 %c to i32
    ret i32 %r
  } justify verify
prim leading-zeros-i128: I128 -> { r: U32 | 0 <= r && r <= 128 }
  llvm {
    %c = call i128 @llvm.ctlz.i128(i128 %0, i1 false)
    %r = trunc i128 %c to i32
    ret i32 %r
  } justify verify
prim trailing-zeros-i128: I128 -> { r: U32 | 0 <= r && r <= 128 }
  llvm {
    %c = call i128 @llvm.cttz.i128(i128 %0, i1 false)
    %r = trunc i128 %c to i32
    ret i32 %r
  } justify verify
prim reverse-bits-i128: I128 -> I128
  llvm {
    %r = call i128 @llvm.bitreverse.i128(i128 %0)
    ret i128 %r
  } justify verify
prim swap-bytes-i128: I128 -> I128
  llvm {
    %r = call i128 @llvm.bswap.i128(i128 %0)
    ret i128 %r
  } justify verify
prim eq-i128: I128 -> I128 -> Bool
  llvm {
    %c = icmp eq i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim ne-i128: I128 -> I128 -> Bool
  llvm {
    %c = icmp ne i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim lt-i128: I128 -> I128 -> Bool
  llvm {
    %c = icmp slt i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim le-i128: I128 -> I128 -> Bool
  llvm {
    %c = icmp sle i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim gt-i128: I128 -> I128 -> Bool
  llvm {
    %c = icmp sgt i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim ge-i128: I128 -> I128 -> Bool
  llvm {
    %c = icmp sge i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
checked-add-i128: I128 -> I128 -> Option I128
checked-add-i128 x y = if ov-add-i128 x y then None else Some (wrapping-add-i128 x y)
checked-sub-i128: I128 -> I128 -> Option I128
checked-sub-i128 x y = if ov-sub-i128 x y then None else Some (wrapping-sub-i128 x y)
checked-mul-i128: I128 -> I128 -> Option I128
checked-mul-i128 x y = if ov-mul-i128 x y then None else Some (wrapping-mul-i128 x y)
checked-neg-i128: I128 -> Option I128
checked-neg-i128 x = if eq-i128 x min-bound-i128 then None else Some (wrapping-neg-i128 x)
saturating-neg-i128: I128 -> I128
saturating-neg-i128 x = if eq-i128 x min-bound-i128 then max-bound-i128 else wrapping-neg-i128 x
checked-div-i128: I128 -> I128 -> Option I128
checked-div-i128 x y = case decide (y /= 0 && Not (x == -170141183460469231731687303715884105728 && y == -1)) of
  Yes _ -> Some (raw-sdiv-i128 x y)
  No _ -> None
checked-rem-i128: I128 -> I128 -> Option I128
checked-rem-i128 x y = case decide (y /= 0 && Not (x == -170141183460469231731687303715884105728 && y == -1)) of
  Yes _ -> Some (raw-srem-i128 x y)
  No _ -> None
checked-shl-i128: I128 -> U32 -> Option I128
checked-shl-i128 x n = if lt-u32 n 128 then Some (wrapping-shl-i128 x n) else None
checked-shr-i128: I128 -> U32 -> Option I128
checked-shr-i128 x n = if lt-u32 n 128 then Some (wrapping-shr-i128 x n) else None

U128 (128 bits).
min-bound-u128: U128
min-bound-u128 = 0
max-bound-u128: U128
max-bound-u128 = 340282366920938463463374607431768211455
prim wrapping-add-u128: U128 -> U128 -> U128
  llvm {
    %r = add i128 %0, %1
    ret i128 %r
  } justify verify
prim wrapping-sub-u128: U128 -> U128 -> U128
  llvm {
    %r = sub i128 %0, %1
    ret i128 %r
  } justify verify
prim wrapping-mul-u128: U128 -> U128 -> U128
  llvm {
    %r = mul i128 %0, %1
    ret i128 %r
  } justify verify
spec wrapping-neg-u128-spec: U128 -> U128
wrapping-neg-u128-spec x = wrapping-sub-u128 0 x
prim wrapping-neg-u128: U128 -> U128 spec wrapping-neg-u128-spec
  llvm {
    %r = sub i128 0, %0
    ret i128 %r
  } justify verify
prim saturating-add-u128: U128 -> U128 -> U128
  llvm {
    %r = call i128 @llvm.uadd.sat.i128(i128 %0, i128 %1)
    ret i128 %r
  } justify verify
prim saturating-sub-u128: U128 -> U128 -> U128
  llvm {
    %r = call i128 @llvm.usub.sat.i128(i128 %0, i128 %1)
    ret i128 %r
  } justify verify
prim saturating-mul-u128: U128 -> U128 -> U128
  llvm {
    %res = call { i128, i1 } @llvm.umul.with.overflow.i128(i128 %0, i128 %1)
    %val = extractvalue { i128, i1 } %res, 0
    %ov = extractvalue { i128, i1 } %res, 1
    %r = select i1 %ov, i128 -1, i128 %val
    ret i128 %r
  } justify verify
prim ov-add-u128: U128 -> U128 -> Bool
  llvm {
    %res = call { i128, i1 } @llvm.uadd.with.overflow.i128(i128 %0, i128 %1)
    %ov = extractvalue { i128, i1 } %res, 1
    %r = zext i1 %ov to i8
    ret i8 %r
  } justify verify
prim ov-sub-u128: U128 -> U128 -> Bool
  llvm {
    %res = call { i128, i1 } @llvm.usub.with.overflow.i128(i128 %0, i128 %1)
    %ov = extractvalue { i128, i1 } %res, 1
    %r = zext i1 %ov to i8
    ret i8 %r
  } justify verify
prim ov-mul-u128: U128 -> U128 -> Bool
  llvm {
    %res = call { i128, i1 } @llvm.umul.with.overflow.i128(i128 %0, i128 %1)
    %ov = extractvalue { i128, i1 } %res, 1
    %r = zext i1 %ov to i8
    ret i8 %r
  } justify verify
Unsigned 128-bit division/remainder: `udiv`/`urem` have immediate LLVM UB
when `%1 == 0`, so the underlying prims require a `refined (r /= 0) U128`
divisor (verifiable without `unsafe`) and `div-u128`/`rem-u128` expose
the same `using (b /= 0)` interface as `Data.Machine.div-u64`.
prim raw-div-u128: U128 -> { r: U128 | r /= 0 } -> U128
  llvm {
    %r = udiv i128 %0, %1
    ret i128 %r
  } justify verify
prim raw-rem-u128: U128 -> { r: U128 | r /= 0 } -> U128
  llvm {
    %r = urem i128 %0, %1
    ret i128 %r
  } justify verify
div-u128: (b /= 0) => U128 -> (b: U128) -> U128
div-u128 a b = raw-div-u128 a b
rem-u128: (b /= 0) => U128 -> (b: U128) -> U128
rem-u128 a b = raw-rem-u128 a b
prim bit-or-u128: U128 -> U128 -> U128
  llvm {
    %r = or i128 %0, %1
    ret i128 %r
  } justify verify
prim bit-xor-u128: U128 -> U128 -> U128
  llvm {
    %r = xor i128 %0, %1
    ret i128 %r
  } justify verify
spec bit-not-u128-spec: U128 -> U128
bit-not-u128-spec x = bit-xor-u128 x (wrapping-sub-u128 0 1)
prim bit-not-u128: U128 -> U128 spec bit-not-u128-spec
  llvm {
    %r = xor i128 %0, -1
    ret i128 %r
  } justify verify
prim wrapping-shl-u128: U128 -> U32 -> U128
  llvm {
    %m = and i32 %1, 127
    %s = zext i32 %m to i128
    %r = shl i128 %0, %s
    ret i128 %r
  } justify verify
prim wrapping-shr-u128: U128 -> U32 -> U128
  llvm {
    %m = and i32 %1, 127
    %s = zext i32 %m to i128
    %r = lshr i128 %0, %s
    ret i128 %r
  } justify verify
prim rotate-left-u128: U128 -> U32 -> U128
  llvm {
    %s = zext i32 %1 to i128
    %r = call i128 @llvm.fshl.i128(i128 %0, i128 %0, i128 %s)
    ret i128 %r
  } justify verify
prim rotate-right-u128: U128 -> U32 -> U128
  llvm {
    %s = zext i32 %1 to i128
    %r = call i128 @llvm.fshr.i128(i128 %0, i128 %0, i128 %s)
    ret i128 %r
  } justify verify
prim count-ones-u128: U128 -> { r: U32 | 0 <= r && r <= 128 }
  llvm {
    %c = call i128 @llvm.ctpop.i128(i128 %0)
    %r = trunc i128 %c to i32
    ret i32 %r
  } justify verify
prim leading-zeros-u128: U128 -> { r: U32 | 0 <= r && r <= 128 }
  llvm {
    %c = call i128 @llvm.ctlz.i128(i128 %0, i1 false)
    %r = trunc i128 %c to i32
    ret i32 %r
  } justify verify
prim trailing-zeros-u128: U128 -> { r: U32 | 0 <= r && r <= 128 }
  llvm {
    %c = call i128 @llvm.cttz.i128(i128 %0, i1 false)
    %r = trunc i128 %c to i32
    ret i32 %r
  } justify verify
prim reverse-bits-u128: U128 -> U128
  llvm {
    %r = call i128 @llvm.bitreverse.i128(i128 %0)
    ret i128 %r
  } justify verify
prim swap-bytes-u128: U128 -> U128
  llvm {
    %r = call i128 @llvm.bswap.i128(i128 %0)
    ret i128 %r
  } justify verify
prim eq-u128: U128 -> U128 -> Bool
  llvm {
    %c = icmp eq i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim ne-u128: U128 -> U128 -> Bool
  llvm {
    %c = icmp ne i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim lt-u128: U128 -> U128 -> Bool
  llvm {
    %c = icmp ult i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim le-u128: U128 -> U128 -> Bool
  llvm {
    %c = icmp ule i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim gt-u128: U128 -> U128 -> Bool
  llvm {
    %c = icmp ugt i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
prim ge-u128: U128 -> U128 -> Bool
  llvm {
    %c = icmp uge i128 %0, %1
    %r = zext i1 %c to i8
    ret i8 %r
  } justify verify
checked-add-u128: U128 -> U128 -> Option U128
checked-add-u128 x y = if ov-add-u128 x y then None else Some (wrapping-add-u128 x y)
checked-sub-u128: U128 -> U128 -> Option U128
checked-sub-u128 x y = if ov-sub-u128 x y then None else Some (wrapping-sub-u128 x y)
checked-mul-u128: U128 -> U128 -> Option U128
checked-mul-u128 x y = if ov-mul-u128 x y then None else Some (wrapping-mul-u128 x y)
checked-neg-u128: U128 -> Option U128
checked-neg-u128 x = if eq-u128 x 0 then Some 0 else None
saturating-neg-u128: U128 -> U128
saturating-neg-u128 x = 0
checked-div-u128: U128 -> U128 -> Option U128
checked-div-u128 x y = case decide (y /= 0) of
  Yes _ -> Some (div-u128 x y)
  No _ -> None
checked-rem-u128: U128 -> U128 -> Option U128
checked-rem-u128 x y = case decide (y /= 0) of
  Yes _ -> Some (rem-u128 x y)
  No _ -> None
checked-shl-u128: U128 -> U32 -> Option U128
checked-shl-u128 x n = if lt-u32 n 128 then Some (wrapping-shl-u128 x n) else None
checked-shr-u128: U128 -> U32 -> Option U128
checked-shr-u128 x n = if lt-u32 n 128 then Some (wrapping-shr-u128 x n) else None

Conversions with every numeric type.
prim wrapping-i128-to-u128: I128 -> U128
  llvm {
    ret i128 %0
  } justify verify
prim wrapping-u128-to-i128: U128 -> I128
  llvm {
    ret i128 %0
  } justify verify
i128-to-i128: I128 -> I128
i128-to-i128 x = x
checked-i128-to-i128: I128 -> Option I128
checked-i128-to-i128 x = Some x
saturating-i128-to-i128: I128 -> I128
saturating-i128-to-i128 x = x
wrapping-i128-to-i128: I128 -> I128
wrapping-i128-to-i128 x = x
checked-i128-to-u128: I128 -> Option U128
checked-i128-to-u128 x = if lt-i128 x 0 then None else Some (wrapping-i128-to-u128 x)
saturating-i128-to-u128: I128 -> U128
saturating-i128-to-u128 x = if lt-i128 x 0 then 0 else wrapping-i128-to-u128 x
u128-to-u128: U128 -> U128
u128-to-u128 x = x
checked-u128-to-u128: U128 -> Option U128
checked-u128-to-u128 x = Some x
saturating-u128-to-u128: U128 -> U128
saturating-u128-to-u128 x = x
wrapping-u128-to-u128: U128 -> U128
wrapping-u128-to-u128 x = x
checked-u128-to-i128: U128 -> Option I128
checked-u128-to-i128 x = if gt-u128 x 170141183460469231731687303715884105727 then None else Some (wrapping-u128-to-i128 x)
saturating-u128-to-i128: U128 -> I128
saturating-u128-to-i128 x = if gt-u128 x 170141183460469231731687303715884105727 then max-bound-i128 else wrapping-u128-to-i128 x
prim i8-to-i128: (x: I8) -> { r: I128 | InRange (-128) 127 r && r == x }
  llvm {
    %r = sext i8 %0 to i128
    ret i128 %r
  } justify verify
checked-i8-to-i128: I8 -> Option I128
checked-i8-to-i128 x = Some (i8-to-i128 x)
saturating-i8-to-i128: I8 -> I128
saturating-i8-to-i128 x = i8-to-i128 x
wrapping-i8-to-i128: I8 -> I128
wrapping-i8-to-i128 x = i8-to-i128 x
wrapping-i8-to-u128: I8 -> U128
wrapping-i8-to-u128 x = wrapping-i128-to-u128 (i8-to-i128 x)
checked-i8-to-u128: I8 -> Option U128
checked-i8-to-u128 x = checked-i128-to-u128 (i8-to-i128 x)
saturating-i8-to-u128: I8 -> U128
saturating-i8-to-u128 x = saturating-i128-to-u128 (i8-to-i128 x)
prim i16-to-i128: (x: I16) -> { r: I128 | InRange (-32768) 32767 r && r == x }
  llvm {
    %r = sext i16 %0 to i128
    ret i128 %r
  } justify verify
checked-i16-to-i128: I16 -> Option I128
checked-i16-to-i128 x = Some (i16-to-i128 x)
saturating-i16-to-i128: I16 -> I128
saturating-i16-to-i128 x = i16-to-i128 x
wrapping-i16-to-i128: I16 -> I128
wrapping-i16-to-i128 x = i16-to-i128 x
wrapping-i16-to-u128: I16 -> U128
wrapping-i16-to-u128 x = wrapping-i128-to-u128 (i16-to-i128 x)
checked-i16-to-u128: I16 -> Option U128
checked-i16-to-u128 x = checked-i128-to-u128 (i16-to-i128 x)
saturating-i16-to-u128: I16 -> U128
saturating-i16-to-u128 x = saturating-i128-to-u128 (i16-to-i128 x)
prim i32-to-i128: (x: I32) -> { r: I128 | InRange (-2147483648) 2147483647 r && r == x }
  llvm {
    %r = sext i32 %0 to i128
    ret i128 %r
  } justify verify
checked-i32-to-i128: I32 -> Option I128
checked-i32-to-i128 x = Some (i32-to-i128 x)
saturating-i32-to-i128: I32 -> I128
saturating-i32-to-i128 x = i32-to-i128 x
wrapping-i32-to-i128: I32 -> I128
wrapping-i32-to-i128 x = i32-to-i128 x
wrapping-i32-to-u128: I32 -> U128
wrapping-i32-to-u128 x = wrapping-i128-to-u128 (i32-to-i128 x)
checked-i32-to-u128: I32 -> Option U128
checked-i32-to-u128 x = checked-i128-to-u128 (i32-to-i128 x)
saturating-i32-to-u128: I32 -> U128
saturating-i32-to-u128 x = saturating-i128-to-u128 (i32-to-i128 x)
prim i64-to-i128: (x: I64) -> { r: I128 | InRange (-9223372036854775808) 9223372036854775807 r && r == x }
  llvm {
    %r = sext i64 %0 to i128
    ret i128 %r
  } justify verify
checked-i64-to-i128: I64 -> Option I128
checked-i64-to-i128 x = Some (i64-to-i128 x)
saturating-i64-to-i128: I64 -> I128
saturating-i64-to-i128 x = i64-to-i128 x
wrapping-i64-to-i128: I64 -> I128
wrapping-i64-to-i128 x = i64-to-i128 x
wrapping-i64-to-u128: I64 -> U128
wrapping-i64-to-u128 x = wrapping-i128-to-u128 (i64-to-i128 x)
checked-i64-to-u128: I64 -> Option U128
checked-i64-to-u128 x = checked-i128-to-u128 (i64-to-i128 x)
saturating-i64-to-u128: I64 -> U128
saturating-i64-to-u128 x = saturating-i128-to-u128 (i64-to-i128 x)
prim u8-to-u128: (x: U8) -> { r: U128 | 0 <= r && r <= 255 && r == x }
  llvm {
    %r = zext i8 %0 to i128
    ret i128 %r
  } justify verify
u8-to-i128: U8 -> I128
u8-to-i128 x = wrapping-u128-to-i128 (u8-to-u128 x)
checked-u8-to-i128: U8 -> Option I128
checked-u8-to-i128 x = Some (u8-to-i128 x)
saturating-u8-to-i128: U8 -> I128
saturating-u8-to-i128 x = u8-to-i128 x
wrapping-u8-to-i128: U8 -> I128
wrapping-u8-to-i128 x = u8-to-i128 x
checked-u8-to-u128: U8 -> Option U128
checked-u8-to-u128 x = Some (u8-to-u128 x)
saturating-u8-to-u128: U8 -> U128
saturating-u8-to-u128 x = u8-to-u128 x
wrapping-u8-to-u128: U8 -> U128
wrapping-u8-to-u128 x = u8-to-u128 x
prim u16-to-u128: (x: U16) -> { r: U128 | 0 <= r && r <= 65535 && r == x }
  llvm {
    %r = zext i16 %0 to i128
    ret i128 %r
  } justify verify
u16-to-i128: U16 -> I128
u16-to-i128 x = wrapping-u128-to-i128 (u16-to-u128 x)
checked-u16-to-i128: U16 -> Option I128
checked-u16-to-i128 x = Some (u16-to-i128 x)
saturating-u16-to-i128: U16 -> I128
saturating-u16-to-i128 x = u16-to-i128 x
wrapping-u16-to-i128: U16 -> I128
wrapping-u16-to-i128 x = u16-to-i128 x
checked-u16-to-u128: U16 -> Option U128
checked-u16-to-u128 x = Some (u16-to-u128 x)
saturating-u16-to-u128: U16 -> U128
saturating-u16-to-u128 x = u16-to-u128 x
wrapping-u16-to-u128: U16 -> U128
wrapping-u16-to-u128 x = u16-to-u128 x
prim u32-to-u128: (x: U32) -> { r: U128 | 0 <= r && r <= 4294967295 && r == x }
  llvm {
    %r = zext i32 %0 to i128
    ret i128 %r
  } justify verify
u32-to-i128: U32 -> I128
u32-to-i128 x = wrapping-u128-to-i128 (u32-to-u128 x)
checked-u32-to-i128: U32 -> Option I128
checked-u32-to-i128 x = Some (u32-to-i128 x)
saturating-u32-to-i128: U32 -> I128
saturating-u32-to-i128 x = u32-to-i128 x
wrapping-u32-to-i128: U32 -> I128
wrapping-u32-to-i128 x = u32-to-i128 x
checked-u32-to-u128: U32 -> Option U128
checked-u32-to-u128 x = Some (u32-to-u128 x)
saturating-u32-to-u128: U32 -> U128
saturating-u32-to-u128 x = u32-to-u128 x
wrapping-u32-to-u128: U32 -> U128
wrapping-u32-to-u128 x = u32-to-u128 x
prim u64-to-u128: (x: U64) -> { r: U128 | 0 <= r && r <= 18446744073709551615 && r == x }
  llvm {
    %r = zext i64 %0 to i128
    ret i128 %r
  } justify verify
u64-to-i128: U64 -> I128
u64-to-i128 x = wrapping-u128-to-i128 (u64-to-u128 x)
checked-u64-to-i128: U64 -> Option I128
checked-u64-to-i128 x = Some (u64-to-i128 x)
saturating-u64-to-i128: U64 -> I128
saturating-u64-to-i128 x = u64-to-i128 x
wrapping-u64-to-i128: U64 -> I128
wrapping-u64-to-i128 x = u64-to-i128 x
checked-u64-to-u128: U64 -> Option U128
checked-u64-to-u128 x = Some (u64-to-u128 x)
saturating-u64-to-u128: U64 -> U128
saturating-u64-to-u128 x = u64-to-u128 x
wrapping-u64-to-u128: U64 -> U128
wrapping-u64-to-u128 x = u64-to-u128 x
usize-to-i128: Usize -> I128
usize-to-i128 x = u64-to-i128 (usize-to-u64 x)
checked-usize-to-i128: Usize -> Option I128
checked-usize-to-i128 x = Some (usize-to-i128 x)
saturating-usize-to-i128: Usize -> I128
saturating-usize-to-i128 x = usize-to-i128 x
wrapping-usize-to-i128: Usize -> I128
wrapping-usize-to-i128 x = usize-to-i128 x
usize-to-u128: Usize -> U128
usize-to-u128 x = u64-to-u128 (usize-to-u64 x)
checked-usize-to-u128: Usize -> Option U128
checked-usize-to-u128 x = Some (usize-to-u128 x)
saturating-usize-to-u128: Usize -> U128
saturating-usize-to-u128 x = usize-to-u128 x
wrapping-usize-to-u128: Usize -> U128
wrapping-usize-to-u128 x = usize-to-u128 x
isize-to-i128: Isize -> I128
isize-to-i128 x = i64-to-i128 (isize-to-i64 x)
checked-isize-to-i128: Isize -> Option I128
checked-isize-to-i128 x = Some (isize-to-i128 x)
saturating-isize-to-i128: Isize -> I128
saturating-isize-to-i128 x = isize-to-i128 x
wrapping-isize-to-i128: Isize -> I128
wrapping-isize-to-i128 x = isize-to-i128 x
checked-isize-to-u128: Isize -> Option U128
checked-isize-to-u128 x = checked-i128-to-u128 (isize-to-i128 x)
saturating-isize-to-u128: Isize -> U128
saturating-isize-to-u128 x = saturating-i128-to-u128 (isize-to-i128 x)
wrapping-isize-to-u128: Isize -> U128
wrapping-isize-to-u128 x = wrapping-i128-to-u128 (isize-to-i128 x)
prim wrapping-i128-to-i8: I128 -> I8
  llvm {
    %r = trunc i128 %0 to i8
    ret i8 %r
  } justify verify
checked-i128-to-i8: I128 -> Option I8
checked-i128-to-i8 x = if lt-i128 x (-128) || gt-i128 x 127 then None else Some (wrapping-i128-to-i8 x)
saturating-i128-to-i8: I128 -> I8
saturating-i128-to-i8 x = if lt-i128 x (-128) then min-bound-i8 else if gt-i128 x 127 then max-bound-i8 else wrapping-i128-to-i8 x
prim wrapping-u128-to-i8: U128 -> I8
  llvm {
    %r = trunc i128 %0 to i8
    ret i8 %r
  } justify verify
checked-u128-to-i8: U128 -> Option I8
checked-u128-to-i8 x = if gt-u128 x 127 then None else Some (wrapping-u128-to-i8 x)
saturating-u128-to-i8: U128 -> I8
saturating-u128-to-i8 x = if gt-u128 x 127 then max-bound-i8 else wrapping-u128-to-i8 x
prim wrapping-i128-to-i16: I128 -> I16
  llvm {
    %r = trunc i128 %0 to i16
    ret i16 %r
  } justify verify
checked-i128-to-i16: I128 -> Option I16
checked-i128-to-i16 x = if lt-i128 x (-32768) || gt-i128 x 32767 then None else Some (wrapping-i128-to-i16 x)
saturating-i128-to-i16: I128 -> I16
saturating-i128-to-i16 x = if lt-i128 x (-32768) then min-bound-i16 else if gt-i128 x 32767 then max-bound-i16 else wrapping-i128-to-i16 x
prim wrapping-u128-to-i16: U128 -> I16
  llvm {
    %r = trunc i128 %0 to i16
    ret i16 %r
  } justify verify
checked-u128-to-i16: U128 -> Option I16
checked-u128-to-i16 x = if gt-u128 x 32767 then None else Some (wrapping-u128-to-i16 x)
saturating-u128-to-i16: U128 -> I16
saturating-u128-to-i16 x = if gt-u128 x 32767 then max-bound-i16 else wrapping-u128-to-i16 x
prim wrapping-i128-to-i32: I128 -> I32
  llvm {
    %r = trunc i128 %0 to i32
    ret i32 %r
  } justify verify
checked-i128-to-i32: I128 -> Option I32
checked-i128-to-i32 x = if lt-i128 x (-2147483648) || gt-i128 x 2147483647 then None else Some (wrapping-i128-to-i32 x)
saturating-i128-to-i32: I128 -> I32
saturating-i128-to-i32 x = if lt-i128 x (-2147483648) then min-bound-i32 else if gt-i128 x 2147483647 then max-bound-i32 else wrapping-i128-to-i32 x
prim wrapping-u128-to-i32: U128 -> I32
  llvm {
    %r = trunc i128 %0 to i32
    ret i32 %r
  } justify verify
checked-u128-to-i32: U128 -> Option I32
checked-u128-to-i32 x = if gt-u128 x 2147483647 then None else Some (wrapping-u128-to-i32 x)
saturating-u128-to-i32: U128 -> I32
saturating-u128-to-i32 x = if gt-u128 x 2147483647 then max-bound-i32 else wrapping-u128-to-i32 x
prim wrapping-i128-to-i64: I128 -> I64
  llvm {
    %r = trunc i128 %0 to i64
    ret i64 %r
  } justify verify
checked-i128-to-i64: I128 -> Option I64
checked-i128-to-i64 x = if lt-i128 x (-9223372036854775808) || gt-i128 x 9223372036854775807 then None else Some (wrapping-i128-to-i64 x)
saturating-i128-to-i64: I128 -> I64
saturating-i128-to-i64 x = if lt-i128 x (-9223372036854775808) then min-bound-i64 else if gt-i128 x 9223372036854775807 then max-bound-i64 else wrapping-i128-to-i64 x
prim wrapping-u128-to-i64: U128 -> I64
  llvm {
    %r = trunc i128 %0 to i64
    ret i64 %r
  } justify verify
checked-u128-to-i64: U128 -> Option I64
checked-u128-to-i64 x = if gt-u128 x 9223372036854775807 then None else Some (wrapping-u128-to-i64 x)
saturating-u128-to-i64: U128 -> I64
saturating-u128-to-i64 x = if gt-u128 x 9223372036854775807 then max-bound-i64 else wrapping-u128-to-i64 x
prim wrapping-i128-to-u8: I128 -> U8
  llvm {
    %r = trunc i128 %0 to i8
    ret i8 %r
  } justify verify
checked-i128-to-u8: I128 -> Option U8
checked-i128-to-u8 x = if lt-i128 x 0 || gt-i128 x 255 then None else Some (wrapping-i128-to-u8 x)
saturating-i128-to-u8: I128 -> U8
saturating-i128-to-u8 x = if lt-i128 x 0 then 0 else if gt-i128 x 255 then max-bound-u8 else wrapping-i128-to-u8 x
prim wrapping-u128-to-u8: U128 -> U8
  llvm {
    %r = trunc i128 %0 to i8
    ret i8 %r
  } justify verify
checked-u128-to-u8: U128 -> Option U8
checked-u128-to-u8 x = if gt-u128 x 255 then None else Some (wrapping-u128-to-u8 x)
saturating-u128-to-u8: U128 -> U8
saturating-u128-to-u8 x = if gt-u128 x 255 then max-bound-u8 else wrapping-u128-to-u8 x
prim wrapping-i128-to-u16: I128 -> U16
  llvm {
    %r = trunc i128 %0 to i16
    ret i16 %r
  } justify verify
checked-i128-to-u16: I128 -> Option U16
checked-i128-to-u16 x = if lt-i128 x 0 || gt-i128 x 65535 then None else Some (wrapping-i128-to-u16 x)
saturating-i128-to-u16: I128 -> U16
saturating-i128-to-u16 x = if lt-i128 x 0 then 0 else if gt-i128 x 65535 then max-bound-u16 else wrapping-i128-to-u16 x
prim wrapping-u128-to-u16: U128 -> U16
  llvm {
    %r = trunc i128 %0 to i16
    ret i16 %r
  } justify verify
checked-u128-to-u16: U128 -> Option U16
checked-u128-to-u16 x = if gt-u128 x 65535 then None else Some (wrapping-u128-to-u16 x)
saturating-u128-to-u16: U128 -> U16
saturating-u128-to-u16 x = if gt-u128 x 65535 then max-bound-u16 else wrapping-u128-to-u16 x
prim wrapping-i128-to-u32: I128 -> U32
  llvm {
    %r = trunc i128 %0 to i32
    ret i32 %r
  } justify verify
checked-i128-to-u32: I128 -> Option U32
checked-i128-to-u32 x = if lt-i128 x 0 || gt-i128 x 4294967295 then None else Some (wrapping-i128-to-u32 x)
saturating-i128-to-u32: I128 -> U32
saturating-i128-to-u32 x = if lt-i128 x 0 then 0 else if gt-i128 x 4294967295 then max-bound-u32 else wrapping-i128-to-u32 x
prim wrapping-u128-to-u32: U128 -> U32
  llvm {
    %r = trunc i128 %0 to i32
    ret i32 %r
  } justify verify
checked-u128-to-u32: U128 -> Option U32
checked-u128-to-u32 x = if gt-u128 x 4294967295 then None else Some (wrapping-u128-to-u32 x)
saturating-u128-to-u32: U128 -> U32
saturating-u128-to-u32 x = if gt-u128 x 4294967295 then max-bound-u32 else wrapping-u128-to-u32 x
prim wrapping-i128-to-u64: I128 -> U64
  llvm {
    %r = trunc i128 %0 to i64
    ret i64 %r
  } justify verify
checked-i128-to-u64: I128 -> Option U64
checked-i128-to-u64 x = if lt-i128 x 0 || gt-i128 x 18446744073709551615 then None else Some (wrapping-i128-to-u64 x)
saturating-i128-to-u64: I128 -> U64
saturating-i128-to-u64 x = if lt-i128 x 0 then 0 else if gt-i128 x 18446744073709551615 then max-bound-u64 else wrapping-i128-to-u64 x
prim wrapping-u128-to-u64: U128 -> U64
  llvm {
    %r = trunc i128 %0 to i64
    ret i64 %r
  } justify verify
checked-u128-to-u64: U128 -> Option U64
checked-u128-to-u64 x = if gt-u128 x 18446744073709551615 then None else Some (wrapping-u128-to-u64 x)
saturating-u128-to-u64: U128 -> U64
saturating-u128-to-u64 x = if gt-u128 x 18446744073709551615 then max-bound-u64 else wrapping-u128-to-u64 x
wrapping-i128-to-usize: I128 -> Usize
wrapping-i128-to-usize x = wrapping-u64-to-usize (wrapping-i128-to-u64 x)
checked-i128-to-usize: I128 -> Option Usize
checked-i128-to-usize x = case checked-i128-to-u64 x of Some v -> checked-u64-to-usize v; None -> None
saturating-i128-to-usize: I128 -> Usize
saturating-i128-to-usize x = saturating-u64-to-usize (saturating-i128-to-u64 x)
wrapping-i128-to-isize: I128 -> Isize
wrapping-i128-to-isize x = wrapping-i64-to-isize (wrapping-i128-to-i64 x)
checked-i128-to-isize: I128 -> Option Isize
checked-i128-to-isize x = case checked-i128-to-i64 x of Some v -> checked-i64-to-isize v; None -> None
saturating-i128-to-isize: I128 -> Isize
saturating-i128-to-isize x = saturating-i64-to-isize (saturating-i128-to-i64 x)
wrapping-u128-to-usize: U128 -> Usize
wrapping-u128-to-usize x = wrapping-u64-to-usize (wrapping-u128-to-u64 x)
checked-u128-to-usize: U128 -> Option Usize
checked-u128-to-usize x = case checked-u128-to-u64 x of Some v -> checked-u64-to-usize v; None -> None
saturating-u128-to-usize: U128 -> Usize
saturating-u128-to-usize x = saturating-u64-to-usize (saturating-u128-to-u64 x)
wrapping-u128-to-isize: U128 -> Isize
wrapping-u128-to-isize x = wrapping-i64-to-isize (wrapping-u128-to-i64 x)
checked-u128-to-isize: U128 -> Option Isize
checked-u128-to-isize x = case checked-u128-to-i64 x of Some v -> checked-i64-to-isize v; None -> None
saturating-u128-to-isize: U128 -> Isize
saturating-u128-to-isize x = saturating-i64-to-isize (saturating-u128-to-i64 x)
prim i128-to-f32: I128 -> F32
  llvm {
    %r = sitofp i128 %0 to float
    ret float %r
  }
prim i128-to-f64: I128 -> F64
  llvm {
    %r = sitofp i128 %0 to double
    ret double %r
  }
prim u128-to-f32: U128 -> F32
  llvm {
    %r = uitofp i128 %0 to float
    ret float %r
  }
prim u128-to-f64: U128 -> F64
  llvm {
    %r = uitofp i128 %0 to double
    ret double %r
  }
prim f64-fits-i128: F64 -> Bool
  llvm {
    %ge = fcmp oge double %0, 0xC7E0000000000000
    %lt = fcmp olt double %0, 0x47E0000000000000
    %ok = and i1 %ge, %lt
    %r = zext i1 %ok to i8
    ret i8 %r
  } justify verify
prim saturating-f64-to-i128: F64 -> I128
  llvm {
    %ge = fcmp oge double %0, 0xC7E0000000000000
    %lt = fcmp olt double %0, 0x47E0000000000000
    %ok = and i1 %ge, %lt
    %safe = select i1 %ok, double %0, double 0.0
    %v = fptosi double %safe to i128
    %above = fcmp oge double %0, 0x47E0000000000000
    %below = fcmp olt double %0, 0xC7E0000000000000
    %a = select i1 %above, i128 170141183460469231731687303715884105727, i128 %v
    %r = select i1 %below, i128 -170141183460469231731687303715884105728, i128 %a
    ret i128 %r
  }
prim f64-fits-u128: F64 -> Bool
  llvm {
    %gt = fcmp ogt double %0, 0xBFF0000000000000
    %lt = fcmp olt double %0, 0x47F0000000000000
    %ok = and i1 %gt, %lt
    %r = zext i1 %ok to i8
    ret i8 %r
  } justify verify
prim saturating-f64-to-u128: F64 -> U128
  llvm {
    %gt = fcmp ogt double %0, 0xBFF0000000000000
    %lt = fcmp olt double %0, 0x47F0000000000000
    %ok = and i1 %gt, %lt
    %safe = select i1 %ok, double %0, double 0.0
    %v = fptoui double %safe to i128
    %above = fcmp oge double %0, 0x47F0000000000000
    %below = fcmp ole double %0, 0xBFF0000000000000
    %a = select i1 %above, i128 -1, i128 %v
    %r = select i1 %below, i128 0, i128 %a
    ret i128 %r
  }
checked-f64-to-i128: F64 -> Option I128
checked-f64-to-i128 x = if f64-fits-i128 x then Some (saturating-f64-to-i128 x) else None
checked-f64-to-u128: F64 -> Option U128
checked-f64-to-u128 x = if f64-fits-u128 x then Some (saturating-f64-to-u128 x) else None
checked-f32-to-i128: F32 -> Option I128
checked-f32-to-i128 x = checked-f64-to-i128 (f32-to-f64 x)
saturating-f32-to-i128: F32 -> I128
saturating-f32-to-i128 x = saturating-f64-to-i128 (f32-to-f64 x)
checked-f32-to-u128: F32 -> Option U128
checked-f32-to-u128 x = checked-f64-to-u128 (f32-to-f64 x)
saturating-f32-to-u128: F32 -> U128
saturating-f32-to-u128 x = saturating-f64-to-u128 (f32-to-f64 x)

The mathematical types. Every `I128` is an `Int` and every `U128` a
`Nat`, keeping the value; the other direction states the range it
needs (a guard supplies it), and the `checked` forms answer `None`
outside it (primitive types specification section 7). The `I128`
pair keeps the value as a refinement, as `Data.Int`'s `I64` pair does.
A wide scalar has no solver sort (its range is past the solver's
`i128` arithmetic), so no bound follows from its type: a guard, or a
`checked` form, supplies `int-to-i128`'s range. The runtime carries
the 128-bit value across with the C ABI's `__int128`.
foreign import ccall "cinch.runtime.intFromI128" int-from-i128: (x: I128) -> { r: Int | r == x }
foreign import ccall "cinch.runtime.intToI128" int-to-i128: (-170141183460469231731687303715884105728 <= x, x <= 170141183460469231731687303715884105727) => (x: Int) -> { r: I128 | r == x }
foreign import ccall "cinch.runtime.natFromU128" nat-from-u128: U128 -> Nat
foreign import ccall "cinch.runtime.natToU128" nat-to-u128: (n <= 340282366920938463463374607431768211455) => (n: Nat) -> U128

checked-int-to-i128: Int -> Option I128
checked-int-to-i128 x = if -170141183460469231731687303715884105728 <= x && x <= 170141183460469231731687303715884105727 then Some (int-to-i128 x) else None

checked-nat-to-u128: Nat -> Option U128
checked-nat-to-u128 n = if n <= 340282366920938463463374607431768211455 then Some (nat-to-u128 n) else None

int-from-u128: U128 -> Int
int-from-u128 x = nat-to-int (nat-from-u128 x)

checked-int-to-u128: Int -> Option U128
checked-int-to-u128 x = if 0 <= x then checked-nat-to-u128 (nat-from-int x) else None

checked-nat-to-i128: Nat -> Option I128
checked-nat-to-i128 n = checked-int-to-i128 (nat-to-int n)

`Show` is the decimal of the value, through `Int`.
instance Show_I128: Show I128
  show x = int-to-string (int-from-i128 x)

instance Show_U128: Show U128
  show x = nat-to-string (nat-from-u128 x)

The order instances: signed order on `I128`, unsigned on `U128`
(primitive types specification section 8).
instance Eq_I128: Eq I128
  (==) x y = eq-i128 x y
  (/=) x y = ne-i128 x y

instance Ord_I128: Ord I128
  (<) x y = lt-i128 x y
  (<=) x y = le-i128 x y
  (>) x y = gt-i128 x y
  (>=) x y = ge-i128 x y

instance Eq_U128: Eq U128
  (==) x y = eq-u128 x y
  (/=) x y = ne-u128 x y

instance Ord_U128: Ord U128
  (<) x y = lt-u128 x y
  (<=) x y = le-u128 x y
  (>) x y = gt-u128 x y
  (>=) x y = ge-u128 x y

The `Bits` instances, with the modulo-width shift and mask rules of
`Data.Machine`'s.
instance Bits_I128: Bits I128
  bit-and x y = bit-and-i128 x y
  bit-or x y = bit-or-i128 x y
  bit-xor x y = bit-xor-i128 x y
  bit-not x = bit-not-i128 x
  shift-left x n = wrapping-shl-i128 x n
  shift-right x n = wrapping-shr-i128 x n
  rotate-left x n = rotate-left-i128 x n
  rotate-right x n = rotate-right-i128 x n
  test-bit x n = ne-i128 (bit-and-i128 x (wrapping-shl-i128 1 n)) 0
  set-bit x n = bit-or-i128 x (wrapping-shl-i128 1 n)
  clear-bit x n = bit-and-i128 x (bit-not-i128 (wrapping-shl-i128 1 n))
  complement-bit x n = bit-xor-i128 x (wrapping-shl-i128 1 n)
  count-ones x = count-ones-i128 x
  leading-zeros x = leading-zeros-i128 x
  trailing-zeros x = trailing-zeros-i128 x

instance Bits_U128: Bits U128
  bit-and x y = bit-and-u128 x y
  bit-or x y = bit-or-u128 x y
  bit-xor x y = bit-xor-u128 x y
  bit-not x = bit-not-u128 x
  shift-left x n = wrapping-shl-u128 x n
  shift-right x n = wrapping-shr-u128 x n
  rotate-left x n = rotate-left-u128 x n
  rotate-right x n = rotate-right-u128 x n
  test-bit x n = ne-u128 (bit-and-u128 x (wrapping-shl-u128 1 n)) 0
  set-bit x n = bit-or-u128 x (wrapping-shl-u128 1 n)
  clear-bit x n = bit-and-u128 x (bit-not-u128 (wrapping-shl-u128 1 n))
  complement-bit x n = bit-xor-u128 x (wrapping-shl-u128 1 n)
  count-ones x = count-ones-u128 x
  leading-zeros x = leading-zeros-u128 x
  trailing-zeros x = trailing-zeros-u128 x

Explicit (non-implicit) wrapping and saturating arithmetic instances.
named instance WrappingAddI128: Add I128
  (+) x y = wrapping-add-i128 x y
named instance WrappingSubI128: Sub I128
  (-) x y = wrapping-sub-i128 x y
named instance WrappingMulI128: Mul I128
  (*) x y = wrapping-mul-i128 x y
named instance WrappingNegI128: Neg I128
  negate x = wrapping-neg-i128 x

named instance WrappingAddU128: Add U128
  (+) x y = wrapping-add-u128 x y
named instance WrappingSubU128: Sub U128
  (-) x y = wrapping-sub-u128 x y
named instance WrappingMulU128: Mul U128
  (*) x y = wrapping-mul-u128 x y
named instance WrappingNegU128: Neg U128
  negate x = wrapping-neg-u128 x

named instance SaturatingAddI128: Add I128
  (+) x y = saturating-add-i128 x y
named instance SaturatingSubI128: Sub I128
  (-) x y = saturating-sub-i128 x y
named instance SaturatingMulI128: Mul I128
  (*) x y = saturating-mul-i128 x y
named instance SaturatingNegI128: Neg I128
  negate x = saturating-neg-i128 x

named instance SaturatingAddU128: Add U128
  (+) x y = saturating-add-u128 x y
named instance SaturatingSubU128: Sub U128
  (-) x y = saturating-sub-u128 x y
named instance SaturatingMulU128: Mul U128
  (*) x y = saturating-mul-u128 x y
named instance SaturatingNegU128: Neg U128
  negate x = saturating-neg-u128 x

Kernel-verified algebraic rewrite rules (`justify verify`, LRAT-checked).
#[rewrite]
proof wrapping-add-u128-zero: (x: U128) -> wrapping-add-u128 x 0 == x
wrapping-add-u128-zero x = by bv_decide

#[rewrite]
proof wrapping-add-u128-self: (x: U128) -> wrapping-add-u128 x x == (wrapping-shl-u128 x 1)
wrapping-add-u128-self x = by bv_decide

#[rewrite]
proof wrapping-sub-u128-self: (x: U128) -> wrapping-sub-u128 x x == 0
wrapping-sub-u128-self x = by bv_decide

#[rewrite]
proof bit-xor-u128-self: (x: U128) -> bit-xor-u128 x x == 0
bit-xor-u128-self x = by bv_decide

#[rewrite]
proof bit-xor-u128-cancel: (x: U128) -> (y: U128) -> bit-xor-u128 (bit-xor-u128 x y) y == x
bit-xor-u128-cancel x y = by bv_decide

#[rewrite]
proof bit-not-u128-involution: (x: U128) -> bit-not-u128 (bit-not-u128 x) == x
bit-not-u128-involution x = by bv_decide

#[rewrite]
proof bit-or-u128-zero: (x: U128) -> bit-or-u128 x 0 == x
bit-or-u128-zero x = by bv_decide

</details>

<details class="doc-synopsis"><summary>Synopsis (296 declarations)</summary>
<ul class="doc-synopsis-list"><li><a class="syn-name" href="#c-ArmAes">ArmAes</a><code class="syn-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">ArmAes</strong></code></li><li><a class="syn-name" href="#v-aes-dec-last">aes-dec-last</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">aes-dec-last</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-aes-dec-round">aes-dec-round</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">aes-dec-round</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-aes-enc-last">aes-enc-last</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">aes-enc-last</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-aes-enc-round">aes-enc-round</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">aes-enc-round</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-bit-and-i128">bit-and-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-and-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-bit-and-u128">bit-and-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-and-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-bit-not-i128">bit-not-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-not-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-bit-not-u128">bit-not-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-not-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-bit-or-i128">bit-or-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-or-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-bit-or-u128">bit-or-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-or-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-bit-xor-i128">bit-xor-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-xor-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-bit-xor-u128">bit-xor-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">bit-xor-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-checked-add-i128">checked-add-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-add-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-add-u128">checked-add-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-add-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-div-i128">checked-div-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-div-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-div-u128">checked-div-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-div-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-f32-to-i128">checked-f32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-f32-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-f32-to-u128">checked-f32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-f32-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-f64-to-i128">checked-f64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-f64-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-f64-to-u128">checked-f64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-f64-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-i128">checked-i128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-i16">checked-i128-to-i16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-i32">checked-i128-to-i32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-i64">checked-i128-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-i8">checked-i128-to-i8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-isize">checked-i128-to-isize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-isize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-u128">checked-i128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-u16">checked-i128-to-u16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-u32">checked-i128-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-u64">checked-i128-to-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-u8">checked-i128-to-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code></li><li><a class="syn-name" href="#v-checked-i128-to-usize">checked-i128-to-usize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-usize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a>))</code></li><li><a class="syn-name" href="#v-checked-i16-to-i128">checked-i16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i16-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-i16-to-u128">checked-i16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i16-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-i32-to-i128">checked-i32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i32-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-i32-to-u128">checked-i32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i32-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-i64-to-i128">checked-i64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i64-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-i64-to-u128">checked-i64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i64-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-i8-to-i128">checked-i8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i8-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-i8-to-u128">checked-i8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-i8-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-int-to-i128">checked-int-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-int-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-int-to-u128">checked-int-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-int-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-isize-to-i128">checked-isize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-isize-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-isize-to-u128">checked-isize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-isize-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-mul-i128">checked-mul-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-mul-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-mul-u128">checked-mul-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-mul-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-nat-to-i128">checked-nat-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-nat-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-nat-to-u128">checked-nat-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-nat-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-neg-i128">checked-neg-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-neg-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-neg-u128">checked-neg-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-neg-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-rem-i128">checked-rem-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-rem-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-rem-u128">checked-rem-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-rem-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-shl-i128">checked-shl-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-shl-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-shl-u128">checked-shl-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-shl-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-shr-i128">checked-shr-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-shr-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-shr-u128">checked-shr-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-shr-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-sub-i128">checked-sub-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-sub-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code></li><li><a class="syn-name" href="#v-checked-sub-u128">checked-sub-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-sub-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code></li><li><a class="syn-name" href="#v-checked-u128-to-i128">checked-u128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-i16">checked-u128-to-i16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-i32">checked-u128-to-i32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-i64">checked-u128-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-i8">checked-u128-to-i8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-isize">checked-u128-to-isize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-isize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-u128">checked-u128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-u16">checked-u128-to-u16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-u32">checked-u128-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-u64">checked-u128-to-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-u8">checked-u128-to-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code></li><li><a class="syn-name" href="#v-checked-u128-to-usize">checked-u128-to-usize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-usize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a>))</code></li><li><a class="syn-name" href="#v-checked-u16-to-i128">checked-u16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u16-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-u16-to-u128">checked-u16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u16-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-u32-to-i128">checked-u32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u32-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-u32-to-u128">checked-u32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u32-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-u64-to-i128">checked-u64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u64-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-u64-to-u128">checked-u64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u64-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-u8-to-i128">checked-u8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u8-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-u8-to-u128">checked-u8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-u8-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-checked-usize-to-i128">checked-usize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-usize-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code></li><li><a class="syn-name" href="#v-checked-usize-to-u128">checked-usize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">checked-usize-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code></li><li><a class="syn-name" href="#v-clmul-u64">clmul-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">clmul-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-count-ones-i128">count-ones-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">count-ones-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code></li><li><a class="syn-name" href="#v-count-ones-u128">count-ones-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">count-ones-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code></li><li><a class="syn-name" href="#v-cpu-has-aes">cpu-has-aes</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">cpu-has-aes</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-cpu-has-clmul">cpu-has-clmul</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">cpu-has-clmul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-div-u128">div-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">div-u128</strong> :: <span class="tok-variable">arg1</span> /= 0 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">arg1</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-eq-i128">eq-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">eq-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-eq-u128">eq-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">eq-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-ge-i128">ge-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ge-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-ge-u128">ge-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ge-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-gt-i128">gt-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">gt-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-gt-u128">gt-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">gt-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-i128-to-f32">i128-to-f32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i128-to-f32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a></code></li><li><a class="syn-name" href="#v-i128-to-f64">i128-to-f64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i128-to-f64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a></code></li><li><a class="syn-name" href="#v-i128-to-i128">i128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-i16-to-i128">i16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i16-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-32768 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 32767) &amp;&amp; cinch-result == x) }</code></li><li><a class="syn-name" href="#v-i32-to-i128">i32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i32-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-2147483648 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 2147483647) &amp;&amp; cinch-result == x) }</code></li><li><a class="syn-name" href="#v-i64-to-i128">i64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i64-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-9223372036854775808 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 9223372036854775807) &amp;&amp; cinch-result == x) }</code></li><li><a class="syn-name" href="#v-i8-to-i128">i8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">i8-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-128 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 127) &amp;&amp; cinch-result == x) }</code></li><li><a class="syn-name" href="#v-int-from-i128">int-from-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-from-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: Int | cinch-result == x }</code></li><li><a class="syn-name" href="#v-int-from-u128">int-from-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-from-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code></li><li><a class="syn-name" href="#v-int-to-i128">int-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">int-to-i128</strong> :: (- 170141183460469231731687303715884105728 &lt;= <span class="tok-variable">arg0</span>, <span class="tok-variable">arg0</span> &lt;= 170141183460469231731687303715884105727) <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: I128 | r == arg0 }</code></li><li><a class="syn-name" href="#v-isize-to-i128">isize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">isize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-le-i128">le-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">le-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-le-u128">le-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">le-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-leading-zeros-i128">leading-zeros-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">leading-zeros-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code></li><li><a class="syn-name" href="#v-leading-zeros-u128">leading-zeros-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">leading-zeros-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code></li><li><a class="syn-name" href="#v-lt-i128">lt-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">lt-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-lt-u128">lt-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">lt-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-max-bound-i128">max-bound-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">max-bound-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-max-bound-u128">max-bound-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">max-bound-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-min-bound-i128">min-bound-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">min-bound-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-min-bound-u128">min-bound-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">min-bound-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-nat-from-u128">nat-from-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-from-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code></li><li><a class="syn-name" href="#v-nat-to-u128">nat-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">nat-to-u128</strong> :: <span class="tok-variable">arg0</span> &lt;= 340282366920938463463374607431768211455 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-ne-i128">ne-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ne-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-ne-u128">ne-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">ne-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code></li><li><a class="syn-name" href="#v-rem-u128">rem-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">rem-u128</strong> :: <span class="tok-variable">arg1</span> /= 0 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">arg1</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-reverse-bits-i128">reverse-bits-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">reverse-bits-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-reverse-bits-u128">reverse-bits-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">reverse-bits-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-rotate-left-i128">rotate-left-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">rotate-left-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-rotate-left-u128">rotate-left-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">rotate-left-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-rotate-right-i128">rotate-right-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">rotate-right-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-rotate-right-u128">rotate-right-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">rotate-right-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-add-i128">saturating-add-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-add-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-add-u128">saturating-add-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-add-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-f32-to-i128">saturating-f32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-f32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-f32-to-u128">saturating-f32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-f32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-f64-to-i128">saturating-f64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-f64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-f64-to-u128">saturating-f64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-f64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-i128">saturating-i128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-i16">saturating-i128-to-i16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-i32">saturating-i128-to-i32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-i64">saturating-i128-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-i8">saturating-i128-to-i8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-isize">saturating-i128-to-isize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-u128">saturating-i128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-u16">saturating-i128-to-u16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-u32">saturating-i128-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-u64">saturating-i128-to-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-u8">saturating-i128-to-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code></li><li><a class="syn-name" href="#v-saturating-i128-to-usize">saturating-i128-to-usize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code></li><li><a class="syn-name" href="#v-saturating-i16-to-i128">saturating-i16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-i16-to-u128">saturating-i16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-i32-to-i128">saturating-i32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-i32-to-u128">saturating-i32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-i64-to-i128">saturating-i64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-i64-to-u128">saturating-i64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-i8-to-i128">saturating-i8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-i8-to-u128">saturating-i8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-i8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-isize-to-i128">saturating-isize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-isize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-isize-to-u128">saturating-isize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-isize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-mul-i128">saturating-mul-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-mul-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-mul-u128">saturating-mul-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-mul-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-neg-i128">saturating-neg-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-neg-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-neg-u128">saturating-neg-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-neg-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-sub-i128">saturating-sub-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-sub-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-sub-u128">saturating-sub-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-sub-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-i128">saturating-u128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-i16">saturating-u128-to-i16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-i32">saturating-u128-to-i32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-i64">saturating-u128-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-i8">saturating-u128-to-i8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-isize">saturating-u128-to-isize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-u128">saturating-u128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-u16">saturating-u128-to-u16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-u32">saturating-u128-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-u64">saturating-u128-to-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-u8">saturating-u128-to-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code></li><li><a class="syn-name" href="#v-saturating-u128-to-usize">saturating-u128-to-usize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code></li><li><a class="syn-name" href="#v-saturating-u16-to-i128">saturating-u16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-u16-to-u128">saturating-u16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-u32-to-i128">saturating-u32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-u32-to-u128">saturating-u32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-u64-to-i128">saturating-u64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-u64-to-u128">saturating-u64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-u8-to-i128">saturating-u8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-u8-to-u128">saturating-u8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-u8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-saturating-usize-to-i128">saturating-usize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-usize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-saturating-usize-to-u128">saturating-usize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">saturating-usize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-bitselect">simd-bitselect</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-bitselect</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i16x8-ashr">simd-i16x8-ashr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-ashr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i16x8-cmplt">simd-i16x8-cmplt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i16x8-smax">simd-i16x8-smax</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-smax</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i16x8-smin">simd-i16x8-smin</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-smin</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i32x4-ashr">simd-i32x4-ashr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i32x4-ashr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i32x4-smax">simd-i32x4-smax</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i32x4-smax</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-i32x4-smin">simd-i32x4-smin</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-i32x4-smin</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-add">simd-u16x8-add</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-cmpeq">simd-u16x8-cmpeq</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-cmpeq</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-cmplt">simd-u16x8-cmplt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-mul">simd-u16x8-mul</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-shl">simd-u16x8-shl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-shl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-shr">simd-u16x8-shr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-shr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-splat">simd-u16x8-splat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u16x8-sub">simd-u16x8-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-add">simd-u32x4-add</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-cmpeq">simd-u32x4-cmpeq</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-cmpeq</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-cmplt">simd-u32x4-cmplt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-mul">simd-u32x4-mul</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-pack">simd-u32x4-pack</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-pack</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-rotl">simd-u32x4-rotl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-rotl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-rotr">simd-u32x4-rotr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-rotr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-shl">simd-u32x4-shl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-shl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-shr">simd-u32x4-shr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-shr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-splat">simd-u32x4-splat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u32x4-sub">simd-u32x4-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-add">simd-u64x2-add</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-pack">simd-u64x2-pack</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-pack</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-rotl">simd-u64x2-rotl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-rotl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-rotr">simd-u64x2-rotr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-rotr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-shl">simd-u64x2-shl</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-shl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-shr">simd-u64x2-shr</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-shr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-splat">simd-u64x2-splat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u64x2-sub">simd-u64x2-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u8x16-add">simd-u8x16-add</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u8x16-cmpeq">simd-u8x16-cmpeq</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-cmpeq</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u8x16-cmpgt">simd-u8x16-cmpgt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-cmpgt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u8x16-cmplt">simd-u8x16-cmplt</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u8x16-movemask">simd-u8x16-movemask</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-movemask</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 65535) }</code></li><li><a class="syn-name" href="#v-simd-u8x16-splat">simd-u8x16-splat</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-simd-u8x16-sub">simd-u8x16-sub</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-swap-bytes-i128">swap-bytes-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">swap-bytes-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-swap-bytes-u128">swap-bytes-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">swap-bytes-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-trailing-zeros-i128">trailing-zeros-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">trailing-zeros-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code></li><li><a class="syn-name" href="#v-trailing-zeros-u128">trailing-zeros-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">trailing-zeros-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code></li><li><a class="syn-name" href="#v-u128-to-f32">u128-to-f32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u128-to-f32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a></code></li><li><a class="syn-name" href="#v-u128-to-f64">u128-to-f64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u128-to-f64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a></code></li><li><a class="syn-name" href="#v-u128-to-u128">u128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-u16-to-i128">u16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-u16-to-u128">u16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u16-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 65535 &amp;&amp; cinch-result == x)) }</code></li><li><a class="syn-name" href="#v-u32-to-i128">u32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-u32-to-u128">u32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u32-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 4294967295 &amp;&amp; cinch-result == x)) }</code></li><li><a class="syn-name" href="#v-u64-to-i128">u64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-u64-to-u128">u64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u64-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 18446744073709551615 &amp;&amp; cinch-result == x)) }</code></li><li><a class="syn-name" href="#v-u8-to-i128">u8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-u8-to-u128">u8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">u8-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 255 &amp;&amp; cinch-result == x)) }</code></li><li><a class="syn-name" href="#v-usize-to-i128">usize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">usize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-usize-to-u128">usize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">usize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-add-i128">wrapping-add-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-add-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-add-u128">wrapping-add-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-add-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-i128">wrapping-i128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-i16">wrapping-i128-to-i16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-i32">wrapping-i128-to-i32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-i64">wrapping-i128-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-i8">wrapping-i128-to-i8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-isize">wrapping-i128-to-isize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-u128">wrapping-i128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-u16">wrapping-i128-to-u16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-u32">wrapping-i128-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-u64">wrapping-i128-to-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-u8">wrapping-i128-to-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code></li><li><a class="syn-name" href="#v-wrapping-i128-to-usize">wrapping-i128-to-usize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code></li><li><a class="syn-name" href="#v-wrapping-i16-to-i128">wrapping-i16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-i16-to-u128">wrapping-i16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-i32-to-i128">wrapping-i32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-i32-to-u128">wrapping-i32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-i64-to-i128">wrapping-i64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-i64-to-u128">wrapping-i64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-i8-to-i128">wrapping-i8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-i8-to-u128">wrapping-i8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-i8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-isize-to-i128">wrapping-isize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-isize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-isize-to-u128">wrapping-isize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-isize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-mul-i128">wrapping-mul-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-mul-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-mul-u128">wrapping-mul-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-mul-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-neg-i128">wrapping-neg-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-neg-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-neg-u128">wrapping-neg-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-neg-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-shl-i128">wrapping-shl-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-shl-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-shl-u128">wrapping-shl-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-shl-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-shr-i128">wrapping-shr-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-shr-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-shr-u128">wrapping-shr-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-shr-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-sub-i128">wrapping-sub-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-sub-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-sub-u128">wrapping-sub-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-sub-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-i128">wrapping-u128-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-i16">wrapping-u128-to-i16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-i32">wrapping-u128-to-i32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-i64">wrapping-u128-to-i64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-i8">wrapping-u128-to-i8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-isize">wrapping-u128-to-isize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-u128">wrapping-u128-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-u16">wrapping-u128-to-u16</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-u32">wrapping-u128-to-u32</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-u64">wrapping-u128-to-u64</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-u8">wrapping-u128-to-u8</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code></li><li><a class="syn-name" href="#v-wrapping-u128-to-usize">wrapping-u128-to-usize</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code></li><li><a class="syn-name" href="#v-wrapping-u16-to-i128">wrapping-u16-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-u16-to-u128">wrapping-u16-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-u32-to-i128">wrapping-u32-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-u32-to-u128">wrapping-u32-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-u64-to-i128">wrapping-u64-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-u64-to-u128">wrapping-u64-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-u8-to-i128">wrapping-u8-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-u8-to-u128">wrapping-u8-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-u8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li><li><a class="syn-name" href="#v-wrapping-usize-to-i128">wrapping-usize-to-i128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-usize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code></li><li><a class="syn-name" href="#v-wrapping-usize-to-u128">wrapping-usize-to-u128</a><code class="syn-sig"><strong class="doc-decl-name tok-variable">wrapping-usize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code></li></ul>
</details>

# Signatures

<article class="doc-entry" id="c-ArmAes">
<div class="doc-sig-bar"><code class="doc-sig"><span class="tok-keyword">signature</span> <strong class="doc-decl-name tok-constructor">ArmAes</strong></code><span class="doc-sig-links"><a href="#c-ArmAes" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L33" title="View source at line 33">Source</a></span></div>
<div class="doc-body">

Target-profile evidence that the ARMv8 AES instructions may execute.
Only profiles that guarantee the cryptography extension should name this capability.

</div>
</article>

# Values

<article class="doc-entry" id="v-aes-dec-last">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">aes-dec-last</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-aes-dec-last" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L867" title="View source at line 867">Source</a></span></div>
<div class="doc-body">

Final hardware AES equivalent-inverse decryption round (InvShiftRows, InvSubBytes, AddRoundKey); callers must guard with cpu-has-aes.
Hardware x86_64 AES-NI and aarch64 ARMv8 AES arms are LRAT-verified bit-exact equivalent (`justify verify`).

</div>
</article>

<article class="doc-entry" id="v-aes-dec-round">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">aes-dec-round</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-aes-dec-round" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L845" title="View source at line 845">Source</a></span></div>
<div class="doc-body">

One hardware AES equivalent-inverse decryption round (InvShiftRows, InvSubBytes, InvMixColumns, AddRoundKey); callers must guard with cpu-has-aes.
Hardware x86_64 AES-NI and aarch64 ARMv8 AES arms are LRAT-verified bit-exact equivalent (`justify verify`).

</div>
</article>

<article class="doc-entry" id="v-aes-enc-last">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">aes-enc-last</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-aes-enc-last" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L823" title="View source at line 823">Source</a></span></div>
<div class="doc-body">

Final hardware AES encryption round (SubBytes, ShiftRows, AddRoundKey); callers must guard with cpu-has-aes.
Hardware x86_64 AES-NI and aarch64 ARMv8 AES arms are LRAT-verified bit-exact equivalent (`justify verify`).

</div>
</article>

<article class="doc-entry" id="v-aes-enc-round">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">aes-enc-round</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-aes-enc-round" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L800" title="View source at line 800">Source</a></span></div>
<div class="doc-body">

One hardware AES encryption round (SubBytes, ShiftRows, MixColumns, AddRoundKey); callers must guard with cpu-has-aes.
Hardware x86_64 AES-NI and aarch64 ARMv8 AES arms are LRAT-verified bit-exact equivalent (`justify verify`).

</div>
</article>

<article class="doc-entry" id="v-bit-and-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-and-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-bit-and-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L137" title="View source at line 137">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bit-and-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-and-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-bit-and-u128" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L323" title="View source at line 323">Source</a></span></div>
<div class="doc-body">

Bitwise AND over two U128 values.

</div>
</article>

<article class="doc-entry" id="v-bit-not-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-not-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-bit-not-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L154" title="View source at line 154">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bit-not-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-not-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-bit-not-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L368" title="View source at line 368">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bit-or-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-or-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-bit-or-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L142" title="View source at line 142">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bit-or-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-or-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-bit-or-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L356" title="View source at line 356">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bit-xor-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-xor-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-bit-xor-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L147" title="View source at line 147">Source</a></span></div>
</article>

<article class="doc-entry" id="v-bit-xor-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">bit-xor-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-bit-xor-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L361" title="View source at line 361">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-add-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-add-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-add-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L249" title="View source at line 249">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-add-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-add-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-add-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L463" title="View source at line 463">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-div-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-div-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-div-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L259" title="View source at line 259">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-div-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-div-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-div-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L473" title="View source at line 473">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-f32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-f32-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-f32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L927" title="View source at line 927">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-f32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-f32-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-f32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L931" title="View source at line 931">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-f64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-f64-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-f64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L923" title="View source at line 923">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-f64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-f64-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-f64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L925" title="View source at line 925">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L497" title="View source at line 497">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-i16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-i16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L716" title="View source at line 716">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-i32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-i32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L734" title="View source at line 734">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L752" title="View source at line 752">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-i8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-i8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-i8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L698" title="View source at line 698">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-isize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-isize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-isize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L845" title="View source at line 845">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L503" title="View source at line 503">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-u16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-u16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L788" title="View source at line 788">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L806" title="View source at line 806">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-u64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L824" title="View source at line 824">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-u8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-u8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L770" title="View source at line 770">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i128-to-usize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i128-to-usize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a>))</code><span class="doc-sig-links"><a href="#v-checked-i128-to-usize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L839" title="View source at line 839">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i16-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L541" title="View source at line 541">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i16-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L549" title="View source at line 549">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i32-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L558" title="View source at line 558">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i32-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L566" title="View source at line 566">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i64-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L575" title="View source at line 575">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i64-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L583" title="View source at line 583">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i8-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L524" title="View source at line 524">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-i8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-i8-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-i8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L532" title="View source at line 532">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-int-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-int-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-int-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L950" title="View source at line 950">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-int-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-int-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-int-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L959" title="View source at line 959">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-isize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-isize-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-isize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L681" title="View source at line 681">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-isize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-isize-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-isize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L687" title="View source at line 687">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-mul-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-mul-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-mul-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L253" title="View source at line 253">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-mul-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-mul-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-mul-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L467" title="View source at line 467">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-nat-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-nat-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-nat-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L962" title="View source at line 962">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-nat-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-nat-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-nat-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L953" title="View source at line 953">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-neg-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-neg-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-neg-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L255" title="View source at line 255">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-neg-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-neg-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-neg-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L469" title="View source at line 469">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-rem-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-rem-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-rem-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L263" title="View source at line 263">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-rem-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-rem-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-rem-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L477" title="View source at line 477">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-shl-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-shl-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-shl-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L267" title="View source at line 267">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-shl-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-shl-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-shl-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L481" title="View source at line 481">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-shr-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-shr-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-shr-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L269" title="View source at line 269">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-shr-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-shr-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-shr-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L483" title="View source at line 483">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-sub-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-sub-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-sub-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L251" title="View source at line 251">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-sub-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-sub-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>)))</code><span class="doc-sig-links"><a href="#v-checked-sub-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L465" title="View source at line 465">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L515" title="View source at line 515">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-i16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-i16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L725" title="View source at line 725">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-i32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-i32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L743" title="View source at line 743">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L761" title="View source at line 761">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-i8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-i8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-i8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L707" title="View source at line 707">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-isize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-isize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-isize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L857" title="View source at line 857">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L509" title="View source at line 509">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-u16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u16</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-u16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L797" title="View source at line 797">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u32</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L815" title="View source at line 815">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u64</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-u64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L833" title="View source at line 833">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-u8</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-u8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L779" title="View source at line 779">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u128-to-usize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u128-to-usize</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a>))</code><span class="doc-sig-links"><a href="#v-checked-u128-to-usize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L851" title="View source at line 851">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u16-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L613" title="View source at line 613">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u16-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L619" title="View source at line 619">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u32-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L632" title="View source at line 632">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u32-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L638" title="View source at line 638">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u64-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L651" title="View source at line 651">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u64-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L657" title="View source at line 657">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u8-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L594" title="View source at line 594">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-u8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-u8-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-u8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L600" title="View source at line 600">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-usize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-usize-to-i128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a>))</code><span class="doc-sig-links"><a href="#v-checked-usize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L665" title="View source at line 665">Source</a></span></div>
</article>

<article class="doc-entry" id="v-checked-usize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">checked-usize-to-u128</strong> :: (<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> -&gt; (data/core.<a class="doc-type-link tok-constructor" href="/packages/stdlib/data/option/#t-Option" title="Option">Option</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a>))</code><span class="doc-sig-links"><a href="#v-checked-usize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L673" title="View source at line 673">Source</a></span></div>
</article>

<article class="doc-entry" id="v-clmul-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">clmul-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-clmul-u64" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L889" title="View source at line 889">Source</a></span></div>
<div class="doc-body">

64x64-bit carry-less multiplication into U128 (`GF(2)[x]` polynomial product).
All three arms (`x86_64` PCLMULQDQ, `aarch64` PMULL, and portable LLVM) are LRAT-verified bit-exact equivalent (`TrustTier::KernelCert`).

</div>
</article>

<article class="doc-entry" id="v-count-ones-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">count-ones-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code><span class="doc-sig-links"><a href="#v-count-ones-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L185" title="View source at line 185">Source</a></span></div>
</article>

<article class="doc-entry" id="v-count-ones-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">count-ones-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code><span class="doc-sig-links"><a href="#v-count-ones-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L399" title="View source at line 399">Source</a></span></div>
</article>

<article class="doc-entry" id="v-cpu-has-aes">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">cpu-has-aes</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-cpu-has-aes" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L2661" title="View source at line 2661">Source</a></span></div>
<div class="doc-body">

Report non-zero when hardware AES round instructions may execute on the target processor.

</div>
</article>

<article class="doc-entry" id="v-cpu-has-clmul">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">cpu-has-clmul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-cpu-has-clmul" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L2673" title="View source at line 2673">Source</a></span></div>
<div class="doc-body">

Report non-zero when hardware carry-less multiplication instructions may execute on the target processor.

</div>
</article>

<article class="doc-entry" id="v-div-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">div-u128</strong> :: <span class="tok-variable">arg1</span> /= 0 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">arg1</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-div-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L352" title="View source at line 352">Source</a></span></div>
</article>

<article class="doc-entry" id="v-eq-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">eq-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-eq-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L213" title="View source at line 213">Source</a></span></div>
</article>

<article class="doc-entry" id="v-eq-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">eq-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-eq-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L427" title="View source at line 427">Source</a></span></div>
</article>

<article class="doc-entry" id="v-ge-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ge-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-ge-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L243" title="View source at line 243">Source</a></span></div>
</article>

<article class="doc-entry" id="v-ge-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ge-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-ge-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L457" title="View source at line 457">Source</a></span></div>
</article>

<article class="doc-entry" id="v-gt-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">gt-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-gt-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L237" title="View source at line 237">Source</a></span></div>
</article>

<article class="doc-entry" id="v-gt-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">gt-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-gt-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L451" title="View source at line 451">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i128-to-f32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i128-to-f32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a></code><span class="doc-sig-links"><a href="#v-i128-to-f32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L861" title="View source at line 861">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i128-to-f64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i128-to-f64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a></code><span class="doc-sig-links"><a href="#v-i128-to-f64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L866" title="View source at line 866">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-i128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L495" title="View source at line 495">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i16-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-32768 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 32767) &amp;&amp; cinch-result == x) }</code><span class="doc-sig-links"><a href="#v-i16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L536" title="View source at line 536">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i32-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-2147483648 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 2147483647) &amp;&amp; cinch-result == x) }</code><span class="doc-sig-links"><a href="#v-i32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L553" title="View source at line 553">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i64-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-9223372036854775808 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 9223372036854775807) &amp;&amp; cinch-result == x) }</code><span class="doc-sig-links"><a href="#v-i64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L570" title="View source at line 570">Source</a></span></div>
</article>

<article class="doc-entry" id="v-i8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">i8-to-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> { cinch-result: I128 | ((-128 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 127) &amp;&amp; cinch-result == x) }</code><span class="doc-sig-links"><a href="#v-i8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L519" title="View source at line 519">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-from-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-from-i128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: Int | cinch-result == x }</code><span class="doc-sig-links"><a href="#v-int-from-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L945" title="View source at line 945">Source</a></span></div>
<div class="doc-body">

The mathematical types. Every `I128` is an `Int` and every `U128` a
`Nat`, keeping the value; the other direction states the range it
needs (a guard supplies it), and the `checked` forms answer `None`
outside it (primitive types specification section 7). The `I128`
pair keeps the value as a refinement, as `Data.Int`'s `I64` pair does.
A wide scalar has no solver sort (its range is past the solver's
`i128` arithmetic), so no bound follows from its type: a guard, or a
`checked` form, supplies `int-to-i128`'s range. The runtime carries
the 128-bit value across with the C ABI's `__int128`.

</div>
</article>

<article class="doc-entry" id="v-int-from-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-from-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a></code><span class="doc-sig-links"><a href="#v-int-from-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L956" title="View source at line 956">Source</a></span></div>
</article>

<article class="doc-entry" id="v-int-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">int-to-i128</strong> :: (- 170141183460469231731687303715884105728 &lt;= <span class="tok-variable">arg0</span>, <span class="tok-variable">arg0</span> &lt;= 170141183460469231731687303715884105727) <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/int/" title="Int">Int</a> <span class="tok-operator">-&gt;</span> { r: I128 | r == arg0 }</code><span class="doc-sig-links"><a href="#v-int-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L946" title="View source at line 946">Source</a></span></div>
</article>

<article class="doc-entry" id="v-isize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">isize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-isize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L679" title="View source at line 679">Source</a></span></div>
</article>

<article class="doc-entry" id="v-le-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">le-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-le-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L231" title="View source at line 231">Source</a></span></div>
</article>

<article class="doc-entry" id="v-le-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">le-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-le-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L445" title="View source at line 445">Source</a></span></div>
</article>

<article class="doc-entry" id="v-leading-zeros-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">leading-zeros-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code><span class="doc-sig-links"><a href="#v-leading-zeros-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L191" title="View source at line 191">Source</a></span></div>
</article>

<article class="doc-entry" id="v-leading-zeros-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">leading-zeros-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code><span class="doc-sig-links"><a href="#v-leading-zeros-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L405" title="View source at line 405">Source</a></span></div>
</article>

<article class="doc-entry" id="v-lt-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">lt-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-lt-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L225" title="View source at line 225">Source</a></span></div>
</article>

<article class="doc-entry" id="v-lt-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">lt-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-lt-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L439" title="View source at line 439">Source</a></span></div>
</article>

<article class="doc-entry" id="v-max-bound-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">max-bound-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-max-bound-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L58" title="View source at line 58">Source</a></span></div>
</article>

<article class="doc-entry" id="v-max-bound-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">max-bound-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-max-bound-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L275" title="View source at line 275">Source</a></span></div>
</article>

<article class="doc-entry" id="v-min-bound-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">min-bound-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-min-bound-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L56" title="View source at line 56">Source</a></span></div>
<div class="doc-body">

I128 (128 bits).

</div>
</article>

<article class="doc-entry" id="v-min-bound-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">min-bound-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-min-bound-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L273" title="View source at line 273">Source</a></span></div>
<div class="doc-body">

U128 (128 bits).

</div>
</article>

<article class="doc-entry" id="v-nat-from-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-from-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a></code><span class="doc-sig-links"><a href="#v-nat-from-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L947" title="View source at line 947">Source</a></span></div>
</article>

<article class="doc-entry" id="v-nat-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">nat-to-u128</strong> :: <span class="tok-variable">arg0</span> &lt;= 340282366920938463463374607431768211455 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/nat/" title="Nat">Nat</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-nat-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L948" title="View source at line 948">Source</a></span></div>
</article>

<article class="doc-entry" id="v-ne-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ne-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-ne-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L219" title="View source at line 219">Source</a></span></div>
</article>

<article class="doc-entry" id="v-ne-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">ne-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/bool/" title="Bool">Bool</a></code><span class="doc-sig-links"><a href="#v-ne-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L433" title="View source at line 433">Source</a></span></div>
</article>

<article class="doc-entry" id="v-rem-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">rem-u128</strong> :: <span class="tok-variable">arg1</span> /= 0 <span class="tok-operator">=&gt;</span> <span class="tok-variable">arg0</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <span class="tok-variable">arg1</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-rem-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L354" title="View source at line 354">Source</a></span></div>
</article>

<article class="doc-entry" id="v-reverse-bits-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">reverse-bits-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-reverse-bits-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L203" title="View source at line 203">Source</a></span></div>
</article>

<article class="doc-entry" id="v-reverse-bits-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">reverse-bits-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-reverse-bits-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L417" title="View source at line 417">Source</a></span></div>
</article>

<article class="doc-entry" id="v-rotate-left-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">rotate-left-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-rotate-left-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L173" title="View source at line 173">Source</a></span></div>
</article>

<article class="doc-entry" id="v-rotate-left-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">rotate-left-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-rotate-left-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L387" title="View source at line 387">Source</a></span></div>
</article>

<article class="doc-entry" id="v-rotate-right-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">rotate-right-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-rotate-right-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L179" title="View source at line 179">Source</a></span></div>
</article>

<article class="doc-entry" id="v-rotate-right-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">rotate-right-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-rotate-right-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L393" title="View source at line 393">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-add-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-add-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-add-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L82" title="View source at line 82">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-add-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-add-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-add-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L299" title="View source at line 299">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-f32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-f32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-f32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L929" title="View source at line 929">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-f32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-f32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-f32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L933" title="View source at line 933">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-f64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-f64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-f64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L889" title="View source at line 889">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-f64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-f64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-f64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L910" title="View source at line 910">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L499" title="View source at line 499">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-i16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-i16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L718" title="View source at line 718">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-i32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-i32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L736" title="View source at line 736">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L754" title="View source at line 754">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-i8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-i8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L700" title="View source at line 700">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-isize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-isize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L847" title="View source at line 847">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L505" title="View source at line 505">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-u16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-u16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L790" title="View source at line 790">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L808" title="View source at line 808">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-u64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L826" title="View source at line 826">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-u8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L772" title="View source at line 772">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i128-to-usize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code><span class="doc-sig-links"><a href="#v-saturating-i128-to-usize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L841" title="View source at line 841">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-i16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L543" title="View source at line 543">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-i16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L551" title="View source at line 551">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-i32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L560" title="View source at line 560">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-i32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L568" title="View source at line 568">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-i64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L577" title="View source at line 577">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-i64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L585" title="View source at line 585">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-i8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L526" title="View source at line 526">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-i8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-i8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-i8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L534" title="View source at line 534">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-isize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-isize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-isize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L683" title="View source at line 683">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-isize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-isize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-isize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L689" title="View source at line 689">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-mul-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-mul-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-mul-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L92" title="View source at line 92">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-mul-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-mul-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-mul-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L309" title="View source at line 309">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-neg-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-neg-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-neg-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L257" title="View source at line 257">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-neg-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-neg-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-neg-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L471" title="View source at line 471">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-sub-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-sub-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-sub-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L87" title="View source at line 87">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-sub-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-sub-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-sub-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L304" title="View source at line 304">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L517" title="View source at line 517">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-i16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-i16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L727" title="View source at line 727">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-i32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-i32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L745" title="View source at line 745">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L763" title="View source at line 763">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-i8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-i8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L709" title="View source at line 709">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-isize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-isize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L859" title="View source at line 859">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L511" title="View source at line 511">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-u16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-u16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L799" title="View source at line 799">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L817" title="View source at line 817">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-u64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L835" title="View source at line 835">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-u8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L781" title="View source at line 781">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u128-to-usize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code><span class="doc-sig-links"><a href="#v-saturating-u128-to-usize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L853" title="View source at line 853">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-u16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L615" title="View source at line 615">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-u16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L621" title="View source at line 621">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-u32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L634" title="View source at line 634">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-u32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L640" title="View source at line 640">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-u64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L653" title="View source at line 653">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-u64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L659" title="View source at line 659">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-u8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L596" title="View source at line 596">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-u8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-u8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-u8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L602" title="View source at line 602">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-usize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-usize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-saturating-usize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L667" title="View source at line 667">Source</a></span></div>
</article>

<article class="doc-entry" id="v-saturating-usize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">saturating-usize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-saturating-usize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L675" title="View source at line 675">Source</a></span></div>
</article>

<article class="doc-entry" id="v-simd-bitselect">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-bitselect</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-bitselect" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L334" title="View source at line 334">Source</a></span></div>
<div class="doc-body">

Bitwise select across 128 bits: (mask & when-one) | (~mask & when-zero).

</div>
</article>

<article class="doc-entry" id="v-simd-i16x8-ashr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-ashr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i16x8-ashr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L481" title="View source at line 481">Source</a></span></div>
<div class="doc-body">

Lane-wise arithmetic right shift (masked modulo 16) on 8 signed I16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-i16x8-cmplt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i16x8-cmplt" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L516" title="View source at line 516">Source</a></span></div>
<div class="doc-body">

Lane-wise signed less-than mask on 8 I16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-i16x8-smax">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-smax</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i16x8-smax" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L537" title="View source at line 537">Source</a></span></div>
<div class="doc-body">

Lane-wise signed maximum on 8 I16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-i16x8-smin">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i16x8-smin</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i16x8-smin" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L527" title="View source at line 527">Source</a></span></div>
<div class="doc-body">

Lane-wise signed minimum on 8 I16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-i32x4-ashr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i32x4-ashr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i32x4-ashr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L610" title="View source at line 610">Source</a></span></div>
<div class="doc-body">

Lane-wise arithmetic right shift (masked modulo 32) on 4 signed I32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-i32x4-smax">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i32x4-smax</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i32x4-smax" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L654" title="View source at line 654">Source</a></span></div>
<div class="doc-body">

Lane-wise signed maximum on 4 I32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-i32x4-smin">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-i32x4-smin</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-i32x4-smin" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L644" title="View source at line 644">Source</a></span></div>
<div class="doc-body">

Lane-wise signed minimum on 4 I32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-add">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-add" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L425" title="View source at line 425">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping addition on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-cmpeq">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-cmpeq</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-cmpeq" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L494" title="View source at line 494">Source</a></span></div>
<div class="doc-body">

Lane-wise equality mask on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-cmplt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-cmplt" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L505" title="View source at line 505">Source</a></span></div>
<div class="doc-body">

Lane-wise unsigned less-than mask on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-mul">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-mul" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L445" title="View source at line 445">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping multiplication on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-shl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-shl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-shl" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L455" title="View source at line 455">Source</a></span></div>
<div class="doc-body">

Lane-wise left shift (masked modulo 16) on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-shr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-shr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-shr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L468" title="View source at line 468">Source</a></span></div>
<div class="doc-body">

Lane-wise logical right shift (masked modulo 16) on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-splat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-splat" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L416" title="View source at line 416">Source</a></span></div>
<div class="doc-body">

Broadcast one U16 into all 8 16-bit lanes of a U128.

</div>
</article>

<article class="doc-entry" id="v-simd-u16x8-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u16x8-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u16x8-sub" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L435" title="View source at line 435">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping subtraction on 8 U16 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-add">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-add" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L556" title="View source at line 556">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping addition on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-cmpeq">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-cmpeq</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-cmpeq" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L664" title="View source at line 664">Source</a></span></div>
<div class="doc-body">

Lane-wise equality mask on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-cmplt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-cmplt" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L675" title="View source at line 675">Source</a></span></div>
<div class="doc-body">

Lane-wise unsigned less-than mask on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-mul">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-mul</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-mul" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L576" title="View source at line 576">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping multiplication on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-pack">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-pack</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-pack" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L686" title="View source at line 686">Source</a></span></div>
<div class="doc-body">

Pack four U32 lanes into a U128 with lane 0 in the least-significant 32 bits.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-rotl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-rotl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-rotl" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L622" title="View source at line 622">Source</a></span></div>
<div class="doc-body">

Lane-wise left rotation on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-rotr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-rotr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-rotr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L633" title="View source at line 633">Source</a></span></div>
<div class="doc-body">

Lane-wise right rotation on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-shl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-shl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-shl" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L586" title="View source at line 586">Source</a></span></div>
<div class="doc-body">

Lane-wise left shift (masked modulo 32) on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-shr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-shr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-shr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L598" title="View source at line 598">Source</a></span></div>
<div class="doc-body">

Lane-wise logical right shift (masked modulo 32) on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-splat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-splat" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L547" title="View source at line 547">Source</a></span></div>
<div class="doc-body">

Broadcast one U32 into all 4 32-bit lanes of a U128.

</div>
</article>

<article class="doc-entry" id="v-simd-u32x4-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u32x4-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u32x4-sub" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L566" title="View source at line 566">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping subtraction on 4 U32 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-add">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-add" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L714" title="View source at line 714">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping addition on 2 U64 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-pack">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-pack</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-pack" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L784" title="View source at line 784">Source</a></span></div>
<div class="doc-body">

Pack two U64 lanes into a U128 with lane 0 in the least-significant 64 bits.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-rotl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-rotl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-rotl" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L760" title="View source at line 760">Source</a></span></div>
<div class="doc-body">

Lane-wise left rotation on 2 U64 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-rotr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-rotr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-rotr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L772" title="View source at line 772">Source</a></span></div>
<div class="doc-body">

Lane-wise right rotation on 2 U64 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-shl">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-shl</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-shl" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L734" title="View source at line 734">Source</a></span></div>
<div class="doc-body">

Lane-wise left shift (masked modulo 64) on 2 U64 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-shr">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-shr</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-shr" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L747" title="View source at line 747">Source</a></span></div>
<div class="doc-body">

Lane-wise logical right shift (masked modulo 64) on 2 U64 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-splat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-splat" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L705" title="View source at line 705">Source</a></span></div>
<div class="doc-body">

Broadcast one U64 into both 64-bit lanes of a U128.

</div>
</article>

<article class="doc-entry" id="v-simd-u64x2-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u64x2-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u64x2-sub" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L724" title="View source at line 724">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping subtraction on 2 U64 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-add">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-add</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u8x16-add" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L353" title="View source at line 353">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping addition on 16 U8 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-cmpeq">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-cmpeq</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u8x16-cmpeq" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L373" title="View source at line 373">Source</a></span></div>
<div class="doc-body">

Lane-wise equality mask (0xFF per matching lane, 0x00 otherwise) on 16 U8 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-cmpgt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-cmpgt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u8x16-cmpgt" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L395" title="View source at line 395">Source</a></span></div>
<div class="doc-body">

Lane-wise unsigned greater-than mask on 16 U8 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-cmplt">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-cmplt</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u8x16-cmplt" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L384" title="View source at line 384">Source</a></span></div>
<div class="doc-body">

Lane-wise unsigned less-than mask on 16 U8 lanes.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-movemask">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-movemask</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 65535) }</code><span class="doc-sig-links"><a href="#v-simd-u8x16-movemask" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L406" title="View source at line 406">Source</a></span></div>
<div class="doc-body">

Extract the sign bit of each of the 16 byte lanes into the low 16 bits of a U32.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-splat">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-splat</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u8x16-splat" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L344" title="View source at line 344">Source</a></span></div>
<div class="doc-body">

Broadcast one U8 into all 16 byte lanes of a U128.

</div>
</article>

<article class="doc-entry" id="v-simd-u8x16-sub">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">simd-u8x16-sub</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-simd-u8x16-sub" title="Permalink">#</a><a href="/packages/stdlib/prim/wide/source/#L363" title="View source at line 363">Source</a></span></div>
<div class="doc-body">

Lane-wise wrapping subtraction on 16 U8 lanes.

</div>
</article>

<article class="doc-entry" id="v-swap-bytes-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">swap-bytes-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-swap-bytes-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L208" title="View source at line 208">Source</a></span></div>
</article>

<article class="doc-entry" id="v-swap-bytes-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">swap-bytes-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-swap-bytes-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L422" title="View source at line 422">Source</a></span></div>
</article>

<article class="doc-entry" id="v-trailing-zeros-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">trailing-zeros-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code><span class="doc-sig-links"><a href="#v-trailing-zeros-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L197" title="View source at line 197">Source</a></span></div>
</article>

<article class="doc-entry" id="v-trailing-zeros-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">trailing-zeros-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> { cinch-result: U32 | (0 &lt;= cinch-result &amp;&amp; cinch-result &lt;= 128) }</code><span class="doc-sig-links"><a href="#v-trailing-zeros-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L411" title="View source at line 411">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u128-to-f32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u128-to-f32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F32">F32</a></code><span class="doc-sig-links"><a href="#v-u128-to-f32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L871" title="View source at line 871">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u128-to-f64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u128-to-f64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="F64">F64</a></code><span class="doc-sig-links"><a href="#v-u128-to-f64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L876" title="View source at line 876">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-u128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L507" title="View source at line 507">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-u16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L611" title="View source at line 611">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u16-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 65535 &amp;&amp; cinch-result == x)) }</code><span class="doc-sig-links"><a href="#v-u16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L606" title="View source at line 606">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-u32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L630" title="View source at line 630">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u32-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 4294967295 &amp;&amp; cinch-result == x)) }</code><span class="doc-sig-links"><a href="#v-u32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L625" title="View source at line 625">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-u64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L649" title="View source at line 649">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u64-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 18446744073709551615 &amp;&amp; cinch-result == x)) }</code><span class="doc-sig-links"><a href="#v-u64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L644" title="View source at line 644">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-u8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L592" title="View source at line 592">Source</a></span></div>
</article>

<article class="doc-entry" id="v-u8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">u8-to-u128</strong> :: <span class="tok-variable">x</span> : <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> { cinch-result: U128 | (0 &lt;= cinch-result &amp;&amp; (cinch-result &lt;= 255 &amp;&amp; cinch-result == x)) }</code><span class="doc-sig-links"><a href="#v-u8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L587" title="View source at line 587">Source</a></span></div>
</article>

<article class="doc-entry" id="v-usize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">usize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-usize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L663" title="View source at line 663">Source</a></span></div>
</article>

<article class="doc-entry" id="v-usize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">usize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-usize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L671" title="View source at line 671">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-add-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-add-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-add-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L60" title="View source at line 60">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-add-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-add-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-add-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L277" title="View source at line 277">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L501" title="View source at line 501">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-i16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-i16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L711" title="View source at line 711">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-i32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-i32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L729" title="View source at line 729">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L747" title="View source at line 747">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-i8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-i8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L693" title="View source at line 693">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-isize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-isize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L843" title="View source at line 843">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L487" title="View source at line 487">Source</a></span></div>
<div class="doc-body">

Conversions with every numeric type.

</div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-u16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-u16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L783" title="View source at line 783">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L801" title="View source at line 801">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-u64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L819" title="View source at line 819">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-u8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L765" title="View source at line 765">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i128-to-usize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code><span class="doc-sig-links"><a href="#v-wrapping-i128-to-usize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L837" title="View source at line 837">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L545" title="View source at line 545">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L547" title="View source at line 547">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L562" title="View source at line 562">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L564" title="View source at line 564">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L579" title="View source at line 579">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L581" title="View source at line 581">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L528" title="View source at line 528">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-i8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-i8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-i8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L530" title="View source at line 530">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-isize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-isize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-isize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L685" title="View source at line 685">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-isize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-isize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-isize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L691" title="View source at line 691">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-mul-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-mul-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-mul-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L70" title="View source at line 70">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-mul-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-mul-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-mul-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L287" title="View source at line 287">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-neg-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-neg-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-neg-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L77" title="View source at line 77">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-neg-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-neg-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-neg-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L294" title="View source at line 294">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-shl-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-shl-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-shl-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L159" title="View source at line 159">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-shl-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-shl-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-shl-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L373" title="View source at line 373">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-shr-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-shr-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-shr-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L166" title="View source at line 166">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-shr-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-shr-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-shr-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L380" title="View source at line 380">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-sub-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-sub-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-sub-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L65" title="View source at line 65">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-sub-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-sub-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-sub-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L282" title="View source at line 282">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L491" title="View source at line 491">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-i16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I16">I16</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-i16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L720" title="View source at line 720">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-i32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I32">I32</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-i32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L738" title="View source at line 738">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-i64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I64">I64</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-i64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L756" title="View source at line 756">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-i8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-i8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="I8">I8</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-i8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L702" title="View source at line 702">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-isize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-isize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Isize">Isize</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-isize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L855" title="View source at line 855">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L513" title="View source at line 513">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-u16">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u16</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-u16" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L792" title="View source at line 792">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-u32">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u32</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-u32" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L810" title="View source at line 810">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-u64">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u64</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-u64" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L828" title="View source at line 828">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-u8">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-u8</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-u8" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L774" title="View source at line 774">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u128-to-usize">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u128-to-usize</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a></code><span class="doc-sig-links"><a href="#v-wrapping-u128-to-usize" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L849" title="View source at line 849">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u16-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u16-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u16-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L617" title="View source at line 617">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u16-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u16-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U16">U16</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u16-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L623" title="View source at line 623">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u32-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u32-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u32-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L636" title="View source at line 636">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u32-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u32-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U32">U32</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u32-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L642" title="View source at line 642">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u64-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u64-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u64-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L655" title="View source at line 655">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u64-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u64-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U64">U64</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u64-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L661" title="View source at line 661">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u8-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u8-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u8-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L598" title="View source at line 598">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-u8-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-u8-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="U8">U8</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-u8-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L604" title="View source at line 604">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-usize-to-i128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-usize-to-i128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code><span class="doc-sig-links"><a href="#v-wrapping-usize-to-i128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L669" title="View source at line 669">Source</a></span></div>
</article>

<article class="doc-entry" id="v-wrapping-usize-to-u128">
<div class="doc-sig-bar"><code class="doc-sig"><strong class="doc-decl-name tok-variable">wrapping-usize-to-u128</strong> :: <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/machine/" title="Usize">Usize</a> <span class="tok-operator">-&gt;</span> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code><span class="doc-sig-links"><a href="#v-wrapping-usize-to-u128" title="Permalink">#</a><a href="/packages/stdlib/data/wide/source/#L677" title="View source at line 677">Source</a></span></div>
</article>

# Instances

Exported checked instances declared in this module. For law checking, see [rewrites and optimization](../reference/12-rewrites-and-optimization.md).

<ul class="doc-module-instances">
<li id="i-Bits_I128"><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Bits_I128</code></span><div class="doc-child-prose">The Bits instances, with the modulo-width shift and mask rules of Data.Machine's.</div></li>
<li id="i-Bits_U128"><code>algebra/bits.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/bits/#c-Bits" title="Bits">Bits</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Bits_U128</code></span></li>
<li id="i-Eq_I128"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Eq_I128</code></span><div class="doc-child-prose">The order instances: signed order on I128, unsigned on U128 (primitive types specification section 8).</div></li>
<li id="i-Eq_U128"><code>relation/eq.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/eq/#c-Eq" title="Eq">Eq</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Eq_U128</code></span></li>
<li id="i-Ord_I128"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Ord_I128</code></span></li>
<li id="i-Ord_U128"><code>relation/ord.<a class="doc-type-link tok-constructor" href="/packages/stdlib/relation/ord/#c-Ord" title="Ord">Ord</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Ord_U128</code></span></li>
<li id="i-SaturatingAddI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingAddI128</code></span></li>
<li id="i-SaturatingAddU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingAddU128</code></span></li>
<li id="i-SaturatingMulI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingMulI128</code></span></li>
<li id="i-SaturatingMulU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingMulU128</code></span></li>
<li id="i-SaturatingNegI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingNegI128</code></span></li>
<li id="i-SaturatingNegU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingNegU128</code></span></li>
<li id="i-SaturatingSubI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingSubI128</code></span></li>
<li id="i-SaturatingSubU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.SaturatingSubU128</code></span></li>
<li id="i-Show_I128"><code>text/show.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/show/#c-Show" title="Show">Show</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Show_I128</code></span><div class="doc-child-prose">Show is the decimal of the value, through Int.</div></li>
<li id="i-Show_U128"><code>text/show.<a class="doc-type-link tok-constructor" href="/packages/stdlib/text/show/#c-Show" title="Show">Show</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Implicit · <code>data/wide.Show_U128</code></span></li>
<li id="i-WrappingAddI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingAddI128</code></span><div class="doc-child-prose">Explicit (non-implicit) wrapping and saturating arithmetic instances.</div></li>
<li id="i-WrappingAddU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Add" title="Add">Add</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingAddU128</code></span></li>
<li id="i-WrappingMulI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingMulI128</code></span></li>
<li id="i-WrappingMulU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Mul" title="Mul">Mul</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingMulU128</code></span></li>
<li id="i-WrappingNegI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingNegI128</code></span></li>
<li id="i-WrappingNegU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Neg" title="Neg">Neg</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingNegU128</code></span></li>
<li id="i-WrappingSubI128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="I128">I128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingSubI128</code></span></li>
<li id="i-WrappingSubU128"><code>algebra/arithmetic.<a class="doc-type-link tok-constructor" href="/packages/stdlib/algebra/arithmetic/#c-Sub" title="Sub">Sub</a> <a class="doc-type-link tok-constructor" href="/packages/stdlib/data/wide/" title="U128">U128</a></code> <span class="doc-inst-meta">Explicit · <code>data/wide.WrappingSubU128</code></span></li>
</ul>
