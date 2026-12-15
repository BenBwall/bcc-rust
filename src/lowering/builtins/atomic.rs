//! Atomic builtin execution uses retained operation and operand contracts.
//! Read `finish_atomic` first: queries and fences are direct; object operations
//! select scalar instructions or the runtime buffer path. `objects` implements
//! atomic lvalue access and CAS retry loops, `storage` packs object values and
//! calls the buffer runtime, and `instructions` emits ordered IR operations.
//!
//! C11: §7.17.3p6, pp. 275-276; PDF pp. 293-294;
//! §7.17.7.4p2, p. 283; PDF p. 301.
//! GNU extension: <https://gcc.gnu.org/onlinedocs/gcc/_005f_005fatomic-Builtins.html>

// Object access, representation and instruction emission.
mod instructions;
mod objects;
mod storage;

use super::super::{
    FunctionLowerer,
    Item,
    LoweringError,
    Operand,
    Place,
    ssa::Op,
    types,
};
use crate::{
    builtins::{
        AtomicBuiltin,
        AtomicFamily as F,
        AtomicOperation as O,
        AtomicRmw as R,
    },
    ir::{
        Align,
        AtomicOp as A,
        InstData,
        InstFlags,
        IntCC,
        MemoryOrder as M,
        Opcode,
        Type,
        Value,
        ValueList,
    },
    translation_phases::{
        SourceVectors,
        parsing::syntax::Expression,
        semantic_analysis::{
            BuiltinCallFacts,
            TypeId,
            TypeKind,
        },
    },
};

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    pub(super) fn finish_atomic(
        &mut self,
        e: &'tu Expression<'tu>,
        instance: &'tu BuiltinCallFacts<'tu>,
        builtin: AtomicBuiltin,
        items: &[Item],
    ) -> Result<Operand, LoweringError> {
        let source = e.source_vectors;
        let order_at = |index: usize| {
            instance.operands[index]
                .integer
                .map_or(M::SeqCst, |n| M::from_c(n.value))
        };
        if matches!(builtin.operation, O::AlwaysLockFree | O::IsLockFree) {
            if let Some(value) = instance.integer {
                return Ok(Operand::Value(self.iconst(Type::I8, value.value)));
            }
            if builtin.operation == O::IsLockFree
                && matches!(
                    self.unit.target,
                    crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
                )
            {
                return self.library_lock_free(builtin, items, source);
            }
            let size = self.value(items[0], source)?;
            let ty = self.draft.value_type(size);
            let mut lock_free = self.iconst(Type::I1, 0);
            for size_value in [0, 1, 2, 4, 8] {
                let n = self.iconst(ty, size_value);
                let equal = self.icmp(IntCC::Eq, size, n);
                lock_free = self.plain(Opcode::Or, lock_free, equal);
            }
            if items.len() > 1 {
                let pointer = self.value(items[1], source)?;
                let pointer = if self.draft.value_type(pointer) == Type::Ptr {
                    self.convert(Opcode::Ptrtoint, Type::I64, pointer)
                } else {
                    // The query contract accepts integer null pointer
                    // constants without recording a pointer conversion.
                    self.extend(pointer, false, Type::I64)
                };
                let size = self.extend(size, false, Type::I64);
                let one = self.iconst(Type::I64, 1);
                let mask = self.plain(Opcode::Isub, size, one);
                let low = self.plain(Opcode::And, pointer, mask);
                let zero = self.iconst(Type::I64, 0);
                let aligned = self.icmp(IntCC::Eq, low, zero);
                let empty = self.icmp(IntCC::Eq, size, zero);
                let aligned = self.plain(Opcode::Or, aligned, empty);
                lock_free = self.plain(Opcode::And, lock_free, aligned);
            }
            return Ok(Operand::Value(self.convert(
                Opcode::Zext,
                Type::I8,
                lock_free,
            )));
        }
        let mut order = if builtin.family == F::Sync {
            match builtin.operation {
                | O::Exchange => M::Acquire,
                | O::Clear => M::Release,
                | _ => M::SeqCst,
            }
        } else if builtin.operation == O::Init {
            M::Relaxed
        } else {
            order_at(builtin.count - 1 - usize::from(builtin.operation == O::Compare))
        };
        if builtin.operation == O::Compare
            && builtin.family != F::Sync
            && instance.operands[builtin.count - 1].integer.is_none()
        {
            // GCC permits dynamic orders to use seq_cst. Strengthen success
            // too, so a dynamic failure never outranks the emitted success.
            order = M::SeqCst;
        }
        if matches!(builtin.operation, O::ThreadFence | O::SignalFence) {
            _ = self.atomic_inst(
                if builtin.operation == O::ThreadFence {
                    A::ThreadFence
                } else {
                    A::SignalFence
                },
                Type::I8,
                &[],
                [order, M::Relaxed],
                Align::BYTE,
                false,
            );
            return Ok(Operand::Void);
        }
        let object = instance
            .operation_type
            .ok_or_else(|| LoweringError::missing("atomic object type is not retained", source))?;
        let value_type = self.unit.sema.types.non_atomic(object).unqualified();
        let address = self.value(items[0], source)?;
        // `__atomic_test_and_set` and `__atomic_clear` access one byte of
        // any object (GCC manual, "__atomic Builtins").
        let layout = if matches!(builtin.operation, O::TestSet | O::Clear) {
            crate::target::Layout { size: 1, align: 1 }
        } else {
            types::layout(&self.unit.sema.types, object)
                .map_err(|kind| super::super::module_items::at(kind, source))?
        };
        // GCC and Clang expand the generic `__atomic_load`, `__atomic_store`,
        // `__atomic_exchange` and `__atomic_compare_exchange` inline for an
        // aligned object of 1, 2, 4 or 8 bytes and call libatomic for other
        // sizes (GCC manual, "__atomic Builtins"). An under-aligned object
        // keeps the library call, as Clang's does.
        //
        // An array, structure, union or vector keeps the byte operations at
        // every size. Its padding, and a member never stored, hold bytes the
        // program never wrote, which read as poison, and an integer read
        // of them is poison as a whole (`middle-end.md`, "Undefined
        // behaviour"). The object's scalar load, the old value of an exchange
        // and the value a compare-exchange observes would then take its
        // defined members with them, and no freeze afterwards brings them
        // back. Yet such an object's value is never a trap representation, so
        // copying it must keep them; the byte operations move each byte on
        // its own, and a compare-exchange compares "the contents" of the two
        // objects, padding included, as stored (GCC manual, "__atomic
        // Builtins").
        // C99: §6.2.6.1 paragraph 6, p. 38; PDF p. 50.
        let aggregate = matches!(self.repr(value_type, source)?, types::Repr::Aggregate);
        let inline_generic = builtin.generic
            && !aggregate
            && matches!(layout.size, 1 | 2 | 4 | 8)
            && self.repr(value_type, source)?.value_type() != Some(Type::F80)
            && self.place_alignment(address, types::align(layout)).bytes() >= layout.size;
        // An object below the alignment of its size takes libatomic's
        // generic routines for the operations they have, as an lvalue of it
        // does (`objects.rs`); a read-modify-write of it is a
        // compare-exchange loop over them (`Self::under_aligned_rmw`).
        let below_size = self.place_alignment(address, types::align(layout)).bytes() < layout.size;
        let under_aligned = below_size
            && matches!(
                builtin.operation,
                O::Load | O::Store | O::Exchange | O::Compare | O::ValueCompare | O::Init
            );
        if builtin.generic && !inline_generic
            || aggregate
            || under_aligned
            || !matches!(layout.size, 1 | 2 | 4 | 8 | 16)
        {
            return self.finish_atomic_buffer(e, instance, builtin, items, object, order);
        }
        let floating_type = self
            .repr(value_type, source)?
            .value_type()
            .filter(|ty| ty.is_float());
        if floating_type == Some(Type::F80)
            && matches!(builtin.operation, O::FetchAdd | O::FetchSub)
            || floating_type.is_some() && builtin.operation == O::FetchMinMax
        {
            let initial = self.atomic_read(address, object, value_type, source)?;
            let right = items[1];
            let place = Item {
                ty:      object,
                operand: Operand::Place(Place::Memory(address)),
            };
            let (old, updated) = self.atomic_update(place, initial, source, |this, old| {
                let a = this.value(old, source)?;
                let b = this.value(right, source)?;
                let value = if matches!(builtin.operation, O::FetchAdd | O::FetchSub) {
                    this.plain(
                        if builtin.operation == O::FetchAdd {
                            Opcode::Fadd
                        } else {
                            Opcode::Fsub
                        },
                        a,
                        b,
                    )
                } else {
                    this.atomic_float_extreme(builtin.rmw == R::Min, a, b)
                };
                Ok(Item {
                    operand: Operand::Value(value),
                    ty:      value_type,
                })
            })?;
            return Ok(if builtin.return_new {
                updated.operand
            } else {
                old.operand
            });
        }
        let bits_ty = types::int_type(u32::try_from(layout.size * 8).expect("small atomic width"));
        let align = self.place_alignment(address, types::align(layout));
        let volatile = types::is_volatile(object);
        if builtin.operation == O::Init {
            let bits = self.atomic_item_bits(items[1], bits_ty, source)?;
            self.plain_store_bits(bits, address, align, volatile);
            return Ok(Operand::Void);
        }
        if builtin.operation == O::Load {
            let bits = self
                .atomic_inst(
                    A::Load,
                    bits_ty,
                    &[address],
                    [order, M::Relaxed],
                    align,
                    volatile,
                )
                .expect("atomic load result");
            if builtin.generic {
                let destination = self.value(items[1], source)?;
                self.store_atomic_buffer(bits, destination, value_type, source)?;
                return Ok(Operand::Void);
            }
            return self
                .atomic_bits_item(bits, value_type, source)
                .map(|item| item.operand);
        }
        if matches!(builtin.operation, O::Compare | O::ValueCompare) {
            let expected_address = if builtin.family == F::Sync {
                None
            } else {
                Some(self.value(items[1], source)?)
            };
            let expected = if let Some(expected) = expected_address {
                self.load_atomic_buffer(expected, value_type, bits_ty, source)?
            } else {
                self.atomic_item_bits(items[1], bits_ty, source)?
            };
            let desired = if builtin.generic {
                let desired = self.value(items[2], source)?;
                self.load_atomic_buffer(desired, value_type, bits_ty, source)?
            } else {
                self.atomic_item_bits(items[2], bits_ty, source)?
            };
            let failure = if builtin.family == F::Sync {
                M::SeqCst
            } else {
                order_at(builtin.count - 1)
            };
            let observed = self
                .atomic_inst(
                    A::CompareExchange,
                    bits_ty,
                    &[address, desired, expected],
                    [order, failure],
                    align,
                    volatile,
                )
                .expect("compare result");
            if builtin.operation == O::ValueCompare {
                return self
                    .atomic_bits_item(observed, value_type, source)
                    .map(|item| item.operand);
            }
            let success = self.icmp(IntCC::Eq, observed, expected);
            if let Some(expected_address) = expected_address {
                let failed = self.draft.create_block(&[]);
                let continuation = self.draft.create_block(&[]);
                self.draft.brif(success, continuation, failed);
                self.draft.seal(failed);
                self.draft.switch_to(failed);
                self.store_atomic_buffer(observed, expected_address, value_type, source)?;
                self.draft.jump(continuation, &[]);
                self.draft.seal(continuation);
                self.draft.switch_to(continuation);
            }
            return Ok(Operand::Value(self.convert(
                Opcode::Zext,
                Type::I8,
                success,
            )));
        }
        let mut operand = if matches!(builtin.operation, O::TestSet | O::Clear) {
            self.iconst(bits_ty, i128::from(builtin.operation == O::TestSet))
        } else if builtin.generic {
            let buffer = self.value(items[1], source)?;
            self.load_atomic_buffer(buffer, value_type, bits_ty, source)?
        } else if matches!(builtin.operation, O::FetchAdd | O::FetchSub)
            && matches!(self.unit.sema.types.kind(value_type), TypeKind::Pointer(_))
        {
            let value = self.value(items[1], source)?;
            let value = if self.draft.value_type(value) == Type::Ptr {
                self.convert(Opcode::Ptrtoint, bits_ty, value)
            } else {
                self.extend(value, true, bits_ty)
            };
            if builtin.family == F::C11 {
                let target =
                    types::target_type(&self.unit.sema.types, value_type).expect("pointer target");
                let size = self.runtime_size(target, source)?;
                let size = self.extend(size, false, bits_ty);
                self.plain(Opcode::Imul, value, size)
            } else {
                value
            }
        } else {
            self.atomic_item_bits(items[1], bits_ty, source)?
        };
        let mut op = match builtin.operation {
            | O::Store | O::Clear => A::Store,
            | O::Exchange | O::TestSet => A::Exchange,
            | _ => match builtin.rmw {
                | R::Exchange => A::Exchange,
                | R::Add => A::Add,
                | R::Sub => A::Sub,
                | R::And => A::And,
                | R::Or => A::Or,
                | R::Xor => A::Xor,
                | R::Nand => A::Nand,
                | R::Min =>
                    if self.repr(value_type, source)?.signed() {
                        A::Min
                    } else {
                        A::Umin
                    },
                | R::Max =>
                    if self.repr(value_type, source)?.signed() {
                        A::Max
                    } else {
                        A::Umax
                    },
            },
        };
        let floating = self
            .repr(value_type, source)?
            .value_type()
            .filter(|ty| ty.is_float());
        let atomic_ty = if let Some(float_ty) = floating {
            if matches!(
                builtin.operation,
                O::FetchAdd | O::FetchSub | O::FetchMinMax
            ) {
                op = match builtin.rmw {
                    | R::Add => A::Fadd,
                    | R::Sub => A::Fsub,
                    | R::Min => A::Fmin,
                    | _ => A::Fmax,
                };
                operand = self.convert(Opcode::Bitcast, float_ty, operand);
                float_ty
            } else {
                bits_ty
            }
        } else {
            bits_ty
        };
        if below_size
            && matches!(
                builtin.operation,
                O::FetchAdd | O::FetchSub | O::FetchBitwise | O::FetchMinMax
            )
        {
            let (old, updated) = self.under_aligned_rmw(
                op,
                operand,
                Item {
                    ty:      object,
                    operand: Operand::Place(Place::Memory(address)),
                },
                (bits_ty, atomic_ty),
                source,
            )?;
            return Ok(if builtin.return_new {
                updated.operand
            } else {
                old.operand
            });
        }
        let result = self.atomic_inst(
            op,
            atomic_ty,
            &[address, operand],
            [order, M::Relaxed],
            align,
            volatile,
        );
        if matches!(builtin.operation, O::Store | O::Clear) {
            return Ok(Operand::Void);
        }
        let old = result.expect("atomic RMW result");
        if builtin.generic {
            let destination = self.value(items[2], source)?;
            self.store_atomic_buffer(old, destination, value_type, source)?;
            return Ok(Operand::Void);
        }
        if builtin.operation == O::TestSet {
            let zero = self.iconst(bits_ty, 0);
            let nonzero = self.icmp(IntCC::Ne, old, zero);
            return Ok(Operand::Value(self.convert(
                Opcode::Zext,
                Type::I8,
                nonzero,
            )));
        }
        let value = if builtin.return_new {
            self.atomic_updated(op, old, operand)
        } else {
            old
        };
        let value = if atomic_ty.is_float() {
            self.convert(Opcode::Bitcast, bits_ty, value)
        } else {
            value
        };
        self.atomic_bits_item(value, value_type, source)
            .map(|item| item.operand)
    }
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// A read-modify-write builtin `op` with `operand` on an object below the
    /// alignment of its size, as a member of a packed structure is: no
    /// instruction makes it atomic, so, as Clang emits it, the object is
    /// read with libatomic's generic `__atomic_load` and updated by a loop
    /// of its generic `__atomic_compare_exchange`, which retries from the
    /// value it found (`Self::atomic_update`). The library routines are
    /// sequentially consistent, which every requested order allows. GCC
    /// instead issues the `lock`-prefixed instruction on the misaligned
    /// address, which x86 makes atomic across a cache line only with a
    /// bus lock. `types` holds the object's integer type of its size and
    /// the type the operation computes in (a floating type for a floating
    /// `fetch_add`). Returns the old value and the new.
    /// C11: §7.17.7.5 paragraphs 2-3, pp. 284-285; PDF pp. 302-303.
    /// GNU extension: GCC manual, "`__atomic` Builtins".
    fn under_aligned_rmw(
        &mut self,
        op: A,
        operand: Value,
        place: Item,
        (bits_ty, atomic_ty): (Type, Type),
        source: SourceVectors,
    ) -> Result<(Item, Item), LoweringError> {
        let Operand::Place(Place::Memory(address)) = place.operand else {
            return Err(LoweringError::missing(
                "atomic update has no storage",
                source,
            ));
        };
        let value_type = self.unit.sema.types.non_atomic(place.ty).unqualified();
        let initial = self.atomic_read(address, place.ty, value_type, source)?;
        self.atomic_update(place, initial, source, |this, old| {
            let bits = this.atomic_item_bits(old, bits_ty, source)?;
            let floating = atomic_ty.is_float();
            let value = if floating {
                this.convert(Opcode::Bitcast, atomic_ty, bits)
            } else {
                bits
            };
            let updated = this.atomic_updated(op, value, operand);
            let updated = if floating {
                this.convert(Opcode::Bitcast, bits_ty, updated)
            } else {
                updated
            };
            this.atomic_bits_item(updated, value_type, source)
        })
    }

    /// `__atomic_is_lock_free (size, ptr)` or `__c11_atomic_is_lock_free
    /// (size)` that semantic analysis could not decide: a call of
    /// libatomic's routine of the same name, `bool (size_t, const volatile
    /// void *)`, as GCC and Clang emit on Linux. The answer is the
    /// processor's, which libatomic reads at run time (16 bytes are lock
    /// free where it finds `cmpxchg16b` and atomic vector loads), and a
    /// program may define the routine itself (GCC's `atomic-lockfree`
    /// test does). Its `bool` comes back as GCC reads it: the low byte,
    /// unnormalized. The C11 form passes a null pointer, as Clang's does.
    /// Other targets keep the inline answer, since their C runtimes have no
    /// libatomic. GNU extension: GCC manual, "`__atomic` Builtins".
    fn library_lock_free(
        &mut self,
        builtin: AtomicBuiltin,
        items: &[Item],
        source: SourceVectors,
    ) -> Result<Operand, LoweringError> {
        let size = self.value(items[0], source)?;
        let size = self.extend(size, false, Type::I64);
        let pointer = if items.len() > 1 {
            let pointer = self.value(items[1], source)?;
            if self.draft.value_type(pointer) == Type::Ptr {
                pointer
            } else {
                // An integer null pointer constant, which the query contract
                // takes without recording a pointer conversion.
                let integer = self.extend(pointer, false, Type::I64);
                self.convert(Opcode::Inttoptr, Type::Ptr, integer)
            }
        } else {
            self.nullary(Opcode::Null)
        };
        let signature = crate::ir::Signature {
            params:           &[Type::I64, Type::Ptr],
            aggregates:       &[],
            noundef:          &[],
            result:           Some(Type::I8),
            variadic:         false,
            variadic_fixed:   None,
            extensions:       &[],
            result_extension: None,
            result_noundef:   false,
            variadic_noundef: false,
            chain:            false,
        };
        let function = self.unit.runtime_function(
            "__atomic_is_lock_free",
            signature,
            super::super::errors::RuntimeCaller::Builtin(if builtin.family == F::C11 {
                "__c11_atomic_is_lock_free"
            } else {
                "__atomic_is_lock_free"
            }),
            source,
        )?;
        let result = self
            .call_runtime(function, &[size, pointer], Some(Type::I8))
            .expect("the routine returns a value");
        Ok(Operand::Value(result))
    }
}
