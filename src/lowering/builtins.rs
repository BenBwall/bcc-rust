//! Scalar GCC intrinsics scheduled on the lowering work stack. No intrinsic
//! is emitted as a runtime symbol, and operands are evaluated exactly once.
//! GNU extension: GCC "Other Builtins", "Bit Operation Builtins",
//! "Integer Overflow Builtins", "Object Size Checking", "Stack Allocation".
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Bit-Operation-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Stack-Allocation.html>
//!
//! `atomic.rs` lowers the atomic builtins, `floating.rs` the floating
//! classifications, `decimal.rs` those of a decimal operand, `bits.rs` the
//! type-generic bit builtins and `clear_padding.rs`
//! `__builtin_clear_padding`.

mod atomic;
mod bits;
mod clear_padding;
mod decimal;
mod floating;

use super::{
    FunctionLowerer,
    Item,
    LoweringError,
    Operand,
    Task,
    ssa::{
        Op,
        Terminator,
    },
    types,
};
use crate::{
    builtins::{
        ArgumentEvaluation,
        BitOperation,
        BuiltinOperation as CommonBuiltin,
        ComplexPart,
        MemoryBuiltin,
        OverflowOperation,
        VaOperation,
    },
    ir::{
        Align,
        InstData,
        InstFlags,
        IntCC,
        Intrinsic,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        parsing::{
            OffsetMember,
            SyntaxOperand,
            syntax::{
                Expression,
                ExpressionType,
            },
        },
        semantic_analysis::{
            BuiltinCallFacts,
            BuiltinOperand,
            Inlining,
            Integer,
            TypeId,
            TypeKind,
        },
    },
    util::bump::ArenaVec,
};

/// The deepest outer frame `__builtin_frame_address` and
/// `__builtin_return_address` walk to: Clang's largest level, which its
/// back end walks with one load per frame, as this does. GCC takes any
/// constant, and a level deeper than the program's call chain reads past
/// its first frame either way.
const OUTER_FRAMES: i128 = 65535;

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Varargs and offsetof keyword forms execute their checked instance;
    /// `choose_expr` evaluates its retained selection. The other type-generic
    /// and vector forms are unsupported. C99: §7.15.1, pp. 249-251;
    /// PDF pp. 261-263.
    pub(super) fn schedule_keyword(
        &mut self,
        e: &'tu Expression<'tu>,
        b: &'tu crate::translation_phases::parsing::Builtin<'tu>,
    ) -> Result<(), LoweringError> {
        use crate::translation_phases::preprocessing::KeywordTokenType as K;
        if b.keyword == K::BuiltinChooseExpr {
            let selected = self.info(e)?.selected_expression.ok_or_else(|| {
                LoweringError::missing("choose_expr has no selected operand", e.source_vectors)
            })?;
            self.tasks.push(Task::EvaluateRaw(selected));
            return Ok(());
        }
        if matches!(
            b.keyword,
            K::BuiltinVaStart
                | K::BuiltinVaEnd
                | K::BuiltinVaCopy
                | K::BuiltinVaArg
                | K::BuiltinOffsetof
        ) {
            let instance = self.unit.sema.builtin_call_facts(e).ok_or_else(|| {
                LoweringError::missing("checked keyword builtin is not retained", e.source_vectors)
            })?;
            return self.schedule_instance(e, instance);
        }
        if self.schedule_vector_keyword(e, b) {
            return Ok(());
        }
        Err(LoweringError::unsupported(
            super::Construct::Builtin,
            e.source_vectors,
        ))
    }

    /// An `offsetof` whose value is known only at run time: GNU's, with an
    /// array index that is not a constant, a member after one of variable
    /// size, or an element of variable size. Each member adds its segment's
    /// base and its offset there, and each index its product with the
    /// element's size, whose indices were evaluated in order.
    /// GNU extension: GCC manual, "Offsetof". C99: §7.17 paragraph 3,
    /// p. 254; PDF p. 266.
    fn finish_offsetof(
        &mut self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
    ) -> Result<(), LoweringError> {
        let source = e.source_vectors;
        let missing = |what| LoweringError::missing(what, source);
        let ExpressionType::Builtin(builtin) = e.kind else {
            return Err(missing("an offsetof is not a builtin expression"));
        };
        let Some(&SyntaxOperand::Type(name)) = builtin.operands.first() else {
            return Err(missing("an offsetof has no type operand"));
        };
        let mut ty = self
            .unit
            .sema
            .type_name_fact(name)
            .ok_or_else(|| missing("an offsetof type is not retained"))?
            .resolved;
        let count = builtin
            .members
            .iter()
            .filter(|member| matches!(member, OffsetMember::Index(_)))
            .count();
        let start = self.operands.len() - count;
        let mut indices = ArenaVec::with_capacity_in(count, self.scratch);
        indices.extend_from_slice(&self.operands[start..]);
        self.operands.truncate(start);
        let mut indices = indices.into_iter();
        let mut offset = self.iconst(Type::I64, 0);
        for member in &builtin.members {
            match *member {
                | OffsetMember::Field(name) => {
                    let types = &self.unit.sema.types;
                    let TypeKind::Tag(id) = types.kind(ty) else {
                        return Err(missing("an offsetof member is not in a record"));
                    };
                    let field = types.tags[id]
                        .fields
                        .get()
                        .iter()
                        .find(|field| field.name.name == name.name)
                        .copied()
                        .ok_or_else(|| missing("an offsetof member is not retained"))?;
                    if let Some(base) = self.segment_offset(id, field.path.index, source)? {
                        offset = self.binary_inst(Opcode::Iadd, InstFlags::empty(), offset, base);
                    }
                    let constant = self.iconst(Type::I64, i128::from(field.offset));
                    offset = self.binary_inst(Opcode::Iadd, InstFlags::empty(), offset, constant);
                    ty = field.ty;
                },
                | OffsetMember::Index(_) => {
                    let TypeKind::Array(element, _) = self.unit.sema.types.kind(ty) else {
                        return Err(missing("an offsetof index is not of an array"));
                    };
                    let item = indices
                        .next()
                        .ok_or_else(|| missing("an offsetof index is not evaluated"))?;
                    let item = self.settle(item);
                    let signed = self.repr(item.ty, source)?.signed();
                    let index = self.value(item, source)?;
                    let index = self.extend(index, signed, Type::I64);
                    let size = self.runtime_size(element, source)?;
                    let product = self.binary_inst(Opcode::Imul, InstFlags::empty(), index, size);
                    offset = self.binary_inst(Opcode::Iadd, InstFlags::empty(), offset, product);
                    ty = element;
                },
            }
        }
        let result = self.value_type(instance.result_type, source)?;
        let offset = self.extend(offset, false, result);
        self.push_item(Operand::Value(offset), instance.result_type);
        Ok(())
    }

    /// The IR takes the address of `va_list` storage on both target families.
    /// Its pointer representation on Win64 is therefore not read as a value.
    /// C99: §7.15.1, pp. 249-251; PDF pp. 261-263.
    fn finish_varargs(
        &mut self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
    ) -> Result<(), LoweringError> {
        let CommonBuiltin::Varargs(operation) = instance.operation else {
            return Err(LoweringError::missing(
                "varargs operation is absent",
                e.source_vectors,
            ));
        };
        let source = e.source_vectors;
        let second = (operation == VaOperation::Copy).then(|| self.pop());
        let first = self.pop();
        let first = self.va_list_address(first, &instance.operands[0], source)?;
        let ty = instance.result_type;
        let operand = if operation == VaOperation::Arg {
            // GNU: a record of variable size travels by invisible
            // reference; the argument is the address of the caller's copy.
            if types::variable_size(&self.unit.sema.types, ty) {
                let address = self.convert(Opcode::VaArg, Type::Ptr, first);
                self.push_item(Operand::Aggregate(address), ty);
                return Ok(());
            }
            if types::repr(&self.unit.sema.types, ty)
                .is_ok_and(|r| matches!(r, types::Repr::Aggregate | types::Repr::Complex { .. }))
                || types::limb_argument(&self.unit.sema.types, ty)
            {
                let signature = self
                    .unit
                    .signature_of(
                        [ty],
                        ty,
                        false,
                        self.unit.command_line_vectors(),
                        self.scratch,
                    )
                    .map_err(|kind| super::module_items::at(kind, source))?;
                let signature = crate::ir::Signature {
                    params: &signature.params[1..],
                    aggregates: &[crate::ir::AggregateParam {
                        index: 0,
                        abi:   signature.param_abi(1).expect("aggregate argument"),
                    }],
                    noundef: &[],
                    ..signature
                };
                let sig = self.unit.module.intern(signature);
                let address = self.inst(InstData::VaArgAggregate { sig, list: first }, Type::Ptr);
                let operand = if matches!(
                    types::repr(&self.unit.sema.types, ty),
                    Ok(types::Repr::Complex { .. })
                ) {
                    self.load_complex(address, ty, source)?
                } else if types::limb_argument(&self.unit.sema.types, ty) {
                    Operand::Value(self.load_limbs(address, ty, source)?)
                } else {
                    Operand::Aggregate(address)
                };
                self.push_item(operand, ty);
                return Ok(());
            }
            let representation = self.repr(ty, source)?;
            let result_type = self.value_type(ty, source)?;
            let value = self.convert(Opcode::VaArg, result_type, first);
            Operand::Value(self.normalize(value, representation))
        } else {
            let data = if let Some(second) = second {
                InstData::Binary {
                    opcode: Opcode::VaCopy,
                    ty:     Type::Ptr,
                    flags:  InstFlags::empty(),
                    args:   [
                        first,
                        self.va_list_address(second, &instance.operands[1], source)?,
                    ],
                }
            } else {
                InstData::Unary {
                    opcode: if matches!(operation, VaOperation::Start | VaOperation::StartAt) {
                        Opcode::VaStart
                    } else {
                        Opcode::VaEnd
                    },
                    ty:     Type::Ptr,
                    arg:    first,
                }
            };
            _ = self.draft.push(Op::Inst(data), None);
            Operand::Void
        };
        self.push_item(operand, ty);
        Ok(())
    }

    /// Whether `e` is a `__builtin_constant_p` that the optimizer answers:
    /// semantic analysis found its operand no constant yet and of the form
    /// whose value may be computed where the source evaluates nothing
    /// (`Analyzer::speculatable_query_operand`, the one predicate; this
    /// reads its mark), and the optimizer will run on this module.
    /// GNU extension: GCC manual, "Other Builtins", `__builtin_constant_p`.
    fn late_constant_query(
        &self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
    ) -> Result<bool, LoweringError> {
        Ok(instance.operation == CommonBuiltin::Constant
            && self.unit.late_constant_queries
            && instance.operands.len() == 1
            && matches!(instance.integer, Some(value) if value.is_zero())
            && self.info(e)?.late_query)
    }

    /// Emits `is_constant` on the operand's value, widened to the `int`
    /// the builtin returns. An operand that is not one integer or floating
    /// value (a `_BitInt` wider than 128 bits) is no constant: zero.
    fn finish_constant_query(
        &mut self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
    ) -> Result<(), LoweringError> {
        let mut item = self
            .operands
            .pop()
            .ok_or_else(|| LoweringError::missing("a query operand", e.source_vectors))?;
        let start = self
            .query_starts
            .pop()
            .ok_or_else(|| LoweringError::missing("a query's start", e.source_vectors))?;
        // The operand was typed unevaluated, so an lvalue has no recorded
        // conversion: read it here. An atomic object's read is an
        // operation of its own, which the query does not perform.
        if let Operand::Place(place) = item.operand {
            item = if matches!(self.unit.sema.types.kind(item.ty), TypeKind::Atomic(_)) {
                Item {
                    operand: Operand::Void,
                    ty:      item.ty,
                }
            } else {
                self.read(place, item.ty, item.ty, e.source_vectors)?
            };
        }
        let item = self.settle(item);
        let answer = match item.operand {
            | Operand::Value(_) | Operand::Truth(_) => {
                let arg = self.value(item, e.source_vectors)?;
                debug_assert!(
                    self.speculatable_since(start),
                    "the operand of a late constant query lowered code that the source does not \
                     evaluate"
                );
                let ty = self.draft.value_type(arg);
                if ty.is_int() || ty.is_float() {
                    let query = self.inst(InstData::IsConstant { arg }, Type::I1);
                    self.extend(query, false, Type::I32)
                } else {
                    self.iconst(Type::I32, 0)
                }
            },
            | _ => self.iconst(Type::I32, 0),
        };
        self.push_item(Operand::Value(answer), instance.result_type);
        Ok(())
    }

    /// Whether everything lowered since `start` (a block and its
    /// instruction count) went into that block, which is still the current
    /// one, and may run where the program runs nothing: constants,
    /// addresses of stack slots and of string literals, non-volatile loads,
    /// comparisons, `is_constant` queries,
    /// conversions and arithmetic, a division only by a constant that is
    /// not 0 and, if the division is signed, not -1. The operand of a late
    /// `__builtin_constant_p` is such code by
    /// `Analyzer::speculatable_query_operand`.
    fn speculatable_since(&self, (block, count): (crate::ir::Block, usize)) -> bool {
        use crate::ir::Entity as _;
        if self.draft.current() != block {
            return false;
        }
        self.draft.blocks[block.index()].insts[count..]
            .iter()
            .all(|entry| match &entry.0 {
                | Op::Iconst(..) | Op::Fconst(..) => true,
                | Op::Inst(data) => self.speculatable_inst(data),
                | _ => false,
            })
    }

    /// Whether `data` may run where the program runs nothing
    /// ([`Self::speculatable_since`]).
    fn speculatable_inst(&self, data: &InstData) -> bool {
        match *data {
            // `INT_MIN / -1` overflows; an unsigned division by a nonzero
            // constant never traps (`safe_divisor` in semantic analysis).
            | InstData::Binary {
                opcode: opcode @ (Opcode::Sdiv | Opcode::Srem | Opcode::Udiv | Opcode::Urem),
                ty,
                args: [_, divisor],
                ..
            } => self.draft.constant(divisor).is_some_and(|divisor| {
                let bits = divisor.cast_unsigned() & ty.mask();
                bits != 0 && (matches!(opcode, Opcode::Udiv | Opcode::Urem) || bits != ty.mask())
            }),
            | InstData::Binary { opcode, .. } => opcode != Opcode::VaCopy,
            | InstData::Unary { opcode, .. } =>
                opcode == Opcode::Fneg
                    || opcode == Opcode::Freeze
                    || opcode.is_conversion()
                    || opcode.is_bit_unary(),
            | InstData::Load { flags, .. } => !flags.contains(InstFlags::VOLATILE),
            | InstData::IntCompare { .. }
            | InstData::FloatCompare { .. }
            | InstData::Select { .. }
            | InstData::Const { .. }
            | InstData::WideConst { .. }
            | InstData::StackAddr { .. }
            | InstData::GlobalAddr { .. }
            | InstData::IsConstant { .. } => true,
            | _ => false,
        }
    }

    /// An array parameter has already decayed to the caller's list address.
    /// Win64's pointer list instead requires the address of its cursor.
    /// C99: §7.15.1p1, p. 249; PDF p. 261.
    fn va_list_address(
        &mut self,
        item: Item,
        operand: &BuiltinOperand<'tu>,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Value, LoweringError> {
        if operand.evaluation == ArgumentEvaluation::AdjustedPointer {
            let item = if let Operand::Place(place) = item.operand {
                self.read(place, item.ty, item.ty, source)?
            } else {
                item
            };
            return self.value(item, source);
        }
        match item.operand {
            | Operand::Place(super::Place::Memory(value)) | Operand::Value(value) => Ok(value),
            | _ => Err(LoweringError::missing("va_list has no storage", source)),
        }
    }

    /// The refusal of a call of a reserved `__builtin_` name semantic
    /// analysis has no contract for, whose result type it could not
    /// analyze: by name where GCC has the builtin. The call may be `e` or
    /// an operand of the operators `e` applies, whose type it leaves
    /// unanalyzed in turn (`__builtin_stack_save () != 0`).
    pub(super) fn opaque_builtin(&self, e: &'tu Expression<'tu>) -> Option<LoweringError> {
        use crate::translation_phases::parsing::syntax::ExpressionType as E;
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                // As in `(void) __builtin_apply_args ()`, whose cast has no
                // type either, and an operand whose type `sizeof` or
                // `_Alignof` asks for.
                | E::Parenthesized {
                    expression: operand,
                }
                | E::Cast {
                    operand_expression: operand,
                    ..
                }
                | E::Unary {
                    operand_expression: operand,
                    ..
                }
                | E::SizeofExpr(operand)
                | E::AlignofExpr(operand) => work.push(operand),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(right_expression);
                    work.push(left_expression);
                },
                // `x ? __builtin_stack_save () : 0`.
                | E::Conditional(conditional) | E::OmittedConditional(conditional) => {
                    work.push(conditional.else_expression);
                    work.push(conditional.then_expression);
                    work.push(conditional.condition_expression);
                },
                | _ =>
                    if let Some(refusal) = self.opaque_builtin_call(e) {
                        return Some(refusal);
                    },
            }
        }
        None
    }

    /// [`Self::opaque_builtin`] for `e` itself.
    fn opaque_builtin_call(&self, e: &'tu Expression<'tu>) -> Option<LoweringError> {
        let crate::translation_phases::semantic_analysis::Callee::Builtin {
            binding: Some(binding),
            instance: None,
            ..
        } = self.unit.sema.call_facts(e)?.callee
        else {
            return None;
        };
        let data = self.unit.sema.bindings[binding];
        (data.origin
            == crate::translation_phases::semantic_analysis::BindingOrigin::OpaqueIntrinsic)
            .then(|| {
                let name = self.unit.context.string_cache.at(data.name.name);
                super::module_items::at(
                    super::LoweringErrorKind::UnsupportedBuiltin(crate::builtins::unimplemented(
                        name,
                    )),
                    e.source_vectors,
                )
            })
    }

    /// Dispatch only the semantic instance. Semantic-only and unsupported
    /// family operations retain none and continue as unsupported calls.
    pub(super) fn schedule_builtin(
        &mut self,
        e: &'tu Expression<'tu>,
    ) -> Result<bool, LoweringError> {
        let call = self.unit.sema.call_facts(e).ok_or_else(|| {
            LoweringError::missing("call facts are not retained", e.source_vectors)
        })?;
        let crate::translation_phases::semantic_analysis::Callee::Builtin {
            binding, instance, ..
        } = call.callee
        else {
            return Ok(false);
        };
        let Some(instance) = instance else {
            if binding.is_some_and(|binding| {
                self.unit.sema.bindings[binding]
                    .origin
                    .descriptor()
                    .is_some_and(|descriptor| descriptor.operation.retains_instance())
            }) {
                return Err(LoweringError::missing(
                    "checked named builtin is not retained",
                    e.source_vectors,
                ));
            }
            return Ok(false); // A family or opaque reserved builtin.
        };
        if matches!(
            instance.operation,
            CommonBuiltin::Library
                | CommonBuiltin::FloatConstant(
                    _,
                    crate::builtins::SpecialValue::QuietNan
                        | crate::builtins::SpecialValue::SignalingNan
                )
        ) {
            return Ok(false);
        }
        self.schedule_instance(e, instance)?;
        Ok(true)
    }

    fn schedule_instance(
        &mut self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
    ) -> Result<(), LoweringError> {
        let descriptor = instance.descriptor.descriptor();
        if instance.operation != descriptor.operation || instance.effects != descriptor.effects {
            return Err(LoweringError::missing(
                "checked builtin contract is inconsistent",
                e.source_vectors,
            ));
        }
        // A run-time `offsetof` evaluates its array indices in order.
        if instance.operation == CommonBuiltin::Offsetof {
            let ExpressionType::Builtin(builtin) = e.kind else {
                return Err(LoweringError::missing(
                    "an offsetof is not a builtin expression",
                    e.source_vectors,
                ));
            };
            self.tasks.push(Task::FinishBuiltin(e, instance));
            for member in builtin.members.iter().rev() {
                if let OffsetMember::Index(index) = *member {
                    self.tasks.push(Task::Evaluate(index));
                }
            }
            return Ok(());
        }
        // The chain is evaluated first, then the call, which takes it.
        if instance.operation == CommonBuiltin::StaticChainCall {
            let (Some(call), Some(chain)) = (
                instance
                    .operands
                    .first()
                    .and_then(|operand| operand.expression),
                instance
                    .operands
                    .get(1)
                    .and_then(|operand| operand.expression),
            ) else {
                return Err(LoweringError::missing(
                    "a static chain call's operands are not retained",
                    e.source_vectors,
                ));
            };
            // GCC takes the call in parentheses.
            self.tasks.push(Task::FinishBuiltin(e, instance));
            self.tasks.push(Task::Evaluate(call));
            self.tasks.push(Task::StaticChain(strip_parentheses(call)));
            self.tasks.push(Task::Evaluate(chain));
            return Ok(());
        }
        if !(descriptor.arity.0..=descriptor.arity.1).contains(&instance.operands.len()) {
            return Err(LoweringError::missing(
                "checked builtin operands are not retained",
                e.source_vectors,
            ));
        }
        self.tasks.push(Task::FinishBuiltin(e, instance));
        // A query the optimizer answers needs its operand's value, which
        // has no side effects.
        if self.late_constant_query(e, instance)?
            && let Some(operand) = instance.operands[0].expression
        {
            let block = self.draft.current();
            let count = {
                use crate::ir::Entity as _;
                self.draft.blocks[block.index()].insts.len()
            };
            self.query_starts.push((block, count));
            self.tasks.push(Task::Evaluate(operand));
            return Ok(());
        }
        for operand in instance.operands.iter().rev() {
            let Some(expression) = operand.expression else {
                if operand.evaluation != ArgumentEvaluation::Type {
                    return Err(LoweringError::missing(
                        "a checked builtin operand is not retained",
                        e.source_vectors,
                    ));
                }
                continue;
            };
            match operand.evaluation {
                | ArgumentEvaluation::Value => self.tasks.push(Task::Evaluate(expression)),
                | ArgumentEvaluation::StorageAddress | ArgumentEvaluation::AdjustedPointer =>
                    self.tasks.push(Task::EvaluateRaw(expression)),
                | ArgumentEvaluation::EffectsOnly => self.tasks.push(Task::BuiltinEffects(
                    expression,
                    crate::translation_phases::semantic_analysis::EffectContext::Value,
                )),
                | ArgumentEvaluation::Unevaluated | ArgumentEvaluation::Type => {},
            }
        }
        Ok(())
    }

    /// The chain a `__builtin_call_with_static_chain` passes to the call
    /// `call`, taken from the pending chains, the latest first.
    pub(super) fn take_static_chain(&mut self, call: &'tu Expression<'tu>) -> Option<Value> {
        let index = self
            .static_chains
            .iter()
            .rposition(|&(pending, _)| std::ptr::eq(pending, call))?;
        Some(self.static_chains.remove(index).1)
    }

    /// Completes one intrinsic from its evaluated scalar operands.
    /// GNU extension: GCC manuals linked in this module's documentation.
    pub(super) fn finish_builtin(
        &mut self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
    ) -> Result<(), LoweringError> {
        let builtin = instance.operation;
        // The call's result is the builtin's, on the stack.
        if builtin == CommonBuiltin::StaticChainCall {
            let call = instance
                .operands
                .first()
                .and_then(|operand| operand.expression)
                .map(strip_parentheses);
            return match call.and_then(|call| self.take_static_chain(call)) {
                | Some(_) => Err(LoweringError::missing(
                    "a static chain call made no call",
                    e.source_vectors,
                )),
                | None => Ok(()),
            };
        }
        if matches!(builtin, CommonBuiltin::Varargs(_)) {
            return self.finish_varargs(e, instance);
        }
        if self.late_constant_query(e, instance)? {
            return self.finish_constant_query(e, instance);
        }
        if builtin == CommonBuiltin::Offsetof {
            return self.finish_offsetof(e, instance);
        }
        let count = instance
            .operands
            .iter()
            .filter(|operand| {
                matches!(
                    operand.evaluation,
                    ArgumentEvaluation::Value
                        | ArgumentEvaluation::StorageAddress
                        | ArgumentEvaluation::AdjustedPointer
                )
            })
            .count();
        let start = self.operands.len() - count;
        // `__builtin_fpclassify` has the most operands, six.
        let mut items = [Item {
            operand: Operand::Void,
            ty:      instance.result_type,
        }; 6];
        // Only a variadic builtin that ignores its arguments' values has
        // more (`__builtin_apply_args (...)`): they are evaluated already.
        let count = count.min(items.len());
        items[..count].copy_from_slice(&self.operands[start..start + count]);
        self.operands.truncate(start);
        // GCC's comparison macros read the excess of half operands, as its
        // relational operators do (`floating_builtin`).
        let keeps_excess = self.half_in_float()
            && matches!(
                builtin,
                CommonBuiltin::Float(crate::builtins::FloatOperation::Compare(_), _)
            )
            && items[..count]
                .iter()
                .all(|item| self.half(item.ty).is_some());
        if !keeps_excess {
            for item in &mut items[..count] {
                *item = self.settle(*item);
            }
        }
        let source = e.source_vectors;
        let result = match builtin {
            | CommonBuiltin::Atomic(atomic) =>
                self.finish_atomic(e, instance, atomic, &items[..count])?,
            | CommonBuiltin::Varargs(_)
            | CommonBuiltin::Library
            | CommonBuiltin::Offsetof
            | CommonBuiltin::StaticChainCall =>
                return Err(LoweringError::missing(
                    "varargs must use keyword scheduling",
                    source,
                )),
            | CommonBuiltin::Semantic(_) | CommonBuiltin::Family(_) =>
                return Err(LoweringError::missing(
                    "family builtins retain no checked instance",
                    source,
                )),
            // A pack that no call passes on, or its length outside a copy.
            // GNU extension: GCC manual, "Constructing Calls".
            | CommonBuiltin::ArgumentPack(false) =>
                return Err(super::module_items::at(
                    super::LoweringErrorKind::InvalidArgumentPack(false),
                    source,
                )),
            | CommonBuiltin::ArgumentPack(true) => self.pack_length(source)?,
            | CommonBuiltin::Complex => {
                let pair = [self.value(items[0], source)?, self.value(items[1], source)?];
                self.complex_pair(pair)
            },
            | CommonBuiltin::Constant => {
                let value = self.iconst(
                    Type::I32,
                    instance.integer.expect("typed constant query").value,
                );
                Operand::Value(value)
            },
            | CommonBuiltin::ObjectSize(_) => {
                let size = self
                    .unit
                    .sema
                    .function_extensions
                    .object_size(e)
                    .ok_or_else(|| {
                        LoweringError::missing("object size facts are not retained", source)
                    })?;
                let pointer = if count == 0 {
                    None
                } else {
                    Some(self.value(items[0], source)?)
                };
                Operand::Value(self.emit_object_size(size, pointer, source)?)
            },
            // Clang adds `!unpredictable` metadata to a branch on
            // `__builtin_unpredictable`, which the IR has no place for.
            | CommonBuiltin::Expect(_)
            | CommonBuiltin::Unpredictable
            | CommonBuiltin::Aligned
            | CommonBuiltin::ExtractReturnAddress
            | CommonBuiltin::AssocBarrier => items[0].operand,
            // Only the current frame has a defined address everywhere; GCC
            // calls outer levels unpredictable, and walks the frame-pointer
            // chain for them, as this does on Linux: each x86-64 frame
            // address holds the caller's, and the return address is the
            // word after it. A function that asks keeps a frame pointer
            // linked to its caller's in the LLVM and native back ends, as
            // GCC's and Clang's do. Its callers keep theirs only when
            // unoptimized or under `-fno-omit-frame-pointer`, so a level
            // past one that omits it is as unpredictable as in GCC. GNU
            // extension: GCC "Return Address".
            // <https://gcc.gnu.org/onlinedocs/gcc/Return-Address.html>
            | CommonBuiltin::Address(return_address) => {
                let level = match instance.operands[0].expression {
                    | Some(level) => self.info(level)?.integer.map(|level| level.value),
                    | None => None,
                };
                let target = self.unit.target;
                let chained = matches!(
                    target,
                    crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
                );
                let wasm = matches!(
                    target,
                    crate::target::Target::Wasm32Unknown | crate::target::Target::Wasm32Wasi
                );
                match level {
                    | Some(0) => Operand::Value(self.nullary(if return_address {
                        Opcode::ReturnAddress
                    } else {
                        Opcode::FrameAddress
                    })),
                    // WebAssembly keeps no caller's frame in linear memory, so
                    // an outer frame address is null, as Clang's WebAssembly
                    // back end makes it; an outer return address stays
                    // refused below.
                    | Some(1..=OUTER_FRAMES) if wasm && !return_address =>
                        Operand::Value(self.nullary(Opcode::Null)),
                    | Some(1..=OUTER_FRAMES) if !chained =>
                        return Err(LoweringError::unsupported(
                            super::Construct::OuterFrameTarget,
                            source,
                        )),
                    | Some(outer @ 1..=OUTER_FRAMES) => {
                        let mut frame = self.nullary(Opcode::FrameAddress);
                        for _ in 0..outer {
                            frame = self.load_frame_word(frame);
                        }
                        Operand::Value(if return_address {
                            let word = self.offset_address(frame, 8);
                            self.load_frame_word(word)
                        } else {
                            frame
                        })
                    },
                    | _ =>
                        return Err(LoweringError::unsupported(
                            super::Construct::OuterFrameLevel,
                            source,
                        )),
                }
            },
            // Debug-information annotations do not execute.
            // x86 keeps instruction fetch coherent with stores, so
            // `__builtin___clear_cache` needs nothing either.
            | CommonBuiltin::Prefetch | CommonBuiltin::Annotation | CommonBuiltin::ClearCache =>
                Operand::Void,
            | CommonBuiltin::CpuInit => self.cpu_init(source)?,
            | CommonBuiltin::CpuQuery(processor) => self.cpu_query(instance, processor, source)?,
            | CommonBuiltin::ReadTimestamp
            | CommonBuiltin::FltRounds
            | CommonBuiltin::DenormalsAreZero => {
                let (opcode, ty) = environment_read(builtin);
                Operand::Value(self.inst(InstData::Nullary { opcode, ty }, ty))
            },
            // GCC orders these against memory accesses, and so does a memory
            // clobber. GCC manual, "x86 Built-in Functions".
            | CommonBuiltin::X86Instruction(instruction) => {
                let asm = self.scratch.alloc(crate::ir::InlineAsm {
                    template:     instruction,
                    operands:     &[],
                    clobbers:     crate::ir::AsmClobbers {
                        memory: true,
                        ..Default::default()
                    },
                    side_effects: true,
                    jumps:        false,
                });
                _ = self.draft.push(Op::InlineAsm(asm, &[]), None);
                Operand::Void
            },
            // Microsoft `__debugbreak` traps to a debugger and may continue.
            | CommonBuiltin::DebugTrap => {
                _ = self.draft.push(
                    Op::Inst(InstData::Nullary {
                        opcode: Opcode::DebugTrap,
                        ty:     Type::Ptr,
                    }),
                    None,
                );
                Operand::Void
            },
            // Microsoft `__assume(0)` marks the point unreachable, and any
            // other operand is a promise for the optimizer; one with side
            // effects was left unevaluated, and promises nothing.
            // MSVC extension: Microsoft Learn, "__assume".
            | CommonBuiltin::Assume => {
                if count == 1 {
                    if instance.operands[0]
                        .integer
                        .is_some_and(|value| value.value == 0)
                    {
                        self.draft
                            .terminate_and_continue_dead(Terminator::Unreachable);
                    } else {
                        let condition = self.truth(items[0], source)?;
                        _ = self.draft.push(
                            Op::Inst(InstData::Unary {
                                opcode: Opcode::Assume,
                                ty:     Type::I1,
                                arg:    condition,
                            }),
                            None,
                        );
                    }
                }
                Operand::Void
            },
            | CommonBuiltin::Unreachable | CommonBuiltin::Trap => {
                if builtin == CommonBuiltin::Unreachable {
                    self.check_unreachable(e);
                }
                if builtin == CommonBuiltin::Trap {
                    _ = self.draft.push(
                        Op::Inst(InstData::Nullary {
                            opcode: Opcode::Trap,
                            ty:     Type::Ptr,
                        }),
                        None,
                    );
                }
                self.draft
                    .terminate_and_continue_dead(Terminator::Unreachable);
                Operand::Void
            },
            | CommonBuiltin::ClearPadding => {
                let pointer = self.value(items[0], source)?;
                let ty = instance.operation_type.ok_or_else(|| {
                    LoweringError::missing("clear_padding has no object type", source)
                })?;
                self.clear_padding(pointer, ty, source)?;
                Operand::Void
            },
            | CommonBuiltin::Setjmp => {
                let buffer = self.value(items[0], source)?;
                Operand::Value(self.builtin_setjmp(buffer))
            },
            | CommonBuiltin::ApplyArgs | CommonBuiltin::Apply | CommonBuiltin::ApplyReturn =>
                self.untyped_call(builtin, &items, e, source)?,
            // The value operand is the constant 1, which the resumed
            // `__builtin_setjmp` returns.
            | CommonBuiltin::Longjmp => {
                let buffer = self.value(items[0], source)?;
                _ = self.draft.push(
                    Op::Inst(InstData::Unary {
                        opcode: Opcode::SjljLongjmp,
                        ty:     Type::Ptr,
                        arg:    buffer,
                    }),
                    None,
                );
                self.draft
                    .terminate_and_continue_dead(Terminator::Unreachable);
                Operand::Void
            },
            | CommonBuiltin::Alloca => {
                let size = self.value(items[0], source)?;
                let size = self.extend(size, false, Type::I64);
                let object = self.dynamic_object(size, None);
                self.keep_stack();
                Operand::Value(object)
            },
            // The alignment operand is a constant power of two in bits;
            // GCC requires at least a byte's and gives at least `alloca`'s.
            | CommonBuiltin::AllocaAligned => {
                let bits = match instance.operands[1].expression {
                    | Some(bits) => self.info(bits)?.integer.and_then(Integer::to_u64),
                    | None => None,
                }
                .ok_or_else(|| {
                    LoweringError::missing("alloca alignment is not constant", source)
                })?;
                let align = Align::from_bytes((bits / 8).max(16))
                    .ok_or_else(|| LoweringError::unsupported(super::Construct::Builtin, source))?;
                let size = self.value(items[0], source)?;
                let size = self.extend(size, false, Type::I64);
                Operand::Value(self.dynamic_object(size, Some(align)))
            },
            | CommonBuiltin::ComplexPart(part) => {
                let [real, imaginary] = self.complex_parts(items[0], source)?;
                match part {
                    | ComplexPart::Real => Operand::Value(real),
                    | ComplexPart::Imaginary => Operand::Value(imaginary),
                    | ComplexPart::Conjugate => {
                        let ty = self.draft.value_type(imaginary);
                        let negated = self.convert(Opcode::Fneg, ty, imaginary);
                        self.complex_pair([real, negated])
                    },
                }
            },
            // As Clang lowers them: a move with the pointers swapped, a fill
            // with zero, and a copy returning the end of the destination.
            | CommonBuiltin::Memory(operation) => {
                let first = self.value(items[0], source)?;
                let second = self.value(items[1], source)?;
                let count = self.value(items[count - 1], source)?;
                let count = self.extend(count, false, Type::I64);
                let (opcode, flags, args) = match operation {
                    | MemoryBuiltin::Bcopy =>
                        (Opcode::Copy, InstFlags::MAY_OVERLAP, [second, first, count]),
                    | MemoryBuiltin::Bzero => {
                        let zero = self.iconst(Type::I8, 0);
                        (Opcode::Fill, InstFlags::empty(), [first, zero, count])
                    },
                    | MemoryBuiltin::Mempcpy =>
                        (Opcode::Copy, InstFlags::empty(), [first, second, count]),
                };
                _ = self.draft.push(
                    self.memory_op(InstData::MemoryRange {
                        opcode,
                        flags,
                        align: Align::BYTE,
                        args,
                    }),
                    None,
                );
                if operation == MemoryBuiltin::Mempcpy {
                    Operand::Value(self.ptr_add(first, count))
                } else {
                    Operand::Void
                }
            },
            // GCC's and Clang's expansion: the carry out of either addition
            // (or the borrow of either subtraction), so an incoming carry
            // other than 0 or 1 counts once.
            | CommonBuiltin::Carry(subtract, _) => {
                let a = self.value(items[0], source)?;
                let b = self.value(items[1], source)?;
                let carry = self.value(items[2], source)?;
                let (opcode, compare) = if subtract {
                    (Opcode::Isub, IntCC::Ugt)
                } else {
                    (Opcode::Iadd, IntCC::Ult)
                };
                let first = self.plain(opcode, a, b);
                let first_carry = self.icmp(compare, first, a);
                let result = self.plain(opcode, first, carry);
                let second_carry = self.icmp(compare, result, first);
                let carried = self.plain(Opcode::Or, first_carry, second_carry);
                let ty = self.draft.value_type(result);
                let carried = self.extend(carried, false, ty);
                let address = self.value(items[3], source)?;
                self.store(carried, address, instance.result_type, source)?;
                Operand::Value(result)
            },
            | CommonBuiltin::FloatConstant(_, special) => {
                if special.nan() {
                    return Err(LoweringError::missing(
                        "NaN constructor must use library scheduling",
                        source,
                    ));
                }
                if let Some(format) = self.decimal(instance.result_type) {
                    Operand::Value(self.decimal_infinity(format))
                } else {
                    let ty = self.value_type(instance.result_type, source)?;
                    let bits = super::floats::constant_parts((false, 0x7FFF, 1 << 63), ty)
                        .ok_or_else(|| {
                            LoweringError::unsupported(super::Construct::Builtin, source)
                        })?;
                    Operand::Value(self.fconst(ty, bits))
                }
            },
            | CommonBuiltin::Powi(_) => {
                let base = self.value(items[0], source)?;
                let exponent = self.value(items[1], source)?;
                let builtin = instance.descriptor.descriptor().spelling;
                Operand::Value(self.powi(base, exponent, builtin, source)?)
            },
            | CommonBuiltin::Rotate(width, right) => {
                let value = self.value(items[0], source)?;
                let count = self.value(items[1], source)?;
                let ty = self.draft.value_type(value);
                let mask = self.iconst(ty, i128::from(width - 1));
                let count = self.plain(Opcode::And, count, mask);
                let zero = self.iconst(ty, 0);
                let opposite = self.plain(Opcode::Isub, zero, count);
                let opposite = self.plain(Opcode::And, opposite, mask);
                let first =
                    self.plain(if right { Opcode::Lshr } else { Opcode::Shl }, value, count);
                let second = self.plain(
                    if right { Opcode::Shl } else { Opcode::Lshr },
                    value,
                    opposite,
                );
                Operand::Value(self.plain(Opcode::Or, first, second))
            },
            | CommonBuiltin::Bswap(_) => {
                let arg = self.value(items[0], source)?;
                let ty = self.draft.value_type(arg);
                if ty == Type::I128 {
                    // The swapped halves, exchanged: every back end swaps
                    // 64 bits.
                    let shift = self.iconst(Type::I128, 64);
                    let low = self.convert(Opcode::Trunc, Type::I64, arg);
                    let high = self.plain(Opcode::Lshr, arg, shift);
                    let high = self.convert(Opcode::Trunc, Type::I64, high);
                    let low = self.convert(Opcode::Bswap, Type::I64, low);
                    let high = self.convert(Opcode::Bswap, Type::I64, high);
                    let low = self.extend(low, false, Type::I128);
                    let high = self.extend(high, false, Type::I128);
                    let low = self.plain(Opcode::Shl, low, shift);
                    Operand::Value(self.plain(Opcode::Or, low, high))
                } else {
                    Operand::Value(self.convert(Opcode::Bswap, ty, arg))
                }
            },
            | CommonBuiltin::Bit(op, _) => {
                let arg = self.value(items[0], source)?;
                let ty = self.draft.value_type(arg);
                if matches!(op, BitOperation::Clz | BitOperation::Ctz) {
                    self.check_bit_count(e, arg, op == BitOperation::Clz);
                }
                let count = match op {
                    | BitOperation::Clz => self.convert(Opcode::Clz, ty, arg),
                    | BitOperation::Ctz => self.convert(Opcode::Ctz, ty, arg),
                    | BitOperation::Popcount => self.convert(Opcode::Popcount, ty, arg),
                    | BitOperation::Parity => {
                        let count = self.convert(Opcode::Popcount, ty, arg);
                        let one = self.iconst(ty, 1);
                        self.plain(Opcode::And, count, one)
                    },
                    | BitOperation::Ffs => {
                        let count = self.convert(Opcode::CtzDefined, ty, arg);
                        let one = self.iconst(ty, 1);
                        let next = self.plain(Opcode::Iadd, count, one);
                        let zero = self.iconst(ty, 0);
                        let nonzero = self.icmp(IntCC::Ne, arg, zero);
                        self.choose(nonzero, next, zero)
                    },
                    | BitOperation::Clrsb => {
                        let shift = self.iconst(ty, i128::from(ty.bits() - 1));
                        let sign = self.plain(Opcode::Ashr, arg, shift);
                        let bits = self.plain(Opcode::Xor, arg, sign);
                        let count = self.convert(Opcode::ClzDefined, ty, bits);
                        let one = self.iconst(ty, 1);
                        self.plain(Opcode::Isub, count, one)
                    },
                };
                Operand::Value(self.extend(count, false, Type::I32))
            },
            | CommonBuiltin::GenericBit(operation) =>
                self.generic_bit(operation, instance, &items[..count], source)?,
            | CommonBuiltin::Float(crate::builtins::FloatOperation::Isfpclass, _) => {
                let mask = instance.operands[1]
                    .integer
                    .and_then(|mask| u16::try_from(mask.value).ok())
                    .ok_or_else(|| {
                        LoweringError::missing("an fpclass mask is not constant", source)
                    })?;
                let operand = instance.operation_type.ok_or_else(|| {
                    LoweringError::missing("a floating builtin has no operand type", source)
                })?;
                let value = self.value(items[0], source)?;
                Operand::Value(self.isfpclass(value, operand, mask, source)?)
            },
            | CommonBuiltin::Float(operation, _) => self.floating_builtin(
                operation,
                &items[..count],
                instance.operation_type.ok_or_else(|| {
                    LoweringError::missing("a floating builtin has no operand type", source)
                })?,
                source,
            )?,
            | CommonBuiltin::Overflow(op, _, predicate) => {
                let destination = instance.operation_type.ok_or_else(|| {
                    LoweringError::missing("overflow destination is absent", source)
                })?;
                let width = if predicate {
                    instance.operands[2].bit_field
                } else {
                    None
                };
                if [items[0].ty, items[1].ty, destination]
                    .into_iter()
                    .any(|ty| self.wide_bit_int(ty).is_some())
                {
                    let (result, overflow) =
                        self.wide_overflow(op, items[0], items[1], destination, source)?;
                    if !predicate {
                        let address = self.value(items[2], source)?;
                        let place = Item {
                            operand: Operand::Place(super::Place::Memory(address)),
                            ty:      destination,
                        };
                        _ = self.write(place, result, source)?;
                    }
                    let overflow = self.extend(overflow, false, Type::I8);
                    self.push_item(Operand::Value(overflow), instance.result_type);
                    return Ok(());
                }
                let (result, overflow) =
                    self.overflow(op, items[0], items[1], destination, width, source)?;
                if !predicate {
                    let address = self.value(items[2], source)?;
                    self.store(result, address, destination, source)?;
                }
                Operand::Value(self.extend(overflow, false, Type::I8))
            },
        };
        self.push_item(result, instance.result_type);
        Ok(())
    }

    /// Infinite precision arithmetic uses unsigned magnitudes and sign bits.
    /// A carry means the magnitude exceeds 128 bits and cannot fit any C type.
    /// The wrapped result is nevertheless stored on overflow, as GCC requires.
    /// GNU extension: GCC "Integer Overflow Builtins".
    fn overflow(
        &mut self,
        op: OverflowOperation,
        a: Item,
        b: Item,
        destination: TypeId,
        bit_width: Option<u32>,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<(Value, Value), LoweringError> {
        let (an, av) = self.magnitude(a, source)?;
        let (mut bn, bv) = self.magnitude(b, source)?;
        let zero = self.iconst(Type::I128, 0);
        let false_value = self.iconst(Type::I1, 0);
        let true_value = self.iconst(Type::I1, 1);
        if op == OverflowOperation::Sub {
            bn = self.plain(Opcode::Xor, bn, true_value);
        }
        let (negative, magnitude, carry) = if op == OverflowOperation::Mul {
            let sign = self.plain(Opcode::Xor, an, bn);
            let value = self.plain(Opcode::Imul, av, bv);
            let carry = if self.value_type(a.ty, source)?.bits() <= 64
                && self.value_type(b.ty, source)?.bits() <= 64
            {
                // Two magnitudes below 2^64 multiply within 128 bits.
                false_value
            } else if self.unit.target.is_wasm() {
                // The WebAssembly back end has no 128-bit `umul_overflow`:
                // the product wrapped if dividing it by a nonzero `av`
                // does not give `bv` back.
                let one = self.iconst(Type::I128, 1);
                let zero_a = self.icmp(IntCC::Eq, av, zero);
                let divisor = self.choose(zero_a, one, av);
                let quotient = self.plain(Opcode::Udiv, value, divisor);
                let differs = self.icmp(IntCC::Ne, quotient, bv);
                let nonzero_a = self.plain(Opcode::Xor, zero_a, true_value);
                self.plain(Opcode::And, differs, nonzero_a)
            } else {
                self.overflow_inst(Opcode::UmulOverflow, av, bv)
            };
            (sign, value, carry)
        } else {
            let same = self.icmp(IntCC::Eq, an, bn);
            let less = self.icmp(IntCC::Ult, av, bv);
            let sum = self.plain(Opcode::Iadd, av, bv);
            let sum_carry = self.overflow_inst(Opcode::UaddOverflow, av, bv);
            // |av - bv| without branches: the wrapped difference, negated
            // through an all-ones mask when av < bv. A select between
            // `av - bv` and `bv - av` is LLVM's unsigned absolute
            // difference, which LLVM 23 at -O0 computes wrongly for i128
            // when one operand is all ones (`UINT128_MAX - 0` gave 1; GCC's
            // c-c++-common/torture/builtin-arith-overflow-6.c).
            let ab = self.plain(Opcode::Isub, av, bv);
            let mask = self.extend(less, true, Type::I128);
            let flipped = self.plain(Opcode::Xor, ab, mask);
            let difference = self.plain(Opcode::Isub, flipped, mask);
            let difference_sign = self.choose(less, bn, an);
            (
                self.choose(same, an, difference_sign),
                self.choose(same, sum, difference),
                self.choose(same, sum_carry, false_value),
            )
        };
        let repr = self.repr(destination, source)?;
        let ty = self.value_type(destination, source)?;
        // A narrow bit-precise destination holds only its width.
        let bits = bit_width.unwrap_or(repr.narrow().map_or(ty.bits(), |(_, _, width)| width));
        let limit = if repr.signed() {
            let negative_limit = self.iconst(Type::I128, i128::MIN >> (128 - bits));
            // Use unsigned magnitude, not the negative two's-complement limit.
            let negative_limit = self.plain(Opcode::Isub, zero, negative_limit);
            let one = self.iconst(Type::I128, 1);
            let positive_limit = self.plain(Opcode::Isub, negative_limit, one);
            self.choose(negative, negative_limit, positive_limit)
        } else {
            self.iconst(
                Type::I128,
                if bits == 128 {
                    -1
                } else {
                    i128::from_le_bytes((u128::MAX >> (128 - bits)).to_le_bytes())
                },
            )
        };
        let too_large = self.icmp(IntCC::Ugt, magnitude, limit);
        let mut overflow = self.plain(Opcode::Or, carry, too_large);
        if !repr.signed() {
            let nonzero = self.icmp(IntCC::Ne, magnitude, zero);
            let negative_nonzero = self.plain(Opcode::And, negative, nonzero);
            overflow = self.plain(Opcode::Or, overflow, negative_nonzero);
        }
        let negated = self.plain(Opcode::Isub, zero, magnitude);
        let value = self.choose(negative, negated, magnitude);
        let value = self.extend(value, false, ty);
        Ok((self.normalize(value, repr), overflow))
    }

    fn magnitude(
        &mut self,
        item: Item,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<(Value, Value), LoweringError> {
        let signed = self.repr(item.ty, source)?.signed();
        let value = self.value(item, source)?;
        let value = self.extend(value, signed, Type::I128);
        let zero = self.iconst(Type::I128, 0);
        let negative = if signed {
            self.icmp(IntCC::Slt, value, zero)
        } else {
            self.iconst(Type::I1, 0)
        };
        let negated = self.plain(Opcode::Isub, zero, value);
        Ok((negative, self.choose(negative, negated, value)))
    }

    pub(super) fn overflow_inst(&mut self, opcode: Opcode, a: Value, b: Value) -> Value {
        self.inst(
            InstData::Binary {
                opcode,
                ty: self.draft.value_type(a),
                flags: InstFlags::empty(),
                args: [a, b],
            },
            Type::I1,
        )
    }

    /// The word a frame or return address slot of the frame-pointer chain
    /// holds at `address`.
    fn load_frame_word(&mut self, address: Value) -> Value {
        self.inst(
            InstData::Load {
                ty:    Type::Ptr,
                flags: InstFlags::empty(),
                align: Align::from_bytes(8).expect("a word's alignment"),
                tag:   None,
                addr:  address,
            },
            Type::Ptr,
        )
    }

    /// GCC's `__builtin_setjmp` as Clang emits it: the frame address in
    /// word 0 of the buffer and the stack position in word 2, then
    /// `sjlj_setjmp`, which saves the resume address in word 1 and returns
    /// 0, or 1 when `__builtin_longjmp` resumes it. GNU extension: GCC
    /// manual, "Nonlocal Gotos".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html>
    fn builtin_setjmp(&mut self, buffer: Value) -> Value {
        let frame = self.nullary(Opcode::FrameAddress);
        self.store_word(frame, buffer);
        let stack = self.nullary(Opcode::StackSave);
        let offset = self.iconst(Type::I64, 16);
        let stack_word = self.ptr_add(buffer, offset);
        self.store_word(stack, stack_word);
        self.inst(
            InstData::Unary {
                opcode: Opcode::SjljSetjmp,
                ty:     Type::I32,
                arg:    buffer,
            },
            Type::I32,
        )
    }

    /// Stores the pointer `value` in a buffer word at `address`.
    fn store_word(&mut self, value: Value, address: Value) {
        _ = self.draft.push(
            self.memory_op(InstData::Store {
                ty:    Type::Ptr,
                flags: InstFlags::empty(),
                align: Align::from_bytes(8).expect("a word's alignment"),
                tag:   None,
                args:  [value, address],
            }),
            None,
        );
    }

    fn plain(&mut self, opcode: Opcode, a: Value, b: Value) -> Value {
        self.binary_inst(opcode, InstFlags::empty(), a, b)
    }

    pub(super) fn choose(&mut self, condition: Value, yes: Value, no: Value) -> Value {
        let ty = self.draft.value_type(yes);
        self.inst(
            InstData::Select {
                ty,
                args: [condition, yes, no],
            },
            ty,
        )
    }
}

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// An object size as the target's `size_t`: the answer is computed in
    /// 64 bits, and a target with 32-bit pointers (WebAssembly) takes its
    /// low half, where `(size_t) -1` stays the unknown answer.
    /// GNU extension: GCC manual, "Object Size Checking".
    pub(super) fn emit_object_size(
        &mut self,
        size: crate::translation_phases::semantic_analysis::ObjectSize<'tu>,
        pointer: Option<Value>,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Value, LoweringError> {
        let value = self.object_size_i64(size, pointer, source)?;
        Ok(if self.unit.sema.types.target.pointer.size == 4 {
            self.convert(Opcode::Trunc, Type::I32, value)
        } else {
            value
        })
    }

    fn object_size_i64(
        &mut self,
        size: crate::translation_phases::semantic_analysis::ObjectSize<'tu>,
        pointer: Option<Value>,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Value, LoweringError> {
        use crate::translation_phases::semantic_analysis::ObjectSize;
        let (size, offset, cap) = match size {
            | ObjectSize::Constant(value) => return Ok(self.iconst(Type::I64, i128::from(value))),
            | ObjectSize::Dynamic { ty, offset, cap } =>
                (self.runtime_size(ty, source)?, offset, cap),
            | ObjectSize::Remainder {
                base,
                ty,
                extended,
                cap,
            } => {
                let info = *self.info(base)?;
                let item = if matches!(base.kind, ExpressionType::StringLiteral(_)) {
                    let global = self.unit.string(base)?;
                    let address = self.inst(InstData::GlobalAddr { global }, Type::Ptr);
                    Item {
                        operand: Operand::Place(super::work::Place::Memory(address)),
                        ty:      info.ty,
                    }
                } else {
                    self.identifier(&info, source)?
                };
                let Operand::Place(super::work::Place::Memory(base)) = item.operand else {
                    return Err(LoweringError::missing(
                        "an object-size origin has no address",
                        source,
                    ));
                };
                let pointer = pointer.ok_or_else(|| {
                    LoweringError::missing("an object-size pointer was not evaluated", source)
                })?;
                let pointer = self.convert(Opcode::Ptrtoint, Type::I64, pointer);
                let base = self.convert(Opcode::Ptrtoint, Type::I64, base);
                let offset = self.binary_inst(Opcode::Isub, InstFlags::empty(), pointer, base);
                let size = match extended {
                    | Some(size) => self.iconst(Type::I64, i128::from(size)),
                    | None => self.runtime_size(ty, source)?,
                };
                let remainder = self.binary_inst(Opcode::Isub, InstFlags::empty(), size, offset);
                let within = self.icmp(IntCC::Ule, offset, size);
                let zero = self.iconst(Type::I64, 0);
                let left = self.choose(within, remainder, zero);
                return Ok(self.capped(left, cap));
            },
            | ObjectSize::Incoming { binding, offset } => {
                let size = *self.incoming_sizes.get(&binding).ok_or_else(|| {
                    LoweringError::missing("incoming object size is not retained", source)
                })?;
                // The hidden argument is a `size_t`.
                let size = if self.unit.sema.types.target.pointer.size == 4 {
                    self.convert(Opcode::Zext, Type::I64, size)
                } else {
                    size
                };
                (size, offset, None)
            },
            | ObjectSize::Unknown => return Ok(self.iconst(Type::I64, i128::from(u64::MAX))),
            | ObjectSize::Deferred {
                mode,
                dynamic,
                through,
            } => {
                let query = crate::ir::ObjectSizeQuery::new(mode, dynamic)
                    .ok_or_else(|| LoweringError::missing("an object-size mode above 3", source))?;
                // Modes 1 and 3 need a call site's `subobject` hint, which
                // holds only for a parameter offset by pointer arithmetic
                // ([`Self::subobject_hints_pass`]); a pointer formed here
                // by a member access may name a narrower subobject. Clang
                // asks `llvm.objectsize`, which knows no subobject, about
                // the whole object instead: an upper bound in mode 1, which
                // bcc asks too; mode 3 stays unknown, as the object's
                // fewest bytes may exceed the subobject's.
                let mut query = query;
                if query.subobject()
                    && !self.unit.sema.function_extensions.hints_subobjects()
                    && !through.is_some_and(|p| self.subobject_hints_pass(p))
                {
                    let clang = self.unit.context.configuration.compiler_identity().rules()
                        == crate::configuration::RuleSet::Clang;
                    match crate::ir::ObjectSizeQuery::new(0, query.dynamic()) {
                        | Some(whole) if clang && !query.minimum() => query = whole,
                        | _ => {
                            let unknown = query.unknown(Type::I64);
                            return Ok(self.iconst(
                                Type::I64,
                                i128::try_from(unknown).expect("an i64 answer fits"),
                            ));
                        },
                    }
                }
                let ptr = pointer.ok_or_else(|| {
                    LoweringError::missing("an object-size pointer was not evaluated", source)
                })?;
                return Ok(self.inst(
                    InstData::ObjectSize {
                        ty: Type::I64,
                        query,
                        ptr,
                    },
                    Type::I64,
                ));
            },
        };
        if offset == 0 {
            return Ok(self.capped(size, cap));
        }
        let offset = self.iconst(Type::I64, i128::from(offset));
        let remainder = self.binary_inst(Opcode::Isub, InstFlags::empty(), size, offset);
        let within = self.icmp(IntCC::Ule, offset, size);
        let zero = self.iconst(Type::I64, 0);
        let left = self.choose(within, remainder, zero);
        Ok(self.capped(left, cap))
    }

    /// `left`, or the fewer of it and `cap` (`ObjectSize::capped`).
    fn capped(&mut self, left: Value, cap: Option<u64>) -> Value {
        let Some(cap) = cap else {
            return left;
        };
        let cap = self.iconst(Type::I64, i128::from(cap));
        let fewer = self.icmp(IntCC::Ult, left, cap);
        self.choose(fewer, left, cap)
    }
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// `__builtin_cpu_init`: calls the constructor that fills `__cpu_model`.
    /// GCC's returns its `int`, Clang's nothing. libgcc and compiler-rt define
    /// it, and `-lgcc` or the builtins library is on the link line of every
    /// program the bundled clang links; a `-nostdlib` program provides its own,
    /// as with GCC. GCC manual, "x86 Built-in Functions".
    fn cpu_init(
        &mut self,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Operand, LoweringError> {
        let gcc = self.unit.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Gcc;
        let result = gcc.then_some(Type::I32);
        let signature = crate::ir::Signature {
            params: &[],
            aggregates: &[],
            noundef: &[],
            result,
            variadic: false,
            variadic_fixed: None,
            extensions: &[],
            result_extension: None,
            result_noundef: false,
            variadic_noundef: false,
            chain: false,
        };
        let function = self.unit.runtime_function(
            "__cpu_indicator_init",
            signature,
            super::errors::RuntimeCaller::Builtin("__builtin_cpu_init"),
            source,
        )?;
        Ok(match self.call_runtime(function, &[], result) {
            | Some(value) => Operand::Value(value),
            | None => Operand::Void,
        })
    }

    /// `__builtin_powi` and its `float` and `long double` forms: the base
    /// raised to the `int` exponent as the claimed compiler computes it.
    /// Clang emits `llvm.powi`, which LLVM's code generator makes a call of
    /// the runtime's `__powidf2` or its relative, or on Windows, whose
    /// runtimes lack them, of the C library's `pow`, `powf` or `powl` with
    /// the exponent converted to the base's type; GCC calls libgcc's
    /// `__powidf2` on every target, MinGW-w64's too. Off Windows the IR's
    /// `powi` intrinsic says so, which every back end and the interpreter
    /// compute alike; on Windows the call is made here, so that they all call
    /// the same function. A unit that gives the routine's name to a static
    /// function, which Clang then calls with the routine's arguments, is
    /// refused (`runtime_calls.rs`). GNU extension: GCC manual, "Other
    /// Builtins".
    fn powi(
        &mut self,
        base: Value,
        exponent: Value,
        builtin: &'static str,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Value, LoweringError> {
        let ty = self.draft.value_type(base);
        let intrinsic = match ty {
            | Type::F32 => Intrinsic::PowiF32,
            | Type::F64 => Intrinsic::PowiF64,
            | Type::F80 => Intrinsic::PowiF80,
            | Type::F128 => Intrinsic::PowiF128,
            | _ =>
                return Err(LoweringError::unsupported(
                    super::Construct::Builtin,
                    source,
                )),
        };
        let configuration = self.unit.context.configuration;
        if !matches!(
            configuration.target(),
            crate::target::Target::WindowsGnu | crate::target::Target::WindowsMsvc
        ) {
            let args = self.scratch.alloc_slice_copy(&[base, exponent]);
            return Ok(self
                .draft
                .push(Op::Intrinsic(intrinsic, 0, args), Some(ty))
                .expect("a power has a result"));
        }
        // `cl` has no such builtin; its C runtime has `pow`.
        let gcc = configuration.compiler_identity() == crate::configuration::CompilerIdentity::Gcc;
        let (name, exponent) = if gcc {
            let (name, _) = intrinsic.powi_routine().expect("a powi intrinsic");
            (name, exponent)
        } else {
            let name = match ty {
                | Type::F32 => "powf",
                | Type::F64 => "pow",
                | _ => "powl",
            };
            (name, self.convert(Opcode::Sitofp, ty, exponent))
        };
        let params = self
            .scratch
            .alloc_slice_copy(&[ty, self.draft.value_type(exponent)]);
        let signature = crate::ir::Signature {
            params,
            aggregates: &[],
            noundef: &[],
            result: Some(ty),
            variadic: false,
            variadic_fixed: None,
            extensions: &[],
            result_extension: None,
            result_noundef: false,
            variadic_noundef: false,
            chain: false,
        };
        let function = self.unit.runtime_function(
            name,
            signature,
            super::errors::RuntimeCaller::Builtin(builtin),
            source,
        )?;
        Ok(self
            .call_runtime(function, &[base, exponent], Some(ty))
            .expect("a power has a result"))
    }

    /// `__builtin_cpu_supports` (`processor` false) and `__builtin_cpu_is`:
    /// reads the bit or field the claimed compiler reads (`target::cpu_model`).
    /// GCC's feature test gives the bit where it stands, but 1 for a word's
    /// sign bit, and Clang's 1; both give 1 for a processor. Clang's unknown
    /// feature, which it warned about, gives 0.
    /// GCC manual, "x86 Built-in Functions".
    fn cpu_query(
        &mut self,
        instance: &BuiltinCallFacts<'_>,
        processor: bool,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Operand, LoweringError> {
        let clang = self.unit.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang;
        let mut literal = instance.operands[0]
            .expression
            .ok_or_else(|| LoweringError::missing("a processor query has no operand", source))?;
        while let ExpressionType::Parenthesized { expression } = literal.kind {
            literal = expression;
        }
        let text = match literal.kind {
            | ExpressionType::StringLiteral(kind) => kind.narrow(),
            | _ => None,
        };
        let Some(text) = text else {
            return Err(LoweringError::missing(
                "a processor query's name is not a string literal",
                source,
            ));
        };
        let (name, _) = self.unit.context.literal_text_lossy_in(self.scratch, text);
        let name = crate::target::cpu_query_name(name, clang);
        let caller = super::errors::RuntimeCaller::Builtin(if processor {
            "__builtin_cpu_is"
        } else {
            "__builtin_cpu_supports"
        });
        if processor {
            let (field, value) = crate::target::cpu_processor(name, clang).ok_or_else(|| {
                LoweringError::missing("an unknown processor name was not refused", source)
            })?;
            let word = self.cpu_word("__cpu_model", caller, 16, field.offset(), source)?;
            let wanted = self.iconst(Type::I32, i128::from(value));
            let same = self.icmp(IntCC::Eq, word, wanted);
            return Ok(Operand::Value(self.convert(Opcode::Zext, Type::I32, same)));
        }
        let Some(bit) = crate::target::cpu_feature_bit(name, clang) else {
            return Ok(Operand::Value(self.iconst(Type::I32, 0)));
        };
        let word = match bit / 32 {
            | 0 => self.cpu_word("__cpu_model", caller, 16, 12, source)?,
            | index => self.cpu_word(
                "__cpu_features2",
                caller,
                12,
                4 * (u64::from(index) - 1),
                source,
            )?,
        };
        let mask = self.iconst(Type::I32, i128::from(1_u32 << (bit % 32)));
        let masked = self.binary_inst(Opcode::And, InstFlags::empty(), word, mask);
        Ok(Operand::Value(if clang || bit % 32 == 31 {
            let zero = self.iconst(Type::I32, 0);
            let set = self.icmp(IntCC::Ne, masked, zero);
            self.convert(Opcode::Zext, Type::I32, set)
        } else {
            masked
        }))
    }

    /// Loads a word of the runtime library's processor data, which an ordinary
    /// memory access may read since `__cpu_indicator_init` is an external call
    /// that the optimizer keeps before it. `caller` names the query, for the
    /// refusal when the unit gives the object's name to something else
    /// (`runtime_calls.rs`).
    fn cpu_word(
        &mut self,
        name: &'static str,
        caller: super::errors::RuntimeCaller,
        size: u64,
        offset: u64,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Value, LoweringError> {
        let align = Align::from_bytes(4).expect("a power of two");
        let global = self.unit.runtime_object(
            name,
            crate::ir::GlobalDecl {
                linkage: crate::ir::Linkage::External,
                size,
                align,
                constant: false,
                thread_local: false,
            },
            caller,
            source,
        )?;
        let base = self.inst(InstData::GlobalAddr { global }, Type::Ptr);
        let addr = self.offset_address(base, offset);
        Ok(self.inst(
            InstData::Load {
                ty: Type::I32,
                flags: InstFlags::empty(),
                align,
                tag: None,
                addr,
            },
            Type::I32,
        ))
    }
}

// GCC's untyped calls

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// Lowers `__builtin_apply_args`, `__builtin_apply` or
    /// `__builtin_return` to `apply_args`, `apply` or `apply_return`. The
    /// blocks hold the System V x86-64 argument and result registers
    /// (`abi::apply`), so the other targets refuse the three by name.
    /// GNU extension: GCC manual, "Constructing Calls".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>
    fn untyped_call(
        &mut self,
        builtin: CommonBuiltin,
        items: &[Item],
        e: &Expression<'_>,
        source: crate::translation_phases::SourceVectors,
    ) -> Result<Operand, LoweringError> {
        // An untyped call may unwind, but lowering guards only calls
        // (`exceptions.rs`): refused where a cleanup would need to run.
        if builtin == CommonBuiltin::Apply && self.unit.context.configuration.exceptions() {
            let region = self
                .unit
                .sema
                .control
                .expression_point(e)
                .map(|point| point.region);
            if self.unwind_target(region, source)?.is_some() {
                return Err(LoweringError::unsupported(
                    super::Construct::UnwindingApply,
                    source,
                ));
            }
        }
        if !matches!(
            self.unit.target,
            crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
        ) {
            return Err(LoweringError::unsupported(
                super::Construct::ApplyTarget,
                source,
            ));
        }
        // GCC refuses an `always_inline` function with either of the two
        // that belong to its own activation, in the code it emits (not
        // under `-fsyntax-only`, nor for a function it drops).
        if builtin != CommonBuiltin::Apply
            && let Some(binding) = self.record.binding
            && self
                .unit
                .sema
                .entity_attributes(binding)
                .is_some_and(|attributes| attributes.inlining == Inlining::Always)
        {
            let name = self.unit.sema.bindings[binding].name;
            return Err(super::module_items::at(
                super::LoweringErrorKind::NeverInlined(name.name),
                name.source_vectors,
            ));
        }
        Ok(match builtin {
            | CommonBuiltin::ApplyArgs => Operand::Value(self.nullary(Opcode::ApplyArgs)),
            | CommonBuiltin::Apply => {
                let callee = self.value(items[0], source)?;
                let block = self.value(items[1], source)?;
                let size = self.value(items[2], source)?;
                let size = self.extend(size, false, Type::I64);
                Operand::Value(self.inst(
                    InstData::Apply {
                        args: [callee, block, size],
                    },
                    Type::Ptr,
                ))
            },
            // Returns whatever the function's type: no value is converted,
            // and nothing after it runs.
            | _ => {
                let block = self.value(items[0], source)?;
                _ = self.draft.push(
                    Op::Inst(InstData::Unary {
                        opcode: Opcode::ApplyReturn,
                        ty:     Type::Ptr,
                        arg:    block,
                    }),
                    None,
                );
                self.draft
                    .terminate_and_continue_dead(Terminator::Unreachable);
                Operand::Void
            },
        })
    }
}

/// `e` without the parentheses around it.
fn strip_parentheses<'tu>(mut e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
    while let ExpressionType::Parenthesized { expression } = e.kind {
        e = expression;
    }
    e
}

/// The instruction and result type of a builtin that reads the processor's
/// state: x86 `__rdtsc` the time-stamp counter, as Clang's
/// `llvm.x86.rdtsc`; Clang's `__builtin_flt_rounds` the rounding mode, as
/// `llvm.get.rounding`; and bcc's own query MXCSR's denormals-are-zero bit.
fn environment_read(builtin: CommonBuiltin) -> (Opcode, Type) {
    match builtin {
        | CommonBuiltin::FltRounds => (Opcode::GetRounding, Type::I32),
        | CommonBuiltin::DenormalsAreZero => (Opcode::DenormalsAreZero, Type::I32),
        | _ => (Opcode::ReadTimestamp, Type::I64),
    }
}
