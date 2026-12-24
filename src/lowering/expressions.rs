//! Expressions: operators, calls, conditions and the conversions semantic
//! analysis recorded.
//!
//! [`FunctionLowerer::evaluate_raw`] schedules an expression's operands and
//! a [`Task::Finish`] that completes its operator; [`Task::Evaluate`] adds
//! the conversions the parent recorded on the node, which
//! [`FunctionLowerer::convert_recorded`] applies in order: an lvalue
//! conversion reads the place, a decay takes its address, and an
//! arithmetic, assignment or default-argument conversion changes the
//! value's type. An integer constant expression is folded to its value, and a
//! floating constant to its bits.
//! `&&`, `||` and `?:` become blocks with a merge parameter; a condition
//! branches directly on comparisons and logical operators.
//!
//! C99: §6.3, pp. 42-48; PDF pp. 54-60; §6.5, pp. 67-94; PDF pp. 79-106.

use super::{
    Construct,
    FunctionLowerer,
    LoweringError,
    floats,
    module_items::at,
    sanitizer::Parent,
    ssa::{
        Op,
        Terminator,
    },
    types::{
        self,
        Repr,
        repr,
    },
    work::{
        BitFieldBits,
        Item,
        Operand,
        Place,
        Task,
    },
};
use crate::{
    ir::{
        Align,
        Block,
        FloatCC,
        InstData,
        InstFlags,
        IntCC,
        ObjectSizeQuery,
        Opcode,
        ParamAbi,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            BinaryOperator,
            ConditionalExpression,
            Expression,
            ExpressionType,
            UnaryOperator,
        },
        semantic_analysis::{
            ArgumentFacts,
            ArrayBound,
            CallFacts,
            Callee,
            ConversionKind,
            ExpressionInfo,
            SubobjectArgument,
            SubobjectExtent,
            TypeId,
            TypeKind,
            ValueCategory,
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Schedules `expression`'s operator after its operands, leaving its
    /// unconverted result: a place for an lvalue.
    pub(super) fn evaluate_raw(
        &mut self,
        expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        use ExpressionType as E;
        let source = expression.source_vectors;
        if let Some(construct) = unsupported(expression) {
            return Err(LoweringError::unsupported(construct, source));
        }
        let info = self.info(expression)?;
        debug_assert!(
            !info.elided,
            "lowering reached an operand semantic analysis elided"
        );
        if self.unit.sema.types.unanalyzed(info.ty) {
            return Err(self.opaque_builtin(expression).unwrap_or_else(|| {
                LoweringError::unanalyzed(&self.unit.sema.types, info.ty, source)
            }));
        }
        if let Some(operand) = self.unit.sema.branch_operand(expression) {
            let merge = self.draft.create_block(&[Type::I1]);
            self.tasks.push(Task::Merge {
                merge,
                ty: info.ty,
                truth: true,
            });
            self.tasks.push(Task::JumpWithValue { merge, truth: true });
            self.tasks.push(Task::Evaluate(operand));
            return Ok(());
        }
        match self.folded(expression)? {
            | Some(Folded::Live(operand)) => {
                self.tasks.push(Task::Evaluate(operand));
                return Ok(());
            },
            | Some(Folded::Truth(truth)) => {
                let value = self.iconst(Type::I32, i128::from(truth));
                self.push_item(Operand::Value(value), info.ty);
                return Ok(());
            },
            | None => {},
        }
        // An integer constant expression has an exact value (§6.6p6), unless
        // function code computes a constant query differently. Under GCC's
        // rules so has a floating constant converted out of an integer's
        // range, and what is computed from it: GCC folds the conversion to
        // the bound it saturates to in code as in initializers, where Clang
        // converts at run time. The conversion is undefined (C99 §6.3.1.4
        // paragraph 1, p. 43; PDF p. 55).
        let saturated = info.folding.overflowed()
            && self.unit.context.configuration.float_conversion_rules()
                == crate::configuration::RuleSet::Gcc;
        // A C23 named constant is still an object, whose address may be
        // taken: its value replaces only its lvalue conversion.
        let lvalue = matches!(
            info.category,
            ValueCategory::Lvalue | ValueCategory::ModifiableLvalue
        );
        // An exceptional constant's value reaches code as it does a static
        // object (C99 §6.6p4), but Clang's code computes poison from an
        // undefined shift or division where its evaluator has a value. A
        // program can read anything then; bcc reads zero.
        let exceptional = info.folding.exceptional();
        let poison = exceptional
            && info.folding
                != crate::translation_phases::semantic_analysis::ConstantFolding::Wrapped
            && self.unit.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang;
        // A query the optimizer answers is evaluated as written, too.
        let structural = info.runtime_query || (info.late_query && self.unit.late_constant_queries);
        if poison
            && !structural
            && !lvalue
            && let Ok(representation @ (Repr::Int { .. } | Repr::Bool)) =
                repr(&self.unit.sema.types, info.ty)
        {
            let ty = representation.value_type().expect("integers have values");
            let value = self.iconst(ty, 0);
            self.push_item(Operand::Value(value), info.ty);
            return Ok(());
        }
        if (info.ice || saturated || exceptional)
            && !structural
            && !lvalue
            && let Some(value) = info.integer
            && let Ok(representation @ (Repr::Int { .. } | Repr::Bool)) =
                repr(&self.unit.sema.types, info.ty)
        {
            let ty = representation.value_type().expect("integers have values");
            // A folded hardbool value is its truth; the pattern stands for it.
            let value = if representation == Repr::Bool {
                i128::from(!value.is_zero())
            } else if let Some(patterns) = self.hardbool(info.ty) {
                patterns.pattern(!value.is_zero())
            } else {
                value.value
            };
            let value = self.iconst(ty, value);
            self.push_item(Operand::Value(value), info.ty);
            return Ok(());
        }
        // A wide one is a constant object of its limbs.
        if (info.ice || exceptional)
            && !structural
            && !lvalue
            && let Some(value) = info.integer
            && self.wide_bit_int(info.ty).is_some()
        {
            let address = self.wide_constant(value, info.ty, source)?;
            self.push_item(Operand::Aggregate(address), info.ty);
            return Ok(());
        }
        // A folded floating value replaces a value's evaluation, never an
        // lvalue's: a compound literal Clang reads (§6.6p10) is still an
        // object whose address may be taken or that may be assigned.
        let folded_value = !structural
            && !matches!(
                info.category,
                ValueCategory::Lvalue | ValueCategory::ModifiableLvalue
            )
            && !self.operates_on_signaling_nan(expression);
        // A folded binary128 constant has exact bits too.
        if let Some(folded) = info.binary128().filter(|_| folded_value) {
            match repr(&self.unit.sema.types, info.ty) {
                | Ok(Repr::Complex { component }) => {
                    let parts = [folded.real, folded.imag].map(|part| {
                        floats::binary128_bits(part, component)
                            .ok_or_else(|| LoweringError::missing("complex constant bits", source))
                    });
                    let [real, imag] = parts;
                    let values = [self.fconst(component, real?), self.fconst(component, imag?)];
                    let operand = self.complex_pair(values);
                    self.push_item(operand, info.ty);
                    return Ok(());
                },
                | Ok(Repr::Float { ty }) => {
                    let bits = floats::binary128_bits(folded.real, ty).ok_or_else(|| {
                        LoweringError::missing("a floating constant has no bits", source)
                    })?;
                    let value = self.fconst(ty, bits);
                    self.push_item(Operand::Value(value), info.ty);
                    return Ok(());
                },
                | _ => {},
            }
        }
        // A folded decimal constant is its encoding, in its carrier type.
        if let Some(folded) = info.decimal().filter(|_| folded_value)
            && let Ok(Repr::Decimal { ty }) = repr(&self.unit.sema.types, info.ty)
        {
            let value = self.fconst(ty, folded.bits);
            self.push_item(Operand::Value(value), info.ty);
            return Ok(());
        }
        if let Some(folded) = info.floating().filter(|_| folded_value)
            && let Ok(Repr::Complex { component }) = repr(&self.unit.sema.types, info.ty)
        {
            // A GNU complex integer constant's parts are exact integers.
            if !component.is_float() {
                // The parts wrap to their width (C99 §6.3.1.3p2).
                let part = |value| {
                    floats::to_integer(value, 128, true)
                        .map(|bits| (bits & component.mask()).cast_signed())
                        .ok_or_else(|| LoweringError::missing("complex constant bits", source))
                };
                let real = part(&folded.real)?;
                let imag = part(&folded.imag)?;
                let values = [self.iconst(component, real), self.iconst(component, imag)];
                let operand = self.complex_pair(values);
                self.push_item(operand, info.ty);
                return Ok(());
            }
            // A folded `_Complex _Float16` keeps its excess, in `f32` parts.
            let component = if self.complex_half(info.ty) {
                Type::F32
            } else {
                component
            };
            let real = floats::constant_bits(&folded.real, component)
                .ok_or_else(|| LoweringError::missing("complex constant bits", source))?;
            let imag = floats::constant_bits(&folded.imag, component)
                .ok_or_else(|| LoweringError::missing("complex constant bits", source))?;
            let values = [self.fconst(component, real), self.fconst(component, imag)];
            let operand = self.complex_pair(values);
            self.push_item(operand, info.ty);
            return Ok(());
        }
        // A folded `_Float16` keeps the excess its consumer may read.
        // GCC keeps a plain one (a cast's, say) in its own format, since it
        // rounds such a constant where it rounds no run-time value.
        if let Some(folded) = info.floating().filter(|_| folded_value)
            && let Some(half) = self.half(info.ty)
        {
            let operand = if self.half_in_float() && !self.excess_expression(expression) {
                self.plain_constant(expression, &folded.real, half, source)?
            } else {
                self.excess_constant(&folded.real, source)?
            };
            self.push_item(operand, info.ty);
            return Ok(());
        }
        // A folded floating constant has exact bits (§6.6 paragraph 8).
        if let Some(folded) = info.floating().filter(|_| folded_value)
            && let Ok(Repr::Float { ty }) = repr(&self.unit.sema.types, info.ty)
        {
            let bits = floats::constant_bits(&folded.real, ty)
                .ok_or_else(|| LoweringError::missing("a floating constant has no bits", source))?;
            let value = self.fconst(ty, bits);
            self.push_item(Operand::Value(value), info.ty);
            return Ok(());
        }
        self.check_trap_in_cleanup_scope(expression, info)?;
        match expression.kind {
            | E::Parenthesized { expression: inner } => {
                _ = self.distribute(expression, &[], None)?;
                self.tasks.push(Task::Evaluate(inner));
            },
            | E::Unary {
                operator: UnaryOperator::Extension,
                operand_expression: inner,
            } => self.tasks.push(Task::Evaluate(inner)),
            | E::Generic(_) => {
                let selected = info
                    .selected_expression
                    .ok_or_else(|| LoweringError::missing("a selection has no operand", source))?;
                self.tasks.push(Task::Evaluate(selected));
            },
            | E::Identifier(_) => {
                let item = self.identifier(info, source)?;
                self.operands.push(item);
            },
            | E::Constant(_) => {
                return Err(match repr(&self.unit.sema.types, info.ty) {
                    | Err(kind) => at(kind, source),
                    | Ok(_) => LoweringError::missing("a constant has no value", source),
                });
            },
            | E::StringLiteral(_) => {
                let global = self.unit.string(expression)?;
                let address = self.inst(InstData::GlobalAddr { global }, Type::Ptr);
                self.push_item(Operand::Place(Place::Memory(address)), info.ty);
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => match operator {
                | BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr => {
                    let right = self.draft.create_block(&[]);
                    let merge = self.draft.create_block(&[Type::I1]);
                    self.tasks.push(Task::Merge {
                        merge,
                        ty: info.ty,
                        truth: true,
                    });
                    self.tasks.push(Task::JumpWithValue { merge, truth: true });
                    self.tasks.push(Task::Evaluate(right_expression));
                    self.tasks.push(Task::Logical {
                        and: operator == BinaryOperator::LogicalAnd,
                        right,
                        merge,
                    });
                    self.tasks.push(Task::Evaluate(left_expression));
                },
                | BinaryOperator::Comma => {
                    // Clang's comma rounds a `_Float16` operand.
                    if self.excess_type(info.ty) && !self.half_in_float() {
                        self.tasks.push(Task::Settle);
                    }
                    self.tasks.push(Task::Evaluate(right_expression));
                    self.tasks.push(Task::Discard);
                    self.tasks.push(Task::Evaluate(left_expression));
                },
                | BinaryOperator::Assignment => {
                    // GCC saturates a floating `?:` stored into a bit-field
                    // to the field's width, arm by arm (`saturation.rs`).
                    let left = *self.info(left_expression)?;
                    if let Some(width) = left.bit_field {
                        let signed = self.repr(left.ty, source)?.signed();
                        _ = self.distribute(right_expression, &[], Some((width, signed)))?;
                    }
                    if self.gcc_reports() {
                        let root = if self.assigns_register(left_expression) {
                            super::sanitizer::Root::Register
                        } else {
                            super::sanitizer::Root::Memory
                        };
                        self.note_statement_site(
                            right_expression,
                            super::sanitizer::operator_site(expression),
                            root,
                        );
                    }
                    self.note_parent(left_expression, Parent::Assigned);
                    self.tasks.push(Task::Finish(expression));
                    self.tasks.push(Task::Evaluate(right_expression));
                    self.tasks.push(Task::EvaluateRaw(left_expression));
                },
                | operator if compound_operator(operator).is_some() => {
                    // Choose RHS-first evaluation, then evaluate and update
                    // the lvalue once. In particular, do not retain its old
                    // value across a call that can modify the object.
                    // C99 §6.5.16.2p3 (p. 93; PDF p. 105) permits this order;
                    // C11 §6.5.16.2p3 (pp. 103-104; PDF pp. 121-122) requires
                    // the update to be one evaluation relative to such a call.
                    self.note_parent(left_expression, Parent::Assigned);
                    self.tasks.push(Task::Finish(expression));
                    self.tasks.push(Task::ReadForUpdate(left_expression));
                    self.tasks.push(Task::EvaluateRaw(left_expression));
                    self.tasks.push(Task::Evaluate(right_expression));
                },
                | _ => {
                    if operator == BinaryOperator::Subscript {
                        self.note_parent(left_expression, Parent::Subscripted);
                        self.note_parent(right_expression, Parent::Subscripted);
                    }
                    self.tasks.push(Task::Finish(expression));
                    self.tasks.push(Task::Evaluate(right_expression));
                    self.tasks.push(Task::Evaluate(left_expression));
                },
            },
            | E::Unary {
                operator,
                operand_expression,
            } => {
                self.tasks.push(Task::Finish(expression));
                match operator {
                    | UnaryOperator::AddressOf => {
                        self.note_parent(operand_expression, Parent::AddressOf);
                        self.tasks.push(Task::EvaluateRaw(operand_expression));
                    },
                    | UnaryOperator::Real | UnaryOperator::Imag =>
                        self.tasks.push(Task::EvaluateRaw(operand_expression)),
                    | UnaryOperator::PreIncrement
                    | UnaryOperator::PreDecrement
                    | UnaryOperator::PostIncrement
                    | UnaryOperator::PostDecrement => {
                        self.note_parent(operand_expression, Parent::Stepped);
                        self.tasks.push(Task::ReadForUpdate(operand_expression));
                        self.tasks.push(Task::EvaluateRaw(operand_expression));
                    },
                    | _ => self.tasks.push(Task::Evaluate(operand_expression)),
                }
            },
            | E::Call {
                function_expression,
                arguments,
            } => {
                let call = self.call_facts(expression)?;
                if call.arguments.len() != arguments.len() && !call.selected {
                    return Err(LoweringError::missing(
                        "call argument facts are not retained",
                        source,
                    ));
                }
                self.check_builtin_features(expression)?;
                if self.schedule_vector_call(expression)?
                    || self.schedule_target_call(expression)?
                    || self.schedule_builtin(expression)?
                {
                    return Ok(());
                }
                self.tasks.push(Task::Finish(expression));
                let call_site = expression.source_vectors;
                let mut arguments = call.arguments;
                if let Some(pack) = self.forwarded_pack(call)? {
                    self.tasks.push(Task::ForwardPack(pack));
                    arguments = &arguments[..arguments.len() - 1];
                }
                for argument in arguments.iter().rev() {
                    let expression = self
                        .unit
                        .sema
                        .expressions
                        .get(argument.expression.0)
                        .ok_or_else(|| {
                            LoweringError::missing("a call argument is not retained", source)
                        })?
                        .expression;
                    self.note_statement_site(
                        expression,
                        call_site,
                        super::sanitizer::Root::Argument,
                    );
                    self.tasks.push(Task::SnapshotArgument(expression));
                    self.tasks.push(Task::Evaluate(expression));
                }
                if self
                    .resolved_direct_callee(call, function_expression.source_vectors)?
                    .is_none()
                    && self.packed_callee(expression).is_none()
                {
                    let Callee::Indirect(index) = call.callee else {
                        self.tasks.push(Task::Evaluate(function_expression));
                        return Ok(());
                    };
                    let callee = self
                        .unit
                        .sema
                        .expressions
                        .get(index.0)
                        .ok_or_else(|| {
                            LoweringError::missing("an indirect callee is not retained", source)
                        })?
                        .expression;
                    self.tasks.push(Task::Evaluate(callee));
                }
            },
            | E::DirectMember {
                base_expression, ..
            } => {
                self.tasks.push(Task::Finish(expression));
                self.tasks.push(Task::EvaluateRaw(base_expression));
            },
            | E::IndirectMember {
                base_expression, ..
            } => {
                self.tasks.push(Task::Finish(expression));
                self.tasks.push(Task::Evaluate(base_expression));
            },
            | E::Cast {
                operand_expression: base_expression,
                ..
            } => {
                _ = self.distribute(expression, &[], None)?;
                self.note_dropped_casts(expression)?;
                self.note_parent(base_expression, Parent::Cast(expression));
                self.tasks.push(Task::Finish(expression));
                self.tasks.push(Task::Evaluate(base_expression));
            },
            | E::Conditional(conditional) => {
                // GCC folds an integer conversion into a floating `?:`'s
                // arms (`saturation.rs`).
                _ = self.distribute(expression, &[], None)?;
                let distribution = self.distributed_arms(expression);
                let ty = distribution
                    .and_then(|index| self.distributions[index as usize].result())
                    .unwrap_or(info.ty);
                let then = self.draft.create_block(&[]);
                let otherwise = self.draft.create_block(&[]);
                let merge_params = self.merge_params(ty, source)?;
                let merge = self.draft.create_block(merge_params);
                self.tasks.push(Task::ConditionalArms {
                    conditional,
                    then,
                    otherwise,
                    merge,
                    ty,
                    distribution,
                });
                self.tasks.push(Task::Condition {
                    expression: conditional.condition_expression,
                    then,
                    otherwise,
                });
            },
            | E::SizeofType(_) | E::SizeofExpr(_) => {
                let query = self.unit.sema.size_query_site(expression).ok_or_else(|| {
                    LoweringError::missing("sizeof evaluation facts are not retained", source)
                })?;
                let formula = query.formula.ok_or_else(|| {
                    LoweringError::missing("sizeof size formula is not retained", source)
                })?;
                self.tasks.push(Task::Sizeof(formula, info.ty, source));
                let mut tasks = ArenaVec::new_in(self.scratch);
                Self::prepare_site_tasks(query.site, &mut tasks);
                self.prepare_bound_tasks(query.site.bounds, &mut tasks, source)?;
                if let Some(operand) = query.operand {
                    tasks.push(Task::EvaluateRaw(operand));
                    tasks.push(Task::Discard);
                }
                self.push_all(&tasks);
            },
            | E::AlignofType(_) | E::AlignofExpr(_) =>
                return Err(LoweringError::unsupported(
                    Construct::VariableLengthArray,
                    source,
                )),
            | E::CompoundLiteral {
                type_name,
                initializer,
            } => match literal_global(type_name, true) {
                | Some(thread_local) => {
                    let global = self.unit.local_static_literal(
                        expression,
                        initializer,
                        info.ty,
                        thread_local,
                    )?;
                    let address = self.inst(InstData::GlobalAddr { global }, Type::Ptr);
                    self.push_item(Operand::Place(Place::Memory(address)), info.ty);
                },
                | None => self.compound_literal(info.ty, initializer, source)?,
            },
            | E::Builtin(b) => self.schedule_keyword(expression, b)?,
            | E::OmittedConditional(c) => {
                let merge_params = self.merge_params(info.ty, source)?;
                let merge = self.draft.create_block(merge_params);
                let otherwise = self.draft.create_block(&[]);
                self.tasks.push(Task::OmittedConditional {
                    expression,
                    conditional: c,
                    otherwise,
                    merge,
                });
                self.tasks.push(Task::EvaluateRaw(c.condition_expression));
            },
            | E::StatementExpression(_) =>
                self.statement_expression(expression, super::StatementMode::Value)?,
            | E::LabelAddress(_) => {
                let label = self
                    .unit
                    .sema
                    .control
                    .label_address(expression)
                    .ok_or_else(|| {
                        LoweringError::missing("a label address has no resolved label", source)
                    })?;
                let address = self.label_address(label, source)?;
                self.push_item(Operand::Value(address), info.ty);
            },
            | E::Nullptr => {
                let value = self.nullary(Opcode::Null);
                self.push_item(Operand::Value(value), info.ty);
            },
            | E::Countof(_) | E::Boolean(_) | E::Error =>
                return Err(LoweringError::missing(
                    "an expression was not parsed",
                    source,
                )),
        }
        self.prepare_expression_actions(expression)?;
        Ok(())
    }

    /// Under `-fsignaling-nans`, whether evaluating `expression`, which
    /// semantic analysis may have folded, performs arithmetic or a
    /// conversion on a signaling NaN, directly or in a folded operand. GCC
    /// keeps such an operation, which raises the invalid exception and
    /// gives a quiet NaN at run time, instead of folding it, so lowering
    /// evaluates it. C99: §F.2.1 paragraph 1, p. 445; PDF p. 457 (signaling
    /// NaNs are the implementation's choice); GNU extension: GCC manual,
    /// "Optimize Options".
    fn operates_on_signaling_nan(&self, expression: &'tu Expression<'tu>) -> bool {
        use ExpressionType as E;
        if !self.unit.context.configuration.signaling_nans() {
            return false;
        }
        let operands = match expression.kind {
            | E::Parenthesized { expression: inner } => [Some(inner), None],
            | E::Binary {
                operator:
                    BinaryOperator::Addition
                    | BinaryOperator::Subtraction
                    | BinaryOperator::Multiplication
                    | BinaryOperator::Division,
                left_expression,
                right_expression,
            } => [Some(left_expression), Some(right_expression)],
            | E::Cast {
                operand_expression, ..
            } => [Some(operand_expression), None],
            | _ => return false,
        };
        operands.into_iter().flatten().any(|operand| {
            self.info(operand).is_ok_and(|info| {
                let standard = info.floating().is_some_and(|value| {
                    [value.real, value.imag].into_iter().any(|part| {
                        part.x87_parts().is_some_and(|(_, exponent, significand)| {
                            exponent == 0x7FFF
                                && significand >> 62 == 0b10
                                && significand & ((1 << 62) - 1) != 0
                        })
                    })
                });
                let binary128 = info
                    .binary128()
                    .is_some_and(|value| value.real.is_signaling() || value.imag.is_signaling());
                standard || binary128
            }) || self.operates_on_signaling_nan(operand)
        })
    }

    /// Completes an operator whose operands are on the stack.
    pub(super) fn finish(&mut self, expression: &'tu Expression<'tu>) -> Result<(), LoweringError> {
        use ExpressionType as E;
        let source = expression.source_vectors;
        let info = self.info(expression)?;
        match expression.kind {
            | E::Binary {
                operator: BinaryOperator::Assignment,
                left_expression,
                ..
            } => {
                let value = self.pop();
                let place = self.pop();
                self.check_write(expression, Some(left_expression), place);
                let result = self.write(place, value, source)?;
                self.push_item(result.operand, info.ty);
            },
            | E::Binary {
                operator,
                left_expression,
                ..
            } if let Some(operation) = compound_operator(operator) => {
                let left = self.pop_excess();
                let place = self.pop();
                let right = self.pop_excess();
                let operation_type = info.operation_type.ok_or_else(|| {
                    LoweringError::missing("a compound assignment has no type", source)
                })?;
                // The conversion back to the left operand's type is recorded
                // on the compound assignment itself (§6.5.16.2p3).
                let back = self
                    .conversions(expression)
                    .first()
                    .filter(|conversion| conversion.kind == ConversionKind::Assignment)
                    .map_or(info.ty, |conversion| conversion.ty);
                // C11 §6.5.16.2p3: each attempt converts the observed value
                // as the left operand, operates in the computation type and
                // converts the result back before the compare-exchange.
                if matches!(self.unit.sema.types.kind(place.ty), TypeKind::Atomic(_)) {
                    let (_, stored) = self.atomic_update(place, left, source, |this, old| {
                        let old = this.convert_observed(left_expression, old)?;
                        let result =
                            this.atomic_binary(operation, old, right, operation_type, source)?;
                        let converted = this.convert_back(result, back, source)?;
                        Ok(this.settle(converted))
                    })?;
                    self.push_item(stored.operand, info.ty);
                    return Ok(());
                }
                let result = self.binary(operation, left, right, operation_type, source)?;
                let converted = self.convert_back(result, back, source)?;
                self.check_write(expression, None, place);
                let stored = self.write(place, converted, source)?;
                self.push_item(stored.operand, info.ty);
            },
            | E::Binary {
                operator: BinaryOperator::Subscript,
                ..
            } => {
                let right = self.pop();
                let left = self.pop();
                if self.vector(left.ty).is_some() {
                    let lane = self.vector_subscript(left, right, info.ty, source)?;
                    self.operands.push(lane);
                    return Ok(());
                }
                let pointer_left = self.is_pointer(left.ty);
                let (pointer, index) = if pointer_left {
                    (left, right)
                } else {
                    (right, left)
                };
                let index = self.wide_index(index, source)?;
                let mut bounded = false;
                if let E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } = expression.kind
                    && let Operand::Value(value) = index.operand
                {
                    let array = if pointer_left {
                        left_expression
                    } else {
                        right_expression
                    };
                    bounded = self.check_bounds(expression, array, value, index.ty, source);
                }
                let address = self.offset_pointer(pointer, index, false, source)?;
                if bounded {
                    self.note_bounded(address);
                }
                if let Operand::Value(base) = pointer.operand {
                    self.inherit_member(base, address);
                }
                // GCC: an element of an array in reverse storage order.
                let place = if info.reverse_storage.reverse_scalar() {
                    Place::Reversed(address)
                } else {
                    Place::Memory(address)
                };
                self.push_item(Operand::Place(place), info.ty);
            },
            | E::Binary { operator, .. } => {
                let right = self.pop_excess();
                let left = self.pop_excess();
                let result = self.binary(operator, left, right, info.ty, source)?;
                self.operands.push(result);
            },
            | E::Unary { operator, .. } => self.unary(operator, info, source)?,
            | E::Call { .. } => {
                // `__builtin_tgmath`'s call passes the arguments past its
                // functions.
                let count = self.call_facts(expression)?.arguments.len();
                self.call(count, info, source)?;
            },
            | E::DirectMember { .. } | E::IndirectMember { .. } => {
                let base = self.pop();
                let base_ty = base.ty;
                let field = self.unit.sema.selected_field(expression).ok_or_else(|| {
                    LoweringError::missing("a member access has no field", source)
                })?;
                let (base, rvalue) = match base.operand {
                    | Operand::Place(Place::Memory(address)) | Operand::Value(address) =>
                        (address, false),
                    | Operand::Aggregate(address) => (address, true),
                    | _ =>
                        return Err(LoweringError::missing(
                            "a member base has no address",
                            source,
                        )),
                };
                let member = self.unit.sema.member_facts(expression).ok_or_else(|| {
                    LoweringError::missing("member facts are not retained", source)
                })?;
                let guaranteed = member.alignment;
                debug_assert_eq!(
                    member.bit_field, field.width,
                    "member access retains its field width"
                );
                self.member_base(base, base_ty, source)?;
                let record_base = base;
                let base = self.segment_address(base, member.tag, field.path.index, source)?;
                let address = self.offset_address(base, field.offset);
                let record = match self.unit.sema.types.kind(base_ty) {
                    | TypeKind::Pointer(pointee) => pointee,
                    | _ => base_ty,
                };
                self.check_member(
                    expression,
                    record_base,
                    address,
                    record,
                    Align::from_bytes(u64::from(guaranteed)).unwrap_or(Align::BYTE),
                );
                let align = self.place_alignment(
                    address,
                    Align::from_bytes(u64::from(guaranteed)).unwrap_or(Align::BYTE),
                );
                self.retain_alignment(address, align);
                let access_ty = member.access_type;
                // GCC: a scalar of a record in reverse storage order.
                let reverse = info.reverse_storage.reverse_scalar();
                let place = if let Some(width) = field.width {
                    let bits = BitFieldBits {
                        bit_offset: field.bit_offset,
                        width,
                        reverse,
                    };
                    let mut bit_field = self.bit_field(access_ty, field.offset, bits, source)?;
                    // GNU: after a member of variable size, the unit is only
                    // as aligned as its run-time segment.
                    if self.unit.sema.types.tags[member.tag]
                        .variable
                        .get()
                        .is_some()
                        && align.bytes() < bit_field.align.bytes()
                    {
                        bit_field.align = align;
                    }
                    bit_field.volatile_access =
                        self.volatile_access(access_ty, member.tag, field, address, source)?;
                    if reverse && bit_field.volatile_access.is_some() {
                        return Err(LoweringError::unsupported(
                            Construct::ReverseStorageOrder,
                            source,
                        ));
                    }
                    Place::BitField(address, bit_field)
                } else if reverse {
                    Place::Reversed(address)
                } else {
                    Place::Memory(address)
                };
                if rvalue
                    && let TypeKind::Array(_, ArrayBound::Incomplete) =
                        self.unit.sema.types.kind(access_ty)
                {
                    // A flexible array member of a structure rvalue has no
                    // size to copy; it stays an array at its offset in the
                    // temporary and decays from there.
                    // C99: §6.7.2.1p16, p. 103; PDF p. 115.
                    self.push_item(Operand::Aggregate(address), access_ty);
                } else if rvalue {
                    // A member of a structure rvalue is not an lvalue
                    // (§6.5.2.3p3), so it is read at once.
                    // GNU: a hardbool bit-field's cut pattern is checked
                    // here, where its width is known (`hardbool.rs`).
                    let item = if self.hardbool(access_ty).is_some()
                        && matches!(place, Place::BitField(..))
                    {
                        self.read_hardbool_truth(place, access_ty, source)?
                    } else {
                        self.read(place, access_ty, info.ty.unqualified(), source)?
                    };
                    self.operands.push(item);
                } else {
                    self.push_item(Operand::Place(place), access_ty);
                }
            },
            // The arms of the `?:` it casts converted already.
            | E::Cast { .. } if self.distribution(expression).is_some() => {
                let item = self.pop();
                self.operands.push(item);
            },
            // GCC's folder dropped this conversion (`decimal.rs`).
            | E::Cast { .. } if self.dropped_cast(expression) => {
                let item = self.pop_excess();
                self.operands.push(item);
            },
            | E::Cast {
                operand_expression, ..
            } => {
                // A cast rounds an excess, but not GCC's widened value, nor
                // the excess whose cast GCC's folder dropped.
                let item = self.pop_excess();
                let item = if self.widened(item) || self.dropped_cast(operand_expression) {
                    item
                } else {
                    self.settle(item)
                };
                // Semantic analysis records no conversion for a cast to or
                // from a vector type: it reinterprets the bits.
                if (self.vector(info.ty).is_some() || self.vector(item.ty).is_some())
                    && info.operation_type.is_none()
                {
                    let cast = self.vector_cast(item, info.ty, source)?;
                    self.operands.push(cast);
                    return Ok(());
                }
                if let Some(member) = info.operation_type {
                    let layout = types::layout(&self.unit.sema.types, info.ty)
                        .map_err(|kind| at(kind, source))?;
                    let address = self.fresh_object(
                        layout.size,
                        super::alignment::storage_alignment(&self.unit.sema.types, info.ty)
                            .map_err(|kind| at(kind, source))?,
                        source,
                    )?;
                    // GCC Cast-to-Union: this place is backed by the union
                    // temporary, whose guarantee may be weaker than the
                    // member's. <https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html>
                    let place = self.union_member_place(info.ty, member, address);
                    _ = self.write(
                        Item {
                            operand: Operand::Place(place),
                            ty:      member,
                        },
                        item,
                        source,
                    )?;
                    self.push_item(Operand::Aggregate(address), info.ty);
                    return Ok(());
                }
                let operand = if repr(&self.unit.sema.types, info.ty)
                    .map_err(|kind| at(kind, source))?
                    == Repr::Void
                {
                    Operand::Void
                } else {
                    item.operand
                };
                self.push_item(operand, info.ty);
            },
            | _ =>
                return Err(LoweringError::missing(
                    "an operator has no completion",
                    source,
                )),
        }
        Ok(())
    }

    /// Converts the place on top of the stack as a compound assignment or
    /// increment reads its operand. An atomic operand is only loaded: its
    /// compare-exchange loop expects and stores E1's own type, so the
    /// conversions that follow the load apply to each value the loop
    /// observes (`convert_observed`).
    /// C11: §6.5.16.2 paragraph 3, pp. 103-104; PDF pp. 121-122.
    pub(super) fn read_for_update(
        &mut self,
        expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let place = self.operands.last().expect("the place is on the stack");
        let take = if matches!(self.unit.sema.types.kind(place.ty), TypeKind::Atomic(_)) {
            self.lvalue_conversions(expression)
        } else {
            usize::MAX
        };
        self.convert_recorded_part(expression, 0, take, true)
    }

    /// The value `old`, loaded from atomic operand `expression`, after the
    /// conversions `read_for_update` left: as the operand of the compound
    /// assignment's operator, in the computation type.
    fn convert_observed(
        &mut self,
        expression: &'tu Expression<'tu>,
        old: Item,
    ) -> Result<Item, LoweringError> {
        let loads = self.lvalue_conversions(expression);
        self.operands.push(old);
        self.convert_recorded_part(expression, loads, usize::MAX, true)?;
        Ok(self.pop_excess())
    }

    /// Converts the result of a compound assignment's operation back to the
    /// left operand's type `back`. A half computation's `float` excess, real
    /// or a `_Complex _Float16` one's `float` parts, converts to an integer
    /// left operand directly, for both compilers: Clang's
    /// `EmitCompoundAssignLValue` computes in the promotion type from an
    /// operand converted straight to it, as GCC keeps the excess. A complex
    /// result's real part converts (§6.3.1.7p1).
    /// C99: §6.5.16.2 paragraph 3, p. 93; PDF p. 105; §6.3.1.7 paragraph 1,
    /// p. 44; PDF p. 56.
    fn convert_back(
        &mut self,
        result: Item,
        back: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        if self.half(back).is_none() && !self.complex_half(back) {
            if matches!(result.operand, Operand::Excess(_)) {
                let target = self.repr(back, source)?;
                return self.convert_excess(result, back, target, source);
            }
            if self.complex_excess(result).is_some() {
                return self.convert_complex(result, back, source);
            }
        }
        self.convert_value(result, back, source)
    }

    /// The number of lvalue conversions that lead the conversions recorded
    /// on `expression`.
    fn lvalue_conversions(&self, expression: &'tu Expression<'tu>) -> usize {
        self.conversions(expression)
            .iter()
            .take_while(|conversion| conversion.kind == ConversionKind::Lvalue)
            .count()
    }

    /// Applies the conversions recorded on `expression`, from the `skip`th,
    /// to the operand on top of the stack.
    pub(super) fn convert_recorded(
        &mut self,
        expression: &'tu Expression<'tu>,
        skip: usize,
    ) -> Result<(), LoweringError> {
        self.convert_recorded_part(expression, skip, usize::MAX, false)
    }

    /// Applies `take` of the conversions recorded on `expression`, from the
    /// `skip`th, to the operand on top of the stack. The operand an
    /// `update` reads converts from an integer to a half computation type
    /// straight to `float`, for both compilers (`convert_back`).
    fn convert_recorded_part(
        &mut self,
        expression: &'tu Expression<'tu>,
        skip: usize,
        take: usize,
        update: bool,
    ) -> Result<(), LoweringError> {
        let source = expression.source_vectors;
        // The arms of a distributed `?:` applied these conversions.
        if skip == 0 && take == usize::MAX && self.distribution(expression).is_some() {
            self.floating_conversion = None;
            return Ok(());
        }
        let mut item = self.pop_excess();
        let address = std::ptr::from_ref(expression).addr();
        let arm = self
            .conditional_arms
            .iter()
            .find(|(arm, _)| *arm == address)
            .map(|&(_, excess)| excess);
        self.plain_arm = arm == Some(false);
        // A floating constant's conversion is known to a store only when
        // the store's operand is converted from it (`saturation.rs`).
        self.floating_conversion = None;
        for conversion in self.conversions(expression).iter().skip(skip).take(take) {
            if self.unit.sema.types.unanalyzed(conversion.ty) {
                return Err(self.opaque_builtin(expression).unwrap_or_else(|| {
                    LoweringError::unanalyzed(&self.unit.sema.types, conversion.ty, source)
                }));
            }
            if conversion.kind != ConversionKind::Lvalue
                && self.dropped_conversion(expression, conversion.ty)
            {
                continue;
            }
            item = match conversion.kind {
                | ConversionKind::Lvalue => match item.operand {
                    | Operand::Place(place) => {
                        if !self.discarded(expression) {
                            self.check_read(expression, place, item.ty, update);
                        }
                        // GNU: a hardbool object's pattern is checked as it
                        // is read, against those of a bit-field's width.
                        if self.hardbool(item.ty).is_some()
                            && self.hardbool(conversion.ty).is_none()
                        {
                            item = self.read_hardbool(place, item.ty, conversion.ty, source)?;
                            continue;
                        }
                        let read = self.read(place, item.ty, conversion.ty, source)?;
                        if !update
                            && let Place::Memory(_) = place
                            && let Operand::Value(value) = read.operand
                            && matches!(self.repr(item.ty, source)?, Repr::Bool)
                        {
                            self.check_bool(expression, value, item.ty);
                        }
                        read
                    },
                    | operand => Item {
                        operand,
                        ty: conversion.ty,
                    },
                },
                | ConversionKind::ArrayDecay | ConversionKind::FunctionDecay => {
                    let address = match item.operand {
                        | Operand::Place(Place::Memory(address))
                        | Operand::Aggregate(address)
                        | Operand::Value(address) => address,
                        | Operand::Place(Place::Function(func)) =>
                            self.nested_address(func, source)?,
                        | _ =>
                            return Err(LoweringError::missing(
                                "a decayed operand has no address",
                                source,
                            )),
                    };
                    let address = if conversion.kind == ConversionKind::ArrayDecay {
                        self.hint_subobject(expression, address)
                    } else {
                        address
                    };
                    Item {
                        operand: Operand::Value(address),
                        ty:      conversion.ty,
                    }
                },
                // GCC converts an integer operand of a `_Float16` operation
                // straight to `float`, and the other half type's operand too:
                // `__bf16 + _Float16` is evaluated in `float`, so a `__bf16`
                // beyond binary16's range stays finite.
                | ConversionKind::Arithmetic
                    if self.half_in_float()
                        && self.half(conversion.ty).is_some()
                        && self.half(item.ty).is_some()
                        && self.half(item.ty) != self.half(conversion.ty) =>
                {
                    match self.widen_plain(item, conversion.ty) {
                        | Some(widened) => widened,
                        | None => Item {
                            operand: Operand::Excess(self.excess(item, source)?),
                            ty:      conversion.ty,
                        },
                    }
                },
                | ConversionKind::Arithmetic
                    if (self.half_in_float() || update)
                        && self.half(conversion.ty).is_some()
                        && matches!(self.repr(item.ty, source)?, Repr::Int { .. } | Repr::Bool) =>
                {
                    let from = self.repr(item.ty, source)?;
                    let value = self.value(item, source)?;
                    let value = self.float_from(value, from, Type::F32, source)?;
                    Item {
                        operand: Operand::Excess(value),
                        ty:      conversion.ty,
                    }
                },
                // A scalar operand of a vector operator fills every lane.
                | ConversionKind::Arithmetic
                    if self.vector(conversion.ty).is_some() && self.vector(item.ty).is_none() =>
                    self.vector_splat(item, conversion.ty, source)?,
                | ConversionKind::Arithmetic
                | ConversionKind::Assignment
                | ConversionKind::DefaultArgument =>
                    self.convert_value(item, conversion.ty, source)?,
                | ConversionKind::TransparentUnion =>
                    self.transparent_union(item, conversion.ty, source)?,
            };
        }
        self.plain_arm = false;
        // A plain constant arm of a conditional without an excess arm is
        // rounded, as GCC folds its conversion to the result type.
        if arm == Some(false) && self.widened_constant(item) {
            item = self.settle(item);
        }
        self.operands.push(item);
        Ok(())
    }

    /// A union of type `union` whose member at offset zero, of the type of
    /// `item`, holds the value of `item`: a GNU transparent union argument.
    /// Every member of a union starts at its beginning (§6.7.2.1p14, p. 103;
    /// PDF p. 115), and semantic analysis selected the member.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    fn transparent_union(
        &mut self,
        item: Item,
        union: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let layout =
            types::layout(&self.unit.sema.types, union).map_err(|kind| at(kind, source))?;
        let address = self.fresh_object(layout.size, types::align(layout), source)?;
        let member = Item {
            operand: Operand::Place(self.union_member_place(union, item.ty, address)),
            ty:      item.ty,
        };
        _ = self.write(member, item, source)?;
        Ok(Item {
            operand: Operand::Aggregate(address),
            ty:      union,
        })
    }

    /// Converts a value to type `to` as by assignment (§6.3.1.2-§6.3.1.4,
    /// §6.3.2.3): integers are sign- or zero-extended from their own
    /// signedness or truncated, `_Bool` compares with zero, and integers and
    /// pointers convert to each other through `i64`, and floating types convert
    /// to integers by truncation and among themselves by widening or rounding.
    /// C99: §6.3.1.2-§6.3.1.5, pp. 43-44; PDF pp. 55-56; §6.3.2.3, pp. 47-48;
    /// PDF pp. 59-60.
    pub(super) fn convert_value(
        &mut self,
        item: Item,
        to: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let target = self.repr(to, source)?;
        // GNU: a hardbool value converts through its truth (`hardbool.rs`).
        let hardbool_from = self.hardbool(item.ty).is_some();
        if hardbool_from
            && self.unit.sema.types.non_atomic(item.ty).index
                == self.unit.sema.types.non_atomic(to).index
            && matches!(item.operand, Operand::Value(_))
        {
            return Ok(Item { ty: to, ..item });
        }
        if hardbool_from && !matches!(item.operand, Operand::Truth(_)) {
            return self.convert_from_hardbool(item, None, to, source);
        }
        if self.hardbool(to).is_some() {
            return self.convert_to_hardbool(item, to, source);
        }
        if let Some(widened) = self.widen_plain(item, to) {
            return Ok(widened);
        }
        // GCC rounds a widened value converted to `_Complex _Float16` as an
        // arm of a `?:` neither of whose arms keeps excess precision; a cast
        // leaves it.
        let item = if self.complex_half(to) && self.widened(item) && self.plain_arm {
            self.settle(item)
        } else {
            item
        };
        // A `_Complex _Float16` excess converts to its own type unrounded,
        // and for GCC to any other type from its `float` value.
        if self.complex_excess(item).is_some() {
            if self.complex_half(to) {
                return Ok(Item { ty: to, ..item });
            }
            if self.half_in_float() {
                return self.convert_complex(item, to, source);
            }
        }
        let item = match (item.operand, target) {
            // An excess converts to its own type, or for GCC to the other
            // half type, without rounding.
            | (Operand::Excess(value), _)
                if self.half(to).is_some()
                    && (self.half_in_float() || self.half(to) == self.half(item.ty)) =>
            {
                // GCC's conversion to the other half type quiets a constant
                // signaling NaN.
                let operand = if self.half(to) == self.half(item.ty) {
                    item.operand
                } else {
                    Operand::Excess(self.quieted_excess(value))
                };
                return Ok(Item { operand, ty: to });
            },
            | (Operand::Excess(_), _) if self.half_in_float() =>
                return self.convert_excess(item, to, target, source),
            // A half vector's excess converts to a vector of the same lanes
            // unrounded, as a scalar's does to its own type.
            | (Operand::VectorExcess(_), _) if self.same_lanes(item.ty, to) =>
                return Ok(Item { ty: to, ..item }),
            | _ => self.settle(item),
        };
        if self.decimal(to).is_some() || self.decimal(item.ty).is_some() {
            return self.convert_decimal(item, to, target, source);
        }
        if self.wide_bit_int(to).is_some() || self.wide_bit_int(item.ty).is_some() {
            return self.wide_convert(item, to, source);
        }
        // Vectors of one size convert to each other by their bits.
        if self.vector(to).is_some() || self.vector(item.ty).is_some() {
            return self.vector_cast(item, to, source);
        }
        let types = &self.unit.sema.types;
        if matches!(target, Repr::Complex { .. })
            || matches!(repr(types, item.ty), Ok(Repr::Complex { .. }))
        {
            return self.convert_complex(item, to, source);
        }
        if matches!(item.operand, Operand::Value(_)) && repr(types, item.ty) == Ok(target) {
            return Ok(Item { ty: to, ..item });
        }
        let operand = match (item.operand, target) {
            | (_, Repr::Void) => Operand::Void,
            | (Operand::Aggregate(_), Repr::Aggregate) => item.operand,
            | (Operand::Value(_) | Operand::Truth(_), Repr::Bool) => {
                let truth = self.truth(item, source)?;
                Operand::Value(self.extend(truth, false, Type::I8))
            },
            | (Operand::Truth(truth), Repr::Int { ty, .. }) =>
                Operand::Value(self.extend(truth, false, ty)),
            | (Operand::Value(value), Repr::Int { ty, signed, width }) => {
                let from = repr(types, item.ty).map_err(|kind| at(kind, source))?;
                let constant = match from {
                    | Repr::Float { ty: floating } => self
                        .gcc_floating_constant(value)
                        .map(|bits| (bits, floating)),
                    | _ => None,
                };
                if let Some((bits, floating)) = constant
                    && let Some(saturated) =
                        self.saturated_constant(bits, floating, ty, u32::from(width), signed)
                {
                    self.note_floating_conversion(saturated, bits, floating);
                    return Ok(Item {
                        operand: Operand::Value(saturated),
                        ty:      to,
                    });
                }
                // A narrow bit-precise destination keeps the low bits of
                // its width, extended again (§6.3.1.3).
                let converted = match from {
                    | Repr::Pointer => self.convert(Opcode::Ptrtoint, ty, value),
                    // A 16-bit floating value widens exactly first.
                    | Repr::Float { ty: half } if half.half_format().is_some() => {
                        let wide = self.widen_half(value);
                        let opcode = if signed {
                            Opcode::Fptosi
                        } else {
                            Opcode::Fptoui
                        };
                        self.convert(opcode, ty, wide)
                    },
                    // A floating value truncates toward zero (§6.3.1.4p1).
                    | Repr::Float { .. } => {
                        self.check_float_cast(value, item.ty, to, (ty.bits(), signed), source);
                        let opcode = if signed {
                            Opcode::Fptosi
                        } else {
                            Opcode::Fptoui
                        };
                        self.convert(opcode, ty, value)
                    },
                    | _ => self.extend(value, from.signed(), ty),
                };
                let converted = self.normalize(converted, target);
                if let Some((bits, floating)) = constant {
                    self.note_floating_conversion(converted, bits, floating);
                }
                Operand::Value(converted)
            },
            // A 16-bit type takes the truth value through `float`.
            | (Operand::Truth(truth), Repr::Float { ty }) if ty.half_format().is_some() => {
                let single = self.convert(Opcode::Uitofp, Type::F32, truth);
                Operand::Value(self.round_single(single, ty))
            },
            | (Operand::Truth(truth), Repr::Float { ty }) =>
                Operand::Value(self.convert(Opcode::Uitofp, ty, truth)),
            | (Operand::Value(value), Repr::Float { ty }) => {
                let from = repr(types, item.ty).map_err(|kind| at(kind, source))?;
                Operand::Value(self.float_from(value, from, ty, source)?)
            },
            | (Operand::Truth(_) | Operand::Value(_), Repr::Pointer) => {
                let from = repr(types, item.ty).map_err(|kind| at(kind, source))?;
                let value = self.value(item, source)?;
                Operand::Value(match from {
                    | Repr::Pointer => value,
                    | Repr::Float { .. } =>
                        return Err(LoweringError::missing(
                            "a floating value converts to a pointer",
                            source,
                        )),
                    | _ => self.int_to_pointer(value, from.signed()),
                })
            },
            | _ =>
                return Err(LoweringError::missing(
                    "a conversion has no lowering",
                    source,
                )),
        };
        Ok(Item { operand, ty: to })
    }

    /// A value of representation `from` converted to the floating type `to`:
    /// an integer converts exactly where it can and otherwise rounds to
    /// nearest (`sitofp`, `uitofp`), and a floating type widens (`fpext`) or
    /// narrows (`fptrunc`). An integer constant folds.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56; §6.3.1.5 paragraph
    /// 1, p. 44; PDF p. 56.
    pub(super) fn float_from(
        &mut self,
        value: Value,
        from: Repr,
        to: Type,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        Ok(match from {
            | Repr::Float { ty } if ty == to => value,
            // A `bf16` widens to anything but `f32`, and one 16-bit format
            // converts to the other, through `f32`, which holds both exactly.
            | Repr::Float { ty }
                if ty.half_format().is_some()
                    && to != Type::F32
                    && (ty == Type::BF16 || to.half_format().is_some()) =>
            {
                let single = self.widen_half(value);
                self.float_from(single, Repr::Float { ty: Type::F32 }, to, source)?
            },
            // Under GCC's rules a constant converts to another format as a
            // constant, exactly or rounded to nearest even, an infinity or
            // a NaN included, so that GCC's fold of its conversion to an
            // integer applies to it (`saturation.rs`).
            | Repr::Float { ty }
                if let Some(bits) = self.gcc_floating_constant(value)
                    && let Some(converted) = super::saturation::convert_constant(
                        bits,
                        ty,
                        to,
                        self.unit.context.configuration.signaling_nans(),
                    )
                    && (!self.unit.module.dynamic_rounding()
                        || super::saturation::convert_constant(converted, to, ty, true)
                            == Some(bits)) =>
                self.fconst(to, converted),
            | Repr::Float { ty } if ty.bits() < to.bits() => self.convert(Opcode::Fpext, to, value),
            | Repr::Float { .. } => self.convert(Opcode::Fptrunc, to, value),
            | Repr::Int { .. } | Repr::Bool => {
                let signed = from.signed();
                let ty = self.draft.value_type(value);
                // A constant rounds once from its exact value, as GCC and
                // Clang fold it; an unsigned `i128` from its magnitude.
                // Where the rounding mode may change, only an exact one folds
                // (C99 §F.7.3p1): another rounds at run time, in the mode
                // the program set, and raises "inexact" then.
                if let Some(constant) = self.draft.constant(value) {
                    let exact = self.cast_constant(constant, ty, signed, Type::I128);
                    let unsigned = !signed && ty == Type::I128;
                    let magnitude = if unsigned || exact >= 0 {
                        exact.cast_unsigned()
                    } else {
                        exact.unsigned_abs()
                    };
                    let bits = if unsigned {
                        floats::from_unsigned(exact.cast_unsigned(), to)
                    } else {
                        floats::from_integer(exact, to)
                    };
                    if let Some(bits) = bits
                        && (!self.unit.module.dynamic_rounding()
                            || floats::integer_is_exact(magnitude, to))
                    {
                        return Ok(self.fconst(to, bits));
                    }
                }
                let opcode = if signed {
                    Opcode::Sitofp
                } else {
                    Opcode::Uitofp
                };
                // An integer becomes a `_Float16` through `float`, exactly
                // where binary16 is finite and otherwise as an infinity
                // either way, as GCC and Clang convert it.
                if to == Type::F16 {
                    let single = self.convert(opcode, Type::F32, value);
                    return Ok(self.convert(Opcode::Fptrunc, Type::F16, single));
                }
                if to == Type::BF16 {
                    return Ok(self.integer_to_bfloat(opcode, value, ty));
                }
                self.convert(opcode, to, value)
            },
            | _ =>
                return Err(LoweringError::missing(
                    "a conversion to a floating type has no lowering",
                    source,
                )),
        })
    }

    /// An integer of type `ty` converted to `bf16` as the claimed compiler
    /// converts it. Clang converts to `float` and rounds that, as LLVM
    /// lowers the conversion, so a wide integer rounds twice. GCC rounds
    /// once: through `double` or the x87 format, which hold the integer
    /// exactly, and an `i128` through `__floattibf`.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56.
    fn integer_to_bfloat(&mut self, opcode: Opcode, value: Value, ty: Type) -> Value {
        let through = if !self.half_in_float() {
            Type::F32
        } else if ty.bits() <= 32 {
            Type::F64
        } else if ty == Type::I64 {
            Type::F80
        } else {
            return self.convert(opcode, Type::BF16, value);
        };
        let wide = self.convert(opcode, through, value);
        self.convert(Opcode::Fptrunc, Type::BF16, wide)
    }

    /// The IR value of a scalar operand, materializing a comparison's `i1`
    /// as its `int` type.
    pub(super) fn value(
        &mut self,
        item: Item,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        match item.operand {
            | Operand::Value(value) => Ok(value),
            | Operand::Truth(truth) => {
                let ty = self.value_type(item.ty, source)?;
                Ok(self.extend(truth, false, ty))
            },
            | _ => Err(LoweringError::missing("an operand has no value", source)),
        }
    }

    /// Whether a scalar operand is nonzero, as an `i1`. A null pointer is
    /// zero.
    /// C99: §6.3.1.2 paragraph 1, p. 43; PDF p. 55; §6.5.3.3 paragraph 5,
    /// p. 79; PDF p. 91.
    pub(super) fn truth(
        &mut self,
        item: Item,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        if let Some(format) = self.decimal(item.ty)
            && let Operand::Value(value) = item.operand
        {
            return self.decimal_truth(value, format, source);
        }
        // GNU: a hardbool pattern is true when it is the true one, and
        // checked (`hardbool.rs`).
        if self.hardbool(item.ty).is_some()
            && let Operand::Value(_) = item.operand
            && let Operand::Truth(truth) = self.hardbool_truth(item, None, source)?.operand
        {
            return Ok(truth);
        }
        let value = match item.operand {
            | Operand::Truth(truth) => return Ok(truth),
            | Operand::Complex(id) => {
                let [mut real, mut imag] = self.complex_values[id as usize];
                let ty = self.draft.value_type(real);
                if !ty.is_float() {
                    let zero = self.iconst(ty, 0);
                    let a = self.icmp(IntCC::Ne, real, zero);
                    let b = self.icmp(IntCC::Ne, imag, zero);
                    return Ok(self.binary_inst(Opcode::Or, InstFlags::empty(), a, b));
                }
                if self.draft.value_type(real).half_format().is_some() {
                    real = self.widen_half(real);
                    imag = self.widen_half(imag);
                }
                let zero = self.fconst(self.draft.value_type(real), 0);
                let a = self.fcmp(FloatCC::Une, real, zero);
                let b = self.fcmp(FloatCC::Une, imag, zero);
                return Ok(self.binary_inst(Opcode::Or, InstFlags::empty(), a, b));
            },
            | Operand::Value(value) if self.draft.value_type(value).half_format().is_some() =>
                self.widen_half(value),
            | Operand::Excess(value) | Operand::Value(value) => value,
            | Operand::Aggregate(address) | Operand::Place(Place::Memory(address))
                if self.wide_bit_int(item.ty).is_some() =>
            {
                let truth = self.wide_truth(address, item.ty, source)?;
                self.release_wide(item);
                return Ok(truth);
            },
            | _ => return Err(LoweringError::missing("a condition has no value", source)),
        };
        let ty = self.draft.value_type(value);
        if ty.is_float() {
            // A NaN is nonzero: `une` is true when either operand is unordered.
            // C99: §6.3.1.2 paragraph 1, p. 43; PDF p. 55.
            let zero = self.fconst(ty, 0);
            return Ok(self.fcmp(FloatCC::Une, value, zero));
        }
        if let Some(constant) = self.draft.constant(value) {
            let nonzero = (constant as u128) & ty.mask() != 0;
            return Ok(self.iconst(Type::I1, i128::from(nonzero)));
        }
        let zero = if ty == Type::Ptr {
            self.nullary(Opcode::Null)
        } else {
            self.iconst(ty, 0)
        };
        Ok(self.icmp(IntCC::Ne, value, zero))
    }

    /// What remains of `expression` once semantic analysis elided one of its
    /// operands: every consumer of an operator whose operand is elided goes
    /// through here, so lowering never reaches code whose references
    /// reachability dropped. A folded `?:` keeps only its live arm, and a
    /// folded `&&` or `||` only its short-circuit value; the condition, whose
    /// fold has no side effects, is not evaluated (Clang
    /// `ConstantFoldsToSimpleInteger`). The common operand of a GNU `x ?: y`
    /// is evaluated even then. C99: §6.5.13p3-4, §6.5.14p3-4, pp. 89-90;
    /// PDF pp. 101-102; §6.5.15p4, p. 90; PDF p. 102.
    pub(super) fn folded(
        &self,
        expression: &'tu Expression<'tu>,
    ) -> Result<Option<Folded<'tu>>, LoweringError> {
        use ExpressionType as E;
        if let Some(operand) = self.unit.sema.branch_operand(expression) {
            return Ok(Some(Folded::Live(operand)));
        }
        Ok(match expression.kind {
            | E::Conditional(c) if self.info(c.then_expression)?.elided =>
                Some(Folded::Live(c.else_expression)),
            | E::Conditional(c) if self.info(c.else_expression)?.elided =>
                Some(Folded::Live(c.then_expression)),
            | E::OmittedConditional(c) if self.info(c.else_expression)?.elided =>
                Some(Folded::Live(c.condition_expression)),
            | E::Binary {
                operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
                right_expression,
                ..
            } if self.info(right_expression)?.elided =>
                Some(Folded::Truth(operator == BinaryOperator::LogicalOr)),
            | _ => None,
        })
    }

    /// Evaluates a condition, branching straight on `&&`, `||` and `!`
    /// without materializing their `int` results.
    /// C99: §6.5.13-§6.5.14, pp. 89-90; PDF pp. 101-102.
    pub(super) fn condition(
        &mut self,
        expression: &'tu Expression<'tu>,
        then: Block,
        otherwise: Block,
    ) -> Result<(), LoweringError> {
        let info = self.info(expression)?;
        debug_assert!(
            !info.elided,
            "lowering reached a condition semantic analysis elided"
        );
        if let Some(operand) = self.unit.sema.branch_operand(expression) {
            self.tasks.push(Task::Condition {
                expression: operand,
                then,
                otherwise,
            });
            return Ok(());
        }
        let folded = info.integer.is_some();
        if self.conversions(expression).is_empty() && !folded {
            match self.folded(expression)? {
                | Some(Folded::Live(operand)) => {
                    self.tasks.push(Task::Condition {
                        expression: operand,
                        then,
                        otherwise,
                    });
                    return Ok(());
                },
                | Some(Folded::Truth(truth)) => {
                    self.draft.jump(if truth { then } else { otherwise }, &[]);
                    return Ok(());
                },
                | None => {},
            }
            match expression.kind {
                | ExpressionType::Parenthesized { expression: inner }
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression: inner,
                } => {
                    self.tasks.push(Task::Condition {
                        expression: inner,
                        then,
                        otherwise,
                    });
                    return Ok(());
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::LogicalNot,
                    operand_expression,
                } => {
                    self.tasks.push(Task::Condition {
                        expression: operand_expression,
                        then:       otherwise,
                        otherwise:  then,
                    });
                    return Ok(());
                },
                | ExpressionType::Binary {
                    operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
                    left_expression,
                    right_expression,
                } => {
                    let middle = self.draft.create_block(&[]);
                    self.tasks.push(Task::Condition {
                        expression: right_expression,
                        then,
                        otherwise,
                    });
                    self.tasks.push(Task::Enter {
                        block: middle,
                        seal:  true,
                    });
                    let (then, otherwise) = if operator == BinaryOperator::LogicalAnd {
                        (middle, otherwise)
                    } else {
                        (then, middle)
                    };
                    self.tasks.push(Task::Condition {
                        expression: left_expression,
                        then,
                        otherwise,
                    });
                    return Ok(());
                },
                | ExpressionType::Conditional(c)
                    if !self.info(c.then_expression)?.elided
                        && !self.info(c.else_expression)?.elided =>
                {
                    let yes = self.draft.create_block(&[]);
                    let no = self.draft.create_block(&[]);
                    self.tasks.push(Task::Condition {
                        expression: c.else_expression,
                        then,
                        otherwise,
                    });
                    self.tasks.push(Task::Enter {
                        block: no,
                        seal:  true,
                    });
                    self.tasks.push(Task::Condition {
                        expression: c.then_expression,
                        then,
                        otherwise,
                    });
                    self.tasks.push(Task::Enter {
                        block: yes,
                        seal:  true,
                    });
                    self.tasks.push(Task::Condition {
                        expression: c.condition_expression,
                        then:       yes,
                        otherwise:  no,
                    });
                    return Ok(());
                },
                | _ => {},
            }
        }
        self.tasks.push(Task::Branch { then, otherwise });
        self.tasks.push(Task::Evaluate(expression));
        Ok(())
    }

    /// Pops a scalar and branches on it; a constant condition jumps.
    pub(super) fn branch(&mut self, then: Block, otherwise: Block) -> Result<(), LoweringError> {
        let item = self.pop_truth();
        let truth = self.truth(item, SourceVectors::empty())?;
        match self.draft.constant(truth) {
            | Some(0) => self.draft.jump(otherwise, &[]),
            | Some(_) => self.draft.jump(then, &[]),
            | None => self.draft.brif(truth, then, otherwise),
        }
        Ok(())
    }

    /// After the left operand of `&&` or `||`: a false left operand of `&&`
    /// or a true one of `||` decides the result without the right operand.
    /// C99: §6.5.13 paragraph 4 and §6.5.14 paragraph 4, pp. 89-90;
    /// PDF pp. 101-102.
    pub(super) fn logical(
        &mut self,
        and: bool,
        right: Block,
        merge: Block,
    ) -> Result<(), LoweringError> {
        let item = self.pop_truth();
        let truth = self.truth(item, SourceVectors::empty())?;
        let decided = self.iconst(Type::I1, i128::from(!and));
        let (then, otherwise) = if and {
            (
                self.draft.edge(right, &[]),
                self.draft.edge(merge, &[decided]),
            )
        } else {
            (
                self.draft.edge(merge, &[decided]),
                self.draft.edge(right, &[]),
            )
        };
        self.draft
            .terminate(Terminator::Brif(truth, [then, otherwise]));
        self.draft.seal(right);
        self.draft.switch_to(right);
        Ok(())
    }

    /// Passes the operand on top of the stack to `merge`'s parameter, as an
    /// `i1` truth value if `truth`.
    pub(super) fn jump_with_value(
        &mut self,
        merge: Block,
        truth: bool,
    ) -> Result<(), LoweringError> {
        let source = SourceVectors::empty();
        // GCC's `?:` keeps a `_Float16` excess in an `f32` parameter.
        if !truth
            && let &[param] = self.draft.block_params(merge)
            && self.draft.value_type(param) == Type::F32
        {
            let item = self.pop_excess();
            if self.half(item.ty).is_some() {
                let value = self.excess(item, source)?;
                self.draft.jump(merge, &[value]);
                return Ok(());
            }
            self.operands.push(item);
        }
        // And a `_Complex _Float16` excess in a pair of them.
        if !truth
            && self.half_in_float()
            && let &[param, _] = self.draft.block_params(merge)
            && self.draft.value_type(param) == Type::F32
        {
            let item = self.pop_excess();
            if self.complex_half(item.ty) {
                let item = self.single_operand(item, true, source)?;
                let parts = self.complex_parts(item, source)?;
                self.draft.jump(merge, &parts);
                return Ok(());
            }
            self.operands.push(item);
        }
        let item = if truth { self.pop_truth() } else { self.pop() };
        if let Operand::Complex(id) = item.operand
            && !truth
        {
            self.draft.jump(merge, &self.complex_values[id as usize]);
            return Ok(());
        }
        let args = match self.draft.block_params(merge).len() {
            | 0 => None,
            | _ if truth => Some(self.truth(item, source)?),
            | _ => Some(match item.operand {
                | Operand::Aggregate(address) => address,
                | _ => self.value(item, source)?,
            }),
        };
        self.draft.jump(merge, args.as_slice());
        Ok(())
    }

    /// Continues in a merge block, whose parameter is the result.
    pub(super) fn merge(&mut self, merge: Block, ty: TypeId, truth: bool) {
        self.draft.seal(merge);
        self.draft.switch_to(merge);
        if matches!(repr(&self.unit.sema.types, ty), Ok(Repr::Complex { .. })) && !truth {
            let pair = [
                self.draft.block_params(merge)[0],
                self.draft.block_params(merge)[1],
            ];
            let operand = self.complex_pair(pair);
            self.push_item(operand, ty);
            return;
        }
        let operand = match self.draft.block_params(merge).first() {
            | None => Operand::Void,
            | Some(&param) if truth => Operand::Truth(param),
            | Some(&param)
                if self.draft.value_type(param) == Type::Ptr
                    && repr(&self.unit.sema.types, ty) == Ok(Repr::Aggregate) =>
            // Control joins may select storage with different guarantees.
            {
                self.retain_alignment(param, Align::BYTE);
                Operand::Aggregate(param)
            },
            | Some(&param)
                if self.half(ty).is_some() && self.draft.value_type(param) == Type::F32 =>
                Operand::Excess(param),
            | Some(&param) => Operand::Value(param),
        };
        self.push_item(operand, ty);
    }

    /// Schedules the arms of `?:` after its condition branched; only the
    /// selected arm is evaluated.
    /// C99: §6.5.15 paragraph 4, p. 90; PDF p. 102.
    pub(super) fn conditional_arms(
        &mut self,
        conditional: &'tu ConditionalExpression<'tu>,
        then: Block,
        otherwise: Block,
        merge: Block,
        ty: TypeId,
        distribution: Option<u32>,
    ) -> Result<(), LoweringError> {
        // GCC converts both arms to the excess type when either arm is
        // evaluated with excess precision, and otherwise to the result type.
        if self.half_in_float() {
            let excess = self.excess_expression(conditional.then_expression)
                || self.excess_expression(conditional.else_expression);
            for arm in [conditional.then_expression, conditional.else_expression] {
                self.conditional_arms
                    .push((std::ptr::from_ref(arm).addr(), excess));
            }
        }
        self.tasks.push(Task::Merge {
            merge,
            ty,
            truth: false,
        });
        self.tasks.push(Task::JumpWithValue {
            merge,
            truth: false,
        });
        self.arm(conditional.else_expression, distribution)?;
        self.tasks.push(Task::Enter {
            block: otherwise,
            seal:  true,
        });
        self.tasks.push(Task::JumpWithValue {
            merge,
            truth: false,
        });
        self.arm(conditional.then_expression, distribution)?;
        self.tasks.push(Task::Enter {
            block: then,
            seal:  true,
        });
        Ok(())
    }

    /// Schedules an arm of a `?:`, converted as its distribution gives.
    fn arm(
        &mut self,
        arm: &'tu Expression<'tu>,
        distribution: Option<u32>,
    ) -> Result<(), LoweringError> {
        match distribution {
            | Some(index) => self.schedule_arm(arm, index),
            | None => {
                self.tasks.push(Task::Evaluate(arm));
                Ok(())
            },
        }
    }
}

// Operators

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Atomic add/sub compound updates follow the wrapping RMW operations.
    /// Other operators retain their ordinary C arithmetic flags.
    fn atomic_binary(
        &mut self,
        operator: BinaryOperator,
        left: Item,
        right: Item,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let representation = self.repr(ty, source)?;
        if matches!(
            operator,
            BinaryOperator::Addition | BinaryOperator::Subtraction
        ) && matches!(representation, Repr::Int { .. })
        {
            let a = self.value(left, source)?;
            let b = self.value(right, source)?;
            let op = if operator == BinaryOperator::Addition {
                Opcode::Iadd
            } else {
                Opcode::Isub
            };
            // A narrow bit-precise sum wraps at its width.
            let value = self.binary_inst(op, InstFlags::empty(), a, b);
            return Ok(Item {
                operand: Operand::Value(self.normalize(value, representation)),
                ty,
            });
        }
        self.binary(operator, left, right, ty, source)
    }

    /// A binary operator on converted operands, with result type `ty`.
    /// C99: §6.5.5-§6.5.12, pp. 82-88; PDF pp. 94-100.
    pub(super) fn binary(
        &mut self,
        operator: BinaryOperator,
        left: Item,
        right: Item,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        use BinaryOperator as B;
        if self.vector(ty).is_some() || self.vector(left.ty).is_some() {
            return self.vector_binary(operator, left, right, ty, source);
        }
        if self.complex_half(left.ty) || self.complex_half(right.ty) {
            return self.complex_half_binary(operator, left, right, ty, source);
        }
        if self.half(left.ty).is_some()
            && (comparison(operator).is_some() || self.half(ty).is_some())
        {
            return self.half_binary(operator, left, right, ty, source);
        }
        let (left, right) = (self.settle(left), self.settle(right));
        // An operand of more than 128 bits is in memory; a wide right
        // operand comes back as its low bits' value.
        if self.wide_bit_int(left.ty).is_some()
            || self.wide_bit_int(ty).is_some()
            || (self.wide_bit_int(right.ty).is_some()
                && !matches!(right.operand, Operand::Value(_)))
        {
            return self.wide_binary(operator, left, right, ty, source);
        }
        if matches!(left.operand, Operand::Complex(_))
            || matches!(right.operand, Operand::Complex(_))
        {
            return self.complex_binary(operator, left, right, ty, source);
        }
        let left_pointer = self.is_pointer(left.ty);
        let right_pointer = self.is_pointer(right.ty);
        if let Some(cc) = comparison(operator) {
            if let Some(format) = self.decimal(left.ty) {
                let a = self.value(left, source)?;
                let b = self.value(right, source)?;
                let truth = self.decimal_compare(cc, [a, b], format, source)?;
                return Ok(Item {
                    operand: Operand::Truth(truth),
                    ty,
                });
            }
            if matches!(self.repr(left.ty, source)?, Repr::Float { .. }) {
                // C99 Annex F: `!=` is true for a NaN operand; the rest are
                // ordered and false.
                // C99: §6.5.8 paragraph 6, p. 86; PDF p. 98; §F.3 paragraph 1,
                // pp. 445-447; PDF pp. 457-459.
                let a = self.value(left, source)?;
                let b = self.value(right, source)?;
                let truth = self.operator_fcmp(float_comparison(cc), a, b);
                return Ok(Item {
                    operand: Operand::Truth(truth),
                    ty,
                });
            }
            let (a, b, signed) = if left_pointer || right_pointer {
                (
                    self.pointer_operand(left, source)?,
                    self.pointer_operand(right, source)?,
                    false,
                )
            } else {
                let signed = self.repr(left.ty, source)?.signed();
                (
                    self.value(left, source)?,
                    self.value(right, source)?,
                    signed,
                )
            };
            let cc = if signed { cc } else { unsigned(cc) };
            let truth = self.icmp(cc, a, b);
            return Ok(Item {
                operand: Operand::Truth(truth),
                ty,
            });
        }
        match operator {
            | B::Addition | B::Subtraction if left_pointer && right_pointer => {
                // C99 §6.5.6p9: the difference of two pointers into one array
                // is the difference of their subscripts.
                let a = self.value(left, source)?;
                let a = self.convert(Opcode::Ptrtoint, Type::I64, a);
                let b = self.value(right, source)?;
                let b = self.convert(Opcode::Ptrtoint, Type::I64, b);
                let mut difference = self.binary_inst(Opcode::Isub, InstFlags::empty(), a, b);
                if self.static_element_size(left.ty) != Some(1) {
                    let size = self.element_size(left.ty, source)?;
                    difference = self.binary_inst(Opcode::Sdiv, InstFlags::EXACT, difference, size);
                }
                let result_ty = self.value_type(ty, source)?;
                let difference = self.extend(difference, true, result_ty);
                return Ok(Item {
                    operand: Operand::Value(difference),
                    ty,
                });
            },
            | B::Addition | B::Subtraction if left_pointer || right_pointer => {
                let (pointer, index) = if left_pointer {
                    (left, right)
                } else {
                    (right, left)
                };
                let address =
                    self.offset_pointer(pointer, index, operator == B::Subtraction, source)?;
                return Ok(Item {
                    operand: Operand::Value(address),
                    ty,
                });
            },
            | _ => {},
        }
        let representation = self.repr(ty, source)?;
        let signed = representation.signed();
        let a = self.value(left, source)?;
        let mut b = self.value(right, source)?;
        // The shift count before the shift narrows it, for its check.
        let count = b;
        if matches!(representation, Repr::Decimal { .. }) {
            return self.decimal_binary(operator, [a, b], ty, source);
        }
        if matches!(representation, Repr::Float { .. }) {
            let opcode = match operator {
                | B::Multiplication => Opcode::Fmul,
                | B::Addition => Opcode::Fadd,
                | B::Subtraction => Opcode::Fsub,
                | B::Division => Opcode::Fdiv,
                | _ =>
                    return Err(LoweringError::missing(
                        "a floating operator has no lowering",
                        source,
                    )),
            };
            let value = self.binary_inst(opcode, InstFlags::empty(), a, b);
            return Ok(Item {
                operand: Operand::Value(value),
                ty,
            });
        }
        let wrap = if signed {
            self.signed_wrap()
        } else {
            InstFlags::empty()
        };
        let (opcode, flags) = match operator {
            | B::Multiplication => (Opcode::Imul, wrap),
            | B::Addition => (Opcode::Iadd, wrap),
            | B::Subtraction => (Opcode::Isub, wrap),
            | B::Division if signed => (Opcode::Sdiv, InstFlags::empty()),
            | B::Division => (Opcode::Udiv, InstFlags::empty()),
            | B::Modulo if signed => (Opcode::Srem, InstFlags::empty()),
            | B::Modulo => (Opcode::Urem, InstFlags::empty()),
            | B::BitwiseAnd => (Opcode::And, InstFlags::empty()),
            | B::BitwiseOr => (Opcode::Or, InstFlags::empty()),
            | B::BitwiseXor => (Opcode::Xor, InstFlags::empty()),
            | B::LeftShift | B::RightShift => {
                // Each shift operand is promoted on its own (§6.5.7p3), so
                // the count takes the shifted value's width.
                let count_signed = self.repr(right.ty, source)?.signed();
                b = self.extend(b, count_signed, self.draft.value_type(a));
                match operator {
                    // C99 §6.5.7p4 leaves a signed left shift that overflows
                    // undefined, but GCC documents that it does not use that
                    // latitude ("Integers implementation") and Clang emits a
                    // plain shift too: code such as `addr <<= 8` relies on the
                    // bits shifting into the sign. Only the count is bounded.
                    | B::LeftShift => (Opcode::Shl, InstFlags::empty()),
                    | _ if signed => (Opcode::Ashr, InstFlags::empty()),
                    | _ => (Opcode::Lshr, InstFlags::empty()),
                }
            },
            | _ =>
                return Err(LoweringError::missing(
                    "a binary operator has no lowering",
                    source,
                )),
        };
        match operator {
            | B::Division | B::Modulo => self.check_division([a, b], ty, signed, source),
            | B::LeftShift | B::RightShift => self.check_shift(
                operator == B::LeftShift,
                a,
                [count, b],
                ty,
                right.ty,
                signed,
                source,
            ),
            | _ => {},
        }
        let value = self.binary_inst(opcode, flags, a, b);
        if signed {
            self.trap_on_overflow(opcode, representation, [a, b], value);
            self.check_signed_overflow(opcode, representation, [a, b], value, ty, false, source);
        }
        // A narrow bit-precise result is extended again where the operation
        // can reach the bits above its width; the others keep extended
        // operands extended.
        let value = if matches!(operator, B::Multiplication | B::Addition | B::Subtraction)
            || operator == B::LeftShift
        {
            self.normalize(value, representation)
        } else {
            value
        };
        Ok(Item {
            operand: Operand::Value(value),
            ty,
        })
    }

    /// A unary operator on the operand(s) on the stack.
    /// C99: §6.5.3, pp. 78-80; PDF pp. 90-92; §6.5.2.4, p. 75; PDF p. 87.
    fn unary(
        &mut self,
        operator: UnaryOperator,
        info: &ExpressionInfo<'tu>,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        use UnaryOperator as U;
        // GCC's `+` and `-` are exact: a plain operand's result is plain,
        // widened rather than excess.
        if matches!(operator, U::Plus | U::Minus) && self.complex_half(info.ty) {
            let operand = self.pop_excess();
            let plain = self.plain_half(operand);
            let operand = self.single_operand(operand, true, source)?;
            let mut pair = self.complex_parts(operand, source)?;
            if operator == U::Minus {
                pair = pair.map(|part| self.convert(Opcode::Fneg, Type::F32, part));
            }
            if plain {
                self.widened.push(pair[0]);
            }
            let result = self.complex_pair(pair);
            self.push_item(result, info.ty);
            return Ok(());
        }
        // GCC's `__real__` and `__imag__` read a `_Complex _Float16` excess
        // (C99 §6.2.5p13 and GCC "Complex Numbers").
        if matches!(operator, U::Real | U::Imag) && self.half_in_float() {
            let operand = self.pop_excess();
            if let Some(parts) = self.complex_excess(operand) {
                let part = parts[usize::from(operator == U::Imag)];
                self.push_item(Operand::Excess(part), info.ty);
                return Ok(());
            }
            // And `__real__` of a real excess is that excess.
            if operator == U::Real
                && let Operand::Excess(value) = operand.operand
            {
                self.push_item(Operand::Excess(value), info.ty);
                return Ok(());
            }
            self.operands.push(operand);
        }
        if matches!(operator, U::Plus | U::Minus) && self.half(info.ty).is_some() {
            let operand = self.pop_excess();
            let plain = self.plain_half(operand);
            let value = self.excess(operand, source)?;
            let result = if operator == U::Minus {
                self.convert(Opcode::Fneg, Type::F32, value)
            } else {
                value
            };
            if plain {
                self.widened.push(result);
            }
            self.push_item(Operand::Excess(result), info.ty);
            return Ok(());
        }
        if matches!(operator, U::Plus | U::Minus) && self.excess_vector(info.ty) {
            let operand = self.pop_excess();
            let result = self.excess_unary(operator, operand, info.ty, source)?;
            self.operands.push(result);
            return Ok(());
        }
        let operand = if operator == U::LogicalNot {
            self.pop_truth()
        } else {
            self.pop()
        };
        if matches!(operator, U::Plus | U::Minus | U::BitwiseNot) && self.vector(info.ty).is_some()
        {
            let result = self.vector_unary(operator, operand, info.ty, source)?;
            self.operands.push(result);
            return Ok(());
        }
        if matches!(operator, U::Minus | U::BitwiseNot) && self.wide_bit_int(info.ty).is_some() {
            let result = self.wide_unary(operator, operand, info.ty, source)?;
            self.operands.push(result);
            return Ok(());
        }
        let result = match operator {
            | U::AddressOf => match operand.operand {
                // GCC: `&*p`, and a part of a reverse complex scalar, whose
                // address semantic analysis allows.
                | Operand::Place(Place::Memory(address) | Place::Reversed(address)) =>
                    Operand::Value(self.hint_subobject(info.expression, address)),
                | Operand::Place(Place::ReversedPart { whole, imaginary }) => Operand::Value(
                    self.reversed_part_address(whole, imaginary, operand.ty, source)?,
                ),
                | Operand::Place(Place::Function(func)) =>
                    Operand::Value(self.nested_address(func, source)?),
                // Semantic analysis rejects the address of a register
                // variable it knows; a global one's declaration may
                // follow the expression.
                | Operand::Place(Place::Register(_) | Place::StackPointer) =>
                    return Err(LoweringError::unsupported(
                        Construct::RegisterVariableAddress,
                        source,
                    )),
                | _ =>
                    return Err(LoweringError::missing(
                        "an address operand is not in memory",
                        source,
                    )),
            },
            | U::Indirection => {
                let address = self.value(operand, source)?;
                // GCC folds `*(s.a + 1)` to the element `s.a[1]` of a
                // reverse array.
                if info.reverse_storage.reverse_scalar() {
                    Operand::Place(Place::Reversed(address))
                } else {
                    Operand::Place(Place::Memory(address))
                }
            },
            | U::Plus | U::Extension => operand.operand,
            | U::Minus if matches!(operand.operand, Operand::Complex(_)) => {
                let part = self.part_repr(info.ty, source)?;
                let [real, imag] = self.complex_parts(operand, source)?;
                let pair = [
                    self.negate_checked_part(real, part),
                    self.negate_checked_part(imag, part),
                ];
                self.complex_pair(pair)
            },
            // GNU: `~` of a complex value is its conjugate (GCC manual,
            // "Complex Numbers").
            | U::BitwiseNot if matches!(operand.operand, Operand::Complex(_)) => {
                let part = self.part_repr(info.ty, source)?;
                let [real, imag] = self.complex_parts(operand, source)?;
                let pair = [real, self.negate_checked_part(imag, part)];
                self.complex_pair(pair)
            },
            | U::Minus => {
                let decimal = self.decimal(operand.ty).is_some();
                let value = self.value(operand, source)?;
                let ty = self.draft.value_type(value);
                if decimal {
                    let negated = self.decimal_negate(value);
                    self.push_item(Operand::Value(negated), info.ty);
                    return Ok(());
                }
                if ty.is_float() {
                    let negated = self.convert(Opcode::Fneg, ty, value);
                    self.push_item(Operand::Value(negated), info.ty);
                    return Ok(());
                }
                let zero = self.iconst(ty, 0);
                let representation = self.repr(info.ty, source)?;
                let flags = if representation.signed() {
                    self.signed_wrap()
                } else {
                    InstFlags::empty()
                };
                let negated = self.binary_inst(Opcode::Isub, flags, zero, value);
                if representation.signed() {
                    self.trap_on_overflow(Opcode::Isub, representation, [zero, value], negated);
                    self.check_signed_overflow(
                        Opcode::Isub,
                        representation,
                        [zero, value],
                        negated,
                        info.ty,
                        true,
                        source,
                    );
                }
                Operand::Value(self.normalize(negated, representation))
            },
            | U::BitwiseNot => {
                let value = self.value(operand, source)?;
                let ty = self.draft.value_type(value);
                let ones = self.iconst(ty, -1);
                let inverted = self.binary_inst(Opcode::Xor, InstFlags::empty(), value, ones);
                let representation = self.repr(info.ty, source)?;
                Operand::Value(self.normalize(inverted, representation))
            },
            | U::LogicalNot => match operand.operand {
                | Operand::Value(value)
                    if self.draft.value_type(value).is_float()
                        && self.decimal(operand.ty).is_none() =>
                {
                    let value = if self.draft.value_type(value).half_format().is_some() {
                        self.widen_half(value)
                    } else {
                        value
                    };
                    let ty = self.draft.value_type(value);
                    let zero = self.fconst(ty, 0);
                    Operand::Truth(self.fcmp(FloatCC::Oeq, value, zero))
                },
                // A decimal carrier is no integer: its zero test calls
                // libgcc through `truth` below.
                | Operand::Value(value)
                    if self.draft.constant(value).is_none()
                        && self.decimal(operand.ty).is_none() =>
                {
                    let ty = self.draft.value_type(value);
                    let zero = if ty == Type::Ptr {
                        self.nullary(Opcode::Null)
                    } else {
                        self.iconst(ty, 0)
                    };
                    Operand::Truth(self.icmp(IntCC::Eq, value, zero))
                },
                | _ => {
                    let truth = self.truth(operand, source)?;
                    let one = self.iconst(Type::I1, 1);
                    Operand::Truth(self.binary_inst(Opcode::Xor, InstFlags::empty(), truth, one))
                },
            },
            | U::PreIncrement | U::PreDecrement | U::PostIncrement | U::PostDecrement => {
                let place = self.pop();
                let increment = matches!(operator, U::PreIncrement | U::PostIncrement);
                if matches!(self.unit.sema.types.kind(place.ty), TypeKind::Atomic(_)) {
                    let (old, stored) =
                        self.atomic_update(place, operand, source, |this, old| {
                            this.step_value(old, increment, true, source)
                        })?;
                    let result = if matches!(operator, U::PreIncrement | U::PreDecrement) {
                        stored
                    } else {
                        old
                    };
                    self.push_item(result.operand, info.ty);
                    return Ok(());
                }
                // A wide operand's value is its object, which the store
                // replaces; a postfix operator yields a copy.
                let operand = if self.wide_bit_int(operand.ty).is_some()
                    && matches!(operator, U::PostIncrement | U::PostDecrement)
                {
                    self.wide_snapshot(operand, source)?
                } else if self.vector(operand.ty).is_some()
                    && matches!(operator, U::PostIncrement | U::PostDecrement)
                {
                    self.vector_snapshot(operand, source)?
                } else {
                    operand
                };
                let updated = self.step_value(operand, increment, false, source)?;
                if let Some(expression) = self.ub.site {
                    self.check_write(expression, None, place);
                }
                let stored = self.write(place, updated, source)?;
                if matches!(operator, U::PreIncrement | U::PreDecrement) {
                    stored.operand
                } else {
                    operand.operand
                }
            },
            | U::Real | U::Imag =>
                self.complex_component(operand, info.ty, operator == U::Imag, source)?,
        };
        self.push_item(result, info.ty);
        Ok(())
    }

    /// The value one more or one less than `item`, as `++` and `--` compute
    /// it: `_Bool` saturates, pointers step by an element, and narrow
    /// integers wrap as the conversion back from `int` does here.
    /// C99: §6.5.2.4 paragraph 2, p. 75; PDF p. 87; §6.5.3.1 paragraph 2,
    /// p. 78; PDF p. 90.
    fn step_value(
        &mut self,
        item: Item,
        increment: bool,
        atomic: bool,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        if self.wide_bit_int(item.ty).is_some() {
            return self.wide_step(item, increment, source);
        }
        if self.vector(item.ty).is_some() {
            return self.vector_step(item, increment, source);
        }
        // A complex operand steps its real part; the imaginary part, the
        // sign of a zero included, is kept, as GCC and Clang compute it.
        // C2y: WG14 N3259; GNU extension: GCC manual, "Complex Numbers".
        if let Repr::Complex { component } = self.repr(item.ty, source)? {
            let [real, imaginary] = self.complex_parts(item, source)?;
            let real = if component.is_float() {
                let wide = component.half_format().map_or(component, |_| Type::F32);
                let widened = if wide == component {
                    real
                } else {
                    self.widen_half(real)
                };
                let bits = floats::from_integer(1, wide)
                    .ok_or_else(|| LoweringError::missing("a floating type has no one", source))?;
                let one = self.fconst(wide, bits);
                let opcode = if increment {
                    Opcode::Fadd
                } else {
                    Opcode::Fsub
                };
                let stepped = self.binary_inst(opcode, InstFlags::empty(), widened, one);
                if wide == component {
                    stepped
                } else {
                    self.convert(Opcode::Fptrunc, component, stepped)
                }
            } else {
                // A complex integer's parts wrap, as GCC computes them.
                let one = self.iconst(component, 1);
                let opcode = if increment {
                    Opcode::Iadd
                } else {
                    Opcode::Isub
                };
                self.binary_inst(opcode, InstFlags::empty(), real, one)
            };
            return Ok(Item {
                operand: self.complex_pair([real, imaginary]),
                ty:      item.ty,
            });
        }
        let value = self.value(item, source)?;
        let operand = match self.repr(item.ty, source)? {
            | Repr::Decimal { .. } =>
                Operand::Value(self.decimal_step(value, item.ty, increment, source)?),
            | Repr::Bool if increment => Operand::Value(self.iconst(Type::I8, 1)),
            | Repr::Bool => {
                let one = self.iconst(Type::I8, 1);
                Operand::Value(self.binary_inst(Opcode::Xor, InstFlags::empty(), value, one))
            },
            | Repr::Pointer => {
                let offset = if let Some(size) = self.static_element_size(item.ty) {
                    self.iconst(
                        Type::I64,
                        if increment {
                            i128::from(size)
                        } else {
                            -i128::from(size)
                        },
                    )
                } else {
                    let size = self.element_size(item.ty, source)?;
                    if increment {
                        size
                    } else {
                        let zero = self.iconst(Type::I64, 0);
                        self.binary_inst(Opcode::Isub, InstFlags::empty(), zero, size)
                    }
                };
                self.check_pointer_overflow(value, offset, None, source);
                Operand::Value(self.ptr_add(value, offset))
            },
            // A 16-bit floating type steps in `float` and rounds once.
            | Repr::Float { ty } if ty.half_format().is_some() => {
                let wide = self.widen_half(value);
                let one = self.fconst(Type::F32, u128::from(1.0_f32.to_bits()));
                let opcode = if increment {
                    Opcode::Fadd
                } else {
                    Opcode::Fsub
                };
                let stepped = self.binary_inst(opcode, InstFlags::empty(), wide, one);
                Operand::Value(self.convert(Opcode::Fptrunc, ty, stepped))
            },
            | Repr::Float { ty } => {
                let bits = floats::from_integer(1, ty)
                    .ok_or_else(|| LoweringError::missing("a floating type has no one", source))?;
                let one = self.fconst(ty, bits);
                let opcode = if increment {
                    Opcode::Fadd
                } else {
                    Opcode::Fsub
                };
                Operand::Value(self.binary_inst(opcode, InstFlags::empty(), value, one))
            },
            | representation @ Repr::Int { ty, signed, width } => {
                let one = self.iconst(ty, 1);
                // Types narrower than int are promoted (§6.3.1.1p2), so their
                // arithmetic cannot overflow; the conversion back wraps. A
                // narrow bit-precise type is not promoted: its IR type holds
                // any step of its values, and its overflow is undefined.
                let overflows = signed
                    && (ty.bits() >= self.int_bits() || u32::from(width) < ty.bits())
                    && !atomic;
                let flags = if overflows {
                    self.signed_wrap()
                } else {
                    InstFlags::empty()
                };
                let opcode = if increment {
                    Opcode::Iadd
                } else {
                    Opcode::Isub
                };
                let stepped = self.binary_inst(opcode, flags, value, one);
                if overflows {
                    self.trap_on_overflow(opcode, representation, [value, one], stepped);
                    self.check_signed_overflow(
                        opcode,
                        representation,
                        [value, one],
                        stepped,
                        item.ty,
                        false,
                        source,
                    );
                }
                Operand::Value(self.normalize(stepped, representation))
            },
            | _ =>
                return Err(LoweringError::missing(
                    "an increment has no lowering",
                    source,
                )),
        };
        Ok(Item {
            operand,
            ty: item.ty,
        })
    }

    /// Snapshots the evaluated argument once, before later arguments can
    /// modify its backing object. The call then consumes this private copy.
    /// C99: §6.5.16p3, p. 91; PDF p. 103; §6.5.2.2p4,p10, pp. 71-72;
    /// PDF pp. 83-84. Argument order is unspecified; lowering chooses left to
    /// right.
    pub(super) fn snapshot_argument(
        &mut self,
        expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let source = expression.source_vectors;
        let item = self.pop();
        let operand = if self.repr(item.ty, source)? == Repr::Aggregate {
            self.copy_argument(item, source)?
        } else {
            item.operand
        };
        self.push_item(operand, item.ty);
        Ok(())
    }

    /// A call, with its arguments (and an indirect callee) on the stack.
    /// Arguments were converted to the parameter types, or promoted for an
    /// unprototyped callee or the variable part of a variadic one. A call
    /// whose signature differs from the declared function's IR signature,
    /// as through an unprototyped declaration, calls its address with the
    /// call site's signature.
    ///
    /// A structure or union argument is copied into a fresh slot whose
    /// address is passed, since the parameter is a new object the callee
    /// may modify (§6.9.1p10). A structure or union result is stored by the
    /// callee into a fresh slot passed first, which becomes the call's
    /// value.
    ///
    /// A last argument `__builtin_va_arg_pack ()` stands for the anonymous
    /// arguments of the copy being lowered, which are on the stack in its
    /// place, and a direct call of a function using the pack calls its
    /// copy for these arguments (`argument_pack.rs`). GNU extension: GCC
    /// manual, "Constructing Calls".
    /// C99: §6.5.2.2 paragraphs 4-7, pp. 71-72; PDF pp. 83-84.
    /// The callee of a direct call from a `target_clones` clone, if it is
    /// not itself multiversioned: the call passes its vectors as the callee
    /// takes them, and [`Unit::check_callee_registers`] refuses only what
    /// the clone's own registers cannot reach, since neither compiler
    /// checks a clone by its own features
    /// ([`Unit::checked_vector_features`]).
    fn clone_direct(&self, direct: Option<usize>) -> Option<usize> {
        direct.filter(|&callee| {
            self.unit.current_clone.is_some()
                && self
                    .record
                    .binding
                    .is_some_and(|caller| self.unit.clone_versions(caller).is_some())
                && self.unit.clone_versions(callee).is_none()
                && crate::abi::Convention::of(self.unit.target) == crate::abi::Convention::SystemV
        })
    }

    /// [`Unit::check_callee_registers`] for a call of `direct`, none through
    /// a pointer, whose first `named` arguments are named.
    fn check_direct_registers(
        &self,
        signature: crate::ir::Signature<'_>,
        direct: Option<usize>,
        named: usize,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let Some(callee) = direct else {
            return Ok(());
        };
        (self.unit)
            .check_callee_registers(signature, named, (self.record.binding, callee))
            .map_err(|kind| at(kind, source))
    }

    /// Whether a call of `direct` (none through a pointer) answers to
    /// [`Unit::check_foreign_vectors`]: one another object may define, and
    /// one from a body whose own vectors move to other registers, even of
    /// bcc's own callee (`target_features.rs`), but for a clone's direct
    /// call of an internal function (`clone_direct`), whose vectors travel
    /// as the callee takes them.
    fn checks_foreign_vectors(&self, direct: Option<usize>, clone_direct: Option<usize>) -> bool {
        let internal = |binding: usize| {
            self.unit.sema.bindings[binding].linkage
                == crate::translation_phases::semantic_analysis::Linkage::Internal
        };
        direct.is_none_or(|binding| !internal(binding))
            || clone_direct.is_none_or(|binding| !internal(binding))
                && self
                    .record
                    .binding
                    .is_some_and(|binding| self.unit.body_moves_vector_registers(binding))
    }

    fn call(
        &mut self,
        count: usize,
        info: &ExpressionInfo<'tu>,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let call = self.call_facts(info.expression)?;
        let mut arguments = call.arguments;
        let mut pack: &[Item] = &[];
        let mut count = count;
        if self.forwarded_pack(call)?.is_some() {
            pack = self.pack.unwrap_or_default();
            arguments = &arguments[..arguments.len() - 1];
            count = count - 1 + pack.len();
        }
        let start = self.operands.len() - count;
        let mut items = ArenaVec::with_capacity_in(count, self.scratch);
        items.extend_from_slice(&self.operands[start..]);
        self.operands.truncate(start);
        for item in &mut items {
            *item = self.settle(*item);
        }
        let direct = self.resolved_direct_callee(call, source)?;
        if let Some(binding) = direct {
            self.check_inlined_features(binding, source)?;
        }
        if let Some(binding) = direct
            && let [argument] = items[..]
        {
            self.trap_on_absolute_minimum(binding, argument, source)?;
        }
        if let Some(binding) = direct
            && self.checks(crate::target::sanitizers::UbChecks::NONNULL_ATTRIBUTE)
        {
            let mut expressions = ArenaVec::new_in(self.scratch);
            expressions.extend(arguments.iter().filter_map(|argument| {
                Some(
                    self.unit
                        .sema
                        .expressions
                        .get(argument.expression.0)?
                        .expression,
                )
            }));
            self.check_nonnull_arguments(info.expression, binding, &items, &expressions);
        }
        // `(*f)(...)` of a function using the pack calls its copy too.
        let packed_callee = direct
            .is_none()
            .then(|| self.packed_callee(info.expression))
            .flatten();
        let callee_value = if direct.is_some() || packed_callee.is_some() {
            None
        } else {
            let item = self.pop();
            Some(self.value(item, source)?)
        };
        let function_type = call.function_type.ok_or_else(|| {
            LoweringError::missing("a call has no point-of-use function type", source)
        })?;
        let TypeKind::Function { result, .. } = self
            .unit
            .sema
            .types
            .kind(self.unit.sema.types.non_atomic(function_type))
        else {
            return Err(LoweringError::missing(
                "a call has no function type",
                source,
            ));
        };
        if items.len() != arguments.len() + pack.len()
            || items
                .iter()
                .zip(
                    arguments
                        .iter()
                        .map(|argument| argument.ty)
                        .chain(pack.iter().map(|item| item.ty)),
                )
                .any(|(item, ty)| item.ty != ty)
        {
            return Err(LoweringError::missing(
                "call argument conversions are not retained",
                source,
            ));
        }
        self.mark_subobject_arguments(direct.or(packed_callee), arguments, &mut items, source)?;
        let allocated = self.allocated_size(info.expression, &items, source)?;
        let open_external = direct.is_some_and(|binding| self.unit.unprototyped_external(binding));
        let extension_call = self.unit.sema.function_extensions.call(info.expression);
        let hidden_count = extension_call.map_or(0, |call| call.sizes.len());
        if let Some(extension_call) = extension_call {
            let extension = self
                .unit
                .sema
                .function_extensions
                .function(extension_call.binding);
            if !extension_call.sizes.is_empty() {
                let size_type = extension
                    .ok_or_else(|| {
                        LoweringError::missing("selected function contract is not retained", source)
                    })?
                    .size_type;
                let mut expanded =
                    ArenaVec::with_capacity_in(items.len() + hidden_count, self.scratch);
                for (index, &item) in items.iter().enumerate() {
                    expanded.push(item);
                    if let Some(size) = extension_call
                        .sizes
                        .iter()
                        .find(|size| size.parameter as usize == index)
                    {
                        let pointer = self.value(item, source)?;
                        let value = self.emit_object_size(size.value, Some(pointer), source)?;
                        expanded.push(Item {
                            operand: Operand::Value(value),
                            ty:      size_type,
                        });
                    }
                }
                items = expanded;
            }
        }
        // Microsoft's x64 `_setjmp(buffer)` also takes the caller's frame.
        let frame_argument = !open_external
            && items.len() == 1
            && direct.is_some_and(|binding| self.unit.msvc_setjmp(binding));
        if frame_argument {
            let frame = self.nullary(Opcode::FrameAddress);
            items.push(Item {
                operand: Operand::Value(frame),
                ty:      items[0].ty,
            });
        }
        // A direct callee whose own `target` attribute turns AVX or AVX512F
        // on takes its vectors as its definition does
        // (`Unit::function_vectors`), which a caller whose code turns the
        // same on passes alike; such a caller passes them so through a
        // pointer too, as both compilers classify by the calling body's
        // instruction set: its `target` attribute's, or its version's or
        // clone's own (`Unit::body_vectors`).
        let own_avx = direct.filter(|&binding| self.unit.own_vectors(binding));
        let calling = self
            .record
            .binding
            .filter(|&binding| self.unit.body_turns_vectors_on(binding));
        let caller_avx = calling.is_some();
        let command_line = self.unit.command_line_vectors();
        // A call through a pointer receives a whole vector result in the
        // calling code's own registers, which it names as a definition with
        // those features does (`Unit::code_piece`).
        let body_piece =
            (self.unit).code_piece(self.unit.caller_vector_features(self.record.binding));
        let caller_vectors = calling
            .map_or(command_line, |binding| self.unit.body_vectors(binding))
            .with_piece(body_piece);
        let vectors = match own_avx {
            | Some(binding) => self.unit.function_vectors(binding),
            | None if caller_avx && direct.is_none() => caller_vectors,
            | None => direct.map_or(command_line.with_piece(body_piece), |binding| {
                self.unit.function_vectors(binding)
            }),
        };
        // A vector AVX passes whole travels as a named one, since the callee
        // has no `...` to read it from; Clang's `isNoProtoCallVariadic` makes
        // such a call an ordinary one as well.
        let open_variadic = open_external
            && !items.iter().any(|item| {
                self.unit.win64_whole_vector(item.ty)
                    || self
                        .unit
                        .travels_whole_with(item.ty, vectors)
                        .unwrap_or(false)
            });
        let fixed = if open_variadic {
            0
        } else if open_external {
            items.len()
        } else {
            call.fixed + hidden_count + usize::from(frame_argument)
        };
        let variadic = open_variadic || (call.prototype && call.variadic);
        if variadic {
            self.unit
                .check_win64_unnamed_vectors(
                    self.record.binding,
                    items[fixed.min(items.len())..].iter().map(|item| item.ty),
                )
                .map_err(|kind| at(kind, source))?;
        }
        // Under Clang's rules `check_call_features` decides a direct call
        // as Clang does; the caller's attribute alone refuses the others.
        let clang_direct =
            direct.is_some() && self.unit.rules() != crate::configuration::RuleSet::Gcc;
        let clone_direct = self.clone_direct(direct);
        let target_threshold = self
            .record
            .binding
            .and_then(|binding| self.unit.body_vector_threshold(binding))
            .filter(|_| !(caller_avx && (own_avx.is_some() || direct.is_none())))
            .filter(|_| !clang_direct);
        if self.checks_foreign_vectors(direct, clone_direct) {
            // Each argument of a call without a prototype is one the callee
            // names (C99 §6.5.2.2p6), whatever `fixed` passes as variadic.
            let named = if open_external { items.len() } else { fixed };
            self.unit
                .check_foreign_vectors(
                    items[..named].iter().map(|item| item.ty),
                    result,
                    variadic && !open_external,
                    items[named..].iter().map(|item| item.ty),
                    target_threshold,
                    (
                        vectors,
                        self.record
                            .binding
                            .map_or(command_line, |binding| self.unit.body_vectors(binding)),
                    ),
                )
                .map_err(|kind| at(kind, source))?;
        }
        let described = items[fixed..].iter().any(|item| {
            matches!(
                repr(&self.unit.sema.types, item.ty),
                Ok(Repr::Aggregate | Repr::Complex { .. })
            ) || types::limb_argument(&self.unit.sema.types, item.ty)
        });
        let parameters = items[..if described { items.len() } else { fixed }]
            .iter()
            .map(|item| item.ty);
        let mut signature = self
            .unit
            .signature_of(parameters, result, variadic, vectors, self.scratch)
            .map_err(|kind| at(kind, source))?;
        // A caller and callee whose features give a vector they exchange
        // different registers cannot call each other, as in Clang.
        if let Some(callee) = direct.filter(|_| clone_direct.is_none()) {
            self.unit
                .check_call_features(
                    self.record.binding,
                    callee,
                    // Clang checks the `...` too: an unnamed vector of 32
                    // bytes is refused between functions of which only one
                    // has AVX, though it travels on the stack.
                    items[..if self.unit.rules() == crate::configuration::RuleSet::Gcc {
                        fixed.min(items.len())
                    } else {
                        items.len()
                    }]
                        .iter()
                        .map(|item| item.ty),
                    result,
                    vectors,
                )
                .map_err(|kind| at(kind, source))?;
        }
        // LLVM gives YMM and ZMM registers only to the vectors of a function
        // with AVX or AVX512F, so a caller without them cannot pass them as
        // the callee takes them; outside a clone, a caller whose own
        // features would pass them otherwise is refused too, as GCC's own
        // build of the call passes them so.
        // The `...` travel on the stack whatever the features.
        let named = items[..fixed.min(items.len())].iter().map(|item| item.ty);
        if own_avx.is_some()
            && clone_direct.is_none()
            && !(self.unit)
                .passes_alike(
                    named,
                    result,
                    variadic,
                    (vectors, caller_vectors),
                    self.scratch,
                )
                .map_err(|kind| at(kind, source))?
        {
            return Err(LoweringError::unsupported(Construct::AvxCallee, source));
        }
        // LLVM splits a vector over the widest registers the function has,
        // so a direct call receives one in the callee's registers, or is
        // refused where the caller has none of them.
        self.check_direct_registers(signature, direct, fixed.min(items.len()), source)?;
        self.unit.warn_call(
            self.record.binding,
            direct,
            items.iter().map(|item| item.ty),
            result,
            source,
        );
        if described {
            signature.variadic_fixed = Some(
                u32::try_from(
                    fixed
                        + usize::from(
                            signature.result_param().is_some()
                                || types::variable_size(&self.unit.sema.types, result),
                        ),
                )
                .map_err(|_| LoweringError::missing("too many call arguments", source))?,
            );
            signature.variadic_noundef = false;
        }
        let sig = self.unit.module.intern(signature);
        let mut args = ArenaVec::with_capacity_in(count + 1, self.scratch);
        let mut result_object = None;
        // A `musttail` call hands this function's own result object on,
        // which the callee fills as this function would, and so does a
        // structure or union call a `return` returns as it is
        // (`FunctionLowerer::returned_call`).
        let musttail = self.unit.sema.is_musttail_call(info.expression);
        let returned = self.returned_call == Some(std::ptr::from_ref(info.expression).addr());
        let own_result = (musttail || returned)
            .then(|| {
                self.draft
                    .block_params(super::ssa::Draft::entry())
                    .first()
                    .copied()
            })
            .flatten();
        if let Some(ParamAbi::Result(layout)) = signature.result_param() {
            let object = match own_result {
                | Some(object) => object,
                | None => self.fresh_object(layout.size, layout.align, source)?,
            };
            args.push(object);
            result_object = Some(object);
        } else if let Some(object) =
            own_result.filter(|_| types::variable_size(&self.unit.sema.types, result))
        {
            args.push(object);
            result_object = Some(object);
        } else if types::variable_size(&self.unit.sema.types, result) {
            // GNU: a result of variable size goes to memory of its run-time
            // size, passed first.
            let size = self.runtime_size(result, source)?;
            let align = super::alignment::storage_alignment(&self.unit.sema.types, result)
                .map_err(|kind| at(kind, source))?;
            let object = self.dynamic_object(size, Some(align));
            args.push(object);
            result_object = Some(object);
        }
        for &item in &items {
            let value = if let Operand::Complex(_) = item.operand {
                self.materialize_complex(item, source)?
            } else if let Operand::Aggregate(copy) = item.operand {
                copy
            } else if types::limb_argument(&self.unit.sema.types, item.ty) {
                let value = self.value(item, source)?;
                self.materialize_limbs(value, item.ty, source)?
            } else {
                self.value(item, source)?
            };
            args.push(value);
        }
        let args = self.scratch.alloc_slice_copy(&args);
        let result_type = result;
        let result = signature.result;
        if let Some(binding) = direct {
            let ExpressionType::Call {
                function_expression: mut callee,
                ..
            } = info.expression.kind
            else {
                unreachable!("call reduction has call syntax")
            };
            loop {
                callee = match callee.kind {
                    | ExpressionType::Parenthesized { expression } => expression,
                    | ExpressionType::Unary {
                        operator: UnaryOperator::Extension,
                        operand_expression,
                    } => operand_expression,
                    | ExpressionType::Generic(_) | ExpressionType::Builtin(_) => {
                        let Some(selected) = self.info(callee)?.selected_expression else {
                            break;
                        };
                        selected
                    },
                    | _ => break,
                };
            }
            if matches!(callee.kind, ExpressionType::Identifier(_))
                && let Some(diagnostic) = self
                    .unit
                    .sema
                    .entity_attributes(binding)
                    .and_then(|a| a.call_diagnostic)
            {
                let diagnostic = self.scratch.alloc(super::CallDiagnostic {
                    message: diagnostic.message,
                    declaration: diagnostic.source,
                    source,
                    warning: diagnostic.warning,
                });
                _ = self.draft.push(Op::Diagnostic(diagnostic), None);
            }
        }
        let packed = direct
            .filter(|_| !open_external)
            .or(packed_callee)
            .and_then(|binding| Some((binding, self.unit.pack_function(binding)?)));
        // A `__builtin_call_with_static_chain` around the call passes its
        // chain after the fixed arguments, as a nested function takes one
        // (`nested.rs`), through the function's address with the chained
        // signature, so whatever the callee is it finds the chain in its
        // place (`%r10` on x86-64).
        // GNU extension: GCC manual, "Other Builtins".
        let explicit_chain = match self.take_static_chain(info.expression) {
            | Some(chain) => {
                if packed.is_some() || musttail {
                    return Err(LoweringError::unsupported(
                        Construct::StaticChainCall,
                        source,
                    ));
                }
                Some(chain)
            },
            | None => None,
        };
        self.save_receiver(source)?;
        let rounding = match (direct, info.expression.kind) {
            | (
                Some(binding),
                ExpressionType::Call {
                    function_expression,
                    ..
                },
            ) => self.constant_mode_of_call(binding, function_expression),
            | _ => None,
        };
        if rounding.is_some() && musttail {
            return Err(LoweringError::unsupported(
                Construct::RoundedTailCall,
                source,
            ));
        }
        // `-finstrument-functions`: the function exits as the call starts.
        if musttail {
            self.instrument_exit();
        }
        let saved_rounding = rounding.map(|mode| self.install_rounding(mode));
        let value = match (direct, callee_value) {
            | (direct, callee_value) if let Some(chain) = explicit_chain => {
                let address = match (direct, callee_value) {
                    | (_, Some(pointer)) => pointer,
                    | (Some(binding), None) => {
                        let func = self
                            .unit
                            .direct_callee(binding)
                            .map_err(|kind| at(kind, source))?;
                        self.inst(InstData::FuncAddr { func }, Type::Ptr)
                    },
                    | (None, None) =>
                        return Err(LoweringError::unsupported(
                            Construct::StaticChainCall,
                            source,
                        )),
                };
                let chained = self.unit.chained(sig);
                let fixed = self.unit.module.signature(chained).fixed_count() - 1;
                let mut with_chain = ArenaVec::with_capacity_in(args.len() + 1, self.scratch);
                with_chain.extend_from_slice(&args[..fixed]);
                with_chain.push(chain);
                with_chain.extend_from_slice(&args[fixed..]);
                let args = self.scratch.alloc_slice_copy(&with_chain);
                self.draft
                    .push(Op::CallIndirect(chained, address, args), result)
            },
            | _ if let Some((binding, record)) = packed => {
                let types = self
                    .scratch
                    .alloc_slice_fill_iter(items.iter().map(|item| item.ty));
                let func = self
                    .unit
                    .pack_copy(binding, record, types, fixed, result_type, source)
                    .map_err(|kind| at(kind, source))?;
                self.note_inlined_call(func, binding, source);
                self.draft.push(Op::Call(func, args), result)
            },
            | (Some(binding), _) => {
                let func = self
                    .unit
                    .direct_callee(binding)
                    .map_err(|kind| at(kind, source))?;
                self.note_inlined_call(func, binding, source);
                if let Some(chain) = self.chain_for(func, source)? {
                    // A nested function takes its static chain after the
                    // fixed arguments.
                    let chained = self.unit.chained(sig);
                    let fixed = self.unit.module.signature(chained).fixed_count() - 1;
                    let mut with_chain = ArenaVec::with_capacity_in(args.len() + 1, self.scratch);
                    with_chain.extend_from_slice(&args[..fixed]);
                    with_chain.push(chain);
                    with_chain.extend_from_slice(&args[fixed..]);
                    let args = self.scratch.alloc_slice_copy(&with_chain);
                    if self.unit.module.function(func).signature == chained {
                        self.draft.push(Op::Call(func, args), result)
                    } else {
                        let address = self.inst(InstData::FuncAddr { func }, Type::Ptr);
                        self.draft
                            .push(Op::CallIndirect(chained, address, args), result)
                    }
                } else if self.unit.module.function(func).signature == sig {
                    self.draft.push(Op::Call(func, args), result)
                } else {
                    let address = self.inst(InstData::FuncAddr { func }, Type::Ptr);
                    self.draft
                        .push(Op::CallIndirect(sig, address, args), result)
                }
            },
            | (None, Some(pointer)) => self
                .draft
                .push(Op::CallIndirect(sig, pointer, args), result),
            | (None, None) => unreachable!("an indirect callee was popped"),
        };
        if let Some(saved) = saved_rounding {
            self.restore_rounding(saved);
        }
        if musttail {
            self.musttail = Some((self.draft.current(), self.draft.current_len() - 1, value));
        }
        // Under `-fexceptions`, a call in a cleanup's scope that may unwind
        // ends its block with `try` (`exceptions.rs`); a `musttail` call
        // there was refused. A call in a constant mode's bracket is the C
        // library's `fma`, `rint` or another math function by its standard
        // name, which GCC and Clang know as builtins that do not unwind
        // (Clang marks the call `nounwind` unless `-fno-builtin`, which
        // also stops the bracket), so it gets no `try`, and the bracket's
        // restore follows it in its block.
        let value = if musttail || saved_rounding.is_some() {
            value
        } else {
            self.unwind_call(value, info.expression, direct)?
        };
        // Only a pointer result is an allocation: semantic analysis keeps
        // `alloc_size` only on functions that return one, and a call whose
        // value is anything else (through a cast function type, say) gets
        // no hint.
        let value = match (value, allocated) {
            | (Some(pointer), Some(size))
                if !musttail && self.draft.value_type(pointer) == Type::Ptr =>
                Some(self.inst(
                    InstData::Binary {
                        opcode: Opcode::Allocated,
                        ty:     Type::Ptr,
                        flags:  InstFlags::empty(),
                        args:   [pointer, size],
                    },
                    Type::Ptr,
                )),
            | _ => value,
        };
        let operand = match (result_object, value) {
            | (Some(object), _) if matches!(self.repr(info.ty, source)?, Repr::Complex { .. }) =>
                self.load_complex(object, info.ty, source)?,
            | (Some(object), _) if types::limb_argument(&self.unit.sema.types, info.ty) =>
                Operand::Value(self.load_limbs(object, info.ty, source)?),
            | (Some(object), _) => Operand::Aggregate(object),
            // A narrow bit-precise result arrives with its padding bits
            // unspecified, as Clang returns `_BitInt(33)` zero-extended.
            | (None, Some(value)) => {
                let representation = self.repr(info.ty, source)?;
                Operand::Value(self.normalize(value, representation))
            },
            | (None, None) => Operand::Void,
        };
        self.push_item(operand, info.ty);
        Ok(())
    }

    /// Passes each pointer argument of a call to an `always_inline` function
    /// (or an argument pack copy, which is one) through a `subobject` that
    /// records the closest surrounding subobject it designates, as semantic
    /// analysis found it (`FunctionExtensions::subobject_argument`): once
    /// the call is expanded, the callee's `object_size` queries of modes 1
    /// and 3 find it, as GCC finds the member an inlined argument names.
    /// An argument that is this function's own parameter offset by pointer
    /// arithmetic needs none: the hint its caller passed still holds
    /// ([`Self::subobject_hints_pass`]). Any other gets a hint that the
    /// subobject is unknown, so no hint from further out, which a member
    /// access here may have narrowed, answers for it.
    /// GNU extension: GCC manual, "Object Size Checking".
    fn mark_subobject_arguments(
        &mut self,
        callee: Option<usize>,
        arguments: &[ArgumentFacts],
        items: &mut [Item],
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let sema = self.unit.sema;
        // A unit that hints every narrowing address needs no hint at the
        // call: the argument's own (or none, for its complete object) holds.
        if !callee.is_some_and(|binding| self.unit.hints_subobjects(binding))
            || sema.function_extensions.hints_subobjects()
        {
            return Ok(());
        }
        for (item, argument) in items.iter_mut().zip(arguments) {
            if !matches!(
                sema.types.kind(sema.types.non_atomic(argument.ty)),
                TypeKind::Pointer(_)
            ) {
                continue;
            }
            let fact = sema
                .expressions
                .get(argument.expression.0)
                .and_then(|info| sema.function_extensions.subobject_argument(info.expression));
            let size = match fact {
                | Some(SubobjectArgument::Size(size)) => size,
                | Some(SubobjectArgument::Through(parameter))
                    if self.subobject_hints_pass(parameter) =>
                    continue,
                | _ => u64::MAX,
            };
            let pointer = self.value(*item, source)?;
            let size = self.iconst(Type::I64, i128::from(size));
            let marked = self.inst(
                InstData::Binary {
                    opcode: Opcode::Subobject,
                    ty:     Type::Ptr,
                    flags:  InstFlags::empty(),
                    args:   [pointer, size],
                },
                Type::Ptr,
            );
            item.operand = Operand::Value(marked);
        }
        Ok(())
    }

    /// The bytes of the object the call `call` returns, as the `alloc_size`
    /// of the function it calls gives them from its arguments `items`
    /// (`FunctionExtensions::allocation`), for an `allocated` hint on its
    /// result: each argument converted to `size_t` (C99 §6.3.1.3: a
    /// negative one becomes a size above `PTRDIFF_MAX`, which says
    /// nothing), and a product that overflows `size_t` all ones, which says
    /// nothing either, never the small number it wraps to. `None` for any
    /// other call, or one whose sizing arguments are not integers of 64
    /// bits or fewer.
    /// GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.
    fn allocated_size(
        &mut self,
        call: &'tu Expression<'tu>,
        items: &[Item],
        source: SourceVectors,
    ) -> Result<Option<Value>, LoweringError> {
        let Some(sizes) = self.unit.sema.function_extensions.allocation(call) else {
            return Ok(None);
        };
        let size_of = |at: &mut Self, position: u32| -> Result<Option<Value>, LoweringError> {
            let Some(&item) = items.get(position as usize) else {
                return Ok(None);
            };
            let representation = at.repr(item.ty, source)?;
            let value = at.value(item, source)?;
            let ty = at.draft.value_type(value);
            if !ty.is_int() || ty.bits() > 64 {
                return Ok(None);
            }
            Ok(Some(at.extend(value, representation.signed(), Type::I64)))
        };
        let Some(size) = size_of(self, sizes.size)? else {
            return Ok(None);
        };
        let Some(count) = sizes.count else {
            return Ok(Some(size));
        };
        let Some(count) = size_of(self, count)? else {
            return Ok(None);
        };
        if let (Some(a), Some(b)) = (self.draft.constant(size), self.draft.constant(count)) {
            let product = u64::try_from(a & i128::from(u64::MAX))
                .ok()
                .zip(u64::try_from(b & i128::from(u64::MAX)).ok())
                .and_then(|(a, b)| a.checked_mul(b))
                .unwrap_or(u64::MAX);
            return Ok(Some(self.iconst(Type::I64, i128::from(product))));
        }
        let overflow = self.overflow_inst(Opcode::UmulOverflow, size, count);
        let product = self.binary_inst(Opcode::Imul, InstFlags::empty(), size, count);
        let unknown = self.iconst(Type::I64, i128::from(u64::MAX));
        Ok(Some(self.choose(overflow, unknown, product)))
    }

    /// Passes `address`, the pointer `formed` gives (an `&` expression or a
    /// decayed array), through a `subobject` hint for the closest
    /// surrounding subobject it designates, as semantic analysis found it
    /// under GCC's rules (`FunctionExtensions::subobject_extent`), in a
    /// unit that defers a query of mode 1 or 3. Every address that narrows
    /// its object then carries one, so the middle end finds the subobject
    /// of a pointer held in a variable or passed to an inlined function,
    /// and a path with none designates its complete object.
    /// GNU extension: GCC manual, "Object Size Checking".
    fn hint_subobject(&mut self, formed: &'tu Expression<'tu>, address: Value) -> Value {
        let extensions = &self.unit.sema.function_extensions;
        if !extensions.hints_subobjects() {
            return address;
        }
        let Some(extent) = extensions.subobject_extent(formed) else {
            return address;
        };
        let size = match extent {
            | SubobjectExtent::Bytes(bytes) => bytes,
            | SubobjectExtent::Widened(bytes) if bytes < ObjectSizeQuery::WIDENED_SUBOBJECT =>
                bytes | ObjectSizeQuery::WIDENED_SUBOBJECT,
            | SubobjectExtent::Whole => ObjectSizeQuery::WHOLE_SUBOBJECT,
            // An array too large for the bit is answered as unknown.
            | SubobjectExtent::Widened(_) | SubobjectExtent::Unknown =>
                ObjectSizeQuery::UNKNOWN_SUBOBJECT,
        };
        let size = self.iconst(Type::I64, i128::from(size));
        let hinted = self.inst(
            InstData::Binary {
                opcode: Opcode::Subobject,
                ty:     Type::Ptr,
                flags:  InstFlags::empty(),
                args:   [address, size],
            },
            Type::Ptr,
        );
        // The hint is its address: the alignment it guarantees holds.
        if let Some(&align) = self.alignments.get(&address) {
            self.retain_alignment(hinted, align);
        }
        hinted
    }

    /// Whether a `subobject` hint the caller passed for `parameter` still
    /// names the closest subobject of a pointer this function computes from
    /// it by pointer arithmetic: the function is one whose calls carry hints
    /// for every pointer argument (`always_inline`, or an argument pack
    /// copy), and nothing writes the parameter, directly, through its
    /// address, or in inline assembly. Elsewhere, and for a written
    /// parameter, an inlined call could reach a hint from further out
    /// across a narrowing member access.
    pub(super) fn subobject_hints_pass(&self, parameter: usize) -> bool {
        !self.record.assembly
            && self
                .record
                .binding
                .is_some_and(|binding| self.unit.hints_subobjects(binding))
            && !self
                .unit
                .sema
                .function_extensions
                .parameter_written(parameter)
    }

    /// A copy of the structure or union argument `item` in a fresh slot,
    /// which the callee receives as its parameter object.
    /// C99: §6.9.1 paragraph 10, p. 142; PDF p. 154.
    pub(super) fn copy_argument(
        &mut self,
        item: Item,
        source: SourceVectors,
    ) -> Result<Operand, LoweringError> {
        let align = super::alignment::storage_alignment(&self.unit.sema.types, item.ty)
            .map_err(|kind| at(kind, source))?;
        // GNU: a record of variable size is copied to the stack at its
        // run-time size; the callee receives the copy's address.
        if types::variable_size(&self.unit.sema.types, item.ty) {
            let (Operand::Aggregate(from)
            | Operand::Place(Place::Memory(from))
            | Operand::Value(from)) = item.operand
            else {
                return Err(LoweringError::missing(
                    "a structure argument has no address",
                    source,
                ));
            };
            let size = self.runtime_size(item.ty, source)?;
            let copy = self.dynamic_object(size, Some(align));
            _ = self.draft.push(
                self.memory_op(InstData::MemoryRange {
                    opcode: Opcode::Copy,
                    flags:  InstFlags::empty(),
                    align:  self.place_alignment(from, Align::BYTE),
                    args:   [copy, from, size],
                }),
                None,
            );
            return Ok(Operand::Aggregate(copy));
        }
        let layout =
            types::layout(&self.unit.sema.types, item.ty).map_err(|kind| at(kind, source))?;
        let (from, source_align) = match item.operand {
            | Operand::Aggregate(from) => (from, self.place_alignment(from, Align::BYTE)),
            | Operand::Place(Place::Memory(from)) | Operand::Value(from) => (from, align),
            | _ =>
                return Err(LoweringError::missing(
                    "a structure argument has no address",
                    source,
                )),
        };
        let copy = self.fresh_object(layout.size, align, source)?;
        let size = self.iconst(Type::I64, i128::from(layout.size));
        _ = self.draft.push(
            self.memory_op(InstData::MemoryRange {
                opcode: Opcode::Copy,
                flags:  InstFlags::empty(),
                align:  source_align,
                args:   [copy, from, size],
            }),
            None,
        );
        Ok(Operand::Aggregate(copy))
    }

    fn call_facts(&self, call: &'tu Expression<'tu>) -> Result<CallFacts<'tu>, LoweringError> {
        self.unit.sema.call_facts(call).ok_or_else(|| {
            LoweringError::missing("call facts are not retained", call.source_vectors)
        })
    }

    /// Backend capability checks use the retained callee classification.
    /// A returns-twice callee needs nothing here: declaring it marks
    /// its IR declaration from the retained fact. The builtin spelling
    /// contract moves to M4/M7.
    fn resolved_direct_callee(
        &self,
        call: CallFacts<'tu>,
        source: SourceVectors,
    ) -> Result<Option<usize>, LoweringError> {
        let (Callee::Direct { binding, entity }
        | Callee::Builtin {
            binding: Some(binding),
            direct: Some(entity),
            ..
        }) = call.callee
        else {
            return Ok(None);
        };
        let data = self.unit.sema.bindings[binding];
        debug_assert_eq!(
            data.name.name, self.unit.sema.bindings[entity.0].name.name,
            "direct calls retain their binding entity"
        );
        if data.origin.is_intrinsic() && data.origin.library().is_none() {
            return Err(LoweringError::unsupported(Construct::Builtin, source));
        }
        Ok(Some(binding))
    }

    /// `pointer` moved by `index` elements, backwards if `subtract`.
    /// C99: §6.5.6 paragraph 8, p. 83; PDF p. 95.
    fn offset_pointer(
        &mut self,
        pointer: Item,
        index: Item,
        subtract: bool,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let base = self.value(pointer, source)?;
        let signed = self.repr(index.ty, source)?.signed();
        let index = self.value(index, source)?;
        // A checked offset may wrap, for the check to see it.
        let wrap = if self.checks(crate::target::sanitizers::UbChecks::POINTER_OVERFLOW) {
            InstFlags::empty()
        } else {
            InstFlags::NSW
        };
        let mut product = None;
        if let Some(size) = self.static_element_size(pointer.ty) {
            let stride = size;
            let size = i128::from(size);
            let offset = if let Some(constant) = self.draft.constant(index) {
                let constant =
                    self.cast_constant(constant, self.draft.value_type(index), signed, Type::I64);
                let scaled = if subtract {
                    -constant * size
                } else {
                    constant * size
                };
                if scaled == 0 {
                    return Ok(base);
                }
                self.iconst(Type::I64, scaled)
            } else {
                let wide = self.extend(index, signed, Type::I64);
                let scaled = if size == 1 {
                    wide
                } else {
                    let size = self.iconst(Type::I64, size);
                    let scaled = self.binary_inst(Opcode::Imul, wrap, wide, size);
                    product = Some([wide, size, scaled]);
                    scaled
                };
                if subtract {
                    let zero = self.iconst(Type::I64, 0);
                    self.binary_inst(Opcode::Isub, wrap, zero, scaled)
                } else {
                    scaled
                }
            };
            let address = self.indexed_address(base, offset, pointer.ty, Some(stride), source)?;
            self.check_pointer_overflow(base, offset, product, source);
            return Ok(address);
        }
        let size = self.element_size(pointer.ty, source)?;
        let wide = self.extend(index, signed, Type::I64);
        let scaled = self.binary_inst(Opcode::Imul, wrap, wide, size);
        let offset = if subtract {
            let zero = self.iconst(Type::I64, 0);
            self.binary_inst(Opcode::Isub, wrap, zero, scaled)
        } else {
            scaled
        };
        let address = self.indexed_address(base, offset, pointer.ty, None, source)?;
        self.check_pointer_overflow(base, offset, Some([wide, size, scaled]), source);
        Ok(address)
    }

    /// A pointer comparison operand: a pointer, or an integer (in practice
    /// a null pointer constant) converted to one.
    /// C99: §6.5.9 paragraph 5, p. 87; PDF p. 99.
    fn pointer_operand(
        &mut self,
        item: Item,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let value = self.value(item, source)?;
        if self.draft.value_type(value) == Type::Ptr {
            return Ok(value);
        }
        let signed = self.repr(item.ty, source)?.signed();
        Ok(self.int_to_pointer(value, signed))
    }

    fn int_to_pointer(&mut self, value: Value, signed: bool) -> Value {
        if self.draft.constant(value) == Some(0) {
            return self.nullary(Opcode::Null);
        }
        let wide = self.extend(value, signed, Type::I64);
        self.convert(Opcode::Inttoptr, Type::Ptr, wide)
    }

    /// The size of the element a pointer or array type designates; 1 for
    /// `void`, as GNU pointer arithmetic counts it.
    /// GNU extension: GCC "Pointer Arith".
    fn static_element_size(&self, pointer: TypeId) -> Option<u64> {
        let element = types::target_type(&self.unit.sema.types, pointer)?;
        types::arithmetic_size(&self.unit.sema.types, element)
    }

    /// The saved runtime stride for a variably modified pointer or array.
    fn element_size(
        &mut self,
        pointer: TypeId,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let element = types::target_type(&self.unit.sema.types, pointer)
            .ok_or_else(|| LoweringError::missing("pointer arithmetic on a non-pointer", source))?;
        self.runtime_size(element, source)
    }

    fn merge_params(
        &self,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<&'static [Type], LoweringError> {
        Ok(match self.repr(ty, source)? {
            | Repr::Void => &[],
            | Repr::Aggregate | Repr::Pointer => &[Type::Ptr],
            | Repr::Bool => &[Type::I8],
            | Repr::Decimal { ty: Type::F32 } => &[Type::F32],
            | Repr::Decimal { ty: Type::F64 } => &[Type::F64],
            | Repr::Decimal { .. } => &[Type::F128],
            // GCC's `?:` keeps a `_Complex _Float16` excess in `f32` parts.
            | Repr::Complex {
                component: Type::F16,
            } if self.half_in_float() => &[Type::F32, Type::F32],
            | Repr::Complex {
                component: Type::F16,
            } => &[Type::F16, Type::F16],
            | Repr::Complex {
                component: Type::F32,
            } => &[Type::F32, Type::F32],
            | Repr::Complex {
                component: Type::F64,
            } => &[Type::F64, Type::F64],
            | Repr::Complex {
                component: Type::F128,
            } => &[Type::F128, Type::F128],
            | Repr::Complex {
                component: Type::I8,
            } => &[Type::I8, Type::I8],
            | Repr::Complex {
                component: Type::I16,
            } => &[Type::I16, Type::I16],
            | Repr::Complex {
                component: Type::I32,
            } => &[Type::I32, Type::I32],
            | Repr::Complex {
                component: Type::I64,
            } => &[Type::I64, Type::I64],
            | Repr::Complex { .. } => &[Type::F80, Type::F80],
            | Repr::Float { ty } => match ty {
                | Type::F16 | Type::BF16 if self.half_in_float() => &[Type::F32],
                | Type::F16 => &[Type::F16],
                | Type::BF16 => &[Type::BF16],
                | Type::F32 => &[Type::F32],
                | Type::F64 => &[Type::F64],
                | Type::F128 => &[Type::F128],
                | _ => &[Type::F80],
            },
            | Repr::Int { ty, .. } => match ty {
                | Type::I8 => &[Type::I8],
                | Type::I16 => &[Type::I16],
                | Type::I32 => &[Type::I32],
                | Type::I64 => &[Type::I64],
                | _ => &[Type::I128],
            },
            | Repr::Function =>
                return Err(LoweringError::missing(
                    "a conditional yields a function",
                    source,
                )),
        })
    }
}

/// The construct an expression form is, if lowering does not support it.
fn unsupported(expression: &Expression<'_>) -> Option<Construct> {
    Some(match expression.kind {
        | ExpressionType::Builtin(b) if !matches!(b.keyword,crate::translation_phases::preprocessing::KeywordTokenType::BuiltinVaArg|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinVaStart|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinVaEnd|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinVaCopy|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinChooseExpr|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinTypesCompatible|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinOffsetof|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinConvertVector|crate::translation_phases::preprocessing::KeywordTokenType::BuiltinBitCast) => Construct::Builtin,
        | ExpressionType::Countof(_) => Construct::Extension,
        | _ => return None,
    })
}

/// Whether a compound literal is an object of its own outside any frame,
/// and if so whether it is thread-local: one with `thread_local`, or with
/// `static` in a function, has static or thread storage duration
/// (`in_function` false asks about a file-scope one, which always does).
/// C23 (N3220): §6.5.3.6 paragraph 7, p. 79; PDF p. 92.
pub(super) fn literal_global(
    type_name: &crate::translation_phases::parsing::declaration_syntax::TypeName<'_>,
    in_function: bool,
) -> Option<bool> {
    let specifiers = type_name.declaration_specifiers;
    let mut extension = specifiers.extensions;
    while let Some(item) = extension {
        if matches!(
            item.kind,
            crate::translation_phases::parsing::SpecifierExtensionKind::ThreadLocal(_)
        ) {
            return Some(true);
        }
        extension = item.next;
    }
    (!in_function
        || specifiers.storage_class
            == Some(crate::translation_phases::parsing::syntax::StorageClass::Static))
    .then_some(false)
}

/// The IR comparison of a C relational or equality operator, signed form.
pub(super) fn comparison(operator: BinaryOperator) -> Option<IntCC> {
    Some(match operator {
        | BinaryOperator::LessThan => IntCC::Slt,
        | BinaryOperator::GreaterThan => IntCC::Sgt,
        | BinaryOperator::LessThanOrEqual => IntCC::Sle,
        | BinaryOperator::GreaterThanOrEqual => IntCC::Sge,
        | BinaryOperator::Equal => IntCC::Eq,
        | BinaryOperator::NotEqual => IntCC::Ne,
        | _ => return None,
    })
}

/// The IR comparison of a floating relational or equality operator, given
/// as its signed integer form: ordered, except `!=`.
pub(super) fn float_comparison(cc: IntCC) -> FloatCC {
    match cc {
        | IntCC::Slt => FloatCC::Olt,
        | IntCC::Sgt => FloatCC::Ogt,
        | IntCC::Sle => FloatCC::Ole,
        | IntCC::Sge => FloatCC::Oge,
        | IntCC::Eq => FloatCC::Oeq,
        | _ => FloatCC::Une,
    }
}

fn unsigned(cc: IntCC) -> IntCC {
    match cc {
        | IntCC::Slt => IntCC::Ult,
        | IntCC::Sgt => IntCC::Ugt,
        | IntCC::Sle => IntCC::Ule,
        | IntCC::Sge => IntCC::Uge,
        | other => other,
    }
}

/// The operator a compound assignment applies.
/// C99: §6.5.16.2, p. 93; PDF p. 105.
pub(super) fn compound_operator(operator: BinaryOperator) -> Option<BinaryOperator> {
    use BinaryOperator as B;
    Some(match operator {
        | B::MultiplicationAssignment => B::Multiplication,
        | B::DivisionAssignment => B::Division,
        | B::ModuloAssignment => B::Modulo,
        | B::AdditionAssignment => B::Addition,
        | B::SubtractionAssignment => B::Subtraction,
        | B::LeftShiftAssignment => B::LeftShift,
        | B::RightShiftAssignment => B::RightShift,
        | B::BitwiseAndAssignment => B::BitwiseAnd,
        | B::BitwiseXorAssignment => B::BitwiseXor,
        | B::BitwiseOrAssignment => B::BitwiseOr,
        | _ => return None,
    })
}

/// The part of an operator lowering still emits after semantic analysis
/// elided an operand ([`FunctionLowerer::folded`]).
#[derive(Clone, Copy)]
#[expect(
    variant_size_differences,
    reason = "A live operand is a syntax reference; a short circuit is its truth"
)]
pub(super) enum Folded<'tu> {
    /// The operand that stands for the whole expression.
    Live(&'tu Expression<'tu>),
    /// The short-circuit truth of a folded `&&` or `||`.
    Truth(bool),
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// The negation of one part of a complex value: `fneg` of a floating
    /// part, and of a GNU complex integer's part its wrapping difference
    /// from zero. C99: §6.5.3.3 paragraph 3, p. 79; PDF p. 91.
    /// [`Self::negate_part`] of a part of representation `part`, which
    /// traps under `-ftrapv` when a signed part of `int` or wider
    /// overflows, as GCC checks the negation of a complex integer.
    fn negate_checked_part(&mut self, value: Value, part: Repr) -> Value {
        let negated = self.negate_part(value);
        let ty = self.draft.value_type(value);
        if part.signed() && ty.is_int() && ty.bits() >= self.int_bits() {
            let zero = self.iconst(ty, 0);
            self.trap_on_overflow(Opcode::Isub, part, [zero, value], negated);
        }
        negated
    }

    fn negate_part(&mut self, part: Value) -> Value {
        let ty = self.draft.value_type(part);
        if ty.is_float() {
            self.convert(Opcode::Fneg, ty, part)
        } else {
            let zero = self.iconst(ty, 0);
            self.binary_inst(Opcode::Isub, InstFlags::empty(), zero, part)
        }
    }
}
