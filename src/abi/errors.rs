//! What ABI lowering reports instead of lowering a module. An error names
//! its function, since the IR keeps no source positions, and renders through
//! the shared diagnostic interface without a location.

use std::fmt;

use crate::{
    diagnostics::{
        Diagnostic,
        Explanation,
        ToDiagnostic,
        format_in,
    },
    ir::Type,
    translation_phases::{
        Context,
        ErrorSeverity,
        SourceVectors,
    },
    util::bump::Bump,
};

/// A case ABI lowering does not handle, in the function where it appears.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AbiError<'ir> {
    pub(crate) function: &'ir str,
    pub(crate) kind:     AbiErrorKind,
}

/// What ABI lowering does not handle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(
    variant_size_differences,
    reason = "The aggregate-size refusal retains the full input size for its diagnostic."
)]
pub(crate) enum AbiErrorKind {
    /// A `va_arg` of a type the target's expansion does not read yet.
    VaArgType(Type),
    /// An aggregate whose low eightbyte has no class but whose high one
    /// does, which no C type without vector or attribute extensions has.
    EmptyLowEightbyte,
    /// An aggregate cannot fit the IR's `u32`-sized stack storage.
    AggregateTooLarge(u64),
    /// The input or lowered signature cannot fit `u32` parameter indices.
    TooManyParameters,
    /// `apply_args`, `apply` or `apply_return` for a convention whose
    /// blocks are not implemented: only System V x86-64's are
    /// ([`apply`](super::apply)).
    ApplyConvention,
    /// A `musttail` call whose result the target returns through memory the
    /// caller must copy after the call (a Win64 `__int128`, or a register
    /// result the caller does not hand on as its own).
    MustTailResult,
    /// A `musttail` call that would pass an argument as the address of a
    /// copy in the caller's frame (a Win64 `__int128` or larger structure).
    MustTailArgument,
}

impl fmt::Display for AbiError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}: ", self.function)?;
        match self.kind {
            | AbiErrorKind::VaArgType(ty) => write!(
                f,
                "va_arg of type {ty} is not yet supported by ABI lowering for this target"
            ),
            | AbiErrorKind::EmptyLowEightbyte => f.write_str(
                "an aggregate whose first eightbyte holds no member is not yet supported by ABI \
                 lowering",
            ),
            | AbiErrorKind::AggregateTooLarge(size) => write!(
                f,
                "aggregate size {size} exceeds ABI lowering's stack-slot limit of {} bytes",
                u32::MAX,
            ),
            | AbiErrorKind::ApplyConvention => f.write_str(
                "__builtin_apply_args, __builtin_apply and __builtin_return are implemented only \
                 for the System V x86-64 calling convention",
            ),
            | AbiErrorKind::MustTailResult => f.write_str(
                "cannot perform the tail call that 'musttail' requires: the target returns this \
                 call's result through memory the caller must copy after the call",
            ),
            | AbiErrorKind::MustTailArgument => f.write_str(
                "cannot perform the tail call that 'musttail' requires: the target passes an \
                 argument as the address of a copy in the caller's frame",
            ),
            | AbiErrorKind::TooManyParameters =>
                f.write_str("the signature exceeds ABI lowering's limit of 4294967295 parameters"),
        }
    }
}

impl ToDiagnostic for AbiError<'_> {
    fn diagnostic_in<'d>(
        &self,
        _context: &Context<'_>,
        source: SourceVectors,
        arena: &'d Bump,
    ) -> Diagnostic<'d> {
        Explanation::new(arena, format_in!(arena, "{self}"))
            .note("the program is valid C; this compiler cannot translate it yet")
            .at(ErrorSeverity::Error, source)
    }
}
