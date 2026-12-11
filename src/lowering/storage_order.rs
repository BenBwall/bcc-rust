//! GCC's `scalar_storage_order`: reads and writes of scalars that a record
//! stores in the byte order opposite the target's.
//!
//! Semantic analysis marks each expression that designates such a scalar
//! (`ReverseStorage::reverse_scalar`); its place is a [`Place::Reversed`], or a
//! [`Place::BitField`] whose [`BitField::reverse`] is set. A read loads the
//! scalar's bytes as an integer of its size, swaps them with `bswap` and
//! reinterprets the result as the scalar's type; a write does the opposite.
//! A complex scalar reverses each of its parts on its own, as GCC does. The
//! swap is an ordinary instruction, so the optimizer and every back end see
//! a plain load or store of the bytes in memory and need no order of their
//! own: copies of the whole record move the bytes unchanged.
//!
//! A reverse bit-field keeps the bit offset the record's layout gave it,
//! counted from the other end: GCC numbers a reverse record's bits from the
//! most significant bit of each byte, so the field's bytes, read as one
//! big-endian integer, hold it `8 * span - shift - width` bits from the
//! bottom. `bit_fields.rs` reads and writes the same bytes as for a native
//! field, in mirrored order ([`FunctionLowerer::reverse_bit_field`]).
//!
//! GCC implements no reverse access for the x87 extended format, and
//! semantic analysis refuses it and an atomic scalar; a wide `_BitInt` is
//! refused here.
//! GNU extension: GCC manual, "Common Type Attributes",
//! `scalar_storage_order`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
//! C99: §6.2.6.1 paragraph 2, p. 37; PDF p. 49 (the order of an object's
//! bytes is implementation-defined).

use super::{
    Construct,
    FunctionLowerer,
    LoweringError,
    module_items::at,
    types::{
        self,
        Repr,
    },
    work::{
        BitField,
        Item,
        Operand,
        Place,
    },
};
use crate::{
    ir::{
        Align,
        InstData,
        InstFlags,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            TypeId,
            TypeKind,
            Types,
        },
    },
};

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// The value of the scalar of C type `ty` stored at `address` with its
    /// bytes reversed.
    pub(super) fn read_reversed(
        &mut self,
        address: Value,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Operand, LoweringError> {
        let representation = self.reversible(ty, source)?;
        let layout = types::layout(&self.unit.sema.types, ty).map_err(|kind| at(kind, source))?;
        let align = self.place_alignment(address, types::align(layout));
        let flags = access_flags(types::is_volatile(ty));
        if let Repr::Complex { component } = representation {
            let half = layout.size / 2;
            let align = Align::from_bytes(align.bytes().min(half)).unwrap_or(Align::BYTE);
            let mut values = [address; 2];
            for (index, value) in values.iter_mut().enumerate() {
                let part = self.offset_address(address, index as u64 * half);
                *value = self.load_reversed(part, component, flags, align);
            }
            return Ok(self.complex_pair(values));
        }
        let value_type = representation
            .value_type()
            .ok_or_else(|| LoweringError::missing("a read has no value type", source))?;
        let loaded = self.load_reversed(address, value_type, flags, align);
        Ok(Operand::Value(self.normalize(loaded, representation)))
    }

    /// Stores `value` in the scalar of C type `ty` at `address` with its
    /// bytes reversed.
    pub(super) fn write_reversed(
        &mut self,
        address: Value,
        ty: TypeId,
        value: Item,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let representation = self.reversible(ty, source)?;
        let layout = types::layout(&self.unit.sema.types, ty).map_err(|kind| at(kind, source))?;
        let align = self.place_alignment(address, types::align(layout));
        let flags = access_flags(types::is_volatile(ty));
        if matches!(representation, Repr::Complex { .. }) {
            let value = self.settle(value);
            let pair = self.complex_parts(value, source)?;
            let half = layout.size / 2;
            let align = Align::from_bytes(align.bytes().min(half)).unwrap_or(Align::BYTE);
            for (index, part) in pair.into_iter().enumerate() {
                let to = self.offset_address(address, index as u64 * half);
                self.store_reversed(part, to, flags, align);
            }
            return Ok(());
        }
        let value = self.value(value, source)?;
        self.store_reversed(value, address, flags, align);
        Ok(())
    }

    /// Reads the part, of C type `ty`, of the volatile complex scalar in
    /// reverse order at `whole`, as GCC does: both parts, real first, each
    /// a volatile access.
    pub(super) fn read_reversed_part(
        &mut self,
        whole: Value,
        imaginary: bool,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Operand, LoweringError> {
        let representation = self.reversible(ty, source)?;
        let layout = types::layout(&self.unit.sema.types, ty).map_err(|kind| at(kind, source))?;
        let align = self.place_alignment(whole, types::align(layout));
        let value_type = representation
            .value_type()
            .ok_or_else(|| LoweringError::missing("a read has no value type", source))?;
        let flags = access_flags(true);
        let real = self.load_reversed(whole, value_type, flags, align);
        let address = self.offset_address(whole, layout.size);
        let imag = self.load_reversed(address, value_type, flags, align);
        let loaded = if imaginary { imag } else { real };
        Ok(Operand::Value(self.normalize(loaded, representation)))
    }

    /// The address of the part, of C type `ty`, of the complex scalar at
    /// `whole`.
    pub(super) fn reversed_part_address(
        &mut self,
        whole: Value,
        imaginary: bool,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        if !imaginary {
            return Ok(whole);
        }
        let size = types::layout(&self.unit.sema.types, ty)
            .map_err(|kind| at(kind, source))?
            .size;
        Ok(self.offset_address(whole, size))
    }

    /// The place at `address` of the member of type `member` that a cast to
    /// the union type `union`, or a transparent union argument, stores at
    /// the union's start: reverse when the union is and the member is one
    /// of the scalars GCC reverses.
    pub(super) fn union_member_place(
        &self,
        union: TypeId,
        member: TypeId,
        address: Value,
    ) -> Place {
        if reverse_member(&self.unit.sema.types, union, member) {
            Place::Reversed(address)
        } else {
            Place::Memory(address)
        }
    }

    /// The representation of a scalar of type `ty` that a reverse place
    /// holds, or the refusal of one with no reverse access.
    fn reversible(&self, ty: TypeId, source: SourceVectors) -> Result<Repr, LoweringError> {
        let unsupported = || LoweringError::unsupported(Construct::ReverseStorageOrder, source);
        if self.wide_bit_int(ty).is_some() {
            return Err(unsupported());
        }
        let representation = self.repr(ty, source)?;
        match representation {
            | Repr::Int { .. } | Repr::Bool => Ok(representation),
            | Repr::Float { ty } | Repr::Complex { component: ty } if carrier(ty).is_some() =>
                Ok(representation),
            | _ => Err(unsupported()),
        }
    }

    /// Loads a `ty` whose bytes are stored in reverse.
    fn load_reversed(&mut self, address: Value, ty: Type, flags: InstFlags, align: Align) -> Value {
        let carrier = carrier(ty).expect("a reversible scalar has an integer of its size");
        let loaded = self.inst(
            InstData::Load {
                ty: carrier,
                flags,
                align,
                tag: None,
                addr: address,
            },
            carrier,
        );
        let swapped = self.byte_swap(loaded);
        if carrier == ty {
            swapped
        } else {
            self.convert(Opcode::Bitcast, ty, swapped)
        }
    }

    /// Stores `value` with its bytes reversed.
    fn store_reversed(&mut self, value: Value, address: Value, flags: InstFlags, align: Align) {
        let ty = self.draft.value_type(value);
        let carrier = carrier(ty).expect("a reversible scalar has an integer of its size");
        let bits = if carrier == ty {
            value
        } else {
            self.convert(Opcode::Bitcast, carrier, value)
        };
        let swapped = self.byte_swap(bits);
        _ = self.draft.push(
            self.memory_op(InstData::Store {
                ty: carrier,
                flags,
                align,
                tag: None,
                args: [swapped, address],
            }),
            None,
        );
    }

    /// `value`, an integer, with its bytes in the opposite order. A 128-bit
    /// integer is its swapped halves, exchanged: every back end swaps 64
    /// bits.
    pub(super) fn byte_swap(&mut self, value: Value) -> Value {
        let ty = self.draft.value_type(value);
        match ty {
            | Type::I16 | Type::I32 | Type::I64 => self.convert(Opcode::Bswap, ty, value),
            | Type::I128 => {
                let shift = self.iconst(Type::I128, 64);
                let low = self.convert(Opcode::Trunc, Type::I64, value);
                let high = self.binary_inst(Opcode::Lshr, InstFlags::empty(), value, shift);
                let high = self.convert(Opcode::Trunc, Type::I64, high);
                let low = self.convert(Opcode::Bswap, Type::I64, low);
                let high = self.convert(Opcode::Bswap, Type::I64, high);
                let low = self.extend(low, false, Type::I128);
                let high = self.extend(high, false, Type::I128);
                let low = self.binary_inst(Opcode::Shl, InstFlags::empty(), low, shift);
                self.binary_inst(Opcode::Or, InstFlags::empty(), low, high)
            },
            | _ => value,
        }
    }

    /// `field`, laid out in the target's bit order, as the reverse record
    /// that holds it stores it: at the mirrored shift, in bytes that
    /// `bit_fields.rs` reads last to first. GCC refuses neither a `_BitInt`
    /// nor `-fstrict-volatile-bitfields` here; bcc implements neither.
    pub(super) fn reverse_bit_field(
        &self,
        field: BitField,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<BitField, LoweringError> {
        if self.wide_bit_int(ty).is_some() || field.span > 16 {
            return Err(LoweringError::unsupported(
                Construct::ReverseStorageOrder,
                source,
            ));
        }
        Ok(BitField {
            shift: field.span * 8 - field.shift - field.width,
            reverse: true,
            ..field
        })
    }
}

/// Whether a direct member of type `member` of the record type `record` is
/// a scalar stored with its bytes reversed: the record is in reverse storage
/// order and the member has an integer, floating or complex type.
pub(super) fn reverse_member(types: &Types<'_>, record: TypeId, member: TypeId) -> bool {
    matches!(
        types.kind(types.non_atomic(record)),
        TypeKind::Tag(id) if types.tags[id].reverse_storage.get()
    ) && matches!(
        types::repr(types, member),
        Ok(Repr::Int { .. } | Repr::Bool | Repr::Float { .. } | Repr::Complex { .. })
    )
}

/// The integer type of the size of `ty`, whose `bswap` reverses its bytes;
/// none for the x87 extended format and for pointers, which GCC leaves in
/// the target's order.
fn carrier(ty: Type) -> Option<Type> {
    match ty {
        | Type::I1 | Type::I8 => Some(Type::I8),
        | Type::I16 | Type::F16 | Type::BF16 => Some(Type::I16),
        | Type::I32 | Type::F32 => Some(Type::I32),
        | Type::I64 | Type::F64 => Some(Type::I64),
        | Type::I128 | Type::F128 => Some(Type::I128),
        | Type::F80 | Type::Ptr => None,
    }
}

fn access_flags(volatile: bool) -> InstFlags {
    if volatile {
        InstFlags::VOLATILE
    } else {
        InstFlags::empty()
    }
}
