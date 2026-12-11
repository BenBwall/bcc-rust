//! Which expressions designate storage in the byte order opposite to the
//! target's, under GCC's `scalar_storage_order`
//! (`attributes/storage_order.rs` records the order of each record).
//!
//! GCC marks a record type, and the type of each array member whose
//! elements are scalars wider than a byte, with the reverse order, so the
//! order travels with a type. bcc's records are nominal and its array types
//! shared, so the order travels with the expression instead
//! ([`ReverseStorage`] in [`ExpressionInfo`]): a member of a reverse record
//! designates a reverse scalar or a reverse array, a subscript of a reverse
//! array designates its element, and the address of a reverse array, or the
//! pointer an array of reverse arrays decays to, still points to one, so
//! `*`, `[]` and pointer arithmetic on it reach reverse storage again.
//! Parentheses, `__extension__` and selections keep the fact. A conversion
//! to any other pointer (a cast, an assignment, a conditional or comma
//! operand) loses it, as a declared pointer type does in GCC; where GCC's
//! type would still carry the order through such a value (`__typeof__`,
//! `__auto_type`) bcc refuses the expression.
//!
//! Lowering reverses the bytes of every access to a [`ReverseStorage::Scalar`]
//! place. As GCC does, the address of such a scalar is an error, the
//! address of a reverse array is a warning (`-Wscalar-storage-order`), and
//! so is a union member whose record type has another order than the union.
//! An atomic scalar and the x87 extended format have no reverse access in
//! GCC either.
//! GNU extension: GCC manual, "Common Type Attributes",
//! `scalar_storage_order`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
//! C99: §6.2.6.1 paragraph 2, p. 37; PDF p. 49 (the order of an object's
//! bytes is implementation-defined).

use super::{
    super::{
        Analyzer,
        SemanticErrorKind,
        compiler_wording::ConversionSite,
        types::{
            TagKind,
            TypeId,
            TypeKind,
        },
    },
    ExpressionInfo,
};
use crate::{
    target::Scalar,
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            Expression,
            ExpressionType,
        },
    },
};

/// The byte order of the storage an expression designates or points to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ReverseStorage {
    /// The target's own order, or no storage at all.
    #[default]
    None,
    /// An lvalue for a scalar stored with its bytes reversed.
    Scalar,
    /// An array whose scalar elements, however deeply nested in arrays, are
    /// stored with their bytes reversed.
    Array,
    /// A pointer to such an array.
    ArrayPointer,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// The order of member access `e`, whose member of type `ty` the record
    /// `tag` declares.
    pub(super) fn member_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        tag: usize,
        ty: TypeId,
    ) -> ReverseStorage {
        if !self.types.tags[tag].reverse_storage.get() {
            return ReverseStorage::None;
        }
        if matches!(self.types.nodes[ty.index], TypeKind::Array(..)) {
            return if self.reverse_array(ty) {
                ReverseStorage::Array
            } else {
                ReverseStorage::None
            };
        }
        self.reverse_scalar(e, ty)
    }

    /// The order of `e`, a subscript of `pointer` that designates an object
    /// of type `element`.
    pub(super) fn subscript_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        pointer: ExpressionInfo<'tu>,
        element: TypeId,
    ) -> ReverseStorage {
        let array = matches!(self.types.nodes[element.index], TypeKind::Array(..));
        match pointer.reverse_storage {
            | ReverseStorage::Array | ReverseStorage::ArrayPointer if array =>
                ReverseStorage::Array,
            | ReverseStorage::Array => self.reverse_scalar(e, element),
            | _ => ReverseStorage::None,
        }
    }

    /// The order of what `*pointer` designates, of type `target`. A reverse
    /// array of scalars has decayed to a pointer to a scalar, which GCC
    /// reads in the target's order, after its warning.
    pub(super) fn indirection_storage_order(
        &self,
        pointer: ExpressionInfo<'tu>,
        target: TypeId,
    ) -> ReverseStorage {
        if self.reverse_array_pointer(pointer)
            && matches!(self.types.nodes[target.index], TypeKind::Array(..))
        {
            ReverseStorage::Array
        } else {
            ReverseStorage::None
        }
    }

    /// Whether the value of `operand`, after array decay, points to a
    /// reverse array.
    pub(in crate::translation_phases::semantic_analysis) fn reverse_array_pointer(
        &self,
        operand: ExpressionInfo<'tu>,
    ) -> bool {
        match operand.reverse_storage {
            | ReverseStorage::ArrayPointer => true,
            | ReverseStorage::Array => matches!(
                self.types.nodes[operand.ty.index],
                TypeKind::Array(element, _)
                    if matches!(self.types.nodes[element.index], TypeKind::Array(..))
            ),
            | _ => false,
        }
    }

    /// The order of a pointer plus or minus an integer: it still points
    /// into a reverse array when `pointer` did.
    pub(super) fn pointer_sum_storage_order(&self, pointer: ExpressionInfo<'tu>) -> ReverseStorage {
        if self.reverse_array_pointer(pointer) {
            ReverseStorage::ArrayPointer
        } else {
            ReverseStorage::None
        }
    }

    /// GCC's check of `&operand`: an error for a reverse scalar, a warning
    /// for a reverse array, whose address still points to one.
    pub(super) fn address_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        operand: ExpressionInfo<'tu>,
    ) -> ReverseStorage {
        let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
        match operand.reverse_storage {
            | ReverseStorage::Scalar => {
                self.error(SemanticErrorKind::ReverseStorageAddress, site, None, None);
                ReverseStorage::None
            },
            | ReverseStorage::Array => {
                self.error(
                    SemanticErrorKind::ReverseStorageArrayAddress,
                    site,
                    None,
                    None,
                );
                ReverseStorage::ArrayPointer
            },
            | _ => ReverseStorage::None,
        }
    }

    /// GCC's warning for the array-to-pointer conversion of a reverse
    /// array: what the pointer reaches is no longer known to be reverse.
    pub(super) fn reverse_array_decay(&mut self, info: ExpressionInfo<'tu>) {
        if info.reverse_storage == ReverseStorage::Array {
            self.error(
                SemanticErrorKind::ReverseStorageArrayAddress,
                info.expression.source_vectors,
                None,
                None,
            );
        }
    }

    /// GCC's `-Wscalar-storage-order` for the conversion of pointer
    /// `source` to pointer type `target` as by assignment, when exactly one
    /// of the pointed-to types is a record or array in reverse order
    /// (`convert_for_assignment` in GCC's `c/c-typeck.cc`). As there, a
    /// null pointer constant converts silently (GCC 14, PR c/104822), and
    /// so do an argument of a built-in function, such as `memcpy`, and the
    /// result of a call, where GCC asks for an allocation function.
    pub(in crate::translation_phases::semantic_analysis) fn storage_order_conversion(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        site: ConversionSite,
        at: SourceVectors,
    ) {
        if !self.gcc_identity() {
            return;
        }
        let Some(to) = self.pointer_target(self.types.non_atomic(target)) else {
            return;
        };
        let (from, _) = self.value_conversion(source);
        let Some(from) = self.pointer_target(from) else {
            return;
        };
        let reverse_from = self.reverse_record(from)
            || (matches!(self.types.nodes[from.index], TypeKind::Array(..))
                && self.reverse_array_pointer(source));
        if reverse_from == self.reverse_record(to) || self.null_pointer_constant(source) {
            return;
        }
        let mut value = source.expression;
        while let ExpressionType::Parenthesized { expression } = value.kind {
            value = expression;
        }
        let exempt = match site {
            | ConversionSite::Argument {
                callee: Some(name), ..
            } => {
                let name = self.context.string_cache.at(name);
                crate::builtins::ordinary(name.strip_prefix("__builtin_").unwrap_or(name)).is_some()
            },
            | ConversionSite::Assignment | ConversionSite::Initialization =>
                matches!(value.kind, ExpressionType::Call { .. }),
            | _ => false,
        };
        if !exempt {
            self.error(SemanticErrorKind::StorageOrderConversion, at, None, None);
        }
    }

    /// Refuses `__typeof__` and `__auto_type` of an expression whose GCC
    /// type carries the reverse order, which a bcc type cannot.
    pub(in crate::translation_phases::semantic_analysis) fn inferred_storage_order(
        &mut self,
        operand: ExpressionInfo<'tu>,
        source: SourceVectors,
    ) {
        if matches!(
            operand.reverse_storage,
            ReverseStorage::Array | ReverseStorage::ArrayPointer
        ) {
            self.error(SemanticErrorKind::ReverseStorageType, source, None, None);
        }
    }

    /// Whether `ty` is a structure or union type in reverse order.
    pub(in crate::translation_phases::semantic_analysis) fn reverse_record(
        &self,
        ty: TypeId,
    ) -> bool {
        matches!(
            self.types.nodes[ty.index],
            TypeKind::Tag(id)
                if self.types.tags[id].kind != TagKind::Enum
                    && self.types.tags[id].reverse_storage.get()
        )
    }

    /// Whether a member of array type `ty` of a reverse record is a reverse
    /// array: GCC marks one whose innermost element is neither a record nor
    /// one byte wide (`finish_struct` in GCC's `c/c-decl.cc`).
    pub(in crate::translation_phases::semantic_analysis) fn reverse_array(
        &self,
        mut ty: TypeId,
    ) -> bool {
        while let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
            ty = element;
        }
        let record = matches!(
            self.types.nodes[self.types.non_atomic(ty).index],
            TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum
        );
        !record
            && !self.types.unanalyzed(ty)
            && self.types.layout(ty).is_none_or(|layout| layout.size != 1)
    }

    /// Whether a scalar of type `ty` in a reverse record or array is stored
    /// with its bytes reversed: an integer, enumeration, floating or complex
    /// type. GCC leaves pointers and vectors in the target's order
    /// (`reverse_storage_order_for_component_p` in GCC's `tree.h`).
    pub(in crate::translation_phases::semantic_analysis) fn reverses_scalar(
        &self,
        ty: TypeId,
    ) -> bool {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(scalar) => scalar != Scalar::Void,
            | TypeKind::BitInt { .. } => true,
            | TypeKind::Tag(id) => self.types.tags[id].kind == TagKind::Enum,
            | _ => false,
        }
    }

    /// The order of lvalue `e` for a scalar of type `ty` in reverse storage,
    /// with GCC's refusal of an atomic scalar (its access takes the
    /// scalar's address) and of the x87 extended format ("reverse storage
    /// order for `XFmode`" is unimplemented in GCC).
    fn reverse_scalar(&mut self, e: &'tu Expression<'tu>, ty: TypeId) -> ReverseStorage {
        if !self.reverses_scalar(ty) {
            return ReverseStorage::None;
        }
        if matches!(self.types.nodes[ty.index], TypeKind::Atomic(_)) {
            self.error(
                SemanticErrorKind::ReverseStorageAtomic,
                e.source_vectors,
                None,
                None,
            );
        } else if self.x87_extended(ty) {
            self.error(
                SemanticErrorKind::ReverseStorageExtended,
                e.source_vectors,
                None,
                None,
            );
        }
        ReverseStorage::Scalar
    }

    /// Whether `ty` is `long double` or its complex type in the x87
    /// extended format.
    fn x87_extended(&self, ty: TypeId) -> bool {
        let target = self.types.target;
        matches!(
            self.types.nodes[ty.index],
            TypeKind::Scalar(scalar)
                if matches!(
                    scalar.representation(),
                    Scalar::LongDouble | Scalar::ComplexLongDouble
                )
        ) && !target.long_double_is_double()
            && !target.long_double_is_binary128()
    }
}
