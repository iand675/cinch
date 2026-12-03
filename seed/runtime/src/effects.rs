//! Cross-call algebraic effect evidence stack, cooperative bubbling, and
//! generalized Koka-style continuation capture/resumption.
//!
//! Each `handle` expression pushes a stack-allocated [`EvEntry`] onto the
//! current fiber's linked evidence chain (`ev_head`) via [`cinch_ev_push`] or
//! [`cinch_ev_push_ex`] and pops it on exit via [`cinch_ev_pop`].
//!
//! Each operation slot `s` on an [`EvEntry`] falls into one of three modes:
//!
//! * **Tail-resumptive** (`abort_mask` bit `s == 0`, `capture_mask` bit `s == 0`):
//!   looks up the innermost matching [`EvEntry`] by canonical `label_hash`,
//!   invokes the handler's clause directly with an immortal identity
//!   continuation, and returns the resumed value without unwinding.
//! * **Abortive** (`abort_mask` bit `s == 1`): records the target `marker`,
//!   operation `slot`, and owned payload `arg` in [`EffectState`] via
//!   [`cinch_ev_abort`], setting `yielding = YIELD_ABORT`. Every intermediate
//!   effectful frame drops its owned locals and returns cooperatively until the
//!   matching `handle` catches `marker`.
//! * **General / non-tail / multi-shot** (`capture_mask` bit `s == 1`): records
//!   the target `marker`, `slot`, and owned payload `arg` via
//!   [`cinch_ev_capture`], setting `yielding = YIELD_CAPTURE`. Each unwinding
//!   non-tail frame moves its live locals into a 1-argument `KIND_CLOSURE`
//!   continuation and appends it via [`cinch_ev_yield_extend`]; intervening
//!   handlers wrap the captured prefix via [`cinch_ev_yield_rehandle`]. When
//!   the matching `handle` catches `marker`, [`cinch_ev_take_yield_cont`]
//!   reverses the chain into an immutable, Perceus reference-counted
//!   `KIND_CLOSURE` whose apply stub [`cinch_ev_resume_apply`] re-installs the
//!   deep handler and replays the chain — supporting 0-shot drop, 1-shot, and
//!   multi-shot resumptions plus nested re-yielding in constant stack.
//!
//! [`EffectState`] is fiber-local: `sched/fiber.rs` exchanges it on every fiber
//! switch alongside `CURRENT_TASK`, `arena::CURRENT`, and `eval::TLS`, so
//! handlers migrate safely across OS worker threads and work unchanged on
//! `wasm32`.

use std::cell::Cell;
use std::mem::MaybeUninit;

use crate::block::{
    self, allocate_ctor, allocate_shaped, shape_field, CLOSURE_PREFIX_WORDS, KIND_CLOSURE,
};
use crate::rc::{cinch_drop, cinch_dup};

/// Not yielding: normal direct execution.
pub const YIELD_NONE: u8 = 0;
/// Cooperative abort bubbling: intermediate frames drop locals and return zero.
pub const YIELD_ABORT: u8 = 1;
/// Cooperative capture bubbling: intermediate frames extend `yield_cont`.
pub const YIELD_CAPTURE: u8 = 2;

/// Operation slot modes returned by [`cinch_ev_entry_slot_mode`].
pub const SLOT_TAIL: i64 = 0;
pub const SLOT_ABORT: i64 = 1;
pub const SLOT_CAPTURE: i64 = 2;

/// `KIND_CTOR` tag for a single captured frame closure: `[frame_clo, next]`.
const CONT_TAG_FRAME: u64 = 0;
/// `KIND_CTOR` tag for a spliced forward sub-chain: `[sub_fwd, next]`.
const CONT_TAG_CHAIN: u64 = 1;
/// `KIND_CTOR` tag for an intervening handler re-install frame:
/// `[label_hash, vtable, dispatch_clo, abort_mask, capture_mask, subcont_fwd, next]`.
const CONT_TAG_REHANDLE: u64 = 2;

/// Inline shape fields for the three continuation chain node tags.
const SHAPE_CONT_FRAME: u32 = shape_field(CONT_TAG_FRAME, 0b11);
const SHAPE_CONT_CHAIN: u32 = shape_field(CONT_TAG_CHAIN, 0b11);
/// Words 1 (`vtable`), 2 (`dispatch_clo`), 5 (`subcont_fwd`), 6 (`next`) are counted.
const SHAPE_CONT_REHANDLE: u32 = shape_field(CONT_TAG_REHANDLE, 0b110_0110);

/// Saved-field count and counted mask for a resume `KIND_CLOSURE` block:
/// saved[0..6] = `[label_hash, vtable, dispatch_clo, abort_mask, capture_mask, fwd_chain]`.
/// Counted saved words: 1 (`vtable`), 2 (`dispatch_clo`), 5 (`fwd_chain`).
const RESUME_SAVED_WORDS: usize = 6;
const SHAPE_RESUME_CLOSURE: u32 = shape_field(0, 0b10_0110);

type ApplyStub = unsafe extern "C" fn(i64, i64, *const i64) -> i64;

#[inline]
unsafe fn apply_n(clo: i64, nargs: i64, args: *const i64) -> i64 {
    let code = unsafe { *(clo as usize as *const i64) };
    let stub: ApplyStub = unsafe { std::mem::transmute(code as usize) };
    unsafe { stub(clo, nargs, args) }
}

#[inline]
unsafe fn apply1(clo: i64, arg0: i64) -> i64 {
    let argv = [arg0];
    unsafe { apply_n(clo, 1, argv.as_ptr()) }
}

#[inline]
unsafe fn apply2(clo: i64, arg0: i64, arg1: i64) -> i64 {
    let argv = [arg0, arg1];
    unsafe { apply_n(clo, 2, argv.as_ptr()) }
}

/// Stack-allocated handler evidence node linked into [`EffectState::ev_head`].
///
/// Generated code reserves 6 `i64` words (`48` bytes) on the stack frame with
/// `alloca [6 x i64]` and passes the pointer to [`cinch_ev_push`] /
/// [`cinch_ev_push_ex`] / [`cinch_ev_pop`]. Zero heap allocation per `handle`.
#[repr(C)]
pub struct EvEntry {
    pub prev: *mut EvEntry,
    pub label_hash: u64,
    pub marker: u64,
    pub vtable: i64,
    /// Bitmask of abortive operation slots (`bit s == 1` means operation slot `s`
    /// never calls `resume k` and aborts cooperatively to this prompt).
    pub abort_mask: u64,
    /// Bitmask of general capturing operation slots (`bit s == 1` means operation
    /// slot `s` captures a delimited continuation via `YIELD_CAPTURE`).
    pub capture_mask: u64,
}

const _: () = assert!(std::mem::size_of::<EvEntry>() == 48);

/// Per-fiber algebraic effect evidence and cooperative bubbling state.
#[derive(Clone, Copy)]
pub struct EffectState {
    pub ev_head: *mut EvEntry,
    pub yielding: u8,
    pub yield_marker: u64,
    pub yield_slot: u64,
    pub yield_arg: i64,
    /// Owned head of the reversed continuation chain accumulated during
    /// `YIELD_CAPTURE` bubbling (a `KIND_CTOR` node, or `0` when empty).
    pub yield_cont: i64,
    pub next_marker: u64,
}

impl EffectState {
    pub const IDLE: EffectState = EffectState {
        ev_head: std::ptr::null_mut(),
        yielding: YIELD_NONE,
        yield_marker: 0,
        yield_slot: 0,
        yield_arg: 0,
        yield_cont: 0,
        next_marker: 1,
    };
}

thread_local! {
    static EFFECTS: Cell<EffectState> = const { Cell::new(EffectState::IDLE) };
}

/// Exchange the calling thread's [`EffectState`] with `next`, returning the
/// previous state. Marked `#[inline(never)]` per the scheduler's fiber
/// migration rule (`sched.rs`).
#[inline(never)]
pub(crate) fn swap_state(next: EffectState) -> EffectState {
    EFFECTS.with(|c| c.replace(next))
}

/// Snapshot the current evidence head and yielding flag for arena $O(1)$
/// escape prompts (`escape.rs`).
#[inline(never)]
pub(crate) fn snapshot_for_escape() -> (*mut EvEntry, u8) {
    EFFECTS.with(|c| {
        let s = c.get();
        (s.ev_head, s.yielding)
    })
}

/// Restore the evidence head and yielding flag on an $O(1)$ arena escape jump.
#[inline(never)]
pub(crate) fn restore_after_escape(ev_head: *mut EvEntry, yielding: u8) {
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.ev_head = ev_head;
        s.yielding = yielding;
        if yielding == YIELD_NONE {
            s.yield_marker = 0;
            s.yield_slot = 0;
            s.yield_arg = 0;
            if s.yield_cont != 0 {
                let cont = s.yield_cont;
                s.yield_cont = 0;
                c.set(s);
                unsafe { cinch_drop(cont) };
                return;
            }
        }
        c.set(s);
    });
}

/// Push a stack-allocated [`EvEntry`] onto the fiber's evidence stack (with
/// `capture_mask = 0`) and return its unique nonzero `marker`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_push(
    entry: *mut EvEntry,
    label_hash: i64,
    vtable: i64,
    abort_mask: i64,
) -> i64 {
    unsafe { cinch_ev_push_ex(entry, label_hash, vtable, abort_mask, 0) }
}

/// Push a stack-allocated [`EvEntry`] with both `abort_mask` and
/// `capture_mask` onto the fiber's evidence stack, returning its unique
/// nonzero `marker`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_push_ex(
    entry: *mut EvEntry,
    label_hash: i64,
    vtable: i64,
    abort_mask: i64,
    capture_mask: i64,
) -> i64 {
    EFFECTS.with(|c| {
        let mut s = c.get();
        let marker = s.next_marker;
        s.next_marker = marker.wrapping_add(1).max(1);
        unsafe {
            entry.write(EvEntry {
                prev: s.ev_head,
                label_hash: label_hash as u64,
                marker,
                vtable,
                abort_mask: abort_mask as u64,
                capture_mask: capture_mask as u64,
            });
        }
        s.ev_head = entry;
        c.set(s);
        marker as i64
    })
}

/// Pop `entry` from the top of the fiber's evidence stack.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_pop(entry: *mut EvEntry) -> i64 {
    EFFECTS.with(|c| {
        let mut s = c.get();
        if s.ev_head != entry {
            crate::abi::panic_exit(b"compiler bug: effect evidence frame popped out of order");
        }
        s.ev_head = unsafe { (*entry).prev };
        c.set(s);
    });
    0
}

/// Look up the innermost [`EvEntry`] matching `label_hash`.
///
/// Well-typed programs always have an enclosing handler on the evidence stack;
/// reaching the end without a match is a compiler bug trap.
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_lookup(label_hash: i64) -> *mut EvEntry {
    let want = label_hash as u64;
    EFFECTS.with(|c| {
        let mut cur = c.get().ev_head;
        while !cur.is_null() {
            let entry = unsafe { &*cur };
            if entry.label_hash == want {
                return cur;
            }
            cur = entry.prev;
        }
        crate::abi::panic_exit(b"compiler bug: unhandled effect operation reached evidence lookup");
    })
}

/// Read the handler vtable word from `entry`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_entry_vtable(entry: *mut EvEntry) -> i64 {
    unsafe { (*entry).vtable }
}

/// Read slot `slot` (0 = return, 1.. = operations) from `entry`'s handler
/// tuple block and retain (+1 RC) the closure word for the caller.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_vtable_slot(entry: *mut EvEntry, slot: i64) -> i64 {
    let vtable = unsafe { (*entry).vtable };
    if vtable == 0 || slot < 0 {
        crate::abi::panic_exit(b"compiler bug: invalid handler vtable slot lookup");
    }
    let clo = unsafe { (vtable as usize as *const i64).add(slot as usize).read() };
    unsafe { cinch_dup(clo) };
    clo
}

/// Read the unique prompt marker from `entry`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_entry_marker(entry: *mut EvEntry) -> i64 {
    unsafe { (*entry).marker as i64 }
}

/// Return `1` if operation `slot` on `entry` is abortive, `0` otherwise.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_entry_slot_aborts(entry: *mut EvEntry, slot: i64) -> i64 {
    let mask = unsafe { (*entry).abort_mask };
    if slot >= 0 && (slot as u32) < 64 && ((mask >> (slot as u32)) & 1) != 0 {
        1
    } else {
        0
    }
}

/// Return the dispatch mode of operation `slot` on `entry`:
/// `0` = tail-resumptive, `1` = abortive, `2` = general capture.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_entry_slot_mode(entry: *mut EvEntry, slot: i64) -> i64 {
    if slot < 0 || (slot as u32) >= 64 {
        return SLOT_TAIL;
    }
    let bit = 1u64 << (slot as u32);
    let e = unsafe { &*entry };
    if (e.abort_mask & bit) != 0 {
        SLOT_ABORT
    } else if (e.capture_mask & bit) != 0 {
        SLOT_CAPTURE
    } else {
        SLOT_TAIL
    }
}

/// Begin cooperative abort bubbling toward `marker` with operation `slot` and
/// owned payload word `arg`. Returns `0` (ignored by callers when yielding).
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_abort(marker: i64, slot: i64, arg: i64) -> i64 {
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.yielding = YIELD_ABORT;
        s.yield_marker = marker as u64;
        s.yield_slot = slot as u64;
        s.yield_arg = arg;
        s.yield_cont = 0;
        c.set(s);
    });
    0
}

/// Begin cooperative continuation capture toward `marker` with operation `slot`
/// and owned payload word `arg`. Returns `0`.
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_capture(marker: i64, slot: i64, arg: i64) -> i64 {
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.yielding = YIELD_CAPTURE;
        s.yield_marker = marker as u64;
        s.yield_slot = slot as u64;
        s.yield_arg = arg;
        s.yield_cont = 0;
        c.set(s);
    });
    0
}

/// Return the current yield state: `0` = not yielding, `1` = aborting,
/// `2` = capturing a continuation.
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_is_yielding() -> i64 {
    EFFECTS.with(|c| c.get().yielding as i64)
}

/// Return `1` iff an active yield is bubbling specifically to `marker`, else `0`.
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_is_caught(marker: i64) -> i64 {
    EFFECTS.with(|c| {
        let s = c.get();
        i64::from(s.yielding != YIELD_NONE && s.yield_marker == marker as u64)
    })
}

/// Read the caught yield's operation slot (1-based).
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_yield_slot() -> i64 {
    EFFECTS.with(|c| c.get().yield_slot as i64)
}

/// Consume the caught yield's owned payload word transferred from the
/// performing call site. Also clears `yielding`/`marker`/`slot` when not
/// already cleared by [`cinch_ev_take_yield_cont`].
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_take_yield_arg() -> i64 {
    EFFECTS.with(|c| {
        let mut s = c.get();
        let arg = s.yield_arg;
        s.yielding = YIELD_NONE;
        s.yield_marker = 0;
        s.yield_slot = 0;
        s.yield_arg = 0;
        c.set(s);
        arg
    })
}

/// Reverse a uniquely-owned (`rc == 1`) singly-linked continuation chain
/// in-place, returning the head in forward execution order.
unsafe fn reverse_cont_chain(mut head: i64) -> i64 {
    let mut prev: i64 = 0;
    while head != 0 {
        let p = head as usize as *mut i64;
        let h = unsafe { block::read_header(p.cast::<u8>()) };
        let tag = block::shape_field_tag(block::layout(h));
        let next_idx = if tag == CONT_TAG_REHANDLE { 6 } else { 1 };
        let next = unsafe { p.add(next_idx).read() };
        unsafe { p.add(next_idx).write(prev) };
        prev = head;
        head = next;
    }
    prev
}

/// Append a 1-arg `KIND_CLOSURE` frame continuation `frame_clo` (taking
/// ownership) onto the currently capturing `yield_cont`.
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_yield_extend(frame_clo: i64) -> i64 {
    let prev = EFFECTS.with(|c| c.get().yield_cont);
    let node = unsafe { allocate_ctor(16, SHAPE_CONT_FRAME, false) }.cast::<i64>();
    unsafe {
        node.add(0).write(frame_clo);
        node.add(1).write(prev);
    }
    let word = node as usize as i64;
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.yield_cont = word;
        c.set(s);
    });
    0
}

/// Splice an owned forward continuation sub-chain `sub_fwd` onto the currently
/// capturing `yield_cont` (used when a resumed chain yields again mid-flight).
unsafe fn yield_extend_chain(sub_fwd: i64) {
    if sub_fwd == 0 {
        return;
    }
    let prev = EFFECTS.with(|c| c.get().yield_cont);
    let node = unsafe { allocate_ctor(16, SHAPE_CONT_CHAIN, false) }.cast::<i64>();
    unsafe {
        node.add(0).write(sub_fwd);
        node.add(1).write(prev);
    }
    let word = node as usize as i64;
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.yield_cont = word;
        c.set(s);
    });
}

/// Wrap the currently accumulated `yield_cont` inside a `CONT_TAG_REHANDLE`
/// frame for an intervening handler whose `marker != yield_marker`, so that
/// resuming the outer continuation re-installs this inner handler around the
/// captured prefix.
///
/// Borrows `vtable` and `dispatch_clo` (retaining +1 RC for the stored node).
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_yield_rehandle(
    label_hash: i64,
    vtable: i64,
    dispatch_clo: i64,
    abort_mask: i64,
    capture_mask: i64,
) -> i64 {
    let rev = EFFECTS.with(|c| {
        let mut s = c.get();
        let prev = s.yield_cont;
        s.yield_cont = 0;
        c.set(s);
        prev
    });
    let subcont_fwd = unsafe { reverse_cont_chain(rev) };
    unsafe {
        cinch_dup(vtable);
        cinch_dup(dispatch_clo);
    }
    let node = unsafe { allocate_ctor(7 * 8, SHAPE_CONT_REHANDLE, false) }.cast::<i64>();
    unsafe {
        node.add(0).write(label_hash);
        node.add(1).write(vtable);
        node.add(2).write(dispatch_clo);
        node.add(3).write(abort_mask);
        node.add(4).write(capture_mask);
        node.add(5).write(subcont_fwd);
        node.add(6).write(0);
    }
    let word = node as usize as i64;
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.yield_cont = word;
        c.set(s);
    });
    0
}

/// Allocate a 1-arg `KIND_CLOSURE` whose apply stub is [`cinch_ev_resume_apply`]
/// holding owned references to `vtable`, `dispatch_clo`, and `fwd_chain`.
unsafe fn make_resume_closure(
    label_hash: i64,
    vtable: i64,
    dispatch_clo: i64,
    abort_mask: i64,
    capture_mask: i64,
    fwd_chain: i64,
) -> i64 {
    let total_words = CLOSURE_PREFIX_WORDS as usize + RESUME_SAVED_WORDS;
    let p = unsafe { allocate_shaped(total_words * 8, KIND_CLOSURE, SHAPE_RESUME_CLOSURE, false) }
        .cast::<i64>();
    unsafe {
        p.add(0).write(cinch_ev_resume_apply as *const () as usize as i64);
        p.add(1).write(1); // arity = 1
        p.add(2).write(RESUME_SAVED_WORDS as i64);
        p.add(3).write(label_hash);
        p.add(4).write(vtable);
        p.add(5).write(dispatch_clo);
        p.add(6).write(abort_mask);
        p.add(7).write(capture_mask);
        p.add(8).write(fwd_chain);
    }
    p as usize as i64
}

/// Consume the captured `yield_cont` at a catching handler prompt, clear
/// `yielding`/`yield_marker`/`yield_slot` (leaving `yield_arg` intact for
/// [`cinch_ev_take_yield_arg`]), and return an owned 1-arg `KIND_CLOSURE`
/// representing the deep-handled delimited continuation `k`.
///
/// Borrows `vtable` and `dispatch_clo` (retaining +1 RC inside `k`).
#[inline(never)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_take_yield_cont(
    label_hash: i64,
    vtable: i64,
    dispatch_clo: i64,
    abort_mask: i64,
    capture_mask: i64,
) -> i64 {
    let rev = EFFECTS.with(|c| {
        let mut s = c.get();
        let prev = s.yield_cont;
        s.yield_cont = 0;
        s.yielding = YIELD_NONE;
        s.yield_marker = 0;
        s.yield_slot = 0;
        c.set(s);
        prev
    });
    let fwd_chain = unsafe { reverse_cont_chain(rev) };
    unsafe {
        cinch_dup(vtable);
        cinch_dup(dispatch_clo);
        make_resume_closure(
            label_hash,
            vtable,
            dispatch_clo,
            abort_mask,
            capture_mask,
            fwd_chain,
        )
    }
}

/// Clear `yielding`/`yield_marker`/`yield_slot` while leaving `yield_arg`
/// ready for `dispatch_clo` to read via [`cinch_ev_take_yield_arg`].
fn clear_yielding_keep_arg() {
    EFFECTS.with(|c| {
        let mut s = c.get();
        s.yielding = YIELD_NONE;
        s.yield_marker = 0;
        s.yield_slot = 0;
        c.set(s);
    });
}

/// Execute an owned forward continuation chain `fwd_chain` starting with owned
/// value `cur`. Consumes `fwd_chain` and `cur`.
unsafe fn run_cont_chain(fwd_chain: i64, mut cur: i64) -> i64 {
    let mut stack: Vec<i64> = Vec::new();
    if fwd_chain != 0 {
        stack.push(fwd_chain);
    }
    while let Some(node) = stack.pop() {
        let p = node as usize as *const i64;
        let h = unsafe { block::read_header(p.cast::<u8>()) };
        let tag = block::shape_field_tag(block::layout(h));
        match tag {
            CONT_TAG_FRAME => {
                let clo = unsafe { p.add(0).read() };
                let next = unsafe { p.add(1).read() };
                unsafe {
                    cinch_dup(clo);
                    if next != 0 {
                        cinch_dup(next);
                        stack.push(next);
                    }
                    cinch_drop(node);
                }
                cur = unsafe { apply1(clo, cur) };
            }
            CONT_TAG_CHAIN => {
                let sub = unsafe { p.add(0).read() };
                let next = unsafe { p.add(1).read() };
                unsafe {
                    if next != 0 {
                        cinch_dup(next);
                        stack.push(next);
                    }
                    if sub != 0 {
                        cinch_dup(sub);
                        stack.push(sub);
                    }
                    cinch_drop(node);
                }
                continue;
            }
            CONT_TAG_REHANDLE => {
                let lh = unsafe { p.add(0).read() };
                let vt = unsafe { p.add(1).read() };
                let dc = unsafe { p.add(2).read() };
                let am = unsafe { p.add(3).read() };
                let cm = unsafe { p.add(4).read() };
                let sub = unsafe { p.add(5).read() };
                let next = unsafe { p.add(6).read() };
                unsafe {
                    cinch_dup(vt);
                    cinch_dup(dc);
                    if sub != 0 {
                        cinch_dup(sub);
                    }
                    if next != 0 {
                        cinch_dup(next);
                        stack.push(next);
                    }
                    cinch_drop(node);
                }
                cur = unsafe { run_under_handler(lh, vt, dc, am, cm, sub, cur) };
            }
            _ => crate::abi::panic_exit(b"compiler bug: corrupt continuation chain node"),
        }
        let y = cinch_ev_is_yielding();
        if y != YIELD_NONE as i64 {
            if y == YIELD_CAPTURE as i64 {
                while let Some(rem) = stack.pop() {
                    unsafe { yield_extend_chain(rem) };
                }
            } else {
                while let Some(rem) = stack.pop() {
                    unsafe { cinch_drop(rem) };
                }
            }
            return 0;
        }
    }
    cur
}

/// Push a fresh handler prompt, run `fwd_chain` starting with `val`, pop the
/// prompt, and run the return clause / caught dispatch / outer rehandle.
/// Takes ownership of `vtable`, `dispatch_clo`, `fwd_chain`, and `val`.
unsafe fn run_under_handler(
    label_hash: i64,
    vtable: i64,
    dispatch_clo: i64,
    abort_mask: i64,
    capture_mask: i64,
    fwd_chain: i64,
    val: i64,
) -> i64 {
    let mut entry = MaybeUninit::<EvEntry>::uninit();
    let marker = unsafe {
        cinch_ev_push_ex(
            entry.as_mut_ptr(),
            label_hash,
            vtable,
            abort_mask,
            capture_mask,
        )
    };
    let res = unsafe { run_cont_chain(fwd_chain, val) };
    unsafe { cinch_ev_pop(entry.as_mut_ptr()) };
    let y = cinch_ev_is_yielding();
    if y == YIELD_NONE as i64 {
        if vtable != 0 {
            let ret_clo = unsafe { *(vtable as usize as *const i64) };
            unsafe {
                cinch_dup(ret_clo);
                cinch_drop(vtable);
                cinch_drop(dispatch_clo);
                apply1(ret_clo, res)
            }
        } else {
            // Fast-path `Effect.Throw.catch` rehandle: `dispatch_clo` handles
            // slot 0 (`Ok`) and slot 1 (`Err`).
            unsafe { apply2(dispatch_clo, 0, res) }
        }
    } else if cinch_ev_is_caught(marker) != 0 {
        let slot = cinch_ev_yield_slot();
        let k = if y == YIELD_CAPTURE as i64 {
            unsafe {
                cinch_ev_take_yield_cont(
                    label_hash,
                    vtable,
                    dispatch_clo,
                    abort_mask,
                    capture_mask,
                )
            }
        } else {
            clear_yielding_keep_arg();
            cinch_ev_id_closure()
        };
        unsafe {
            cinch_drop(vtable);
            apply2(dispatch_clo, slot, k)
        }
    } else {
        if y == YIELD_CAPTURE as i64 {
            unsafe {
                cinch_ev_yield_rehandle(
                    label_hash,
                    vtable,
                    dispatch_clo,
                    abort_mask,
                    capture_mask,
                )
            };
        }
        unsafe {
            cinch_drop(vtable);
            cinch_drop(dispatch_clo);
        }
        0
    }
}

/// Apply stub for captured delimited continuation closures created by
/// [`cinch_ev_take_yield_cont`]. Follows Cinch's closure apply-stub ABI:
/// consumes `self_clo` and `args[0..nargs]`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_resume_apply(
    self_clo: i64,
    nargs: i64,
    args: *const i64,
) -> i64 {
    if nargs <= 0 || args.is_null() {
        return self_clo;
    }
    let p = self_clo as usize as *const i64;
    let label_hash = unsafe { p.add(3).read() };
    let vtable = unsafe { p.add(4).read() };
    let dispatch_clo = unsafe { p.add(5).read() };
    let abort_mask = unsafe { p.add(6).read() };
    let capture_mask = unsafe { p.add(7).read() };
    let fwd_chain = unsafe { p.add(8).read() };
    unsafe {
        cinch_dup(vtable);
        cinch_dup(dispatch_clo);
        if fwd_chain != 0 {
            cinch_dup(fwd_chain);
        }
        cinch_drop(self_clo);
    }
    let arg0 = unsafe { *args };
    let res = unsafe {
        run_under_handler(
            label_hash,
            vtable,
            dispatch_clo,
            abort_mask,
            capture_mask,
            fwd_chain,
            arg0,
        )
    };
    if nargs > 1 && cinch_ev_is_yielding() == YIELD_NONE as i64 {
        unsafe { apply_n(res, nargs - 1, args.add(1)) }
    } else {
        res
    }
}

/// Immortal identity continuation stub used by cross-call tail-resumptive and
/// abortive handlers. Follows Cinch's closure apply-stub ABI:
/// `extern "C" fn(self_ptr: i64, nargs: i64, args: *const i64) -> i64`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_ev_id_apply(_self: i64, nargs: i64, args: *const i64) -> i64 {
    if nargs < 1 || args.is_null() {
        return 0;
    }
    unsafe { *args }
}

/// Layout of an immortal 1-arg static closure block for [`cinch_ev_id_apply`]:
/// header word (`RC_IMMORTAL`, `KIND_CLOSURE`, layout `0`) followed by
/// `[stub_ptr, arity=1, nenv=0]`.
#[repr(C, align(8))]
struct IdClosureBlock {
    header: u64,
    stub: usize,
    arity: i64,
    nenv: i64,
}

static mut ID_CLOSURE: IdClosureBlock = IdClosureBlock {
    header: crate::block::header(crate::block::RC_IMMORTAL, crate::block::KIND_CLOSURE, 0),
    stub: 0,
    arity: 1,
    nenv: 0,
};

/// Return the immortal 1-argument identity closure word `(\x -> x)`.
/// Safe for `cinch_dup`/`cinch_drop` (immortal RC = 0) and `__apply`.
#[inline(never)]
#[unsafe(no_mangle)]
pub extern "C" fn cinch_ev_id_closure() -> i64 {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe {
        ID_CLOSURE.stub = cinch_ev_id_apply as *const () as usize;
    });
    let payload = unsafe { (&raw const ID_CLOSURE.stub).cast::<u8>() };
    payload as usize as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn make_test_closure(
        stub: ApplyStub,
        arity: i64,
        saved: &[i64],
        counted_mask: u64,
    ) -> i64 {
        let total_words = CLOSURE_PREFIX_WORDS as usize + saved.len();
        let p = unsafe {
            allocate_shaped(
                total_words * 8,
                KIND_CLOSURE,
                shape_field(0, counted_mask),
                false,
            )
        }
        .cast::<i64>();
        unsafe {
            p.add(0).write(stub as *const () as usize as i64);
            p.add(1).write(arity);
            p.add(2).write(saved.len() as i64);
            for (i, &w) in saved.iter().enumerate() {
                p.add(3 + i).write(w);
            }
        }
        p as usize as i64
    }

    /// Closure `(\x -> x + saved[0])`, consumes `self_clo`.
    unsafe extern "C" fn add_k_apply(self_clo: i64, _nargs: i64, args: *const i64) -> i64 {
        let k = unsafe { *(self_clo as usize as *const i64).add(3) };
        let x = unsafe { *args };
        unsafe { cinch_drop(self_clo) };
        x + k
    }

    /// Closure `(\x -> x * saved[0])`, consumes `self_clo`.
    unsafe extern "C" fn mul_k_apply(self_clo: i64, _nargs: i64, args: *const i64) -> i64 {
        let k = unsafe { *(self_clo as usize as *const i64).add(3) };
        let x = unsafe { *args };
        unsafe { cinch_drop(self_clo) };
        x * k
    }

    /// Closure `(\x -> x + 1)` that holds an owned counted `saved[0]` block.
    unsafe extern "C" fn add_with_boxed_apply(
        self_clo: i64,
        _nargs: i64,
        args: *const i64,
    ) -> i64 {
        let boxed = unsafe { *(self_clo as usize as *const i64).add(3) };
        let v = unsafe { crate::abi::cinch_int_to_i64(boxed) };
        let x = unsafe { *args };
        unsafe { cinch_drop(self_clo) };
        x + (v & 0xff)
    }

    /// Return clause `(\x -> x * 2)`.
    unsafe extern "C" fn ret_double_apply(self_clo: i64, _nargs: i64, args: *const i64) -> i64 {
        let x = unsafe { *args };
        unsafe { cinch_drop(self_clo) };
        x * 2
    }

    /// Multi-shot Amb dispatch: calls `k(1) + k(2)` for slot 1.
    unsafe extern "C" fn amb_dispatch_apply(
        self_clo: i64,
        _nargs: i64,
        args: *const i64,
    ) -> i64 {
        let _slot = unsafe { *args };
        let k = unsafe { *args.add(1) };
        let _arg = cinch_ev_take_yield_arg();
        unsafe { cinch_drop(self_clo) };
        unsafe { cinch_dup(k) };
        let a = unsafe { apply1(k, 1) };
        let b = unsafe { apply1(k, 2) };
        a + b
    }

    /// Frame that re-yields to label `777` (Amb) with `arg = x`, then adds `x`
    /// to the second resumed value.
    unsafe extern "C" fn reyield_frame_apply(
        self_clo: i64,
        _nargs: i64,
        args: *const i64,
    ) -> i64 {
        let x = unsafe { *args };
        unsafe { cinch_drop(self_clo) };
        let entry = cinch_ev_lookup(777);
        let marker = unsafe { cinch_ev_entry_marker(entry) };
        cinch_ev_capture(marker, 1, x);
        let k_after = unsafe { make_test_closure(add_k_apply, 1, &[x * 10], 0) };
        unsafe { cinch_ev_yield_extend(k_after) };
        0
    }

    #[test]
    fn evidence_push_lookup_abort_catch_and_pop() {
        let mut e1 = MaybeUninit::<EvEntry>::uninit();
        let mut e2 = MaybeUninit::<EvEntry>::uninit();
        let m1 = unsafe { cinch_ev_push(e1.as_mut_ptr(), 111, 0x1000, 0b10) };
        let m2 = unsafe { cinch_ev_push_ex(e2.as_mut_ptr(), 222, 0x2000, 0, 0b10) };
        assert_ne!(m1, m2);
        let found1 = cinch_ev_lookup(111);
        let found2 = cinch_ev_lookup(222);
        assert_eq!(unsafe { cinch_ev_entry_vtable(found1) }, 0x1000);
        assert_eq!(unsafe { cinch_ev_entry_slot_aborts(found1, 1) }, 1);
        assert_eq!(unsafe { cinch_ev_entry_slot_mode(found1, 1) }, SLOT_ABORT);
        assert_eq!(unsafe { cinch_ev_entry_vtable(found2) }, 0x2000);
        assert_eq!(unsafe { cinch_ev_entry_slot_aborts(found2, 1) }, 0);
        assert_eq!(unsafe { cinch_ev_entry_slot_mode(found2, 1) }, SLOT_CAPTURE);
        assert_eq!(unsafe { cinch_ev_entry_slot_mode(found2, 2) }, SLOT_TAIL);
        assert_eq!(cinch_ev_is_yielding(), 0);
        cinch_ev_abort(m1, 1, 42);
        assert_eq!(cinch_ev_is_yielding(), YIELD_ABORT as i64);
        assert_eq!(cinch_ev_is_caught(m2), 0);
        assert_eq!(cinch_ev_is_caught(m1), 1);
        assert_eq!(cinch_ev_yield_slot(), 1);
        assert_eq!(cinch_ev_take_yield_arg(), 42);
        assert_eq!(cinch_ev_is_yielding(), 0);
        unsafe { cinch_ev_pop(e2.as_mut_ptr()) };
        unsafe { cinch_ev_pop(e1.as_mut_ptr()) };
        assert_eq!(snapshot_for_escape().0, std::ptr::null_mut());
    }

    #[test]
    fn id_closure_is_immortal_and_returns_first_arg() {
        let clo = cinch_ev_id_closure();
        assert_ne!(clo, 0);
        let h = unsafe { block::read_header(clo as usize as *const u8) };
        assert_eq!(block::rc(h), block::RC_IMMORTAL);
        let args = [99i64];
        assert_eq!(unsafe { apply_n(clo, 1, args.as_ptr()) }, 99);
    }

    #[test]
    fn capture_multishot_and_drop_release_cleanly() {
        let _heavy = crate::heap::TEST_HEAVY.lock().unwrap_or_else(|e| e.into_inner());
        let before = crate::heap::live_blocks();

        unsafe {
            // Handler vtable: 1-slot tuple `[ret_double_clo]`.
            let ret_clo = make_test_closure(ret_double_apply, 1, &[], 0);
            let vtable = allocate_ctor(8, shape_field(0, 0b1), false).cast::<i64>();
            vtable.write(ret_clo);
            let vtable_w = vtable as usize as i64;
            let dispatch = make_test_closure(amb_dispatch_apply, 2, &[], 0);

            // Simulate capture of 2 frames: f1 (\x -> x + (boxed & 0xff)), f2 (\y -> y * 3).
            let boxed = crate::abi::cinch_int_from_i64(i64::MIN); // boxed heap Int, low byte 0
            let f1 = make_test_closure(add_with_boxed_apply, 1, &[boxed], 0b1);
            let f2 = make_test_closure(mul_k_apply, 1, &[3], 0);

            cinch_ev_capture(99, 1, 0);
            cinch_ev_yield_extend(f1);
            cinch_ev_yield_extend(f2);

            let k = cinch_ev_take_yield_cont(555, vtable_w, dispatch, 0, 0b10);
            let _ = cinch_ev_take_yield_arg();
            assert_eq!(cinch_ev_is_yielding(), 0);

            // Multi-shot: call k twice:
            // k(10) = ((10 + 0) * 3) * 2 = 60
            // k(5)  = ((5 + 0) * 3) * 2 = 30
            cinch_dup(k);
            let r1 = apply1(k, 10);
            let r2 = apply1(k, 5);
            assert_eq!(r1, 60);
            assert_eq!(r2, 30);

            // 0-shot drop: capture another chain with a heap Int and drop k without calling it.
            let boxed2 = crate::abi::cinch_int_from_i64(i64::MIN);
            let f3 = make_test_closure(add_with_boxed_apply, 1, &[boxed2], 0b1);
            cinch_ev_capture(100, 1, 0);
            cinch_ev_yield_extend(f3);
            let k_dropped = cinch_ev_take_yield_cont(555, vtable_w, dispatch, 0, 0b10);
            let _ = cinch_ev_take_yield_arg();
            cinch_drop(k_dropped);

            cinch_drop(vtable_w);
            cinch_drop(dispatch);
        }

        assert_eq!(crate::heap::live_blocks(), before, "zero bytes leaked across multi-shot & 0-shot");
    }

    #[test]
    fn multishot_reyield_and_nested_rehandle() {
        let _heavy = crate::heap::TEST_HEAVY.lock().unwrap_or_else(|e| e.into_inner());
        let before = crate::heap::live_blocks();

        unsafe {
            // Outer Amb handler (label 777): return x -> x * 2; op 1 -> k(1) + k(2).
            let ret_outer = make_test_closure(ret_double_apply, 1, &[], 0);
            let vt_outer = allocate_ctor(8, shape_field(0, 0b1), false).cast::<i64>();
            vt_outer.write(ret_outer);
            let vt_outer_w = vt_outer as usize as i64;
            let disp_outer = make_test_closure(amb_dispatch_apply, 2, &[], 0);

            // Inner handler (label 888): return x -> x + 100.
            let ret_inner = make_test_closure(add_k_apply, 1, &[100], 0);
            let vt_inner = allocate_ctor(8, shape_field(0, 0b1), false).cast::<i64>();
            vt_inner.write(ret_inner);
            let vt_inner_w = vt_inner as usize as i64;
            let disp_inner = make_test_closure(amb_dispatch_apply, 2, &[], 0);

            // First yield inside inner handler:
            // Inner body: let x = amb1() in let y = amb2() in x*10 + y
            // Inner return adds +100, then outer frame multiplies *1 (none), outer return *2.
            // Expected branches (x in {1,2}, y in {1,2}):
            // (1,1): ((10+1)+100)*2 = 222
            // (1,2): ((10+2)+100)*2 = 224
            // (2,1): ((20+1)+100)*2 = 242
            // (2,2): ((20+2)+100)*2 = 244
            // Sum = 932.
            let f_reyield = make_test_closure(reyield_frame_apply, 1, &[], 0);
            cinch_ev_capture(1, 1, 0);
            cinch_ev_yield_extend(f_reyield);
            // Passing through inner handler 888:
            cinch_ev_yield_rehandle(888, vt_inner_w, disp_inner, 0, 0);

            // Outer handler 777 catches:
            let k = cinch_ev_take_yield_cont(777, vt_outer_w, disp_outer, 0, 0b10);
            let _ = cinch_ev_take_yield_arg();
            cinch_dup(disp_outer);
            let total = apply2(disp_outer, 1, k);
            assert_eq!(total, 932);

            cinch_drop(vt_outer_w);
            cinch_drop(disp_outer);
            cinch_drop(vt_inner_w);
            cinch_drop(disp_inner);
        }

        assert_eq!(crate::heap::live_blocks(), before, "zero bytes leaked across re-yield & rehandle");
    }
}

