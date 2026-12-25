//! Rolling execution history. A lane has exactly one producer (an OS
//! thread, never a migrating fiber). Its steady-state path is local stores,
//! a monotonic timestamp and an uncontended lane lock. The snapshot thread
//! only visits sealed banks, never a bank accepting new events.
use super::UNRECORDED;
use crate::sys::profile::Clock;
mod history;
mod live;
pub(super) use live::{allocated, released};
use std::cell::RefCell;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static GENERATION: AtomicU64 = AtomicU64::new(0);
static SESSION: Mutex<Option<Arc<Recorder>>> = Mutex::new(None);
const MAX_LANES: usize = 128;
const MAX_RECORDS: usize = 1 << 20;
const MANUAL: usize = 1;
const TIMER: usize = 2;
const QUEUE: usize = 3;
const MEMORY: usize = 4;
const REASONS: [&str; 5] = ["exit", "manual", "timer", "queue", "memory"];

#[derive(Clone, Copy)]
struct Entry {
    stamp: u64,
    task: usize,
    name: &'static str,
    arg: u64,
}

struct Bank {
    entries: Vec<Entry>,
    head: usize,
    overwritten: u64,
}

impl Bank {
    fn new(capacity: usize) -> Self {
        Self {
            entries: Vec::with_capacity(capacity),
            head: 0,
            overwritten: 0,
        }
    }

    #[inline]
    fn push(&mut self, entry: Entry) {
        if self.entries.len() != self.entries.capacity() {
            self.entries.push(entry);
            return;
        }
        self.entries[self.head] = entry;
        self.head += 1;
        if self.head == self.entries.len() {
            self.head = 0;
        }
        self.overwritten += 1;
    }

    fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries[self.head..]
            .iter()
            .chain(&self.entries[..self.head])
    }
}

struct Lane {
    tid: u64,
    banks: [history::History; 2],
}

struct Recorder {
    generation: u64,
    clock: Clock,
    main: std::thread::ThreadId,
    start: u64,
    trace: u128,
    service: String,
    dir: PathBuf,
    capacity: usize,
    next: AtomicUsize,
    lanes: Mutex<Vec<Arc<Lane>>>,
    lost: AtomicU64,
    threshold_ns: u64,
    queue_ticks: u64,
    threshold_bytes: u64,
    trigger: AtomicU64,
    live: Option<Mutex<live::Samples>>,
    stopped: AtomicBool,
}

#[derive(Clone)]
struct Writer {
    recorder: Arc<Recorder>,
    lane: Option<Arc<Lane>>,
}

thread_local! {
    static WRITER: RefCell<Option<Writer>> = const { RefCell::new(None) };
}

#[inline]
pub(crate) fn enabled() -> bool {
    GENERATION.load(Relaxed) != 0
}

// TLS addresses must never survive a context switch.
#[inline(never)]
fn with_writer<T: Default>(f: impl FnOnce(&Writer) -> T) -> T {
    let generation = GENERATION.load(Acquire);
    if generation == 0 {
        return T::default();
    }
    WRITER.with(|writer| {
        let mut writer = writer.borrow_mut();
        if writer
            .as_ref()
            .is_none_or(|w| w.recorder.generation != generation)
        {
            *writer = attach();
        }
        writer.as_ref().map(f).unwrap_or_default()
    })
}

#[cold]
#[inline(never)]
fn attach() -> Option<Writer> {
    let session = SESSION.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let mut lanes = session.lanes.lock().unwrap_or_else(|e| e.into_inner());
    let lane = if lanes.len() < MAX_LANES.min(MAX_RECORDS / session.capacity) {
        let lane = Arc::new(Lane {
            tid: crate::sys::profile::tid().unwrap_or(0),
            banks: std::array::from_fn(|_| history::History::new(session.capacity)),
        });
        lanes.push(lane.clone());
        Some(lane)
    } else {
        None
    };
    drop(lanes);
    Some(Writer {
        recorder: session,
        lane,
    })
}

impl Writer {
    fn current(&self) -> usize {
        crate::task::current_span().unwrap_or_else(|| {
            if std::thread::current().id() == self.recorder.main {
                0
            } else {
                UNRECORDED
            }
        })
    }

    #[inline]
    fn push(&self, task: usize, name: &'static str, arg: u64) -> u64 {
        let r = &self.recorder;
        let Some(lane) = &self.lane else {
            r.lost.fetch_add(1, Relaxed);
            return 0;
        };
        let stamp = r.clock.stamp();
        let entry = Entry {
            stamp,
            task,
            name,
            arg,
        };
        let bank = usize::from(r.trigger.load(Acquire) != 0);
        // A producer can be preempted after choosing bank zero. If the
        // monitor has since sealed it, publish once to the other bank.
        if !lane.banks[bank].push(entry) && (bank != 0 || !lane.banks[1].push(entry)) {
            r.lost.fetch_add(1, Relaxed);
            return 0;
        }
        stamp
    }
}

pub(super) fn spawn(name: &'static str) -> usize {
    with_writer(|w| {
        let index = w.recorder.next.fetch_add(1, Relaxed);
        w.push(index, name, w.current() as u64);
        index
    })
}

#[inline]
pub(crate) fn event(name: &'static str, arg: u64) {
    if enabled() {
        with_writer(|w| {
            w.push(w.current(), name, arg);
        });
    }
}

pub(crate) fn deadline(at: Instant) {
    if enabled() {
        with_writer(|w| {
            let deadline = at
                .saturating_duration_since(w.recorder.clock.epoch)
                .as_nanos() as u64;
            w.push(w.current(), "deadline", deadline);
        });
    }
}

pub(crate) fn target(task: usize, name: &'static str, arg: u64) {
    if enabled() {
        with_writer(|w| {
            w.push(task, name, arg);
        });
    }
}

#[inline(never)]
pub(crate) fn ready(task: usize, kind: &'static str, timer: Option<Instant>) -> u64 {
    with_writer(|w| {
        let deadline = timer.map(|t| {
            t.saturating_duration_since(w.recorder.clock.epoch)
                .as_nanos() as u64
        });
        let source = if kind == "wake" {
            w.current() as u64
        } else {
            UNRECORDED as u64
        };
        let stamp = w.push(task, kind, deadline.unwrap_or(source));
        if let Some(at) = deadline {
            w.recorder
                .delay(w.recorder.clock.nanos(stamp).saturating_sub(at), TIMER);
        }
        stamp
    })
}

/// A scheduler frame stays on one OS thread across every switch. Cache
/// its owned lane handles for that loop, never a pointer into TLS.
#[derive(Default)]
pub(crate) struct Scheduler(Option<Writer>);

impl Scheduler {
    #[inline]
    pub(crate) fn dispatch(&mut self, task: usize, ready: u64, yielded: bool, slot: usize) {
        let generation = GENERATION.load(Relaxed);
        if self
            .0
            .as_ref()
            .is_none_or(|w| w.recorder.generation != generation)
        {
            self.0 = with_writer(|w| Some(w.clone()));
        }
        if let Some(w) = &self.0 {
            let now = w.push(
                task,
                if yielded {
                    "yield_dispatch"
                } else {
                    "dispatch"
                },
                slot as u64,
            );
            if ready != 0 && now.saturating_sub(ready) >= w.recorder.queue_ticks {
                w.recorder.check_queue(ready, now);
            }
        }
    }

    #[inline]
    pub(crate) fn yielded(&self, task: usize) -> u64 {
        match &self.0 {
            Some(w) if w.recorder.generation == GENERATION.load(Relaxed) => {
                w.push(task, "yield_ready", UNRECORDED as u64)
            }
            _ => ready(task, "yield_ready", None),
        }
    }
}

impl Recorder {
    #[cold]
    fn seal(&self, reason: usize) {
        let now = self.clock.now();
        let _ = self
            .trigger
            .compare_exchange(0, (now << 3) | reason as u64, AcqRel, Relaxed);
    }

    #[cold]
    fn check_queue(&self, ready: u64, now: u64) {
        self.delay(
            self.clock
                .nanos(now)
                .saturating_sub(self.clock.nanos(ready)),
            QUEUE,
        );
    }

    fn delay(&self, ns: u64, reason: usize) {
        if self.threshold_ns != 0 && ns >= self.threshold_ns {
            self.seal(reason);
        }
    }

    fn monitor(&self) {
        let request = self.dir.join(format!("{:032x}.trigger", self.trace));
        loop {
            let stopped = self.stopped.load(Acquire);
            if request.is_file() {
                self.seal(MANUAL);
            }
            if self.threshold_bytes != 0 && crate::heap::stats().2 >= self.threshold_bytes {
                self.seal(MEMORY);
            }
            let reason = (self.trigger.load(Acquire) & 7) as usize;
            if reason != 0 {
                self.write(reason);
                return;
            }
            if stopped {
                return;
            }
            std::thread::park_timeout(Duration::from_millis(20));
        }
    }

    fn write(&self, reason: usize) {
        if let Err(e) = self.snapshot(reason) {
            eprintln!("cinch: could not write flight recording: {e}");
        }
    }

    fn snapshot(&self, reason: usize) -> io::Result<()> {
        let label = REASONS[reason];
        let cut = if reason == 0 {
            0
        } else {
            self.trigger.load(Acquire) >> 3
        };
        let live = self
            .live
            .as_ref()
            .map(|l| l.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let path = self
            .dir
            .join(format!("{:032x}.{label}.flight.json", self.trace));
        let tmp = path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut out = io::BufWriter::new(options.open(&tmp)?);
        let lanes = self.lanes.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut service = String::new();
        crate::watch_core::json_escape_into(&self.service, &mut service);
        write!(
            out,
            r#"{{"version":1,"traceId":"{:032x}","service":"{service}","pid":{},"start":{},"reason":"{label}","cut":{cut},"lost":{},"lanes":["#,
            self.trace,
            std::process::id(),
            self.start,
            self.lost.load(Relaxed)
        )?;
        for (i, lane) in lanes.iter().enumerate() {
            if i != 0 {
                write!(out, ",")?;
            }
            let first = lane.banks[0].seal();
            let second = (reason == 0).then(|| lane.banks[1].seal());
            let after = second.as_ref().map(|b| b.entries.len()).unwrap_or_default();
            let skip = (first.entries.len() + after).saturating_sub(self.capacity);
            let overwritten = first.overwritten
                + skip as u64
                + second.as_ref().map(|b| b.overwritten).unwrap_or_default();
            write!(
                out,
                r#"{{"tid":{},"overwritten":{overwritten},"events":["#,
                lane.tid
            )?;
            let entries = first
                .iter()
                .skip(skip)
                .chain(second.iter().flat_map(|b| b.iter()));
            for (j, e) in entries.enumerate() {
                if j != 0 {
                    write!(out, ",")?;
                }
                write!(
                    out,
                    r#"[{},{},"{}",{}]"#,
                    self.clock.nanos(e.stamp),
                    e.task,
                    e.name,
                    e.arg
                )?;
            }
            write!(out, "]}}")?;
        }
        write!(out, "]")?;
        if let Some(live) = live {
            live.write(&mut out, cut)?;
        }
        writeln!(out, "}}")?;
        out.flush()?;
        drop(out);
        std::fs::rename(tmp, path)
    }
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

pub(super) fn run(
    dir: &Path,
    trace: u128,
    generation: u64,
    service: String,
    period: usize,
    entry: impl FnOnce() -> i64,
) -> i64 {
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("cinch: flight recording disabled: {e}");
        return entry();
    }
    let threshold_ns = setting("CINCH_FLIGHT_TRIGGER_MS", 0).saturating_mul(1_000_000);
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let clock = Clock::new();
    let recorder = Arc::new(Recorder {
        dir: dir.into(),
        trace,
        service,
        generation,
        start,
        queue_ticks: if threshold_ns == 0 {
            u64::MAX
        } else {
            clock.min_ticks(threshold_ns)
        },
        clock,
        main: std::thread::current().id(),
        capacity: setting("CINCH_FLIGHT_EVENTS", 8192).clamp(16, 65536) as usize,
        next: AtomicUsize::new(1),
        lanes: Mutex::new(Vec::new()),
        lost: AtomicU64::new(0),
        threshold_ns,
        threshold_bytes: setting("CINCH_FLIGHT_TRIGGER_BYTES", 0),
        trigger: AtomicU64::new(0),
        live: (period > 1).then(|| Mutex::new(live::Samples::new(period))),
        stopped: AtomicBool::new(false),
    });
    let mut slot = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        drop(slot);
        return entry();
    }
    *slot = Some(recorder.clone());
    drop(slot);
    GENERATION.store(generation, Release);
    event("main", 0);
    let watch = recorder.clone();
    let monitor = std::thread::Builder::new()
        .name("cinch-flight".into())
        .spawn(move || watch.monitor());
    let marker = dir.join(format!("{trace:032x}.recording"));
    if let Err(e) = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&marker)
        .and_then(|mut file| writeln!(file, "{}", std::process::id()))
    {
        eprintln!("cinch: flight marker unavailable: {e}");
    }
    if period > 1 {
        live::reset();
        super::heap::configure(period, generation);
        crate::heap::track_lifetimes(true);
        crate::heap::sample_allocations(true);
    }
    let result = entry();
    event("exit", 0);
    if period > 1 {
        super::heap::configure(0, 0);
        crate::heap::sample_allocations(false);
        crate::heap::track_lifetimes(false);
    }
    GENERATION.store(0, Release);
    recorder.stopped.store(true, Release);
    if let Ok(handle) = monitor {
        handle.thread().unpark();
        let _ = handle.join();
    } else {
        recorder.monitor();
    }
    recorder.write(0);
    // Pool threads can outlive an embedded invocation.
    recorder
        .lanes
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
    if let Some(live) = &recorder.live {
        *live.lock().unwrap_or_else(|e| e.into_inner()) = live::Samples::new(period);
    }
    let _ = std::fs::remove_file(marker);
    let _ = std::fs::remove_file(dir.join(format!("{trace:032x}.trigger")));
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).take();
    WRITER.with(|slot| {
        slot.borrow_mut().take();
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolling_window_keeps_newest_observations_in_order() {
        let mut b = Bank::new(8);
        for ns in 0..103 {
            b.push(Entry {
                stamp: ns,
                task: 3,
                name: "yield",
                arg: 0,
            });
        }
        assert_eq!(b.overwritten, 95);
        assert!(b.iter().map(|e| e.stamp).eq(95..103));
    }
}
