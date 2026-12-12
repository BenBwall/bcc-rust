//! C11 generic selection typing and selected-expression constant propagation.
//! C11: §6.5.1.1, p. 78; PDF p. 96. Children use the existing work stack.

use super::{
    Analyzer,
    SemanticErrorKind,
    expressions::ExpressionInfo,
    types::TypeKind,
};
use crate::{
    translation_phases::parsing::{
        GenericSelection,
        SyntaxOperand,
        syntax::Expression,
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Checks generic associations and preserves the selected expression.
    /// C11: §6.5.1.1 paragraphs 2-4, p. 79; PDF p. 97.
    pub(super) fn type_generic(
        &mut self,
        e: &'tu Expression<'tu>,
        generic: &'tu GenericSelection<'tu>,
    ) -> ExpressionInfo<'tu> {
        let info = self.select_association(e, generic);
        // A selection given up on before its association is known.
        self.forget_generic(generic);
        info
    }

    fn select_association(
        &mut self,
        e: &'tu Expression<'tu>,
        generic: &'tu GenericSelection<'tu>,
    ) -> ExpressionInfo<'tu> {
        let controlling = match generic.controlling {
            // GCC selects by a `hardbool` type itself, not by the `_Bool`
            // its value converts to (`attributes/hardbool.rs`).
            | SyntaxOperand::Expression(operand)
                if self
                    .types
                    .hardbool(self.expression_info(operand).ty)
                    .is_some() =>
            {
                let ty = self.expression_info(operand).ty;
                self.types.non_atomic(ty).unqualified()
            },
            | SyntaxOperand::Expression(operand) => self.converted(self.expression_info(operand)),
            | SyntaxOperand::Type(name) => self
                .resolved_type_names
                .get(&super::type_name_identity(name))
                .copied()
                .unwrap_or_else(|| self.types.unknown()),
        };
        if generic.recovered || self.types.unanalyzed(controlling) {
            // C11 §6.5.1.1p2: an association of GCC's variably modified
            // record type is invalid whatever the controlling type.
            if !generic.recovered
                && generic.associations.iter().any(|association| {
                    association.type_name.is_some_and(|name| {
                        self.resolved_type_names
                            .get(&super::type_name_identity(name))
                            .is_some_and(|&ty| self.types.variably_modified(ty))
                    })
                })
            {
                self.error(
                    SemanticErrorKind::InvalidGenericSelection,
                    e.source_vectors,
                    None,
                    None,
                );
                return Self::expression_result(e, self.types.unknown());
            }
            let ty = self.types.recovery_type(&[controlling]);
            return Self::expression_result(e, ty);
        }
        // GCC gives a bit-field narrower than its declared type, and an
        // assignment to one, a type of its own width, which no type name
        // writes: only `default` selects it (`c_build_bitfield_integer_type`).
        // C99: §6.7.2.1 paragraph 4, p. 101; PDF p. 113 (bit-field types are
        // implementation-defined).
        let narrow_bit_field = match generic.controlling {
            | SyntaxOperand::Expression(operand) =>
                self.context.configuration.compiler_identity()
                    == crate::configuration::CompilerIdentity::Gcc
                    && self
                        .expression_info(operand)
                        .promotion_width
                        .is_some_and(|width| {
                            let declared = self.types.non_atomic(self.expression_info(operand).ty);
                            self.integer_type(declared)
                                .is_some_and(|(bits, _)| u32::from(width.get()) < bits)
                        }),
            | SyntaxOperand::Type(_) => false,
        };
        let mut types = ArenaVec::new_in(self.scratch);
        let mut selected = None;
        let mut default = None;
        let mut invalid = false;
        for association in generic.associations {
            if let Some(name) = association.type_name {
                let ty = self
                    .resolved_type_names
                    .get(&super::type_name_identity(name))
                    .copied()
                    .unwrap_or_else(|| self.types.unknown());
                // C11 §6.5.1.1p2 still rejects GCC's variably modified record.
                if self.types.unanalyzed(ty) && !self.types.variably_modified(ty) {
                    let ty = self.types.recovery_type(&[ty]);
                    return Self::expression_result(e, ty);
                }
                invalid |= !self.complete_object(ty)
                    || self.types.variably_modified(ty)
                    || matches!(self.types.nodes[ty.index], TypeKind::Function { .. });
                for &previous in &types {
                    invalid |= self.types.composite(previous, ty).is_some();
                }
                types.push(ty);
                if !narrow_bit_field && self.types.composite(controlling, ty).is_some() {
                    invalid |= selected.is_some();
                    selected = Some(association.expression);
                }
            } else {
                invalid |= default.is_some();
                default = Some(association.expression);
            }
        }
        let selected = selected.or(default);
        self.note_selected_association(generic, selected);
        self.skip_unselected_generic(generic, selected);
        if invalid || selected.is_none() {
            self.error(
                SemanticErrorKind::InvalidGenericSelection,
                e.source_vectors,
                None,
                None,
            );
            return Self::expression_result(e, self.types.unknown());
        }
        selected.map_or_else(
            || Self::expression_result(e, self.types.unknown()),
            |selected| ExpressionInfo {
                expression: e,
                // C11 §6.5.1.1p4: preserve the selected value/designation,
                // including its address base and offset (C99 §6.6p9).
                selected_expression: Some(selected),
                ..self.expression_info(selected)
            },
        )
    }
}
