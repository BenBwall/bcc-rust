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
            ConditionalExpression,
            Expression,
            Statement,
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
        let approximations = l.approximations();
        self.gcc_lower_expression_at(l, e, None);
        l.settle_since(approximations);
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
        // the conversion, at its place (`fold_unary_loc`).
        let (inner, place) = match inner.kind {
            | E::Cast {
                operand_expression, ..
            } if self.is_void_or_unknown(inner) => {
                let operand = self.gcc_relocated_operand(operand_expression);
                match operand.kind {
                    | E::Conditional(_) => {
                        let cast = self
                            .gcc_location(inner)
                            .unwrap_or_else(|| GccLocation::point(first_token(inner)));
                        (operand, place.or(Some(cast)))
                    },
                    | _ => (operand, place),
                }
            },
            | _ => (inner, place),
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
                let certain = self.gcc_condition_certain(l, inner);
                if !certain {
                    l.approximate_start();
                }
                let decided = operator == B::LogicalOr;
                match self.gcc_condition_truth(l, left_expression) {
                    | Some(left) if left == decided => {},
                    | Some(_) => self.gcc_lower_expression(l, right_expression),
                    | None => self.gcc_lower_expression(l, left_expression),
                }
                if !certain {
                    l.approximate();
                }
            },
            // Any other `&&` or `||` computes its truth value by branches
            // that store it, at the operator, and end in a label GCC made.
            | E::Binary {
                operator: B::LogicalAnd | B::LogicalOr,
                ..
            } => {
                let certain = self.gcc_condition_certain(l, inner);
                self.gcc_lower_operands(l, inner);
                let at = place.unwrap_or_else(|| self.gcc_operator_place(e));
                l.sequence.push(Gimple::Statement { at, falls: true });
                let end = l.label();
                l.push_label(end, false);
                if !certain {
                    l.approximate();
                }
            },
            | E::StatementExpression(body) => {
                let approximated = Self::gcc_approximate_statement_expression(l, body);
                let bind = l.open(GccLocation::point(first_token(body)), false);
                self.gcc_lower(l, body);
                l.close(bind);
                if approximated {
                    l.approximate();
                }
            },
            // What GCC's folding leaves of a conditional expression is
            // approximated unless its condition is certain and no constant,
            // and each operand surely has a side effect or is a constant:
            // folding takes operands it finds equal for one
            // (`fold_ternary_loc`), and the gimplifier drops one with no
            // side effect (`TREE_SIDE_EFFECTS`). An approximated one is one
            // statement, which keeps nested ones linear.
            | E::Conditional(conditional) => {
                let at = place.unwrap_or_else(|| self.gcc_operator_place(inner));
                // A certain constant condition selects its operand, at the
                // conditional's place.
                if let Some(taken) = self.gcc_condition_truth(l, conditional.condition_expression)
                    && self.gcc_condition_certain(l, conditional.condition_expression)
                {
                    let operand = if taken {
                        conditional.then_expression
                    } else {
                        conditional.else_expression
                    };
                    self.gcc_lower_expression_at(l, operand, Some(at));
                    return;
                }
                let Some(effects) = self.gcc_conditional_effects(l, conditional) else {
                    l.approximate_start();
                    self.gcc_lower_operands(l, inner);
                    l.sequence.push(Gimple::Statement { at, falls: true });
                    l.approximate();
                    return;
                };
                // One whose value is not used is an `if`, without the
                // operand that has no side effect.
                let condition = conditional.condition_expression;
                let then = Branch::Expression(conditional.then_expression);
                let otherwise = Branch::Expression(conditional.else_expression);
                match effects {
                    | (true, true) =>
                        self.gcc_lower_if(l, at, Some(condition), then, Some(otherwise)),
                    | (true, false) => self.gcc_lower_if(l, at, Some(condition), then, None),
                    | (false, _) => self.gcc_lower_unless(l, at, condition, otherwise),
                }
            },
            // GCC folds a builtin to the constant it gives, as
            // `__builtin_inf ()`.
            | _ if self.gcc_constant_call(inner) => {},
            | E::Call {
                function_expression,
                ..
            } => {
                // GCC folds some calls of its `const` and `pure` builtins
                // to what is no call (`abs (x)`, `strlen ("ab")`), which
                // this lowering does not model.
                let pure = self.gcc_pure_callee(function_expression);
                if pure {
                    l.approximate_start();
                }
                // The statement expressions among the operands note their
                // own steps.
                self.gcc_lower_operands(l, inner);
                let approximations = l.approximations();
                let noreturn = matches!(
                    inner.kind,
                    E::Call { arguments, .. }
                        if arguments.iter().any(|&argument| self.gcc_calls_noreturn(l, argument))
                );
                let falls = !self.gcc_callee_does_not_return(l, function_expression);
                l.sequence.push(Gimple::Statement {
                    at: place.unwrap_or(GccLocation {
                        caret:  first_token(inner),
                        extent: inner.source_vectors,
                    }),
                    falls,
                });
                if pure || noreturn || l.approximations() != approximations {
                    l.approximate();
                }
            },
            // Without a side effect, only reading memory into a temporary
            // is a statement.
            // Whether GCC reads memory for one is approximated.
            | _ if !self.computes_more(inner, true) => match self.gcc_discarded_statement(inner) {
                | Discarded::Nothing => {},
                | Discarded::At(at) => {
                    l.approximate_start();
                    l.sequence.push(Gimple::Statement { at, falls: true });
                    l.approximate();
                },
                | Discarded::Around => {
                    l.approximate_start();
                    let at = place.unwrap_or_else(|| {
                        self.gcc_location(e)
                            .unwrap_or_else(|| GccLocation::point(first_token(inner)))
                    });
                    l.sequence.push(Gimple::Statement { at, falls: true });
                    l.approximate();
                },
            },
            | _ => {
                // What GCC makes of a GNU builtin form or a generic
                // selection (`__builtin_types_compatible_p`, which folds to
                // a constant) is approximated, as is a call that does not
                // return inside the expression.
                let builtin = matches!(inner.kind, E::Builtin(_) | E::Generic(_));
                if builtin {
                    l.approximate_start();
                }
                self.gcc_lower_operands(l, inner);
                let approximations = l.approximations();
                let noreturn = !builtin && self.gcc_calls_noreturn(l, inner);
                let at = place.unwrap_or_else(|| {
                    self.gcc_location(e)
                        .unwrap_or_else(|| GccLocation::point(first_token(inner)))
                });
                let falls = self.gcc_last_effect(l, inner, true) != Some(false);
                l.sequence.push(Gimple::Statement { at, falls });
                if builtin || noreturn || l.approximations() != approximations {
                    l.approximate();
                }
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
            let approximated = Self::gcc_approximate_statement_expression(l, body);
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
            if approximated {
                l.approximate();
            }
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

    /// Whether GCC's front end surely leaves the condition `e` as
    /// [`Self::gcc_condition_truth`] and [`Self::gcc_folded_condition`]
    /// say: each operand of its `&&`, `||` and `!` operators is an integer
    /// constant expression, which folding always reduces, or one that
    /// folding leaves alone because it has no constant in it to fold. An
    /// operand that folds by other rules (an address, a floating constant,
    /// `x | 1`, `x * 0`, a conditional or comma expression) or beside an
    /// operand it keeps for a side effect (`f() || 1`) is approximated.
    /// GCC's folding of what is no constant in C at all, as `x == x`, is
    /// not modelled.
    /// C99: §6.6p6, p. 95; PDF p. 107.
    pub(super) fn gcc_condition_certain(
        &self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            let inner = Self::without_parentheses(e);
            match inner.kind {
                | E::Binary {
                    operator: B::LogicalAnd | B::LogicalOr,
                    left_expression,
                    right_expression,
                } => {
                    if self.gcc_kept_truth(l, inner).is_some() {
                        return false;
                    }
                    work.push(right_expression);
                    work.push(left_expression);
                },
                | E::Unary {
                    operator: UnaryOperator::LogicalNot,
                    operand_expression,
                } => work.push(operand_expression),
                // The left operands of a comma are statements before the
                // condition, lowered as such.
                | E::Binary {
                    operator: B::Comma,
                    right_expression,
                    ..
                } => {
                    if self.gcc_kept_truth(l, inner).is_some() {
                        return false;
                    }
                    work.push(right_expression);
                },
                | E::Conditional(_) | E::OmittedConditional(_) | E::StatementExpression(_) =>
                    return false,
                | _ => {
                    let info = self.expression_info(inner);
                    if info.integer.is_some() && !info.runtime_query {
                        continue;
                    }
                    if self.gcc_leaf_truth(l, inner).is_some()
                        || self.gcc_kept_truth(l, inner).is_some()
                        || self.gcc_same_operands(inner)
                    {
                        return false;
                    }
                },
            }
        }
        true
    }

    /// Which operands of the conditional expression statement `conditional`
    /// have a side effect, where GCC surely lowers it as
    /// [`Self::gcc_lower_expression`] does: its condition is certain
    /// ([`Self::gcc_condition_certain`]) and folds to no constant, and of
    /// its operands one surely has a side effect and the other surely has
    /// one too or is a constant. `None` where that is approximated.
    fn gcc_conditional_effects(
        &self,
        l: &mut Lowering<'s>,
        conditional: &'tu ConditionalExpression<'tu>,
    ) -> Option<(bool, bool)> {
        let condition = conditional.condition_expression;
        if self.gcc_condition_truth(l, condition).is_some()
            || self.gcc_kept_truth(l, condition).is_some()
            || !self.gcc_condition_certain(l, condition)
        {
            return None;
        }
        let (then, otherwise) = (conditional.then_expression, conditional.else_expression);
        let effects = (
            self.gcc_surely_effects(then),
            self.gcc_surely_effects(otherwise),
        );
        let certain = match effects {
            | (true, true) => true,
            | (true, false) => Self::gcc_constant_arm(otherwise),
            | (false, true) => Self::gcc_constant_arm(then),
            | (false, false) => false,
        };
        certain.then_some(effects)
    }

    /// Whether GCC surely gives the operand `e` a side effect
    /// (`TREE_SIDE_EFFECTS`): it has one, and no call or form in it is one
    /// GCC may find has none (a `const` or `pure` builtin, a call through
    /// what is no name, a GNU builtin form) or folds (a nested conditional
    /// expression, a statement expression). The walk stops at the first such
    /// operand, so nested conditional expressions cost linear time.
    pub(super) fn gcc_surely_effects(&self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression }
                | E::Unary {
                    operand_expression: expression,
                    ..
                }
                | E::Cast {
                    operand_expression: expression,
                    ..
                }
                | E::DirectMember {
                    base_expression: expression,
                    ..
                }
                | E::IndirectMember {
                    base_expression: expression,
                    ..
                } => work.push(expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(right_expression);
                    work.push(left_expression);
                },
                | E::Call {
                    function_expression,
                    arguments,
                } => {
                    if !matches!(
                        Self::without_parentheses(function_expression).kind,
                        E::Identifier(_)
                    ) || self.gcc_pure_callee(function_expression)
                    {
                        return false;
                    }
                    work.extend(arguments.iter().copied());
                },
                | E::Conditional(_)
                | E::OmittedConditional(_)
                | E::StatementExpression(_)
                | E::Builtin(_)
                | E::Generic(_) => return false,
                | _ => {},
            }
        }
        self.computes_more(e, true)
    }

    /// Whether the operand `e` is an arithmetic constant, or one converted
    /// to `void`, which has no side effect for any compiler.
    fn gcc_constant_arm(e: &'tu Expression<'tu>) -> bool {
        let mut e = Self::without_parentheses(e);
        while let E::Cast {
            operand_expression, ..
        } = e.kind
        {
            e = Self::without_parentheses(operand_expression);
        }
        matches!(e.kind, E::Constant(_))
    }

    /// Whether what GCC makes of the statement expression `body` is
    /// approximated: GCC leaves one without declarations without its scope
    /// (`c_finish_stmt_expr`), so that one whose first statement is a jump
    /// begins with that jump, which is noted ([`Lowering::approximate_start`]),
    /// and one whose statements are more than declarations and expression
    /// statements is approximated.
    /// GNU extension: GCC manual, "Statements and Declarations in
    /// Expressions".
    fn gcc_approximate_statement_expression(
        l: &mut Lowering<'s>,
        body: &'tu Statement<'tu>,
    ) -> bool {
        let S::Compound { items } = body.kind else {
            l.approximate_start();
            return true;
        };
        let mut items = items.iter().filter(|item| {
            !matches!(**item, BlockItem::Statement(statement) if matches!(statement.kind, S::Null))
        });
        if let Some(BlockItem::Statement(first)) = items.clone().next()
            && matches!(
                first.kind,
                S::Return(_)
                    | S::Goto(_)
                    | S::ComputedGoto(_)
                    | S::Break
                    | S::Continue
                    | S::NamedBreak(_)
                    | S::NamedContinue(_)
            )
        {
            l.approximate_start();
            return true;
        }
        !items.all(|item| match *item {
            | BlockItem::Declaration(_) => true,
            | BlockItem::Statement(statement) => matches!(statement.kind, S::Expression(_)),
            | BlockItem::FunctionDefinition(_) => false,
        })
    }

    /// Whether `e` operates on one object twice, as `x == x` or `x - x`,
    /// which GCC's folding may reduce to a constant.
    fn gcc_same_operands(&self, e: &'tu Expression<'tu>) -> bool {
        let E::Binary {
            left_expression,
            right_expression,
            ..
        } = e.kind
        else {
            return false;
        };
        let (left, right) = (
            Self::without_parentheses(left_expression),
            Self::without_parentheses(right_expression),
        );
        matches!(
            (left.kind, right.kind),
            (E::Identifier(_), E::Identifier(_))
        ) && self.expression_info(left).binding.is_some()
            && self.expression_info(left).binding == self.expression_info(right).binding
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
                // A call that does not return inside an expression ends
                // GCC's statements only as far as the lowering
                // approximates the conversions and stores after it.
                | E::Call {
                    function_expression,
                    ..
                } => {
                    let falls = !self.gcc_callee_does_not_return(l, function_expression);
                    if !falls {
                        l.approximate();
                    }
                    return Some(falls);
                },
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

    /// Whether evaluating `e` calls a function that does not return, whose
    /// value GCC may convert or store in statements after the call.
    fn gcc_calls_noreturn(&mut self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression }
                | E::Unary {
                    operand_expression: expression,
                    ..
                }
                | E::Cast {
                    operand_expression: expression,
                    ..
                }
                | E::DirectMember {
                    base_expression: expression,
                    ..
                }
                | E::IndirectMember {
                    base_expression: expression,
                    ..
                } => work.push(expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(right_expression);
                    work.push(left_expression);
                },
                | E::Conditional(conditional) | E::OmittedConditional(conditional) => {
                    work.push(conditional.condition_expression);
                    work.push(conditional.else_expression);
                    // The omitted operand is the condition's value.
                    if matches!(e.kind, E::Conditional(_)) {
                        work.push(conditional.then_expression);
                    }
                },
                | E::Call {
                    function_expression,
                    arguments,
                } => {
                    if self.gcc_callee_does_not_return(l, function_expression) {
                        return true;
                    }
                    work.extend(arguments.iter().copied());
                    work.push(function_expression);
                },
                | _ => {},
            }
        }
        false
    }

    /// Whether `callee` names a function GCC declares `const` or `pure`,
    /// whose calls have no side effect of their own for it and which its
    /// folding may turn into what is no call: one the program declares so,
    /// a builtin Clang declares so too, one of the builtins that only read
    /// strings and memory, or a query GCC answers with a constant.
    /// GCC: `builtins.def`; `fold_builtin_n` in `builtins.cc`;
    /// `build_call_expr_loc_array` in `tree.cc`.
    fn gcc_pure_callee(&self, callee: &'tu Expression<'tu>) -> bool {
        let callee = Self::without_parentheses(callee);
        let E::Identifier(identifier) = callee.kind else {
            return false;
        };
        let name = self.context.string_cache.at(identifier.name);
        crate::builtins::clang_purity(name).is_some()
            || GCC_PURE_BUILTINS.contains(&name.strip_prefix("__builtin_").unwrap_or(name))
            || self
                .expression_info(callee)
                .binding
                .is_some_and(|binding| self.declared_pure(binding))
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
            l.approximate();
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

/// Builtins GCC declares `pure` or folds to a constant that Clang declares
/// neither `const` nor `pure`, without their `__builtin_` prefix.
const GCC_PURE_BUILTINS: [&str; 21] = [
    "bcmp",
    "classify_type",
    "constant_p",
    "dynamic_object_size",
    "index",
    "memchr",
    "memcmp",
    "object_size",
    "rindex",
    "strcasecmp",
    "strchr",
    "strcmp",
    "strcspn",
    "strlen",
    "strncasecmp",
    "strncmp",
    "strnlen",
    "strpbrk",
    "strrchr",
    "strspn",
    "strstr",
];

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
