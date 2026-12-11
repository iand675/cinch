# How memory layout works

Every type in a program has a source-level definition, yet storing every small struct or optional value as a heap-allocated object wastes memory and pointer chases. Cinch separates a declaration's **source type** from its **physical memory layout**: you write ordinary algebraic data types, records, refinements, and polymorphic functions, and the compiler chooses the most compact native representation that preserves soundness, reference counting, and module boundaries.

This chapter covers the full layout pipeline shared by the Rust seed (`seed/`) and the self-hosted compiler (`compiler/`). It starts with how the compiler classifies values and packs closed sums or small records into single machine words, then covers inline value structs, call-boundary unboxing, and the 64-bit header layout on the heap.

For C ABI layout rules, padding, alignment, `#[repr(transparent)]`, and foreign boundary marshaling (`#[byval]` and `#[sret]`), see [Type layout and runtime representation](24-type-layout.md). For the complete `#[repr(...)]` and `#[unpack]` attribute index, see [Attributes and pragmas](23-attributes-and-pragmas.md).

# Layout pipeline at a glance

When the compiler checks a module and lowers it to LLVM IR, each type passes through a fixed hierarchy of layout decisions:

| Stage | Applies to | Result | Controlled by |
| --- | --- | --- | --- |
| 1. Explicit representation | Types carrying `#[repr(...)]` | C struct, `#[repr(value)]` POD struct, `#[repr(transparent)]`, `#[repr(unboxed)]`, `#[repr(niche)]`, or fixed discriminant | `#[repr(...)]` |
| 2. Default niche fusion & bit-packing | Unannotated closed `data` sums and small bit-packable `data` records | 1-word `Raw` or `TObj` value with zero heap allocation | Automatic (opt-in error checking via `#[repr(niche)]`) |
| 3. Polymorphic niche specialization | Unannotated polymorphic sums whose payload arms are type parameters or boxed objects | `TObj` pointer-tagged word at `Obj` instantiations; ordinary boxed layout elsewhere | Automatic (demand-driven specialization) |
| 4. Default record unpacking | Unannotated monomorphic records with small leaf product fields | Nested product fields stored inline in the enclosing block | Automatic (`#[unpack]` forces; `#[nounpack]` disables) |
| 5. Uniform boxed representation | Recursive types, `open data` types, large products, remaining sums | 8-byte-aligned heap or static block behind a 1-word `Obj` pointer | Default fallback |
| 6. Call & lifetime elision | Functions returning or taking products or small sums, non-escaping blocks | Register returns (CPR/CSR), unboxed workers (`#ww`), stack frames (`RC_FRAME`), in-place Perceus reuse | Automatic in simplifier, ownership, stack, and codegen |

All six stages preserve source-level semantics, type identity, instance resolution, and refinement proofs. Layout choices that affect cross-module calling conventions enter `.cpk` v1 (`CINCHPK1`) interfaces and hash into `iface_hash`.

# Representation classes

To decide which values need reference-count traffic and pointer maps at runtime, the compiler assigns each slot (function parameter, local binder, constructor field, and return value) a representation class (`seed/src/repr.rs` and `compiler/cinch/runtime-ir.cinch`):

| Class | ABI token | Width | Counted | LLVM type | Used for |
| --- | --- | --- | --- | --- | --- |
| `Raw` | `R` | 1 word | Never | `i64` (narrowed at direct boundaries) | Machine scalars (`Bool`, `I8`..`I64`, `U8`..`U64`, `F32`, `F64`, `Char`, `Unit`, `Symbol`), opaque handles, `Raw` niche/bit-packed types, refinement-proved immediate `Int`/`Nat` |
| `Obj` | `O` | 1 word | Always | `i64` / `ptr` | Heap and static blocks: ordinary records/ADTs, closures, dictionaries, `String`, `Bytes`, arrays, tuples |
| `TObj` | `T` | 1 word | If bit 0 is `0` | `i64` | Arbitrary-precision `Nat`/`Int` (immediate when odd, boxed bignum when even), pointer-tagged `Obj` niche sums, active polymorphic niche sums |
| `Wide` | `W` | 2 words | Never | `i128` | `I128`, `U128` (boxed at polymorphic word-only edges via `WideBox`) |
| `Val` | `V<sz>a<al>` | `sz` bytes | Never | `i64`, `{ i64, i64 }`, or indirect `ptr` / `sret` | `#[repr(value)]` POD structs and `FixedArray n a` |
| `Param(i)` | none | Specialized | Per call vector | Resolved on demand | Generic type parameters, specialized into `unit@RO`, `unit@OO`, and so on |
| `PolyNiche(mask)` | none | Specialized | Per call vector | `TObj` if all masked params are `Obj`, else `Obj` | Polymorphic sums eligible for pointer-tagged niche specialization |

## Direct-boundary narrowing

Polymorphic slots stay uniform 64-bit words so one specialized copy works for all `Raw` types or all `Obj` types. At direct monomorphic calls, the code generator narrows arguments and results to their proved width:

- `U8`, `I8`, `Bool` cross as `i8`; `U16`, `I16` as `i16`; `U32`, `I32`, `F32`, `Char` as `i32`.
- Counted pointers, `Nat`, and `Int` cross at target pointer width (`i64` on 64-bit native targets, `i32` on `wasm32`).
- Indirect apply stubs marshal between uniform word frames and narrowed direct entries.

## Refinement-proved `TObj` to `Raw` RC elision

Unrefined `Nat` and `Int` have class `TObj`: values that fit in a tagged immediate encode as `(n << 1) | 1`, while larger magnitudes allocate a bignum block. Every `TObj` copy or drop must test bit 0 at runtime.

When a refinement predicate proves that a `Nat` or `Int` always fits inside the target's immediate range, the compiler downgrades its representation class from `TObj` to **`Raw`**:

- On 64-bit targets: `Nat` with proved upper bound `<= 2^62 - 1` (`4_611_686_018_427_387_903`), or `Int` with proved bounds in `[-(2^62 - 1), 2^62 - 1]`.
- On `wasm32`: `Nat` with upper bound `<= 2^31 - 1`, or `Int` in `[-(2^30 - 1), 2^30 - 1]`.

Because the tagged immediate bit encoding stays identical, conversions between refined and unrefined integers cost zero instructions while all reference-counting checks on the refined type vanish statically:

<!-- cinch:run exit=0 -->
```cinch
type SmallNat = { n: Nat | n <= 1000 }

add-small: SmallNat -> SmallNat -> Nat
add-small a b = a + b

main: Int
main =
  if add-small 40 2 == 42 then 0 else 1
```

# Automatic niche fusion and `#[repr(niche)]`

Wrapper types like `MaybeId` or small 4-byte records like `Rgba` often waste a full heap allocation just to carry a tag bit. By default, the compiler attempts **niche fusion** on every unannotated closed `data` declaration and every small unannotated single-constructor `data` record whose fields pack into one 64-bit word.

When niche fusion succeeds, the type occupies **one 64-bit word** (`Raw` or `TObj`) with zero heap wrapper allocation. You do not need `#[repr(niche)]` to earn this layout; adding `#[repr(niche)]` turns niche fusion into a checked requirement so the compiler fails if no single-word plan exists.

The compiler skips default niche fusion (falling back to ordinary layout) when a declaration:

- Already carries an explicit `#[repr(...)]` attribute or `#[unpack]` field.
- Is an `open data` declaration, opaque type, or `codata` declaration.
- Is exported from the module while keeping one or more of its constructors private (preventing layout leakage across an abstraction boundary).
- Is `data/core/Option` or `data/core/Result` (which use uniform layout plus polymorphic CSR so generic `Option a` and `Result e a` stay uniform across `Raw` and `Obj` instantiations).

## How niche domains work

Every payload type contributes an **occupied value domain** that tells the layout planner which 64-bit bit patterns are used and which unused patterns ("niches") can encode extra variants:

| Payload type | Occupied domain | Available niches |
| --- | --- | --- |
| `Unit`, `Bool` | Unsigned `[0, 0]`, `[0, 1]` | All other 64-bit patterns |
| `U8`, `U16`, `U32`, `Char` | Unsigned `[0, max]` (`0x10FFFF` for `Char`) | Values above `max` |
| `I8`, `I16`, `I32` | Signed `[min, max]` | Values outside `[min, max]` |
| Refined `I64` / `U64` / scalars | Narrowed `[lo, hi]` minus proved `!= k` exclusions | Excluded values and out-of-range values |
| Refined immediate `Nat` / `Int` | Odd integers (`bit 0 == 1`) | All even integers (`0, 2, 4, ...`) |
| Unrefined `Nat` / `Int` | Non-zero `TObj` words (odd immediates + non-null aligned pointers) | `0` (`null`) |
| `F32` | Low 32 bits (`0 ..= 0xFFFF_FFFF`) | Values `>= 0x1_0000_0000` |
| `F64` | Canonicalized IEEE-754 bits (NaNs canonicalized to `0x7FF8_0000_0000_0000`) | Quiet-NaN bit patterns `0x7FF8_0000_0000_0001..` |
| Boxed `Obj` (`String`, `Bytes`, records, closures, and so on) | Non-null 8-byte-aligned pointers (`w != 0 && (w & 7) == 0`) | `0`, odd immediates (`bit 0 == 1`), and even low tags `2`, `4` |
| Nested niche `data` type | Union of its arms' occupied values and sentinels | Remaining unused patterns, avoiding sentinel collision |
| `I128`, `U128`, `Symbol`, `FixedArray`, `#[repr(value)]`, opaque | Not single-word nichable | None |

## Refinement-driven scalar niches and nested sums

Refinements feed directly into layout planning. A `data` type carrying `{ x: I64 | x /= 0 }` places its nullary sentinel at `0`, `{ x: I64 | x >= 0 && x <= 100 }` fits multiple nullary variants outside `[0, 100]`, disjoint refined arms share one `Raw` word without tag bits, and a nested sum around another niche type picks fresh sentinels that never collide with the inner type:

<!-- cinch:run exit=0 -->
```cinch
type NonZeroI64 = { x: I64 | x /= 0 }

data MaybeNonZero
  | NoVal
  | SomeVal NonZeroI64

data NestedMaybe
  | OuterNone
  | OuterSome MaybeNonZero

read-nested: NestedMaybe -> I64
read-nested m = case m of
  OuterNone -> 1
  OuterSome NoVal -> 2
  OuterSome (SomeVal n) -> n

main: Int
main =
  let
    a = read-nested OuterNone
    b = read-nested (OuterSome NoVal)
    c = read-nested (OuterSome (SomeVal 39))
  in if wrapping-add-i64 (wrapping-add-i64 a b) c == 42 then 0 else 1
```

## 3-bit pointer tagging for multi-pointer and mixed sums

Every heap and static Cinch block is 8-byte aligned, so the low 3 bits (`bits 0..3`) of any `Obj` pointer are always `000`. The layout planner uses those free bits to fold mixed pointer and scalar sums into one word:

- **Up to 3 boxed `Obj` payload arms** receive distinct even low pointer tags: **`0`**, **`2`**, and **`4`** (tag `6` is reserved; odd tags have `bit 0 == 1` and denote uncounted immediates).
- **Nullary variants** take `0` (`null`) first, then odd immediate sentinels (`1`, `3`, `5`, ...).
- **Small raw payload arms** (such as `Bool` or `I32`) share the same 1-word `TObj` representation alongside up to 3 `Obj` arms by shifting their payload above an odd tag word (`bit 0 == 1`).

The layout planner assigns the resulting sum class **`TObj`**. Reference-counting operations (`cinch_dup`, `cinch_drop`, `cinch_mark_mt`) test bit `0` to skip odd immediates and `0`, clear the tag bits (`ptr & ~6`) to reach the block header, and preserve the tag bits during multi-threaded sharing (`cinch_mark_mt`).

<!-- cinch:run exit=0 -->
```cinch
data MiniJson
  | JNull
  | JBool Bool
  | JCode I32
  | JStr String
  | JArr (List String)
  | JObj (List (String, String))

score: MiniJson -> I64
score j = case j of
  JNull -> 1
  JBool b -> if b then 2 else 3
  JCode n -> if n == 7 then 4 else 0
  JStr _ -> 5
  JArr _ -> 10
  JObj _ -> 20

main: Int
main =
  let
    total = wrapping-add-i64
      (wrapping-add-i64 (score JNull) (wrapping-add-i64 (score (JBool True)) (score (JCode 7))))
      (wrapping-add-i64 (score (JStr "a")) (wrapping-add-i64 (score (JArr ["b"])) (score (JObj [("k", "v")]))))
  in if total == 42 then 0 else 1
```

`MiniJson` packs all six variants into one 64-bit `TObj` word (`JStr` = tag 0, `JArr` = tag 2, `JObj` = tag 4, `JNull` = `0`, and `JBool`/`JCode` in the odd immediate subspace).

## Bit-packed multi-field products and sums

When every field of a closed monomorphic `data` record or constructor has a small raw domain (such as `Bool`, `U8`, `I32`, or `{ n: I64 | n >= 0 && n <= 1023 }`) and all fields plus any constructor tag fit in **64 bits**, the compiler bit-packs the entire value into a single **`Raw`** 64-bit word:

- Single-constructor bit-packed records (such as `Rgba` below) use zero tag bits and pack fields sequentially with bias subtraction and masking.
- Multi-constructor sums mixing bit-packed arms, nullaries, and up to 3 `Obj` pointer arms pack into one `Raw` word (tag in the low bits, fields above) or one `TObj` word alongside tagged pointers.
- Bit-packed records below 64 bits still leave unused bit patterns, so an enclosing sum such as `MaybeRgba` fuses into the remaining bits of the same 64-bit word.

<!-- cinch:run exit=0 -->
```cinch
data Rgba = {
  r: U8,
  g: U8,
  b: U8,
  a: U8,
}

data MaybeRgba
  | NoColor
  | Color Rgba

channel-sum: MaybeRgba -> I64
channel-sum c = case c of
  NoColor -> 0
  Color (Rgba { r, g, b, a }) ->
    wrapping-add-i64
      (wrapping-add-i64 (u8-to-i64 r) (u8-to-i64 g))
      (wrapping-add-i64 (u8-to-i64 b) (u8-to-i64 a))

main: Int
main =
  let s = channel-sum (Color (Rgba { r = 10, g = 12, b = 15, a = 5 }))
  in if s == 42 then 0 else 1
```

## NaN-sentinel `F64` and `F32` sums

IEEE-754 floating-point sums also collapse into a single `Raw` word:

- **`F64` sums:** Constructing a payload arm carrying `F64` canonicalizes any NaN input (signaling or quiet, with any payload) to quiet canonical NaN `0x7FF8_0000_0000_0000`. Nullary variants take distinct quiet-NaN sentinels starting at `0x7FF8_0000_0000_0001`, leaving every finite value, `±0.0`, `±Infinity`, and canonical `NaN` distinct.
- **`F32` sums:** `F32` occupies only the low 32 bits (`0 ..= 0xFFFF_FFFF`) of a 64-bit word, so nullary sentinels sit cleanly above `2^32 - 1` (`0x1_0000_0000`, `0x1_0000_0001`, ...).
- **Nested sums:** Nested `F64` and `F32` sums draw consecutive unused sentinels so outer and inner nullaries never collide.

<!-- cinch:run exit=0 -->
```cinch
data MaybeF64
  | NoF64
  | HasF64 F64

read-f64: MaybeF64 -> F64
read-f64 x = case x of
  NoF64 -> 0.0
  HasF64 v -> v

main: Int
main =
  if feq-f64 (read-f64 (HasF64 42.0)) 42.0 && feq-f64 (read-f64 NoF64) 0.0 then 0 else 1
```

## Polymorphic niche specialization

Polymorphic sums such as `Outcome e a` cannot pick one concrete layout at declaration time because `a` might be instantiated with `I64` (`Raw`) at one call site and `String` (`Obj`) at another.

When an unannotated polymorphic `data` type has:

- At least two constructors,
- Between `1` and `3` single-field payload constructors whose payloads are type parameters or concrete non-null `Obj` types, and
- Any number of nullary constructors,

the compiler attaches a **polymorphic niche plan** (`PolyNiche(mask)`, where `mask` tracks which type-parameter positions must be `Obj`).

During demand-driven class specialization:

- Whenever every required type parameter resolves to `Obj` (such as `Outcome String (List Int)`), the sum activates its 1-word pointer-tagged **`TObj`** layout with zero wrapper allocation.
- Whenever a required parameter is `Raw`, `TObj`, `Wide`, or `Val` (such as `Outcome String I64`), it falls back to ordinary boxed heap layout (where CSR can still unbox return values in registers).

<!-- cinch:run exit=0 -->
```cinch
data Outcome e a
  | Pending
  | Failed e
  | Ready a

score: Outcome String String -> I64
score o = case o of
  Pending -> 1
  Failed _ -> 10
  Ready _ -> 31

main: Int
main =
  let total = wrapping-add-i64 (score Pending) (wrapping-add-i64 (score (Failed "err")) (score (Ready "ok")))
  in if total == 42 then 0 else 1
```

## Explicit `#[repr(niche)]` checks

Adding `#[repr(niche)]` turns automatic niche fusion into a compile-time contract so any refactor that silently breaks single-word packing fails the build. The compiler rejects `#[repr(niche)]` on `open data` types, on sums with no unused bit patterns (such as an unrefined `I64` paired with a nullary variant), and on multi-field products that exceed one 64-bit word:

<!-- cinch:reject contains="repr(niche)" -->
```cinch
#[repr(niche)]
data FullI64
  | Empty
  | Full I64

main: Int
main = 0
```

<!-- cinch:reject contains="repr(niche)" -->
```cinch
#[repr(niche)]
data MultiWord = {
  a: U64,
  b: U64,
}

main: Int
main = 0
```

# Inline POD value types: `#[repr(value)]` and `FixedArray`

Tight numeric loops and FFI data structures often need multi-field aggregates stored **inline by value** without heap headers, reference counting, or pointer indirection. Attach `#[repr(value)]` to a single-constructor `data` record or use `FixedArray n a` to enforce an inline value layout.

Every field of a `#[repr(value)]` record or `FixedArray n a` must be **plain old data (POD)**: non-refcounted scalars (`Unit`, `Bool`, `I8`..`I128`, `U8`..`U128`, `Isize`, `Usize`, `F32`, `F64`, `Char`), foreign pointers, other `#[repr(value)]` records, or `FixedArray n a`. You can combine `value` with `C`, `align(N)`, or `packed(N)` (such as `#[repr(C, value, packed(2))]` or `#[repr(value, align(64))]`).

`#[repr(value)]` records and `FixedArray n a` receive representation class `Val { size, align }` (`V<size>a<align>` in ABI tables) and follow a four-tier native calling convention (`ValueAbi`):

| Byte size & alignment | Native LLVM parameter & return ABI |
| --- | --- |
| `size == 0` | Zero-sized (`i64 0` dummy register, no memory traffic) |
| `1 <= size <= 8` and `align <= 16` | Passed and returned directly in one `i64` register |
| `9 <= size <= 16` and `align <= 16` | Passed and returned directly in `{ i64, i64 }` registers |
| `size > 16` or `align > 16` | Passed by `ptr readonly align <al> dereferenceable(<sz>)`; returned via caller stack `sret([<sz> x i8])` |

Because `#[repr(value)]` values carry no heap header or reference counts, functions operating on them satisfy `#[no-alloc]` directly:

<!-- cinch:run exit=0 -->
```cinch
#[repr(value)]
data Vec2 = {
  x: U64,
  y: U64,
}

#[repr(value, align(64))]
data CacheLine = {
  val: U64,
}

#[no-alloc]
add-vec2: Vec2 -> Vec2 -> Vec2
add-vec2 a b = Vec2 {
  x = wrapping-add-u64 a.x b.x,
  y = wrapping-add-u64 a.y b.y,
}

#[no-alloc]
bump-line: CacheLine -> CacheLine
bump-line c = CacheLine { val = wrapping-add-u64 c.val 1 }

main: Int
main =
  let
    v = add-vec2 (Vec2 { x = 10, y = 20 }) (Vec2 { x = 5, y = 7 })
    c = bump-line (CacheLine { val = 41 })
  in if v.x == 15 && v.y == 27 && c.val == 42 then 0 else 1
```

# Record field unpacking: automatic, `#[unpack]`, and `#[nounpack]`

Composing domain types out of small helper records (`Vec3` inside `Ray`) normally adds an extra pointer dereference per nested field. For ordinary heap-allocated monomorphic `data` records (those without `#[repr(C)]`, `#[repr(value)]`, `#[repr(unboxed)]`, or bit-packed niche layout), Cinch automatically stores small nested product fields inline inside the enclosing record's payload.

## Default auto-unpacking rules

A field `f: T` of a monomorphic native `data` record `R` unpacks automatically when all five conditions hold:

1. `T` is a monomorphic single-constructor native product (`data` record or single-constructor product) defined in the same module, without explicit `#[repr(...)]` or niche layout.
2. `T` has between **2 and 4** non-erased represented fields, none of which are `I128` or `U128`.
3. `T` is a **leaf product** (none of `T`'s own fields is a single-constructor uniform product, guaranteeing non-recursiveness and declaration-order independence).
4. If `R` is exported, `T`'s constructor is also exported.
5. The field is not marked `#[nounpack]`, and the flattened record has at most **12** total physical slots.

When `R` is constructed from a nested constructor expression, the compiler writes all fields directly into one contiguous `Ray` block without allocating intermediate `Vec3` blocks, and pattern matching reads the inline slots directly:

- Attach **`#[unpack]`** to a field to unpack a monomorphic single-constructor product explicitly (even across module boundaries or above the automatic thresholds).
- Attach **`#[nounpack]`** to keep a separate boxed pointer when the inner value is shared heavily across many outer records.

<!-- cinch:run exit=0 -->
```cinch
data Vec3 = {
  x: F64,
  y: F64,
  z: F64,
}

-- Both Vec3 fields auto-unpack inline into one 6-word Ray block.
data Ray = {
  origin: Vec3,
  dir: Vec3,
}

-- Explicit opt-out keeps `shared` as a single pointer slot.
data SharedRay = {
  #[nounpack] shared: Vec3,
  scale: F64,
}

ray-x: Ray -> F64
ray-x r = case r of
  Ray { origin = Vec3 { x = ox, .. }, dir = Vec3 { x = dx, .. } } -> add-f64 ox dx

main: Int
main =
  let
    r = Ray { origin = Vec3 { x = 12.0, y = 2.0, z = 3.0 }, dir = Vec3 { x = 30.0, y = 5.0, z = 6.0 } }
    sr = SharedRay { shared = Vec3 { x = 1.0, y = 2.0, z = 3.0 }, scale = 2.0 }
  in if feq-f64 (ray-x r) 42.0 && feq-f64 sr.scale 2.0 then 0 else 1
```

# Eliminating temporary allocations across calls

Returning `Result`, `Option`, or a small record from a helper would normally allocate a temporary heap block just for the caller to unpack immediately. Even when a type's canonical representation is a boxed `Obj` block, five cooperating passes eliminate short-lived allocations across function boundaries:

1. **Constructed Product Results (CPR):** When every return path of a function constructs the same 1 to 3 field product (or tail-calls a function that does), its internal body returns the fields directly in registers as `{ i64, ... }`, avoiding heap allocation when callers immediately destructure the result.
2. **Constructed Sum Results (CSR):** When every return path constructs one of two distinct uniform constructors (tags `0..=255`, each with `0..=2` non-wide fields, including `Option` and `Result`), its body returns `{ i8, i64 }` or `{ i8, i64, i64 }` in registers. Chained functions matching and forwarding arms of the same sum stay unboxed even across `#[noinline]` boundaries.
3. **Multi-parameter product worker-wrapper (`#ww` / `#cprww`):** When a function pattern-matches small product parameters (`<= 4` fields each, up to `8` total flattened parameters), the compiler generates an unboxed worker taking the fields directly in registers and rewrites direct constructor-argument call sites to call it.
4. **Stack-frame allocation (`RC_FRAME`):** Non-escaping heap blocks whose lifetime is bounded by the current call frame move to stack `alloca` slots (`seed/src/stack.rs`) with `rc = RC_FRAME`, eliminating heap allocator traffic while staying compatible with runtime release paths.
5. **Perceus in-place reuse and static uniqueness:** When a `case` arm consumes a dying block and allocates a same-size constructor, Perceus overwrites the dying cell in place. When static uniqueness proves `rc == 1`, the compiler elides the runtime uniqueness branch altogether.

Eligible self-recursion beneath a boxed constructor lowers with destination-passing tail recursion modulo cons (TRMC), filling a pending constructor field in a loop instead of retaining a stack frame per element. TRMC preserves Perceus in-place reuse on unique cells while leaving shared inputs untouched, though intervening calls or callback stack frames still count toward `#[recursion("tail")]` and `#[stack("constant")]` checks.

<!-- cinch:run exit=0 -->
```cinch
data Vec3 = {
  x: F64,
  y: F64,
  z: F64,
}

#[noinline]
safe-div: I64 -> I64 -> Result String I64
safe-div a b =
  if b == 0 then Err "div0"
  else Ok (wrapping-add-i64 a b)

#[noinline]
checked-step: I64 -> I64 -> Result String I64
checked-step x d = case safe-div x d of
  Err e -> Err e
  Ok y -> safe-div y 3

#[noinline]
add-vec3: Vec3 -> Vec3 -> Vec3
add-vec3 a b = case a of
  Vec3 { x = x1, y = y1, z = z1 } -> case b of
    Vec3 { x = x2, y = y2, z = z2 } ->
      Vec3 { x = add-f64 x1 x2, y = add-f64 y1 y2, z = add-f64 z1 z2 }

main: Int
main =
  let
    r = case checked-step 10 2 of
      Err _ -> 0
      Ok v -> v
    s = case add-vec3 (Vec3 { x = 1.0, y = 2.0, z = 3.0 }) (Vec3 { x = 4.0, y = 5.0, z = 6.0 }) of
      Vec3 { x, y, z } -> add-f64 (add-f64 x y) z
  in if r == 15 && feq-f64 s 21.0 then 0 else 1
```

# Heap block layout and self-describing headers (ABI 10)

When the reference-counting runtime copies or frees a generic pointer, it needs the block's reference count, type kind, and pointer-field mask without consulting a slow global table. Every heap-allocated, stack-frame, and static block therefore places a 64-bit header word at byte offset **`-8`** from its payload pointer, with payloads rounded up to whole 64-bit words (minimum 8 bytes) so every payload address stays 8-byte aligned.

```text
  offset -16 (optional)   offset -8 (header, 64 bits)            offset 0.. (8-byte aligned payload)
  +---------------------+--------------------------------------+------------------------------------+
  | descriptor ptr /    | layout (24b) | kind (5b) | rc (35b)  | word 0 | word 1 | ...              |
  | extended byte size  | bits 40..64  | bits 35..40 | bits 0..35 |                                  |
  +---------------------+--------------------------------------+------------------------------------+
```

| Bit range | Width | Field | Encoding |
| --- | --- | --- | --- |
| `0..35` | 35 bits | `rc` | Signed count: `0` = immortal/static (`RC_IMMORTAL`), `1` = freshly allocated (`RC_FRESH`), `> 1` = single-threaded count, `-n` = atomic multi-threaded count of `n`, `2^34 - 1` = live stack-frame block (`RC_FRAME`), `2^34 - 2` = released stack-frame block (`RC_FRAME_RELEASED`) |
| `35..40` | 5 bits | `kind` | Runtime block kind (`1` = constructor, `2` = closure, `3` = dictionary, `4` = memo, `6`/`7` = boxed `Nat`/`Int`, `8`/`9`/`19`/`20` = `Bytes` variants, `14` = `Array`, `17` = `TVar`, `18` = `MVar`, `21` = `Atomic`, `22` = `RwLock`, `31` = debug freed poison) |
| `40..64` | 24 bits | `layout` | Self-describing shape for shaped blocks (`KIND_CTOR`, `KIND_CLOSURE`, `KIND_DICT`), or payload word count for fixed/unshaped kinds (`0xFF_FFFF` = `LAYOUT_BIG`, placing byte size at offset `-16`) |

## Self-describing shaped blocks

Constructors, closures, and dictionaries require no global layout table or runtime layout ID:

- **Inline shape:** Bits `40..48` (`8` bits) store the constructor tag (`0..=254`, or `0` for closures and dictionaries). Bits `48..64` (`16` bits) store a 1-bit-per-field counted mask over payload fields. Each counted field scans as `SCAN_TOBJ`, skipping odd immediates and `0`, untagging `~6`, and updating the target block's count.
- **Escaped shape:** When a constructor tag is `>= 255`, a counted field sits at index `>= 16`, or an object exceeds the small-object heap limit (`31` payload words / 256 bytes including header), bits `40..48` hold `255` (`SHAPE_ESCAPED`) and offset **`-16`** stores a pointer to a static descriptor `{ tag, payload_words, counted_mask_words... }`.
- **Small-object heap:** Thread-local size-classed slabs serve blocks up to 256 bytes (header plus up to 31 payload words); larger blocks fall back to the counting system allocator.

Runtime headers and descriptors are internal ABI details; user and foreign code must never read or persist them directly.

# Inspecting layouts and verifying zero allocation

Three tools let you verify the exact layout and allocation behavior the compiler chose for any module:

1. **Interface layout table (`.cpk`):** Run `cinch check main.cinch` and inspect the recorded layouts in JSON with `cinch iface dump --json build/main.cpk` to see `repr`, byte `size`, `align`, `fields`, and `discriminant` for every type.
2. **Emitted LLVM IR:** Run `cinch emit-ir main.cinch -o main.ll` to inspect function signatures (`i64`, `{ i64, i64 }`, `{ i8, i64 }`, `sret`, `#csr`, `#ww`, `#cpr`) and confirm the absence of `@cinch_alloc_ctor` inside hot loops.
3. **Runtime allocation and RC diagnostics:** Run the compiled binary with environment flags (see [Allocators and heap tuning](25-allocators.md)):

```sh
CINCH_ALLOC_STATS=1 CINCH_LEAK_CHECK=1 ./main
CINCH_RC_DEBUG=1 ./main
```

- `CINCH_ALLOC_STATS=1` prints total allocated blocks and bytes on exit.
- `CINCH_LEAK_CHECK=1` asserts zero live heap blocks at process exit.
- `CINCH_RC_DEBUG=1` quarantines freed blocks and poisons their payloads with `0xdeadbeefdeadbeef` and `KIND_FREED` to trap any reference-counting bug immediately.
