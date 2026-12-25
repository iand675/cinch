//! High-level structured concurrency and blocking-discharge primitives
//! (`with-background`, `timeout`, `race`, `run-blocking-with-cancel`,
//! `run-blocking-or-abandon`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::park::Parker;
use crate::task::{apply_closure, current_task, current_task_canceled, TaskState};

const UNIT_WORD: i64 = 0;

#[inline]
unsafe fn drop_if_reclaiming(word: i64) {
    if crate::rc::reclaiming() {
        unsafe { crate::rc::cinch_drop(word) };
    }
}

#[inline]
unsafe fn mark_mt_if_reclaiming(word: i64) {
    if crate::rc::reclaiming() {
        unsafe {
            crate::rc::cinch_mark_mt(word);
            crate::arena::mark_mt_all_active();
        }
    }
}

struct BgInner {
    done: bool,
    waiter: Option<Parker>,
}

struct BgSlot {
    inner: Mutex<BgInner>,
}

/// `with-background bg fg`: run `bg` as a cancellable background task while
/// `fg` executes on the current task, then request cancellation of `bg` and
/// wait for its cleanup acknowledgment before returning `fg`'s result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_with_background(bg: i64, fg: i64) -> i64 {
    unsafe { mark_mt_if_reclaiming(bg) };
    let bg_task = Arc::new(TaskState::new("cinch.background"));
    let slot = Arc::new(BgSlot {
        inner: Mutex::new(BgInner {
            done: false,
            waiter: None,
        }),
    });
    let slot_bg = Arc::clone(&slot);
    crate::sched::spawn(
        Arc::clone(&bg_task),
        Box::new(move || {
            crate::otel::resume("cinch.task.start");
            let _ = unsafe { apply_closure(bg, UNIT_WORD) };
            crate::otel::finish(false);
            let waiter = {
                let mut g = slot_bg.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.done = true;
                g.waiter.take()
            };
            if let Some(p) = waiter {
                p.unpark();
            }
        }),
    );
    let fg_val = unsafe { apply_closure(fg, UNIT_WORD) };
    bg_task.request_cancel();
    loop {
        let me = crate::park::current();
        {
            let mut g = slot.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.done {
                break;
            }
            g.waiter = Some(me);
        }
        crate::park::park_for("background");
    }
    fg_val
}

struct TimeoutInner {
    done: bool,
    result: i64,
    waiter: Option<Parker>,
}

struct TimeoutSlot {
    inner: Mutex<TimeoutInner>,
}

/// `timeout millis body`: run `body` in a child task up to `millis` ms.
/// Returns `1` and writes the result to `out` if `body` finishes before
/// timeout/cancellation; returns `0` (cancelling `body` and awaiting cleanup,
/// then dropping any completed result) otherwise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_timeout(millis: i64, body: i64, out: *mut i64) -> i64 {
    if current_task_canceled() {
        unsafe { drop_if_reclaiming(body) };
        return 0;
    }
    unsafe { mark_mt_if_reclaiming(body) };
    let dur = Duration::from_millis(millis.max(0) as u64);
    let deadline = Instant::now().checked_add(dur);
    let child = Arc::new(TaskState::new("cinch.timeout"));
    let slot = Arc::new(TimeoutSlot {
        inner: Mutex::new(TimeoutInner {
            done: false,
            result: 0,
            waiter: None,
        }),
    });
    let slot_child = Arc::clone(&slot);
    crate::sched::spawn(
        Arc::clone(&child),
        Box::new(move || {
            crate::otel::resume("cinch.task.start");
            let val = unsafe { apply_closure(body, UNIT_WORD) };
            crate::otel::finish(false);
            let waiter = {
                let mut g = slot_child.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.result = val;
                g.done = true;
                g.waiter.take()
            };
            if let Some(p) = waiter {
                p.unpark();
            }
        }),
    );

    let mut timed_out_or_canceled = false;
    let result = loop {
        let me = crate::park::current();
        let wait_dur = {
            let mut g = slot.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.done {
                break g.result;
            }
            if !timed_out_or_canceled
                && (current_task_canceled() || deadline.is_some_and(|dl| Instant::now() >= dl))
            {
                timed_out_or_canceled = true;
                child.request_cancel();
            }
            g.waiter = Some(me);
            if timed_out_or_canceled {
                None
            } else {
                deadline.map(|dl| dl.saturating_duration_since(Instant::now()))
            }
        };
        match wait_dur {
            Some(d) if !d.is_zero() => crate::park::park_timeout_for("timeout", d),
            Some(_) => {}
            None => crate::park::park_for("timeout"),
        }
    };

    if !timed_out_or_canceled {
        unsafe { *out = result };
        1
    } else {
        unsafe { drop_if_reclaiming(result) };
        0
    }
}

struct RaceInner {
    winner: Option<usize>,
    winner_val: i64,
    loser_val: i64,
    done: u8,
    waiter: Option<Parker>,
}

struct RaceState {
    tasks: [Arc<TaskState>; 2],
    inner: Mutex<RaceInner>,
}

/// `race left right`: run both branches concurrently, cancel the loser as
/// soon as the winner finishes, wait for the loser's cleanup acknowledgment,
/// drop the loser's result, and return the winner's result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_race(left: i64, right: i64) -> i64 {
    unsafe {
        mark_mt_if_reclaiming(left);
        mark_mt_if_reclaiming(right);
    }
    let tasks = [Arc::new(TaskState::new("cinch.race")), Arc::new(TaskState::new("cinch.race"))];
    if current_task_canceled() {
        tasks[0].request_cancel();
        tasks[1].request_cancel();
    }
    let state = Arc::new(RaceState {
        tasks: [Arc::clone(&tasks[0]), Arc::clone(&tasks[1])],
        inner: Mutex::new(RaceInner {
            winner: None,
            winner_val: 0,
            loser_val: 0,
            done: 0,
            waiter: None,
        }),
    });

    for (idx, body) in [(0usize, left), (1usize, right)] {
        let st = Arc::clone(&state);
        crate::sched::spawn(
            Arc::clone(&tasks[idx]),
            Box::new(move || {
                crate::otel::resume("cinch.task.start");
                let val = unsafe { apply_closure(body, UNIT_WORD) };
                crate::otel::finish(false);
                let (other_to_cancel, waiter) = {
                    let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let other = if g.winner.is_none() {
                        g.winner = Some(idx);
                        g.winner_val = val;
                        Some(Arc::clone(&st.tasks[1 - idx]))
                    } else {
                        g.loser_val = val;
                        None
                    };
                    g.done += 1;
                    let w = if g.done == 2 { g.waiter.take() } else { None };
                    (other, w)
                };
                if let Some(other) = other_to_cancel {
                    other.request_cancel();
                }
                if let Some(w) = waiter {
                    w.unpark();
                }
            }),
        );
    }

    let mut forwarded_cancel = false;
    let (winner_val, loser_val) = loop {
        let me = crate::park::current();
        {
            let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.done == 2 {
                break (g.winner_val, g.loser_val);
            }
            if !forwarded_cancel && current_task_canceled() {
                forwarded_cancel = true;
                state.tasks[0].request_cancel();
                state.tasks[1].request_cancel();
            }
            g.waiter = Some(me);
        }
        crate::park::park_for("race");
    };
    unsafe { drop_if_reclaiming(loser_val) };
    winner_val
}

enum HookState {
    Pending,
    Triggered(Option<JoinHandle<()>>),
}

struct HookSlot {
    state: Mutex<HookState>,
    cv: Condvar,
}

struct WorkInner {
    done: bool,
    result: i64,
    waiter: Option<Parker>,
}

struct WorkSlot {
    inner: Mutex<WorkInner>,
}

/// `run-blocking-with-cancel cancel_hook work`: register a one-shot
/// cancellation hook that invokes `cancel_hook` on a dedicated guarded OS
/// thread if the current task is cancelled, execute `work` on a dedicated
/// guarded OS worker thread while parking the calling fiber so scheduler/helper
/// threads never block on `CINCH_THREADS=1`, and wait for both `work` and any
/// triggered hook thread to join before returning `work`'s result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_run_blocking_with_cancel(cancel_hook: i64, work: i64) -> i64 {
    unsafe {
        mark_mt_if_reclaiming(cancel_hook);
        mark_mt_if_reclaiming(work);
    }
    crate::small::disable_fast_sole();
    let task = current_task();
    let slot = Arc::new(HookSlot {
        state: Mutex::new(HookState::Pending),
        cv: Condvar::new(),
    });
    let fired = Arc::new(AtomicBool::new(false));
    let reg_id = if let Some(ref t) = task {
        let slot_fire = Arc::clone(&slot);
        let fired_flag = Arc::clone(&fired);
        let fire: Box<dyn FnOnce() + Send> = Box::new(move || {
            if fired_flag.swap(true, Ordering::SeqCst) {
                return;
            }
            crate::small::disable_fast_sole();
            let jh = std::thread::Builder::new()
                .stack_size(crate::task::TASK_STACK_BYTES)
                .spawn(move || {
                    crate::stack::guarded(|| {
                        let _ = unsafe { apply_closure(cancel_hook, UNIT_WORD) };
                    });
                })
                .unwrap_or_else(|e| crate::stack::spawn_refused(&e));
            {
                let mut g = slot_fire.state.lock().unwrap_or_else(|e| e.into_inner());
                *g = HookState::Triggered(Some(jh));
            }
            slot_fire.cv.notify_all();
        });
        match t.register_cancel_hook(fire) {
            Ok(id) => Some(id),
            Err(fire) => {
                fire();
                None
            }
        }
    } else {
        None
    };

    let work_slot = Arc::new(WorkSlot {
        inner: Mutex::new(WorkInner {
            done: false,
            result: 0,
            waiter: None,
        }),
    });
    let work_slot_bg = Arc::clone(&work_slot);
    let work_jh = std::thread::Builder::new()
        .stack_size(crate::task::TASK_STACK_BYTES)
        .spawn(move || {
            crate::stack::guarded(|| {
                let val = unsafe { apply_closure(work, UNIT_WORD) };
                let waiter = {
                    let mut g = work_slot_bg.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.result = val;
                    g.done = true;
                    g.waiter.take()
                };
                if let Some(p) = waiter {
                    p.unpark();
                }
            });
        })
        .unwrap_or_else(|e| crate::stack::spawn_refused(&e));

    let val = loop {
        let me = crate::park::current();
        {
            let mut g = work_slot.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.done {
                break g.result;
            }
            g.waiter = Some(me);
        }
        crate::park::park_for("blocking");
    };
    let _ = work_jh.join();

    let removed_unused = match (task.as_ref(), reg_id) {
        (Some(t), Some(id)) => t.unregister_cancel_hook(id).is_some(),
        (None, _) => true,
        _ => false,
    };

    if removed_unused {
        unsafe { drop_if_reclaiming(cancel_hook) };
    } else {
        let jh = {
            let mut g = slot.state.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                match &mut *g {
                    HookState::Pending => {
                        g = slot.cv.wait(g).unwrap_or_else(|e| e.into_inner());
                    }
                    HookState::Triggered(opt) => break opt.take(),
                }
            }
        };
        if let Some(jh) = jh {
            let _ = jh.join();
        }
    }
    val
}

struct AbandonInner {
    done: bool,
    abandoned: bool,
    result: i64,
    waiter: Option<Parker>,
}

struct AbandonSlot {
    inner: Mutex<AbandonInner>,
}

/// `run-blocking-or-abandon work`: execute `work` on a dedicated OS worker
/// thread. If the current task is cancelled before `work` finishes, mark the
/// work abandoned and return `0` (`None`) immediately without blocking on the
/// OS worker (which drops its result on completion if reclaiming). Otherwise
/// return `1` and write `work`'s result to `out`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cinch_run_blocking_or_abandon(work: i64, out: *mut i64) -> i64 {
    if current_task_canceled() {
        unsafe { drop_if_reclaiming(work) };
        return 0;
    }
    unsafe { mark_mt_if_reclaiming(work) };
    let slot = Arc::new(AbandonSlot {
        inner: Mutex::new(AbandonInner {
            done: false,
            abandoned: false,
            result: 0,
            waiter: None,
        }),
    });
    let slot_worker = Arc::clone(&slot);
    crate::small::disable_fast_sole();
    let _ = std::thread::Builder::new()
        .stack_size(crate::task::TASK_STACK_BYTES)
        .spawn(move || {
            crate::stack::guarded(|| {
                let val = unsafe { apply_closure(work, UNIT_WORD) };
                let (drop_val, waiter) = {
                    let mut g = slot_worker.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if g.abandoned {
                        (true, None)
                    } else {
                        g.result = val;
                        g.done = true;
                        (false, g.waiter.take())
                    }
                };
                if drop_val {
                    unsafe { drop_if_reclaiming(val) };
                } else if let Some(p) = waiter {
                    p.unpark();
                }
            });
        })
        .unwrap_or_else(|e| crate::stack::spawn_refused(&e));

    loop {
        let me = crate::park::current();
        {
            let mut g = slot.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.done {
                unsafe { *out = g.result };
                return 1;
            }
            if current_task_canceled() {
                g.abandoned = true;
                return 0;
            }
            g.waiter = Some(me);
        }
        crate::park::park_for("blocking");
    }
}
