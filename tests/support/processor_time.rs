//! Complexity checks that a loaded machine cannot fail. A test that bounds
//! the wall-clock time of a workload also bounds the time the thread spent
//! waiting for a processor, which grows with every other program running:
//! on a shared machine such tests failed whenever the load rose, linear or
//! not. [`assert_cost_ratio`] instead compares the processor time this
//! thread spends on the workload with what it spends on a reference
//! workload measured right beside it, either one of the same size that the
//! regression would not slow, or the same workload at a smaller size.
//! Waiting inflates neither, and a disturbance that slows both alike (a
//! busy sibling hyperthread, a cold cache) cancels out of the ratio.

use std::{
    fmt,
    time::{
        Duration,
        Instant,
    },
};

/// How many times [`assert_cost_ratio`] measures the pair before failing:
/// one disturbance that slows only the measured run (memory pressure, a
/// burst of interrupts) is not taken for a regression.
const TRIES: usize = 3;

/// The wall-clock time one run may take. It only stops a run that does not
/// end in reasonable time, however loaded the machine; the ratio is the
/// check.
const HANG_GUARD: Duration = Duration::from_secs(300);

/// Processor time the calling thread has used: nanoseconds on Unix, and
/// processor cycles on Windows, whose thread times otherwise count in
/// scheduler ticks of about 16 ms. Only ratios of two such times from one
/// thread mean anything, so the unit never leaves this module and the type
/// offers no comparison but [`ProcessorTime::ratio`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProcessorTime(u64);

impl ProcessorTime {
    /// The calling thread's processor time so far.
    pub(crate) fn now() -> Self {
        Self(thread_processor_time())
    }

    /// The processor time the calling thread has used since `self`.
    pub(crate) fn elapsed(self) -> Self {
        Self(thread_processor_time().saturating_sub(self.0))
    }

    /// `self` as a multiple of `reference`.
    pub(crate) fn ratio(self, reference: Self) -> f64 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "A ratio of processor times needs no more than 52 bits of either."
        )]
        let (measured, reference) = (self.0 as f64, reference.0.max(1) as f64);
        measured / reference
    }
}

/// Runs `run` on this thread and returns its result with the processor
/// time it took. Its wall-clock time must stay within [`HANG_GUARD`].
pub(crate) fn processor_time<R>(
    what: impl fmt::Display,
    run: impl FnOnce() -> R,
) -> (R, ProcessorTime) {
    let wall = Instant::now();
    let start = ProcessorTime::now();
    let result = run();
    let time = start.elapsed();
    let elapsed = wall.elapsed();
    assert!(
        elapsed < HANG_GUARD,
        "{what} took {elapsed:?} of wall-clock time"
    );
    (result, time)
}

/// Asserts that `measured` takes less than `bound` times the processor
/// time of `reference` in one of [`TRIES`] tries, each running `reference`
/// and then `measured` on this thread. Each returns the processor time of
/// the part it measures, which [`processor_time`] takes, so that building
/// the input stays out of the comparison. Each measured part should take
/// some tens of milliseconds at least, so that the clock's resolution and a
/// page fault more or less do not decide the ratio.
pub(crate) fn assert_cost_ratio(
    what: impl fmt::Display,
    bound: f64,
    mut reference: impl FnMut() -> ProcessorTime,
    mut measured: impl FnMut() -> ProcessorTime,
) {
    let mut ratios = [0.0; TRIES];
    for ratio in &mut ratios {
        let reference = reference();
        *ratio = measured().ratio(reference);
        eprintln!("{what}: {ratio:.2} times the reference's processor time (bound {bound})");
        if *ratio < bound {
            return;
        }
    }
    panic!("{what} took {ratios:.2?} times its reference's processor time, against {bound}");
}

/// Asserts that `run`, which builds an input of the size it is given and
/// returns the processor time of the part it measures, costs less than
/// [`QUADRUPLE_BOUND`] times as much at `size` as at a quarter of `size`:
/// four times the input may cost four times as much, and a cost that grows
/// with the square of the input sixteen times. A quarter of `size` should
/// still cost some tens of milliseconds.
pub(crate) fn assert_linear_cost(
    what: impl fmt::Display,
    size: usize,
    run: impl Fn(usize) -> ProcessorTime,
) {
    assert_cost_ratio(
        format_args!("{what} at {size} against {}", size / 4),
        QUADRUPLE_BOUND,
        || run(size / 4),
        || run(size),
    );
}

/// The most processor time [`assert_linear_cost`] lets four times the
/// input take, as a multiple of the time the input takes: between the four
/// of a linear cost and the sixteen of a quadratic one.
pub(crate) const QUADRUPLE_BOUND: f64 = 8.0;

/// [`processor_time`] of `run`, without its result.
pub(crate) fn cost(what: impl fmt::Display, run: impl FnOnce()) -> ProcessorTime {
    processor_time(what, run).1
}

/// The calling thread's processor time in this module's unit.
#[cfg(unix)]
fn thread_processor_time() -> u64 {
    let mut time = libc::timespec {
        tv_sec:  0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is a live, writable `timespec`, and every Unix target
    // bcc builds for has the thread clock.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) };
    assert_eq!(status, 0, "{}", std::io::Error::last_os_error());
    let seconds = u64::try_from(time.tv_sec).expect("a thread's processor time is not negative");
    let nanoseconds =
        u64::try_from(time.tv_nsec).expect("a thread's processor time is not negative");
    seconds * 1_000_000_000 + nanoseconds
}

/// The calling thread's processor time in this module's unit.
#[cfg(windows)]
fn thread_processor_time() -> u64 {
    use windows_sys::Win32::System::{
        Threading::GetCurrentThread,
        WindowsProgramming::QueryThreadCycleTime,
    };
    // SAFETY: the call has no preconditions; its pseudo-handle names the
    // calling thread and needs no closing.
    let thread = unsafe { GetCurrentThread() };
    let mut cycles = 0;
    // SAFETY: `thread` names the calling thread, and `cycles` is a live,
    // writable `u64`.
    let succeeded = unsafe { QueryThreadCycleTime(thread, &raw mut cycles) };
    assert_ne!(succeeded, 0, "{}", std::io::Error::last_os_error());
    cycles
}
