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
    operands::Discarded,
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
        // Folding moves a conditional expression converted to `void` into
        // the conversion, at its place, and its operands lose their values
        // (`fold_unary_loc`).
        let (inner, place, voided) = match inner.kind {
            | E::Cast {
                operand_expression, ..
            } if self.is_void_or_unknown(inner) => {
                let operand = self.gcc_relocated_operand(operand_expression);
                match operand.kind {
                    | E::Conditional(_) => {
                        let cast = self
                            .gcc_location(inner)
                            .unwrap_or_else(|| GccLocation::point(first_token(inner)));
                        (operand, place.or(Some(cast)), true)
                    },
                    | _ => (operand, place, false),
                }
            },
            | _ => (inner, place, false),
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
            } if self.gcc_condition_truth(l, left_expression).is_some()
                || self.gcc_condition_truth(l, right_expression).is_some() =>
            {
                let decided = operator == B::LogicalOr;
                match self.gcc_condition_truth(l, left_expression) {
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
                if let Some(taken) = self.gcc_condition_truth(l, conditional.condition_expression) {
                    let operand = if taken {
                        conditional.then_expression
                    } else {
                        conditional.else_expression
                    };
                    self.gcc_lower_expression_at(l, operand, place.or(Some(own)));
                    return;
                }
                let condition = conditional.condition_expression;
                // Equal operands fold to the condition, if it has a side
                // effect, and then the operand (`fold_ternary_loc`,
                // `omit_one_operand_loc`).
                if self.gcc_operands_equal(
                    conditional.then_expression,
                    conditional.else_expression,
                    self.expression_info(inner).ty,
                ) {
                    if self.computes_more(condition, true) {
                        self.gcc_lower_expression(l, condition);
                    }
                    self.gcc_lower_expression_at(l, conditional.then_expression, place);
                    return;
                }
                // One whose value is not used is an `if`, without the
                // operand that has no side effect.
                let at = place.unwrap_or(own);
                let then = Branch::Expression(conditional.then_expression);
                let otherwise = Branch::Expression(conditional.else_expression);
                // A builtin folded to a constant is one.
                let effects = |e| self.computes_more(e, true) && !self.gcc_constant_call(e);
                match (
                    effects(conditional.then_expression),
                    effects(conditional.else_expression),
                ) {
                    | (true, true) =>
                        self.gcc_lower_if(l, at, Some(condition), then, Some(otherwise)),
                    | (true, false) => self.gcc_lower_if(l, at, Some(condition), then, None),
                    | (false, true) => self.gcc_lower_unless(l, at, condition, otherwise),
                    // Others are stored in a temporary, the second one at
                    // the conditional's place, unless they have no value.
                    | (false, false) =>
                        if voided || self.is_void_or_unknown(inner) {
                            self.gcc_lower_if(
                                l,
                                at,
                                Some(condition),
                                Branch::Empty,
                                Some(Branch::Empty),
                            );
                        } else {
                            self.gcc_lower_if(
                                l,
                                at,
                                Some(condition),
                                Branch::Store(conditional.then_expression),
                                Some(Branch::Store(inner)),
                            );
                        },
                }
            },
            // GCC folds a builtin to the constant it gives, as
            // `__builtin_inf ()`.
            | _ if self.gcc_constant_call(inner) => {},
            | E::Call {
                function_expression,
                ..
            } => {
                self.gcc_lower_operands(l, inner);
                let falls = !self.gcc_callee_does_not_return(l, function_expression);
                l.sequence.push(Gimple::Statement {
                    at: place.unwrap_or(GccLocation {
                        caret:  first_token(inner),
                        extent: inner.source_vectors,
                    }),
                    falls,
                });
            },
            // Without a side effect, only reading memory into a temporary
            // is a statement.
            | _ if !self.computes_more(inner, true) => match self.gcc_discarded_statement(inner) {
                | Discarded::Nothing => {},
                | Discarded::At(at) => l.sequence.push(Gimple::Statement { at, falls: true }),
                | Discarded::Around => {
                    let at = place.unwrap_or_else(|| {
                        self.gcc_location(e)
                            .unwrap_or_else(|| GccLocation::point(first_token(inner)))
                    });
                    l.sequence.push(Gimple::Statement { at, falls: true });
                },
            },
            | _ => {
                self.gcc_lower_operands(l, inner);
                let at = place.unwrap_or_else(|| {
                    self.gcc_location(e)
                        .unwrap_or_else(|| GccLocation::point(first_token(inner)))
                });
                let falls = self.gcc_last_effect(l, inner, true) != Some(false);
                l.sequence.push(Gimple::Statement { at, falls });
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
    /// and what `!`, `&&`, `||`, `?:`, `|`, `&` and `*` make of those; an
    /// operand with no side effect is dropped beside one that decides. A
    /// name of a `const` object is no constant in C, and
    /// `__builtin_constant_p` of an operand that is none is left for later.
    /// An `&&` or `||` is folded once per function, and a chain of them
    /// without recursing on its left operands.
    /// C99: §6.6, pp. 95-97; PDF pp. 107-109.
    pub(super) fn gcc_condition_truth(
        &self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> Option<bool> {
        let inner = Self::without_parentheses(e);
        if logical(inner).is_some() {
            self.gcc_fold_logical(l, inner).truth
        } else {
            self.gcc_leaf_truth(l, inner)
        }
    }

    /// [`Self::gcc_condition_truth`] of the `&&` or `||` expression `e`,
    /// with whether it has a side effect, from the operands of the chain
    /// of them on its left upward.
    fn gcc_fold_logical(&self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) -> Folded {
        if let Some(&folded) = l.folded.get(&std::ptr::from_ref(e).addr()) {
            return folded;
        }
        let mut chain = ArenaVec::new_in(self.scratch);
        let mut node = e;
        let mut folded = loop {
            chain.push(node);
            let Some((_, left, _)) = logical(node) else {
                unreachable!("the chain holds `&&` and `||` expressions")
            };
            let left = Self::without_parentheses(left);
            if logical(left).is_none() {
                break Folded {
                    truth:   self.gcc_leaf_truth(l, left),
                    effects: self.computes_more(left, true),
                };
            }
            if let Some(&folded) = l.folded.get(&std::ptr::from_ref(left).addr()) {
                break folded;
            }
            node = left;
        };
        while let Some(node) = chain.pop() {
            let Some((operator, _, right)) = logical(node) else {
                unreachable!("the chain holds `&&` and `||` expressions")
            };
            let right = Self::without_parentheses(right);
            let right = if logical(right).is_some() {
                self.gcc_fold_logical(l, right)
            } else {
                Folded {
                    truth:   self.gcc_leaf_truth(l, right),
                    effects: self.computes_more(right, true),
                }
            };
            let info = self.expression_info(node);
            let decided = operator == B::LogicalOr;
            let truth = if info.runtime_query {
                None
            } else if let Some(value) = info.integer {
                Some(!value.is_zero())
            } else {
                match (folded.truth, right.truth) {
                    | (Some(left), _) if left == decided => Some(decided),
                    | (Some(_), right) => right,
                    | (None, Some(right)) if right == decided && !folded.effects => Some(decided),
                    | _ => None,
                }
            };
            folded = Folded {
                truth,
                effects: folded.effects || right.effects,
            };
            _ = l.folded.insert(std::ptr::from_ref(node).addr(), folded);
        }
        folded
    }

    /// [`Self::gcc_condition_truth`] of `e`, which is neither `&&` nor `||`
    /// nor in parentheses.
    fn gcc_leaf_truth(&self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) -> Option<bool> {
        let info = self.expression_info(e);
        if info.runtime_query {
            return None;
        }
        if let Some(value) = info.integer {
            return Some(!value.is_zero());
        }
        if let Some(value) = info.floating() {
            return Some(value.truth());
        }
        match e.kind {
            | E::StringLiteral(_) => Some(true),
            | E::Unary {
                operator: UnaryOperator::LogicalNot,
                operand_expression,
            } => self
                .gcc_condition_truth(l, operand_expression)
                .map(|truth| !truth),
            | E::Conditional(conditional) => {
                let then = self.gcc_condition_truth(l, conditional.then_expression);
                let otherwise = self.gcc_condition_truth(l, conditional.else_expression);
                match self.gcc_condition_truth(l, conditional.condition_expression) {
                    | Some(true) => then,
                    | Some(false) => otherwise,
                    | None if then == otherwise
                        && !self.computes_more(conditional.condition_expression, true) =>
                        then,
                    | None => None,
                }
            },
            // `x | 1` is true and `x & 0` false, in integers.
            | E::Binary {
                operator: B::BitwiseOr | B::BitwiseAnd | B::Multiplication,
                ..
            } => match self.gcc_absorbing_operand(e) {
                | Some((truth, other)) if !self.computes_more(other, true) => Some(truth),
                | _ => None,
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
                    .and_then(|value| self.gcc_condition_truth(l, value)),
            | _ if info.constant == ConstantClass::Address => Some(true),
            | _ => None,
        }
    }

    /// The integer operation `e`'s operand that decides it whatever the
    /// other one is, `1` of `x | 1` or `0` of `x & 0` and `x * 0`: the
    /// truth it gives the operation, and the other operand.
    fn gcc_absorbing_operand(
        &self,
        e: &'tu Expression<'tu>,
    ) -> Option<(bool, &'tu Expression<'tu>)> {
        let E::Binary {
            operator,
            left_expression,
            right_expression,
        } = e.kind
        else {
            return None;
        };
        _ = self.integer_type(self.expression_info(e).ty)?;
        let absorbs = |operand: &'tu Expression<'tu>| {
            let value = self.expression_info(operand).integer?;
            match operator {
                | B::BitwiseOr => (!value.is_zero()).then_some(true),
                | B::BitwiseAnd | B::Multiplication => value.is_zero().then_some(false),
                | _ => None,
            }
        };
        absorbs(right_expression)
            .map(|truth| (truth, left_expression))
            .or_else(|| absorbs(left_expression).map(|truth| (truth, right_expression)))
    }

    /// The truth GCC's folding gives the condition `e` while it keeps an
    /// operand for its side effects (`omit_one_operand`): `f() || 1` is
    /// `(f(), 1)`, and so are `f() | 1`, `f() ? 1 : 2` and `!(f() && 0)`.
    /// The gimplifier evaluates the kept operand before the condition and
    /// reads a constant ([`Self::gcc_lower_kept`]). `None` where folding
    /// leaves no constant, or one with nothing kept
    /// ([`Self::gcc_condition_truth`]).
    /// GCC: `fold_truth_andor` and `fold_ternary_loc` in `fold-const.cc`;
    /// `gimplify_cond_expr` in `gimplify.cc`.
    pub(super) fn gcc_kept_truth(
        &self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> Option<bool> {
        let inner = Self::without_parentheses(e);
        if self.gcc_condition_truth(l, inner).is_some() {
            return None;
        }
        match inner.kind {
            | E::Binary {
                operator: B::Comma,
                right_expression,
                ..
            } => self
                .gcc_condition_truth(l, right_expression)
                .or_else(|| self.gcc_kept_truth(l, right_expression)),
            | E::Binary {
                operator: operator @ (B::LogicalAnd | B::LogicalOr),
                right_expression,
                ..
            } => {
                let decided = operator == B::LogicalOr;
                (self.gcc_condition_truth(l, right_expression) == Some(decided)).then_some(decided)
            },
            | E::Unary {
                operator: UnaryOperator::LogicalNot,
                operand_expression,
            } => self
                .gcc_kept_truth(l, operand_expression)
                .map(|truth| !truth),
            | E::Conditional(conditional) => {
                let then = self.gcc_condition_truth(l, conditional.then_expression);
                (then.is_some() && then == self.gcc_condition_truth(l, conditional.else_expression))
                    .then_some(then)
                    .flatten()
            },
            | E::Binary { .. } => self.gcc_absorbing_operand(inner).map(|(truth, _)| truth),
            | _ => None,
        }
    }

    /// GCC's statements for the operands a condition
    /// [`Self::gcc_kept_truth`] found constant keeps, in order.
    pub(super) fn gcc_lower_kept(&mut self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) {
        let inner = Self::without_parentheses(e);
        match inner.kind {
            | E::Binary {
                operator: B::Comma,
                left_expression,
                right_expression,
            } => {
                self.gcc_lower_expression(l, left_expression);
                if self.gcc_condition_truth(l, right_expression).is_none() {
                    self.gcc_lower_kept(l, right_expression);
                }
            },
            | E::Binary {
                operator: B::LogicalAnd | B::LogicalOr,
                left_expression,
                ..
            } => self.gcc_lower_expression(l, left_expression),
            | E::Unary {
                operator: UnaryOperator::LogicalNot,
                operand_expression,
            } => self.gcc_lower_kept(l, operand_expression),
            | E::Conditional(conditional) =>
                self.gcc_lower_expression(l, conditional.condition_expression),
            | E::Binary { .. } =>
                if let Some((_, other)) = self.gcc_absorbing_operand(inner) {
                    self.gcc_lower_expression(l, other);
                },
            | _ => {},
        }
    }

    /// The condition `e` as the gimplifier reads it: without the operands
    /// of `&&` and `||` that folding drops, as `1 && c` is `c`.
    pub(super) fn gcc_folded_condition(
        &self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> &'tu Expression<'tu> {
        let mut e = e;
        loop {
            let Some((operator, left_expression, right_expression)) =
                logical(Self::without_parentheses(e))
            else {
                return e;
            };
            // The operand that decides nothing: true for `&&`, false for
            // `||`.
            let neutral = Some(operator == B::LogicalAnd);
            if self.gcc_condition_truth(l, left_expression) == neutral {
                e = right_expression;
            } else if self.gcc_condition_truth(l, right_expression) == neutral {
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

    /// Whether the last of GCC's statements for evaluating `e` may fall
    /// through (`Some(true)`) or is a call that does not return
    /// (`Some(false)`); `None` if it leaves none. The operands of an
    /// operator whose value is not used are evaluated for their effects
    /// alone, in order, after folding has put a variable operand of a
    /// commutative operator or a comparison second
    /// (`tree_swap_operands_p`): each call is a statement, and so is each
    /// read of memory ([`Self::gcc_in_memory`]). A call whose value
    /// [`Self::gcc_call_stores`] is the call itself, with `discarded` where
    /// nothing reads the assignment, and the store of an empty structure
    /// is none.
    /// GCC: `gimplify_expr` in `gimplify.cc`; `fold_binary_loc` in
    /// `fold-const.cc`.
    /// C99: §6.5 paragraph 3, p. 67; PDF p. 79; §6.8.3p2, p. 132; PDF
    /// p. 144.
    fn gcc_last_effect(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
        discarded: bool,
    ) -> Option<bool> {
        // The operand evaluated first is followed down without recursing,
        // as a long chain of operators leans that way.
        let (mut e, mut discarded) = (e, discarded);
        loop {
            e = Self::without_parentheses(e);
            let first = match e.kind {
                | E::Call {
                    function_expression,
                    ..
                } => return Some(!self.gcc_callee_does_not_return(l, function_expression)),
                | E::Cast {
                    operand_expression, ..
                }
                | E::Unary {
                    operator:
                        UnaryOperator::Plus
                        | UnaryOperator::Minus
                        | UnaryOperator::BitwiseNot
                        | UnaryOperator::LogicalNot,
                    operand_expression,
                } => operand_expression,
                | E::Binary {
                    operator: B::Comma,
                    left_expression,
                    right_expression,
                } => {
                    if let Some(last) = self.gcc_last_effect(l, right_expression, discarded) {
                        return Some(last);
                    }
                    left_expression
                },
                // GCC drops the store of an empty structure, and is left
                // with the stored value's statements.
                | E::Binary {
                    operator: B::Assignment,
                    left_expression,
                    right_expression,
                } if discarded
                    && self.gcc_empty_type(self.expression_info(left_expression).ty)
                    && !self.computes_more(left_expression, true) =>
                {
                    e = right_expression;
                    continue;
                },
                | E::Binary {
                    operator: B::Assignment,
                    left_expression,
                    right_expression,
                } if discarded
                    && matches!(
                        Self::without_parentheses(right_expression).kind,
                        E::Call { .. }
                    )
                    && self.gcc_call_stores(left_expression, right_expression) =>
                    right_expression,
                | E::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } if !Self::is_assignment(operator)
                    && !matches!(operator, B::LogicalAnd | B::LogicalOr | B::Subscript) =>
                {
                    let (first, second) = if gcc_swaps(operator, left_expression, right_expression)
                    {
                        (right_expression, left_expression)
                    } else {
                        (left_expression, right_expression)
                    };
                    if let Some(last) = self.gcc_last_effect(l, second, false) {
                        return Some(last);
                    }
                    first
                },
                | E::Identifier(_) => return self.gcc_in_memory(e).then_some(true),
                | E::Constant(_)
                | E::StringLiteral(_)
                | E::SizeofExpr(_)
                | E::SizeofType(_)
                | E::AlignofExpr(_)
                | E::AlignofType(_)
                | E::Boolean(_)
                | E::Nullptr
                    if !self.computes_more(e, true) =>
                    return None,
                | _ => return Some(true),
            };
            e = first;
            discarded = false;
        }
    }

    /// Whether GCC knows a call through `callee` not to return: a function
    /// that does not, one of its builtins, or a conditional between two
    /// such, whose type GCC makes of both.
    pub(super) fn gcc_callee_does_not_return(
        &mut self,
        l: &mut Lowering<'s>,
        callee: &'tu Expression<'tu>,
    ) -> bool {
        if let E::Conditional(conditional) = Self::without_parentheses(callee).kind {
            return match self.gcc_condition_truth(l, conditional.condition_expression) {
                | Some(true) => self.gcc_callee_does_not_return(l, conditional.then_expression),
                | Some(false) => self.gcc_callee_does_not_return(l, conditional.else_expression),
                | None =>
                    self.gcc_callee_does_not_return(l, conditional.then_expression)
                        && self.gcc_callee_does_not_return(l, conditional.else_expression),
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

/// Whether GCC's folding puts the right operand of `left operator right`
/// first: a commutative operator or a comparison whose left operand is a
/// variable and whose right one is neither a variable nor a constant
/// (`tree_swap_operands_p`).
fn gcc_swaps(operator: B, left: &Expression<'_>, right: &Expression<'_>) -> bool {
    let variable = |e: &Expression<'_>| matches!(e.kind, E::Identifier(_));
    let constant = |e: &Expression<'_>| {
        matches!(
            e.kind,
            E::Constant(_) | E::StringLiteral(_) | E::Boolean(_) | E::Nullptr
        )
    };
    matches!(
        operator,
        B::Addition
            | B::Multiplication
            | B::BitwiseAnd
            | B::BitwiseOr
            | B::BitwiseXor
            | B::Equal
            | B::NotEqual
            | B::LessThan
            | B::GreaterThan
            | B::LessThanOrEqual
            | B::GreaterThanOrEqual
    ) && variable(left)
        && !variable(right)
        && !constant(right)
}

/// What folding knows of an `&&` or `||` expression.
#[derive(Clone, Copy)]
pub(super) struct Folded {
    truth:   Option<bool>,
    /// Whether it has a side effect, which keeps it beside an operand that
    /// decides.
    effects: bool,
}

/// The operator and operands of `e` if it is an `&&` or an `||`.
pub(super) fn logical<'tu>(
    e: &'tu Expression<'tu>,
) -> Option<(B, &'tu Expression<'tu>, &'tu Expression<'tu>)> {
    match e.kind {
        | E::Binary {
            operator: operator @ (B::LogicalAnd | B::LogicalOr),
            left_expression,
            right_expression,
        } => Some((operator, left_expression, right_expression)),
        | _ => None,
    }
}
