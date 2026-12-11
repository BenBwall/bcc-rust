//! Which objects GCC's gimplifier keeps in registers, and so whether a
//! call's value is stored by the call itself or by a statement after it:
//!
//! ```c
//! int a; static int s; double d; struct S t; int b; use(&b);
//! a = die();   /* `a = die ();`: a call that does not return             */
//! s = die();   /* `_1 = die (); s = _1;`: a store follows it             */
//! d = die();   /* `_2 = die (); d = (double) _2;`: so does a conversion  */
//! t = mk();    /* `t = mk ();`: an aggregate is stored by the call       */
//! b = die();   /* `_3 = die (); b = _3;`: `&b` keeps `b` in memory       */
//! ```
//!
//! A GIMPLE register is an automatic object of scalar, complex or vector
//! type that is neither volatile, nor in a hard register, nor addressable:
//! GCC's front end marks an object addressable as it takes its address,
//! subscripts it as a vector, names it in a memory operand of an `asm`
//! statement or a `cleanup` attribute, or reads or writes it atomically,
//! anywhere in the function.
//! GCC: `is_gimple_reg`, `is_gimple_reg_type` and `rhs_predicate_for` in
//! `gimple-expr.cc` and `gimplify.cc`; `gimplify_modify_expr` in
//! `gimplify.cc`; `useless_type_conversion_p` in `gimple-expr.cc`;
//! `c_mark_addressable` in `c-typeck.cc`; `block_may_fallthru` in
//! `tree.cc`.
//! C99: §6.5.16.1, pp. 91-92; PDF pp. 103-104; §6.7.8 paragraph 11,
//! p. 126; PDF p. 138.

use crate::{
    configuration::CompilerIdentity,
    translation_phases::{
        parsing::syntax::Expression,
        semantic_analysis::{
            Analyzer,
            BindingKind,
            Duration,
            ExpressionInfo,
            ExpressionType as E,
            Scalar,
            TagKind,
            TypeId,
            TypeKind,
            UnaryOperator,
            reachability::B,
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Notes the object the lvalue `e` designates, or whose member, lane
    /// or part it designates, as addressable, where GCC's front end makes
    /// it so (`c_mark_addressable`).
    pub(in crate::translation_phases::semantic_analysis) fn note_gcc_addressable(
        &mut self,
        e: &'tu Expression<'tu>,
    ) {
        if self.context.configuration.compiler_identity() != CompilerIdentity::Gcc {
            return;
        }
        let mut e = e;
        loop {
            e = match e.kind {
                | E::Parenthesized { expression } => expression,
                | E::DirectMember {
                    base_expression, ..
                } => base_expression,
                | E::Unary {
                    operator: UnaryOperator::Real | UnaryOperator::Imag | UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                | E::Binary {
                    operator: B::Subscript,
                    left_expression,
                    ..
                } if self.expression_info(e).vector_element() => left_expression,
                | E::Identifier(_) => {
                    if let Some(binding) = self.expression_info(e).binding {
                        self.note_gcc_addressable_object(binding);
                    }
                    return;
                },
                | _ => return,
            };
        }
    }

    /// Notes what the finished expression `e` makes addressable: GCC's
    /// front end subscripts a vector in memory, and reads or writes an
    /// atomic object through its address.
    pub(in crate::translation_phases::semantic_analysis) fn note_gcc_addressable_operand(
        &mut self,
        e: &'tu Expression<'tu>,
        info: &ExpressionInfo<'tu>,
    ) {
        match e.kind {
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                ..
            } if info.vector_element() => self.note_gcc_addressable(left_expression),
            | E::Identifier(_)
                if matches!(self.types.nodes[info.ty.index], TypeKind::Atomic(_))
                    && !self.unevaluated_operand() =>
                if let Some(binding) = info.binding {
                    self.note_gcc_addressable_object(binding);
                },
            | _ => {},
        }
    }

    /// Notes the object `binding` as addressable, as GCC's front end makes
    /// an atomic one it reads or writes; it stores a `register` one as any
    /// other.
    fn note_gcc_addressable_object(&mut self, binding: usize) {
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
            && !self.register_bindings.contains_key(&binding)
        {
            _ = self.reachability.gcc_addressable.insert(binding, ());
        }
    }

    /// Whether GCC reads or writes the object `e` designates in memory: one
    /// that is no GIMPLE register, or an aggregate. A name of an array, a
    /// function or an enumeration constant designates none.
    pub(super) fn gcc_in_memory(&self, e: &'tu Expression<'tu>) -> bool {
        let info = self.expression_info(e);
        let Some(binding) = info.binding else {
            return true;
        };
        match self.bindings[binding].kind {
            | BindingKind::Object | BindingKind::Parameter => {},
            | _ => return false,
        }
        match self.types.nodes[self.types.non_atomic(info.ty).index] {
            | TypeKind::Array(..) | TypeKind::Function { .. } => false,
            | _ => !self.gcc_register(binding, info.ty),
        }
    }

    /// Whether GCC keeps the object `binding` of type `ty` in a register
    /// (`is_gimple_reg`).
    fn gcc_register(&self, binding: usize, ty: TypeId) -> bool {
        self.gcc_register_type(ty)
            && !ty.is_volatile()
            && self.bindings[binding].duration == Duration::Automatic
            && !self.register_variables.contains_key(&binding)
            && !self.gcc_addressable(binding)
    }

    /// Whether GCC's front end has made the object `binding` addressable,
    /// which keeps it in memory.
    pub(super) fn gcc_addressable(&self, binding: usize) -> bool {
        self.reachability.gcc_addressable.contains_key(&binding)
            || self
                .reachability
                .cleanup_variables
                .binary_search(&binding)
                .is_ok()
    }

    /// Whether GCC keeps values of type `ty` in registers: scalar,
    /// complex and vector types, as against structures, unions and arrays
    /// (`is_gimple_reg_type`).
    fn gcc_register_type(&self, ty: TypeId) -> bool {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Tag(tag) => self.types.tags[tag].kind == TagKind::Enum,
            | TypeKind::Array(..) | TypeKind::Function { .. } => false,
            | _ => true,
        }
    }

    /// Whether `ty` is a structure or union of no size, whose assignment
    /// GCC drops (`is_empty_type`).
    pub(super) fn gcc_empty_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[ty.index],
            TypeKind::Tag(tag) if self.types.tags[tag].kind != TagKind::Enum
        ) && self.types.layout(ty).is_some_and(|layout| layout.size == 0)
    }

    /// Whether the assignment of the value of `call` to the lvalue
    /// `target`, `target = call`, is the call alone, which stores its
    /// value: the value needs no conversion that GCC keeps, and `target`
    /// is an object GCC keeps in a register or an aggregate, and no atomic
    /// store ([`Self::gcc_atomic_store`]). Otherwise a statement after the
    /// call stores it.
    pub(super) fn gcc_call_stores(
        &self,
        target: &'tu Expression<'tu>,
        call: &'tu Expression<'tu>,
    ) -> bool {
        let ty = self.expression_info(target).ty;
        if self.gcc_atomic_store(target) {
            return false;
        }
        if !self.gcc_register_type(ty) {
            return true;
        }
        let register = matches!(Self::without_parentheses(target).kind, E::Identifier(_))
            && !self.gcc_in_memory(target);
        register && self.gcc_useless_conversion(ty, self.expression_info(call).ty)
    }

    /// [`Self::gcc_call_stores`] for the initializer `call` of the
    /// automatic object `binding`, which no atomic store initializes.
    pub(super) fn gcc_call_initializes(&self, binding: usize, call: &'tu Expression<'tu>) -> bool {
        let ty = self.bindings[binding].ty;
        !self.gcc_register_type(ty)
            || (self.gcc_register(binding, ty)
                && self.gcc_useless_conversion(ty, self.expression_info(call).ty))
    }

    /// Whether GCC's front end leaves the value of `call` assigned to an
    /// object of type `target` as it is, with no conversion around it: the
    /// types are one but for qualifiers and `typedef` names
    /// (`TYPE_MAIN_VARIANT`), which `block_may_fallthru` asks of the
    /// assignment of a call that does not return; an atomic object is
    /// stored by a call of its own, and a bit-field narrower than its
    /// declared type has a type of its width, to which GCC converts the
    /// value (`finish_struct` in `c-decl.cc`).
    /// C99: §6.7.2.1p9, p. 102; PDF p. 114.
    pub(super) fn gcc_assigns_call_unconverted(
        &self,
        target: &'tu Expression<'tu>,
        call: &'tu Expression<'tu>,
    ) -> bool {
        let info = self.expression_info(Self::without_parentheses(target));
        let ty = self.types.non_atomic(info.ty);
        let narrow = info
            .bit_field
            .is_some_and(|width| self.integer_type(ty).is_none_or(|(bits, _)| bits != width));
        !narrow
            && !self.gcc_atomic_store(target)
            && self.types.non_atomic(self.expression_info(call).ty).index == ty.index
    }

    /// Whether GCC stores to the lvalue `target` by a call of its own, an
    /// atomic store: it does to an atomic object that is not declared
    /// `register`.
    fn gcc_atomic_store(&self, target: &'tu Expression<'tu>) -> bool {
        let info = self.expression_info(target);
        matches!(self.types.nodes[info.ty.index], TypeKind::Atomic(_)) && !info.register
    }

    /// Whether the gimplifier drops the conversion of a value of type
    /// `from` to type `to` (`useless_type_conversion_p`): integer types of
    /// one width and signedness, `_Bool` and `_BitInt` only with their own
    /// kind; floating types of one format; any two object pointers, or two
    /// function pointers; complex and vector types whose elements are such.
    fn gcc_useless_conversion(&self, to: TypeId, from: TypeId) -> bool {
        let (to, from) = (self.types.non_atomic(to), self.types.non_atomic(from));
        if to.index == from.index {
            return true;
        }
        let kind = |ty: TypeId| self.types.nodes[ty.index];
        match (kind(to), kind(from)) {
            | (TypeKind::Pointer(to), TypeKind::Pointer(from)) => {
                let function = |ty: TypeId| matches!(kind(ty), TypeKind::Function { .. });
                !function(to) || function(from)
            },
            | (
                TypeKind::Vector {
                    element: to,
                    count: to_count,
                    ..
                },
                TypeKind::Vector {
                    element: from,
                    count: from_count,
                    ..
                },
            ) => to_count == from_count && self.gcc_useless_conversion(to, from),
            | (TypeKind::Scalar(to), TypeKind::Scalar(from)) if to.floating() || from.floating() =>
                to.complex() == from.complex()
                    && to.real_type().floating()
                    && from.real_type().floating()
                    && to.representation().real_type() == from.representation().real_type(),
            | (TypeKind::Scalar(to), TypeKind::Scalar(from)) if to.complex() || from.complex() =>
                to.complex()
                    && from.complex()
                    && self
                        .types
                        .target
                        .integer(to.real_type())
                        .is_some_and(|to| self.types.target.integer(from.real_type()) == Some(to)),
            | _ => self.gcc_useless_integer(to, from),
        }
    }

    /// [`Self::gcc_useless_conversion`] between two integer types.
    fn gcc_useless_integer(&self, to: TypeId, from: TypeId) -> bool {
        let kind = |ty: TypeId| {
            let node = self.types.nodes[ty.index];
            (
                matches!(node, TypeKind::Scalar(Scalar::Bool)),
                matches!(node, TypeKind::BitInt { .. }),
            )
        };
        kind(to) == kind(from)
            && self
                .integer_type(to)
                .is_some_and(|to| self.integer_type(from) == Some(to))
    }
}
