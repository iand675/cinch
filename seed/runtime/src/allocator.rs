//! Zig-style explicit allocator capabilities (`Effect.Allocator`, `Allocator r`)
//! and polymorphic cross-allocator graph evacuation (`evacuate`).
//!
//! Each `Allocator r` capability carries an opaque handle word pointing to a
//! [`ScopedAllocator`] frame created by one of the region-scoped combinators:
//!
//! * `with-global-allocator`: delegates to the program's global allocator while
//!   recording per-capability allocation telemetry (`used`, `peak`, `count`).
//! * `with-bump-allocator`: chunked bump arena with $O(1)$ `alloc-reset` and
//!   wholesale teardown (zero per-block RC traffic on shaped blocks).
//! * `with-fixed-buffer-allocator`: Zig-style `FixedBufferAllocator` backed by
//!   one contiguous non-growing buffer; $O(1)$ `alloc-reset`, $O(1)$ `Err Exhausted`
//!   on overflow.
//! * `with-pool-allocator`: counted [`crate::pool::FixedPool`] backed by one
//!   contiguous buffer that recycles freed blocks individually on `cinch_drop`;
//!   $O(1)$ `Err Exhausted` on overflow.
//! * `with-budget-allocator`: wraps allocations with a hard byte cap, escaping
//!   in $O(1)$ with `Err Exhausted` when exceeded.
//! * `with-custom-allocator`: user-supplied Zig-style allocator backed by Cinch
//!   `alloc :: U64 -> U64 -> U64` and `free :: U64 -> U64 -> U64 -> Unit`
//!   closures.
//!
//! When no thread has entered a scoped allocator (`SCOPED_ACTIVE == 0`), the
//! allocation hot path pays a single relaxed atomic load.

use std::alloc::Layout;
use std::cell::Cell;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::sync::atomic::{
    AtomicU64, AtomicUsize,
    Ordering::{Relaxed, Release},
};

use crate::block::{
    self, kind, layout, rc, shape_escaped, KIND_ARRAY, KIND_BYTES, KIND_BYTES_STATIC,
    KIND_CLOSURE, KIND_CTOR, KIND_DICT, KIND_INT, KIND_NAT, RC_FRESH, RC_IMMORTAL,
};
use crate::bytes::Bytes;
use crate::effects;
use crate::escape::{self, EscapeFrame, STATUS_OK};
use crate::pool::{self, FixedPool};

/// Multi-argument closure apply stub ABI (`word 0` of a closure block).
type ApplyStub = unsafe extern "C" fn(i64, i64, *mut i64) -> i64;

#[inline]
unsafe fn apply_args(clo: i64, argv: &mut [i64]) -> i64 {
    // ApplyStub consumes one reference to `clo` (`%self`); retain one first
    // so the runtime borrows `clo` cleanly across repeated or skipped calls.
    unsafe { crate::rc::cinch_dup(clo) };
    let code = unsafe { *(clo as usize as *const i64) };
    let stub: ApplyStub = unsafe { std::mem::transmute(code as usize) };
    unsafe { stub(clo, argv.len() as i64, argv.as_mut_ptr()) }
}

/// One chunk in a [`AllocatorKind::Bump`] allocator.
struct BumpChunk {
    next: *mut BumpChunk,
    base: *mut u8,
    cap: usize,
    used: usize,
}

const MIN_BUMP_CHUNK: usize = 64 << 10;
const MAX_BUMP_CHUNK: usize = 64 << 20;

/// Backing policy of one [`ScopedAllocator`].
enum AllocatorKind {
    /// Delegates to the process global allocator (`crate::heap`).
    Global,
    /// Growable bump arena (serves shaped blocks as `RC_IMMORTAL`, frees wholesale).
    Bump {
        head: *mut BumpChunk,
        current: *mut BumpChunk,
        next_chunk: usize,
        served: Vec<(*mut u8, usize)>,
        escape_owned: Vec<usize>,
    },
    /// Zig-style non-growing fixed buffer (`mmap_anon`), $O(1)$ reset, $O(1)$ OOM escape.
    FixedBuffer {
        base: *mut u8,
        cap: usize,
        cursor: usize,
        served: Vec<(*mut u8, usize)>,
        escape_owned: Vec<usize>,
    },
    /// Counted fixed-capacity pool recycling individual blocks on `cinch_drop`.
    Pool {
        pool: *mut FixedPool,
        slot: Option<usize>,
        escape_owned: Vec<usize>,
    },
    /// Byte-budgeted wrapper over the global allocator with $O(1)$ OOM escape.
    Budget {
        escape_owned: Vec<usize>,
    },
    /// User-supplied Zig-style Cinch closures `(U64 -> U64 -> U64)` and `(U64 -> U64 -> U64 -> Unit)`.
    Custom {
        alloc_clo: i64,
        free_clo: i64,
        /// Live blocks `(base_ptr, raw_ptr, total_size, align)` allocated via `alloc_clo`
        /// so `free_block` routes them back to `free_clo` and `CINCH_RC_DEBUG` knows their size.
        live: Vec<(usize, usize, usize, usize)>,
    },
}

/// One active `Allocator r` capability instance.
pub struct ScopedAllocator {
    prev: *mut ScopedAllocator,
    kind: AllocatorKind,
    used_bytes: AtomicU64,
    peak_bytes: AtomicU64,
    alloc_count: AtomicU64,
    budget_bytes: u64,
    escape: *mut EscapeFrame,
}

/// Number of threads/scopes currently inside a [`ScopedAllocator`].
static SCOPED_ACTIVE: AtomicUsize = AtomicUsize::new(0);
/// Number of active `Custom` scoped allocators (fast-path gate for `free_block`).
static CUSTOM_SCOPED_ACTIVE: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Active scoped allocator for the current fiber/thread, or null.
    /// Swapped on fiber switch by [`crate::sched`].
    static CURRENT_ALLOC: Cell<*mut ScopedAllocator> = const { Cell::new(null_mut()) };
    /// Re-entrancy guard while invoking a user's `Custom` allocator closure.
    static IN_CUSTOM_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// Fast-path read of the current thread's active scoped allocator.
#[inline(always)]
pub(crate) fn current() -> *mut ScopedAllocator {
    if SCOPED_ACTIVE.load(Relaxed) == 0 {
        return null_mut();
    }
    CURRENT_ALLOC.with(Cell::get)
}

/// Swap the thread-local active scoped allocator (used by [`crate::sched`] on fiber switch).
#[inline]
pub(crate) fn replace_current(alloc: *mut ScopedAllocator) -> *mut ScopedAllocator {
    CURRENT_ALLOC.with(|c| c.replace(alloc))
}

#[inline]
fn enter_scoped(alloc: *mut ScopedAllocator) -> *mut ScopedAllocator {
    let prev = replace_current(alloc);
    match (prev.is_null(), alloc.is_null()) {
        (true, false) => {
            SCOPED_ACTIVE.fetch_add(1, Release);
            crate::heap::inc_slow_alloc_hooks();
            crate::heap::mark_slow_free_hooks();
        }
        (false, true) => {
            SCOPED_ACTIVE.fetch_sub(1, Release);
            crate::heap::dec_slow_alloc_hooks();
        }
        _ => {}
    }
    prev
}

impl ScopedAllocator {
    #[inline]
    fn record_alloc(&self, bytes: u64) {
        let now = self.used_bytes.fetch_add(bytes, Relaxed).saturating_add(bytes);
        let mut pk = self.peak_bytes.load(Relaxed);
        while now > pk {
            match self.peak_bytes.compare_exchange_weak(pk, now, Relaxed, Relaxed) {
                Ok(_) => break,
                Err(cur) => pk = cur,
            }
        }
        self.alloc_count.fetch_add(1, Relaxed);
    }

    #[inline]
    fn record_free(&self, bytes: u64) {
        let cur = self.used_bytes.load(Relaxed);
        self.used_bytes.store(cur.saturating_sub(bytes), Relaxed);
    }

    #[inline]
    fn check_budget(&self, add: u64) -> bool {
        if self.budget_bytes == 0 {
            return true;
        }
        let cur = self.used_bytes.load(Relaxed);
        cur.saturating_add(add) <= self.budget_bytes
    }

    fn bump_grow(
        head: &mut *mut BumpChunk,
        current: &mut *mut BumpChunk,
        next_chunk: &mut usize,
        need: usize,
    ) -> bool {
        let wanted = (*next_chunk).max(need).max(MIN_BUMP_CHUNK).next_multiple_of(4096);
        let (addr, err) = crate::sys::mmap_anon(wanted);
        if err != 0 || addr == 0 {
            return false;
        }
        let chunk = Box::into_raw(Box::new(BumpChunk {
            next: *head,
            base: addr as usize as *mut u8,
            cap: wanted,
            used: 0,
        }));
        *head = chunk;
        *current = chunk;
        *next_chunk = wanted.saturating_mul(2).min(MAX_BUMP_CHUNK);
        true
    }

    /// Serve a shaped Cinch value block (`KIND_CTOR`, `KIND_CLOSURE`, `KIND_DICT`)
    /// from `Bump` or `FixedBuffer` (as `RC_IMMORTAL`), returning its payload pointer.
    unsafe fn serve_immortal(&mut self, total: usize, prefix: usize, payload: usize) -> Option<*mut u8> {
        let total = total.max(8).next_multiple_of(8);
        let within_budget = self.check_budget(total as u64);
        let escape_ptr = self.escape;
        let cur_used = self.used_bytes.load(Relaxed);
        match &mut self.kind {
            AllocatorKind::Bump { head, current, next_chunk, served, .. } => {
                if !within_budget {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(total as u64),
                    ));
                }
                if current.is_null() || unsafe { (**current).used + total > (**current).cap } {
                    if !Self::bump_grow(head, current, next_chunk, total) {
                        if !escape_ptr.is_null() {
                            unsafe { escape::jump_budget_exhausted(escape_ptr) };
                        }
                        crate::abi::exhausted(crate::abi::Resource::Heap(total as u64));
                    }
                }
                let ch = unsafe { &mut **current };
                let base = unsafe { ch.base.add(ch.used) };
                ch.used += total;
                let p = unsafe { base.add(prefix) };
                served.push((p, payload));
                self.record_alloc(total as u64);
                Some(p)
            }
            AllocatorKind::FixedBuffer { base, cap, cursor, served, .. } => {
                let end = cursor.checked_add(total);
                let fits = end.is_some_and(|e| e <= *cap) && within_budget;
                if !fits {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(total as u64),
                    ));
                }
                let ptr = unsafe { base.add(*cursor) };
                *cursor += total;
                let p = unsafe { ptr.add(prefix) };
                served.push((p, payload));
                self.record_alloc(total as u64);
                Some(p)
            }
            _ => None,
        }
    }

    /// Allocate backing bytes for a mortal header block (`alloc_block` hook)
    /// when a `Pool`, `Budget`, or `Custom` scoped allocator is active.
    unsafe fn alloc_mortal(&mut self, layout: Layout, zeroed: bool) -> Option<*mut u8> {
        let size = layout.size();
        let align = layout.align().max(8);
        let within_budget = self.check_budget(size as u64);
        let escape_ptr = self.escape;
        let cur_used = self.used_bytes.load(Relaxed);
        match &mut self.kind {
            AllocatorKind::Pool { pool, .. } => {
                if !within_budget {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(size as u64),
                    ));
                }
                let p = unsafe { (**pool).alloc(size, align, zeroed) };
                if p.is_null() {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(size as u64),
                    ));
                }
                self.record_alloc(size as u64);
                Some(p)
            }
            AllocatorKind::Budget { .. } => {
                if !within_budget {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(size as u64),
                    ));
                }
                self.record_alloc(size as u64);
                // Delegate actual placement to `heap` (returns None so `heap` places it).
                None
            }
            AllocatorKind::FixedBuffer { .. } | AllocatorKind::Bump { .. } => {
                // Non-shaped mortal blocks (e.g. `Bytes`, `Nat`, `Array`) inside a
                // budgeted/fixed-buffer scope still count against the budget/cap!
                let fits = match &self.kind {
                    AllocatorKind::FixedBuffer { cap, cursor, .. } => {
                        cursor.saturating_add(size) <= *cap && within_budget
                    }
                    _ => within_budget,
                };
                if !fits {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(size as u64),
                    ));
                }
                self.record_alloc(size as u64);
                None
            }
            AllocatorKind::Custom { alloc_clo, live, .. } => {
                if IN_CUSTOM_HOOK.with(Cell::get) {
                    return None;
                }
                let clo = *alloc_clo;
                let total = size.checked_add(8)?;
                IN_CUSTOM_HOOK.with(|f| f.set(true));
                let mut argv = [total as i64, align as i64];
                let raw = unsafe { apply_args(clo, &mut argv) } as usize;
                IN_CUSTOM_HOOK.with(|f| f.set(false));
                if raw == 0 {
                    if !escape_ptr.is_null() {
                        unsafe { escape::jump_budget_exhausted(escape_ptr) };
                    }
                    crate::abi::exhausted(crate::abi::Resource::Heap(
                        cur_used.saturating_add(size as u64),
                    ));
                }
                let raw_ptr = raw as *mut u8;
                unsafe { raw_ptr.cast::<u64>().write(size as u64) };
                let base = unsafe { raw_ptr.add(8) };
                if zeroed {
                    unsafe { base.write_bytes(0, size) };
                }
                live.push((base as usize, raw, total, align));
                self.record_alloc(size as u64);
                Some(base)
            }
            AllocatorKind::Global => {
                self.record_alloc(size as u64);
                None
            }
        }
    }

    /// Explicit Zig-style raw allocation (`size`, `align`) returning address or `0` on OOM.
    unsafe fn alloc_raw(&mut self, size: usize, align: usize) -> usize {
        let align = align.max(8);
        let size = size.max(1);
        let within_size = self.check_budget(size as u64);
        let padded = size.next_multiple_of(align);
        let within_padded = self.check_budget(padded as u64);
        match &mut self.kind {
            AllocatorKind::Global | AllocatorKind::Budget { .. } => {
                if !within_size {
                    return 0;
                }
                let Ok(layout) = Layout::from_size_align(size, align) else {
                    return 0;
                };
                let p = unsafe { crate::heap::alloc_raw_system(layout) };
                if !p.is_null() {
                    self.record_alloc(size as u64);
                }
                p as usize
            }
            AllocatorKind::Bump { head, current, next_chunk, .. } => {
                if !within_padded {
                    return 0;
                }
                if current.is_null()
                    || unsafe {
                        let base = (**current).base as usize;
                        let aligned = (base + (**current).used).next_multiple_of(align);
                        aligned - base + size > (**current).cap
                    }
                {
                    let need = size.saturating_add(align);
                    if !Self::bump_grow(head, current, next_chunk, need) {
                        return 0;
                    }
                }
                let ch = unsafe { &mut **current };
                let base = ch.base as usize;
                let aligned = (base + ch.used).next_multiple_of(align);
                ch.used = aligned - base + size;
                let p = aligned as *mut u8;
                unsafe { p.write_bytes(0, size) };
                self.record_alloc(size as u64);
                aligned
            }
            AllocatorKind::FixedBuffer { base, cap, cursor, .. } => {
                let base_addr = *base as usize;
                let cur_addr = base_addr + *cursor;
                let Some(aligned) = cur_addr.checked_next_multiple_of(align) else {
                    return 0;
                };
                let Some(end_addr) = aligned.checked_add(size) else {
                    return 0;
                };
                if end_addr - base_addr > *cap || !within_size {
                    return 0;
                }
                *cursor = end_addr - base_addr;
                let p = aligned as *mut u8;
                unsafe { p.write_bytes(0, size) };
                self.record_alloc(size as u64);
                aligned
            }
            AllocatorKind::Pool { pool, .. } => {
                if !within_size {
                    return 0;
                }
                let p = unsafe { (**pool).alloc(size, align, true) };
                if !p.is_null() {
                    self.record_alloc(size as u64);
                }
                p as usize
            }
            AllocatorKind::Custom { alloc_clo, .. } => {
                let clo = *alloc_clo;
                IN_CUSTOM_HOOK.with(|f| f.set(true));
                let mut argv = [size as i64, align as i64];
                let addr = unsafe { apply_args(clo, &mut argv) } as usize;
                IN_CUSTOM_HOOK.with(|f| f.set(false));
                if addr != 0 {
                    self.record_alloc(size as u64);
                }
                addr
            }
        }
    }

    /// Explicit Zig-style raw free (`addr`, `size`, `align`).
    unsafe fn free_raw(&mut self, addr: usize, size: usize, align: usize) {
        if addr == 0 {
            return;
        }
        let align = align.max(8);
        let size = size.max(1);
        match &mut self.kind {
            AllocatorKind::Global | AllocatorKind::Budget { .. } => {
                if let Ok(layout) = Layout::from_size_align(size, align) {
                    unsafe { crate::heap::free_raw_system(addr as *mut u8, layout) };
                    self.record_free(size as u64);
                }
            }
            AllocatorKind::Bump { .. } | AllocatorKind::FixedBuffer { .. } => {
                // Bump/fixed-buffer allocators reclaim wholesale on reset or scope exit.
            }
            AllocatorKind::Pool { pool, .. } => {
                let p = addr as *mut u8;
                if unsafe { (**pool).owns(p) } {
                    let freed = unsafe { (**pool).free(p) };
                    self.record_free(freed as u64);
                }
            }
            AllocatorKind::Custom { free_clo, .. } => {
                let clo = *free_clo;
                IN_CUSTOM_HOOK.with(|f| f.set(true));
                let mut argv = [addr as i64, size as i64, align as i64];
                unsafe { apply_args(clo, &mut argv) };
                IN_CUSTOM_HOOK.with(|f| f.set(false));
                self.record_free(size as u64);
            }
        }
    }

    /// Reset a scratch/bump/fixed-buffer/pool allocator in $O(1)$.
    unsafe fn reset(&mut self) {
        let debug = crate::heap::rc_debug();
        match &mut self.kind {
            AllocatorKind::Bump { head, current, served, .. } => {
                let list = std::mem::take(served);
                for (p, _) in list {
                    let h = unsafe { block::read_header(p) };
                    unsafe { crate::rc::release_children(p, h, debug) };
                }
                // Free all chunks except the newest one, then rewind cursor to 0.
                if !head.is_null() {
                    let keep = *head;
                    let mut ch = unsafe { (*keep).next };
                    unsafe { (*keep).next = null_mut() };
                    unsafe { (*keep).used = 0 };
                    *current = keep;
                    while !ch.is_null() {
                        let next = unsafe { (*ch).next };
                        let (base, cap) = unsafe { ((*ch).base as usize as i64, (*ch).cap) };
                        let _ = crate::sys::munmap(base, cap);
                        drop(unsafe { Box::from_raw(ch) });
                        ch = next;
                    }
                }
                self.used_bytes.store(0, Relaxed);
            }
            AllocatorKind::FixedBuffer { cursor, served, .. } => {
                let list = std::mem::take(served);
                for (p, _) in list {
                    let h = unsafe { block::read_header(p) };
                    unsafe { crate::rc::release_children(p, h, debug) };
                }
                *cursor = 0;
                self.used_bytes.store(0, Relaxed);
            }
            AllocatorKind::Pool { pool, .. } => {
                unsafe { (**pool).reset() };
                self.used_bytes.store(0, Relaxed);
            }
            AllocatorKind::Global | AllocatorKind::Budget { .. } | AllocatorKind::Custom { .. } => {}
        }
    }

    /// Tear down the allocator when its scope exits (normally or via $O(1)$ escape).
    /// Note: callers that exited via escape must run [`release_escape_owned_cur`]
    /// before restoring `CURRENT_ALLOC` and calling `teardown(true)`.
    unsafe fn teardown(mut self, _aborted: bool) {
        let debug = crate::heap::rc_debug();
        match &mut self.kind {
            AllocatorKind::Bump { head, served, .. } => {
                let list = std::mem::take(served);
                for (p, _) in list {
                    let h = unsafe { block::read_header(p) };
                    unsafe { crate::rc::release_children(p, h, debug) };
                }
                let mut ch = *head;
                while !ch.is_null() {
                    let next = unsafe { (*ch).next };
                    let (base, cap) = unsafe { ((*ch).base as usize as i64, (*ch).cap) };
                    let _ = crate::sys::munmap(base, cap);
                    drop(unsafe { Box::from_raw(ch) });
                    ch = next;
                }
            }
            AllocatorKind::FixedBuffer { base, cap, served, .. } => {
                let list = std::mem::take(served);
                for (p, _) in list {
                    let h = unsafe { block::read_header(p) };
                    unsafe { crate::rc::release_children(p, h, debug) };
                }
                let _ = crate::sys::munmap(*base as usize as i64, *cap);
            }
            AllocatorKind::Pool { pool, slot, .. } => {
                if let Some(s) = *slot {
                    pool::unregister_scoped(s);
                }
                unsafe { FixedPool::destroy(*pool) };
            }
            AllocatorKind::Budget { .. } => {}
            AllocatorKind::Custom { free_clo, live, .. } => {
                let clo = *free_clo;
                let leftover = std::mem::take(live);
                for (_, raw, total, align) in leftover {
                    IN_CUSTOM_HOOK.with(|f| f.set(true));
                    let mut argv = [raw as i64, total as i64, align as i64];
                    unsafe { apply_args(clo, &mut argv) };
                    IN_CUSTOM_HOOK.with(|f| f.set(false));
                }
                CUSTOM_SCOPED_ACTIVE.fetch_sub(1, Release);
                crate::heap::dec_slow_alloc_hooks();
            }
            AllocatorKind::Global => {}
        }
    }
}

/// Release mortal blocks tracked in `alloc`'s `escape_owned` vector in three
/// allocation-free passes so parent-before-child allocations (such as TRMC)
/// never dereference an already-freed child block during teardown.
unsafe fn release_escape_owned_cur(alloc: *mut ScopedAllocator) {
    let mut raw = {
        let a = unsafe { &mut *alloc };
        match &mut a.kind {
            AllocatorKind::Bump { escape_owned, .. }
            | AllocatorKind::FixedBuffer { escape_owned, .. }
            | AllocatorKind::Pool { escape_owned, .. }
            | AllocatorKind::Budget { escape_owned } => std::mem::take(escape_owned),
            _ => Vec::new(),
        }
    };
    if raw.is_empty() {
        return;
    }
    let debug = crate::heap::rc_debug();
    // Pass 1: mark every still-live block as `RC_IMMORTAL` so Pass 2 releases
    // only edges pointing outside `raw` and duplicates in `raw` are skipped.
    raw.retain(|&addr| {
        let p = addr as *mut u8;
        let h = unsafe { block::read_header(p) };
        let k = block::header_kind(h);
        if k != block::KIND_FREED && block::rc(h) != RC_IMMORTAL {
            let mark = block::header(RC_IMMORTAL, k, block::header_layout(h));
            unsafe { block::write_header(p, mark) };
            true
        } else {
            false
        }
    });
    // Pass 2: release external children while all `raw` headers remain intact.
    for &addr in &raw {
        let p = addr as *mut u8;
        let h = unsafe { block::read_header(p) };
        unsafe { crate::rc::release_children(p, h, debug) };
    }
    // Pass 3: shallow-dispose each detached block with count 1.
    for addr in raw {
        let p = addr as *mut u8;
        let h = unsafe { block::read_header(p) };
        let forced = block::header(1, block::header_kind(h), block::header_layout(h));
        unsafe { block::write_header(p, forced) };
        unsafe { crate::rc::dispose_detached(p, forced) };
    }
}

// ===========================================================================
// Hooks called by `block.rs` and `heap.rs`
// ===========================================================================

/// Try to serve a shaped block (`KIND_CTOR`, `KIND_CLOSURE`, `KIND_DICT`) from
/// the current thread's scoped `Bump` or `FixedBuffer` allocator.
#[inline(always)]
pub(crate) unsafe fn serve_shaped(total: usize, prefix: usize, payload: usize) -> Option<*mut u8> {
    let cur = current();
    if cur.is_null() {
        return None;
    }
    unsafe { (*cur).serve_immortal(total, prefix, payload) }
}

/// Try to serve a mortal header block from the current thread's scoped `Pool`,
/// `Budget`, or `Custom` allocator.
#[inline(always)]
pub(crate) unsafe fn alloc_mortal(layout: Layout, zeroed: bool) -> Option<*mut u8> {
    let cur = current();
    if cur.is_null() {
        return None;
    }
    unsafe { (*cur).alloc_mortal(layout, zeroed) }
}

/// Record a mortal header block allocated inside an escape-capable scoped
/// allocator so an $O(1)$ budget-exhaustion jump releases it without leaking.
#[inline(always)]
pub(crate) unsafe fn note_mortal_alloc(p: *mut u8) {
    let cur = current();
    if cur.is_null() {
        return;
    }
    let a = unsafe { &mut *cur };
    if a.escape.is_null() {
        return;
    }
    match &mut a.kind {
        AllocatorKind::Bump { escape_owned, .. }
        | AllocatorKind::FixedBuffer { escape_owned, .. }
        | AllocatorKind::Pool { escape_owned, .. }
        | AllocatorKind::Budget { escape_owned } => {
            escape_owned.push(p as usize);
        }
        _ => {}
    }
}

/// Remove a freed mortal header block from any active escape-capable scoped
/// allocator on this thread.
#[inline(always)]
pub(crate) fn note_mortal_free(p: *mut u8) {
    if SCOPED_ACTIVE.load(Relaxed) == 0 {
        return;
    }
    let mut cur = CURRENT_ALLOC.with(Cell::get);
    let addr = p as usize;
    while !cur.is_null() {
        let a = unsafe { &mut *cur };
        if !a.escape.is_null() {
            let owned = match &mut a.kind {
                AllocatorKind::Bump { escape_owned, .. }
                | AllocatorKind::FixedBuffer { escape_owned, .. }
                | AllocatorKind::Pool { escape_owned, .. }
                | AllocatorKind::Budget { escape_owned } => Some(escape_owned),
                _ => None,
            };
            if let Some(vec) = owned {
                if let Some(idx) = vec.iter().rposition(|&x| x == addr) {
                    vec.swap_remove(idx);
                    return;
                }
            }
        }
        cur = a.prev;
    }
}

/// Check if `base` belongs to an active `Custom` scoped allocator on this thread
/// and free it via the user's `free_clo`, returning its freed size.
#[inline(always)]
pub(crate) unsafe fn try_free_custom(base: *mut u8) -> Option<usize> {
    if CUSTOM_SCOPED_ACTIVE.load(Relaxed) == 0 {
        return None;
    }
    let mut cur = CURRENT_ALLOC.with(Cell::get);
    let addr = base as usize;
    while !cur.is_null() {
        let a = unsafe { &mut *cur };
        if let AllocatorKind::Custom { free_clo, live, .. } = &mut a.kind {
            if let Some(pos) = live.iter().rposition(|&(b, _, _, _)| b == addr) {
                let (_, raw, total, align) = live.swap_remove(pos);
                let size = total.saturating_sub(8);
                let clo = *free_clo;
                IN_CUSTOM_HOOK.with(|f| f.set(true));
                let mut argv = [raw as i64, total as i64, align as i64];
                unsafe { apply_args(clo, &mut argv) };
                IN_CUSTOM_HOOK.with(|f| f.set(false));
                a.record_free(size as u64);
                return Some(size);
            }
        }
        cur = a.prev;
    }
    None
}

/// Whether `base` is owned by an active `Custom` scoped allocator (skips `FALLBACK_SIZES`).
#[inline(always)]
pub(crate) fn owns_custom(base: *const u8) -> bool {
    if CUSTOM_SCOPED_ACTIVE.load(Relaxed) == 0 {
        return false;
    }
    let mut cur = CURRENT_ALLOC.with(Cell::get);
    let addr = base as usize;
    while !cur.is_null() {
        let a = unsafe { &*cur };
        if let AllocatorKind::Custom { live, .. } = &a.kind {
            if live.iter().any(|&(b, _, _, _)| b == addr) {
                return true;
            }
        }
        cur = a.prev;
    }
    false
}

/// Block size of `base` if owned by a `Custom` scoped allocator.
#[inline]
pub(crate) unsafe fn custom_block_size(base: *const u8) -> Option<usize> {
    if owns_custom(base) {
        Some(unsafe { base.sub(8).cast::<u64>().read() as usize })
    } else {
        None
    }
}

/// If `payload_ptr` was served from an active scoped `Bump` or `FixedBuffer`
/// allocator on this thread, return its payload byte count (used by `evacuate`).
pub(crate) fn owns_bump_ptr(p: *const u8) -> Option<usize> {
    if SCOPED_ACTIVE.load(Relaxed) == 0 {
        return None;
    }
    let mut cur = CURRENT_ALLOC.with(Cell::get);
    while !cur.is_null() {
        let a = unsafe { &*cur };
        let served = match &a.kind {
            AllocatorKind::Bump { served, .. } | AllocatorKind::FixedBuffer { served, .. } => Some(served),
            _ => None,
        };
        if let Some(list) = served {
            for &(sp, pb) in list.iter().rev() {
                if sp as *const u8 == p {
                    return Some(pb);
                }
            }
        }
        cur = a.prev;
    }
    None
}

// ===========================================================================
// Deep-copy graph evacuation (`evacuate`)
// ===========================================================================

/// Deep-copy `word` (with representation class `class_code`: 0 = Raw, 1 = Obj, 2 = TObj)
/// into destination allocator `dst` (`null` = ambient global heap).
///
/// When `dying` is `Some((src_alloc, src_mortal))`, blocks NOT owned by `src_alloc`
/// are not copied: for mortal sources (`Pool`/`Custom`) they are retained (because
/// the original root will be dropped), and for bump sources (`Bump`/`FixedBuffer`)
/// ownership transfers directly from the dying scratch block into the new parent.
unsafe fn evacuate_word(
    word: i64,
    class_code: i64,
    dst: *mut ScopedAllocator,
    dying: Option<(&ScopedAllocator, bool)>,
    memo: &mut HashMap<usize, i64>,
) -> i64 {
    if class_code == 0 || word == 0 || (word & 1) == 1 {
        return word;
    }
    let addr = word as usize;
    if let Some(&copied) = memo.get(&addr) {
        unsafe { crate::rc::cinch_dup(copied) };
        return copied;
    }
    let p = addr as *const u8;
    let h = unsafe { block::read_header(p) };
    let k = kind(h);
    let r = rc(h);

    if k == KIND_BYTES_STATIC {
        return word;
    }

    let arena_pb = crate::arena::owns_ptr(p);
    let bump_pb = owns_bump_ptr(p);
    let is_scratch_immortal = arena_pb.is_some() || bump_pb.is_some();

    // Static data-section constants (`Nil`, closed dicts, static strings) never need copying.
    if r == RC_IMMORTAL && !is_scratch_immortal {
        return word;
    }

    // When evacuating out of a dying allocator, blocks that already live outside
    // that allocator do not need deep copying; retain them because teardown
    // (both `release_children` on Bump/FixedBuffer and `cinch_drop` on Pool/Custom)
    // will drop the dying parent's reference.
    if let Some((src_alloc, _)) = dying {
        if !src_alloc.owns_root(word) {
            unsafe { crate::rc::cinch_dup(word) };
            return word;
        }
    }

    // Resolve source block payload size BEFORE switching `CURRENT_ALLOC` to `dst`,
    // because `block::payload_bytes` checks `owns_custom` against `CURRENT_ALLOC`.
    let src_shaped_payload = if matches!(k, KIND_CTOR | KIND_DICT | KIND_CLOSURE) {
        if let Some(pb) = arena_pb.or(bump_pb) {
            Some(pb)
        } else {
            unsafe { block::payload_bytes(p, h) }.map(|(pb, _)| pb)
        }
    } else {
        None
    };

    // Temporarily switch to destination allocator `dst` (and clear any inner `arena::Arena`
    // while allocating into `dst` so the evacuated block lands cleanly in `dst`).
    let saved_alloc = enter_scoped(dst);
    let saved_arena = crate::arena::replace_current(null_mut());

    let result = match k {
        KIND_CTOR | KIND_DICT => {
            let l = layout(h);
            let escaped = shape_escaped(l);
            let payload_bytes = match src_shaped_payload {
                Some(pb) => pb,
                None => crate::abi::panic_exit(b"compiler bug: evacuate encountered shaped block with unknown size"),
            };
            let new_p = if escaped {
                let desc = unsafe { p.cast::<u64>().sub(2).read() } as usize as *const u64;
                unsafe { block::allocate_shaped_desc(payload_bytes, k, desc, false) }
            } else {
                unsafe { block::allocate_shaped(payload_bytes, k, l, false) }
            };
            let new_w = new_p as usize as i64;
            memo.insert(addr, new_w);
            unsafe { std::ptr::copy_nonoverlapping(p, new_p, payload_bytes) };

            // Restore source context while recursing on children so nested arena/bump
            // lookup still finds source blocks, then switch back to write fields.
            crate::arena::replace_current(saved_arena);
            enter_scoped(saved_alloc);

            let scan = unsafe { block::Scan::of(p, h) };
            let mut at = scan.words();
            while let Some((slot, code)) = scan.counted_below(at) {
                at = slot;
                let child = unsafe { p.cast::<i64>().add(slot).read() };
                let ev_child = unsafe { evacuate_word(child, code as i64, dst, dying, memo) };
                unsafe { new_p.cast::<i64>().add(slot).write(ev_child) };
            }
            return new_w;
        }
        KIND_BYTES => {
            let src_bytes = unsafe { &*p.cast::<Bytes>() };
            let copied = Bytes::from(src_bytes.as_slice().to_vec());
            let new_w = crate::abi::box_bytes(copied);
            memo.insert(addr, new_w);
            new_w
        }
        KIND_NAT => {
            let src_nat = unsafe { &*p.cast::<crate::Nat>() };
            let new_p = block::allocate_value(KIND_NAT, RC_FRESH, src_nat.clone());
            let new_w = new_p as usize as i64;
            memo.insert(addr, new_w);
            new_w
        }
        KIND_INT => {
            let src_int = unsafe { &*p.cast::<crate::Int>() };
            let new_p = block::allocate_value(KIND_INT, RC_FRESH, src_int.clone());
            let new_w = new_p as usize as i64;
            memo.insert(addr, new_w);
            new_w
        }
        KIND_ARRAY => {
            let fmt = unsafe { crate::arrays::format(word) };
            let len = unsafe { crate::arrays::cinch_array_len(word) };
            let new_arr = unsafe { crate::arrays::array(len, fmt) };
            memo.insert(addr, new_arr);
            if !crate::arrays::counted(fmt) {
                let byte_len = (len as usize) * crate::arrays::elem_width(fmt);
                if byte_len > 0 {
                    unsafe {
                        std::ptr::copy_nonoverlapping(
                            crate::arrays::data_ptr(word),
                            crate::arrays::data_ptr(new_arr),
                            byte_len,
                        );
                    }
                }
                new_arr
            } else {
                // Restore source context while evacuating counted array elements.
                crate::arena::replace_current(saved_arena);
                enter_scoped(saved_alloc);
                let src_slots = unsafe { crate::arrays::data_ptr(word).cast::<i64>() };
                let dst_slots = unsafe { crate::arrays::data_ptr(new_arr).cast::<i64>() };
                for i in 0..(len as usize) {
                    let elem = unsafe { src_slots.add(i).read() };
                    let ev_elem = unsafe { evacuate_word(elem, fmt, dst, dying, memo) };
                    unsafe { dst_slots.add(i).write(ev_elem) };
                }
                return new_arr;
            }
        }
        KIND_CLOSURE => {
            let (payload_bytes, escaped) = match unsafe { block::payload_bytes(p, h) } {
                Some(pair) => pair,
                None => crate::abi::panic_exit(b"compiler bug: evacuate encountered closure with unknown size"),
            };
            let new_p = if escaped {
                let desc = unsafe { p.cast::<u64>().sub(2).read() } as usize as *const u64;
                unsafe { block::allocate_shaped_desc(payload_bytes, KIND_CLOSURE, desc, false) }
            } else {
                unsafe { block::allocate_shaped(payload_bytes, KIND_CLOSURE, layout(h), false) }
            };
            let new_w = new_p as usize as i64;
            memo.insert(addr, new_w);
            unsafe { std::ptr::copy_nonoverlapping(p, new_p, payload_bytes) };

            crate::arena::replace_current(saved_arena);
            enter_scoped(saved_alloc);

            let scan = unsafe { block::Scan::of(p, h) };
            let mut at = scan.words();
            while let Some((slot, code)) = scan.counted_below(at) {
                at = slot;
                let child = unsafe { p.cast::<i64>().add(slot).read() };
                let ev_child = unsafe { evacuate_word(child, code as i64, dst, dying, memo) };
                unsafe { new_p.cast::<i64>().add(slot).write(ev_child) };
            }
            return new_w;
        }
        _ => {
            // Other mortal runtime handles: retain a reference.
            unsafe { crate::rc::cinch_dup(word) };
            word
        }
    };

    crate::arena::replace_current(saved_arena);
    enter_scoped(saved_alloc);
    result
}

impl ScopedAllocator {
    /// Whether `word` is a heap block directly owned by this allocator (so it
    /// must be evacuated before this allocator tears down).
    fn owns_root(&self, word: i64) -> bool {
        if word == 0 || (word & 1) == 1 {
            return false;
        }
        let p = word as usize as *const u8;
        let prefix = |p: *const u8| -> usize {
            let h = unsafe { block::read_header(p) };
            let k = kind(h);
            if matches!(k, KIND_CTOR | KIND_DICT | KIND_CLOSURE) && shape_escaped(layout(h)) {
                2 * block::HEADER_BYTES
            } else {
                block::HEADER_BYTES
            }
        };
        match &self.kind {
            AllocatorKind::Bump { served, .. } | AllocatorKind::FixedBuffer { served, .. } => {
                served.iter().rev().any(|&(sp, _)| sp as *const u8 == p)
            }
            AllocatorKind::Pool { pool, .. } => {
                let base = unsafe { p.sub(prefix(p)) };
                unsafe { (**pool).owns(base) }
            }
            AllocatorKind::Custom { live, .. } => {
                let base = unsafe { p.sub(prefix(p)) } as usize;
                live.iter().any(|&(b, _, _, _)| b == base)
            }
            AllocatorKind::Global | AllocatorKind::Budget { .. } => false,
        }
    }
}

/// Evacuate `res` into `dst` if `res` is a heap value owned by `alloc` before
/// `alloc` tears down; drops the original if it was mortal.
unsafe fn evacuate_before_teardown(
    alloc: &ScopedAllocator,
    res: i64,
    ret_class: i64,
    dst: *mut ScopedAllocator,
    mortal: bool,
) -> i64 {
    if ret_class == 0 || !alloc.owns_root(res) {
        return res;
    }
    let mut memo = HashMap::new();
    let copied = unsafe { evacuate_word(res, ret_class, dst, Some((alloc, mortal)), &mut memo) };
    if mortal {
        unsafe { crate::rc::cinch_drop(res) };
    }
    copied
}

// ===========================================================================
// `extern "C"` ABI exports for `Effect.Allocator`
// ===========================================================================

unsafe extern "C" fn escape_body_trampoline(_frame: *mut EscapeFrame, ctx_ptr: i64) -> i64 {
    let ctx = unsafe { &*(ctx_ptr as usize as *const (i64, i64)) };
    let mut argv = [ctx.1];
    unsafe { apply_args(ctx.0, &mut argv) }
}

/// Release `cap_obj` after an escape-capable scope where we retained one extra
/// reference before entering `body`:
/// - `aborted == false`: `body` consumed its ref; drop our ref normally.
/// - `aborted == true`: `longjmp` may have skipped `body`'s drop; force rc=1
///   and drop once (safe: `MkAllocator` has no counted fields and cannot escape).
#[inline]
unsafe fn drop_escape_cap(cap_obj: i64, aborted: bool) {
    if cap_obj == 0 || (cap_obj & 1) == 1 {
        return;
    }
    if aborted {
        let p = cap_obj as usize as *mut u8;
        let h = unsafe { block::read_header(p) };
        let k = kind(h);
        if k != block::KIND_FREED && rc(h) != RC_IMMORTAL {
            let forced = block::header(1, k, layout(h));
            unsafe { block::write_header(p, forced) };
            unsafe { crate::rc::cinch_drop(cap_obj) };
        }
    } else {
        unsafe { crate::rc::cinch_drop(cap_obj) };
    }
}

/// Run `body(wrap(handle))` with a global-backed `Allocator r` capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_with_global(wrap_clo: i64, body_clo: i64) -> i64 {
    let mut alloc = ScopedAllocator {
        prev: null_mut(),
        kind: AllocatorKind::Global,
        used_bytes: AtomicU64::new(0),
        peak_bytes: AtomicU64::new(0),
        alloc_count: AtomicU64::new(0),
        budget_bytes: 0,
        escape: null_mut(),
    };
    let handle = (&raw mut alloc) as usize as i64;
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut wrap_argv = [handle];
    let cap_obj = unsafe { apply_args(wrap_clo, &mut wrap_argv) };
    let prev = enter_scoped(&raw mut alloc);
    alloc.prev = prev;
    let mut argv = [cap_obj];
    let res = unsafe { apply_args(body_clo, &mut argv) };
    enter_scoped(prev);
    unsafe { alloc.teardown(false) };
    crate::arena::replace_current(saved_arena);
    res
}

/// Run `body(wrap(handle))` inside a fresh bump-arena `Allocator r`, automatically
/// evacuating any returned heap aggregate owned by the bump arena into the
/// enclosing allocator before teardown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_with_bump(
    ret_class: i64,
    wrap_clo: i64,
    body_clo: i64,
) -> i64 {
    let mut alloc = ScopedAllocator {
        prev: null_mut(),
        kind: AllocatorKind::Bump {
            head: null_mut(),
            current: null_mut(),
            next_chunk: MIN_BUMP_CHUNK,
            served: Vec::new(),
            escape_owned: Vec::new(),
        },
        used_bytes: AtomicU64::new(0),
        peak_bytes: AtomicU64::new(0),
        alloc_count: AtomicU64::new(0),
        budget_bytes: 0,
        escape: null_mut(),
    };
    let handle = (&raw mut alloc) as usize as i64;
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut wrap_argv = [handle];
    let cap_obj = unsafe { apply_args(wrap_clo, &mut wrap_argv) };
    let prev = enter_scoped(&raw mut alloc);
    alloc.prev = prev;
    let mut argv = [cap_obj];
    let res = unsafe { apply_args(body_clo, &mut argv) };
    let out = unsafe { evacuate_before_teardown(&alloc, res, ret_class, prev, false) };
    enter_scoped(prev);
    unsafe { alloc.teardown(false) };
    crate::arena::replace_current(saved_arena);
    out
}

/// Run `body(wrap(handle))` inside a Zig-style `FixedBufferAllocator` of `cap` bytes.
/// Invokes `on_ok(res)` on normal return or `on_exhausted(0)` on OOM.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_with_fixed_buffer(
    cap: i64,
    ret_class: i64,
    wrap_clo: i64,
    body_clo: i64,
    on_ok: i64,
    on_exhausted: i64,
) -> i64 {
    if cap <= 0 {
        let mut argv = [0i64];
        return unsafe { apply_args(on_exhausted, &mut argv) };
    }
    let cap_usize = cap as usize;
    let map_size = cap_usize.next_multiple_of(4096);
    let (addr, err) = crate::sys::mmap_anon(map_size);
    if err != 0 || addr == 0 {
        let mut argv = [0i64];
        return unsafe { apply_args(on_exhausted, &mut argv) };
    }
    let mut frame = EscapeFrame::zeroed();
    let (ev_head, yielding) = effects::snapshot_for_escape();
    frame.saved_ev_head = ev_head;
    frame.saved_yielding = yielding;

    let mut alloc = ScopedAllocator {
        prev: null_mut(),
        kind: AllocatorKind::FixedBuffer {
            base: addr as usize as *mut u8,
            cap: cap_usize,
            cursor: 0,
            served: Vec::new(),
            escape_owned: Vec::new(),
        },
        used_bytes: AtomicU64::new(0),
        peak_bytes: AtomicU64::new(0),
        alloc_count: AtomicU64::new(0),
        budget_bytes: cap_usize as u64,
        escape: &raw mut frame,
    };
    let handle = (&raw mut alloc) as usize as i64;
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut wrap_argv = [handle];
    let cap_obj = unsafe { apply_args(wrap_clo, &mut wrap_argv) };
    unsafe { crate::rc::cinch_dup(cap_obj) };

    let prev = enter_scoped(&raw mut alloc);
    alloc.prev = prev;

    let ctx = (body_clo, cap_obj);
    let status = unsafe {
        escape::cinch_escape_call(&raw mut frame, escape_body_trampoline, (&raw const ctx) as usize as i64)
    };
    let payload = frame.payload;

    if status == STATUS_OK {
        let out = unsafe { evacuate_before_teardown(&alloc, payload, ret_class, prev, false) };
        enter_scoped(prev);
        unsafe { alloc.teardown(false) };
        unsafe { drop_escape_cap(cap_obj, false) };
        crate::arena::replace_current(saved_arena);
        let mut argv = [out];
        unsafe { apply_args(on_ok, &mut argv) }
    } else {
        unsafe { release_escape_owned_cur(&raw mut alloc) };
        enter_scoped(prev);
        effects::restore_after_escape(frame.saved_ev_head, frame.saved_yielding);
        unsafe { alloc.teardown(true) };
        unsafe { drop_escape_cap(cap_obj, true) };
        crate::arena::replace_current(saved_arena);
        let mut argv = [0i64];
        unsafe { apply_args(on_exhausted, &mut argv) }
    }
}

/// Run `body(wrap(handle))` inside a counted fixed-capacity [`FixedPool`] of `cap`
/// bytes that recycles freed blocks individually on `cinch_drop`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_with_pool(
    cap: i64,
    ret_class: i64,
    wrap_clo: i64,
    body_clo: i64,
    on_ok: i64,
    on_exhausted: i64,
) -> i64 {
    if cap <= 0 {
        let mut argv = [0i64];
        return unsafe { apply_args(on_exhausted, &mut argv) };
    }
    let Some(pool_ptr) = FixedPool::create(cap as usize) else {
        let mut argv = [0i64];
        return unsafe { apply_args(on_exhausted, &mut argv) };
    };
    let slot = pool::register_scoped(pool_ptr);

    let mut frame = EscapeFrame::zeroed();
    let (ev_head, yielding) = effects::snapshot_for_escape();
    frame.saved_ev_head = ev_head;
    frame.saved_yielding = yielding;

    let mut alloc = ScopedAllocator {
        prev: null_mut(),
        kind: AllocatorKind::Pool {
            pool: pool_ptr,
            slot,
            escape_owned: Vec::new(),
        },
        used_bytes: AtomicU64::new(0),
        peak_bytes: AtomicU64::new(0),
        alloc_count: AtomicU64::new(0),
        // FixedPool enforces its own live capacity while recycling freed blocks.
        budget_bytes: 0,
        escape: &raw mut frame,
    };
    let handle = (&raw mut alloc) as usize as i64;
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut wrap_argv = [handle];
    let cap_obj = unsafe { apply_args(wrap_clo, &mut wrap_argv) };
    unsafe { crate::rc::cinch_dup(cap_obj) };

    let prev = enter_scoped(&raw mut alloc);
    alloc.prev = prev;

    let ctx = (body_clo, cap_obj);
    let status = unsafe {
        escape::cinch_escape_call(&raw mut frame, escape_body_trampoline, (&raw const ctx) as usize as i64)
    };
    let payload = frame.payload;

    if status == STATUS_OK {
        let out = unsafe { evacuate_before_teardown(&alloc, payload, ret_class, prev, true) };
        enter_scoped(prev);
        unsafe { alloc.teardown(false) };
        unsafe { drop_escape_cap(cap_obj, false) };
        crate::arena::replace_current(saved_arena);
        let mut argv = [out];
        unsafe { apply_args(on_ok, &mut argv) }
    } else {
        unsafe { release_escape_owned_cur(&raw mut alloc) };
        enter_scoped(prev);
        effects::restore_after_escape(frame.saved_ev_head, frame.saved_yielding);
        unsafe { alloc.teardown(true) };
        unsafe { drop_escape_cap(cap_obj, true) };
        crate::arena::replace_current(saved_arena);
        let mut argv = [0i64];
        unsafe { apply_args(on_exhausted, &mut argv) }
    }
}

/// Run `body(wrap(handle))` under a hard byte budget `budget`. Exceeding `budget`
/// escapes in $O(1)$ and invokes `on_exhausted(0)`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_with_budget(
    budget: i64,
    wrap_clo: i64,
    body_clo: i64,
    on_ok: i64,
    on_exhausted: i64,
) -> i64 {
    if budget <= 0 {
        let mut argv = [0i64];
        return unsafe { apply_args(on_exhausted, &mut argv) };
    }
    let mut frame = EscapeFrame::zeroed();
    let (ev_head, yielding) = effects::snapshot_for_escape();
    frame.saved_ev_head = ev_head;
    frame.saved_yielding = yielding;

    let mut alloc = ScopedAllocator {
        prev: null_mut(),
        kind: AllocatorKind::Budget {
            escape_owned: Vec::new(),
        },
        used_bytes: AtomicU64::new(0),
        peak_bytes: AtomicU64::new(0),
        alloc_count: AtomicU64::new(0),
        budget_bytes: budget as u64,
        escape: &raw mut frame,
    };
    let handle = (&raw mut alloc) as usize as i64;
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut wrap_argv = [handle];
    let cap_obj = unsafe { apply_args(wrap_clo, &mut wrap_argv) };
    unsafe { crate::rc::cinch_dup(cap_obj) };

    let prev = enter_scoped(&raw mut alloc);
    alloc.prev = prev;

    let ctx = (body_clo, cap_obj);
    let status = unsafe {
        escape::cinch_escape_call(&raw mut frame, escape_body_trampoline, (&raw const ctx) as usize as i64)
    };
    let payload = frame.payload;

    if status == STATUS_OK {
        enter_scoped(prev);
        unsafe { alloc.teardown(false) };
        unsafe { drop_escape_cap(cap_obj, false) };
        crate::arena::replace_current(saved_arena);
        let mut argv = [payload];
        unsafe { apply_args(on_ok, &mut argv) }
    } else {
        unsafe { release_escape_owned_cur(&raw mut alloc) };
        enter_scoped(prev);
        effects::restore_after_escape(frame.saved_ev_head, frame.saved_yielding);
        unsafe { alloc.teardown(true) };
        unsafe { drop_escape_cap(cap_obj, true) };
        crate::arena::replace_current(saved_arena);
        let mut argv = [0i64];
        unsafe { apply_args(on_exhausted, &mut argv) }
    }
}

/// Run `body(wrap(handle))` with a custom Zig-style allocator defined by Cinch
/// closures `alloc_clo :: U64 -> U64 -> U64` and `free_clo :: U64 -> U64 -> U64 -> Unit`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_with_custom(
    ret_class: i64,
    alloc_clo: i64,
    free_clo: i64,
    wrap_clo: i64,
    body_clo: i64,
) -> i64 {
    CUSTOM_SCOPED_ACTIVE.fetch_add(1, Release);
    crate::heap::inc_slow_alloc_hooks();
    crate::heap::mark_slow_free_hooks();
    let mut alloc = ScopedAllocator {
        prev: null_mut(),
        kind: AllocatorKind::Custom {
            alloc_clo,
            free_clo,
            live: Vec::new(),
        },
        used_bytes: AtomicU64::new(0),
        peak_bytes: AtomicU64::new(0),
        alloc_count: AtomicU64::new(0),
        budget_bytes: 0,
        escape: null_mut(),
    };
    let handle = (&raw mut alloc) as usize as i64;
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut wrap_argv = [handle];
    let cap_obj = unsafe { apply_args(wrap_clo, &mut wrap_argv) };
    let prev = enter_scoped(&raw mut alloc);
    alloc.prev = prev;
    let mut argv = [cap_obj];
    let res = unsafe { apply_args(body_clo, &mut argv) };
    let out = unsafe { evacuate_before_teardown(&alloc, res, ret_class, prev, true) };
    enter_scoped(prev);
    unsafe { alloc.teardown(false) };
    crate::arena::replace_current(saved_arena);
    out
}

/// Allocate a zeroed `Bytes` buffer of `len` bytes explicitly via allocator `h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_bytes(h: i64, len_nat: i64) -> i64 {
    let len = unsafe { crate::abi::cinch_nat_to_len(len_nat) };
    let target = h as usize as *mut ScopedAllocator;
    let prev = enter_scoped(target);
    let saved_arena = crate::arena::replace_current(null_mut());
    let res = crate::abi::cinch_bytes_new(len);
    crate::arena::replace_current(saved_arena);
    enter_scoped(prev);
    res
}

/// Allocate `size` raw zeroed bytes with alignment `align` via allocator `h`.
/// Returns `0` on exhaustion/invalid layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_raw(h: i64, size: i64, align: i64) -> i64 {
    if h == 0 || size < 0 || align <= 0 {
        return 0;
    }
    let a = unsafe { &mut *(h as usize as *mut ScopedAllocator) };
    unsafe { a.alloc_raw(size as usize, align as usize) as i64 }
}

/// Free a raw allocation previously obtained from [`cinch_alloc_cap_raw`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_free_raw(h: i64, addr: i64, size: i64, align: i64) -> i64 {
    if h != 0 && addr != 0 && size >= 0 && align > 0 {
        let a = unsafe { &mut *(h as usize as *mut ScopedAllocator) };
        unsafe { a.free_raw(addr as usize, size as usize, align as usize) };
    }
    0
}

/// Current live/used bytes recorded by allocator `h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_used(h: i64) -> i64 {
    if h == 0 {
        return 0;
    }
    let a = unsafe { &*(h as usize as *const ScopedAllocator) };
    match &a.kind {
        AllocatorKind::Pool { pool, .. } => unsafe { (**pool).stats().0 as i64 },
        _ => a.used_bytes.load(Relaxed) as i64,
    }
}

/// Peak live bytes recorded by allocator `h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_peak(h: i64) -> i64 {
    if h == 0 {
        return 0;
    }
    let a = unsafe { &*(h as usize as *const ScopedAllocator) };
    match &a.kind {
        AllocatorKind::Pool { pool, .. } => unsafe { (**pool).stats().1 as i64 },
        _ => a.peak_bytes.load(Relaxed) as i64,
    }
}

/// Cumulative allocation count recorded by allocator `h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_count(h: i64) -> i64 {
    if h == 0 {
        return 0;
    }
    let a = unsafe { &*(h as usize as *const ScopedAllocator) };
    match &a.kind {
        AllocatorKind::Pool { pool, .. } => unsafe { (**pool).stats().2 as i64 },
        _ => a.alloc_count.load(Relaxed) as i64,
    }
}

/// Reset a bump/fixed-buffer/pool allocator in $O(1)$.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_reset(h: i64) -> i64 {
    if h != 0 {
        let a = unsafe { &mut *(h as usize as *mut ScopedAllocator) };
        unsafe { a.reset() };
    }
    0
}

/// Temporarily switch the ambient allocator to `h` while running `thunk(())`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_in(h: i64, thunk_clo: i64) -> i64 {
    let target = h as usize as *mut ScopedAllocator;
    let prev = enter_scoped(target);
    let saved_arena = crate::arena::replace_current(null_mut());
    let mut argv = [0i64];
    let res = unsafe { apply_args(thunk_clo, &mut argv) };
    crate::arena::replace_current(saved_arena);
    enter_scoped(prev);
    res
}

/// Deep-copy `word` (representation class `class_code`: 0=Raw, 1=Obj, 2=TObj)
/// into destination allocator `dst_h` (`0` = global heap).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_alloc_cap_evacuate(dst_h: i64, word: i64, class_code: i64) -> i64 {
    let dst = dst_h as usize as *mut ScopedAllocator;
    let mut memo = HashMap::new();
    unsafe { evacuate_word(word, class_code, dst, None, &mut memo) }
}
