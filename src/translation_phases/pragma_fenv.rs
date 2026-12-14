//! `#pragma STDC FENV_ACCESS` crosses the batch boundary by token ordinal,
//! as `#pragma pack` does (`pragma_pack.rs`). The parser gives each pragma
//! its place: the compound statement whose braces enclose it, or file scope,
//! and records the state each compound statement sets
//! ([`FenvBlocks`]); semantic analysis reads the state in effect where it
//! evaluates a floating constant expression. A pragma at file scope holds
//! until another one or the end of the unit, one at the start of a compound
//! statement until the end of that statement.
//! C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §6.10.6 paragraph 2,
//! p. 159; PDF p. 171.

use super::SourceVectors;
use crate::util::bump::ArenaMap;

/// One `#pragma STDC FENV_ACCESS ON`, `OFF` or `DEFAULT` (which is `OFF`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FenvPragma {
    /// The output-token ordinal before which the pragma appeared.
    pub(crate) position:  usize,
    /// Whether it turns access on.
    pub(crate) on:        bool,
    pub(crate) source:    SourceVectors,
    /// Where the parser found it.
    pub(crate) placement: FenvPlacement,
}

/// Where a [`FenvPragma`] stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FenvPlacement {
    /// No compound statement encloses it: between two external
    /// declarations, or misplaced inside one.
    FileScope,
    /// Before the first item of the compound statement that encloses it.
    BlockStart,
    /// Inside a compound statement, after its first item, where C allows no
    /// such pragma; the statement's state is still set from its start, so
    /// that the program keeps what it asked for.
    BlockMisplaced,
}

/// The state each compound statement with a pragma sets, by the address of
/// its syntax node.
pub(crate) type FenvBlocks<'tu> = ArenaMap<'tu, usize, bool>;
