//! `#pragma STDC FENV_ACCESS` and `#pragma STDC FENV_ROUND` cross the batch
//! boundary by token ordinal, as `#pragma pack` does (`pragma_pack.rs`). The
//! parser gives each pragma its place: the compound statement whose braces
//! enclose it, or file scope, and records the state each compound statement
//! sets ([`FenvBlocks`]); semantic analysis reads the state in effect where
//! it evaluates a floating constant expression, and lowering where it emits
//! a floating operation. A pragma at file scope holds until another one or
//! the end of the unit, one at the start of a compound statement until the
//! end of that statement.
//! C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §6.10.6 paragraph 2,
//! p. 159; PDF p. 171. C23 (N3220): §7.6.2 paragraphs 2-4, pp. 213-214;
//! PDF pp. 226-227.

use super::SourceVectors;
use crate::util::bump::ArenaMap;

/// One `#pragma STDC FENV_ACCESS ON`, `OFF` or `DEFAULT` (which is `OFF`),
/// or one `#pragma STDC FENV_ROUND`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FenvPragma {
    /// The output-token ordinal before which the pragma appeared.
    pub(crate) position:  usize,
    /// What it sets.
    pub(crate) kind:      FenvPragmaKind,
    pub(crate) source:    SourceVectors,
    /// Where the parser found it.
    pub(crate) placement: FenvPlacement,
}

/// What a [`FenvPragma`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FenvPragmaKind {
    /// `FENV_ACCESS`: whether it turns access on.
    Access(bool),
    /// `FENV_ROUND`: the rounding direction it names.
    Round(RoundingDirection),
}

/// The direction Clang takes in `#pragma STDC FENV_ROUND` and bcc refuses:
/// roundTiesToAway.
pub(crate) const TIES_AWAY: &str = "FE_TONEARESTFROMZERO";

/// A direction `#pragma STDC FENV_ROUND` names: `FE_DYNAMIC`, or a constant
/// rounding mode. `FE_TONEARESTFROMZERO` (IEC 60559's roundTiesToAway,
/// which x86 cannot compute in) is refused where the pragma is read.
/// C23 (N3220): §7.6.2 paragraph 3, p. 213; PDF p. 226; §F.3 paragraph 10,
/// p. 515; PDF p. 528.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RoundingDirection {
    /// `FE_DYNAMIC`: the mode of the dynamic floating environment.
    Dynamic,
    /// `FE_TONEAREST`.
    ToNearest,
    /// `FE_DOWNWARD`.
    Downward,
    /// `FE_UPWARD`.
    Upward,
    /// `FE_TOWARDZERO`.
    TowardZero,
}

impl RoundingDirection {
    /// The direction a `FENV_ROUND` operand names, as Clang reads it;
    /// `None` for any other identifier, `FE_TONEARESTFROMZERO` among them,
    /// which Clang takes and bcc refuses ([`TIES_AWAY`]).
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            | "FE_DYNAMIC" => Self::Dynamic,
            | "FE_TONEAREST" => Self::ToNearest,
            | "FE_DOWNWARD" => Self::Downward,
            | "FE_UPWARD" => Self::Upward,
            | "FE_TOWARDZERO" => Self::TowardZero,
            | _ => return None,
        })
    }

    /// The constant mode as `FLT_ROUNDS` numbers it (0 toward zero, 1 to
    /// nearest, 2 upward, 3 downward), which is also what the IR's
    /// `set_rounding` takes; `None` for `FE_DYNAMIC`.
    /// C99: §5.2.4.2.2 paragraph 7, p. 24; PDF p. 36.
    pub(crate) const fn flt_rounds(self) -> Option<u8> {
        match self {
            | Self::Dynamic => None,
            | Self::TowardZero => Some(0),
            | Self::ToNearest => Some(1),
            | Self::Upward => Some(2),
            | Self::Downward => Some(3),
        }
    }

    /// The constant mode, unless the direction is `FE_DYNAMIC`: the mode
    /// whose operations lowering brackets, `FE_TONEAREST` included, since
    /// where the environment is accessible the dynamic mode may be another.
    pub(crate) const fn constant(self) -> Option<Self> {
        match self {
            | Self::Dynamic => None,
            | _ => Some(self),
        }
    }

    /// The constant mode, unless it is to nearest, the mode a translation
    /// evaluates in anyway, or `FE_DYNAMIC`: the mode semantic analysis
    /// folds in only exactly.
    pub(crate) const fn directed(self) -> Option<Self> {
        match self {
            | Self::Dynamic | Self::ToNearest => None,
            | _ => Some(self),
        }
    }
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
    /// such pragma; the statement's access is still set from its start, so
    /// that the program keeps what it asked for.
    BlockMisplaced,
}

/// What a compound statement's pragmas set until it ends: the access, and
/// the rounding direction, each when a pragma sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct FenvBlock {
    pub(crate) access: Option<bool>,
    pub(crate) round:  Option<RoundingDirection>,
}

/// The state each compound statement with a pragma sets, by the address of
/// its syntax node.
pub(crate) type FenvBlocks<'tu> = ArenaMap<'tu, usize, FenvBlock>;
