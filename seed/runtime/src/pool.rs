//! Pre-claimed fixed-capacity pools for proven-bound startup pools and
//! region-scoped counted pool allocators (`Effect.Allocator`).
//!
//! A [`FixedPool`] claims one contiguous anonymous OS region via
//! [`crate::sys::mmap_anon`] at initialization and serves every subsequent
//! allocation strictly from that region with **zero OS syscalls** and **zero
//! heap allocations**:
//!
//! * Small requests (`<= 256` bytes, alignment `<= 16`) are placed in 16-byte
//!   aligned slots preceded by an 8-byte size prefix (`prefix` at offset `8 mod 16`,
//!   payload pointer at `0 mod 16`), recycled in $O(1)$ via 32 segregated
//!   intrusive free lists (multiples of 8 up to 256 bytes).
//! * Larger requests (`> 256` bytes) or higher alignments (`> 16`) carve from the
//!   bump cursor (and reuse exact-size freed large blocks from an intrusive list)
//!   with the same 8-byte size prefix immediately before the returned pointer.
//! * Ownership is an $O(1)$ address-range test (`base + 8 <= ptr < base + cap`),
//!   and block size is read directly from `*(ptr - 8)`, so Cinch value blocks
//!   allocated in a pool never touch [`crate::block`]'s mutex-guarded fallback
//!   size table.
//!
//! Two layers build on [`FixedPool`]:
//! 1. **Startup pool (`STARTUP_POOL`)**: configured at program startup from
//!    `#[global-allocator("pool(N)")]` or auto-sized from `main`'s proven
//!    `#[alloc("bounded(n)")]` / `#[no-alloc]` / `#[alloc("in-place")]`
//!    contract, activated right before user `main` executes inside
//!    [`crate::platform::cinch_run_main`]. Exhausting the startup pool exits
//!    deterministically with [`crate::abi::EXIT_EXHAUSTED`] (code 73) without
//!    ever falling back to OS `malloc`/`mmap`.
//! 2. **Scoped pools (`SCOPED_POOLS`)**: fixed-capacity registry of active
//!    region-scoped `with-pool-allocator` pools so `cinch_drop` returns any
//!    pool-allocated block to its originating pool in $O(1)$ without touching
//!    the global allocator.

use std::cell::UnsafeCell;
use std::ptr::null_mut;
use std::sync::atomic::{
    AtomicBool, AtomicPtr, AtomicU64, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

/// Largest small size class in a [`FixedPool`] (matches [`crate::small::MAX_SMALL`]).
const MAX_SMALL: usize = 256;
/// Number of 8-byte small size classes (`8, 16, ..., 256`).
const SMALL_CLASSES: usize = MAX_SMALL / 8;
/// Minimum pool usable capacity (1 cache line; the OS mmap still rounds to 4 KiB).
const MIN_POOL_BYTES: usize = 64;
/// Maximum number of simultaneously active scoped pools across the process.
const MAX_SCOPED_POOLS: usize = 64;

/// Intrusive free-list node written inside a freed slot's first word.
#[repr(C)]
struct FreeNode {
    next: *mut FreeNode,
}

/// Intrusive free-list node for large (`> 256` byte) blocks.
#[repr(C)]
struct LargeFreeNode {
    next: *mut LargeFreeNode,
    size: usize,
    align: usize,
}

/// Mutable state of one [`FixedPool`], protected by [`FixedPool::lock`].
struct PoolState {
    /// Current bump offset (relative to `base`).
    cursor: usize,
    /// Segregated free lists for small blocks (`class = size / 8 - 1`).
    small_free: [*mut FreeNode; SMALL_CLASSES],
    /// Intrusive free list for blocks larger than `MAX_SMALL`.
    large_free: *mut LargeFreeNode,
    /// Current live bytes (user-requested slot bytes).
    live_bytes: u64,
    /// High-water mark of `live_bytes`.
    peak_bytes: u64,
    /// Cumulative allocation count.
    alloc_count: u64,
}

/// A self-contained fixed-capacity memory pool backed by a single contiguous
/// anonymous mapping.
#[repr(C, align(64))]
pub(crate) struct FixedPool {
    /// Start of the mmap region (also where `FixedPool` itself may live for
    /// the startup pool).
    map_base: *mut u8,
    /// Total mmap size in bytes.
    map_len: usize,
    /// Start of the usable data region (16-byte aligned).
    data_start: *mut u8,
    /// End of the usable data region (`data_start + capacity`).
    data_end: *mut u8,
    /// Usable capacity in bytes.
    capacity: usize,
    /// Lightweight atomic spinlock (never allocates, safe inside `GlobalAlloc`).
    lock: AtomicBool,
    /// Mutable allocator state.
    state: UnsafeCell<PoolState>,
}

// SAFETY: Every mutable access to `state` holds `lock`.
unsafe impl Sync for FixedPool {}
unsafe impl Send for FixedPool {}

impl FixedPool {
    /// Allocate a new [`FixedPool`] with at least `capacity_bytes` usable bytes,
    /// placing both the `FixedPool` header and its backing data inside one
    /// anonymous mapping so initialization performs zero `GlobalAlloc` calls.
    pub(crate) fn create(capacity_bytes: usize) -> Option<*mut FixedPool> {
        let header_size = std::mem::size_of::<FixedPool>().next_multiple_of(64);
        let usable = capacity_bytes.max(MIN_POOL_BYTES).next_multiple_of(64);
        let total = header_size.checked_add(usable)?.next_multiple_of(4096);
        let (addr, err) = crate::sys::mmap_anon(total);
        if err != 0 || addr == 0 {
            return None;
        }
        let map_base = addr as usize as *mut u8;
        let data_start = unsafe { map_base.add(header_size) };
        let actual_cap = usable;
        let data_end = unsafe { data_start.add(actual_cap) };
        let pool_ptr = map_base.cast::<FixedPool>();
        unsafe {
            pool_ptr.write(FixedPool {
                map_base,
                map_len: total,
                data_start,
                data_end,
                capacity: actual_cap,
                lock: AtomicBool::new(false),
                state: UnsafeCell::new(PoolState {
                    cursor: 0,
                    small_free: [null_mut(); SMALL_CLASSES],
                    large_free: null_mut(),
                    live_bytes: 0,
                    peak_bytes: 0,
                    alloc_count: 0,
                }),
            });
        }
        Some(pool_ptr)
    }

    /// Release the pool's entire anonymous mapping back to the OS.
    ///
    /// # Safety
    ///
    /// No pointer returned by this pool may be dereferenced or freed afterwards.
    pub(crate) unsafe fn destroy(pool: *mut FixedPool) {
        if pool.is_null() {
            return;
        }
        let (base, len) = unsafe { ((*pool).map_base as usize as i64, (*pool).map_len) };
        let _ = crate::sys::munmap(base, len);
    }

    #[inline(always)]
    fn acquire(&self) {
        while self
            .lock
            .compare_exchange_weak(false, true, Acquire, Relaxed)
            .is_err()
        {
            std::hint::spin_loop();
        }
    }

    #[inline(always)]
    fn release(&self) {
        self.lock.store(false, Release);
    }

    /// Whether `ptr` falls inside this pool's usable allocation range.
    #[inline(always)]
    pub(crate) fn owns(&self, ptr: *const u8) -> bool {
        let a = ptr as usize;
        let lo = self.data_start as usize + 8;
        let hi = self.data_end as usize;
        a >= lo && a < hi
    }

    /// The slot byte size recorded in the 8-byte prefix before `ptr`.
    ///
    /// # Safety
    ///
    /// `ptr` must be a live allocation returned by [`FixedPool::alloc`].
    #[inline(always)]
    pub(crate) unsafe fn block_size(ptr: *const u8) -> usize {
        unsafe { ptr.sub(8).cast::<u64>().read() as usize }
    }

    /// Allocate `size` bytes aligned to `align` (power of two). Returns null
    /// if the fixed pool has no space left (never touches the OS allocator).
    pub(crate) fn alloc(&self, size: usize, align: usize, zeroed: bool) -> *mut u8 {
        let align = align.max(8);
        let slot_size = size.max(8).next_multiple_of(8);
        let is_small = slot_size <= MAX_SMALL && align <= 16;

        self.acquire();
        let st = unsafe { &mut *self.state.get() };
        let ptr = if is_small {
            let class = (slot_size / 8) - 1;
            let head = st.small_free[class];
            if !head.is_null() {
                st.small_free[class] = unsafe { (*head).next };
                head.cast::<u8>()
            } else {
                // Place 8-byte prefix at `offset % 16 == 8` so payload is 16-byte aligned.
                let base_addr = self.data_start as usize;
                let cur_addr = base_addr + st.cursor;
                let payload_addr = (cur_addr + 8).next_multiple_of(16);
                let end_addr = match payload_addr.checked_add(slot_size) {
                    Some(e) => e,
                    None => {
                        self.release();
                        return null_mut();
                    }
                };
                if end_addr > self.data_end as usize {
                    self.release();
                    return null_mut();
                }
                st.cursor = end_addr - base_addr;
                let p = payload_addr as *mut u8;
                unsafe { p.sub(8).cast::<u64>().write(slot_size as u64) };
                p
            }
        } else {
            // Check large free list for a reusable block of matching size and alignment.
            let min_large = slot_size.max(std::mem::size_of::<LargeFreeNode>());
            let mut prev: *mut *mut LargeFreeNode = &raw mut st.large_free;
            let mut found: *mut u8 = null_mut();
            while !unsafe { (*prev).is_null() } {
                let node = unsafe { *prev };
                let node_size = unsafe { (*node).size };
                let node_addr = node as usize;
                if node_size >= min_large && node_size <= min_large.saturating_mul(2) && node_addr % align == 0 {
                    unsafe { *prev = (*node).next };
                    found = node.cast::<u8>();
                    break;
                }
                prev = unsafe { &raw mut (*node).next };
            }
            if !found.is_null() {
                found
            } else {
                let base_addr = self.data_start as usize;
                let cur_addr = base_addr + st.cursor;
                let Some(min_payload) = cur_addr.checked_add(8) else {
                    self.release();
                    return null_mut();
                };
                let payload_addr = match min_payload.checked_next_multiple_of(align) {
                    Some(a) => a,
                    None => {
                        self.release();
                        return null_mut();
                    }
                };
                let alloc_size = min_large;
                let end_addr = match payload_addr.checked_add(alloc_size) {
                    Some(e) => e,
                    None => {
                        self.release();
                        return null_mut();
                    }
                };
                if end_addr > self.data_end as usize {
                    self.release();
                    return null_mut();
                }
                st.cursor = end_addr - base_addr;
                let p = payload_addr as *mut u8;
                unsafe { p.sub(8).cast::<u64>().write(alloc_size as u64) };
                p
            }
        };

        let charged = unsafe { Self::block_size(ptr) } as u64;
        st.live_bytes = st.live_bytes.saturating_add(charged);
        if st.live_bytes > st.peak_bytes {
            st.peak_bytes = st.live_bytes;
        }
        st.alloc_count = st.alloc_count.wrapping_add(1);
        self.release();

        if zeroed {
            unsafe { ptr.write_bytes(0, size) };
        }
        ptr
    }

    /// Return `ptr` to this pool's free list and return its freed slot byte size.
    ///
    /// # Safety
    ///
    /// `ptr` must be a live allocation returned by [`FixedPool::alloc`] on this pool.
    pub(crate) unsafe fn free(&self, ptr: *mut u8) -> usize {
        let slot_size = unsafe { Self::block_size(ptr) };
        self.acquire();
        let st = unsafe { &mut *self.state.get() };
        st.live_bytes = st.live_bytes.saturating_sub(slot_size as u64);
        if slot_size <= MAX_SMALL && (ptr as usize) % 16 == 0 {
            let class = (slot_size / 8) - 1;
            let node = ptr.cast::<FreeNode>();
            unsafe { (*node).next = st.small_free[class] };
            st.small_free[class] = node;
        } else if slot_size >= std::mem::size_of::<LargeFreeNode>() {
            let node = ptr.cast::<LargeFreeNode>();
            unsafe {
                (*node).next = st.large_free;
                (*node).size = slot_size;
                (*node).align = 8;
            }
            st.large_free = node;
        }
        self.release();
        slot_size
    }

    /// Reset all allocations in the pool in $O(1)$.
    pub(crate) fn reset(&self) {
        self.acquire();
        let st = unsafe { &mut *self.state.get() };
        st.cursor = 0;
        st.small_free = [null_mut(); SMALL_CLASSES];
        st.large_free = null_mut();
        st.live_bytes = 0;
        self.release();
    }

    /// Snapshot `(live_bytes, peak_bytes, alloc_count, capacity)`.
    pub(crate) fn stats(&self) -> (u64, u64, u64, u64) {
        self.acquire();
        let st = unsafe { &*self.state.get() };
        let res = (st.live_bytes, st.peak_bytes, st.alloc_count, self.capacity as u64);
        self.release();
        res
    }
}

// ===========================================================================
// Global proven-bound startup pool (`#[global-allocator("pool")]` / `pool(N)`)
// ===========================================================================

/// Configured startup pool size in bytes (0 = disabled).
static STARTUP_CONFIGURED: AtomicUsize = AtomicUsize::new(0);
/// Whether user `main` is currently executing under the locked startup pool.
static STARTUP_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Pointer to the pre-claimed startup [`FixedPool`].
static STARTUP_POOL: AtomicPtr<FixedPool> = AtomicPtr::new(null_mut());
/// Cumulative allocations served from the startup pool.
static STARTUP_ALLOCS: AtomicU64 = AtomicU64::new(0);

/// Configure the program's startup pool capacity before `cinch_run_main`
/// launches the user entry point. Pre-claims the backing memory immediately so
/// no OS memory allocation is required once `main` starts.
#[unsafe(no_mangle)]
pub extern "C" fn cinch_startup_pool_configure(bytes: i64) {
    if bytes <= 0 {
        return;
    }
    let cap = bytes as usize;
    let Some(pool) = FixedPool::create(cap) else {
        crate::abi::exhausted(crate::abi::Resource::Heap(cap as u64));
    };
    STARTUP_POOL.store(pool, Release);
    STARTUP_CONFIGURED.store(cap, Release);
}

/// Lock the pre-claimed startup pool for the user entry point (called inside
/// [`crate::platform::cinch_run_main`] right before `entry()`).
#[inline]
pub(crate) fn activate_startup_pool() {
    if STARTUP_CONFIGURED.load(Acquire) != 0 && !STARTUP_POOL.load(Acquire).is_null() {
        if !STARTUP_ACTIVE.swap(true, std::sync::atomic::Ordering::AcqRel) {
            crate::heap::inc_slow_alloc_hooks();
            crate::heap::mark_slow_free_hooks();
        }
    }
}

/// Unlock the startup pool after user `entry()` returns so process teardown
/// (`std::thread::join`, leak reporting, `atexit`) can finish cleanly.
#[inline]
pub(crate) fn deactivate_startup_pool() {
    if STARTUP_ACTIVE.swap(false, std::sync::atomic::Ordering::AcqRel) {
        crate::heap::dec_slow_alloc_hooks();
    }
}

/// Whether the startup pool is currently active and intercepting allocations.
#[inline(always)]
pub(crate) fn startup_active() -> bool {
    STARTUP_ACTIVE.load(Relaxed)
}

/// Whether a startup pool was configured for this process.
#[inline]
pub(crate) fn startup_configured() -> bool {
    !STARTUP_POOL.load(Acquire).is_null()
}

/// Whether `ptr` belongs to the startup pool.
#[inline(always)]
pub(crate) fn startup_owns(ptr: *const u8) -> bool {
    let p = STARTUP_POOL.load(Relaxed);
    if p.is_null() {
        return false;
    }
    unsafe { (*p).owns(ptr) }
}

/// Allocate from the startup pool. Exits `Exhausted` (code 73) if the fixed
/// pool is full—never falls back to the OS allocator.
#[inline]
pub(crate) fn startup_alloc(size: usize, align: usize, zeroed: bool) -> *mut u8 {
    let p = STARTUP_POOL.load(Acquire);
    if p.is_null() {
        if crate::abi::exhausting() {
            crate::abi::exhausted_again();
        }
        crate::abi::exhausted(crate::abi::Resource::Heap(size as u64));
    }
    let res = unsafe { (*p).alloc(size, align, zeroed) };
    if res.is_null() {
        if crate::abi::exhausting() {
            crate::abi::exhausted_again();
        }
        let (live, _, _, _) = unsafe { (*p).stats() };
        crate::abi::exhausted(crate::abi::Resource::Heap(live.saturating_add(size as u64)));
    }
    STARTUP_ALLOCS.fetch_add(1, Relaxed);
    res
}

/// Free a block owned by the startup pool, returning its freed slot size.
///
/// # Safety
///
/// `ptr` must be owned by the startup pool.
#[inline]
pub(crate) unsafe fn startup_free(ptr: *mut u8) -> usize {
    let p = STARTUP_POOL.load(Acquire);
    unsafe { (*p).free(ptr) }
}

/// Startup pool statistics `(live_bytes, peak_bytes, alloc_count, capacity)`.
pub(crate) fn startup_stats() -> Option<(u64, u64, u64, u64)> {
    let p = STARTUP_POOL.load(Acquire);
    if p.is_null() {
        None
    } else {
        Some(unsafe { (*p).stats() })
    }
}

/// Current live bytes in the startup pool (or 0 if inactive).
#[unsafe(no_mangle)]
pub extern "C" fn cinch_startup_pool_used() -> i64 {
    startup_stats().map_or(0, |(live, _, _, _)| live as i64)
}

/// Peak live bytes in the startup pool (or 0 if inactive).
#[unsafe(no_mangle)]
pub extern "C" fn cinch_startup_pool_peak() -> i64 {
    startup_stats().map_or(0, |(_, peak, _, _)| peak as i64)
}

/// Total usable capacity of the startup pool (or 0 if inactive).
#[unsafe(no_mangle)]
pub extern "C" fn cinch_startup_pool_capacity() -> i64 {
    startup_stats().map_or(0, |(_, _, _, cap)| cap as i64)
}

// ===========================================================================
// Scoped pool registry (for `Effect.Allocator.with-pool-allocator`)
// ===========================================================================

static SCOPED_POOLS_ACTIVE: AtomicUsize = AtomicUsize::new(0);
static SCOPED_POOLS: [AtomicPtr<FixedPool>; MAX_SCOPED_POOLS] =
    [const { AtomicPtr::new(null_mut()) }; MAX_SCOPED_POOLS];

/// Register an active scoped [`FixedPool`] so `cinch_drop` can free blocks
/// back to it by address range. Returns its slot index.
pub(crate) fn register_scoped(pool: *mut FixedPool) -> Option<usize> {
    for (i, slot) in SCOPED_POOLS.iter().enumerate() {
        if slot
            .compare_exchange(null_mut(), pool, Release, Relaxed)
            .is_ok()
        {
            SCOPED_POOLS_ACTIVE.fetch_add(1, Release);
            crate::heap::mark_slow_free_hooks();
            return Some(i);
        }
    }
    None
}

/// Unregister a scoped [`FixedPool`] slot before destroying its mapping.
pub(crate) fn unregister_scoped(slot: usize) {
    if slot < MAX_SCOPED_POOLS {
        SCOPED_POOLS[slot].store(null_mut(), Release);
        SCOPED_POOLS_ACTIVE.fetch_sub(1, Release);
    }
}

/// Whether `ptr` belongs to the startup pool or any active scoped pool.
#[inline(always)]
pub(crate) fn owns_any(ptr: *const u8) -> bool {
    if startup_owns(ptr) {
        return true;
    }
    if SCOPED_POOLS_ACTIVE.load(Relaxed) == 0 {
        return false;
    }
    owns_scoped_slow(ptr)
}

#[inline(never)]
fn owns_scoped_slow(ptr: *const u8) -> bool {
    for slot in &SCOPED_POOLS {
        let p = slot.load(Acquire);
        if !p.is_null() && unsafe { (*p).owns(ptr) } {
            return true;
        }
    }
    false
}

/// If `ptr` belongs to the startup pool or any active scoped pool, return its
/// slot byte size (used by `block::payload_bytes` and `CINCH_RC_DEBUG=1`).
#[inline]
pub(crate) unsafe fn block_size_any(ptr: *const u8) -> Option<usize> {
    if owns_any(ptr) {
        Some(unsafe { FixedPool::block_size(ptr) })
    } else {
        None
    }
}

/// If `ptr` belongs to an active scoped pool, free it back to that pool and
/// return the freed byte size. Fast path when no scoped pool is active is one
/// relaxed atomic load.
#[inline(always)]
pub(crate) unsafe fn try_free_scoped(ptr: *mut u8) -> Option<usize> {
    if SCOPED_POOLS_ACTIVE.load(Relaxed) == 0 {
        return None;
    }
    unsafe { try_free_scoped_slow(ptr) }
}

#[inline(never)]
unsafe fn try_free_scoped_slow(ptr: *mut u8) -> Option<usize> {
    for slot in &SCOPED_POOLS {
        let p = slot.load(Acquire);
        if !p.is_null() && unsafe { (*p).owns(ptr) } {
            return Some(unsafe { (*p).free(ptr) });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_pool_alloc_free_reuse_and_exhaustion() {
        let pool_ptr = FixedPool::create(4096).expect("create pool");
        let pool = unsafe { &*pool_ptr };
        let mut ptrs = Vec::new();
        for _ in 0..40 {
            let p = pool.alloc(24, 8, true);
            assert!(!p.is_null());
            assert!(pool.owns(p));
            assert_eq!(unsafe { FixedPool::block_size(p) }, 24);
            ptrs.push(p);
        }
        let (live1, peak1, count1, _) = pool.stats();
        assert_eq!(live1, 40 * 24);
        assert_eq!(peak1, 40 * 24);
        assert_eq!(count1, 40);

        // Free and reallocate 200 times: should reuse freed slots with zero bump growth.
        for &p in &ptrs {
            unsafe { pool.free(p) };
        }
        let (live_after_free, _, _, _) = pool.stats();
        assert_eq!(live_after_free, 0);

        for _ in 0..200 {
            let p = pool.alloc(24, 8, false);
            assert!(!p.is_null());
            unsafe { pool.free(p) };
        }
        let (live_end, peak_end, _, _) = pool.stats();
        assert_eq!(live_end, 0);
        assert_eq!(peak_end, peak1);

        // Request larger than remaining capacity returns null cleanly.
        assert!(pool.alloc(1 << 20, 8, false).is_null());
        unsafe { FixedPool::destroy(pool_ptr) };
    }
}
