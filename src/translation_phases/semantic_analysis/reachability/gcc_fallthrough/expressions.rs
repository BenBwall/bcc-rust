//! GCC's statements for an expression statement, after the folding its
//! front end does before the gimplifier reads the tree: a constant
//! condition selects its operand, and an operand that decides nothing is
//! dropped.
//! GCC: `c_fully_fold` in `c-fold.cc`; `fold_ternary_loc` and
//! `fold_truth_andor` in `fold-const.cc`.
//! C99: §6.5.13-§6.5.15, pp. 89-91; PDF pp. 101-103; §6.6, pp. 95-97;
//! PDF pp. 107-109; §6.8.3, p. 132; PDF p. 144.

use super::{
    Lowering,
    lowering::Branch,
    sequence::{
        Gimple,
        first_token,
    },
};
use crate::{
    translation_phases::{
        parsing::syntax::{
            BlockItem,
            Expression,
        },
        semantic_analysis::{
            Analyzer,
            ConstantClass,
            ExpressionType as E,
            UnaryOperator,
            reachability::{
                B,
                S,
            },
            unused::GccLocation,
        },
    },
    util::bump::ArenaVec,
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// GCC's statements for the expression statement `e`: none if it has
    /// no side effect, and otherwise those of its last evaluated part,
    /// whose place is the tree's.
    pub(super) fn gcc_lower_expression(&mut self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) {
        self.gcc_lower_expression_at(l, e, None);
    }

    /// [`Self::gcc_lower_expression`] for a tree GCC's folding moved to
    /// `place`, when it did: a conditional expression with a constant
    /// condition is its selected operand, at the conditional's place.
    fn gcc_lower_expression_at(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
        place: Option<GccLocation>,
    ) {
        let inner = self.gcc_relocated_operand(e);
        let inner = match inner.kind {
            | E::Cast {
                operand_expression, ..
            } if self.is_void_or_unknown(inner) => self.gcc_relocated_operand(operand_expression),
            | _ => inner,
        };
        match inner.kind {
            | E::Binary {
                operator: B::Comma,
                left_expression,
                right_expression,
            } => {
                self.gcc_lower_expression(l, left_expression);
                self.gcc_lower_expression(l, right_expression);
            },
            // `1 && x` and `0 || x` are `x`, and `0 && x` and `1 || x`
            // nothing; a constant on the right leaves the left operand's
            // effects.
            | E::Binary {
                operator: operator @ (B::LogicalAnd | B::LogicalOr),
                left_expression,
                right_expression,
            } if self.gcc_condition_truth(left_expression).is_some()
                || self.gcc_condition_truth(right_expression).is_some() =>
            {
                let decided = operator == B::LogicalOr;
                match self.gcc_condition_truth(left_expression) {
                    | Some(left) if left == decided => {},
                    | Some(_) => self.gcc_lower_expression(l, right_expression),
                    | None => self.gcc_lower_expression(l, left_expression),
                }
            },
            // Any other `&&` or `||` computes its truth value by branches
            // that store it, at the operator, and end in a label GCC made.
            | E::Binary {
                operator: B::LogicalAnd | B::LogicalOr,
                ..
            } => {
                self.gcc_lower_operands(l, inner);
                let at = place.unwrap_or_else(|| self.gcc_operator_place(e));
                l.sequence.push(Gimple::Statement { at, falls: true });
                let end = l.label();
                l.push_label(end, false);
            },
            | E::StatementExpression(body) => {
                let bind = l.open(GccLocation::point(first_token(body)), false);
                self.gcc_lower(l, body);
                l.close(bind);
            },
            | E::Conditional(conditional) => {
                let own = self.gcc_operator_place(inner);
                if let Some(taken) = self.gcc_condition_truth(conditional.condition_expression) {
                    let operand = if taken {
                        conditional.then_expression
                    } else {
                        conditional.else_expression
                    };
                    self.gcc_lower_expression_at(l, operand, place.or(Some(own)));
                    return;
                }
                // One whose value is not used is an `if`, without the
                // operand that has no side effect.
                let at = place.unwrap_or(own);
                let condition = conditional.condition_expression;
                let then = Branch::Expression(conditional.then_expression);
                let otherwise = Branch::Expression(conditional.else_expression);
                match (
                    self.computes_more(conditional.then_expression, true),
                    self.computes_more(conditional.else_expression, true),
                ) {
                    | (true, true) =>
                        self.gcc_lower_if(l, at, Some(condition), then, Some(otherwise)),
                    | (true, false) => self.gcc_lower_if(l, at, Some(condition), then, None),
                    | (false, true) => self.gcc_lower_unless(l, at, condition, otherwise),
                    | (false, false) => self.gcc_lower_expression(l, condition),
                }
            },
            | E::Call {
                function_expression,
                ..
            } => {
                self.gcc_lower_operands(l, inner);
                let falls = !self.gcc_callee_does_not_return(function_expression);
                l.sequence.push(Gimple::Statement {
                    at: place.unwrap_or(GccLocation {
                        caret:  first_token(inner),
                        extent: inner.source_vectors,
                    }),
                    falls,
                });
            },
            | _ if !self.computes_more(inner, true) => {},
            | _ => {
                self.gcc_lower_operands(l, inner);
                let at = place.unwrap_or_else(|| {
                    self.gcc_location(e)
                        .unwrap_or_else(|| GccLocation::point(first_token(inner)))
                });
                l.sequence.push(Gimple::Statement { at, falls: true });
            },
        }
    }

    /// GCC's statements for the statement expressions among the operands
    /// of `e`, which come before the statement that reads their values;
    /// each is a scope that ends in the statement storing its value.
    /// GNU extension: GCC manual, "Statements and Declarations in
    /// Expressions".
    pub(super) fn gcc_lower_operands(&mut self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) {
        if !l.statement_expressions {
            return;
        }
        let mut bodies = ArenaVec::new_in(self.scratch);
        self.statement_expressions(e, &mut bodies);
        for body in bodies {
            let place = GccLocation::point(first_token(body));
            let bind = l.open(place, false);
            self.gcc_lower(l, body);
            if let S::Compound { items } = body.kind
                && let Some(BlockItem::Statement(last)) = items.as_slice().last()
                && let S::Expression(_) = last.kind
            {
                l.sequence.push(Gimple::Statement {
                    at:    GccLocation::point(first_token(*last)),
                    falls: true,
                });
            }
            l.close(bind);
        }
    }

    /// The truth of the condition `e` where GCC's front end folds it to a
    /// constant before the gimplifier reads it (`c_fully_fold`, `fold`):
    /// an arithmetic constant expression, an address that is never null,
    /// and what `!`, `&&`, `||` and `?:` make of those; an operand with no
    /// side effect is dropped beside one that decides. A name of a
    /// `const` object is no constant in C, and `__builtin_constant_p` of
    /// an operand that is none is left for later.
    /// C99: §6.6, pp. 95-97; PDF pp. 107-109.
    pub(super) fn gcc_condition_truth(&self, e: &'tu Expression<'tu>) -> Option<bool> {
        let inner = Self::without_parentheses(e);
        let info = self.expression_info(inner);
        if info.runtime_query {
            return None;
        }
        if let Some(value) = info.integer {
            return Some(!value.is_zero());
        }
        if let Some(value) = info.floating() {
            return Some(value.truth());
        }
        match inner.kind {
            | E::StringLiteral(_) => Some(true),
            | E::Unary {
                operator: UnaryOperator::LogicalNot,
                operand_expression,
            } => self
                .gcc_condition_truth(operand_expression)
                .map(|truth| !truth),
            | E::Binary {
                operator: operator @ (B::LogicalAnd | B::LogicalOr),
                left_expression,
                right_expression,
            } => {
                let decided = operator == B::LogicalOr;
                match (
                    self.gcc_condition_truth(left_expression),
                    self.gcc_condition_truth(right_expression),
                ) {
                    | (Some(left), _) if left == decided => Some(decided),
                    | (Some(_), right) => right,
                    | (None, Some(right))
                        if right == decided && !self.computes_more(left_expression, true) =>
                        Some(decided),
                    | _ => None,
                }
            },
            | E::Conditional(conditional) => {
                let then = self.gcc_condition_truth(conditional.then_expression);
                let otherwise = self.gcc_condition_truth(conditional.else_expression);
                match self.gcc_condition_truth(conditional.condition_expression) {
                    | Some(true) => then,
                    | Some(false) => otherwise,
                    | None if then == otherwise
                        && !self.computes_more(conditional.condition_expression, true) =>
                        then,
                    | None => None,
                }
            },
            // GCC folds the hint away.
            | E::Call {
                function_expression,
                arguments,
            } if self.names_builtin(function_expression, "__builtin_expect")
                || self.names_builtin(function_expression, "__builtin_expect_with_probability") =>
                arguments
                    .as_slice()
                    .first()
                    .and_then(|value| self.gcc_condition_truth(value)),
            | _ if info.constant == ConstantClass::Address => Some(true),
            | _ => None,
        }
    }

    /// The condition `e` as the gimplifier reads it: without the operands
    /// of `&&` and `||` that folding drops, as `1 && c` is `c`.
    pub(super) fn gcc_folded_condition(&self, e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
        let mut e = e;
        loop {
            let E::Binary {
                operator: operator @ (B::LogicalAnd | B::LogicalOr),
                left_expression,
                right_expression,
            } = Self::without_parentheses(e).kind
            else {
                return e;
            };
            // The operand that decides nothing: true for `&&`, false for
            // `||`.
            let neutral = Some(operator == B::LogicalAnd);
            if self.gcc_condition_truth(left_expression) == neutral {
                e = right_expression;
            } else if self.gcc_condition_truth(right_expression) == neutral {
                e = left_expression;
            } else {
                return e;
            }
        }
    }

    /// Where GCC places the tree of the operator expression `e`: its
    /// operator, with the expression around it.
    pub(super) fn gcc_operator_place(&self, e: &'tu Expression<'tu>) -> GccLocation {
        self.gcc_location(e)
            .unwrap_or_else(|| GccLocation::point(Self::operator_site(e)))
    }

    /// Whether GCC knows a call through `callee` not to return: a function
    /// that does not, one of its builtins, or a conditional between two
    /// such, whose type GCC makes of both.
    fn gcc_callee_does_not_return(&mut self, callee: &'tu Expression<'tu>) -> bool {
        if let E::Conditional(conditional) = Self::without_parentheses(callee).kind {
            return match self.gcc_condition_truth(conditional.condition_expression) {
                | Some(true) => self.gcc_callee_does_not_return(conditional.then_expression),
                | Some(false) => self.gcc_callee_does_not_return(conditional.else_expression),
                | None =>
                    self.gcc_callee_does_not_return(conditional.then_expression)
                        && self.gcc_callee_does_not_return(conditional.else_expression),
            };
        }
        self.call_does_not_return(callee)
            || GCC_NORETURN_BUILTINS
                .iter()
                .any(|name| self.names_builtin(callee, name))
    }

    fn names_builtin(&self, callee: &'tu Expression<'tu>, name: &str) -> bool {
        matches!(
            Self::without_parentheses(callee).kind,
            E::Identifier(identifier) if self.context.string_cache.at(identifier.name) == name
        )
    }
}

/// The builtins GCC declares `noreturn` beside those every compiler does.
const GCC_NORETURN_BUILTINS: [&str; 4] = [
    "__builtin_trap",
    "__builtin_exit",
    "__builtin__exit",
    "__builtin__Exit",
];
