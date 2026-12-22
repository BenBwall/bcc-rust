//! The pragmas that give the functions declared after them a `target`
//! attribute cross the batch boundary by token ordinal, as `#pragma pack`
//! does (`pragma_pack.rs`): GCC's `#pragma GCC target`, `push_options`,
//! `pop_options` and `reset_options`, and Clang's `#pragma clang attribute
//! push(__attribute__((target("..."))), apply_to = function)` and `pop`.
//! The preprocessor records each with its operands ([`TargetPragma`]), and
//! under GCC also changes the feature macros (`__AVX2__`) from the pragma on,
//! as GCC 14 does in `ix86_pragma_target_parse`; Clang's pragma changes no
//! macro. Semantic analysis replays them root by root ([`TargetRegions`]) and
//! gives each function declared in a region the region's text as a `target`
//! attribute: GCC reads it before the declaration's own `target`
//! (`decl_attributes` puts `current_target_pragma` first), Clang after it,
//! so that the declaration's own wins (`Sema::AddPragmaAttributes`), and the
//! outermost region's `target` before an inner one's.
//! Each compiler reads the text as it reads the attribute's
//! (`semantic_analysis/attributes/function_target.rs`).
//! GNU extension: GCC manual, "Function Specific Option Pragmas".
//! <https://gcc.gnu.org/onlinedocs/gcc/Function-Specific-Option-Pragmas.html>
//! Clang extension: Clang Language Extensions, "Specifying an attribute for
//! multiple declarations (#pragma clang attribute)".
//! <https://clang.llvm.org/docs/LanguageExtensions.html#specifying-an-attribute-for-multiple-declarations-pragma-clang-attribute>
//! C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
//! PDF p. 171.

use super::SourceVectors;
use crate::{
    diagnostics::format_in,
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// One target pragma.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TargetPragma<'tu> {
    /// The output-token ordinal before which the pragma appeared.
    pub(crate) position:  usize,
    pub(crate) operation: TargetOperation<'tu>,
    /// Where the pragma's name stands.
    pub(crate) source:    SourceVectors,
}

/// What a [`TargetPragma`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetOperation<'tu> {
    /// `#pragma GCC target`, whose strings GCC appends to the list in force,
    /// one line per pragma, as GCC reads each pragma on its own.
    Target(TargetText<'tu>),
    /// `#pragma GCC optimize`, whose strings GCC appends to the lists in
    /// force for the functions after it, as an `optimize` attribute's
    /// (`semantic_analysis/attributes/optimize.rs`).
    Optimize(TargetText<'tu>),
    /// `#pragma GCC push_options`: saves the lists in force.
    PushOptions,
    /// `#pragma GCC pop_options`: restores the last list saved.
    PopOptions,
    /// `#pragma GCC reset_options`: back to the command line's features.
    ResetOptions,
    /// `#pragma clang attribute namespace.push`, which opens a group, with
    /// its attribute's text when that is a `target` that applies to
    /// functions.
    ClangPush {
        namespace: Option<&'tu str>,
        target:    Option<TargetText<'tu>>,
    },
    /// `#pragma clang attribute (...)`: one more attribute for the latest
    /// group.
    ClangAttribute(Option<TargetText<'tu>>),
    /// `#pragma clang attribute namespace.pop`: closes the latest group of
    /// the namespace.
    ClangPop { namespace: Option<&'tu str> },
    /// What Clang refuses of a `#pragma clang attribute`, or bcc does not
    /// implement, in Clang's words where Clang refuses it, reported where
    /// Clang reports it, while parsing.
    ClangRefusal {
        message: &'tu str,
        source:  SourceVectors,
    },
}

/// The text of a `target` that a pragma gives functions, and where its
/// (last) string literal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TargetText<'tu> {
    pub(crate) text:    &'tu str,
    pub(crate) literal: SourceVectors,
}

/// A pragma that has nothing to undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetMisuse {
    /// `pop_options` or `pop` without a `push`.
    PopWithoutPush,
    /// Clang's `#pragma clang attribute (...)` outside any group.
    AttributeWithoutPush,
}

/// The target pragmas in force at a point, from both compilers' pragmas.
pub(crate) struct TargetRegions<'a, 'tu> {
    /// GCC's list in force, if a pragma set one.
    gcc:      Option<TargetText<'tu>>,
    /// The `optimize` lists of GCC's pragmas in force, joined by commas.
    optimize: Option<TargetText<'tu>>,
    /// What each `push_options` saved.
    saved:    ArenaVec<'a, (Option<TargetText<'tu>>, Option<TargetText<'tu>>)>,
    /// Clang's attributes in force, outermost first.
    clang:    ArenaVec<'a, ClangEntry<'tu>>,
}

/// One attribute of a `#pragma clang attribute` group.
#[derive(Debug, Clone, Copy)]
struct ClangEntry<'tu> {
    /// Whether it opens a group, which a `pop` of `namespace` closes, or
    /// joins the latest one.
    opens:     bool,
    namespace: Option<&'tu str>,
    target:    Option<TargetText<'tu>>,
}

impl<'a, 'tu> TargetRegions<'a, 'tu> {
    pub(crate) fn new_in(arena: &'a Bump) -> Self {
        Self {
            gcc:      None,
            optimize: None,
            saved:    ArenaVec::new_in(arena),
            clang:    ArenaVec::new_in(arena),
        }
    }

    /// Carries out `operation`; GCC's lists joined by commas are kept in
    /// `arena`.
    pub(crate) fn apply(
        &mut self,
        operation: TargetOperation<'tu>,
        arena: &'tu Bump,
    ) -> Result<(), TargetMisuse> {
        match operation {
            | TargetOperation::Target(text) => {
                self.gcc = Some(match self.gcc {
                    | Some(previous) => TargetText {
                        text:    format_in!(arena, "{}\n{}", previous.text, text.text),
                        literal: text.literal,
                    },
                    | None => text,
                });
            },
            | TargetOperation::Optimize(text) => {
                self.optimize = Some(match self.optimize {
                    | Some(previous) => TargetText {
                        text:    format_in!(arena, "{},{}", previous.text, text.text),
                        literal: text.literal,
                    },
                    | None => text,
                });
            },
            | TargetOperation::PushOptions => self.saved.push((self.gcc, self.optimize)),
            | TargetOperation::PopOptions =>
                (self.gcc, self.optimize) = self.saved.pop().ok_or(TargetMisuse::PopWithoutPush)?,
            | TargetOperation::ResetOptions => (self.gcc, self.optimize) = (None, None),
            | TargetOperation::ClangPush { namespace, target } => self.clang.push(ClangEntry {
                opens: true,
                namespace,
                target,
            }),
            | TargetOperation::ClangAttribute(target) => {
                if self.clang.is_empty() {
                    return Err(TargetMisuse::AttributeWithoutPush);
                }
                self.clang.push(ClangEntry {
                    opens: false,
                    namespace: None,
                    target,
                });
            },
            | TargetOperation::ClangRefusal { .. } => {},
            | TargetOperation::ClangPop { namespace } => {
                // The group and the attributes that joined it; groups of
                // other namespaces pushed since stay.
                let group = self
                    .clang
                    .iter()
                    .rposition(|entry| entry.opens && entry.namespace == namespace)
                    .ok_or(TargetMisuse::PopWithoutPush)?;
                let end = self.clang[group + 1..]
                    .iter()
                    .position(|entry| entry.opens)
                    .map_or(self.clang.len(), |next| group + 1 + next);
                for _ in group..end {
                    _ = self.clang.remove(group);
                }
            },
        }
        Ok(())
    }

    /// The `target` text GCC's pragmas give the functions declared here.
    pub(crate) const fn gcc(&self) -> Option<TargetText<'tu>> {
        self.gcc
    }

    /// The `optimize` lists GCC's pragmas give the functions declared here,
    /// joined by commas, and where the last one stands.
    pub(crate) const fn gcc_optimize(&self) -> Option<TargetText<'tu>> {
        self.optimize
    }

    /// The `target` text Clang's pragmas give the functions declared here:
    /// the outermost one's.
    pub(crate) fn clang(&self) -> Option<TargetText<'tu>> {
        self.clang.iter().find_map(|entry| entry.target)
    }

    /// Whether a Clang group is still open.
    pub(crate) fn clang_open(&self) -> bool {
        self.clang.iter().any(|entry| entry.opens)
    }
}
