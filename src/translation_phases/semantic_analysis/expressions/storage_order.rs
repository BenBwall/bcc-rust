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
//! array designates its element, and a pointer to a reverse array (the
//! address of one, or the decay of an array of them) still points to one,
//! as its GCC type says. Parentheses, `__extension__` and selections keep
//! the fact.
//!
//! A pointer to a reverse array's scalar element has no order in its GCC
//! type: GCC reads through it in reverse order only where it folds the
//! indirection back to the element, when the pointer is the array's address
//! plus an integer constant ([`Fold`]). bcc follows that through `+`, `-`,
//! `*` and `[]`, and refuses an access through such a pointer that a cast,
//! a conditional, a comma or statement expression, or an offset that is no
//! integer constant has passed through, where GCC's folding decides the
//! order. A declared pointer holds no order, as in GCC; where GCC's type
//! would still carry the order into a declaration (`__typeof__`,
//! `__auto_type`) bcc refuses the expression.
//!
//! Lowering reverses the bytes of every access to a [`ReverseFact::Scalar`]
//! place. As GCC does, the address of such a scalar is an error where a
//! member access or an array subscript names it (`&*p` gives back `p`, and
//! GCC takes the address of a part of a complex scalar), the address of a
//! reverse array is a warning (`-Wscalar-storage-order`), and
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
            BinaryOperator,
            Expression,
            ExpressionType,
            UnaryOperator,
        },
    },
};

/// The byte order of the storage an expression designates or points to: a
/// [`ReverseFact`] packed in one byte, as [`ExpressionInfo`] is a pinned
/// record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ReverseStorage(u8);

/// What [`ReverseStorage`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReverseFact {
    /// The target's own order, or no storage at all.
    None,
    /// An lvalue for a scalar stored with its bytes reversed. `addressable`
    /// when GCC lets `&` take its address: `*p` and `p[i]`, whose `&` gives
    /// back the pointer, and a part of a complex scalar.
    Scalar { addressable: bool },
    /// An array: `reverse` when GCC's type of it is an array in reverse
    /// order, whose subscripts designate reverse storage; `fold` what an
    /// element read through the pointer it decays to reaches; `indirect`
    /// when `*` or the subscript of a pointer designates it, whose decay
    /// and `&` GCC does not warn of (`array_to_pointer_conversion` in GCC's
    /// `c-typeck.cc` takes back the pointer, and `&*p` is `p`).
    Array {
        reverse:  bool,
        fold:     Fold,
        indirect: bool,
    },
    /// A pointer: `to_reverse_array` when it points to an array whose GCC
    /// type is in reverse order; `fold` what a scalar read through it, or
    /// through the pointers its arrays decay to, reaches.
    Pointer {
        to_reverse_array: bool,
        fold:             Fold,
    },
}

/// What an indirection to a scalar through a pointer into a reverse array
/// reads. GCC's type of such a pointer has no order: GCC finds the array
/// again only by folding the indirection (`fold_indirect_ref_1` in GCC's
/// `fold-const.cc`), when the pointer folds to the address of an array of
/// the scalar's very type plus a constant (`*(s.a + 1)` is `s.a[1]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    /// No reverse array of scalars: the target's order.
    Native,
    /// The decay of a reverse array of scalars, moved by integer constants:
    /// the reverse order.
    Reverse,
    /// Moved by a value that is not an integer constant, or passed through
    /// a cast, conditional, comma or statement expression, which GCC folds
    /// or not by forms bcc does not model (`*(s.a + i - i)` and `*(0,
    /// s.a)` are reverse, `*(s.a + i)` and `*(i, s.a)` are not, and a cast
    /// folds only to a pointer to the element's very type, typedef name
    /// included): bcc refuses the read.
    Unknown,
}

impl Fold {
    /// The fold after an operation GCC may not fold.
    const fn weakened(self) -> Self {
        match self {
            | Self::Native => Self::Native,
            | Self::Reverse | Self::Unknown => Self::Unknown,
        }
    }

    const fn bits(self) -> u8 {
        match self {
            | Self::Native => 0,
            | Self::Reverse => 1,
            | Self::Unknown => 2,
        }
    }

    const fn from_bits(bits: u8) -> Self {
        match bits & 3 {
            | 0 => Self::Native,
            | 1 => Self::Reverse,
            | _ => Self::Unknown,
        }
    }
}

impl ReverseStorage {
    /// The target's own order.
    pub(crate) const NONE: Self = Self(0);

    /// Packs `designation`: the kind in bits 0-1, the flag of the kind in
    /// bit 2, the fold in bits 3-4 and `indirect` in bit 5.
    const fn new(designation: ReverseFact) -> Self {
        Self(match designation {
            | ReverseFact::None => 0,
            | ReverseFact::Scalar { addressable } => 1 | flag(addressable, 2),
            | ReverseFact::Array {
                reverse,
                fold,
                indirect,
            } => 2 | flag(reverse, 2) | fold.bits() << 3 | flag(indirect, 5),
            | ReverseFact::Pointer {
                to_reverse_array,
                fold,
            } => 3 | flag(to_reverse_array, 2) | fold.bits() << 3,
        })
    }

    /// What the byte says.
    pub(crate) const fn get(self) -> ReverseFact {
        let flag = self.0 & 4 != 0;
        let fold = Fold::from_bits(self.0 >> 3);
        match self.0 & 3 {
            | 0 => ReverseFact::None,
            | 1 => ReverseFact::Scalar { addressable: flag },
            | 2 => ReverseFact::Array {
                reverse: flag,
                fold,
                indirect: self.0 & 32 != 0,
            },
            | _ => ReverseFact::Pointer {
                to_reverse_array: flag,
                fold,
            },
        }
    }

    /// Whether the expression designates a scalar in reverse order.
    pub(crate) const fn reverse_scalar(self) -> bool {
        matches!(self.get(), ReverseFact::Scalar { .. })
    }

    /// A reverse scalar.
    pub(crate) const fn scalar(addressable: bool) -> Self {
        Self::new(ReverseFact::Scalar { addressable })
    }

    /// An array fact, none when nothing is reverse.
    const fn array(reverse: bool, fold: Fold, indirect: bool) -> Self {
        if !reverse && matches!(fold, Fold::Native) {
            Self::NONE
        } else {
            Self::new(ReverseFact::Array {
                reverse,
                fold,
                indirect,
            })
        }
    }

    /// A pointer fact, none when nothing is reverse.
    const fn pointer(to_reverse_array: bool, fold: Fold) -> Self {
        if !to_reverse_array && matches!(fold, Fold::Native) {
            Self::NONE
        } else {
            Self::new(ReverseFact::Pointer {
                to_reverse_array,
                fold,
            })
        }
    }

    /// Whether the expression designates an array GCC warns of when its
    /// address is taken, by `&` or by decay.
    const fn warned_array(self) -> bool {
        matches!(
            self.get(),
            ReverseFact::Array {
                reverse: true,
                indirect: false,
                ..
            }
        )
    }
}

/// Bit `shift` when `set`.
const fn flag(set: bool, shift: u32) -> u8 {
    if set { 1 << shift } else { 0 }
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
            return ReverseStorage::NONE;
        }
        if matches!(self.types.nodes[ty.index], TypeKind::Array(..)) {
            return if self.reverse_array(ty) {
                self.reverse_array_designation(ty)
            } else {
                ReverseStorage::NONE
            };
        }
        self.reverse_scalar(e, ty, false)
    }

    /// An array of type `ty` in reverse order that a member access or a
    /// subscript designates in place: the pointer it decays to folds back
    /// to it when its elements are scalars.
    fn reverse_array_designation(&self, ty: TypeId) -> ReverseStorage {
        let fold = match self.types.nodes[ty.index] {
            | TypeKind::Array(element, _)
                if matches!(self.types.nodes[element.index], TypeKind::Array(..)) =>
                Fold::Native,
            | _ => Fold::Reverse,
        };
        ReverseStorage::array(true, fold, false)
    }

    /// The order of `e`, the subscript `pointer[index]` or `index[pointer]`
    /// that designates an object of type `element`. Subscripting an array
    /// designates its element in place (GCC's `ARRAY_REF`); subscripting a
    /// pointer is `*(pointer + index)`.
    pub(super) fn subscript_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        pointer: ExpressionInfo<'tu>,
        index: ExpressionInfo<'tu>,
        element: TypeId,
    ) -> ReverseStorage {
        if !matches!(self.types.nodes[pointer.ty.index], TypeKind::Array(..)) {
            if Self::zero_offset(index)
                && let Some(array) = self.address_of_array(pointer.expression)
            {
                return array;
            }
            let moved = Self::offset_storage_order(self.value_storage_order(pointer), index);
            return self.indirection(e, moved, element);
        }
        if !matches!(
            pointer.reverse_storage.get(),
            ReverseFact::Array { reverse: true, .. }
        ) {
            return ReverseStorage::NONE;
        }
        if matches!(self.types.nodes[element.index], TypeKind::Array(..)) {
            self.reverse_array_designation(element)
        } else {
            self.reverse_scalar(e, element, false)
        }
    }

    /// The order of `e`, the indirection `*pointer` that designates an
    /// object of type `target`.
    pub(super) fn indirection_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        pointer: ExpressionInfo<'tu>,
        target: TypeId,
    ) -> ReverseStorage {
        if let Some(array) = self.address_of_array(pointer.expression) {
            return array;
        }
        self.indirection(e, self.value_storage_order(pointer), target)
    }

    /// The array `x` whose address `pointer` is, `&x` or `&x + 0` inside
    /// parentheses: GCC's front end folds `*` of it back to `x`
    /// (`build_indirect_ref` and `pointer_int_sum` in GCC's `c-typeck.cc`
    /// and `c-common.cc`).
    fn address_of_array(&self, mut pointer: &'tu Expression<'tu>) -> Option<ReverseStorage> {
        loop {
            pointer = match pointer.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::Binary {
                    operator: BinaryOperator::Addition | BinaryOperator::Subtraction,
                    left_expression,
                    right_expression,
                } => {
                    let index = self.expression_info(right_expression);
                    if !Self::zero_offset(index) {
                        return None;
                    }
                    left_expression
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } => {
                    let array = self.expression_info(operand_expression).reverse_storage;
                    return matches!(array.get(), ReverseFact::Array { .. }).then_some(array);
                },
                | _ => return None,
            };
        }
    }

    /// Whether `index` is an integer constant zero, which moves no pointer.
    fn zero_offset(index: ExpressionInfo<'tu>) -> bool {
        Self::folded_offset(index) && matches!(index.integer, Some(value) if value.is_zero())
    }

    /// What an indirection through a pointer with fact `pointer` designates,
    /// an object of type `target`.
    fn indirection(
        &mut self,
        e: &'tu Expression<'tu>,
        pointer: ReverseStorage,
        target: TypeId,
    ) -> ReverseStorage {
        let ReverseFact::Pointer {
            to_reverse_array,
            fold,
        } = pointer.get()
        else {
            return ReverseStorage::NONE;
        };
        if matches!(self.types.nodes[target.index], TypeKind::Array(..)) {
            return ReverseStorage::array(to_reverse_array, fold, true);
        }
        if !self.reverses_scalar(target)
            || self.types.unanalyzed(target)
            || self
                .types
                .layout(target)
                .is_some_and(|layout| layout.size == 1)
        {
            return ReverseStorage::NONE;
        }
        match fold {
            | Fold::Native => ReverseStorage::NONE,
            | Fold::Reverse => self.reverse_scalar(e, target, true),
            | Fold::Unknown => {
                self.error(
                    SemanticErrorKind::ReverseStorageFold,
                    e.source_vectors,
                    None,
                    None,
                );
                ReverseStorage::NONE
            },
        }
    }

    /// The fact of the value of `operand`, after array decay: a pointer
    /// fact or none.
    pub(in crate::translation_phases::semantic_analysis) fn value_storage_order(
        &self,
        operand: ExpressionInfo<'tu>,
    ) -> ReverseStorage {
        match operand.reverse_storage.get() {
            | ReverseFact::Pointer { .. } => operand.reverse_storage,
            | ReverseFact::Array { reverse, fold, .. } =>
                match self.types.nodes[operand.ty.index] {
                    | TypeKind::Array(element, _) => ReverseStorage::pointer(
                        reverse && matches!(self.types.nodes[element.index], TypeKind::Array(..)),
                        fold,
                    ),
                    | _ => ReverseStorage::NONE,
                },
            | _ => ReverseStorage::NONE,
        }
    }

    /// Whether the value of `operand`, after array decay, points to an
    /// array whose GCC type is in reverse order.
    pub(in crate::translation_phases::semantic_analysis) fn reverse_array_pointer(
        &self,
        operand: ExpressionInfo<'tu>,
    ) -> bool {
        matches!(
            self.value_storage_order(operand).get(),
            ReverseFact::Pointer {
                to_reverse_array: true,
                ..
            }
        )
    }

    /// The fact of a pointer with fact `pointer` moved by the integer
    /// `index`: GCC folds the indirection only for an integer constant.
    fn offset_storage_order(pointer: ReverseStorage, index: ExpressionInfo<'tu>) -> ReverseStorage {
        match pointer.get() {
            | ReverseFact::Pointer {
                to_reverse_array,
                fold,
            } if !Self::folded_offset(index) =>
                ReverseStorage::pointer(to_reverse_array, fold.weakened()),
            | _ => pointer,
        }
    }

    /// The order of a pointer plus or minus the integer `index`.
    pub(super) fn pointer_sum_storage_order(
        &self,
        pointer: ExpressionInfo<'tu>,
        index: ExpressionInfo<'tu>,
    ) -> ReverseStorage {
        Self::offset_storage_order(self.value_storage_order(pointer), index)
    }

    /// The cast `e` of `operand` to type `target`, with its order: GCC's
    /// pointer has no order of its own and folds back to the array only by
    /// forms bcc does not model (a conversion to an integer as wide as the
    /// pointer and back is none to GCC).
    pub(super) fn cast_with_order(
        &mut self,
        e: &'tu Expression<'tu>,
        target: TypeId,
        operand: ExpressionInfo<'tu>,
    ) -> ExpressionInfo<'tu> {
        let mut info = self.type_cast(e, target, operand);
        if let ReverseFact::Pointer { fold, .. } = self.value_storage_order(operand).get()
            && (self.pointer_target(info.ty).is_some() || self.integer_type(info.ty).is_some())
        {
            info.reverse_storage = ReverseStorage::pointer(false, fold.weakened());
        }
        info
    }

    /// The order of a comma or statement expression whose value is that of
    /// `value`: its type keeps a pointer to a reverse array, and GCC folds
    /// the expression away or not by forms bcc does not model.
    pub(super) fn sequence_storage_order(&self, value: ExpressionInfo<'tu>) -> ReverseStorage {
        match self.value_storage_order(value).get() {
            | ReverseFact::Pointer {
                to_reverse_array,
                fold,
            } => ReverseStorage::pointer(to_reverse_array, fold.weakened()),
            | _ => ReverseStorage::NONE,
        }
    }

    /// The order of conditional `e` of type `ty` with arms `arms`. GCC's
    /// composite type of a pointer to a reverse array and a pointer to
    /// another array follows the arms' order, which bcc refuses; a null
    /// pointer constant arm takes the other arm's type.
    pub(super) fn conditional_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        arms: [ExpressionInfo<'tu>; 2],
    ) -> ReverseStorage {
        if self.pointer_target(ty).is_none() {
            return ReverseStorage::NONE;
        }
        let mut fold = Fold::Native;
        let mut typed = [None; 2];
        for (slot, arm) in typed.iter_mut().zip(arms) {
            if self.null_pointer_constant(arm) {
                continue;
            }
            let (arm_ty, _) = self.value_conversion(arm);
            let to_array = self.pointer_target(arm_ty).is_some_and(|target| {
                matches!(self.types.nodes[target.index], TypeKind::Array(..))
            });
            let mut reverse = false;
            if let ReverseFact::Pointer {
                to_reverse_array,
                fold: arm_fold,
            } = self.value_storage_order(arm).get()
            {
                if arm_fold != Fold::Native {
                    fold = Fold::Unknown;
                }
                reverse = to_reverse_array;
            }
            *slot = to_array.then_some(reverse);
        }
        let to_reverse_array = match typed {
            | [Some(left), Some(right)] if left != right => {
                self.error(
                    SemanticErrorKind::ReverseStorageType,
                    e.source_vectors,
                    None,
                    None,
                );
                return ReverseStorage::NONE;
            },
            | [left, right] => left.or(right).unwrap_or(false),
        };
        ReverseStorage::pointer(to_reverse_array, fold)
    }

    /// GCC's check of `&operand`: an error for a reverse scalar, a warning
    /// for a reverse array, whose address still points to one. `&*p` and
    /// `&p[i]` give back a pointer GCC does not fold, as does the address
    /// of a part of a reverse complex scalar, which GCC takes.
    pub(super) fn address_storage_order(
        &mut self,
        e: &'tu Expression<'tu>,
        operand: ExpressionInfo<'tu>,
    ) -> ReverseStorage {
        let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
        match operand.reverse_storage.get() {
            | ReverseFact::Scalar { addressable: false } => {
                self.error(SemanticErrorKind::ReverseStorageAddress, site, None, None);
                ReverseStorage::NONE
            },
            | ReverseFact::Scalar { addressable: true } =>
                ReverseStorage::pointer(false, Fold::Unknown),
            | ReverseFact::Array { reverse, fold, .. } => {
                if operand.reverse_storage.warned_array() {
                    self.error(
                        SemanticErrorKind::ReverseStorageArrayAddress,
                        site,
                        None,
                        None,
                    );
                }
                ReverseStorage::pointer(reverse, fold)
            },
            | _ => ReverseStorage::NONE,
        }
    }

    /// GCC's warning for the array-to-pointer conversion of a reverse
    /// array.
    pub(super) fn reverse_array_decay(&mut self, info: ExpressionInfo<'tu>) {
        if info.reverse_storage.warned_array() {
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
            operand.reverse_storage.get(),
            ReverseFact::Array { reverse: true, .. }
        ) || self.reverse_array_pointer(operand)
        {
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
    fn reverse_scalar(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        addressable: bool,
    ) -> ReverseStorage {
        if !self.reverses_scalar(ty) {
            return ReverseStorage::NONE;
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
        ReverseStorage::scalar(addressable)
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
