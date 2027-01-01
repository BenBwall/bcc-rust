//! Object-size queries retain the designated object and its remaining extent.
//! The explicit walk distinguishes a complete object from the nearest member
//! subobject, and saved VLA extents from unknown pointers. Nothing executes an
//! operand just to obtain a static size.
//! C99: §6.5.6p8, p. 83; PDF p. 95 (pointer positions in an array);
//! §6.5.3.4p2, p. 80; PDF p. 92 (runtime array extents).
//! GNU extension: <https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html>.

use super::{
    Analyzer,
    BinaryOperator,
    Expression,
    ExpressionType,
    Integer,
    ObjectSize,
    TypeKind,
    TypeQualifiers,
    UnaryOperator,
};
use crate::util::bump::ArenaVec;

mod subobjects;

pub(in crate::translation_phases::semantic_analysis) use subobjects::Formation;

impl<'tu> Analyzer<'_, 'tu, '_> {
    pub(super) fn infer_object_size(
        &self,
        expression: &'tu Expression<'tu>,
        mode: u8,
        dynamic: bool,
    ) -> ObjectSize<'tu> {
        self.substituted_object_size(expression, mode, dynamic, &[], &[])
    }

    pub(super) fn substituted_object_size(
        &self,
        expression: &'tu Expression<'tu>,
        mode: u8,
        dynamic: bool,
        parameters: &[Option<usize>],
        arguments: &[&'tu Expression<'tu>],
    ) -> ObjectSize<'tu> {
        self.object_size_substitution(expression, mode, dynamic, parameters, arguments, None)
    }

    pub(super) fn cleanup_object_size(
        &self,
        expression: &'tu Expression<'tu>,
        mode: u8,
        dynamic: bool,
        parameters: &[Option<usize>],
        variable: usize,
    ) -> ObjectSize<'tu> {
        self.object_size_substitution(expression, mode, dynamic, parameters, &[], Some(variable))
    }

    fn object_size_substitution(
        &self,
        expression: &'tu Expression<'tu>,
        mode: u8,
        dynamic: bool,
        parameters: &[Option<usize>],
        arguments: &[&'tu Expression<'tu>],
        cleanup: Option<usize>,
    ) -> ObjectSize<'tu> {
        let mode = self.effective_object_size_mode(expression, mode);
        let mut node = expression;
        let mut lvalue = false;
        // Whether the current array lvalue was reached by decay, so that its
        // elements, not the array as an element of an enclosing one, are
        // what the pointer designates.
        let mut decayed = false;
        // Steps are met outermost first, so a later (inner) step may raise
        // a running offset that an earlier one lowered (`buf + 4 - 2`).
        // C99 §6.5.6p8: only the final position must lie within the object.
        let mut offset = 0_i128;
        let mut runtime_offset = false;
        // Whether the pointer is into a flexible array member that extends
        // to the end of the complete object, which then bounds it in the
        // subobject modes too ([`Self::flexible_member_spans_object`]).
        let mut spans_object = false;
        // Whether the current array was reached as a subscript's operand,
        // whose element the pointer designates, not by the pointer's own
        // decay.
        let mut subscripted = false;
        loop {
            node = self.selected_designator(node);
            let info = self.expression_info(node);
            if !lvalue {
                if matches!(self.types.nodes[info.ty.index], TypeKind::Array(..)) {
                    lvalue = true;
                    decayed = true;
                    continue;
                }
                match node.kind {
                    | ExpressionType::Identifier(_) => {
                        if let Some(index) = parameters
                            .iter()
                            .position(|&p| p.is_some() && p == info.binding)
                        {
                            if let Some(&actual) = arguments.get(index) {
                                node = actual;
                                continue;
                            }
                            if index == 0
                                && let Some(variable) = cleanup
                            {
                                let ty = self.bindings[variable].ty;
                                if !runtime_offset {
                                    if let Some(layout) = self.types.layout(ty) {
                                        return ObjectSize::Constant(remaining(
                                            layout.size,
                                            offset,
                                        ));
                                    }
                                    if dynamic && self.variably_modified(ty) {
                                        return dynamic_remainder(ty, offset);
                                    }
                                }
                                return ObjectSize::Unknown;
                            }
                        }
                        if let Some(binding) = info.binding
                            && let Some(size) = self.extension_parameters.get(&binding)
                            && (size.mode == mode
                                || (size.mode, mode) == (0, 1)
                                || (size.mode, mode) == (3, 2))
                            && offset == 0
                            && !runtime_offset
                        {
                            return ObjectSize::Incoming { binding, offset: 0 };
                        }
                        return ObjectSize::Unknown;
                    },
                    | ExpressionType::Cast {
                        operand_expression, ..
                    } => node = operand_expression,
                    | ExpressionType::Unary {
                        operator: UnaryOperator::AddressOf,
                        operand_expression,
                    } => {
                        node = operand_expression;
                        lvalue = true;
                        decayed = false;
                    },
                    | ExpressionType::Binary {
                        operator:
                            operator @ (BinaryOperator::Addition | BinaryOperator::Subtraction),
                        left_expression,
                        right_expression,
                    } => {
                        let left = self.expression_info(left_expression);
                        let right = self.expression_info(right_expression);
                        let (pointer, index) = if matches!(
                            self.types.nodes[left.ty.index],
                            TypeKind::Pointer(_) | TypeKind::Array(..)
                        ) {
                            (left, right)
                        } else {
                            (right, left)
                        };
                        let constant = index
                            .integer
                            .filter(|_| index.ice)
                            .and_then(Integer::to_i128);
                        let Some(index) = constant else {
                            if dynamic {
                                runtime_offset = true;
                                node = pointer.expression;
                                continue;
                            }
                            return ObjectSize::Unknown;
                        };
                        let (TypeKind::Array(target, _) | TypeKind::Pointer(target)) =
                            self.types.nodes[pointer.ty.index]
                        else {
                            return ObjectSize::Unknown;
                        };
                        let Some(step) = self
                            .sized(target)
                            .map(i128::from)
                            .and_then(|size| size.checked_mul(index))
                        else {
                            return ObjectSize::Unknown;
                        };
                        let next = if operator == BinaryOperator::Addition {
                            offset.checked_add(step)
                        } else if std::ptr::eq(pointer.expression, left_expression) {
                            offset.checked_sub(step)
                        } else {
                            None
                        };
                        let Some(next) = next else {
                            return ObjectSize::Unknown;
                        };
                        offset = next;
                        node = pointer.expression;
                    },
                    | _ => return ObjectSize::Unknown,
                }
                continue;
            }
            match node.kind {
                | ExpressionType::Identifier(_) | ExpressionType::StringLiteral(_) => {
                    let size = self.declared_object_size(info.binding, info.ty);
                    if dynamic
                        && runtime_offset
                        && (size.is_some() || self.variably_modified(info.ty))
                    {
                        return ObjectSize::Remainder {
                            base:     node,
                            ty:       info.ty,
                            extended: size.filter(|&size| {
                                self.types.layout(info.ty).is_some_and(|l| l.size != size)
                            }),
                            cap:      None,
                        };
                    }
                    if let Some(size) = size {
                        return ObjectSize::Constant(remaining(size, offset));
                    }
                    if dynamic && self.variably_modified(info.ty) {
                        return dynamic_remainder(info.ty, offset);
                    }
                    return ObjectSize::Unknown;
                },
                | ExpressionType::DirectMember {
                    base_expression,
                    member,
                }
                | ExpressionType::IndirectMember {
                    base_expression,
                    member,
                } => {
                    spans_object |=
                        mode & 1 != 0 && self.flexible_member_spans_object(info.ty, mode);
                    if mode & 1 != 0 && !spans_object {
                        if runtime_offset {
                            // A root-object remainder could cross this member's
                            // boundary; no separate subobject address is saved.
                            return ObjectSize::Unknown;
                        }
                        if let Some(size) = outside_subobject(mode, offset) {
                            return size;
                        }
                        if offset >= 0 && !self.code_subobject(info.ty) {
                            return self.sized(info.ty).map_or(ObjectSize::Unknown, |size| {
                                ObjectSize::Constant(remaining(size, offset))
                            });
                        }
                    }
                    let base = self.expression_info(base_expression);
                    let indirect = matches!(node.kind, ExpressionType::IndirectMember { .. });
                    let record = if indirect {
                        self.pointer_target(base.ty)
                    } else {
                        Some(base.ty)
                    };
                    let Some(record) = record else {
                        return ObjectSize::Unknown;
                    };
                    let TypeKind::Tag(id) = self.types.nodes[record.index] else {
                        return ObjectSize::Unknown;
                    };
                    let Some(&index) = self.member_indices.get(&(id, member.name)) else {
                        return ObjectSize::Unknown;
                    };
                    let Some(field) = self.types.tags[id].fields.get().get(index) else {
                        return ObjectSize::Unknown;
                    };
                    // GNU: a member of a structure with a member of variable
                    // size lies at an offset known at run time, which a
                    // dynamic query takes from the member's address.
                    if self.types.tags[id].variable.get().is_some() {
                        if !dynamic {
                            return ObjectSize::Unknown;
                        }
                        runtime_offset = true;
                    } else {
                        let Some(next) = offset.checked_add(i128::from(field.offset)) else {
                            return ObjectSize::Unknown;
                        };
                        offset = next;
                    }
                    node = base_expression;
                    lvalue = !indirect;
                },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    // `&a[i]` of `char a[2][10]` designates an element of `a`,
                    // whose closest subobject is `a` itself; the decayed
                    // `a[i]` designates the inner array's first element.
                    // A row of a flexible array member that spans the object,
                    // decayed itself, is no subobject of its own: GCC answers
                    // `z.s[1]` of `struct { int n; char s[][4]; } z` from `z`,
                    // as for `z.s`, and `&z.s[1][1]` from the row.
                    if mode & 1 != 0
                        && !spans_object
                        && decayed
                        && matches!(self.types.nodes[info.ty.index], TypeKind::Array(..))
                        && (subscripted
                            || !self.row_of_spanning_member(
                                left_expression,
                                right_expression,
                                mode,
                            ))
                    {
                        if runtime_offset {
                            return ObjectSize::Unknown;
                        }
                        if let Some(size) = outside_subobject(mode, offset) {
                            return size;
                        }
                        if offset >= 0 && !self.code_subobject(info.ty) {
                            return self.sized(info.ty).map_or(ObjectSize::Unknown, |size| {
                                ObjectSize::Constant(remaining(size, offset))
                            });
                        }
                    }
                    let left = self.expression_info(left_expression);
                    let right = self.expression_info(right_expression);
                    let (pointer, index) = if matches!(
                        self.types.nodes[left.ty.index],
                        TypeKind::Pointer(_) | TypeKind::Array(..)
                    ) {
                        (left, right)
                    } else {
                        (right, left)
                    };
                    let Some(index) = index
                        .integer
                        .filter(|_| index.ice)
                        .and_then(Integer::to_i128)
                    else {
                        if dynamic {
                            runtime_offset = true;
                            node = pointer.expression;
                            lvalue = false;
                            subscripted = true;
                            continue;
                        }
                        return ObjectSize::Unknown;
                    };
                    let Some(next) = self
                        .sized(info.ty)
                        .map(i128::from)
                        .and_then(|size| size.checked_mul(index))
                        .and_then(|step| offset.checked_add(step))
                    else {
                        return ObjectSize::Unknown;
                    };
                    offset = next;
                    node = pointer.expression;
                    lvalue = false;
                    subscripted = true;
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    operand_expression,
                } => {
                    node = operand_expression;
                    lvalue = false;
                },
                | _ => return ObjectSize::Unknown,
            }
        }
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// The object size function code finds for `expression` in `mode`
    /// where its object is a variable length array whose bounds Clang's
    /// code has as constants ([`Self::code_type_size`]): the array sized
    /// as a constant one, but in mode 3, whose minimum Clang's code does
    /// not find for such an array, 0, as measured on Clang 23.
    /// GNU extension: GCC manual, "Object Size Checking".
    pub(super) fn code_object_size(
        &self,
        expression: &'tu Expression<'tu>,
        mode: u8,
    ) -> Option<u64> {
        if self.code_bounds.is_empty() || !self.clang_declarator_rules() || self.main_declarator {
            return None;
        }
        let enclosing = (
            self.code_sizes.replace(true),
            self.code_sized.replace(false),
        );
        let size = self.infer_object_size(expression, mode, false);
        let used = self.code_sized.replace(enclosing.1);
        self.code_sizes.set(enclosing.0);
        match size {
            | ObjectSize::Constant(_) if mode == 3 && used => Some(0),
            | ObjectSize::Constant(size) if used => Some(size),
            | _ => None,
        }
    }

    /// Whether [`Self::code_object_size`] passes over the subobject of type
    /// `ty`, a variable length array, to the object holding it, as Clang's
    /// code does, which finds no closest subobject of variable size.
    fn code_subobject(&self, ty: super::TypeId) -> bool {
        self.code_sizes.get() && self.types.layout(ty).is_none()
    }

    /// The size of `ty`: its layout's, or, for
    /// [`Self::code_object_size`], its size in Clang's code.
    fn sized(&self, ty: super::TypeId) -> Option<u64> {
        if let Some(layout) = self.types.layout(ty) {
            return Some(layout.size);
        }
        if !self.code_sizes.get() {
            return None;
        }
        let size = self.code_type_size(ty)?;
        self.code_sized.set(true);
        Some(size)
    }

    /// Whether a query in subobject `mode` (1 or 3) of a member of type
    /// `ty` answers from the complete object instead, as the whole-object
    /// modes do: `ty` is a flexible array member's incomplete array type,
    /// whose storage is what remains of the object after it. GCC does so in
    /// both modes; Clang in mode 1, answering mode 3 with its declared size,
    /// none. For a member nested below the object's own structure (GCC's
    /// rules) the object is its declared type, the enclosing union of
    /// `union { struct { int n; char s[]; } a; char r[16]; } u` for `u.a.s`.
    /// GNU extension: GCC manual, "Object Size Checking"; C99: §6.7.2.1
    /// paragraph 16, p. 103; PDF p. 115.
    fn flexible_member_spans_object(&self, ty: super::TypeId, mode: u8) -> bool {
        matches!(
            self.types.nodes[ty.index],
            TypeKind::Array(_, super::types::ArrayBound::Incomplete)
        ) && (mode == 1
            || self.context.configuration.flexible_array_rules()
                == crate::configuration::RuleSet::Gcc)
    }

    /// Whether the subscript `left[right]` (either operand the array)
    /// selects a row of a flexible array member that answers a query in
    /// subobject `mode` from the complete object
    /// ([`Self::flexible_member_spans_object`]).
    /// GNU extension: GCC manual, "Object Size Checking".
    fn row_of_spanning_member(
        &self,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        mode: u8,
    ) -> bool {
        [left, right].into_iter().any(|mut array| {
            while let ExpressionType::Parenthesized { expression } = array.kind {
                array = expression;
            }
            matches!(
                array.kind,
                ExpressionType::DirectMember { .. } | ExpressionType::IndirectMember { .. }
            ) && self.flexible_member_spans_object(self.expression_info(array).ty, mode)
        })
    }

    /// The bytes of the declared object `binding` of type `ty`, or of a
    /// string literal (`None`), that a pointer into it is bounded by: its
    /// type's size or, when a static object's initializer gives the
    /// flexible array member of its own structure elements, its storage
    /// through them, which GCC and Clang both count. GCC counts no bytes
    /// past the type for a member nested deeper, whose string it emits past
    /// the object's symbol.
    /// GNU extension: GCC manual, "Arrays of Length Zero".
    fn declared_object_size(&self, binding: Option<usize>, ty: super::TypeId) -> Option<u64> {
        let size = self.sized(ty)?;
        let Some(flexible) = binding.and_then(|binding| self.flexible_arrays.get(&binding)) else {
            return Some(size);
        };
        let TypeKind::Tag(id) = self.types.nodes[ty.index] else {
            return Some(size);
        };
        // The structure's own member is its last, of incomplete array type.
        // A nested member that ends the object lies inside the last member,
        // so where the last member is the structure's own flexible array
        // member no nested one is filled, and the filled member is the own
        // one. An offset alone does not tell them apart: in
        // `struct O { char h; struct S { char z[0]; char a[]; } s; }` the
        // nested `s.a` begins where `s` does.
        let tag = &self.types.tags[id];
        let own = tag.kind == super::TagKind::Struct
            && tag.members.get().last().is_some_and(|member| {
                member.offset == flexible.offset
                    && matches!(
                        self.types.nodes[member.ty.index],
                        TypeKind::Array(_, super::types::ArrayBound::Incomplete)
                    )
            });
        if !own {
            return Some(size);
        }
        let array = self.types.layout(flexible.completed)?.size;
        Some(size.max(flexible.offset.checked_add(array)?))
    }

    /// The mode a `__builtin_object_size` query of `pointer` in `mode`
    /// answers in: mode 0 for mode 1 of a pointer into a trailing array
    /// reached through a pointer, which may run past its declared bound as
    /// a flexible array member does. GCC and Clang
    /// (`-fstrict-flex-arrays=0`, their default) bound such an array from
    /// above by the complete object only, which is unknown or known later,
    /// once the pointer's object is (a local, an allocation), so that mode
    /// 1 never exceeds mode 0. Mode 3 keeps the declared size, as in Clang;
    /// GCC 13 answers it 0. GNU extension: GCC manual, "Object Size
    /// Checking", `-fstrict-flex-arrays`.
    pub(super) fn effective_object_size_mode(&self, pointer: &'tu Expression<'tu>, mode: u8) -> u8 {
        if mode != 1 {
            return mode;
        }
        // The innermost subobject the pointer designates, as the walk of
        // `object_size_substitution` meets it.
        let mut node = pointer;
        loop {
            node = self.selected_designator(node);
            match node.kind {
                | ExpressionType::Cast {
                    operand_expression, ..
                }
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } => node = operand_expression,
                | ExpressionType::Binary {
                    operator:
                        BinaryOperator::Addition
                        | BinaryOperator::Subtraction
                        | BinaryOperator::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    let left = self.expression_info(left_expression);
                    node = if matches!(
                        self.types.nodes[left.ty.index],
                        TypeKind::Pointer(_) | TypeKind::Array(..)
                    ) {
                        left_expression
                    } else {
                        right_expression
                    };
                },
                | ExpressionType::DirectMember { .. } | ExpressionType::IndirectMember { .. } =>
                    return if self.trailing_array_through_pointer(node) {
                        0
                    } else {
                        mode
                    },
                | _ => return mode,
            }
        }
    }

    /// Whether the member access `member` designates an array that is the
    /// last member of its structure, or any member of a union, of an object
    /// reached through a pointer, whose extent is therefore unknown. Under
    /// Clang's rules the structure may itself be the last member of an
    /// enclosing one, or the last element of each dimension of a trailing
    /// array of structures; under GCC's only a union's member may enclose
    /// it (`flexible_array_rules`). GNU extension: GCC manual,
    /// `-fstrict-flex-arrays`; C99: §6.7.2.1 paragraph 16, p. 103; PDF
    /// p. 115 (the flexible array member it stands for).
    fn trailing_array_through_pointer(&self, member: &'tu Expression<'tu>) -> bool {
        let TypeKind::Array(_, bound) = self.types.nodes[self.expression_info(member).ty.index]
        else {
            return false;
        };
        // `-fstrict-flex-arrays=N` admits only some bounds, in both
        // compilers.
        if !subobjects::flexible_level_admits(
            self.context.configuration.strict_flex_arrays(),
            bound,
        ) {
            return false;
        }
        let gcc =
            self.context.configuration.flexible_array_rules() == crate::configuration::RuleSet::Gcc;
        let mut node = member;
        loop {
            let (base_expression, name, indirect) = match node.kind {
                | ExpressionType::DirectMember {
                    base_expression,
                    member,
                } => (base_expression, member.name, false),
                | ExpressionType::IndirectMember {
                    base_expression,
                    member,
                } => (base_expression, member.name, true),
                | _ => return false,
            };
            let base = self.expression_info(base_expression);
            let record = if indirect {
                self.pointer_target(base.ty)
            } else {
                Some(base.ty)
            };
            let Some(TypeKind::Tag(id)) = record.map(|record| self.types.nodes[record.index])
            else {
                return false;
            };
            let Some(&index) = self.member_indices.get(&(id, name)) else {
                return false;
            };
            let fields = self.types.tags[id].fields.get();
            // A union's members all end it.
            let union = self.types.tags[id].kind == super::TagKind::Union;
            if !union && index + 1 != fields.len() {
                return false;
            }
            if indirect {
                return true;
            }
            node = self.selected_designator(base_expression);
            // Through the subscripts of an array of structures, the
            // innermost first.
            while let ExpressionType::Binary {
                operator: BinaryOperator::Subscript,
                left_expression,
                right_expression,
            } = node.kind
            {
                let left = self.expression_info(left_expression);
                let (array, index) = if matches!(
                    self.types.nodes[left.ty.index],
                    TypeKind::Pointer(_) | TypeKind::Array(..)
                ) {
                    (left_expression, right_expression)
                } else {
                    (right_expression, left_expression)
                };
                let ty = self.expression_info(array).ty;
                match self.types.nodes[ty.index] {
                    // `p[i].c` is reached through the pointer `p`.
                    | TypeKind::Pointer(_) => return true,
                    // GCC takes no element of an array of structures to
                    // end its object; Clang the last of each dimension of
                    // a trailing one, which an index unknown here may be.
                    | _ if gcc => return false,
                    | TypeKind::Array(_, super::ArrayBound::Constant(length)) => {
                        let index = self.expression_info(index);
                        if let Some(index) = index
                            .integer
                            .filter(|_| index.ice)
                            .and_then(Integer::to_i128)
                            && index + 1 != i128::from(length)
                        {
                            return false;
                        }
                    },
                    | _ => {},
                }
                node = self.selected_designator(array);
            }
            if let ExpressionType::Unary {
                operator: UnaryOperator::Indirection,
                ..
            } = node.kind
            {
                return true;
            }
            // An enclosing member access: GCC goes on only from a union's
            // member, Clang from any trailing one.
            if gcc && !union {
                return false;
            }
        }
    }

    /// The pointer parameter `expression` is computed from by pointer
    /// arithmetic and casts alone, if it is: what the caller passed for it
    /// then still designates the closest surrounding subobject
    /// ([`super::SubobjectArgument::Through`]). A member access, subscript,
    /// dereference or anything else may narrow it.
    /// C99: §6.5.6p8, p. 83; PDF p. 95; §6.3.2.3p7, pp. 47-48; PDF pp. 59-60.
    pub(super) fn pointer_parameter_base(&self, expression: &'tu Expression<'tu>) -> Option<usize> {
        let mut node = expression;
        loop {
            node = self.selected_designator(node);
            let info = self.expression_info(node);
            if !matches!(self.types.nodes[info.ty.index], TypeKind::Pointer(_)) {
                return None;
            }
            node = match node.kind {
                | ExpressionType::Identifier(_) => {
                    let binding = info.binding?;
                    return (self.bindings[binding].kind == super::BindingKind::Parameter)
                        .then_some(binding);
                },
                | ExpressionType::Cast {
                    operand_expression, ..
                } => operand_expression,
                | ExpressionType::Binary {
                    operator: BinaryOperator::Addition,
                    left_expression,
                    right_expression,
                } => {
                    let left = self.expression_info(left_expression);
                    if matches!(self.types.nodes[left.ty.index], TypeKind::Pointer(_)) {
                        left_expression
                    } else {
                        right_expression
                    }
                },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subtraction,
                    left_expression,
                    ..
                } => left_expression,
                | _ => return None,
            };
        }
    }

    /// Whether an object-size query of `operand` may be deferred to the
    /// middle end, which evaluates the operand for the IR's `object_size`:
    /// evaluating it must do nothing GCC's unevaluated operand would not,
    /// and must leave nothing dead code elimination keeps once the query is
    /// answered. It may read named variables and compute addresses, but not
    /// read through a pointer (which may fault), read an atomic or volatile
    /// object, call a function (other than a nested object-size query), or
    /// have a variably modified type anywhere (a cast's, `typeof`'s or
    /// `sizeof`'s), whose bounds it evaluates. An explicit stack walks the
    /// operand, each node in the context it is evaluated in.
    /// C99: §6.5.3.2p4, p. 79; PDF p. 91 (`*` of an invalid pointer is
    /// undefined); §6.3.2.1p2, p. 46; PDF p. 58 (lvalue conversion reads);
    /// §6.7.5.2p5, p. 117; PDF p. 129 (array size expressions are evaluated).
    /// GNU extension: GCC manual, "Object Size Checking" (the operand is not
    /// evaluated).
    pub(super) fn deferrable_operand(&self, operand: &'tu Expression<'tu>) -> bool {
        /// How a node is evaluated: for its value, for its address only, or
        /// as a named object whose value is read.
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Use {
            Value,
            Address,
            Object,
        }
        let mut stack = ArenaVec::new_in(self.scratch);
        stack.push((operand, Use::Value));
        while let Some((node, mut usage)) = stack.pop() {
            let node = self.selected_designator(node);
            let info = self.expression_info(node);
            // A variably modified type evaluates its bounds where it is
            // written: a cast to `char (*)[*n]` reads `*n` (C99 §6.7.5.2p5).
            // A variable length array's name, or its address, writes no
            // type: its size was computed at its declaration.
            // Under Clang's rules a subscript, an indirection or an address
            // of such an array writes no type either: its strides are the
            // ones its declaration computed, which Clang's code reads.
            let reads_declared = self.clang_declarator_rules()
                && matches!(
                    node.kind,
                    ExpressionType::Binary {
                        operator: BinaryOperator::Subscript,
                        ..
                    } | ExpressionType::Unary {
                        operator: UnaryOperator::Indirection | UnaryOperator::AddressOf,
                        ..
                    } | ExpressionType::Parenthesized { .. }
                );
            if self.variably_modified(info.ty) && !names_object(node) && !reads_declared {
                return false;
            }
            if info.ice && usage == Use::Value {
                continue;
            }
            let array = matches!(
                self.types.nodes[info.ty.index],
                TypeKind::Array(..) | TypeKind::Function { .. }
            );
            if array && usage == Use::Value {
                // Decay computes the lvalue's address and reads nothing.
                usage = Use::Address;
            }
            if usage != Use::Address
                && (matches!(self.types.nodes[info.ty.index], TypeKind::Atomic(_))
                    || info
                        .ty
                        .qualifiers
                        .intersects(TypeQualifiers::VOLATILE | TypeQualifiers::ATOMIC))
            {
                return false;
            }
            match (node.kind, usage) {
                | (ExpressionType::Identifier(_), _)
                | (
                    ExpressionType::Constant(_)
                    | ExpressionType::StringLiteral(_)
                    | ExpressionType::Boolean(_)
                    | ExpressionType::Nullptr,
                    Use::Value | Use::Address,
                ) => {},
                | (ExpressionType::Parenthesized { expression }, _) =>
                    stack.push((expression, usage)),
                | (
                    ExpressionType::Unary {
                        operator,
                        operand_expression,
                    },
                    Use::Value,
                ) => match operator {
                    | UnaryOperator::AddressOf => stack.push((operand_expression, Use::Address)),
                    | UnaryOperator::Plus
                    | UnaryOperator::Minus
                    | UnaryOperator::BitwiseNot
                    | UnaryOperator::LogicalNot
                    | UnaryOperator::Extension => stack.push((operand_expression, Use::Value)),
                    | _ => return false,
                },
                // A cast converts its operand's value; `*p` and `p->m` as
                // addresses are the value of `p`.
                | (
                    ExpressionType::Cast {
                        operand_expression, ..
                    },
                    Use::Value,
                )
                | (
                    ExpressionType::Unary {
                        operator: UnaryOperator::Indirection,
                        operand_expression,
                    }
                    | ExpressionType::IndirectMember {
                        base_expression: operand_expression,
                        ..
                    },
                    Use::Address,
                ) => stack.push((operand_expression, Use::Value)),
                | (
                    ExpressionType::DirectMember {
                        base_expression, ..
                    },
                    Use::Address | Use::Object,
                ) => stack.push((base_expression, usage)),
                | (
                    ExpressionType::DirectMember {
                        base_expression, ..
                    },
                    Use::Value,
                ) => stack.push((base_expression, Use::Object)),
                | (
                    ExpressionType::Binary {
                        operator: BinaryOperator::Subscript,
                        left_expression,
                        right_expression,
                    },
                    Use::Address,
                ) => {
                    stack.push((left_expression, Use::Value));
                    stack.push((right_expression, Use::Value));
                },
                | (
                    ExpressionType::Binary {
                        operator,
                        left_expression,
                        right_expression,
                    },
                    Use::Value,
                ) if !matches!(
                    operator,
                    BinaryOperator::Subscript
                        | BinaryOperator::Assignment
                        | BinaryOperator::MultiplicationAssignment
                        | BinaryOperator::DivisionAssignment
                        | BinaryOperator::ModuloAssignment
                        | BinaryOperator::AdditionAssignment
                        | BinaryOperator::SubtractionAssignment
                        | BinaryOperator::LeftShiftAssignment
                        | BinaryOperator::RightShiftAssignment
                        | BinaryOperator::BitwiseAndAssignment
                        | BinaryOperator::BitwiseXorAssignment
                        | BinaryOperator::BitwiseOrAssignment
                ) =>
                {
                    stack.push((left_expression, Use::Value));
                    stack.push((right_expression, Use::Value));
                },
                | (ExpressionType::Conditional(conditional), Use::Value) => {
                    stack.push((conditional.condition_expression, Use::Value));
                    stack.push((conditional.then_expression, Use::Value));
                    stack.push((conditional.else_expression, Use::Value));
                },
                // A nested query evaluates its own operand only if that is
                // deferrable too.
                | (ExpressionType::Call { .. }, Use::Value)
                    if self.function_extensions.object_size(node).is_some() => {},
                | _ => return false,
            }
        }
        true
    }

    /// Records that an assignment, increment or decrement writes the
    /// object `binding` names, if it is a parameter, or that `&` takes its
    /// address, through which anything may write it.
    pub(super) fn note_parameter_write(&mut self, binding: Option<usize>) {
        if let Some(binding) = binding
            && self.bindings[binding].kind == super::BindingKind::Parameter
        {
            _ = self.function_extensions.written_parameters.insert(binding);
        }
    }
}

/// The bytes from a signed `offset` to the end of a `size`-byte object; a
/// position before the object or past its end leaves none, as in Clang.
fn remaining(size: u64, offset: i128) -> u64 {
    u64::try_from(offset).map_or(0, |offset| size.saturating_sub(offset))
}

/// A runtime-sized object's remainder at a constant `offset`.
fn dynamic_remainder(ty: super::TypeId, offset: i128) -> ObjectSize<'static> {
    match u64::try_from(offset) {
        | Ok(offset) => ObjectSize::Dynamic {
            ty,
            offset,
            cap: None,
        },
        | Err(_) if offset < 0 => ObjectSize::Constant(0),
        | Err(_) => ObjectSize::Unknown,
    }
}

/// A position before a subobject designates no part of it. Clang then
/// answers mode 3 with 0 and mode 1 from the complete object (`None`).
fn outside_subobject(mode: u8, offset: i128) -> Option<ObjectSize<'static>> {
    (offset < 0 && mode == 3).then_some(ObjectSize::Constant(0))
}

/// Whether `node` is an identifier, or `&` of one, through parentheses:
/// an expression that designates a declared object without writing a
/// type.
fn names_object(node: &Expression<'_>) -> bool {
    let mut node = node;
    let mut address = false;
    loop {
        match node.kind {
            | ExpressionType::Identifier(_) => return true,
            | ExpressionType::Parenthesized { expression } => node = expression,
            | ExpressionType::Unary {
                operator: UnaryOperator::AddressOf,
                operand_expression,
            } if !address => {
                address = true;
                node = operand_expression;
            },
            | _ => return false,
        }
    }
}
