//! GCC's and Clang's warnings about what a `switch` handles: `-Wswitch` (an
//! enumerator no `case` names, or a `case` its enumeration lacks),
//! `-Wswitch-enum` (the same with a `default`), `-Wswitch-default`, and a
//! `case` its controlling type cannot hold (GCC's `-Wswitch-outside-range`,
//! Clang's `-Wswitch`), and Clang's constant condition that no `case`
//! matches. §6.8.4.2p5 converts each `case` to the promoted controlling type,
//! so each is a warning §5.1.1.3p1 permits.
//! GCC: `c_do_switch_warnings` in `c-warn.cc`, `c_add_case_label`.
//! Clang: `Sema::ActOnFinishSwitchStmt`.
//! C99: §6.8.4.2p5, p. 134; PDF p. 146; §6.7.2.2p3, p. 105; PDF p. 117.

use super::{
    super::{
        Analyzer,
        SemanticErrorKind,
        types::{
            Scalar,
            TagKind,
            TypeId,
            TypeKind,
        },
    },
    Case,
};
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticGroup as G,
    },
    diagnostics::format_in,
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            BinaryOperator as B,
            ConstantExpressionSlot,
            Expression,
            ExpressionType as E,
            StatementType as S,
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Checks the finished `switch` at `index`, whose labels are `cases`,
    /// unless a `case` is `erroneous`.
    /// C99: §6.8.4.2p5, p. 134; PDF p. 146.
    pub(super) fn check_switch_warnings(
        &mut self,
        index: usize,
        cases: &[Case<'tu>],
        erroneous: bool,
    ) {
        if !self.unused.switches || self.tainted {
            return;
        }
        let switch = self.statements.switches[index];
        let S::Switch {
            condition_expression,
            ..
        } = switch.statement.kind
        else {
            return;
        };
        let Some(condition) = super::slot_expression(condition_expression) else {
            return;
        };
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let keyword = self.first_vector(switch.statement.source_vectors);
        if switch.default.is_none() {
            let text = if gcc {
                "switch missing default case"
            } else {
                "'switch' missing 'default' label"
            };
            self.switch_warning(G::SwitchDefault, keyword, text);
        }
        if gcc && !erroneous {
            self.gcc_switch_bool(switch.statement, condition, cases, switch.default.is_some());
        }
        let ty = self
            .types
            .non_atomic(self.expression_info(condition).ty)
            .unqualified();
        // GNU: a hardbool condition's value is a `_Bool` (`hardbool.rs`).
        let ty = if self.types.hardbool(ty).is_some() {
            self.types.scalar(Scalar::Bool)
        } else {
            ty
        };
        let Some((bits, signed)) = self
            .integer_type(switch.ty)
            .filter(|&(bits, _)| bits <= 128)
        else {
            return;
        };
        // GCC asks whether the condition is an integer constant expression;
        // Clang folds it, side effects aside, only with no `default`.
        let constant = if gcc {
            let info = self.expression_info(condition);
            info.ice.then_some(info.integer).flatten()
        } else if switch.default.is_none() {
            match self.evaluate_ignoring_side_effects(condition) {
                | Some(super::super::emission::Value::Integer(value)) => Some(value),
                | _ => None,
            }
        } else {
            None
        }
        .and_then(|value| value.cast(bits, signed).to_i128());
        let enumeration = if gcc {
            self.gcc_enumeration(condition)
                .filter(|&tag| self.types.tags[tag].hardbool.get().is_none())
        } else {
            self.enumeration_of(ty)
        };
        // Clang checks each `case` against the condition's type before
        // promotion (`checkCaseValue`). GCC does where a promotion widens
        // that type, and its conversion warning covers the rest.
        if !gcc
            || (enumeration.is_none() && self.integer_type(ty).map(|(bits, _)| bits) < Some(bits))
        {
            self.check_case_range(ty, cases, gcc);
        }
        if !gcc && erroneous {
            return;
        }
        if !gcc && let Some(value) = constant {
            self.check_constant_condition(condition, ty != switch.ty, value, cases);
        }
        let Some(tag) = enumeration else {
            return;
        };
        // Clang checks no enumeration against a constant condition.
        if !gcc && constant.is_some() {
            return;
        }
        let Some(enumerators) = self.reachability.enumerators.get(&tag) else {
            return;
        };
        // Each enumerator's value converted to the promoted type, as each
        // `case` is.
        let mut values = ArenaVec::new_in(self.scratch);
        values.extend(
            enumerators
                .iter()
                .map(|&(value, name, unused)| (converted(value, bits, signed), name, unused)),
        );
        // bcc keeps no typedef names, so an enumeration with no tag cannot be
        // named as both compilers name it, through its typedef.
        let enum_type = self.types.intern(TypeKind::Tag(tag));
        let type_name = self.type_spelling(enum_type, gcc);
        // A `case` its enumeration lacks, compared once converted.
        for case in cases.iter().filter(|case| !case.range) {
            let Some(expression) = Self::case_expression(case) else {
                continue;
            };
            let Some(value) = case.lower.to_i128() else {
                continue;
            };
            if values.iter().any(|&(enumerator, ..)| enumerator == value) {
                continue;
            }
            let Some(type_name) = type_name else {
                continue;
            };
            let (site, text) = if gcc {
                (
                    self.first_vector(case.source),
                    format_in!(
                        self.scratch,
                        "case value '{value}' not in enumerated type '{type_name}'"
                    ),
                )
            } else {
                (
                    expression.source_vectors,
                    format_in!(
                        self.scratch,
                        "case value not in enumerated type '{type_name}'"
                    ),
                )
            };
            // GCC's `match_case_to_enum_1` names `-Wswitch-enum` when
            // `-Wswitch` is off.
            let group = if gcc && self.context.group_severity(G::Switch, keyword).is_none() {
                G::SwitchEnum
            } else {
                G::Switch
            };
            self.switch_warning(group, site, text);
        }
        // The enumerators no `case` names, once for each value.
        let covered = |value: i128| {
            cases.iter().any(|case| {
                case.lower.to_i128().is_some_and(|lower| lower <= value)
                    && case.upper.to_i128().is_some_and(|upper| value <= upper)
            })
        };
        let group = if switch.default.is_some() {
            G::SwitchEnum
        } else if self.context.group_severity(G::Switch, keyword).is_some() {
            G::Switch
        } else {
            G::SwitchEnum
        };
        // Both compilers leave out an enumerator marked unused.
        values.retain(|&(.., unused)| !unused);
        if gcc {
            for &(value, name, _) in &values {
                // GCC asks only about the enumerator a constant names.
                if !covered(value) && constant.is_none_or(|constant| constant == value) {
                    let name = self.context.string_cache.at(name);
                    let text = format_in!(
                        self.scratch,
                        "enumeration value '{name}' not handled in switch"
                    );
                    self.switch_warning(group, keyword, text);
                }
            }
            return;
        }
        values.sort_by_key(|&(value, ..)| value);
        values.dedup_by_key(|&mut (value, ..)| value);
        // Copied out, so that reporting does not hold the string cache.
        let scratch = self.scratch;
        let mut missing: ArenaVec<'_, &str> = ArenaVec::new_in(scratch);
        missing.extend(
            values
                .iter()
                .filter(|&&(value, ..)| !covered(value))
                .map(|&(_, name, _)| &*scratch.alloc_str(self.context.string_cache.at(name))),
        );
        let handled = if group == G::SwitchEnum {
            "explicitly handled"
        } else {
            "handled"
        };
        let text = match missing.as_slice() {
            | [] => return,
            | [a] => format_in!(scratch, "enumeration value '{a}' not {handled} in switch"),
            | [a, b] => format_in!(
                scratch,
                "enumeration values '{a}' and '{b}' not {handled} in switch"
            ),
            | [a, b, c] => format_in!(
                scratch,
                "enumeration values '{a}', '{b}', and '{c}' not {handled} in switch"
            ),
            | [a, b, c, ..] => format_in!(
                scratch,
                "{} enumeration values not {handled} in switch: '{a}', '{b}', '{c}'...",
                missing.len()
            ),
        };
        self.switch_warning_about(
            group,
            condition.source_vectors,
            text,
            condition.source_vectors,
        );
    }

    /// GCC's `-Wswitch-bool`, as it finishes the `switch`: a boolean
    /// condition with a `case` outside `0` and `1`, or with both and a
    /// `default` (`c_do_switch_warnings`). The condition is boolean when its
    /// type is `_Bool` or, after its commas, it is a comparison, `!`, `&&` or
    /// `||` that folding left alone, unless it begins with a cast and has an
    /// integer type (`c_start_switch`). GCC drops a `case` its condition's
    /// type cannot hold, which still counts.
    /// C99: §6.8.4.2p5, p. 134; PDF p. 146.
    fn gcc_switch_bool(
        &mut self,
        statement: &'tu crate::translation_phases::parsing::syntax::Statement<'tu>,
        condition: &'tu Expression<'tu>,
        cases: &[Case<'tu>],
        default: bool,
    ) {
        let info = self.expression_info(condition);
        let ty = self.types.non_atomic(info.ty).unqualified();
        // A hardbool's type is a `BOOLEAN_TYPE` too.
        let boolean = self.types.nodes[ty.index] == TypeKind::Scalar(Scalar::Bool)
            || self.types.hardbool(ty).is_some();
        if !boolean {
            if Self::starts_with_cast(condition) {
                return;
            }
            if !self.gcc_truth_value(condition) {
                return;
            }
        }
        let (low, high) = if boolean {
            (0, 1)
        } else {
            match self.integer_type(ty) {
                | Some((bits, true)) if bits < 128 =>
                    (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1),
                | Some((bits, false)) if bits < 128 => (0, (1_i128 << bits) - 1),
                | _ => return,
            }
        };
        let mut outside = false;
        let mut min: Option<i128> = None;
        let mut max: Option<i128> = None;
        // GCC converts each `case` to the promoted type first
        // (`check_case_value`), so `4294967296ULL` is a `case 0`.
        for case in cases {
            let (Some(lower), Some(upper)) = (case.lower.to_i128(), case.upper.to_i128()) else {
                return;
            };
            if !(low..=high).contains(&lower) || !(low..=high).contains(&upper) {
                outside = true;
                continue;
            }
            min = Some(min.map_or(lower, |min| min.min(lower)));
            max = Some(max.map_or(upper, |max| max.max(upper)));
        }
        let warn = outside
            || max.is_some_and(|max| max > 1)
            || min.is_some_and(|min| min < 0)
            || (default && max == Some(1) && min == Some(0));
        if !warn {
            return;
        }
        let keyword = self.first_vector(statement.source_vectors);
        // GCC asks as it finishes the `switch`, after its body's warnings.
        let order = super::super::errors::ReportOrder::After(
            crate::translation_phases::context::Context::last_source_vector(
                statement.source_vectors,
            ),
        );
        self.with_report_order(order, |analyzer| {
            analyzer.switch_warning(G::SwitchBool, keyword, "switch condition has boolean value");
        });
    }

    /// Whether GCC's tree for the condition `e`, after its commas, is a
    /// truth value (`truth_value_p`): a comparison, `!`, or `&&` or `||` that
    /// folding left alone. Parentheses, `__extension__` and a selection's
    /// chosen operand are no trees of their own, and a cast to an integer
    /// type keeps a truth value one (`fold_convert`).
    fn gcc_truth_value(&self, mut e: &'tu Expression<'tu>) -> bool {
        loop {
            e = Self::without_parentheses(e);
            e = match e.kind {
                | E::Binary {
                    operator: B::Comma,
                    right_expression,
                    ..
                } => right_expression,
                | E::Unary {
                    operator: crate::translation_phases::parsing::syntax::UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                | E::Cast {
                    operand_expression, ..
                } if self.integer_type(self.expression_info(e).ty).is_some() => operand_expression,
                | E::Generic(_) | E::Builtin(_) =>
                    match self.expression_info(e).selected_expression {
                        | Some(selected) => selected,
                        | None => return false,
                    },
                | E::Binary {
                    operator: B::LogicalAnd | B::LogicalOr,
                    left_expression,
                    right_expression,
                } => {
                    // GCC folds only constant operands: `0 && a` stays.
                    let constant =
                        |operand: &'tu Expression<'tu>| self.expression_info(operand).ice;
                    return !(constant(left_expression) && constant(right_expression));
                },
                // GCC folds an integer constant expression (`1 == 1`).
                | E::Binary { .. } | E::Unary { .. } if self.expression_info(e).ice =>
                    return false,
                | E::Binary { operator, .. } =>
                    return matches!(
                        operator,
                        B::Equal
                            | B::NotEqual
                            | B::LessThan
                            | B::GreaterThan
                            | B::LessThanOrEqual
                            | B::GreaterThanOrEqual
                    ),
                | E::Unary {
                    operator: crate::translation_phases::parsing::syntax::UnaryOperator::LogicalNot,
                    ..
                } => return true,
                | _ => return false,
            };
        }
    }

    /// Whether `e` begins with a parenthesized type name, as a cast or a
    /// compound literal does, which tells GCC's parser the condition was
    /// cast (`c_parser_switch_statement`).
    fn starts_with_cast(e: &'tu Expression<'tu>) -> bool {
        let start =
            crate::translation_phases::context::Context::first_token_vector(e.source_vectors);
        let mut e = e;
        loop {
            e = match e.kind {
                | E::Cast { .. } | E::CompoundLiteral { .. } =>
                    return crate::translation_phases::context::Context::first_token_vector(
                        e.source_vectors,
                    ) == start,
                | E::Binary {
                    left_expression, ..
                } => left_expression,
                | E::Conditional(c) => c.condition_expression,
                | E::Call {
                    function_expression,
                    ..
                } => function_expression,
                | E::DirectMember {
                    base_expression, ..
                }
                | E::IndirectMember {
                    base_expression, ..
                } => base_expression,
                | _ => return false,
            };
        }
    }

    /// Clang's constant condition that no `case` matches, at the condition's
    /// operator unless a promotion converts it.
    fn check_constant_condition(
        &mut self,
        condition: &'tu Expression<'tu>,
        promoted: bool,
        value: i128,
        cases: &[Case<'tu>],
    ) {
        let matched = cases.iter().any(|case| {
            case.lower.to_i128().is_none_or(|lower| lower <= value)
                && case.upper.to_i128().is_none_or(|upper| value <= upper)
        });
        if matched {
            return;
        }
        let site = if promoted {
            condition.source_vectors
        } else {
            condition
                .operator_source_vectors
                .unwrap_or(condition.source_vectors)
        };
        let text = format_in!(
            self.scratch,
            "no case matching constant switch condition '{value}'"
        );
        self.switch_warning_about(
            G::ConstantSwitchCondition,
            site,
            text,
            condition.source_vectors,
        );
    }

    /// The enumeration GCC's front end remembers for a condition: that of
    /// its type, or for a conditional expression, whose result the usual
    /// arithmetic conversions make an integer, the one both arms remember,
    /// an enumeration constant remembering its own: the `original_type` of
    /// `c_parser_conditional_expression`.
    /// C99: §6.5.15p5, p. 90; PDF p. 102; §6.7.2.2p3, p. 105; PDF p. 117.
    fn gcc_enumeration(&self, e: &'tu Expression<'tu>) -> Option<usize> {
        let e = Self::without_parentheses(e);
        match e.kind {
            | E::Conditional(conditional) => {
                let then = self.gcc_enumeration(conditional.then_expression)?;
                (self.gcc_enumeration(conditional.else_expression)? == then).then_some(then)
            },
            | E::OmittedConditional(_) => None,
            | E::Binary {
                operator: B::Comma,
                right_expression,
                ..
            } => self.gcc_enumeration(right_expression),
            | E::Identifier(_) => {
                let info = self.expression_info(e);
                info.binding
                    .and_then(|binding| self.reachability.enumerator_tags.get(&binding).copied())
                    .or_else(|| self.enumeration_of(info.ty))
            },
            | _ => self.enumeration_of(self.expression_info(e).ty),
        }
    }

    fn enumeration_of(&self, ty: TypeId) -> Option<usize> {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Tag(tag) if self.types.tags[tag].kind == TagKind::Enum => Some(tag),
            | _ => None,
        }
    }

    /// A `case` the controlling type, before promotion, cannot hold.
    /// C99: §6.8.4.2p5, p. 134; PDF p. 146.
    fn check_case_range(&mut self, ty: TypeId, cases: &[Case<'tu>], gcc: bool) {
        let Some((bits, signed)) = self.integer_type(ty) else {
            return;
        };
        if bits >= 64 {
            return;
        }
        let (low, high) = if signed {
            (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1)
        } else {
            (0, (1_i128 << bits) - 1)
        };
        for case in cases.iter().filter(|case| !case.range) {
            let Some((expression, written)) = self.written_case_value(case) else {
                continue;
            };
            // GCC asks of the value converted to the promoted type
            // (`check_case_value` before `check_case_bounds`).
            let value = if gcc {
                case.lower.to_i128().unwrap_or(written)
            } else {
                written
            };
            if (low..=high).contains(&value) {
                continue;
            }
            if gcc {
                let text = if value > high {
                    "case label value exceeds maximum value for type"
                } else {
                    "case label value is less than minimum value for type"
                };
                self.switch_warning(G::SwitchOutsideRange, self.first_vector(case.source), text);
            } else {
                // Clang asks only of a `case` wider than the controlling type:
                // a negative `case` of an unsigned type of its width keeps an
                // implementation-defined value.
                let Some((width, written_signed)) =
                    self.integer_type(self.expression_info(expression).ty)
                else {
                    continue;
                };
                if width <= bits {
                    continue;
                }
                // `checkCaseValue` truncates the value to the controlling
                // type, extends it back by that type's signedness, and
                // compares the bits at the written width.
                let Some(kept) = Self::case_round_trip(value, width, written_signed, bits, signed)
                else {
                    continue;
                };
                let text = format_in!(
                    self.scratch,
                    "overflow converting case value to switch condition type ({value} to {kept})"
                );
                self.switch_warning(G::Switch, expression.source_vectors, text);
            }
        }
    }

    /// The value Clang's `checkCaseValue` gives `value`, of a type of
    /// `width` bits and signedness `written_signed`, after truncating it to
    /// `bits` bits of signedness `signed` and extending it back; `None`
    /// when the bits are unchanged, so Clang does not warn.
    /// C99: §6.3.1.3, p. 43; PDF p. 55.
    fn case_round_trip(
        value: i128,
        width: u32,
        written_signed: bool,
        bits: u32,
        signed: bool,
    ) -> Option<i128> {
        let mask = |n: u32| {
            if n >= 128 {
                u128::MAX
            } else {
                (1_u128 << n) - 1
            }
        };
        let original = (value as u128) & mask(width);
        let mut kept = original & mask(bits);
        if signed && kept >> (bits - 1) & 1 == 1 {
            kept |= mask(width) & !mask(bits);
        }
        if kept == original {
            return None;
        }
        Some(
            if written_signed && width < 128 && kept >> (width - 1) & 1 == 1 {
                (kept | !mask(width)) as i128
            } else {
                kept as i128
            },
        )
    }

    /// A `case`'s expression, which is not a range.
    fn case_expression(case: &Case<'tu>) -> Option<&'tu Expression<'tu>> {
        let S::Case(ConstantExpressionSlot::Parsed(slot), _) = case.statement.kind else {
            return None;
        };
        Some(slot.expression())
    }

    /// A `case`'s expression and its value as written, before conversion.
    fn written_case_value(&self, case: &Case<'tu>) -> Option<(&'tu Expression<'tu>, i128)> {
        let S::Case(ConstantExpressionSlot::Parsed(slot), _) = case.statement.kind else {
            return None;
        };
        let expression = slot.expression();
        let value = self.expression_info(expression).integer?.to_i128()?;
        Some((expression, value))
    }

    fn first_vector(&self, source: SourceVectors) -> SourceVectors {
        _ = self;
        crate::translation_phases::context::Context::first_token_vector(source)
    }

    fn switch_warning(&mut self, group: G, site: SourceVectors, text: &str) {
        self.switch_warning_about(group, site, text, SourceVectors::default());
    }

    /// [`Self::switch_warning`] with the `range` Clang underlines beside its
    /// caret, as `warn_missing_case` and `warn_missing_case_for_condition`
    /// underline the condition in `SemaStmt.cpp`.
    fn switch_warning_about(
        &mut self,
        group: G,
        site: SourceVectors,
        text: &str,
        range: SourceVectors,
    ) {
        let name = self.context.string_cache.intern(text);
        self.with_highlights([range, SourceVectors::default()], |analyzer| {
            analyzer.spelled_group_diagnostic(
                group,
                SemanticErrorKind::SwitchCases(group),
                site,
                Some(name),
                site,
            );
        });
    }
}

/// `value` converted to an integer type of `bits` bits.
/// C99: §6.3.1.3p2-3, p. 43; PDF p. 55.
const fn converted(value: i128, bits: u32, signed: bool) -> i128 {
    if bits >= 128 {
        return value;
    }
    let kept = value & ((1_i128 << bits) - 1);
    if signed && kept >> (bits - 1) != 0 {
        kept - (1_i128 << bits)
    } else {
        kept
    }
}
