//! Opt-in native runtime telemetry. The running task owns the span index, so
//! migration and helping on the program thread preserve attribution. Nothing
//! here runs inside GlobalAlloc. Capture only Cinch blocks, never the Rust
//! allocations needed to store them. Serialize after program execution.
pub(crate) mod flight;
mod heap;
#[cfg(not(target_os = "unknown"))]
mod json;
pub(crate) use heap::{allocation, released, sample_small, Cursor};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MAX_SPANS: usize = 4096;
const MAX_EVENTS: usize = 16384;
const MAX_SAMPLES: usize = 4096;
const UNRECORDED: usize = usize::MAX;
static ACTIVE: AtomicBool = AtomicBool::new(false);
static SESSION: Mutex<Option<Capture>> = Mutex::new(None);

struct Span {
    name: &'static str,
    parent: Option<usize>,
    start: u64,
    end: Option<u64>,
    failed: bool,
    cpu_start: Option<u64>,
    cpu_ns: Option<u64>,
    tid: Option<u64>,
    events: Vec<Event>,
    dropped: u32,
}

impl Span {
    fn new(name: &'static str, parent: Option<usize>, start: u64) -> Self {
        Self {
            name,
            parent,
            start,
            end: None,
            failed: false,
            cpu_start: None,
            cpu_ns: Some(0),
            tid: None,
            events: Vec::new(),
            dropped: 0,
        }
    }
    fn resume(&mut self) {
        self.cpu_start = crate::sys::profile::thread_cpu_ns();
    }

    fn pause(&mut self) {
        self.cpu_ns = self
            .cpu_start
            .take()
            .zip(crate::sys::profile::thread_cpu_ns())
            .and_then(|(start, end)| end.checked_sub(start))
            .zip(self.cpu_ns)
            .map(|(delta, total)| total.saturating_add(delta));
    }
}

struct Event {
    time: u64,
    name: &'static str,
    tid: Option<u64>,
    reason: Option<&'static str>,
    detail: Option<(&'static str, u64)>,
}

struct Sample {
    span: usize,
    time: u64,
    value: u64,
    block: Option<heap::Block>,
    freed_at: Option<u64>,
    freed_after: Option<usize>,
    frames: Vec<usize>,
}

struct Capture {
    trace_id: u128,
    span_seed: u64,
    service: String,
    main: std::thread::ThreadId,
    start: u64,
    clock: Instant,
    spans: Vec<Span>,
    events: usize,
    heap: heap::Heap,
    rng: u64,
    waits: Vec<(Sample, &'static str)>,
    dropped_wait_ns: u64,
    dropped_spans: u64,
}

impl Capture {
    fn new(trace_id: u128, span_seed: u64, service: String, start: u64) -> Self {
        let mut main = Span::new("cinch.main", None, start);
        main.resume();
        main.tid = crate::sys::profile::tid();
        Self {
            trace_id,
            span_seed,
            service,
            main: std::thread::current().id(),
            start,
            clock: Instant::now(),
            spans: vec![main],
            events: 0,
            heap: heap::Heap::default(),
            rng: span_seed,
            waits: Vec::new(),
            dropped_wait_ns: 0,
            dropped_spans: 0,
        }
    }

    fn now(&self) -> u64 {
        self.start
            .saturating_add(self.clock.elapsed().as_nanos() as u64)
    }

    fn current(&self) -> usize {
        match crate::task::current_task() {
            Some(task) => task.span,
            None if std::thread::current().id() == self.main => 0,
            None => UNRECORDED,
        }
    }

    fn spawn(&mut self, parent: usize, name: &'static str) -> usize {
        if self.spans.len() == MAX_SPANS || parent >= self.spans.len() {
            self.dropped_spans = self.dropped_spans.saturating_add(1);
            return UNRECORDED;
        }
        let index = self.spans.len();
        self.spans.push(Span::new(name, Some(parent), self.now()));
        index
    }

    fn event(&mut self, index: usize, name: &'static str) {
        let now = self.now();
        let Some(span) = self.spans.get_mut(index) else {
            return;
        };
        if span.end.is_some() {
            return;
        }
        if self.events == MAX_EVENTS {
            span.dropped = span.dropped.saturating_add(1);
        } else {
            let tid = if matches!(name, "cinch.task.start" | "cinch.task.resume") {
                crate::sys::profile::tid()
            } else {
                None
            };
            span.events.push(Event {
                time: now,
                name,
                tid,
                reason: None,
                detail: None,
            });
            self.events += 1;
        }
    }
}

#[inline]
fn record<T: Default>(f: impl FnOnce(&mut Capture) -> T) -> T {
    if ACTIVE.load(Ordering::Acquire) {
        if let Some(session) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            return f(session);
        }
    }
    T::default()
}

pub(crate) fn spawn(name: &'static str) -> usize {
    if flight::enabled() {
        return flight::spawn(name);
    }
    record(|s| Some(s.spawn(s.current(), name))).unwrap_or(UNRECORDED)
}

#[inline]
pub(crate) fn resume(name: &'static str) {
    if name == "cinch.task.start" {
        flight::event("start", 0);
    }
    record(|s| {
        let index = s.current();
        s.event(index, name);
        if let Some(span) = s.spans.get_mut(index) {
            span.resume();
        }
    });
}

#[inline]
pub(crate) fn pause(name: &'static str) {
    record(|s| {
        let index = s.current();
        if let Some(span) = s.spans.get_mut(index) {
            span.pause();
        }
        s.event(index, name);
    });
}

pub(crate) fn cancel(index: usize) {
    flight::target(index, "cancel", 0);
    record(|s| s.event(index, "cinch.task.cancel_requested"));
}

pub(crate) fn finish(failed: bool) {
    flight::event("finish", u64::from(failed));
    record(|s| {
        let now = s.now();
        let index = s.current();
        if let Some(span) = s.spans.get_mut(index) {
            span.pause();
            span.end = Some(now);
            span.failed = failed;
        }
    });
}

// A timer becoming due, a winning wake and dispatch are different
// transitions. Only the producer that won PARKED -> RUNNABLE calls ready.
#[inline]
pub(crate) fn deadline(at: Instant) {
    flight::deadline(at);
    record(|s| {
        let i = s.current();
        let time = s
            .start
            .saturating_add(at.saturating_duration_since(s.clock).as_nanos() as u64);
        s.scheduler(
            i,
            "cinch.task.deadline",
            Some(("cinch.deadline_unix_ns", time)),
        );
    });
}

#[inline]
pub(crate) fn ready(index: usize, kind: &'static str) {
    record(|s| {
        let actor = s.current();
        let source = if kind == "wake" && actor < s.spans.len() {
            Some(("cinch.waker", actor as u64))
        } else {
            None
        };
        let name = match kind {
            "timer" => "cinch.task.timer_ready",
            "wake" => "cinch.task.wake",
            _ => "cinch.task.ready",
        };
        s.scheduler(index, name, source);
    });
}

impl Capture {
    fn scheduler(&mut self, index: usize, name: &'static str, detail: Option<(&'static str, u64)>) {
        let before = self.events;
        self.event(index, name);
        if self.events != before {
            let event = self.spans[index].events.last_mut().unwrap();
            event.detail = detail;
            event.tid = crate::sys::profile::tid();
        }
    }
}

pub(crate) struct Wait {
    start: Instant,
    time: u64,
    reason: &'static str,
}

#[inline]
pub(crate) fn park(name: &'static str, reason: &'static str) -> Option<Wait> {
    flight::event(reason, 0);
    record(|s| {
        let i = s.current();
        s.spans.get_mut(i)?.pause();
        let count = s.events;
        s.event(i, name);
        if s.events != count {
            s.spans[i].events.last_mut().unwrap().reason = Some(reason);
        }
        Some(Wait {
            start: Instant::now(),
            time: s.now(),
            reason,
        })
    })
}

#[inline]
pub(crate) fn unpark(wait: Option<Wait>) {
    flight::event("resume", 0);
    let Some(wait) = wait else { return };
    let elapsed = wait.start.elapsed().as_nanos() as u64;
    resume("cinch.task.resume");
    // The parking caller is still on the stack. Avoid unwinding immediate
    // token handoffs. Their park/resume events remain in the trace.
    if elapsed < 10_000 {
        return;
    }
    let frames = crate::sys::profile::stack();
    record(|s| {
        if s.waits.len() == MAX_SAMPLES {
            s.dropped_wait_ns = s.dropped_wait_ns.saturating_add(elapsed);
            return;
        }
        s.waits.push((
            Sample {
                span: s.current(),
                time: wait.time,
                value: elapsed,
                frames,
                block: None,
                freed_at: None,
                freed_after: None,
            },
            wait.reason,
        ));
    });
}

#[cfg(not(target_os = "unknown"))]
pub(crate) fn run(entry: impl FnOnce() -> i64) -> i64 {
    let Some(dir) = std::env::var_os("CINCH_OTEL_DIR").filter(|p| !p.is_empty()) else {
        return entry();
    };
    let rolling = std::env::var_os("CINCH_OTEL_FLIGHT").is_some_and(|v| v == "1");
    let period = match std::env::var("CINCH_OTEL_HEAP").as_deref() {
        Err(_) if rolling => 0,
        Ok("exact") if rolling => {
            eprintln!("cinch: flight mode requires sampled heap tracking, disabling exact capture");
            0
        }
        Ok("off") => 0,
        Ok("exact") | Err(_) => 1,
        Ok(n) => match n.parse::<usize>() {
            Ok(p @ 2..=1_073_741_824) => p,
            _ => {
                eprintln!("cinch: invalid CINCH_OTEL_HEAP, disabling heap profiling");
                0
            }
        },
    };
    let mut random = [0; 24];
    if crate::entropy::fill(&mut random).is_err() {
        eprintln!("cinch: runtime telemetry disabled, no entropy for trace IDs");
        return entry();
    }
    let trace_id = u128::from_be_bytes(random[..16].try_into().unwrap()).max(1);
    // Reserve room for distinct nonzero IDs even across arithmetic wrap.
    let span_seed =
        u64::from_be_bytes(random[16..].try_into().unwrap()).clamp(1, u64::MAX - MAX_SPANS as u64);
    let service = std::env::var("OTEL_SERVICE_NAME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown_service:cinch".into());
    if rolling {
        return flight::run(
            std::path::Path::new(&dir),
            trace_id,
            span_seed,
            service,
            period,
            entry,
        );
    }
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    {
        let mut slot = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            drop(slot);
            return entry();
        }
        let mut capture = Capture::new(trace_id, span_seed, service, start);
        capture.heap.period = period;
        *slot = Some(capture);
    }
    if period != 0 {
        heap::configure(period, span_seed);
        if period == 1 {
            crate::heap::track_lifetimes(true);
            crate::heap::inc_slow_alloc_hooks();
        } else {
            crate::heap::sample_allocations(true);
        }
    }
    ACTIVE.store(true, Ordering::Release);
    let result = entry();
    ACTIVE.store(false, Ordering::Release);
    let lost = heap::lost();
    if period != 0 {
        heap::configure(0, 0);
        if period == 1 {
            crate::heap::dec_slow_alloc_hooks();
            crate::heap::track_lifetimes(false);
        } else {
            crate::heap::sample_allocations(false);
        }
    }
    let mut session = SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap();
    session.heap.dropped += lost;
    let end = session.now();
    session.spans[0].pause();
    session.spans[0].end = Some(end);
    if let Err(e) = json::write(&session, end, std::path::Path::new(&dir)) {
        eprintln!("cinch: could not write runtime telemetry: {e}");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_recording_never_reparents_or_reuses_a_dropped_span() {
        let mut s = Capture::new(1, 1, "test".into(), 1);
        for i in 1..MAX_SPANS {
            assert_eq!(s.spawn(0, "test"), i);
        }
        let dropped = s.spawn(0, "overflow");
        assert_eq!(dropped, UNRECORDED);
        assert_eq!(s.spawn(dropped, "orphan"), UNRECORDED);
        assert_eq!(s.dropped_spans, 2);
        s.event(dropped, "ignored");
        assert_eq!(s.events, 0);
        for _ in 0..=MAX_EVENTS {
            s.event(1, "test");
        }
        assert_eq!(s.spans[1].events.len(), MAX_EVENTS);
        assert_eq!(s.spans[1].dropped, 1);
        s.spans[1].end = Some(s.now());
        s.event(1, "late cancel");
        assert_eq!(s.spans[1].dropped, 1);
    }
}
