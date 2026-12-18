//! Native compilation worker stacks with a fixed, lazily backed reservation.
//!
//! Linux supplies a guarded `MAP_NORESERVE` mapping to pthreads. Windows asks
//! `CreateThread` to reserve the requested size and lets its guard commit
//! pages. Compiler calls have no stack-growth checks. Neither implementation
//! moves active frames or catches overflow; exhausting the reservation remains
//! fatal; the parser's nesting limit keeps recursion far inside it. Other
//! platforms use a standard thread with a stack of the requested size. The
//! callback and its arenas live on the worker, and completion is synchronous.

#[cfg(target_os = "linux")]
#[path = "compilation_stack/linux.rs"]
mod linux;
#[path = "compilation_stack/telemetry.rs"]
mod telemetry;
#[cfg(windows)]
#[path = "compilation_stack/windows.rs"]
mod windows;

use std::{
    io,
    panic::{
        self,
        AssertUnwindSafe,
    },
    thread,
};

pub(crate) use telemetry::{
    Faults,
    Snapshot,
};

/// Runs one borrowed, sendable callback and joins before returning. Panics are
/// captured inside the native entry point and resumed on the calling thread.
pub(crate) fn run<F, R>(bytes: usize, callback: F) -> io::Result<R>
where
    F: FnOnce(Bounds) -> R + Send,
    R: Send,
{
    #[cfg(target_os = "linux")]
    return linux::run(bytes, callback);
    #[cfg(windows)]
    return windows::run(bytes, callback);
    #[cfg(not(any(target_os = "linux", windows)))]
    return portable_run(bytes, callback);
}

/// Other platforms: the standard thread builder's stack of `bytes`, which
/// their thread libraries also back lazily. Its base is not reported.
#[cfg(not(any(target_os = "linux", windows)))]
fn portable_run<F, R>(bytes: usize, callback: F) -> io::Result<R>
where
    F: FnOnce(Bounds) -> R + Send,
    R: Send,
{
    let bounds = Bounds {
        base: 0,
        bytes,
        guard_bytes: 0,
    };
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .name("compilation".into())
            .stack_size(bytes)
            .spawn_scoped(scope, move || callback(bounds))?;
        Ok(worker
            .join()
            .unwrap_or_else(|payload| panic::resume_unwind(payload)))
    })
}

thread_local! {
    /// The running worker's stack, while a callback runs on one.
    static WORKER: std::cell::Cell<Option<Bounds>> = const { std::cell::Cell::new(None) };
}

/// Returns to the operating system the pages of the compilation worker's
/// stack below the caller's frame, which a phase that recursed deeply left
/// resident: the parser's recursion over a unit nested 2^16 levels deep
/// touches hundreds of MiB that would otherwise stay resident through every
/// later phase. Linux discards them (`MADV_DONTNEED`); the next recursion
/// that reaches them faults in zeroed pages again. Elsewhere, and off the
/// worker, this does nothing: Windows commits stack pages behind a moving
/// guard page that decommitting them would break.
pub(crate) fn release_unused() {
    #[cfg(target_os = "linux")]
    if let Some(bounds) = WORKER.get() {
        linux::release_below_caller(bounds);
    }
}

/// Usable address interval, excluding explicit Linux guards. Windows fills
/// the interval from `VirtualQuery` on the worker's actual stack reservation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) base:        usize,
    pub(crate) bytes:       usize,
    pub(crate) guard_bytes: usize,
}

impl Bounds {
    fn contains(self, address: usize) -> bool {
        address >= self.base && address - self.base < self.bytes
    }
}

/// Parent-owned packet is never accessed by the parent between native thread
/// creation and successful join. Both native entry points contain all unwinds.
struct Packet<F, R> {
    callback: Option<F>,
    result:   Option<thread::Result<R>>,
    bounds:   Bounds,
}

impl<F, R> Packet<F, R>
where
    F: FnOnce(Bounds) -> R,
{
    fn invoke(&mut self) {
        self.result = Some(panic::catch_unwind(AssertUnwindSafe(|| {
            #[cfg(windows)]
            {
                self.bounds = windows::current_bounds().expect("query native stack reservation");
            }
            let marker = 0_u8;
            assert!(
                self.bounds.contains((&raw const marker).addr()),
                "worker must use reserved stack"
            );
            WORKER.set(Some(self.bounds));
            let result = self.callback.take().expect("one worker invocation")(self.bounds);
            WORKER.set(None);
            result
        })));
    }

    fn finish(self) -> R {
        match self.result.expect("joined worker supplied a result") {
            | Ok(value) => value,
            | Err(payload) => panic::resume_unwind(payload),
        }
    }
}

#[cfg(test)]
#[cfg(any(target_os = "linux", windows))]
mod tests {
    use super::*;

    #[test]
    fn borrows_and_returns_on_a_lazy_stack() {
        let source = [1, 2, 3];
        let (sum, snapshot) = run(1024 * 1024 * 1024, |bounds| {
            (source.iter().sum::<usize>(), bounds.snapshot())
        })
        .expect("reserve and join stack");
        assert_eq!(sum, 6);
        #[cfg(target_os = "linux")]
        assert!(
            snapshot.resident_bytes < 4 * 1024 * 1024,
            "reservation must not be eagerly resident"
        );
        assert!(snapshot.writable_bytes > 0, "worker stack is writable");
        #[cfg(target_os = "linux")]
        assert!(
            snapshot.noreserve,
            "Linux mapping must bypass reservation commit accounting"
        );
    }

    #[test]
    fn propagates_panics_after_join() {
        let result = panic::catch_unwind(|| {
            run(1024 * 1024, |_| panic!("worker failure")).expect("start worker")
        })
        .expect_err("worker panic must reach caller");
        assert_eq!(result.downcast_ref::<&str>(), Some(&"worker failure"));
    }

    #[test]
    fn rejects_unrepresentable_reservations() {
        let error = run(usize::MAX, |_| ()).expect_err("invalid stack size");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
