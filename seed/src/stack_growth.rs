//! Stack growth for recursion over source-shaped trees.
//!
//! The parser, the checker, the Core passes, code generation and the
//! interface codecs recurse over terms whose depth is the program's nesting
//! depth, and generated code nests far deeper than hand-written code. A
//! function that can recur once per nesting level carries
//! `#[crate::grows_stack]`, which runs its body through
//! [`ensure_sufficient_stack`]: when less than [`RED_ZONE`] bytes of the
//! current stack remain, the body runs on a fresh segment of [`SEGMENT`]
//! bytes. Stack use is then proportional to the depth the input actually has,
//! with no fixed nesting limit and no large up-front reservation.
//!
//! Segments come from a small per-thread pool. A recursion that hovers at a
//! segment boundary crosses it on every call; mapping and unmapping a segment
//! per crossing made such programs spend most of their time in `mmap`,
//! `mprotect` and `munmap`.
//!
//! [`RED_ZONE`] bounds the stack a guarded body may use before it reaches the
//! next guarded call, so it covers the checker's widest frames in an
//! unoptimised build with room to spare.

/// Run `f`, first moving to a fresh stack segment if the current one is
/// nearly exhausted.
#[inline]
pub fn ensure_sufficient_stack<R>(f: impl FnOnce() -> R) -> R {
    #[cfg(unix)]
    {
        segments::ensure(f)
    }
    #[cfg(all(not(unix), not(target_os = "wasi")))]
    {
        stacker::maybe_grow(RED_ZONE, SEGMENT, f)
    }
    #[cfg(target_os = "wasi")]
    {
        f()
    }
}

#[cfg(not(target_os = "wasi"))]
const RED_ZONE: usize = 1 << 20;
#[cfg(not(target_os = "wasi"))]
const SEGMENT: usize = 8 << 20;

#[cfg(unix)]
mod segments {
    use super::{RED_ZONE, SEGMENT};
    use std::cell::{Cell, RefCell};

    /// Free segments kept for reuse; more than this many are unmapped.
    const POOL: usize = 4;

    thread_local! {
        /// The lowest usable address of the stack this thread runs on now
        /// (stacks grow down on every target the seed builds for). `None`
        /// until first use, `Some(0)` when the platform cannot say, in
        /// which case nothing is ever moved.
        static LIMIT: Cell<Option<usize>> = const { Cell::new(None) };
        static FREE: RefCell<Vec<Segment>> = const { RefCell::new(Vec::new()) };
    }

    #[inline]
    pub(super) fn ensure<R>(f: impl FnOnce() -> R) -> R {
        let sp = psm::stack_pointer() as usize;
        let limit = LIMIT.with(|limit| match limit.get() {
            Some(known) => known,
            None => {
                // First use on this thread, so still on its own stack.
                let known = stacker::remaining_stack().map_or(0, |left| sp.saturating_sub(left));
                limit.set(Some(known));
                known
            }
        });
        if limit == 0 || sp.saturating_sub(limit) >= RED_ZONE {
            f()
        } else {
            grow(f)
        }
    }

    #[cold]
    #[inline(never)]
    fn grow<R>(f: impl FnOnce() -> R) -> R {
        let segment = FREE.with(|free| free.borrow_mut().pop()).unwrap_or_else(Segment::map);
        let outer = LIMIT.with(|limit| limit.replace(Some(segment.limit())));
        // SAFETY: `segment` is a live mapping of `segment.size` bytes owned
        // by this call until it returns, and the callback cannot unwind
        // across the switch because `catch_unwind` stops it inside.
        let outcome = unsafe {
            psm::on_stack(segment.base, segment.size, || {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
            })
        };
        LIMIT.with(|limit| limit.set(outer));
        FREE.with(|free| {
            let mut free = free.borrow_mut();
            if free.len() < POOL {
                free.push(segment);
            }
        });
        match outcome {
            Ok(value) => value,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    /// An anonymous mapping with an inaccessible guard page at its low end,
    /// so running off the segment faults instead of corrupting memory.
    struct Segment {
        mapping: *mut libc::c_void,
        base: *mut u8,
        size: usize,
    }

    impl Segment {
        fn map() -> Segment {
            let page = page_size();
            let total = SEGMENT + page;
            // SAFETY: a fresh private anonymous mapping, checked below.
            let mapping = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    total,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_PRIVATE | libc::MAP_ANON,
                    -1,
                    0,
                )
            };
            assert!(mapping != libc::MAP_FAILED, "cinch: cannot map a stack segment");
            // SAFETY: the first page lies inside the mapping made above.
            let guarded = unsafe { libc::mprotect(mapping, page, libc::PROT_NONE) };
            assert!(guarded == 0, "cinch: cannot protect a stack segment's guard page");
            // SAFETY: `page < total`, so the offset stays inside the mapping.
            let base = unsafe { (mapping as *mut u8).add(page) };
            Segment { mapping, base, size: SEGMENT }
        }

        fn limit(&self) -> usize {
            self.base as usize
        }
    }

    impl Drop for Segment {
        fn drop(&mut self) {
            // SAFETY: unmaps exactly the mapping `map` created.
            unsafe {
                libc::munmap(self.mapping, self.size + page_size());
            }
        }
    }

    fn page_size() -> usize {
        // SAFETY: `sysconf` has no preconditions.
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if size > 0 { size as usize } else { 4096 }
    }
}
