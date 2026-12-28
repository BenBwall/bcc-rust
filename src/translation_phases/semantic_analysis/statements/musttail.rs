//! Clang's `musttail` statement attribute: `[[clang::musttail]] return
//! f (...);` or its GNU spelling requires the call to reuse the caller's
//! frame. Clang checks the statement where the attribute is
//! (`handleMustTailAttr` in `SemaStmtAttr.cpp`) and the call once the
//! return's operand is analyzed (`Sema::checkMustTailAttr` in
//! `SemaStmt.cpp`): the attribute takes no arguments and applies to a
//! `return` alone, whose value must be a call (through parentheses); the
//! callee must have a prototype, neither function may be variadic, the two
//! must have the same calling convention as their types keep it
//! (`conventions.rs`), and the same result type and parameter types, each
//! compared as Clang's `hasSimilarType` does, qualifiers ignored at every
//! pointer level. A checked call is recorded for lowering, which marks it
//! `musttail` ([`crate::ir::TailCall::MustTail`]); whether the target can
//! then make the call a sibling call is the back end's to say.
//!
//! What bcc does not check: `not_tail_called`, which bcc accepts and
//! ignores. Clang's notes about the callee point at the start of its
//! declaration; bcc's point at the start of the specifiers on the line of
//! its name.
//! Clang extension: Clang Attributes Reference, `musttail`.
//! <https://clang.llvm.org/docs/AttributeReference.html#musttail>
//!
//! GCC 14 has no `musttail` (GCC 15 added it), and under its identity no
//! spelling requires a tail call: `[[gnu::musttail]]` is ignored with a
//! warning, and a GNU attribute list that opens a block item belongs to a
//! declaration, so a `return` after `__attribute__((musttail))` is GCC's
//! syntax error ([`Analyzer::check_gcc_statement_attributes`]).

use super::super::{
    Analyzer,
    SemanticErrorKind,
    attributes::{
        MustTailForm,
        musttail_form,
    },
    types::{
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::CompilerIdentity,
    diagnostics::format_in,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributeSyntax,
            syntax::{
                AttributedStatement,
                BlockItem,
                Expression,
                ExpressionSlot,
                ExpressionType,
                StatementType as S,
            },
        },
    },
};

/// A `musttail` attribute on a `return` whose operand is still being
/// analyzed: the statement's place, which [`Analyzer::finish_musttail`]
/// matches, and how the attribute was written.
#[derive(Clone, Copy)]
pub(super) struct PendingMustTail {
    statement: SourceVectors,
    form:      MustTailForm,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Under GCC's identity, refuses a `return` that a block item opens
    /// with GNU attributes, as GCC 14 does: it parses the attributes as a
    /// declaration's specifiers and then finds the keyword where it wants a
    /// declarator ("expected identifier or '(' before 'return'"). Clang
    /// applies them to the statement, `musttail` among them.
    /// GNU extension: GCC manual, "Statement Attributes", "Attribute
    /// Syntax".
    pub(in crate::translation_phases::semantic_analysis) fn check_gcc_statement_attributes(
        &mut self,
        items: &'tu [BlockItem<'tu>],
    ) {
        if self.context.configuration.compiler_identity() != CompilerIdentity::Gcc {
            return;
        }
        for item in items {
            let BlockItem::Statement(statement) = item else {
                continue;
            };
            let S::Attributed(attributed) = statement.kind else {
                continue;
            };
            if attributed.attributes.syntax == AttributeSyntax::Gnu
                && matches!(attributed.statement.kind, S::Return(_))
            {
                let text = "expected identifier or '(' before 'return'";
                let name = self.context.string_cache.intern(text);
                self.error_with_notes(
                    SemanticErrorKind::GccStatementAttributes,
                    attributed.statement.source_vectors,
                    Some(name),
                );
            }
        }
    }

    /// Checks where a `musttail` attribute of `attributed` stands: it takes
    /// no arguments and applies to `return` statements alone. A `return`
    /// waits for its operand ([`Self::finish_musttail`]).
    pub(in crate::translation_phases::semantic_analysis) fn check_musttail_attribute(
        &mut self,
        attributed: &AttributedStatement<'tu>,
    ) {
        let Some(form) = musttail_form(attributed.attributes, self.context) else {
            return;
        };
        let spelling = form.spelling();
        if form.arguments {
            let text = format_in!(self.scratch, "'{spelling}' attribute takes no arguments");
            self.musttail_error(form.start, text, &[]);
            return;
        }
        let mut statement = attributed.statement;
        while let S::Attributed(inner) = statement.kind {
            statement = inner.statement;
        }
        if !matches!(statement.kind, S::Return(_)) {
            // Before an identifier's label the attributes are the label's,
            // which Clang takes for a declaration.
            let text = if matches!(statement.kind, S::Label(..)) {
                format_in!(
                    self.scratch,
                    "'{spelling}' attribute cannot be applied to a declaration"
                )
            } else {
                format_in!(
                    self.scratch,
                    "'{spelling}' attribute only applies to return statements"
                )
            };
            self.musttail_error(form.start, text, &[]);
            return;
        }
        self.statements.musttail = Some(PendingMustTail {
            statement: statement.source_vectors,
            form,
        });
    }

    /// Checks the call of the `return` at `source` that a `musttail`
    /// attribute marks, once its operand `slot` is analyzed, and records
    /// it for lowering.
    pub(in crate::translation_phases::semantic_analysis) fn finish_musttail(
        &mut self,
        slot: Option<ExpressionSlot<'tu>>,
        source: SourceVectors,
    ) {
        let Some(pending) = self.statements.musttail else {
            return;
        };
        if pending.statement != source {
            return;
        }
        self.statements.musttail = None;
        let spelling = pending.form.spelling();
        let call = slot
            .and_then(super::slot_expression)
            .and_then(without_parentheses);
        let Some((call, callee)) = call else {
            let text = format_in!(
                self.scratch,
                "'{spelling}' attribute requires that the return value is the result of a \
                 function call"
            );
            self.musttail_error(source, text, &[]);
            return;
        };
        let Some(function) = self.functions.current else {
            return;
        };
        let callee_info = self.expression_info(callee);
        let callee_type = match self.types.nodes[callee_info.ty.index] {
            | TypeKind::Pointer(pointee) => pointee,
            | _ => callee_info.ty,
        };
        let TypeKind::Function {
            result: callee_result,
            parameters: callee_parameters,
            prototype,
            variadic: callee_variadic,
            ..
        } = self.types.nodes[callee_type.index]
        else {
            return;
        };
        let callee_binding = self.expression_info(strip_parentheses(callee)).binding;
        let callee_place = callee_binding.map_or(callee.source_vectors, |binding| {
            self.bindings[binding].name.source_vectors
        });
        if !prototype {
            let text = format_in!(
                self.scratch,
                "'{spelling}' attribute requires that both caller and callee functions have a \
                 prototype"
            );
            let note = "add 'void' to the parameter list to turn an old-style K&R function \
                        declaration into a prototype";
            let notes = if callee_binding.is_some() {
                &[(callee_place, note)][..]
            } else {
                &[]
            };
            self.musttail_error(source, text, notes);
            return;
        }
        let own_type = function
            .binding
            .map(|binding| self.types.nodes[self.bindings[binding].ty.index]);
        let own_variadic = matches!(own_type, Some(TypeKind::Function { variadic: true, .. }));
        if callee_variadic || own_variadic {
            let text = format_in!(
                self.scratch,
                "'{spelling}' attribute may not be used with variadic functions"
            );
            self.musttail_error(source, text, &[]);
            return;
        }
        // Clang compares the conventions next, by identity (a `vectorcall`
        // function tail-calls a `vectorcall` one), naming the default
        // `cdecl`; its first note is at the start of the callee's
        // declaration specifiers, past leading `[[...]]` lists
        // (`Sema::checkMustTailAttr`).
        let own_convention = own_type.map_or(
            crate::translation_phases::semantic_analysis::types::Convention::Default,
            |kind| super::super::conventions::function_abi(kind).convention(),
        );
        let callee_convention =
            super::super::conventions::function_abi(self.types.nodes[callee_type.index])
                .convention();
        if own_convention != callee_convention {
            let text = match callee_binding {
                | Some(binding) => format_in!(
                    self.scratch,
                    "cannot perform a tail call to function '{}' because it uses an incompatible \
                     calling convention",
                    self.context
                        .string_cache
                        .at(self.bindings[binding].name.name)
                ),
                | None =>
                    "cannot perform a tail call to function because it uses an incompatible \
                     calling convention",
            };
            let note = format_in!(
                self.scratch,
                "target function has calling convention {} (expected {})",
                callee_convention.name(),
                own_convention.name()
            );
            let required = format_in!(
                self.scratch,
                "tail call required by '{spelling}' attribute here"
            );
            let declared = self.context.specifiers_on_line(callee_place);
            self.musttail_error(
                source,
                text,
                &[(declared, note), (pending.form.start, required)],
            );
            return;
        }
        // A definition with an identifier list compares the parameters it
        // declares, as Clang does.
        let own_parameters = match own_type {
            | Some(TypeKind::Function {
                parameters,
                prototype: true,
                ..
            }) => parameters,
            | _ => &*self
                .scratch
                .alloc_slice_fill_iter(function.parameters.iter().map(|parameter| parameter.ty)),
        };
        if let Some(mismatch) = self.signature_mismatch(
            function.result,
            own_parameters,
            callee_result,
            callee_parameters,
        ) {
            let text = match callee_binding {
                | Some(binding) => format_in!(
                    self.scratch,
                    "cannot perform a tail call to function '{}' because its signature is \
                     incompatible with the calling function",
                    self.context
                        .string_cache
                        .at(self.bindings[binding].name.name)
                ),
                | None =>
                    "cannot perform a tail call to function because its signature is incompatible \
                     with the calling function",
            };
            let required = format_in!(
                self.scratch,
                "tail call required by '{spelling}' attribute here"
            );
            self.musttail_error(
                source,
                text,
                &[(callee_place, mismatch), (pending.form.start, required)],
            );
            return;
        }
        _ = self
            .musttail_calls
            .insert(std::ptr::from_ref(call).addr(), ());
    }

    /// Clang's note about how the callee's signature differs from the
    /// caller's, or `None` when the two match: the result type first, then
    /// the number of parameters, then each parameter in turn.
    fn signature_mismatch(
        &self,
        own_result: TypeId,
        own_parameters: &[TypeId],
        callee_result: TypeId,
        callee_parameters: &[TypeId],
    ) -> Option<&'tu str> {
        let arena = self.types.tu;
        if !self.similar(own_result, callee_result) {
            return Some(format_in!(
                arena,
                "target function has different return type ('{}' expected but has '{}')",
                self.musttail_type(own_result),
                self.musttail_type(callee_result)
            ));
        }
        if own_parameters.len() != callee_parameters.len() {
            return Some(format_in!(
                arena,
                "target function has different number of parameters (expected {} but has {})",
                own_parameters.len(),
                callee_parameters.len()
            ));
        }
        for (index, (&caller, &callee)) in own_parameters.iter().zip(callee_parameters).enumerate()
        {
            if !self.similar(callee, caller) {
                return Some(format_in!(
                    arena,
                    "target function has type mismatch at {} parameter (expected '{}' but has \
                     '{}')",
                    ordinal(index + 1, arena),
                    self.musttail_type(callee),
                    self.musttail_type(caller)
                ));
            }
        }
        None
    }

    /// Whether `a` and `b` are the same type once the qualifiers at every
    /// pointer level are dropped (Clang's `ASTContext::hasSimilarType`).
    fn similar(&self, mut a: TypeId, mut b: TypeId) -> bool {
        loop {
            a = a.unqualified();
            b = b.unqualified();
            if a == b {
                return true;
            }
            match (self.types.nodes[a.index], self.types.nodes[b.index]) {
                | (TypeKind::Pointer(next_a), TypeKind::Pointer(next_b)) => {
                    a = next_a;
                    b = next_b;
                },
                | _ => return false,
            }
        }
    }

    /// `ty` unqualified, as Clang spells it in these notes.
    fn musttail_type(&self, ty: TypeId) -> &'tu str {
        self.type_spelling(ty.unqualified(), false)
            .unwrap_or("<type>")
    }

    /// Reports a `musttail` error in Clang's words at `site`, with the
    /// notes `notes` at places of their own.
    #[cold]
    #[inline(never)]
    fn musttail_error(&mut self, site: SourceVectors, text: &str, notes: &[(SourceVectors, &str)]) {
        let name = self.context.string_cache.intern(text);
        let mut related = super::super::RelatedNotes::default();
        for (slot, &(place, note)) in related.notes.iter_mut().zip(notes) {
            *slot = Some((
                self.context.file_location(place),
                self.context.string_cache.intern(note),
            ));
        }
        self.with_related_notes(related, |analyzer| {
            analyzer.error_with_notes(SemanticErrorKind::MustTail, site, Some(name));
        });
    }
}

/// The call `e` is through parentheses, with its callee expression.
fn without_parentheses<'tu>(
    e: &'tu Expression<'tu>,
) -> Option<(&'tu Expression<'tu>, &'tu Expression<'tu>)> {
    match strip_parentheses(e).kind {
        | ExpressionType::Call {
            function_expression,
            ..
        } => Some((strip_parentheses(e), function_expression)),
        | _ => None,
    }
}

/// `e` without the parentheses around it.
fn strip_parentheses<'tu>(mut e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
    while let ExpressionType::Parenthesized { expression } = e.kind {
        e = expression;
    }
    e
}

/// `n` as an English ordinal, as Clang prints `%ordinal`: `1st`, `2nd`,
/// `3rd`, `4th`, `11th`, `21st`.
fn ordinal(n: usize, arena: &crate::util::bump::Bump) -> &str {
    let suffix = match (n % 10, n % 100) {
        | (_, 11..=13) => "th",
        | (1, _) => "st",
        | (2, _) => "nd",
        | (3, _) => "rd",
        | _ => "th",
    };
    format_in!(arena, "{n}{suffix}")
}
