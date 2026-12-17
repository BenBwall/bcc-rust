//! A memory trace for audits of what a compilation holds, built only with
//! the `memory-trace` feature
//! (`docs/research/compile-memory-audit-2026-12-17.md`).
//!
//! Every region is labelled where it is reserved: an arena's by the place
//! that created the arena ([`Bump::new`](super::bump::Bump::new) tracks its
//! caller), a large block's by its arena's, and a region vector's by its
//! element type. Arenas also count the bytes they hand out by type (an
//! allocation through the `Allocator` interface, as vectors and hash tables
//! make, has no type and counts by alignment) and the bytes that blocks
//! freed out of order, such as the ones a growing table outgrew, leave
//! behind. [`checkpoint`] prints the live regions with their committed and
//! resident bytes, the process's resident set and peak, and the C heap,
//! when the environment variable `BCC_MEMORY_TRACE` is set; with
//! `BCC_MEMORY_TRACE=types` it also prints the per-type totals, the
//! abandoned bytes, and the compiler frames behind every block or abandoned
//! copy of [`SITE_BYTES`] or more ([`site`]).
//!
//! The full report needs Linux: resident bytes come from `mincore` and
//! `/proc/self/status`, and the C heap from glibc's `mallinfo2` (0 under
//! other C libraries). Other Unix systems print committed bytes as
//! resident and 0 for the process and the heap. Windows reads no
//! environment variable and prints nothing; the feature still builds there.
//!
//! The per-type and per-region tables are fixed arrays, so they allocate
//! nothing; a table that fills counts the rest under its last entry. Only
//! the call sites, recorded under `types`, keep backtraces on the C heap.
//! Everything is per thread, as regions are.

use std::{
    cell::{
        Cell,
        RefCell,
    },
    hash::{
        Hash as _,
        Hasher as _,
    },
    io::Write as _,
    panic::Location,
};

/// What a region holds, for the report.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    Unknown,
    /// An arena created at this place.
    Arena(&'static Location<'static>),
    /// A large block of the arena created at this place.
    Large(&'static Location<'static>),
    /// A region vector of this element type.
    Vector(&'static str),
}

#[derive(Clone, Copy)]
struct Region {
    base:      usize,
    committed: usize,
    label:     Label,
}

#[derive(Clone, Copy)]
struct Kind {
    arena: Option<&'static Location<'static>>,
    name:  &'static str,
    /// Alignment of an untyped allocation, 0 for a typed one.
    align: usize,
    bytes: usize,
    count: usize,
}

const REGIONS: usize = 1024;
const KINDS: usize = 4096;

const NO_REGION: Region = Region {
    base:      0,
    committed: 0,
    label:     Label::Unknown,
};

const NO_KIND: Kind = Kind {
    arena: None,
    name:  "",
    align: 0,
    bytes: 0,
    count: 0,
};

thread_local! {
    static PENDING: Cell<Label> = const { Cell::new(Label::Unknown) };
    static COUNT: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    static LIVE: RefCell<[Region; REGIONS]> = const { RefCell::new([NO_REGION; REGIONS]) };
    static KINDS_SEEN: RefCell<[Kind; KINDS]> = const { RefCell::new([NO_KIND; KINDS]) };
    static ABANDONED: RefCell<[(Option<&'static Location<'static>>, usize); 256]> =
        const { RefCell::new([(None, 0); 256]) };
}

/// Labels the next region this thread reserves.
pub(crate) fn label_next(label: Label) {
    PENDING.set(label);
}

/// Records a region reserved at `base`, with the pending label.
pub(crate) fn reserved(base: usize) {
    let label = PENDING.replace(Label::Unknown);
    let (live, peak) = COUNT.get();
    COUNT.set((live + 1, peak.max(live + 1)));
    LIVE.with_borrow_mut(|live| {
        if let Some(slot) = live.iter_mut().find(|region| region.base == 0) {
            *slot = Region {
                base,
                committed: 0,
                label,
            };
        }
    });
}

/// Records that the region at `base` now commits `committed` bytes.
pub(crate) fn committed(base: usize, committed: usize) {
    LIVE.with_borrow_mut(|live| {
        if let Some(region) = live.iter_mut().find(|region| region.base == base) {
            region.committed = committed;
        }
    });
}

/// Records that the region at `base` was released.
pub(crate) fn released(base: usize) {
    COUNT.set((COUNT.get().0 - 1, COUNT.get().1));
    LIVE.with_borrow_mut(|live| {
        if let Some(region) = live.iter_mut().find(|region| region.base == base) {
            *region = NO_REGION;
        }
    });
}

/// Counts `bytes` handed out by the arena created at `arena`, of type
/// `name`, or untyped with alignment `align` when `name` is empty.
pub(crate) fn allocated(
    arena: Option<&'static Location<'static>>,
    name: &'static str,
    align: usize,
    bytes: usize,
) {
    KINDS_SEEN.with_borrow_mut(|kinds| {
        let same = |kind: &Kind| {
            kind.align == align
                && kind.name == name
                && match (kind.arena, arena) {
                    | (Some(a), Some(b)) => (a.file(), a.line()) == (b.file(), b.line()),
                    | (None, None) => true,
                    | _ => false,
                }
        };
        let mut hasher = rustc_hash::FxHasher::default();
        name.hash(&mut hasher);
        align.hash(&mut hasher);
        arena
            .map(|site| (site.file(), site.line()))
            .hash(&mut hasher);
        let start = usize::try_from(hasher.finish() % KINDS as u64).unwrap_or(0);
        let index = (0..KINDS)
            .map(|step| (start + step) % KINDS)
            .find(|&index| kinds[index].count == 0 || same(&kinds[index]))
            .unwrap_or(KINDS - 1);
        let kind = &mut kinds[index];
        if kind.count == 0 {
            *kind = Kind {
                arena,
                name,
                align,
                bytes: 0,
                count: 0,
            };
        }
        kind.bytes += bytes;
        kind.count += 1;
    });
}

/// Counts `bytes` an arena left behind when a block grew by copying or was
/// freed out of order.
pub(crate) fn abandoned(arena: Option<&'static Location<'static>>, bytes: usize) {
    ABANDONED.with_borrow_mut(|table| {
        let index = table
            .iter()
            .position(|(site, total)| {
                *total == 0
                    || match (site, arena) {
                        | (Some(a), Some(b)) => std::ptr::eq(*a, b),
                        | (None, None) => true,
                        | _ => false,
                    }
            })
            .unwrap_or(table.len() - 1);
        table[index].0 = arena;
        table[index].1 += bytes;
    });
}

/// Big blocks and abandoned copies by the compiler frames that asked for
/// them: (kind, frames, bytes, events).
#[expect(
    clippy::disallowed_types,
    reason = "The trace keeps its backtraces on the heap, apart from the arenas it measures."
)]
type Sites = Vec<(&'static str, String, usize, usize)>;

thread_local! {
    static SITES: RefCell<Sites> = const { RefCell::new(Sites::new()) };
}

/// The smallest block or abandoned copy whose callers the trace records.
const SITE_BYTES: usize = 64 << 10;

/// Records the compiler frames that asked for `bytes` of `kind` ("block"
/// or "abandoned"), when the size is worth a backtrace and the types
/// report is on.
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "Backtraces are formatted on the heap, apart from the arenas the trace measures."
)]
pub(crate) fn site(kind: &'static str, bytes: usize) {
    if bytes < SITE_BYTES || !requested().1 {
        return;
    }
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    let mut frames = String::new();
    let mut taken = 0;
    for line in trace.lines() {
        let line = line.trim();
        let Some((_, name)) = line.split_once(": ") else {
            continue;
        };
        if !name.contains("bcc_rust::")
            || ["hashbrown", "allocator_api2", "core::", "alloc::", "std::"]
                .iter()
                .any(|skip| name.trim_start_matches('<').starts_with(skip))
            || [
                "util::memory",
                "util::bump",
                "util::collections",
                "util::trace",
            ]
            .iter()
            .any(|skip| name.contains(skip))
        {
            continue;
        }
        let name = name.rsplit_once("::h").map_or(name, |(head, _)| head);
        let name = name.replace("bcc_rust::translation_phases::", "");
        if taken > 0 {
            frames.push_str(" < ");
        }
        frames.push_str(&name);
        taken += 1;
        if taken == 3 {
            break;
        }
    }
    SITES.with_borrow_mut(|sites| {
        if let Some(entry) = sites
            .iter_mut()
            .find(|entry| entry.0 == kind && entry.1 == frames)
        {
            entry.2 += bytes;
            entry.3 += 1;
        } else {
            sites.push((kind, frames, bytes, 1));
        }
    });
}

/// Whether `BCC_MEMORY_TRACE` asks for a report, and for types too.
fn requested() -> (bool, bool) {
    #[cfg(unix)]
    {
        // SAFETY: the name is a NUL-terminated literal; the result is read
        // before anything could change the environment.
        let value = unsafe { libc::getenv(c"BCC_MEMORY_TRACE".as_ptr()) };
        if value.is_null() {
            return (false, false);
        }
        // SAFETY: getenv returned a NUL-terminated string.
        let value = unsafe { std::ffi::CStr::from_ptr(value) };
        (true, value.to_bytes() == b"types")
    }
    #[cfg(not(unix))]
    (false, false)
}

/// Prints the report described in the module documentation, headed
/// `name`, if `BCC_MEMORY_TRACE` is set.
#[expect(
    let_underscore_drop,
    reason = "A report that cannot be written is lost, as the program's stderr is."
)]
pub(crate) fn checkpoint(name: &str) {
    let (report, types) = requested();
    if !report {
        return;
    }
    let mut out = std::io::stderr().lock();
    let (rss, hwm) = process_resident();
    let heap = heap_bytes();
    let mut regions = 0;
    let mut resident_total = 0;
    LIVE.with_borrow(|live| {
        for region in live.iter().filter(|region| region.base != 0) {
            let resident = resident_bytes(region.base, region.committed);
            regions += region.committed;
            resident_total += resident;
        }
    });
    _ = writeln!(
        out,
        "memory-trace {name}: rss {} KiB, peak {} KiB, heap {} KiB, regions committed {} KiB \
         resident {} KiB, regions live {} peak {}",
        rss >> 10,
        hwm >> 10,
        heap >> 10,
        regions >> 10,
        resident_total >> 10,
        COUNT.get().0,
        COUNT.get().1
    );
    LIVE.with_borrow(|live| {
        for region in live.iter().filter(|region| region.base != 0) {
            let resident = resident_bytes(region.base, region.committed);
            _ = write!(
                out,
                "  region {:>9} KiB committed {:>9} KiB resident  ",
                region.committed >> 10,
                resident >> 10
            );
            _ = match region.label {
                | Label::Unknown => writeln!(out, "unknown"),
                | Label::Arena(site) => writeln!(out, "arena {site}"),
                | Label::Large(site) => writeln!(out, "large block of {site}"),
                | Label::Vector(name) => writeln!(out, "vector of {name}"),
            };
        }
    });
    if types {
        ABANDONED.with_borrow(|table| {
            for (site, bytes) in table.iter().filter(|(_, bytes)| *bytes != 0) {
                _ = match site {
                    | Some(site) => writeln!(out, "  abandoned {:>9} KiB in {site}", bytes >> 10),
                    | None => writeln!(out, "  abandoned {:>9} KiB", bytes >> 10),
                };
            }
        });
        SITES.with_borrow(|sites| {
            for (kind, frames, bytes, events) in sites {
                _ = writeln!(
                    out,
                    "  site {:>9} KiB {events:>7} {kind}  {frames}",
                    bytes >> 10
                );
            }
        });
        KINDS_SEEN.with_borrow(|kinds| {
            for kind in kinds
                .iter()
                .filter(|kind| kind.count != 0 && kind.bytes >= 64 << 10)
            {
                _ = write!(
                    out,
                    "  type {:>9} KiB {:>9} allocations  ",
                    kind.bytes >> 10,
                    kind.count
                );
                if kind.name.is_empty() {
                    _ = write!(out, "untyped align {}", kind.align);
                } else {
                    _ = write!(out, "{}", kind.name);
                }
                _ = match kind.arena {
                    | Some(site) => writeln!(out, " in {site}"),
                    | None => writeln!(out),
                };
            }
        });
    }
}

/// The process's resident set and its peak, from `/proc/self/status`.
fn process_resident() -> (usize, usize) {
    #[cfg(target_os = "linux")]
    {
        use std::io::Read as _;
        let mut buffer = [0_u8; 8192];
        let Ok(mut file) = std::fs::File::open("/proc/self/status") else {
            return (0, 0);
        };
        let mut length = 0;
        while let Ok(read) = file.read(&mut buffer[length..]) {
            if read == 0 || length + read == buffer.len() {
                break;
            }
            length += read;
        }
        let text = std::str::from_utf8(&buffer[..length]).unwrap_or("");
        let field = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(name))
                .and_then(|rest| rest.split_whitespace().next()?.parse::<usize>().ok())
                .map_or(0, |kilobytes| kilobytes << 10)
        };
        (field("VmRSS:"), field("VmHWM:"))
    }
    #[cfg(not(target_os = "linux"))]
    (0, 0)
}

/// The bytes of `[base, base + bytes)` resident now, by `mincore`.
fn resident_bytes(base: usize, bytes: usize) -> usize {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: sysconf reads the page size and does not access memory.
        let Ok(page) = usize::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }) else {
            return bytes;
        };
        let mut vector = [0_u8; 4096];
        let mut resident = 0;
        let mut offset = 0;
        while offset < bytes {
            let length = (bytes - offset).min(vector.len() * page);
            // SAFETY: the range lies in a live region's committed prefix,
            // and the vector holds one byte for each of its pages.
            let status = unsafe {
                libc::mincore(
                    (base + offset) as *mut libc::c_void,
                    length,
                    vector.as_mut_ptr(),
                )
            };
            if status != 0 {
                return 0;
            }
            resident += vector[..length.div_ceil(page)]
                .iter()
                .filter(|&&state| state & 1 != 0)
                .count()
                * page;
            offset += length;
        }
        resident
    }
    #[cfg(not(target_os = "linux"))]
    {
        _ = base;
        bytes
    }
}

/// The C heap's bytes in use (LLVM's, and the standard library's).
fn heap_bytes() -> usize {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: mallinfo2 only reads the allocator's statistics.
        let info = unsafe { libc::mallinfo2() };
        info.uordblks + info.hblkhd
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    0
}
