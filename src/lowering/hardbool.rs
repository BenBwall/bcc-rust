//! GCC's `hardbool` types: the conversions between a hardbool value and
//! the others, and the check of a pattern read from memory.
//!
//! A value of a hardbool type is held as the pattern of its compatible
//! integer type (`Repr::Int`), as the object stores it. Semantic analysis
//! converts the value of every hardbool operand to `_Bool` before an
//! operator, a call or a store uses it (`ExpressionInfo` records an lvalue
//! conversion to `_Bool` for an object, an arithmetic conversion for any
//! other operand); that conversion compares the pattern with the type's two
//! and traps on any other, as GCC's `__builtin_trap` does, so a stray
//! pattern stops the program wherever it is read. A conversion to a hardbool
//! type takes its operand's truth, as one to `_Bool` does, and selects the
//! pattern for it. A bit-field holds the patterns cut to its width
//! (`Hardbool::in_width`), which a write of the full pattern stores and a
//! read compares with.
//!
//! The trap is an ordinary `trap` instruction ending its own block, which no
//! pass removes, so the check survives optimization; a load carries no range
//! assumption, so nothing is deduced from a pattern before it is checked.
//! GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>

use super::{
    FunctionLowerer,
    LoweringError,
    work::{
        Item,
        Operand,
        Place,
    },
};
use crate::{
    ir::{
        InstFlags,
        IntCC,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            Hardbool,
            TypeId,
        },
    },
};

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// The representations of `ty` if it is a hardbool type.
    pub(super) fn hardbool(&self, ty: TypeId) -> Option<Hardbool> {
        self.unit.sema.types.hardbool(ty)
    }

    /// The value of the hardbool object of type `ty` at `place`, read and
    /// converted to `to` by [`Self::convert_from_hardbool`].
    pub(super) fn read_hardbool(
        &mut self,
        place: Place,
        ty: TypeId,
        to: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let truth = self.read_hardbool_truth(place, ty, source)?;
        self.convert_value(truth, to, source)
    }

    /// [`Self::hardbool_truth`] of the hardbool object of type `ty` at
    /// `place`, for a reader with no `_Bool` type to convert to.
    pub(super) fn read_hardbool_truth(
        &mut self,
        place: Place,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let pattern = self.unit.sema.types.non_atomic(ty).unqualified();
        let raw = self.read(place, ty, pattern, source)?;
        self.hardbool_truth(raw, Some(place), source)
    }

    /// `item`, a pattern of the hardbool type `item.ty` read from `place`
    /// or computed, converted to `to` through [`Self::hardbool_truth`].
    pub(super) fn convert_from_hardbool(
        &mut self,
        item: Item,
        place: Option<Place>,
        to: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let truth = self.hardbool_truth(item, place, source)?;
        self.convert_value(truth, to, source)
    }

    /// The truth of `item`, a pattern of the hardbool type `item.ty` read
    /// from `place` or computed: checked to be one of the type's two
    /// patterns, which traps otherwise, and true when it is the true one.
    /// A bit-field place compares the patterns cut to its width. The result
    /// is a truth operand of the hardbool type, which every conversion
    /// takes as `_Bool`'s value.
    pub(super) fn hardbool_truth(
        &mut self,
        item: Item,
        place: Option<Place>,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let patterns = self.hardbool(item.ty).ok_or_else(|| {
            LoweringError::missing("a hardbool conversion has no hardbool operand", source)
        })?;
        let patterns = match place {
            | Some(Place::BitField(_, field)) => patterns.in_width(field.width, field.signed),
            | _ => patterns,
        };
        let value = self.value(item, source)?;
        // A pattern this function selected is valid: its truth is the
        // selection's, and no check is needed.
        let truth = if let Some(&condition) = self.hardbool_selects.get(&value) {
            condition
        } else {
            let ty = self.draft.value_type(value);
            let true_value = self.iconst(ty, patterns.true_value);
            let false_value = self.iconst(ty, patterns.false_value);
            let truth = self.icmp(IntCC::Eq, value, true_value);
            let falsity = self.icmp(IntCC::Eq, value, false_value);
            let valid = self.binary_inst(Opcode::Or, InstFlags::empty(), truth, falsity);
            let one = self.iconst(Type::I1, 1);
            let invalid = self.binary_inst(Opcode::Xor, InstFlags::empty(), valid, one);
            self.trap_if(invalid);
            truth
        };
        Ok(Item {
            operand: Operand::Truth(truth),
            ty:      item.ty,
        })
    }

    /// `item` converted to the hardbool type `to`: the true pattern when
    /// its value is nonzero, else the false one.
    pub(super) fn convert_to_hardbool(
        &mut self,
        item: Item,
        to: TypeId,
        source: SourceVectors,
    ) -> Result<Item, LoweringError> {
        let patterns = self.hardbool(to).ok_or_else(|| {
            LoweringError::missing("a hardbool conversion has no hardbool result", source)
        })?;
        let truth = self.truth(item, source)?;
        let ty = self.value_type(to, source)?;
        let value = self.hardbool_pattern(truth, patterns, ty);
        Ok(Item {
            operand: Operand::Value(value),
            ty:      to,
        })
    }

    /// The pattern of `patterns` for the `i1` truth `truth`, in IR type `ty`.
    pub(super) fn hardbool_pattern(&mut self, truth: Value, patterns: Hardbool, ty: Type) -> Value {
        if let Some(constant) = self.draft.constant(truth) {
            return self.iconst(ty, patterns.pattern(constant != 0));
        }
        let true_value = self.iconst(ty, patterns.true_value);
        let false_value = self.iconst(ty, patterns.false_value);
        let pattern = self.choose(truth, true_value, false_value);
        _ = self.hardbool_selects.insert(pattern, truth);
        pattern
    }
}
