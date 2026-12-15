//! Lvalues: where an identifier's object is, reading a place and writing
//! one, and the small instruction helpers the rest of lowering builds on.
//!
//! An automatic scalar whose address is never taken is an SSA variable; any
//! other automatic object has a stack slot; a static-duration object is a
//! global. A read of a variable is a [`Draft::use_var`](super::ssa::Draft)
//! and a write a `def_var`; memory is read and written with `load` and
//! `store` carrying the place's guaranteed alignment and `volatile`, and a
//! structure is copied with `copy`.
//! C99: §6.3.2.1 paragraphs 1-2, p. 46; PDF p. 58; §6.5.16.1 paragraph 2,
//! p. 92; PDF p. 104.

use super::{
    Construct,
    FunctionLowerer,
    LoweringError,
    module_items::at,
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
        Item,
        Local,
        Operand,
        Place,
    },
};
use crate::{
    ir::{
        AsmClobbers,
        AsmConstraint,
        AsmOperand,
        FloatCC,
        InlineAsm,
        InstData,
        InstFlags,
        IntCC,
        MemFlags,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        parsing::syntax::Expression,
        semantic_analysis::{
            BindingKind,
            Conversion,
            Duration,
            ExpressionInfo,
            RegisterVariable,
            TypeId,
            TypeKind,
        },
    },
};

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// The place or value an identifier designates.
    /// C99: §6.5.1 paragraph 2, p. 69; PDF p. 81.
    pub(super) fn identifier(
        &mut self,
        info: &ExpressionInfo<'tu>,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let binding = self
            .unit
            .sema
            .function_extensions
            .value(info.expression)
            .or(info.binding)
            .ok_or_else(|| LoweringError::missing("an identifier has no binding", source))?;
        Ok(Item {
            operand: Operand::Place(self.binding_place(binding, source)?),
            ty:      info.ty,
        })
    }

    /// Pushes the value of the object `binding`, which a C2y selection
    /// header declares without an expression, converted to `to` if given:
    /// an array's address, else the object read as lvalue conversion reads
    /// it.
    /// C2y (N3356): the selection-statement header.
    /// C99: §6.3.2.1 paragraphs 2-3, p. 46; PDF p. 58.
    pub(super) fn declared_value(
        &mut self,
        binding: usize,
        to: Option<TypeId>,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let types = &self.unit.sema.types;
        let ty = self.unit.sema.bindings[binding].ty;
        let value_ty = types.non_atomic(ty).unqualified();
        let place = self.binding_place(binding, source)?;
        let item = match (types.kind(ty), place) {
            | (TypeKind::Array(..), Place::Memory(address)) => Item {
                operand: Operand::Value(address),
                ty,
            },
            | (TypeKind::Array(..), _) =>
                return Err(LoweringError::missing("an array has no address", source)),
            // GNU: a hardbool object's pattern is checked (`hardbool.rs`).
            | _ if self.hardbool(ty).is_some() => self.read_hardbool_truth(place, ty, source)?,
            | _ => self.read(place, ty, value_ty, source)?,
        };
        let item = match to {
            | Some(to) => self.convert_value(item, to, source)?,
            | None => item,
        };
        self.operands.push(item);
        Ok(())
    }

    /// The place of the object or function `binding`.
    fn binding_place(
        &mut self,
        binding: usize,
        source: SourceVectors,
    ) -> Result<Place, LoweringError> {
        let data = self.unit.sema.bindings[binding];
        let place = match data.kind {
            | BindingKind::Function => Place::Function(
                self.unit
                    .addressed_function(binding)
                    .map_err(|kind| at(kind, source))?,
            ),
            | BindingKind::Object | BindingKind::Parameter => match data.duration {
                // A thread-local global's address is the evaluating
                // thread's copy (C11 §6.2.4p4).
                | Duration::Static | Duration::Thread => {
                    if let Some(register) = self.unit.sema.entities.global_register(data) {
                        self.global_register_place(register, data.ty, source)?
                    } else {
                        let global = self.unit.object(binding).map_err(|kind| at(kind, source))?;
                        Place::Memory(self.inst(InstData::GlobalAddr { global }, Type::Ptr))
                    }
                },
                | _ => match self.locals.get(&binding).copied() {
                    | Some(Local::Variable(var)) => Place::Variable(var),
                    | Some(Local::StackPointer) => Place::StackPointer,
                    | Some(Local::Slot(slot)) =>
                        Place::Memory(self.inst(InstData::StackAddr { slot }, Type::Ptr)),
                    | Some(Local::Address(address)) => Place::Memory(address),
                    // An object of an enclosing function, which a nested
                    // function reaches through its static chain.
                    | None => Place::Memory(self.captured_address(binding, source)?),
                },
            },
            | BindingKind::Enumerator | BindingKind::Typedef =>
                return Err(LoweringError::missing("an identifier has no value", source)),
        };
        Ok(place)
    }

    /// Whether this function's locals live in memory because GCC keeps
    /// them current across a `__builtin_setjmp`'s second return, where a
    /// `__builtin_longjmp` resumes it; Clang, and ISO `setjmp`, leave the
    /// unsaved ones indeterminate. GNU extension: GCC manual, "Nonlocal
    /// Gotos"; C99: §7.13.2.1p3, p. 244; PDF p. 256.
    pub(super) fn locals_survive_setjmp(&self) -> bool {
        self.record.builtin_setjmp
            && self.unit.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc
    }

    /// The storage of an automatic object, allocated on first use.
    pub(super) fn local(
        &mut self,
        binding: usize,
        source: SourceVectors,
    ) -> Result<Local, LoweringError> {
        if let Some(&local) = self.locals.get(&binding) {
            return Ok(local);
        }
        let ty = self.unit.sema.bindings[binding].ty;
        if self.unit.sema.types.unanalyzed(ty) {
            return Err(LoweringError::unanalyzed(&self.unit.sema.types, ty, source));
        }
        let representation = self.repr(ty, source)?;
        let stack_pointer = matches!(
            self.unit.sema.entities.register_variable(binding),
            Some(RegisterVariable::General(4))
        ) && matches!(representation.value_type(), Some(Type::Ptr | Type::I64));
        let local = match representation.value_type() {
            | _ if stack_pointer => Local::StackPointer,
            | Some(value_type)
                if !types::is_volatile(ty)
                    && !matches!(self.unit.sema.types.kind(ty), TypeKind::Atomic(_))
                    && !self.unit.address_taken.contains(&binding)
                    && !self.locals_survive_setjmp()
                    && (!self.unit.stack_locals
                        || self.unit.sema.entities.register_variable(binding).is_some()) =>
                Local::Variable(self.draft.declare_var(value_type)),
            | _ if types::variable_size(&self.unit.sema.types, ty) => {
                let size = self.runtime_size(ty, source)?;
                self.enter_vla(binding, source)?;
                let align = super::alignment::variable_alignment(
                    self.unit.sema,
                    self.unit.target,
                    binding,
                    ty,
                )
                .map_err(|kind| at(kind, source))?;
                let address = self.dynamic_object(size, Some(align));
                self.capture_allocation(binding, address);
                Local::Address(address)
            },
            | _ => {
                let layout =
                    types::layout(&self.unit.sema.types, ty).map_err(|kind| at(kind, source))?;
                let size = u32::try_from(layout.size).map_err(|_| {
                    LoweringError::unsupported(Construct::LargeAutomaticObject, source)
                })?;
                let mut guard = super::stack_protection::classify(
                    &self.unit.sema.types,
                    &mut self.unit.slot_guards,
                    ty,
                );
                if self.unit.address_taken.contains(&binding) {
                    guard = guard.union(crate::ir::SlotGuard::ADDRESS_TAKEN);
                }
                Local::Slot(
                    self.local_slot(
                        size,
                        super::alignment::variable_alignment(
                            self.unit.sema,
                            self.unit.target,
                            binding,
                            ty,
                        )
                        .map_err(|kind| at(kind, source))?,
                        guard,
                    ),
                )
            },
        };
        if self.locals_survive_setjmp() {
            let address = match local {
                | Local::Slot(slot) => Some(self.inst(InstData::StackAddr { slot }, Type::Ptr)),
                | Local::Address(address) => Some(address),
                | Local::Variable(_) | Local::StackPointer => None,
            };
            if let Some(address) = address {
                self.escape_for_setjmp(address, ty);
            }
        }
        _ = self.locals.insert(binding, local);
        self.describe_local(binding, local);
        Ok(local)
    }

    /// Passes the `address` of a local of type `ty` to an empty volatile
    /// `asm` that may read and write memory, as `asm volatile("" :: "m"(x)
    /// : "memory")` does: the optimizer may then neither keep the local in
    /// a register nor carry a value across a call, so a resumed
    /// `__builtin_setjmp` reads what was last stored, as GCC guarantees.
    /// A variable length array's operand names its first byte; the memory
    /// clobber covers the rest once its address has escaped. The wasm
    /// target, which refuses `__builtin_setjmp`, takes no asm.
    pub(super) fn escape_for_setjmp(&mut self, address: Value, ty: TypeId) {
        if self.unit.target.is_wasm() {
            return;
        }
        let bytes = types::layout(&self.unit.sema.types, ty)
            .ok()
            .and_then(|layout| u32::try_from(layout.size).ok())
            .unwrap_or(1)
            .max(1);
        let asm = self.scratch.alloc(InlineAsm {
            template:     "",
            operands:     self.scratch.alloc_slice_copy(&[AsmOperand {
                output: false,
                early_clobber: false,
                constraint: AsmConstraint::Memory,
                ty: Type::I8,
                bytes,
            }]),
            clobbers:     AsmClobbers {
                memory: true,
                ..AsmClobbers::default()
            },
            side_effects: true,
            jumps:        false,
        });
        let args = self.scratch.alloc_slice_copy(&[address]);
        _ = self.draft.push(Op::InlineAsm(asm, args), None);
    }

    /// The value of the object at `place`, whose lvalue type is `ty`,
    /// converted to type `to` by lvalue conversion. A structure is not
    /// loaded: its value is its address. A volatile aggregate is copied
    /// at conversion, before the value loses its lvalue qualifiers.
    /// C99: §6.3.2.1 paragraph 2, p. 46; PDF p. 58; §6.7.3 paragraph 6,
    /// p. 109; PDF p. 121.
    pub(super) fn read(
        &mut self,
        place: Place,
        ty: TypeId,
        to: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        if matches!(self.unit.sema.types.kind(ty), TypeKind::Atomic(_))
            && let Place::Memory(address) = place
        {
            return self.atomic_read(address, ty, to, source);
        }
        let operand = match (place, self.repr(ty, source)?) {
            | (Place::BitField(address, field), _) if self.wide_bit_int(ty).is_some() =>
                self.wide_bit_field_read(address, field, ty, source)?,
            | (Place::BitField(address, field), _) => {
                let result = self.value_type(ty, source)?;
                Operand::Value(self.load_bit_field(address, field, types::is_volatile(ty), result))
            },
            | (Place::Reversed(address), _) => self.read_reversed(address, ty, source)?,
            | (Place::ReversedPart { whole, imaginary }, _) =>
                self.read_reversed_part(whole, imaginary, ty, source)?,
            | (Place::Memory(address), Repr::Complex { .. }) =>
                self.load_complex(address, ty, source)?,
            // GNU: a record of variable size is used where it is.
            | (Place::Memory(address), Repr::Aggregate)
                if types::variable_size(&self.unit.sema.types, ty) && !types::is_volatile(ty) =>
                Operand::Aggregate(address),
            | (Place::Memory(address), Repr::Aggregate) => {
                let layout =
                    types::layout(&self.unit.sema.types, ty).map_err(|kind| at(kind, source))?;
                let guaranteed = self.place_alignment(address, types::align(layout));
                self.retain_alignment(address, guaranteed);
                let address = if types::is_volatile(ty) {
                    let align = guaranteed;
                    let copy = self.fresh_object(layout.size, align, source)?;
                    let size = self.iconst(Type::I64, i128::from(layout.size));
                    _ = self.draft.push(
                        self.memory_op(InstData::MemoryRange {
                            opcode: Opcode::Copy,
                            flags: InstFlags::VOLATILE,
                            align,
                            args: [copy, address, size],
                        }),
                        None,
                    );
                    copy
                } else {
                    address
                };
                Operand::Aggregate(address)
            },
            | (Place::Variable(var), _) => Operand::Value(self.draft.use_var(var)),
            | (Place::Register(register), representation) => {
                let value = self.read_register(register, representation);
                Operand::Value(self.normalize(value, representation))
            },
            | (Place::StackPointer, _) => {
                let representation = self.repr(ty, source)?;
                Operand::Value(self.read_stack_pointer(representation))
            },
            // `*pv` with `pv` a `void *` designates no object, so its value
            // is a void expression and nothing is accessed (DR 106).
            // C99 §6.3.2.2p1, p. 47; PDF p. 59.
            | (Place::Memory(_), Repr::Void) => Operand::Void,
            | (Place::Memory(address), representation) => {
                let value_type = representation
                    .value_type()
                    .ok_or_else(|| LoweringError::missing("a read has no value type", source))?;
                let flags = self.mem_flags(ty, source)?;
                let loaded = self.inst(
                    InstData::Load {
                        ty:    value_type,
                        flags: volatile(flags),
                        align: flags.align,
                        tag:   None,
                        addr:  address,
                    },
                    value_type,
                );
                // The padding bits of a narrow bit-precise object need not
                // extend its value: GCC and Clang store them extended but
                // read none of them, and Clang passes them unextended.
                Operand::Value(self.normalize(loaded, representation))
            },
            | (Place::Function(_), _) =>
                return Err(LoweringError::missing(
                    "a function is read as a value",
                    source,
                )),
        };
        Ok(Item { operand, ty: to })
    }

    /// Stores `value` into the lvalue `place` and returns the stored value,
    /// which is the value of an assignment expression (§6.5.16p3).
    pub(super) fn write(
        &mut self,
        place: Item,
        value: Item,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let value = self.settle(value);
        let ty = place.ty;
        let converted = self.floating_conversion;
        self.floating_conversion = None;
        let Operand::Place(target) = place.operand else {
            return Err(LoweringError::missing(
                "an assignment target is not an lvalue",
                source,
            ));
        };
        if matches!(self.unit.sema.types.kind(ty), TypeKind::Atomic(_))
            && let Place::Memory(address) = target
        {
            self.atomic_write(address, ty, value, source)?;
            return Ok(Item {
                operand: value.operand,
                ty:      self.unit.sema.types.non_atomic(ty).unqualified(),
            });
        }
        let stored = match (target, value.operand) {
            | (Place::Reversed(address), _) => {
                self.write_reversed(address, ty, value, source)?;
                value.operand
            },
            | (Place::ReversedPart { whole, imaginary }, _) => {
                let address = self.reversed_part_address(whole, imaginary, ty, source)?;
                self.write_reversed(address, ty, value, source)?;
                value.operand
            },
            | (Place::Memory(address), Operand::Complex(_)) => {
                self.store_complex(address, Item { ty, ..value }, source)?;
                value.operand
            },
            | (Place::Memory(address), Operand::Aggregate(from)) => {
                // C99 §6.5.16.1p3: the objects may overlap only exactly.
                // GNU: a record of variable size copies its run-time size.
                let size = if types::variable_size(&self.unit.sema.types, ty) {
                    self.runtime_size(ty, source)?
                } else {
                    let layout = types::layout(&self.unit.sema.types, ty)
                        .map_err(|kind| at(kind, source))?;
                    let guaranteed = self.place_alignment(address, types::align(layout));
                    self.retain_alignment(address, guaranteed);
                    self.iconst(Type::I64, i128::from(layout.size))
                };
                let flags = if types::is_volatile(ty) {
                    InstFlags::MAY_OVERLAP | InstFlags::VOLATILE
                } else {
                    InstFlags::MAY_OVERLAP
                };
                _ = self.draft.push(
                    self.memory_op(InstData::MemoryRange {
                        opcode: Opcode::Copy,
                        flags,
                        align: self.place_alignment(from, crate::ir::Align::BYTE),
                        args: [address, from, size],
                    }),
                    None,
                );
                self.release_wide(value);
                Operand::Aggregate(address)
            },
            | (Place::StackPointer, _) =>
                return Err(LoweringError::unsupported(
                    Construct::StackPointerVariableWrite,
                    source,
                )),
            | (Place::Variable(var), _) => {
                let value = self.value(value, source)?;
                self.draft.def_var(var, value);
                Operand::Value(value)
            },
            | (Place::Register(register), _) => {
                let value = self.value(value, source)?;
                let representation = self.repr(ty, source)?;
                self.write_register(register, representation, value);
                Operand::Value(value)
            },
            | (Place::BitField(address, field), _) if self.wide_bit_int(ty).is_some() =>
                self.wide_bit_field_write(address, field, value, ty, source)?,
            | (Place::BitField(address, field), _) => {
                let value = self.value(value, source)?;
                let result = self.value_type(ty, source)?;
                // GCC saturates a floating constant to the field's width.
                let signed = self.repr(ty, source)?.signed();
                self.floating_conversion = converted;
                let value = self
                    .field_constant(value, result, field.width, signed)
                    .unwrap_or(value);
                let volatile = types::is_volatile(ty);
                let stored = self.store_bit_field(address, field, volatile, value, result);
                // GNU: the full pattern a hardbool bit-field is given stands
                // for the same truth as the cut one it holds, and is the
                // pattern a later conversion of the value compares with.
                Operand::Value(if self.hardbool(ty).is_some() {
                    value
                } else {
                    stored
                })
            },
            | (Place::Memory(address), _) => {
                let value = self.value(value, source)?;
                self.store(value, address, ty, source)?;
                Operand::Value(value)
            },
            | (Place::Function(_), _) =>
                return Err(LoweringError::missing("a function is assigned", source)),
        };
        Ok(Item {
            operand: stored,
            ty:      ty.unqualified(),
        })
    }

    /// Stores a scalar of C type `ty` at `address`.
    pub(super) fn store(
        &mut self,
        value: Value,
        address: Value,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        if matches!(self.unit.sema.types.kind(ty), TypeKind::Atomic(_)) {
            return self.atomic_write(
                address,
                ty,
                Item {
                    operand: Operand::Value(value),
                    ty:      self.unit.sema.types.non_atomic(ty),
                },
                source,
            );
        }
        let flags = self.mem_flags(ty, source)?;
        let value_type = self.draft.value_type(value);
        _ = self.draft.push(
            self.memory_op(InstData::Store {
                ty:    value_type,
                flags: volatile(flags),
                align: flags.align,
                tag:   None,
                args:  [value, address],
            }),
            None,
        );
        Ok(())
    }

    /// The access facts of an object of type `ty`: its alignment and
    /// whether it is volatile (§6.7.3p6).
    fn mem_flags(&self, ty: TypeId, source: SourceVectors) -> Result<MemFlags, LoweringError> {
        let align = super::alignment::storage_alignment(&self.unit.sema.types, ty)
            .map_err(|kind| at(kind, source))?;
        Ok(MemFlags {
            volatile: types::is_volatile(ty),
            align,
            tag: None,
        })
    }

    /// `base` plus a constant byte offset.
    pub(super) fn offset_address(&mut self, base: Value, offset: u64) -> Value {
        if offset == 0 {
            return base;
        }
        let offset = self.iconst(Type::I64, i128::from(offset));
        self.ptr_add(base, offset)
    }
}

// Semantic facts

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// The record semantic analysis retained for `expression`.
    pub(super) fn info(
        &self,
        expression: &'tu Expression<'tu>,
    ) -> Result<&'tu ExpressionInfo<'tu>, LoweringError> {
        self.unit.sema.expression_info(expression).ok_or_else(|| {
            LoweringError::missing("an expression has no record", expression.source_vectors)
        })
    }

    /// The conversions recorded on `expression`, in application order.
    pub(super) fn conversions(&self, expression: &'tu Expression<'tu>) -> &'tu [Conversion<'tu>] {
        self.unit.sema.expression_conversions(expression)
    }

    pub(super) fn repr(&self, ty: TypeId, source: SourceVectors) -> Result<Repr, LoweringError> {
        repr(&self.unit.sema.types, ty).map_err(|kind| at(kind, source))
    }

    /// The IR type of a scalar C type.
    pub(super) fn value_type(
        &self,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Type, LoweringError> {
        self.repr(ty, source)?
            .value_type()
            .ok_or_else(|| LoweringError::missing("a scalar has no value type", source))
    }

    /// Pointer representation includes the distinct C23 null pointer type.
    /// C23: §7.21.2p2, p. 316; PDF p. 329.
    pub(super) fn is_pointer(&self, ty: TypeId) -> bool {
        matches!(
            self.unit.sema.types.kind(ty),
            TypeKind::Pointer(_) | TypeKind::Nullptr
        )
    }

    /// The width of `int`, below which integers are promoted.
    pub(super) fn int_bits(&self) -> u32 {
        self.unit
            .sema
            .types
            .target
            .integer(crate::target::Scalar::Int)
            .map_or(32, |(bits, _)| bits)
    }

    /// Pops the top operand, rounding a `_Float16` excess (`half.rs`).
    pub(super) fn pop(&mut self) -> Item {
        let item = self.pop_excess();
        self.settle(item)
    }

    /// Pops the operand a truth test reads: GCC tests a `_Float16` excess
    /// itself, Clang the rounded value (`half.rs`).
    pub(super) fn pop_truth(&mut self) -> Item {
        if self.half_in_float() {
            self.pop_excess()
        } else {
            self.pop()
        }
    }

    /// Pops the top operand, keeping a `_Float16` excess.
    pub(super) fn pop_excess(&mut self) -> Item {
        self.operands.pop().expect("an operand is on the stack")
    }

    pub(super) fn push_item(&mut self, operand: Operand, ty: TypeId) {
        self.note_decimal_carrier(operand, ty);
        self.operands.push(Item { operand, ty });
    }
}

// Instructions

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// Appends an instruction with a result of type `ty`; one that rounds
    /// in the scope of a constant rounding mode runs in it
    /// (`static_rounding.rs`).
    pub(super) fn inst(&mut self, inst: InstData, ty: Type) -> Value {
        if let Some(mode) = self.constant_mode_of(&inst) {
            let saved = self.install_rounding(mode);
            let value = self.plain_inst(inst, ty);
            self.restore_rounding(saved);
            return value;
        }
        self.plain_inst(inst, ty)
    }

    fn plain_inst(&mut self, mut inst: InstData, ty: Type) -> Value {
        self.align_memory(&mut inst);
        let alignment = self.instruction_alignment(inst);
        let value = self
            .draft
            .push(Op::Inst(inst), Some(ty))
            .expect("the instruction has a result");
        if let Some(align) = alignment {
            self.retain_alignment(value, align);
        }
        if !self.unit.sanitizer.options.checks.is_empty() {
            self.note_storage(inst, value);
        }
        value
    }

    pub(super) fn iconst(&mut self, ty: Type, value: i128) -> Value {
        let value = self.cast_constant(value, ty, true, ty);
        self.draft
            .push(Op::Iconst(ty, value), Some(ty))
            .expect("a constant has a result")
    }

    /// The flags of signed integer `+`, `-`, `*` and `<<`: `nsw`, because
    /// signed overflow is undefined (C99 §6.5p5, p. 67; PDF p. 79), unless
    /// `-fwrapv` makes it wrap, or `-ftrapv` or `-fsanitize` checks it
    /// ([`Self::trap_on_overflow`], [`Self::check_signed_overflow`]),
    /// extensions.
    pub(super) fn signed_wrap(&self) -> InstFlags {
        let configuration = self.unit.context.configuration;
        if configuration.wrapv()
            || configuration.trapv()
            || self.checks(crate::target::sanitizers::UbChecks::SIGNED_INTEGER_OVERFLOW)
        {
            InstFlags::empty()
        } else {
            InstFlags::NSW
        }
    }

    /// Under `-ftrapv`, traps when the signed `iadd`, `isub` or `imul` of
    /// `a` and `b`, whose wrapped result is `result`, overflowed, as GCC's
    /// checking library calls (`__addvsi3` and the rest) abort; bcc's trap
    /// needs no library, and the program ends with `SIGILL` rather than
    /// `SIGABRT`. A narrow bit-precise operation, computed in a wider type,
    /// is not checked. GNU extension: GCC manual, "Code Gen Options".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Code-Gen-Options.html>
    pub(super) fn trap_on_overflow(
        &mut self,
        opcode: Opcode,
        representation: Repr,
        [a, b]: [Value; 2],
        result: Value,
    ) {
        if !self.unit.context.configuration.trapv()
            || representation.narrow().is_some()
            || self.checks_replace_trapv()
        {
            return;
        }
        if let Some(overflow) = self.overflow_condition(opcode, [a, b], result) {
            self.trap_if(overflow);
        }
    }

    /// Whether the signed `iadd`, `isub` or `imul` of `a` and `b`, whose
    /// wrapped result is `result`, overflowed; `None` for another opcode.
    pub(super) fn overflow_condition(
        &mut self,
        opcode: Opcode,
        [a, b]: [Value; 2],
        result: Value,
    ) -> Option<Value> {
        let ty = self.draft.value_type(result);
        let plain = InstFlags::empty();
        let zero = self.iconst(ty, 0);
        let overflow = match opcode {
            // The operands have one sign and the result the other.
            | Opcode::Iadd => {
                let left = self.binary_inst(Opcode::Xor, plain, a, result);
                let right = self.binary_inst(Opcode::Xor, plain, b, result);
                let both = self.binary_inst(Opcode::And, plain, left, right);
                self.icmp(IntCC::Slt, both, zero)
            },
            // The operands' signs differ, and the result's is `b`'s.
            | Opcode::Isub => {
                let operands = self.binary_inst(Opcode::Xor, plain, a, b);
                let changed = self.binary_inst(Opcode::Xor, plain, a, result);
                let both = self.binary_inst(Opcode::And, plain, operands, changed);
                self.icmp(IntCC::Slt, both, zero)
            },
            // The exact product in twice the width is not the result.
            | Opcode::Imul if ty.bits() <= 64 => {
                let wide = match ty.bits() {
                    | 8 => Type::I16,
                    | 16 => Type::I32,
                    | 32 => Type::I64,
                    | _ => Type::I128,
                };
                let a = self.extend(a, true, wide);
                let b = self.extend(b, true, wide);
                let product = self.binary_inst(Opcode::Imul, plain, a, b);
                let wrapped = self.extend(result, true, wide);
                self.icmp(IntCC::Ne, product, wrapped)
            },
            // A 128-bit product overflowed when dividing it by `a` does not
            // give `b`, or when `a` is -1 and `b` the most negative value,
            // whose quotient would overflow too.
            | Opcode::Imul => {
                let one = self.iconst(ty, 1);
                let minus_one = self.iconst(ty, -1);
                let minimum = self.iconst(ty, i128::MIN);
                let a_zero = self.icmp(IntCC::Eq, a, zero);
                let a_minus_one = self.icmp(IntCC::Eq, a, minus_one);
                let special = self.binary_inst(Opcode::Or, plain, a_zero, a_minus_one);
                let divisor = self.choose(special, one, a);
                let quotient = self.binary_inst(Opcode::Sdiv, plain, result, divisor);
                let differs = self.icmp(IntCC::Ne, quotient, b);
                let no = self.iconst(Type::I1, 0);
                let ordinary = self.icmp(IntCC::Eq, special, no);
                let wrapped = self.binary_inst(Opcode::And, plain, differs, ordinary);
                let b_minimum = self.icmp(IntCC::Eq, b, minimum);
                let negated = self.binary_inst(Opcode::And, plain, a_minus_one, b_minimum);
                self.binary_inst(Opcode::Or, plain, wrapped, negated)
            },
            | _ => return None,
        };
        Some(overflow)
    }

    /// Under `-ftrapv`, traps before a call of the library's `abs`, `labs`
    /// or `llabs` (or their `__builtin_` forms) whose argument is the most
    /// negative value, whose absolute value overflows, as GCC and Clang
    /// check their expansions of these builtins, and under
    /// `-fsanitize=signed-integer-overflow` reports it as their negation
    /// overflow; with the library builtins
    /// off (`-fno-builtin-abs`), a call by the library's name is the
    /// library's alone, as in GCC, while `__builtin_abs` still traps.
    /// C99: §7.20.6.1 paragraph 2, p. 320; PDF p. 332.
    pub(super) fn trap_on_absolute_minimum(
        &mut self,
        binding: usize,
        argument: Item,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        use crate::{
            builtins::BuiltinId,
            configuration::LibraryBuiltins,
            translation_phases::semantic_analysis::{
                BindingOrigin,
                Linkage,
            },
        };
        let trapv = self.unit.context.configuration.trapv();
        let checked = self.checks(crate::target::sanitizers::UbChecks::SIGNED_INTEGER_OVERFLOW);
        if !trapv && !checked {
            return Ok(());
        }
        let data = self.unit.sema.bindings[binding];
        let library = match data.origin {
            | BindingOrigin::Intrinsic(
                id @ (BuiltinId::LibraryAbs | BuiltinId::LibraryLabs | BuiltinId::LibraryLlabs),
            ) => id.descriptor().library,
            // The C library's own declarations, as `<stdlib.h>` gives them.
            | BindingOrigin::User if data.linkage == Linkage::External =>
                Some(self.unit.symbol_name(binding))
                    .filter(|name| matches!(*name, "abs" | "labs" | "llabs")),
            | _ => None,
        };
        let Some(library) = library else {
            return Ok(());
        };
        // `__builtin_abs` is the builtin whatever `-fno-builtin` says; the
        // library's name only while the library builtins are on.
        let spelled_builtin = self
            .unit
            .context
            .string_cache
            .at(data.name.name)
            .starts_with("__builtin_");
        let builtin = spelled_builtin
            || match self.unit.module.library_builtins() {
                | LibraryBuiltins::All => true,
                | LibraryBuiltins::None => false,
                | LibraryBuiltins::Except(names) => !names.contains(&library),
            };
        if !builtin {
            return Ok(());
        }
        let value = self.value(argument, source)?;
        let ty = self.draft.value_type(value);
        if !ty.is_int() {
            return Ok(());
        }
        if checked {
            let representation = self.repr(argument.ty, source)?;
            let zero = self.iconst(ty, 0);
            let negated = self.binary_inst(Opcode::Isub, InstFlags::empty(), zero, value);
            self.check_signed_overflow(
                Opcode::Isub,
                representation,
                [zero, value],
                negated,
                argument.ty,
                true,
                source,
            );
        }
        if trapv && !self.checks_replace_trapv() {
            let minimum = self.iconst(ty, i128::MIN >> (128 - ty.bits()));
            let overflow = self.icmp(IntCC::Eq, value, minimum);
            self.trap_if(overflow);
        }
        Ok(())
    }

    /// Whether Clang's signed-overflow check takes the place of `-ftrapv`'s
    /// trap, as Clang emits only the check, which can recover; GCC keeps both.
    fn checks_replace_trapv(&self) -> bool {
        !self.gcc_reports()
            && self.checks(crate::target::sanitizers::UbChecks::SIGNED_INTEGER_OVERFLOW)
    }

    /// Traps when `condition` holds, in a block of its own for each check:
    /// one block that every check of a long function branches to would
    /// make the dominator tree of the back ends quadratic to compute.
    pub(super) fn trap_if(&mut self, condition: Value) {
        if self.draft.constant(condition) == Some(0) {
            return;
        }
        let trap = self.draft.create_block(&[]);
        let next = self.draft.create_block(&[]);
        self.draft.brif(condition, trap, next);
        self.draft.seal(trap);
        self.draft.seal(next);
        self.draft.switch_to(trap);
        _ = self.draft.push(
            Op::Inst(InstData::Nullary {
                opcode: Opcode::Trap,
                ty:     Type::Ptr,
            }),
            None,
        );
        self.draft.terminate(Terminator::Unreachable);
        self.draft.switch_to(next);
    }

    pub(super) fn binary_inst(
        &mut self,
        opcode: Opcode,
        flags: InstFlags,
        a: Value,
        b: Value,
    ) -> Value {
        if opcode.is_float_binary() {
            self.assert_binary_floating(opcode, &[a, b]);
        }
        let ty = self.draft.value_type(a);
        self.inst(
            InstData::Binary {
                opcode,
                ty,
                flags,
                args: [a, b],
            },
            ty,
        )
    }

    pub(super) fn icmp(&mut self, cond: IntCC, a: Value, b: Value) -> Value {
        let ty = self.draft.value_type(a);
        self.inst(
            InstData::IntCompare {
                cond,
                ty,
                args: [a, b],
            },
            Type::I1,
        )
    }

    /// A floating constant of type `ty` given by its bits.
    pub(super) fn fconst(&mut self, ty: Type, bits: u128) -> Value {
        self.draft
            .push(Op::Fconst(ty, bits), Some(ty))
            .expect("a constant has a result")
    }

    /// A quiet floating comparison, which raises the invalid exception for
    /// a signaling NaN only.
    pub(super) fn fcmp(&mut self, cond: FloatCC, a: Value, b: Value) -> Value {
        self.float_compare(cond, InstFlags::empty(), a, b)
    }

    /// The floating comparison of a relational or equality operator: `<`,
    /// `<=`, `>` and `>=` are signaling where the unit makes them so
    /// (`signaling_compares`), and raise the invalid exception for a quiet
    /// NaN as well, while `==` and `!=` are always quiet.
    /// C99: §7.12.14 paragraph 1, p. 240; PDF p. 252; §F.3 paragraph 1,
    /// p. 446; PDF p. 458; IEEE 754-2008 §5.11, Table 5.3.
    pub(super) fn operator_fcmp(&mut self, cond: FloatCC, a: Value, b: Value) -> Value {
        let relational = matches!(
            cond,
            FloatCC::Olt | FloatCC::Ole | FloatCC::Ogt | FloatCC::Oge
        );
        let flags = if relational && self.unit.signaling_compares {
            InstFlags::SIGNALING
        } else {
            InstFlags::empty()
        };
        self.float_compare(cond, flags, a, b)
    }

    /// A floating comparison with `flags`, signaling or quiet.
    pub(super) fn float_compare(
        &mut self,
        cond: FloatCC,
        flags: InstFlags,
        a: Value,
        b: Value,
    ) -> Value {
        self.assert_binary_floating(Opcode::Fcmp, &[a, b]);
        let ty = self.draft.value_type(a);
        self.inst(
            InstData::FloatCompare {
                cond,
                flags,
                ty,
                args: [a, b],
            },
            Type::I1,
        )
    }

    pub(super) fn convert(&mut self, opcode: Opcode, to: Type, value: Value) -> Value {
        if matches!(
            opcode,
            Opcode::Fpext | Opcode::Fptrunc | Opcode::Fptosi | Opcode::Fptoui
        ) {
            self.assert_binary_floating(opcode, &[value]);
        }
        self.inst(
            InstData::Unary {
                opcode,
                ty: to,
                arg: value,
            },
            to,
        )
    }

    /// `null` or another operation without operands.
    pub(super) fn nullary(&mut self, opcode: Opcode) -> Value {
        self.inst(
            InstData::Nullary {
                opcode,
                ty: Type::Ptr,
            },
            Type::Ptr,
        )
    }

    /// `base` plus `offset` bytes, staying within the object it points into
    /// (§6.5.6p8), or wrapping around under `-fwrapv-pointer`.
    pub(super) fn ptr_add(&mut self, base: Value, offset: Value) -> Value {
        let flags = if self.unit.context.code_assumptions.wrapv_pointer {
            InstFlags::empty()
        } else {
            InstFlags::INBOUNDS
        };
        self.inst(
            InstData::Binary {
                opcode: Opcode::PtrAdd,
                ty: Type::Ptr,
                flags,
                args: [base, offset],
            },
            Type::Ptr,
        )
    }

    /// An integer value converted to the integer type `to`: sign- or
    /// zero-extended from its own signedness, or truncated. Constants fold.
    /// C99: §6.3.1.3, p. 43; PDF p. 55.
    pub(super) fn extend(&mut self, value: Value, signed: bool, to: Type) -> Value {
        let from = self.draft.value_type(value);
        if from == to {
            return value;
        }
        if let Some(constant) = self.draft.constant(value) {
            let constant = self.cast_constant(constant, from, signed, to);
            return self.iconst(to, constant);
        }
        let opcode = if from.bits() > to.bits() {
            Opcode::Trunc
        } else if signed {
            Opcode::Sext
        } else {
            Opcode::Zext
        };
        self.convert(opcode, to, value)
    }

    /// A value of the representation `representation` extended again from
    /// its width to its IR type, after an operation computed it in that
    /// type: a bit-precise integer narrower than its IR type keeps the bits
    /// above its width as copies of its sign bit, or zero if unsigned, so
    /// that every operation of the IR type reads its value. This also wraps
    /// an unsigned result modulo 2^width. Other values are unchanged.
    /// C23: §6.2.6.2 paragraphs 1-2, pp. 42-43; PDF pp. 55-56; §6.2.5
    /// paragraph 11, p. 40; PDF p. 53.
    pub(super) fn normalize(&mut self, value: Value, representation: Repr) -> Value {
        let Some((ty, signed, width)) = representation.narrow() else {
            return value;
        };
        let spare = ty.bits() - width;
        if let Some(constant) = self.draft.constant(value) {
            let low = constant.cast_unsigned() & (u128::MAX >> (128 - width));
            let extended = if signed && (low >> (width - 1)) & 1 == 1 {
                (low | !(u128::MAX >> (128 - width))).cast_signed()
            } else {
                low.cast_signed()
            };
            return self.iconst(ty, extended);
        }
        if signed {
            let count = self.iconst(ty, i128::from(spare));
            let raised = self.binary_inst(Opcode::Shl, InstFlags::empty(), value, count);
            self.binary_inst(Opcode::Ashr, InstFlags::empty(), raised, count)
        } else {
            let mask = self.iconst(ty, (u128::MAX >> (128 - width)).cast_signed());
            self.binary_inst(Opcode::And, InstFlags::empty(), value, mask)
        }
    }

    /// A constant of type `from` converted to `to`, as the IR prints it:
    /// the low bits, read back signed.
    #[expect(
        clippy::unused_self,
        reason = "Kept beside the other constant helpers for discoverability."
    )]
    pub(super) fn cast_constant(&self, value: i128, from: Type, signed: bool, to: Type) -> i128 {
        let bits = value as u128 & from.mask();
        let extended = if signed && from.bits() < 128 && bits >> (from.bits() - 1) & 1 == 1 {
            (bits | !from.mask()) as i128
        } else {
            bits as i128
        };
        let truncated = extended as u128 & to.mask();
        if to.bits() < 128 && truncated >> (to.bits() - 1) & 1 == 1 {
            (truncated | !to.mask()) as i128
        } else {
            truncated as i128
        }
    }
}

fn volatile(flags: MemFlags) -> InstFlags {
    if flags.volatile {
        InstFlags::VOLATILE
    } else {
        InstFlags::empty()
    }
}
