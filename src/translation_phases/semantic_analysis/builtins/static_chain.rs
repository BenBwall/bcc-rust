//! GCC's and Clang's `__builtin_call_with_static_chain (call, chain)`: the
//! call its first operand writes, made with the pointer `chain` as its static
//! chain, the hidden operand through which a nested function reaches the
//! frames around it (`%r10` on x86-64). The expression has the call's type
//! and value.
//!
//! Both compilers want a call as the first operand and a pointer as the
//! second, in their own words. GCC looks through parentheses around the
//! call, which Clang refuses; neither takes a call of a builtin, which
//! GCC calls no call at all.
//!
//! GNU extension: GCC manual, "Other Builtins".
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
//! C99: §6.5.2.2, pp. 70-72; PDF pp. 82-84 (function calls).

use super::super::{
    Analyzer,
    ExpressionInfo,
    SemanticErrorKind,
};
use crate::{
    configuration::RuleSet,
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
        },
        semantic_analysis::TypeKind,
    },
};

/// The builtin's name in diagnostics.
const NAME: &str = "__builtin_call_with_static_chain";

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Types `__builtin_call_with_static_chain (call, chain)` as its call, or
    /// reports the operand GCC or Clang refuses.
    pub(in crate::translation_phases::semantic_analysis) fn static_chain_call(
        &mut self,
        e: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
    ) -> ExpressionInfo<'tu> {
        let gcc = self.context.configuration.compiler_identity().rules() == RuleSet::Gcc;
        let &[call, chain] = args else {
            let text = if gcc {
                crate::diagnostics::format_in!(
                    self.scratch,
                    "wrong number of arguments to function '{NAME}'"
                )
            } else {
                crate::diagnostics::format_in!(
                    self.scratch,
                    "too {} arguments to function call, expected 2, have {}",
                    if args.len() < 2 { "few" } else { "many" },
                    args.len()
                )
            };
            self.static_chain_error(e, &text);
            return Self::expression_result(e, self.types.unknown());
        };
        let mut inner = call;
        while gcc && let ExpressionType::Parenthesized { expression } = inner.kind {
            inner = expression;
        }
        let ExpressionType::Call {
            function_expression,
            ..
        } = inner.kind
        else {
            return self.static_chain_refusal(e, gcc, true);
        };
        let mut callee = function_expression;
        while let ExpressionType::Parenthesized { expression } = callee.kind {
            callee = expression;
        }
        let builtin = self
            .expression_info(callee)
            .binding
            .is_some_and(|binding| self.bindings[binding].origin.descriptor().is_some());
        if builtin {
            if gcc {
                return self.static_chain_refusal(e, gcc, true);
            }
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "first argument to {NAME} must not be a builtin call"
            );
            self.static_chain_error(e, &text);
            return Self::expression_result(e, self.types.unknown());
        }
        let chain_info = self.expression_info(chain);
        let chain_type = self.converted(chain_info);
        if self.types.unanalyzed(chain_type) {
            return Self::expression_result(e, self.types.unknown());
        }
        if !matches!(self.types.nodes[chain_type.index], TypeKind::Pointer(_)) {
            return self.static_chain_refusal(e, gcc, false);
        }
        let result = self.expression_info(call).ty;
        Self::expression_result(e, result)
    }

    /// Reports an operand of `__builtin_call_with_static_chain` that is not
    /// a call (`first`) or not a pointer, in the compiler's words.
    fn static_chain_refusal(
        &mut self,
        e: &'tu Expression<'tu>,
        gcc: bool,
        first: bool,
    ) -> ExpressionInfo<'tu> {
        let text = match (gcc, first) {
            | (true, true) => crate::diagnostics::format_in!(
                self.scratch,
                "first argument to '{NAME}' must be a call expression"
            ),
            | (true, false) => crate::diagnostics::format_in!(
                self.scratch,
                "second argument to '{NAME}' must be a pointer type"
            ),
            | (false, true) => crate::diagnostics::format_in!(
                self.scratch,
                "first argument to {NAME} must be a non-member call expression"
            ),
            | (false, false) => crate::diagnostics::format_in!(
                self.scratch,
                "second argument to {NAME} must be of pointer type"
            ),
        };
        self.static_chain_error(e, &text);
        Self::expression_result(e, self.types.unknown())
    }

    /// Reports `text`, the compiler's words, at the builtin's call.
    fn static_chain_error(&mut self, e: &'tu Expression<'tu>, text: &str) {
        let text = self.context.string_cache.intern(text);
        self.error(
            SemanticErrorKind::StaticChainOperand,
            e.source_vectors,
            Some(text),
            None,
        );
    }
}
