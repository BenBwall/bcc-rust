//! The parser's view of the preprocessed token array.
//!
//! Infrastructure for translation phase 7 (§5.1.1.2 paragraph 1, p. 10;
//! PDF p. 22): the array holds the phase-6 output of the whole translation
//! unit, and the parser reads it as tokens (§6.4 paragraphs 1-3, p. 49;
//! PDF p. 61).

use crate::{
    translation_phases::{
        Context,
        GetPosition,
        GetSourceFileIndex,
        SourcePosition,
        SourceVectors,
        preprocessing::{
            OperatorTokenType,
            Preprocessor,
            Token,
            TokenType,
        },
        provenance::SourceArena,
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
            Bump,
        },
        region_vec::RegionVec,
    },
};

/// The parser's current-token and arbitrary-lookahead view of the
/// preprocessed token array.
///
/// The whole translation unit is preprocessed before parsing starts, so the
/// cursor is an index into that array: lookahead reads ahead of it and
/// buffers nothing. `consume` advances exactly one token, and lookahead never
/// changes `current`.
///
/// C99: this cursor consumes the phase-7 token stream described by §5.1.1.2,
/// phases 6-7, p. 10; PDF p. 22. Token categories are specified by
/// §6.4, pp. 49-50; PDF pp. 61-62.
pub(super) struct TokenCursor<'tu, 'p> {
    /// The preprocessed token array.
    pub(super) upstream: Upstream,
    /// The index of the current token in the array.
    position: usize,
    /// Tokens at or past this index read as the end of input: the array's
    /// length, or the current position once input is abandoned.
    end: usize,
    /// The most recently consumed token, used to suggest insertions after it.
    pub(super) previous: Option<Token>,
    /// Number of tokens consumed so far.
    pub(super) consumed: usize,
    /// One shared retained copy of the whole array, allocated only once
    /// copying each attribute's own range would cost more.
    retained: Option<&'tu [Token]>,
    /// Tokens copied so far for attributes' own ranges.
    retained_ranges: usize,
    /// Whether each opening delimiter has a complete alignment operand.
    alignment_closures: Option<&'p [bool]>,
    /// The scans that end parenthesized type names
    /// ([`Self::type_name_close`]): where each long, plain group closes.
    type_name_groups: Option<TypeNameGroups<'p>>,
    #[cfg(test)]
    pub(super) alignment_work: usize,
}

impl Upstream {
    /// Runs the whole of `preprocessor`, so parsing never interleaves with
    /// preprocessing.
    pub(super) fn preprocess_all<'tu>(
        mut preprocessor: Preprocessor<'tu, '_>,
        context: &mut Context<'tu>,
        source_segment_limit: usize,
    ) -> Self {
        let mut tokens = RegionVec::new();
        let preprocessing_limit_token =
            preprocessor.preprocess_into_arena(context, source_segment_limit, &mut tokens);
        Self {
            tokens,
            end: preprocessor.end_position(),
            source_file_index: preprocessor.end_source_file_index(),
            preprocessing_limit_token,
        }
    }
}

impl TokenCursor<'_, '_> {
    /// Advances by one token.
    pub(super) fn consume(&mut self) {
        debug_assert!(self.at(0).is_some(), "cannot consume parser EOF");
        self.previous = self.at(0);
        self.position += 1;
        self.consumed += 1;
    }
}

/// The preprocessed translation unit that the parser reads.
pub(super) struct Upstream {
    /// Phase-6 output remains available until parsing ends.
    tokens: RegionVec<Token>,
    /// Where the preprocessor stopped, used to locate end-of-input
    /// diagnostics.
    end: SourcePosition,
    source_file_index: u32,
    /// The first output token that exceeded the source-provenance budget.
    pub(super) preprocessing_limit_token: Option<Token>,
}

impl<'tu, 'p> TokenCursor<'tu, 'p> {
    /// Reports EOF from now on without reading the rest of the input.
    pub(super) fn abandon(&mut self) {
        self.end = self.position.min(self.end);
    }

    /// Creates a cursor at the first token of `upstream`.
    pub(super) fn new(upstream: Upstream) -> Self {
        let end = upstream.tokens.len();
        Self {
            upstream,
            position: 0,
            end,
            previous: None,
            consumed: 0,
            retained: None,
            retained_ranges: 0,
            alignment_closures: None,
            type_name_groups: None,
            #[cfg(test)]
            alignment_work: 0,
        }
    }

    /// The token `offset` places past the current one, or `None` at the end
    /// of input.
    fn at(&self, offset: usize) -> Option<Token> {
        let index = self.position.checked_add(offset)?;
        (index < self.end).then(|| self.upstream.tokens[index])
    }

    /// Returns the current token.
    pub(super) fn current(&self) -> Option<Token> {
        self.at(0)
    }

    /// Returns the token immediately following `current` without consuming.
    pub(super) fn following(&self) -> Option<Token> {
        self.lookahead(0)
    }

    /// Returns zero-based lookahead beyond `current` without consuming.
    pub(super) fn lookahead(&self, index: usize) -> Option<Token> {
        self.at(0).and_then(|_| self.at(index.checked_add(1)?))
    }

    /// Tokens consumed by a child production, retained by an enclosing
    /// attribute without reparsing or advancing the cursor. `start` is a saved
    /// consumed count from this cursor.
    pub(super) fn consumed_since(&self, start: usize) -> &[Token] {
        &self.upstream.tokens[start..self.position]
    }

    /// The tokens consumed since `start`, kept for the rest of the
    /// translation unit. Each range is copied on its own while the copies
    /// together hold fewer tokens than the phase-6 array, which an ordinary
    /// unit's attributes never reach; past that, as attributes nested in
    /// each other's operands would copy each token once per level, every
    /// range shares one copy of the whole array. Either way the retained
    /// tokens cost at most twice the array.
    /// C99: translation phases 6-7, §5.1.1.2p1, p. 10; PDF p. 22.
    pub(super) fn retain_since(&mut self, start: usize, arena: &'tu Bump) -> &'tu [Token] {
        let range = &self.upstream.tokens[start..self.position];
        if self.retained.is_none()
            && self.retained_ranges + range.len() <= self.upstream.tokens.len()
        {
            self.retained_ranges += range.len();
            #[cfg(test)]
            {
                self.alignment_work += range.len();
            }
            return arena.alloc_slice_copy(range);
        }
        let tokens = *self.retained.get_or_insert_with(|| {
            #[cfg(test)]
            {
                self.alignment_work += self.upstream.tokens.len();
            }
            arena.alloc_slice_copy(&self.upstream.tokens)
        });
        &tokens[start..self.position]
    }

    /// Phase-6 collection retains consecutive token provenance adjacently.
    /// A consumed token range therefore also shares its exact provenance,
    /// including macro/include vectors and discarded malformed tokens.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn source_since(&self, start: usize) -> SourceVectors {
        let tokens = self.consumed_since(start);
        let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
            return SourceVectors::default();
        };
        let (arena, begin) = SourceArena::decode(first.source_vectors);
        let (last_arena, end) = SourceArena::decode(last.source_vectors);
        debug_assert_eq!(
            arena,
            SourceArena::ParserTokens,
            "phase-6 token source was retained"
        );
        debug_assert_eq!(
            last_arena, arena,
            "consumed token sources share retained storage"
        );
        arena.encode(begin, end + last.source_vectors.length())
    }

    /// Index all delimiter matches once, using an explicit stack. Semicolons
    /// invalidate operands except within a descendant brace pair, exactly as
    /// the attribute recovery lookahead requires. Mismatches invalidate every
    /// pending opener; EOF leaves unmatched openers false.
    /// C99: §6.7, p. 97; PDF p. 109 (GNU aligned operand extension).
    pub(super) fn alignment_argument_closes(&mut self, arena: &'p Bump) -> bool {
        if self.alignment_closures.is_none() {
            let mut matches = ArenaVec::with_capacity_in(self.upstream.tokens.len(), arena);
            matches.resize(self.upstream.tokens.len(), false);
            let mut stack = ArenaVec::new_in(arena);
            let mut semicolons = 0usize;
            for (index, token) in self.upstream.tokens.iter().enumerate() {
                #[cfg(test)]
                {
                    self.alignment_work += 1;
                }
                let TokenType::Operator(operator) = token.kind else {
                    continue;
                };
                let closing = match operator {
                    | OperatorTokenType::OpeningParenthesis =>
                        Some(OperatorTokenType::ClosingParenthesis),
                    | OperatorTokenType::OpeningSquareBracket =>
                        Some(OperatorTokenType::ClosingSquareBracket),
                    | OperatorTokenType::OpeningCurlyBrace =>
                        Some(OperatorTokenType::ClosingCurlyBrace),
                    | _ => None,
                };
                if let Some(closing) = closing {
                    stack.push((index, closing, semicolons));
                } else if operator == OperatorTokenType::Semicolon {
                    semicolons += 1;
                } else if matches!(
                    operator,
                    OperatorTokenType::ClosingParenthesis
                        | OperatorTokenType::ClosingSquareBracket
                        | OperatorTokenType::ClosingCurlyBrace
                ) {
                    if let Some((opening, expected, before)) = stack.pop()
                        && expected == operator
                    {
                        let brace = operator == OperatorTokenType::ClosingCurlyBrace;
                        matches[opening] = brace || before == semicolons;
                        if brace {
                            semicolons = before;
                        }
                    } else {
                        stack.clear();
                    }
                }
            }
            // C99 §6.7, p. 97; PDF p. 109 (GNU aligned operand extension):
            // both study paths retain the same delimiter matches for parsing.
            #[cfg(feature = "parser-study-leak-alignment")]
            {
                self.alignment_closures = Some(matches.leak());
            }
            #[cfg(not(feature = "parser-study-leak-alignment"))]
            {
                self.alignment_closures = Some(arena.alloc_slice_copy(&matches));
            }
        }
        self.alignment_closures
            .is_some_and(|matches| matches.get(self.position) == Some(&true))
    }
}

/// What the scans for the end of a parenthesized type name have learned:
/// where each long *plain* group closes, a `(` whose `)` follows with only
/// properly nested parentheses and brackets between them, no `;`, and
/// braces that all close again inside it, none while a group opened after
/// its `{` is still open. Nothing in such a group can end the scan or change
/// what is open around it, whatever braces and groups are open outside it.
/// A scan that reaches such a group skips it whole, so the type names
/// nested in each other's operands, as in `sizeof (int
/// __attribute__((aligned(sizeof (int ...)))))`, are read once rather than
/// once per enclosing level, also with a compound literal at the bottom.
struct TypeNameGroups<'p> {
    /// The index of the `)` of each recorded group, by the index of the
    /// token after its `(`: where a scan from there ends.
    closes: ArenaMap<'p, usize, usize>,
    /// The groups a scan has open: the index of each `(` or `[`, whether
    /// it is a `(`, and how many braces were open when it opened.
    open:   ArenaVec<'p, (usize, bool, usize)>,
    /// The braces a scan has open: how many groups were open when each
    /// opened.
    braces: ArenaVec<'p, usize>,
}

impl TypeNameGroups<'_> {
    /// The fewest tokens inside a recorded group's parentheses: reading a
    /// shorter group again costs little.
    const LONG: usize = 32;
}

impl<'p> TokenCursor<'_, 'p> {
    /// The index of the `)` that ends the parenthesized type name starting
    /// at the current token, or `None` if a `;`, or a `}` outside a brace
    /// pair opened after the type name started, or the end of input comes
    /// first. The `)` is the first one read while every `(` and `[` read
    /// since the start has been closed by a `)` or `]` and every `{` by a
    /// `}`; a `)` or `]` read with none open is ignored.
    ///
    /// C99: `( type-name ) { initializer-list }`, §6.5.2.5 paragraph 1,
    /// p. 75; PDF p. 87. Aggregate bodies: §6.7.2.1 paragraph 1, p. 101;
    /// PDF p. 113.
    pub(super) fn type_name_close(&mut self, arena: &'p Bump) -> Option<usize> {
        let groups = self.type_name_groups.get_or_insert_with(|| TypeNameGroups {
            closes: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, arena),
            open:   ArenaVec::new_in(arena),
            braces: ArenaVec::new_in(arena),
        });
        let tokens = &self.upstream.tokens[..self.end];
        let start = self.position;
        if let Some(&close) = groups.closes.get(&start)
            && close < tokens.len()
        {
            return Some(close);
        }
        groups.open.clear();
        groups.braces.clear();
        // The open groups below this depth have read a token that makes
        // them other than plain.
        let mut plain_from = 0;
        let mut index = start;
        while let Some(token) = tokens.get(index) {
            let TokenType::Operator(operator) = token.kind else {
                index += 1;
                continue;
            };
            match operator {
                | OperatorTokenType::OpeningParenthesis => {
                    if let Some(&close) = groups.closes.get(&(index + 1))
                        && close < tokens.len()
                    {
                        // A plain group: nothing in it ends the scan or
                        // changes what is open around it.
                        index = close + 1;
                        continue;
                    }
                    groups.open.push((index, true, groups.braces.len()));
                },
                | OperatorTokenType::OpeningSquareBracket =>
                    groups.open.push((index, false, groups.braces.len())),
                | OperatorTokenType::ClosingParenthesis
                | OperatorTokenType::ClosingSquareBracket => {
                    let closes_parenthesis = operator == OperatorTokenType::ClosingParenthesis;
                    let Some((opening, parenthesis, braces)) = groups.open.pop() else {
                        if groups.braces.is_empty() && closes_parenthesis {
                            return Some(index);
                        }
                        index += 1;
                        continue;
                    };
                    let depth = groups.open.len();
                    if parenthesis == closes_parenthesis {
                        // Every brace opened inside it is closed again.
                        if parenthesis
                            && depth >= plain_from
                            && braces == groups.braces.len()
                            && index - opening > TypeNameGroups::LONG
                        {
                            _ = groups.closes.insert(opening + 1, index);
                        }
                        plain_from = plain_from.min(depth);
                    } else {
                        // Not properly nested: no group around it is plain.
                        plain_from = depth;
                    }
                },
                // A brace pair inside a group, as a compound literal's in
                // `sizeof ((int){8})`, leaves it plain; one that closes with
                // a group opened inside it still open does not.
                | OperatorTokenType::OpeningCurlyBrace => groups.braces.push(groups.open.len()),
                | OperatorTokenType::Semicolon | OperatorTokenType::ClosingCurlyBrace
                    if groups.braces.is_empty() =>
                    return None,
                | OperatorTokenType::ClosingCurlyBrace => {
                    let opened = groups.braces.pop().expect("a brace is open");
                    if groups.open.len() > opened {
                        plain_from = groups.open.len();
                    }
                },
                | OperatorTokenType::Semicolon => plain_from = groups.open.len(),
                | _ => {},
            }
            index += 1;
        }
        None
    }

    /// The token at `index` of the array, or `None` at or past the end of
    /// input.
    pub(super) fn token_at(&self, index: usize) -> Option<Token> {
        (index < self.end).then(|| self.upstream.tokens[index])
    }
}

#[cfg(test)]
impl TokenCursor<'_, '_> {
    /// Makes the token at `index` the current one.
    pub(super) const fn seek(&mut self, index: usize) {
        self.position = index;
    }

    /// The tokens before the end of input.
    pub(super) fn tokens(&self) -> &[Token] {
        &self.upstream.tokens[..self.end]
    }

    /// How many groups the type-name scans have recorded, and how many of
    /// them hold a brace.
    pub(super) fn recorded_type_name_groups(&self) -> (usize, usize) {
        self.type_name_groups.as_ref().map_or((0, 0), |groups| {
            let braced = groups
                .closes
                .iter()
                .filter(|&(&start, &close)| {
                    self.upstream.tokens[start..close].iter().any(|token| {
                        matches!(
                            token.kind,
                            TokenType::Operator(OperatorTokenType::OpeningCurlyBrace)
                        )
                    })
                })
                .count();
            (groups.closes.len(), braced)
        })
    }
}

impl GetPosition for Upstream {
    fn position(&self, _context: &Context<'_>) -> SourcePosition {
        self.end
    }
}

impl GetSourceFileIndex for Upstream {
    fn source_file_index(&self) -> u32 {
        self.source_file_index
    }
}
