//! Retains and merges source ranges across phase storage lifetimes.
//! Preprocessing ranges can be compacted after token ranges and diagnostic
//! ranges have moved to retained storage.
//!
//! C99: provenance for phases 1-7, §5.1.1.2 paragraph 1, pp. 9-10;
//! PDF pp. 21-22. Diagnostic locations: §5.1.1.3 paragraph 1, p. 11;
//! PDF p. 23. This module preserves locations rather than checking grammar.

use super::{
    ArgumentSubstitution,
    Context,
    merge_anchors::MergeAnchors,
};
use crate::{
    translation_phases::{
        GetPosition,
        provenance::{
            SourceArena,
            SourcePosition,
            SourceVector,
            SourceVectors,
            source_offset,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaQueue,
            Bump,
        },
        region_vec::RegionVec,
    },
};

impl Context<'_> {
    /// Copies a phase-6 output token's provenance into the parser-token
    /// provenance once, so provenance of consecutive tokens is adjacent and
    /// survives [`Self::compact_preprocessor_vectors`].
    pub(crate) fn retain_token_source(&mut self, source_vectors: SourceVectors) -> SourceVectors {
        if source_vectors.length() == 0
            || SourceArena::decode(source_vectors).0 != SourceArena::Preprocessor
        {
            return source_vectors;
        }
        let (start, end) = Self::checked_source_append(
            SourceArena::ParserTokens,
            self.parser_token_vectors.len(),
            self.parser_token_vectors.len(),
            source_vectors.length() as usize,
        );
        self.copy_into(SourceArena::ParserTokens, source_vectors);
        SourceArena::ParserTokens.encode(start, end)
    }

    /// Discards the preprocessor provenance arena once nothing but pending
    /// diagnostics can still refer to it. Those ranges move to the retained
    /// arena first, so diagnostics read the same vectors afterwards.
    pub(crate) fn compact_preprocessor_vectors(&mut self) {
        self.record_readings();
        if self.source_vectors.0.is_empty() {
            return;
        }
        let mut pending_errors =
            std::mem::replace(&mut self.pending_errors, ArenaQueue::new_in(self.tu));
        for error in pending_errors.iter_mut_from(self.relocated_errors) {
            error.for_each_source_vectors_mut(&mut |source_vectors| {
                let retained = self.retain_preprocessor_range(*source_vectors);
                // The reading recorded for a diagnostic follows its range.
                if let Some(&segment) =
                    self.error_readings[SourceArena::Preprocessor as usize].get(source_vectors)
                {
                    _ = self.error_readings[SourceArena::Retained as usize]
                        .entry(retained)
                        .or_insert(segment);
                }
                *source_vectors = retained;
            });
        }
        self.relocated_errors = pending_errors.len();
        self.pending_errors = pending_errors;
        let readings = &mut self.error_readings[SourceArena::Preprocessor as usize];
        if !readings.is_empty() {
            readings.clear();
        }
        self.source_vectors.0.clear();
        self.expansion_sites[SourceArena::Preprocessor as usize].clear();
        self.expansion_starts[SourceArena::Preprocessor as usize].clear();
        self.paste_sites[SourceArena::Preprocessor as usize].clear();
        self.fallthrough_marks[SourceArena::Preprocessor as usize].clear();
    }

    /// Joins two provenance ranges, preserving `v1`'s vectors followed by
    /// `v2`'s.
    ///
    /// Ranges adjacent in one arena merge without copying. Otherwise the
    /// result is copied into the preprocessor arena when both inputs live
    /// there, and into the parser merge arena when either is parser-owned; a
    /// left range already ending at that arena's tail is extended in place.
    ///
    /// A parser anchor (see [`Self::is_parser_anchor`]) after a nonempty
    /// range, or before one that starts where it points, adds nothing and is
    /// dropped. Keeping it would break adjacency, so every enclosing node of
    /// recovered syntax would copy its whole provenance again.
    pub(crate) fn merge_vectors(&mut self, v1: SourceVectors, v2: SourceVectors) -> SourceVectors {
        if v1.length() == 0 {
            return v2;
        }
        if v2.length() == 0 {
            return v1;
        }
        if self.is_parser_anchor(v2) && !self.is_parser_anchor(v1) {
            return v1;
        }
        if self.is_parser_anchor(v1) && self.anchors_start_of(v1, v2) {
            return v2;
        }
        let (arena1, start1) = SourceArena::decode(v1);
        let (arena2, start2) = SourceArena::decode(v2);
        let end1 = start1 + v1.length();
        if arena1 == arena2 && end1 == start2 {
            return arena1.encode(start1, start2 + v2.length());
        }
        let target = Self::merge_target(arena1 == SourceArena::Preprocessor && arena2 == arena1);
        let current_len = self.arena(target).len();
        let extend_left = arena1 == target && end1 as usize == current_len;
        let range_start = if extend_left {
            start1 as usize
        } else {
            current_len
        };
        let additional = if extend_left {
            v2.length() as usize
        } else {
            (v1.length() as usize)
                .checked_add(v2.length() as usize)
                .expect("merged source range length overflow")
        };
        let (start, end) =
            Self::checked_source_append(target, range_start, current_len, additional);
        if !extend_left {
            self.copy_into(target, v1);
        }
        self.copy_into(target, v2);
        target.encode(start, end)
    }

    /// Joins an ordered list of exact source segments in one allocation.
    /// List-owning parser productions defer this until they complete so a
    /// growing prefix is not copied once for every child.
    ///
    /// Parser anchors are dropped as in [`Self::merge_vectors`]: after the
    /// first nonempty range, or before the range they point at.
    pub(crate) fn merge_vector_list(&mut self, sources: &[SourceVectors]) -> SourceVectors {
        let anchors = MergeAnchors::new(self, sources);
        let mut kept = anchors;
        let mut first = None;
        let mut end = 0;
        let mut copied_length = 0usize;
        let mut contiguous = true;
        let mut all_preprocessor = true;
        for &source in sources {
            if !kept.keeps(self, source) {
                continue;
            }
            let (arena, start) = SourceArena::decode(source);
            all_preprocessor &= arena == SourceArena::Preprocessor;
            match first {
                | None => first = Some((arena, start)),
                | Some((first_arena, _)) if first_arena == arena && end == start => {},
                | Some(_) => contiguous = false,
            }
            end = start
                .checked_add(source.length())
                .expect("source range overflow");
            copied_length = copied_length
                .checked_add(source.length() as usize)
                .expect("merged source range length overflow");
        }
        let Some((first_arena, first_start)) = first else {
            return SourceVectors::default();
        };
        if contiguous {
            return first_arena.encode(first_start, end);
        }
        let target = Self::merge_target(all_preprocessor);
        let (start, end) = Self::checked_source_append(
            target,
            self.arena(target).len(),
            self.arena(target).len(),
            copied_length,
        );
        let mut kept = anchors;
        for &source in sources {
            if kept.keeps(self, source) {
                self.copy_into(target, source);
            }
        }
        target.encode(start, end)
    }

    /// Appends the vectors of `source` to `target`.
    fn copy_into(&mut self, target: SourceArena, source: SourceVectors) {
        let (_, end) = Self::checked_source_append(
            target,
            self.arena(target).len(),
            self.arena(target).len(),
            source.length() as usize,
        );
        let (arena, start) = SourceArena::decode(source);
        let range = start as usize..(start + source.length()) as usize;
        if target == SourceArena::Retained
            && source.length() != 0
            && self.records_retained_pragma_copies()
        {
            self.record_retained_pragma_copy(end - source.length(), source);
        }
        // The invocations of the first and last tokens, which say where a
        // range a macro wrote begins and ends in the file. A phase-6 token
        // keeps those of all its vectors: each token of a concatenated string
        // literal places what a macro wrote in it.
        if source.length() != 0 {
            self.copy_expansion_start(target, (arena, start), end - source.length());
            self.copy_paste_site(target, (arena, start), end - source.length());
            if !self.fallthrough_marks[arena as usize].is_empty() {
                self.copy_fallthrough_mark(target, (arena, start), end - source.length());
            }
        }
        if target == SourceArena::ParserTokens {
            for offset in 1..source.length().saturating_sub(1) {
                let to = end - source.length() + offset;
                self.copy_expansion_start(target, (arena, start + offset), to);
            }
        }
        if source.length() > 1 {
            self.copy_expansion_start(target, (arena, start + source.length() - 1), end - 1);
        }
        if source.length() != 0
            && let Some(site) =
                self.expansion_sites[arena as usize].get(start + source.length() - 1)
        {
            let end = end - 1;
            let site = if arena == target {
                site
            } else {
                let location = self.expansion_sites[arena as usize].ends[site as usize].clone();
                self.expansion_sites[target as usize].site_id(location)
            };
            self.expansion_sites[target as usize].insert(end, site);
        }
        let (source, target) = match (arena, target) {
            | (SourceArena::Preprocessor, SourceArena::Preprocessor) => {
                self.source_vectors.0.extend_from_within(range);
                return;
            },
            | (SourceArena::Retained, SourceArena::Retained) => {
                self.retained_vectors.extend_from_within(range);
                return;
            },
            | (SourceArena::Preprocessor, SourceArena::ParserTokens) => (
                &self.source_vectors.0[range],
                &mut self.parser_token_vectors,
            ),
            | (SourceArena::Preprocessor, SourceArena::Retained) =>
                (&self.source_vectors.0[range], &mut self.retained_vectors),
            | (SourceArena::ParserTokens, SourceArena::Retained) => (
                &self.parser_token_vectors[range],
                &mut self.retained_vectors,
            ),
            | _ => unreachable!("parser provenance is never copied back into earlier arenas"),
        };
        target.extend_from_slice(source);
    }

    /// Records for the vector `to` of `target` the invocation recorded for
    /// the vector `from`, if one is.
    fn copy_expansion_start(&mut self, target: SourceArena, from: (SourceArena, u32), to: u32) {
        let (arena, index) = from;
        let Some(site) = self.expansion_starts[arena as usize].get(index) else {
            return;
        };
        let site = if arena == target {
            site
        } else {
            let sites = &self.expansion_starts[arena as usize];
            let start = sites.ends[site as usize].clone();
            let end = sites.spans[site as usize].clone();
            let argument = sites.arguments[site as usize];
            self.expansion_starts[target as usize].span_id(start, end, argument)
        };
        self.expansion_starts[target as usize].insert(to, site);
    }

    /// Records for the vector `to` of `target` the `##` recorded for the
    /// vector `from`, if one is.
    fn copy_paste_site(&mut self, target: SourceArena, from: (SourceArena, u32), to: u32) {
        let (arena, index) = from;
        let Some(site) = self.paste_sites[arena as usize].get(index) else {
            return;
        };
        let site = if arena == target {
            site
        } else {
            let location = self.paste_sites[arena as usize].ends[site as usize].clone();
            self.paste_sites[target as usize].site_id(location)
        };
        self.paste_sites[target as usize].insert(to, site);
    }

    /// Records that the `##` at `site`, in a macro's replacement list,
    /// formed the token `source`.
    /// C99: §6.10.3.3 paragraph 3, p. 154; PDF p. 166.
    pub(crate) fn record_paste_site(&mut self, source: SourceVectors, site: SourceVector) {
        if source.length() != 0 {
            let (arena, start) = SourceArena::decode(source);
            let sites = &mut self.paste_sites[arena as usize];
            let id = sites.site_id(site);
            sites.insert(start, id);
        }
    }

    /// Where the `##` that formed the first token of `source` is written,
    /// when `##` formed it. An empty range has none.
    pub(crate) fn paste_site(&self, source: SourceVectors) -> Option<&SourceVector> {
        if source.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(source);
        let sites = &self.paste_sites[arena as usize];
        Some(&sites.ends[sites.get(start)? as usize])
    }

    pub(crate) fn record_expansion_end(&mut self, source: SourceVectors, site: SourceVector) {
        if source.length() != 0 {
            let (arena, start) = SourceArena::decode(source);
            let sites = &mut self.expansion_sites[arena as usize];
            let id = sites.site_id(site);
            sites.insert(start + source.length() - 1, id);
        }
    }

    /// Records where the outermost macro invocation that produced the
    /// token `source` begins, at `site`, and ends, at `end`, and the
    /// argument substitution that produced it, when one did. Each vector of
    /// a token `##` formed keeps them, so a range that starts or ends within
    /// it, as a specification within `u8 ## "%d"`, finds the invocation.
    /// C99: §5.1.1.2 paragraph 1 item 4, p. 10; PDF p. 22; §6.10.3.1
    /// paragraph 1, p. 153; PDF p. 165; §6.10.3.3 paragraph 3, p. 154;
    /// PDF p. 166.
    pub(crate) fn record_expansion_start(
        &mut self,
        source: SourceVectors,
        site: SourceVector,
        end: SourceVector,
        argument: Option<ArgumentSubstitution>,
    ) {
        if source.length() != 0 {
            let (arena, start) = SourceArena::decode(source);
            let sites = &mut self.expansion_starts[arena as usize];
            let id = sites.span_id(site, end, argument);
            for index in start..start + source.length() {
                sites.insert(index, id);
            }
        }
    }

    /// Where `source` comes from as Clang's expansion location: the start of
    /// the outermost macro invocation that produced its first token (an
    /// argument's token included), or that token itself when a file spells
    /// it outside any invocation. `source` must not be empty.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn expansion_location(&self, source: SourceVectors) -> &SourceVector {
        let (arena, start) = SourceArena::decode(source);
        let sites = &self.expansion_starts[arena as usize];
        sites.get(start).map_or_else(
            || self.first_source_vector(source),
            |id| &sites.ends[id as usize],
        )
    }

    /// `source`, or its expansion location when a macro expansion produced
    /// its first token, as a range a diagnostic can point at.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn file_location(&mut self, source: SourceVectors) -> SourceVectors {
        if source.length() == 0 {
            return source;
        }
        let Some(site) = self.invocation_site(source).cloned() else {
            return source;
        };
        self.create_retained_source_vectors(
            site.position(self),
            site.source_file_index,
            site.length as usize,
        )
    }

    /// Where the first token of `source` is in a file, as Clang's file
    /// location (`SourceManager::getFileLoc`), which its line tables use: the
    /// token itself when a file spells it, a macro argument written within
    /// the invocation included, and otherwise the start of the outermost
    /// invocation that produced it. `source` must not be empty.
    ///
    /// One case differs: a macro invoked within an argument, as `BUMP` in
    /// `F(\n BUMP(x))`, has its replacement placed at the outermost
    /// invocation (`F`), where Clang follows the argument to the inner
    /// invocation's line. Arguments are prescanned and replayed from copied
    /// provenance, so the inner invocation is no longer known when the
    /// tokens are read; the two lines differ only when the argument starts
    /// on a later line than the outer invocation.
    /// C99: §5.1.1.2 paragraph 1 item 4, p. 10; PDF p. 22.
    pub(crate) fn file_vector(&self, source: SourceVectors) -> &SourceVector {
        self.invocation_site(source)
            .unwrap_or_else(|| self.first_source_vector(source))
    }

    /// Whether a macro expansion produced the first token of `source`, from
    /// its replacement list or from an argument: GCC's
    /// `from_macro_expansion_at`. `source` must not be empty.
    pub(crate) fn produced_by_macro_expansion(&self, source: SourceVectors) -> bool {
        let (arena, start) = SourceArena::decode(source);
        self.expansion_starts[arena as usize].get(start).is_some()
    }

    /// Where a macro's replacement list wrote the first token of `source`,
    /// and where the outermost invocation that produced it begins, when one
    /// did: the places GCC reports a diagnostic about the token and notes
    /// the expansion at, and Clang notes the macro at.
    /// C99: §6.10.3 paragraph 10, p. 152; PDF p. 164.
    pub(crate) fn macro_body_expansion(
        &self,
        source: SourceVectors,
    ) -> Option<(&SourceVector, &SourceVector)> {
        if source.length() == 0 {
            return None;
        }
        let site = self.invocation_site(source)?;
        Some((self.first_source_vector(source), site))
    }

    /// The name of the outermost macro whose invocation produced the first
    /// token of `source`, from its replacement list or an argument, or
    /// `None` when a file spells that token outside any invocation. Clang
    /// asks for the innermost macro's name (`Lexer::getImmediateMacroName`);
    /// only the outermost invocation is kept. `source` must not be empty.
    pub(crate) fn outermost_macro_name(&self, source: SourceVectors) -> Option<&str> {
        let site = self.outermost_invocation(source)?;
        self.source_text(site.source_file_index)?.get(site.range())
    }

    /// The name of the macro whose replacement list wrote the first token of
    /// `source`, the innermost when invocations nest, or `None` when an
    /// argument or the file wrote it: Clang's `Lexer::getImmediateMacroName`.
    /// The name is read from the `#define` line that spells the token.
    /// C99: §6.10.3 paragraph 10, p. 152; PDF p. 164.
    pub(crate) fn immediate_macro_name(&self, source: SourceVectors) -> Option<&str> {
        if source.length() == 0 || !self.written_by_macro_body(source) {
            return None;
        }
        crate::diagnostics::macro_defined_at(self, self.first_source_vector(source))
    }

    /// Whether a macro's replacement list, not its argument or the file,
    /// wrote the first token of `source`. `source` must not be empty.
    pub(crate) fn written_by_macro_body(&self, source: SourceVectors) -> bool {
        self.invocation_site(source).is_some()
    }

    /// Whether the first token of `source` is spelled in a system header, the
    /// question GCC asks of a warning's location rather than where the
    /// outermost macro was invoked (`linemap_location_in_system_header_p`):
    /// a system macro's body counts wherever it is invoked, and an argument
    /// the user wrote does not.
    /// C99: §5.1.1.3 paragraph 1 and footnote 8, p. 11; PDF p. 23.
    pub(crate) fn spelled_in_system_header(&self, source: SourceVectors) -> bool {
        source.length() != 0 && self.in_system_header(self.first_source_vector(source))
    }

    /// Whether the first token of `source` is spelled in one of bcc's
    /// embedded resource headers, whose macros may stand where the pinned
    /// Clang's headers use a builtin or an inline function: a file whose
    /// text [`Self::read_source_file`] takes from the embedded headers. An
    /// empty range is in none.
    pub(crate) fn spelled_in_resource_header(&self, source: SourceVectors) -> bool {
        if source.length() == 0 {
            return false;
        }
        let vector = self.first_source_vector(source);
        let file = self.physical_source_file(vector.source_file_index);
        crate::headers::embedded_path(self.get_source_file(file)).is_some()
    }

    /// Whether a macro expansion produced the first token of `source` and a
    /// system header spells it: Clang's `SourceManager::isInSystemMacro`,
    /// true for a system macro's body token wherever the macro is invoked
    /// and false for an argument the user wrote. A token `##` formed is
    /// spelled in Clang's scratch space, so Clang steps out to the
    /// replacement list that pasted it (`getImmediateMacroCallerLoc`): the
    /// token is in a system macro when a system header defines the macro
    /// whose `##` formed it, wherever its pieces are spelled. An empty range
    /// is in none.
    /// C99: §5.1.1.3 paragraph 1 and footnote 8, p. 11; PDF p. 23;
    /// §6.10.3.3 paragraph 3, p. 154; PDF p. 166.
    pub(crate) fn in_system_macro(&self, source: SourceVectors) -> bool {
        if source.length() == 0 || !self.produced_by_macro_expansion(source) {
            return false;
        }
        match self.paste_site(source) {
            | Some(site) => self.in_system_header(site),
            | None => self.spelled_in_system_header(source),
        }
    }

    /// Records that the token `source` follows a comment GCC takes for a
    /// `fallthrough` statement.
    #[cold]
    #[inline(never)]
    pub(crate) fn record_fallthrough_mark(&mut self, source: SourceVectors) {
        if source.length() != 0 {
            let (arena, start) = SourceArena::decode(source);
            self.fallthrough_marks[arena as usize].push(start);
        }
    }

    /// Whether the first token of `source` follows such a comment: GCC's
    /// `PREV_FALLTHROUGH` on the token.
    pub(crate) fn follows_fallthrough_comment(&self, source: SourceVectors) -> bool {
        if source.length() == 0 {
            return false;
        }
        let (arena, start) = SourceArena::decode(source);
        let marks = &self.fallthrough_marks[arena as usize];
        !marks.is_empty() && marks.binary_search(&start).is_ok()
    }

    /// Records for the vector `to` of `target` the mark recorded for the
    /// vector `from`, if one is. Vectors are appended, so each arena's
    /// marks stay in order.
    #[cold]
    #[inline(never)]
    fn copy_fallthrough_mark(&mut self, target: SourceArena, from: (SourceArena, u32), to: u32) {
        let (arena, index) = from;
        if arena != target
            && self.fallthrough_marks[arena as usize]
                .binary_search(&index)
                .is_ok()
        {
            self.fallthrough_marks[target as usize].push(to);
        }
    }

    /// The parser token after the first token of `source`, when `source`
    /// is made of parser tokens, which are adjacent in output order.
    pub(crate) fn following_token_vector(&self, source: SourceVectors) -> Option<SourceVectors> {
        if source.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(source);
        (arena == SourceArena::ParserTokens && (start as usize + 1) < self.arena(arena).len())
            .then(|| arena.encode(start + 1, start + 2))
    }

    /// The first vector of `source` as a range, which belongs to its first
    /// token. An empty range stays empty.
    pub(crate) fn first_token_vector(source: SourceVectors) -> SourceVectors {
        if source.length() == 0 {
            return source;
        }
        let (arena, start) = SourceArena::decode(source);
        arena.encode(start, start + 1)
    }

    /// The vector `index` of `source` as a range, or an empty range when
    /// `source` has no such vector.
    pub(crate) fn source_vector_at(source: SourceVectors, index: u32) -> SourceVectors {
        if index >= source.length() {
            return SourceVectors::default();
        }
        let (arena, start) = SourceArena::decode(source);
        arena.encode(start + index, start + index + 1)
    }

    /// The last vector of `source`, which belongs to its last token. An empty
    /// range stays empty.
    pub(crate) fn last_source_vector(source: SourceVectors) -> SourceVectors {
        if source.length() == 0 {
            return source;
        }
        let (arena, start) = SourceArena::decode(source);
        let end = start + source.length();
        arena.encode(end - 1, end)
    }

    /// The range from the first token of `first` through the last token of
    /// `last`, with every token between them when both are parser tokens in
    /// order, as the elements of a list are; otherwise the two joined.
    pub(crate) fn range_through(
        &mut self,
        first: SourceVectors,
        last: SourceVectors,
    ) -> SourceVectors {
        if first.length() == 0 || last.length() == 0 {
            return self.merge_vectors(first, last);
        }
        let (arena, start) = SourceArena::decode(first);
        let (last_arena, last_start) = SourceArena::decode(last);
        let end = last_start + last.length();
        if arena == SourceArena::ParserTokens && last_arena == arena && start <= last_start {
            return arena.encode(start, end);
        }
        self.merge_vectors(first, last)
    }

    /// The vector of the token just before `inner` when `outer`, which holds
    /// `inner`, holds that token too: the `)` before a statement's body.
    pub(crate) fn token_before(
        outer: SourceVectors,
        inner: SourceVectors,
    ) -> Option<SourceVectors> {
        if outer.length() == 0 || inner.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(inner);
        let (outer_arena, outer_start) = SourceArena::decode(outer);
        (arena == outer_arena && start > outer_start).then(|| arena.encode(start - 1, start))
    }

    /// The vectors of `outer` before `inner`, which `outer` holds: an `if`
    /// statement up to its body.
    pub(crate) fn span_before(outer: SourceVectors, inner: SourceVectors) -> Option<SourceVectors> {
        if outer.length() == 0 || inner.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(inner);
        let (outer_arena, outer_start) = SourceArena::decode(outer);
        (arena == outer_arena && start > outer_start && start <= outer_start + outer.length())
            .then(|| arena.encode(outer_start, start))
    }

    /// The vectors of `outer` through `last`, a token `outer` holds: a
    /// declaration through one of its declarators.
    pub(crate) fn span_through(outer: SourceVectors, last: SourceVectors) -> Option<SourceVectors> {
        if outer.length() == 0 || last.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(last);
        let end = start + last.length();
        let (outer_arena, outer_start) = SourceArena::decode(outer);
        (arena == outer_arena && start >= outer_start && end <= outer_start + outer.length())
            .then(|| arena.encode(outer_start, end))
    }

    /// The vector of the token just after `inner` when `outer`, which holds
    /// `inner`, holds that token too: the `,` or `)` after a parameter.
    pub(crate) fn token_after(outer: SourceVectors, inner: SourceVectors) -> Option<SourceVectors> {
        if outer.length() == 0 || inner.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(inner);
        let (outer_arena, outer_start) = SourceArena::decode(outer);
        let end = start + inner.length();
        (arena == outer_arena && end < outer_start + outer.length())
            .then(|| arena.encode(end, end + 1))
    }

    /// Whether `source`'s expansion location is in the main source file, not
    /// in a file it includes. `source` must not be empty.
    pub(crate) fn in_main_file(&self, source: SourceVectors) -> bool {
        self.physical_source_file(self.expansion_location(source).source_file_index) == 0
    }

    /// The outermost invocation that produced the first token of `source`,
    /// unless a file spells that token.
    fn invocation_site(&self, source: SourceVectors) -> Option<&SourceVector> {
        let site = self.outermost_invocation(source)?;
        let spelling = self.first_source_vector(source);
        // A token written within the invocation is a macro argument. Its
        // own physical location is more precise than the macro's name.
        (spelling.source_file_index != site.source_file_index || spelling.index < site.index)
            .then_some(site)
    }

    /// The outermost invocation that produced the first token of `source`,
    /// from its replacement list or an argument.
    fn outermost_invocation(&self, source: SourceVectors) -> Option<&SourceVector> {
        let (arena, start) = SourceArena::decode(source);
        let sites = &self.expansion_starts[arena as usize];
        Some(&sites.ends[sites.get(start)? as usize])
    }

    /// The last token of the outermost invocation that produced the first
    /// token of `source`: its name for an object-like macro, and the `)`
    /// after its arguments for a function-like one.
    fn outermost_invocation_end(&self, source: SourceVectors) -> Option<&SourceVector> {
        let (arena, start) = SourceArena::decode(source);
        let sites = &self.expansion_starts[arena as usize];
        sites.spans.get(sites.get(start)? as usize)
    }

    /// Where the outermost macro invocation that produced the first token of
    /// `source` begins and ends, when one did, from its replacement list or
    /// an argument: its name, and its name or the `)` after its arguments.
    /// C99: §6.10.3 paragraph 10, p. 152; PDF p. 164.
    pub(crate) fn invocation_span(
        &self,
        source: SourceVectors,
    ) -> Option<(&SourceVector, &SourceVector)> {
        if source.length() == 0 {
            return None;
        }
        Some((
            self.outermost_invocation(source)?,
            self.outermost_invocation_end(source)?,
        ))
    }

    /// The argument substitution that produced the first token of `source`
    /// within its outermost invocation, when the token came from an
    /// argument rather than a replacement list or the file. Two tokens
    /// with the same substitution are in one argument expansion.
    /// C99: §6.10.3.1 paragraph 1, p. 153; PDF p. 165.
    pub(crate) fn argument_substitution(
        &self,
        source: SourceVectors,
    ) -> Option<ArgumentSubstitution> {
        if source.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(source);
        let sites = &self.expansion_starts[arena as usize];
        *sites.arguments.get(sites.get(start)? as usize)?
    }

    /// The places Clang underlines for the range `source` beside a caret
    /// in a file. When a macro's replacement list wrote a token of the
    /// range, each end of the range that the same invocation produced moves
    /// out to that end of the invocation, its name or its last token, so
    /// `Min(a, b)` and `SUM(a, c)` (`a + c`) are underlined whole. Clang's
    /// `DiagnosticRenderer::mapDiagnosticRanges` follows each end up to the
    /// expansion both ends share, and takes the expansion range there. The
    /// file's tokens between the two ends stay; a range within one argument
    /// stays where the invocation spells it, while one whose ends two
    /// substitutions of arguments produced, as in `TWICE("%")` (`a a`),
    /// covers the invocation, as does a token `##` formed; and a range no
    /// replacement list wrote comes back as it is. Only the outermost
    /// invocation is recorded, so a range within a macro invoked in an
    /// argument covers the outer invocation.
    /// C99: §6.10.3 paragraph 10, p. 152; PDF p. 164.
    pub(crate) fn highlight_vectors<'a>(
        &'a self,
        source: SourceVectors,
        scratch: &'a Bump,
    ) -> &'a [SourceVector] {
        let vectors = self.get_source_vectors(source);
        let (Some(first), Some(last)) = (vectors.first(), vectors.last()) else {
            return vectors;
        };
        let (arena, start) = SourceArena::decode(source);
        let first_token = Self::first_token_vector(source);
        let last_token = Self::last_source_vector(source);
        let Some(written) = (start..start + source.length())
            .find_map(|index| self.listed_site(arena.encode(index, index + 1)))
            .or_else(|| self.separate_arguments(first_token, last_token))
        else {
            return vectors;
        };
        // An end a list wrote moves to its own invocation; an argument's, to
        // the invocation whose list wrote a token of the range.
        let produced = |token| {
            self.listed_site(token).is_some() || self.outermost_invocation(token) == Some(written)
        };
        let begin = if produced(first_token) {
            self.outermost_invocation(first_token).unwrap_or(first)
        } else {
            first
        };
        let end = if produced(last_token) {
            self.outermost_invocation_end(last_token).unwrap_or(last)
        } else {
            last
        };
        // Clang draws no range whose ends it cannot bring to one file.
        if begin.source_file_index != end.source_file_index || end.index < begin.index {
            return &[];
        }
        let between = |vector: &&SourceVector| {
            vector.source_file_index == begin.source_file_index
                && vector.index > begin.index
                && vector.index < end.index
        };
        scratch.alloc_slice_fill_iter(
            std::iter::once(begin)
                .chain(vectors.iter().filter(between))
                .chain(std::iter::once(end))
                .cloned(),
        )
    }

    /// The places GCC draws for the range `source` beside a caret at the
    /// first token of `caret`: its first and last tokens, which the renderer
    /// draws as one span, or none when GCC would draw only the caret. GCC's
    /// `layout::maybe_add_location_range` keeps a range whose start and
    /// finish are spelled in the caret's file, and `compatible_locations_p`
    /// one whose ends each come from the caret's macro expansion and from
    /// its replacement list or its arguments as the caret does, or from no
    /// expansion when the caret does not. The tokens between the ends do not
    /// count, so a macro the range holds draws nothing at its definition.
    /// Only the outermost invocation is recorded, so tokens of two macros
    /// invoked within one argument count as one expansion.
    /// C99: §6.10.3 paragraph 10, p. 152; PDF p. 164.
    pub(crate) fn gcc_range_vectors<'a>(
        &'a self,
        source: SourceVectors,
        caret: SourceVectors,
        scratch: &'a Bump,
    ) -> &'a [SourceVector] {
        let vectors = self.get_source_vectors(source);
        let (Some(start), Some(finish), Some(caret_vector)) = (
            vectors.first(),
            vectors.last(),
            self.get_source_vectors(caret).first(),
        ) else {
            return &[];
        };
        let caret = Self::first_token_vector(caret);
        let file = |vector: &SourceVector| self.physical_source_file(vector.source_file_index);
        if !self.gcc_compatible(Self::first_token_vector(source), caret)
            || !self.gcc_compatible(Self::last_source_vector(source), caret)
            || file(start) != file(caret_vector)
            || file(finish) != file(caret_vector)
            || finish.end() < start.index as usize
        {
            return &[];
        }
        scratch.alloc_slice_fill_iter([start.clone(), finish.clone()])
    }

    /// Whether GCC's `compatible_locations_p` holds of the tokens `a` and
    /// `b`: spelled outside any macro expansion both, or produced by one
    /// invocation, both by its replacement list or both by its arguments.
    fn gcc_compatible(&self, a: SourceVectors, b: SourceVectors) -> bool {
        match (self.invocation_span(a), self.invocation_span(b)) {
            | (None, None) => true,
            | (Some(left), Some(right)) =>
                left == right && self.written_by_macro_body(a) == self.written_by_macro_body(b),
            | _ => false,
        }
    }

    /// The outermost invocation that produced the first token of `source`
    /// from no argument: a token its replacement list wrote, or one that
    /// `##` formed, which Clang places at the `##` expression of the list
    /// although the invocation spells its operands.
    /// C99: §6.10.3.3 paragraph 3, p. 154; PDF p. 166.
    fn listed_site(&self, source: SourceVectors) -> Option<&SourceVector> {
        self.invocation_site(source).or_else(|| {
            self.argument_substitution(source)
                .is_none()
                .then(|| self.outermost_invocation(source))
                .flatten()
        })
    }

    /// The outermost invocation that produced the tokens `first` and `last`
    /// from two substitutions of its arguments, which are separate
    /// expansions for Clang; `None` when they share one, or another
    /// invocation or none produced either.
    /// C99: §6.10.3.1 paragraph 1, p. 153; PDF p. 165.
    fn separate_arguments(
        &self,
        first: SourceVectors,
        last: SourceVectors,
    ) -> Option<&SourceVector> {
        let (first_argument, last_argument) = (
            self.argument_substitution(first)?,
            self.argument_substitution(last)?,
        );
        let site = self.invocation_span(first)?;
        (first_argument != last_argument && self.invocation_span(last) == Some(site))
            .then_some(site.0)
    }

    /// Where a source range ends in the user's input, before macro expansion.
    pub(crate) fn user_source_end(&self, source: SourceVectors) -> Option<SourceVector> {
        if source.length() == 0 {
            return None;
        }
        let (arena, start) = SourceArena::decode(source);
        self.expansion_sites[arena as usize]
            .get(start + source.length() - 1)
            .map(|id| self.expansion_sites[arena as usize].ends[id as usize].clone())
            .or_else(|| self.get_source_vectors(source).last().cloned())
    }

    /// Hint metadata is needed only by the active external declaration. Keep
    /// `previous` and prefetched tokens, but no endpoints from completed
    /// syntax.
    pub(crate) fn discard_completed_macro_locations(&mut self, previous: Option<SourceVectors>) {
        if self.expansion_sites[SourceArena::Retained as usize]
            .entries
            .is_empty()
            && self.expansion_sites[SourceArena::ParserTokens as usize]
                .entries
                .is_empty()
        {
            return;
        }
        self.expansion_sites[SourceArena::Retained as usize].clear();
        if let Some(previous) = previous
            && previous.length() != 0
        {
            let (arena, start) = SourceArena::decode(previous);
            if arena == SourceArena::ParserTokens {
                self.expansion_sites[arena as usize].discard_before(start + previous.length() - 1);
            }
        }
    }

    /// How many macro invocation hints are still recorded.
    #[cfg(test)]
    pub(crate) fn macro_hint_entries(&self) -> usize {
        self.expansion_sites
            .iter()
            .map(|sites| sites.entries.len())
            .sum()
    }

    pub(crate) fn push_source_vector(
        &mut self,
        start_position: SourcePosition,
        source_file_index: u32,
        length: usize,
    ) -> u32 {
        self.push_source_vector_value(SourceVector::new(start_position, source_file_index, length))
    }

    /// The caller read this span from a `LexedFile`, which checked its entire
    /// original source fits in `u32` before lexing. Its offsets and lengths
    /// therefore fit without repeated per-token conversion checks.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "LexedFile checked the source length and every span lies within that source"
    )]
    pub(crate) fn push_lexed_source_vector(
        &mut self,
        start_position: SourcePosition,
        source_file_index: u32,
        length: usize,
    ) -> u32 {
        self.push_source_vector_value(SourceVector {
            index: start_position.index as u32,
            column: start_position.column,
            line: start_position.line,
            source_file_index,
            length: length as u32,
        })
    }

    fn push_source_vector_value(&mut self, vector: SourceVector) -> u32 {
        let (index, _) = Self::checked_source_append(
            SourceArena::Preprocessor,
            self.source_vectors.0.len(),
            self.source_vectors.0.len(),
            1,
        );
        self.source_vectors.0.push(vector);
        index
    }

    pub(crate) fn duplicate_source_vectors(
        self_source_vectors: &mut RegionVec<SourceVector>,
        source_vectors: SourceVectors,
    ) -> u32 {
        let (start_index, _) = Self::checked_source_append(
            SourceArena::Preprocessor,
            self_source_vectors.len(),
            self_source_vectors.len(),
            source_vectors.length() as usize,
        );
        let start = source_vectors.start_index();
        for i in start..start + source_vectors.length() {
            self_source_vectors.push(self_source_vectors[i as usize].clone());
        }
        start_index
    }

    /// Copies owned provenance back into the preprocessor arena.
    pub(crate) fn push_source_vectors(&mut self, vectors: &[SourceVector]) -> SourceVectors {
        let (start, end) = Self::checked_source_append(
            SourceArena::Preprocessor,
            self.source_vectors.0.len(),
            self.source_vectors.0.len(),
            vectors.len(),
        );
        self.source_vectors.0.extend_from_slice(vectors);
        SourceArena::Preprocessor.encode(start, end)
    }

    pub(crate) fn create_source_vectors(
        &mut self,
        start_position: SourcePosition,
        source_file_index: u32,
        length: usize,
    ) -> SourceVectors {
        let start_index = self.push_source_vector(start_position, source_file_index, length);
        SourceVectors::new(start_index, start_index + 1)
    }

    /// Appends `source` to the provenance accumulated in `existing`, which
    /// is `None` until something has been merged into it.
    pub(crate) fn merge_into(
        &mut self,
        existing: &mut Option<SourceVectors>,
        source: SourceVectors,
    ) {
        *existing = Some(existing.map_or(source, |existing| self.merge_vectors(existing, source)));
    }

    /// Whether the anchor `anchor` points exactly at the start of `source`.
    pub(super) fn anchors_start_of(&self, anchor: SourceVectors, source: SourceVectors) -> bool {
        let anchor = self.first_source_vector(anchor);
        let start = self.first_source_vector(source);
        anchor.source_file_index == start.source_file_index && anchor.index == start.index
    }

    /// The first token on the line where the file location of `source`
    /// starts, as GCC reports a diagnostic it gives while finishing a
    /// function (its location there is the closing brace's line, which its
    /// line map places at that line's first token). A token that is not an
    /// identifier, keyword or number is taken as one character. A comment
    /// before it on the line is not a token (translation phase 3 makes it a
    /// space), so `/* done */ }` reports at the `}`. `source` comes back
    /// unchanged when its file text is not recorded.
    /// GNU extension: GCC manual, "Warning Options" (`-Wreturn-type`).
    pub(crate) fn first_token_on_line(&mut self, source: SourceVectors) -> SourceVectors {
        self.line_start_token(source, false)
    }

    /// Where a declaration on the line of `source` begins its specifiers,
    /// as Clang places a note about the declaration: the first token on the
    /// line, past standard attribute lists (`[[...]]`) that lead it, which
    /// Clang does not count in the declaration's range.
    pub(crate) fn specifiers_on_line(&mut self, source: SourceVectors) -> SourceVectors {
        self.line_start_token(source, true)
    }

    /// The first token on the physical line of the file location of
    /// `source`, as GCC places a diagnostic at a line's start
    /// (`emission/noreturn/gcc_order.rs`): read from the bytes the tokens
    /// came from, whatever file and line a `#line` or line marker names,
    /// which the place keeps for rendering. `lines` remembers each line's
    /// first token by physical file and line start, so a line's many
    /// reports cost one scan of it.
    /// C99: presumed line and filename, §6.10.4 paragraphs 3-4, p. 158;
    /// PDF p. 170.
    pub(crate) fn first_token_on_physical_line(
        &mut self,
        source: SourceVectors,
        lines: &mut ArenaMap<'_, (u32, usize), (usize, usize, u32)>,
    ) -> SourceVectors {
        if source.length() == 0 {
            return source;
        }
        let location = self.file_location(source);
        let vector = self.first_source_vector(location).clone();
        let file = vector.source_file_index;
        let physical = self.physical_source_file(file);
        let (Some(text), Some(starts)) = (
            self.source_text(physical),
            self.source_line_starts(physical),
        ) else {
            return source;
        };
        let offset = (vector.index as usize).min(text.len());
        let line_start = starts[starts.partition_point(|&start| start <= offset) - 1];
        let first = if let Some(&first) = lines.get(&(physical, line_start)) {
            first
        } else {
            let Some(before) = text.get(line_start..offset) else {
                return source;
            };
            let index = line_start + before.len() - skip_blanks_and_comments(before).len();
            let word = text[index..]
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                .count();
            // Columns count characters: a byte the text holds as U+FFFD (an
            // invalid UTF-8 byte) is three bytes but one column.
            let column = vector
                .column
                .saturating_sub(source_offset(text[index..offset].chars().count()));
            let first = (index, word.max(1), column);
            _ = lines.insert((physical, line_start), first);
            first
        };
        let (index, length, column) = first;
        self.create_retained_source_vectors(
            SourcePosition {
                index,
                line: vector.line,
                column,
            },
            file,
            length,
        )
    }

    /// Whether the file location of `source` lies where GCC ignored a line
    /// marker for its nesting ([`Context::misnested_markers`]).
    pub(crate) fn after_misnested_marker(&mut self, source: SourceVectors) -> bool {
        if source.length() == 0 || self.misnested_markers.is_empty() {
            return false;
        }
        let location = self.file_location(source);
        let vector = self.first_source_vector(location).clone();
        let physical = self.physical_source_file(vector.source_file_index);
        let offset = vector.index as usize;
        self.misnested_markers
            .iter()
            .any(|&(file, start, end)| file == physical && (start..end).contains(&offset))
    }

    /// Whether the file location of `source` stands on a line a `#line` or
    /// line marker renames (its presumed file or line is not the physical
    /// one) with a tab or a character outside ASCII before it: GCC counts
    /// that line's columns from the file its presumed name finds on disk,
    /// which bcc does not read (`emission/noreturn/gcc_order.rs`).
    pub(crate) fn presumed_columns_unknown(&mut self, source: SourceVectors) -> bool {
        if source.length() == 0 {
            return false;
        }
        let location = self.file_location(source);
        let vector = self.first_source_vector(location).clone();
        let file = vector.source_file_index;
        let physical = self.physical_source_file(file);
        let (Some(text), Some(starts)) = (
            self.source_text(physical),
            self.source_line_starts(physical),
        ) else {
            return true;
        };
        let offset = (vector.index as usize).min(text.len());
        let line = starts.partition_point(|&start| start <= offset);
        let before = text.get(starts[line - 1]..offset).unwrap_or_default();
        (file != physical || usize::try_from(vector.line).ok() != Some(line))
            && (before.contains('\t') || !before.is_ascii())
    }

    fn line_start_token(&mut self, source: SourceVectors, past_attributes: bool) -> SourceVectors {
        if source.length() == 0 {
            return source;
        }
        let location = self.file_location(source);
        let vector = self.first_source_vector(location).clone();
        let file = vector.source_file_index;
        let (Some(text), Some(starts)) = (self.source_text(file), self.source_line_starts(file))
        else {
            return source;
        };
        let offset = (vector.index as usize).min(text.len());
        let line_start = starts[starts.partition_point(|&start| start <= offset) - 1];
        let Some(before) = text.get(line_start..offset) else {
            return source;
        };
        let mut index = line_start + before.len() - skip_blanks_and_comments(before).len();
        while past_attributes && text[index..offset].starts_with("[[") {
            let Some(end) = text[index..offset].find("]]") else {
                break;
            };
            let rest = &text[index + end + 2..offset];
            index = offset - skip_blanks_and_comments(rest).len();
        }
        let word = text[index..]
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
            .count();
        let length = word.max(1);
        // Columns count characters: a byte the text holds as U+FFFD (an
        // invalid UTF-8 byte) is three bytes but one column.
        let column = vector
            .column
            .saturating_sub(source_offset(text[index..offset].chars().count()));
        self.create_retained_source_vectors(
            SourcePosition {
                index,
                line: vector.line,
                column,
            },
            file,
            length,
        )
    }

    /// Creates a location in the retained arena, which preprocessor-arena
    /// compaction never discards. The parser makes its locations here.
    pub(crate) fn create_retained_source_vectors(
        &mut self,
        start_position: SourcePosition,
        source_file_index: u32,
        length: usize,
    ) -> SourceVectors {
        let (start, end) = Self::checked_source_append(
            SourceArena::Retained,
            self.retained_vectors.len(),
            self.retained_vectors.len(),
            1,
        );
        self.retained_vectors
            .push(SourceVector::new(start_position, source_file_index, length));
        SourceArena::Retained.encode(start, end)
    }

    /// Retains a zero-width diagnostic anchor where the file location of
    /// `source` starts: Clang's point location, which it marks with a caret
    /// alone. `source` must not be empty.
    /// C99: §5.1.1.3 paragraph 1 and footnote 8, p. 11; PDF p. 23.
    pub(crate) fn retain_source_start(&mut self, source: SourceVectors) -> SourceVectors {
        let location = self.file_location(source);
        let start = self.first_source_vector(location).clone();
        self.create_retained_source_vectors(start.position(self), start.source_file_index, 0)
    }

    /// Retains a zero-width diagnostic anchor immediately after `vector`.
    /// C99: §5.1.1.3 paragraph 1 and footnote 8, p. 11; PDF p. 23.
    pub(crate) fn retain_source_end(&mut self, vector: &SourceVector) -> SourceVectors {
        let anchor = vector.end_anchor();
        self.create_retained_source_vectors(anchor.position(self), anchor.source_file_index, 0)
    }

    /// Discards the preprocessor provenance arena once preprocessing has
    /// ended and releases its region, which would otherwise stay reserved,
    /// empty, through parsing. Parsed tokens and parser locations use the
    /// other two arenas; a later preprocessor-arena range would reserve a new
    /// region.
    pub(crate) fn release_preprocessor_vectors(&mut self) {
        self.compact_preprocessor_vectors();
        self.source_vectors.0 = RegionVec::new();
    }

    /// Copies a preprocessor-arena range into the retained arena; other
    /// ranges are returned unchanged. A directive's place that outlives
    /// preprocessing (a `#pragma` the parser or later phases apply) is kept
    /// here rather than with [`Self::retain_token_source`]: the parser-token
    /// arena holds the output tokens' ranges in order, so that a construct's
    /// tokens merge into one range, and a range copied between two of them
    /// would make every construct around the directive copy its pieces
    /// instead, quadratic in their nesting.
    pub(crate) fn retain_preprocessor_range(
        &mut self,
        source_vectors: SourceVectors,
    ) -> SourceVectors {
        if source_vectors.length() == 0
            || SourceArena::decode(source_vectors).0 != SourceArena::Preprocessor
        {
            return source_vectors;
        }
        let (start, end) = Self::checked_source_append(
            SourceArena::Retained,
            self.retained_vectors.len(),
            self.retained_vectors.len(),
            source_vectors.length() as usize,
        );
        self.copy_into(SourceArena::Retained, source_vectors);
        SourceArena::Retained.encode(start, end)
    }

    /// Total vectors retained by every provenance arena.
    pub(crate) fn source_segment_count(&self) -> usize {
        self.source_vectors
            .0
            .len()
            .checked_add(self.parser_token_vectors.len())
            .and_then(|count| count.checked_add(self.retained_vectors.len()))
            .expect("source segment count overflow")
    }

    fn merge_target(all_preprocessor: bool) -> SourceArena {
        if all_preprocessor {
            SourceArena::Preprocessor
        } else {
            SourceArena::Retained
        }
    }

    /// Checks representational limits before any vectors or expansion sites
    /// are appended. An encoded range cannot start at the final `u32` index.
    pub(super) fn checked_source_append(
        arena: SourceArena,
        range_start: usize,
        current_len: usize,
        additional: usize,
    ) -> (u32, u32) {
        let end = current_len
            .checked_add(additional)
            .unwrap_or_else(|| panic!("{arena:?} source arena length overflows usize"));
        let end = u32::try_from(end)
            .unwrap_or_else(|_| panic!("{arena:?} source arena exceeds u32::MAX vectors"));
        let range_start = u32::try_from(range_start)
            .unwrap_or_else(|_| panic!("{arena:?} source range start exceeds u32::MAX"));
        assert!(
            range_start < u32::MAX,
            "{arena:?} source range cannot start at index u32::MAX"
        );
        assert!(
            range_start as usize <= current_len,
            "{arena:?} source range starts beyond the arena end"
        );
        assert!(
            end - range_start <= SourceVectors::MAX_LENGTH,
            "{arena:?} source range exceeds the 30-bit length limit"
        );
        (range_start, end)
    }

    fn arena(&self, arena: SourceArena) -> &[SourceVector] {
        match arena {
            | SourceArena::Preprocessor => &self.source_vectors.0,
            | SourceArena::ParserTokens => &self.parser_token_vectors,
            | SourceArena::Retained => &self.retained_vectors,
        }
    }

    /// Copies the first vector, or the default vector when no source is
    /// available. This fallback is for internal preprocessing state, not
    /// diagnostic positions.
    /// C99: provenance across §5.1.1.2, pp. 9-10; PDF pp. 21-22.
    pub(crate) fn first_source_vector_or_default(&self, source: SourceVectors) -> SourceVector {
        self.get_source_vectors(source)
            .first()
            .cloned()
            .unwrap_or_default()
    }

    /// Copies the ordered source vectors into the caller's arena so they
    /// survive changes to the context's provenance stores. Empty ranges
    /// remain empty.
    /// C99: provenance across §5.1.1.2, pp. 9-10; PDF pp. 21-22.
    pub(crate) fn copy_source_vectors_in<'a>(
        &self,
        source: SourceVectors,
        arena: &'a Bump,
    ) -> &'a [SourceVector] {
        arena.alloc_slice_fill_iter(self.get_source_vectors(source).iter().cloned())
    }

    /// Returns the primary diagnostic position from a non-empty source range.
    /// A zero-width vector is a valid location; a range with no vectors is not.
    /// Empty ranges assert in debug builds, so tests catch them; a release
    /// build falls back to the default position instead of panicking.
    /// C99: §5.1.1.3 paragraph 1 and footnote 8, p. 11; PDF p. 23.
    #[inline(always)]
    pub(crate) fn diagnostic_position(&self, source: SourceVectors) -> SourcePosition {
        debug_assert!(
            source.length() != 0,
            "diagnostic primary source range must be non-empty"
        );
        self.get_source_vectors(source)
            .first()
            .map_or_else(SourcePosition::default, |vector| vector.position(self))
    }

    /// Whether `before` is spelled right before `after`, in the same file:
    /// the two were written next to each other, wherever macro replacement
    /// later put them. Libcpp's `PREV_WHITE` is set by the white space so
    /// written, not by what replacement places before a token.
    pub(in crate::translation_phases) fn adjacent_spellings(
        &self,
        before: SourceVectors,
        after: SourceVectors,
    ) -> bool {
        let (Some(last), Some(first)) = (
            self.get_source_vectors(before).last(),
            self.get_source_vectors(after).first(),
        ) else {
            return false;
        };
        last.source_file_index == first.source_file_index && last.end() == first.index as usize
    }

    pub(in crate::translation_phases) fn first_source_vector(
        &self,
        source_vectors: SourceVectors,
    ) -> &SourceVector {
        let (arena, start) = SourceArena::decode(source_vectors);
        &self.arena(arena)[start as usize]
    }

    /// Whether `source` only marks where the parser found syntax missing: a
    /// zero-width location the parser created in the retained arena.
    pub(super) fn is_parser_anchor(&self, source: SourceVectors) -> bool {
        source.length() != 0
            && SourceArena::decode(source).0 == SourceArena::Retained
            && self
                .get_source_vectors(source)
                .iter()
                .all(|vector| vector.length == 0)
    }

    pub(crate) fn get_source_vectors(&self, source_vectors: SourceVectors) -> &[SourceVector] {
        if source_vectors.length() == 0 {
            return &[];
        }
        let (arena, start) = SourceArena::decode(source_vectors);
        let start = start as usize;
        &self.arena(arena)[start..start + source_vectors.length() as usize]
    }
}

/// `text` after its leading blanks and the block comments that start and end
/// within it, each of which translation phase 3 replaces with one space.
/// C99: §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22; §6.4.9 paragraph 1,
/// p. 66; PDF p. 78.
fn skip_blanks_and_comments(mut text: &str) -> &str {
    loop {
        text = text.trim_start_matches([' ', '\t', '\x0b', '\x0c']);
        match text
            .strip_prefix("/*")
            .and_then(|comment| comment.find("*/").map(|end| &comment[end + 2..]))
        {
            | Some(rest) => text = rest,
            | None => return text,
        }
    }
}
