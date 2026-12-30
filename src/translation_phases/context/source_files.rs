//! Loads and interns source files, configures header searches, and keeps
//! original text and lazy line indices for diagnostics. Presumed filenames
//! refer back to the physical source bytes. The context's [`FileSystem`]
//! decides whether lookups and reads reach the host's files or only
//! in-memory ones.
//!
//! C99: phases 1-7, §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.
//! Diagnostic locations: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
//! Directive interpretation remains in preprocessing.

#[cfg(feature = "native")]
use std::time::SystemTime;
use std::{
    cell::OnceCell,
    ffi::OsStr,
    io::Read,
    path::Path,
};

use rustc_hash::FxBuildHasher;

use super::{
    Context,
    source_text::SourceText,
};
use crate::{
    headers::HeaderSearch,
    translation_phases::{
        ErrorSeverity,
        provenance::{
            SourceVector,
            SourceVectors,
        },
    },
    util::bump::{
        ArenaSet,
        ArenaString,
        ArenaVec,
        Bump,
    },
};

/// The name the driver gives standard input read as a source file (`-`),
/// as Clang and GCC name it in diagnostics and `__FILE__`.
pub(crate) const STDIN_NAME: &str = "<stdin>";

impl<'tu> Context<'tu> {
    /// Reads and retains an included file without a temporary heap string.
    pub(crate) fn read_source_file(&mut self, index: u32) -> std::io::Result<&'tu str> {
        if let Some(text) = crate::headers::embedded_path(self.get_source_file(index)) {
            let text = if let Some((before, after)) = text.split_once("@MB_LEN_MAX@") {
                use std::fmt::Write as _;
                let mut rendered = ArenaString::new_in(self.tu);
                write!(
                    rendered,
                    "{before}{}{after}",
                    self.configuration.target().layout().mb_len_max
                )
                .unwrap();
                rendered.into_str()
            } else {
                text
            };
            self.record_arena_source_text(index, text);
            return Ok(text);
        }
        let path = self.get_source_file(index);
        let text = match self.file_system {
            | FileSystem::Host => {
                let (text, raw_bytes) = self.tu.read_to_str_lossy(path)?;
                self.raw_source_bytes |= raw_bytes;
                text
            },
            | FileSystem::InMemory(_) => self.in_memory_file(path).ok_or_else(not_found)?,
        };
        self.record_arena_source_text(index, text);
        Ok(text)
    }

    /// The files whose text was read for this translation unit, in the
    /// order they were opened: the main file and every header an
    /// `#include` reached. Presumed names, synthetic sources and the
    /// embedded resource headers are left out. Dependency output (`-M`,
    /// `-MD`) lists them.
    /// C99: source file inclusion, §6.10.2, pp. 149-150; PDF pp. 161-162.
    pub(crate) fn opened_source_files(&self) -> impl Iterator<Item = (u32, &'tu Path)> + '_ {
        self.source_texts
            .iter()
            .enumerate()
            .filter(|(_, text)| text.is_some())
            .filter_map(|(index, _)| {
                let index = u32::try_from(index).ok()?;
                let path = self.source_files[index];
                (!self.presumed_files.contains_key(&index)
                    && !path.starts_with(crate::headers::DIRECTORY)
                    && !path.starts_with(crate::headers::WASI_DIRECTORY)
                    && path.is_file())
                .then_some((index, path))
            })
    }

    /// Whether `path` names a file that can be included or embedded. Only
    /// [`FileSystem::Host`] asks the host.
    pub(crate) fn file_exists(&self, path: &Path) -> bool {
        match self.file_system {
            | FileSystem::Host => path.is_file(),
            | FileSystem::InMemory(_) => self.in_memory_file(path).is_some(),
        }
    }

    /// Opens the `#embed` resource at `path`, with its length in bytes.
    pub(crate) fn open_resource(&self, path: &Path) -> std::io::Result<(Resource<'tu>, u64)> {
        match self.file_system {
            | FileSystem::Host => {
                let file = std::fs::File::open(path)?;
                let length = file.metadata()?.len();
                Ok((Resource::Host(file), length))
            },
            | FileSystem::InMemory(_) => {
                let bytes = self.in_memory_file(path).ok_or_else(not_found)?.as_bytes();
                Ok((Resource::InMemory(bytes), bytes.len() as u64))
            },
        }
    }

    /// What makes the host file at source file `index` the file it is,
    /// whatever path reached it: its device and inode, as GCC and Clang tell
    /// a header `#pragma once` marked from another path to it. Elsewhere, and
    /// in memory, the path alone.
    pub(crate) fn file_identity(&self, index: u32) -> (u64, u64) {
        let host = matches!(self.file_system, FileSystem::Host);
        #[cfg(unix)]
        if host {
            use std::os::unix::fs::MetadataExt as _;
            if let Ok(metadata) = std::fs::metadata(self.get_source_file(index)) {
                return (metadata.dev(), metadata.ino());
            }
        }
        #[cfg(not(unix))]
        let _ = host;
        (u64::MAX, u64::from(index))
    }

    /// The length of the `#embed` resource at `path`, if it can be read.
    pub(crate) fn resource_length(&self, path: &Path) -> Option<u64> {
        match self.file_system {
            | FileSystem::Host => std::fs::metadata(path).ok().map(|metadata| metadata.len()),
            | FileSystem::InMemory(_) => self.in_memory_file(path).map(|text| text.len() as u64),
        }
    }

    /// When the file at `path` was last modified, if it has such a time.
    #[cfg(feature = "native")]
    pub(crate) fn source_modification_time(&self, path: &Path) -> Option<SystemTime> {
        match self.file_system {
            | FileSystem::Host => std::fs::metadata(path)
                .and_then(|file| file.modified())
                .ok(),
            | FileSystem::InMemory(_) => None,
        }
    }

    /// Whether the source files `a` and `b` have one size, modification time
    /// and text: how GCC knows a once-only header read under another name
    /// (`should_stack_file` in GCC 14's `libcpp/files.cc`).
    #[cfg(feature = "native")]
    pub(crate) fn same_file_contents(&mut self, a: u32, b: u32) -> bool {
        let (left, right) = (self.get_source_file(a), self.get_source_file(b));
        let (Some(left_time), Some(right_time)) = (
            self.source_modification_time(left),
            self.source_modification_time(right),
        ) else {
            return false;
        };
        if left_time != right_time || self.resource_length(left) != self.resource_length(right) {
            return false;
        }
        match (self.read_source_file(a), self.read_source_file(b)) {
            | (Ok(left), Ok(right)) => left == right,
            | _ => false,
        }
    }

    /// The text of the in-memory file at `path`, if there is one.
    fn in_memory_file(&self, path: &Path) -> Option<&'tu str> {
        let FileSystem::InMemory(files) = self.file_system else {
            return None;
        };
        files
            .iter()
            .find(|&&(name, _)| name == path)
            .map(|&(_, text)| text)
    }

    pub(crate) fn intern_source_file(&mut self, path: &Path) -> u32 {
        let tu = self.tu;
        self.source_files
            .intern_by(path, || Self::alloc_path(tu, path))
    }

    pub(crate) fn record_arena_source_text(&mut self, index: u32, text: &'tu str) {
        let index = index as usize;
        if self.source_texts.len() <= index {
            self.source_texts.resize_with(index + 1, || None);
        }
        self.source_texts[index] = Some(SourceText {
            text,
            line_starts: OnceCell::new(),
        });
    }

    /// Records where headers are searched for, in order. As in GCC and
    /// Clang, an `-I` entry that duplicates a system entry is dropped so the
    /// directory stays a system directory, and each group keeps only the
    /// first of its own duplicates; path equality ignores redundant `.`
    /// components. The `-iquote` group is a separate chain that `<…>`
    /// lookup skips, so, as in Clang, its entries stay user entries. C99:
    /// implementation-defined places, §6.10.2p2-3, pp. 149-150; PDF pp.
    /// 161-162.
    pub(crate) fn set_header_search(&mut self, search: HeaderSearch<'_>) {
        let resource = search
            .resource
            .then_some(Path::new(crate::headers::DIRECTORY));
        let tu = self.tu;
        let system = search
            .system
            .iter()
            .copied()
            .chain(resource)
            .chain(search.after.iter().copied());
        let mut system_paths = ArenaSet::with_hasher_in(FxBuildHasher, tu);
        system_paths.extend(system.clone());
        let mut seen = ArenaSet::with_hasher_in(FxBuildHasher, tu);
        let mut directories = ArenaVec::new_in(tu);
        for (index, group) in [search.quote, search.angled].into_iter().enumerate() {
            let quote = index == 0;
            seen.clear();
            for &path in group {
                if (quote || !system_paths.contains(path)) && seen.insert(path) {
                    directories.push(Self::alloc_path(tu, path));
                }
            }
            if quote {
                self.quote_include_count = directories.len();
            }
        }
        self.system_include_start = directories.len();
        for path in system {
            if seen.insert(path) {
                directories.push(Self::alloc_path(tu, path));
            }
        }
        self.include_directories = directories.leak();
    }

    /// Gives a presumed filename its own identity without interning it as an
    /// opened file. Its system-header classification follows `physical`;
    /// its rendered name remains `path`.
    /// C99: §6.10.4 paragraph 4, p. 158; PDF p. 170.
    pub(crate) fn add_presumed_source_file(&mut self, path: &Path, physical: u32) -> u32 {
        let index = self
            .source_files
            .push_unindexed(Self::alloc_path(self.tu, path));
        _ = self.presumed_files.insert(index, physical);
        index
    }

    /// Stable virtual paths do not depend on the host's path separator.
    /// C99: implementation-defined headers §6.10.2p2-3, pp. 149-150;
    /// PDF pp. 161-162.
    pub(crate) fn intern_builtin_header(&mut self, directory: &Path, name: &Path) -> u32 {
        use std::fmt::Write as _;
        let mut path = ArenaString::new_in(self.tu);
        write!(path, "{}/{}", directory.display(), name.display()).unwrap();
        let index = self.intern_source_file(Path::new(&*path));
        _ = self.builtin_headers.insert(index, ());
        index
    }

    /// Whether `file` (a physical source file) is one of bcc's embedded
    /// headers, as header search found it, rather than a file on disk
    /// whose path happens to look like one.
    /// C99: implementation-defined headers §6.10.2p2-3, pp. 149-150;
    /// PDF pp. 161-162.
    pub(crate) fn is_builtin_header(&self, file: u32) -> bool {
        self.builtin_headers.contains_key(&file)
    }

    /// Registers synthetic source text under a fresh identity, even when
    /// `path` names an earlier input, so diagnostics retained from each
    /// input keep quoting their own text.
    pub(crate) fn add_synthetic_source_file(&mut self, path: &Path, text: &'tu str) -> u32 {
        let index = self
            .source_files
            .push_unindexed(Self::alloc_path(self.tu, path));
        self.record_arena_source_text(index, text);
        index
    }

    /// Records `file` as the predefined macros' file, whose macros are
    /// system macros ([`Self::in_system_header`]).
    pub(crate) fn mark_predefined_source_file(&mut self, file: u32) {
        self.predefined_source_file = Some(file);
    }

    /// Makes `file` a system header from byte `from` on. GCC extension
    /// over the implementation-defined header places of C99 §6.10.2p2-3,
    /// pp. 149-150; PDF pp. 161-162.
    pub(crate) fn mark_system_header(&mut self, file: u32, from: u32) {
        let start = self.system_headers.entry(file).or_insert(from);
        *start = (*start).min(from);
    }

    /// Starts or ends the system-header region of physical `file` at byte
    /// `at`, where a GNU line marker appears: one with
    /// flag 3 starts a region, or continues the open one; one without ends
    /// it. A header that is a system header by its directory or its pragma
    /// stays one.
    /// GNU extension: GCC preprocessor manual, "Preprocessor Output",
    /// <https://gcc.gnu.org/onlinedocs/cpp/Preprocessor-Output.html>, over
    /// the implementation-defined header places of C99 §6.10.2p2-3,
    /// pp. 149-150; PDF pp. 161-162.
    pub(crate) fn mark_system_region(&mut self, file: u32, at: u32, system: bool) {
        let open = self
            .system_regions
            .iter_mut()
            .rev()
            .find(|region| region.physical == file && region.end == u32::MAX);
        match open {
            | Some(_) if system => {},
            | Some(region) => region.end = at,
            | None if system => self.system_regions.push(super::SystemRegion {
                physical: file,
                start:    at,
                end:      u32::MAX,
            }),
            | None => {},
        }
    }

    /// Whether all of `file` is a system header: one found through a system
    /// directory, beside a system header or included from one, which header
    /// search marks before the file is lexed.
    /// C99: implementation-defined header places, §6.10.2p2-3, pp. 149-150;
    /// PDF pp. 161-162.
    pub(crate) fn is_system_header_file(&self, file: u32) -> bool {
        self.system_headers
            .get(&self.physical_source_file(file))
            .is_some_and(|&from| from == 0)
    }

    /// Whether any part of `file` is a system header.
    pub(crate) fn has_system_header_part(&self, file: u32) -> bool {
        self.system_headers.contains_key(&file)
    }

    /// Whether `vector` starts in a physical system header, independently
    /// of its presumed filename.
    /// C99: presumed filenames, §6.10.4 paragraph 4, p. 158; PDF p. 170.
    pub(crate) fn in_system_header(&self, vector: &SourceVector) -> bool {
        let physical = self.physical_source_file(vector.source_file_index);
        self.predefined_source_file == Some(physical)
            || self
                .system_headers
                .get(&physical)
                .is_some_and(|&from| vector.index >= from)
            || self.system_regions.iter().any(|region| {
                region.physical == physical && (region.start..region.end).contains(&vector.index)
            })
    }

    /// Whether a diagnostic is withheld because it arises in a system
    /// header, as GCC and Clang withhold them: a warning, or an extension
    /// or warning-group diagnostic at any severity, whose expansion location
    /// is in a system header. For a token from a macro expansion that is
    /// where the outermost invocation begins, so a system macro expanded in
    /// user code is reported and a user macro expanded in a system header is
    /// not. Other errors are never withheld.
    /// The primary range must be non-empty even if the diagnostic is withheld.
    /// C99: §5.1.1.3 paragraph 1 and footnote 8, p. 11; PDF p. 23.
    pub(crate) fn withholds(
        &self,
        severity: ErrorSeverity,
        extension: bool,
        source_vectors: SourceVectors,
    ) -> bool {
        #[cfg(debug_assertions)]
        let _ = self.diagnostic_position(source_vectors);
        (extension || severity == ErrorSeverity::Warning)
            && !(self.system_headers.is_empty() && self.system_regions.is_empty())
            && !self.configuration.system_header_warnings()
            && source_vectors.length() != 0
            && self.in_system_header(self.expansion_location(source_vectors))
    }

    /// The configured search entries a lookup visits, with their indices:
    /// from `start` when given (`#include_next`), otherwise every entry for
    /// a `"…"` name and every entry after the `-iquote` ones for a `<…>`
    /// name. C99: implementation-defined search, §6.10.2p2-3, pp. 149-150;
    /// PDF pp. 161-162.
    pub(crate) fn configured_include_directories(
        &self,
        is_system_header: bool,
        start: Option<usize>,
    ) -> impl Iterator<Item = (usize, &'tu Path)> + Clone + use<'tu> {
        let directories: &'tu [&'tu Path] = self.include_directories;
        let start = start
            .unwrap_or(if is_system_header {
                self.quote_include_count
            } else {
                0
            })
            .min(directories.len());
        directories[start..]
            .iter()
            .copied()
            .enumerate()
            .map(move |(offset, directory)| (start + offset, directory))
    }

    fn alloc_path(tu: &'tu Bump, path: &Path) -> &'tu Path {
        let bytes = tu.alloc_slice_copy(path.as_os_str().as_encoded_bytes());
        // SAFETY: These are the complete encoded bytes of an OsStr from this
        // process and target, copied without splitting or changing them.
        Path::new(unsafe { OsStr::from_encoded_bytes_unchecked(bytes) })
    }

    /// Remembers the text a source file was translated from.
    pub(crate) fn record_source_text(&mut self, index: u32, text: &str) {
        let text = self.tu.alloc_str(text);
        self.record_arena_source_text(index, text);
    }

    /// Returns the text of a source file, if it was recorded.
    pub(crate) fn source_text(&self, index: u32) -> Option<&str> {
        self.source_texts
            .get(index as usize)?
            .as_ref()
            .map(|source| source.text)
    }

    /// Byte offsets at which physical lines start, built only when a
    /// diagnostic needs them and retained across renderers. LF, CRLF, and
    /// lone CR each end a line, just as in initial processing.
    pub(crate) fn source_line_starts(&self, index: u32) -> Option<&'tu [usize]> {
        let source = self.source_texts.get(index as usize)?.as_ref()?;
        Some(*source.line_starts.get_or_init(|| {
            let bytes = source.text.as_bytes();
            // A line ends after a line feed, or after a carriage return no
            // line feed follows; the scan skips to each candidate byte.
            let mut next = 0;
            let breaks = std::iter::from_fn(move || {
                while next < bytes.len() {
                    let at = next + crate::util::byte_scan::find_line_break(&bytes[next..]);
                    next = at + 1;
                    if at < bytes.len() && (bytes[at] == b'\n' || bytes.get(at + 1) != Some(&b'\n'))
                    {
                        return Some(at + 1);
                    }
                }
                None
            });
            self.tu
                .alloc_slice_fill_iter(std::iter::once(0).chain(breaks))
        }))
    }

    /// The file whose bytes `index` refers to: the physical file a `#line`
    /// filename stands for, or `index` itself.
    /// C99: presumed filenames, §6.10.4 paragraph 4, p. 158; PDF p. 170.
    pub(crate) fn physical_source_file(&self, index: u32) -> u32 {
        self.presumed_files.get(&index).copied().unwrap_or(index)
    }

    /// The 1-based physical line and character column of byte `offset` in
    /// the physical file behind `index`, which `#line` does not change.
    /// `None` when that file's text was not recorded.
    pub(crate) fn physical_position(&self, index: u32, offset: usize) -> Option<(u32, u32)> {
        let index = self.physical_source_file(index);
        let text = self.source_text(index)?;
        let starts = self.source_line_starts(index)?;
        let offset = offset.min(text.len());
        let line = starts.partition_point(|&start| start <= offset).max(1);
        let column = text
            .get(starts[line - 1]..offset)
            .map_or(0, |prefix| prefix.chars().count());
        Some((
            u32::try_from(line).unwrap_or(u32::MAX),
            u32::try_from(column + 1).unwrap_or(u32::MAX),
        ))
    }

    /// The 1-based physical line of byte `offset` in the physical file
    /// behind `index`, as [`Self::physical_position`] gives it without the
    /// column, which costs a scan of the line: a binary search over the
    /// line starts.
    pub(crate) fn physical_line(&self, index: u32, offset: usize) -> Option<u32> {
        let starts = self.source_line_starts(self.physical_source_file(index))?;
        let line = starts.partition_point(|&start| start <= offset).max(1);
        Some(u32::try_from(line).unwrap_or(u32::MAX))
    }

    /// Returns the exact source spelling covered by a single-segment range.
    pub(crate) fn source_spelling(&self, source_vectors: SourceVectors) -> Option<&str> {
        let [vector] = self.get_source_vectors(source_vectors) else {
            return None;
        };
        self.source_text(vector.source_file_index)?
            .get(vector.range())
    }

    pub(crate) fn get_source_file(&self, index: u32) -> &'tu Path {
        self.source_files[index]
    }

    /// Whether the configured search entry at `index` is a system directory.
    pub(crate) fn is_system_include_directory(&self, index: usize) -> bool {
        index >= self.system_include_start
    }
}

/// Where included files and `#embed` resources come from. The embedded
/// resource headers are found under either. C99: the places and the way a
/// header is identified are implementation-defined, §6.10.2p2-3,
/// pp. 149-150; PDF pp. 161-162.
#[derive(Clone, Copy)]
pub(crate) enum FileSystem<'tu> {
    /// The host's file system, as the command line reads it.
    Host,
    /// Only these files, by path: the explorer's headers. The host's file
    /// system is never probed or read, even for an absolute name.
    InMemory(&'tu [(&'tu Path, &'tu str)]),
}

/// An opened `#embed` resource.
pub(crate) enum Resource<'tu> {
    Host(std::fs::File),
    InMemory(&'tu [u8]),
}

impl Read for Resource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            | Self::Host(file) => file.read(buf),
            | Self::InMemory(bytes) => bytes.read(buf),
        }
    }
}

/// The error a lookup outside the in-memory files reports.
fn not_found() -> std::io::Error {
    std::io::ErrorKind::NotFound.into()
}
