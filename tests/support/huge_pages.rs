//! Keeps transparent huge pages out of a test binary's process tree.
//!
//! bcc advises each of its arena regions as transparent huge pages
//! (`util/memory/vm.rs`), so the first byte a compilation writes to a region
//! makes the kernel find and zero a whole 2 MiB page. A compilation of a
//! small file touches about a dozen regions: on 19 December 2026 one took
//! 11.5 ms of processor time with huge pages and 5 ms without, most of the
//! difference in the kernel. The unit tests compile thousands of units in
//! process and the integration tests run about 48,000 compilations, and
//! without huge pages their processor time fell by 28% and 23%
//! (`docs/research/test-suite-time-2026-12-19.md`).
//!
//! The kernel's per-process switch (`PR_SET_THP_DISABLE`) is inherited by
//! every child and kept across `execve`, so setting it once, before any test
//! starts, covers the test binary's own compilations and each compiler,
//! reference compiler and program its tests run. It changes only how the
//! kernel backs the pages: `madvise` still accepts the advice, so bcc
//! commits whole huge pages as on any host. One test allows them for the
//! compiler it runs, as users do (`arena_regions_are_eligible_for_huge_pages`
//! in `compile_resources`), whose other compilations already ran without
//! them, for peaks that do not depend on the host.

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
