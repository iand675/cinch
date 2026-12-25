//! Native return addresses for opt-in allocation profiling. Use the OS
//! unwinder so this works even in builds without Rust frame pointers.
#[cfg(any(target_os = "macos", all(target_os = "linux", target_env = "gnu")))]
mod native {
    use std::ffi::{c_char, c_void, CStr};
    #[repr(C)]
    struct DlInfo {
        file: *const c_char,
        base: *const c_void,
        symbol: *const c_char,
        address: *const c_void,
    }
    unsafe extern "C" {
        fn backtrace(frames: *mut *mut c_void, size: i32) -> i32;
        fn dladdr(address: *const c_void, info: *mut DlInfo) -> i32;
    }

    pub(crate) fn stack() -> Vec<usize> {
        let mut frames = [std::ptr::null_mut(); 32];
        // SAFETY: backtrace writes at most the supplied number of pointers.
        let count = unsafe { backtrace(frames.as_mut_ptr(), frames.len() as i32) };
        frames
            .iter()
            .take(count.max(0) as usize)
            .map(|p| *p as usize)
            .collect()
    }

    pub(crate) fn symbol(pc: usize) -> Option<String> {
        let mut info = std::mem::MaybeUninit::uninit();
        // SAFETY: dladdr treats the PC as a lookup key and initializes Dl_info
        // on success. Copy the loader's name while the program is still loaded.
        unsafe {
            if dladdr(pc as *const c_void, info.as_mut_ptr()) == 0 {
                return None;
            }
            let name = info.assume_init().symbol;
            if name.is_null() {
                return None;
            }
            Some(CStr::from_ptr(name).to_string_lossy().into_owned())
        }
    }
}

#[cfg(not(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"))))]
mod native {
    pub(crate) fn stack() -> Vec<usize> {
        Vec::new()
    }
    pub(crate) fn symbol(_: usize) -> Option<String> {
        None
    }
}

pub(crate) use native::{stack, symbol};

/// Nanoseconds consumed on this OS thread. Callers must close an interval
/// before a fiber suspends, since it can later run on a different thread.
#[cfg(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
))]
pub(crate) fn thread_cpu_ns() -> Option<u64> {
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanos: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, out: *mut Timespec) -> i32;
    }
    #[cfg(target_os = "linux")]
    const THREAD: i32 = 3;
    #[cfg(target_os = "macos")]
    const THREAD: i32 = 16;
    let mut time = Timespec {
        seconds: 0,
        nanos: 0,
    };
    // SAFETY: the 64-bit platform timespec is two signed machine words.
    if unsafe { clock_gettime(THREAD, &mut time) } != 0 {
        return None;
    }
    Some(time.seconds as u64 * 1_000_000_000 + time.nanos as u64)
}

#[cfg(not(all(
    target_pointer_width = "64",
    any(target_os = "linux", target_os = "macos")
)))]
pub(crate) fn thread_cpu_ns() -> Option<u64> {
    None
}

/// Native sampler IDs, distinct from Rust's opaque ThreadId.
pub(crate) fn tid() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pthread_threadid_np(thread: *mut std::ffi::c_void, id: *mut u64) -> i32;
        }
        let mut id = 0;
        // SAFETY: null selects the calling thread, id is writable.
        let result = unsafe { pthread_threadid_np(std::ptr::null_mut(), &mut id) };
        return (result == 0).then_some(id);
    }
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "aarch64", target_arch = "x86_64")
    ))]
    {
        return u64::try_from(super::linux::gettid()).ok();
    }
    #[allow(unreachable_code)]
    None
}

/// Capture the scheduler's monotonic clock in native ticks. Keep the
/// conversion off the event path. Rust Instant on Darwin uses CLOCK_UPTIME_RAW.
/// If we cannot pair both epochs within one tick, keep using Instant.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod uptime {
    use std::time::Instant;

    #[repr(C)]
    #[derive(Default)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }

    unsafe extern "C" {
        fn mach_absolute_time() -> u64;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }

    #[inline]
    fn ticks() -> u64 {
        // SAFETY: reads the kernel's monotonic uptime counter, no arguments.
        unsafe { mach_absolute_time() }
    }

    pub(crate) struct Clock {
        pub(crate) epoch: Instant,
        origin: u64,
        numer: u64,
        denom: u64,
        phase: u64,
    }

    impl Clock {
        pub(crate) fn new() -> Self {
            let mut tb = Timebase::default();
            // SAFETY: writable mach_timebase_info_data_t with the C layout.
            if unsafe { mach_timebase_info(&mut tb) } == 0 && tb.numer != 0 && tb.denom != 0 {
                let numer = u64::from(tb.numer);
                let denom = u64::from(tb.denom);
                // Only accept an epoch when both observations bracket
                // Instant::now inside a single counter tick.
                for _ in 0..16 {
                    let origin = ticks();
                    let epoch = Instant::now();
                    if ticks() == origin {
                        let phase = (origin as u128 * numer as u128 % denom as u128) as u64;
                        return Self {
                            epoch,
                            origin,
                            numer,
                            denom,
                            phase,
                        };
                    }
                }
            }
            Self {
                epoch: Instant::now(),
                origin: 0,
                numer: 0,
                denom: 0,
                phase: 0,
            }
        }

        #[inline]
        pub(crate) fn stamp(&self) -> u64 {
            if self.denom == 0 {
                self.epoch.elapsed().as_nanos() as u64
            } else {
                ticks()
            }
        }

        /// A lower bound only. A difference of rounded absolute timestamps
        /// can exceed the rounded duration by one ns. Check close calls exactly.
        pub(crate) fn min_ticks(&self, ns: u64) -> u64 {
            if self.denom == 0 {
                return ns;
            }
            let bound = ns.saturating_sub(1) as u128 * self.denom as u128 / self.numer as u128;
            bound.min(u64::MAX as u128) as u64
        }

        #[inline]
        pub(crate) fn nanos(&self, stamp: u64) -> u64 {
            if self.denom == 0 {
                return stamp;
            }
            let delta = stamp.saturating_sub(self.origin);
            // Include the epoch's fractional ns before truncating.
            ((delta as u128 * self.numer as u128 + self.phase as u128) / self.denom as u128) as u64
        }
    }
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
mod uptime {
    use std::time::Instant;
    pub(crate) struct Clock {
        pub(crate) epoch: Instant,
    }
    impl Clock {
        pub(crate) fn new() -> Self {
            Self {
                epoch: Instant::now(),
            }
        }
        pub(crate) fn min_ticks(&self, ns: u64) -> u64 {
            ns
        }
        #[inline]
        pub(crate) fn nanos(&self, stamp: u64) -> u64 {
            stamp
        }
        #[inline]
        pub(crate) fn stamp(&self) -> u64 {
            self.epoch.elapsed().as_nanos() as u64
        }
    }
}
pub(crate) use uptime::Clock;

impl Clock {
    pub(crate) fn now(&self) -> u64 {
        self.nanos(self.stamp())
    }
}

#[cfg(test)]
mod tests {
    use super::Clock;
    use std::time::Instant;

    #[test]
    fn event_clock_and_timer_deadlines_share_an_epoch() {
        let clock = Clock::new();
        for _ in 0..10_000 {
            let before = Instant::now().duration_since(clock.epoch).as_nanos() as u64;
            let event = clock.now();
            let after = Instant::now().duration_since(clock.epoch).as_nanos() as u64;
            assert!(
                (before..=after).contains(&event),
                "{before} <= {event} <= {after}"
            );
        }
    }

    #[test]
    fn queue_fast_path_cannot_skip_a_threshold_crossing() {
        let clock = Clock::new();
        let base = clock.stamp();
        for ns in [1, 41, 42, 83, 84, 1_000_000, 20_000_000] {
            let min = clock.min_ticks(ns);
            for ready in base..base + 8 {
                for ticks in min.saturating_sub(2)..=min + 3 {
                    let delay = clock.nanos(ready + ticks) - clock.nanos(ready);
                    assert!(delay < ns || ticks >= min);
                }
            }
        }
    }
}
