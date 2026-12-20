//! Keeps transparent huge pages out of a test binary's process tree.
//!
//! bcc advises an arena region as transparent huge pages once it needs
//! more than 8 MiB (`util/memory/vm.rs`). Until 20 December 2026 it
//! advised every region as soon as it was reserved, so the first byte a
//! compilation wrote to a region made the kernel find and zero a whole
//! 2 MiB page: on 19 December 2026 a compilation of a small file took
//! 11.5 ms of processor time with huge pages and 5 ms without, and without
//! them the unit and integration tests' processor time fell by 28% and 23%
//! (`docs/research/test-suite-time-2026-12-19.md`). Small compilations no
//! longer ask for them (`docs/research/startup-cost-2026-12-20.md`), but the
//! tests' large inputs still would, and on a host whose free memory is
//! fragmented each of their huge-page faults stalls in a failed compaction.
//!
//! The kernel's per-process switch (`PR_SET_THP_DISABLE`) is inherited by
//! every child and kept across `execve`, so setting it once, before any test
//! starts, covers the test binary's own compilations and each compiler,
//! reference compiler and program its tests run. It changes only how the
//! kernel backs the pages: `madvise` still accepts the advice, so bcc
//! commits whole huge pages as on any host. Two tests allow them for the
//! compiler they run, as users do (`arena_regions_are_eligible_for_huge_pages`
//! and `small_compilations_ask_for_no_huge_pages` in `compile_resources`),
//! whose other compilations already ran without them, for peaks that do not
//! depend on the host.

/// Runs [`disable`] when the test binary loads, before libtest starts a
/// test: the C runtime calls each `.init_array` entry ahead of `main`.
#[cfg(target_os = "linux")]
#[used]
#[unsafe(link_section = ".init_array")]
static DISABLE_AT_LOAD: extern "C" fn() = disable;

/// Turns transparent huge pages off for this process and its descendants.
/// A kernel that refuses leaves them on, which costs only time.
#[cfg(target_os = "linux")]
extern "C" fn disable() {
    // SAFETY: `PR_SET_THP_DISABLE` takes integer arguments only and changes
    // no memory of this process.
    _ = unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, 1, 0, 0, 0) };
}
