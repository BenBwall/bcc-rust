//! GNU `alloc_size (size)` and `alloc_size (size, count)`: the arguments
//! that size the object a function's result points to. GCC gives the
//! attribute to the function type, so it holds for a function, a pointer to
//! one, a member that points to one, and a typedef of either, whose
//! declarations inherit it; a call through any of these names an object of
//! the argument's bytes, or the product's, which the object-size queries
//! read (`optimizer/object_size.rs`). Each position counts parameters from
//! one and must name an integer parameter of a prototype; GCC warns about
//! and drops an attribute that does not.
//! GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.

use super::{
    super::{
        Analyzer,
        BindingKind,
        DeclarationSpecifiers,
        Expression,
        ExpressionType,
        Linkage,
        Namespace,
        TypeKind,
        UnaryOperator,
        facts::AllocSize,
    },
    entities::{
        FormatHolder,
        Subject,
    },
    written::WrittenAttribute,
};
use crate::translation_phases::parsing::declaration_syntax::TypeSpecifiers;

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Records the retained fact for the call `e` of `callee`, if the
    /// function it calls has `alloc_size`: a direct callee's own, or that of
    /// the pointer, member or `*` of one it calls through.
    pub(in crate::translation_phases::semantic_analysis) fn note_allocation_call(
        &mut self,
        e: &'tu Expression<'tu>,
        callee: &'tu Expression<'tu>,
    ) {
        let Some(holder) = self.callee_holder(callee) else {
            return;
        };
        if let Some(&sizes) = self.attributes.alloc_sizes.get(&holder) {
            _ = self
                .function_extensions
                .allocations
                .insert(std::ptr::from_ref(e).addr(), sizes);
        }
    }

    /// Checks and keeps `alloc_size` on `subject`.
    pub(super) fn alloc_size_attribute(
        &mut self,
        subject: Subject,
        attribute: WrittenAttribute<'_>,
    ) {
        let Some((holder, function)) = self.alloc_size_holder(subject) else {
            self.ignored(attribute);
            return;
        };
        let TypeKind::Function {
            parameters,
            prototype: true,
            ..
        } = self.types.nodes[function.index]
        else {
            self.ignored(attribute);
            return;
        };
        let (count, operands) = self.format_operands(attribute.arguments);
        let mut positions = [0_u32; 2];
        if !(1..=2).contains(&count) {
            self.ignored(attribute);
            return;
        }
        for (position, tokens) in positions.iter_mut().zip(operands).take(count) {
            let parameter = self
                .attribute_index(tokens)
                .and_then(|index| index.checked_sub(1))
                .filter(|&index| {
                    parameters
                        .get(index as usize)
                        .is_some_and(|&ty| self.integer_type(ty).is_some())
                });
            let Some(parameter) = parameter else {
                self.ignored(attribute);
                return;
            };
            *position = parameter;
        }
        let sizes = AllocSize {
            size:  positions[0],
            count: (count == 2).then_some(positions[1]),
        };
        _ = self.attributes.alloc_sizes.insert(holder, sizes);
    }

    /// Gives the declaration of `binding` the `alloc_size` of the typedef
    /// its specifiers name, as GCC's attribute belongs to that type.
    pub(in crate::translation_phases::semantic_analysis) fn inherit_typedef_alloc_size(
        &mut self,
        binding: usize,
        spec: DeclarationSpecifiers<'tu>,
    ) {
        let TypeSpecifiers::TypedefName(name) = spec.type_specifiers else {
            return;
        };
        let Some(typedef) = self
            .lookup(Namespace::Ordinary, name.name)
            .map(|entry| entry.binding)
        else {
            return;
        };
        let Some(&sizes) = self
            .attributes
            .alloc_sizes
            .get(&FormatHolder::Binding(typedef))
        else {
            return;
        };
        let subject = match self.bindings[binding].kind {
            | BindingKind::Function => Subject::Function {
                binding,
                definition: false,
            },
            | BindingKind::Parameter => Subject::Parameter(Some(binding)),
            | BindingKind::Typedef => Subject::Typedef(Some(binding)),
            | BindingKind::Object => Subject::Object {
                binding,
                definition: false,
                declarator: 0,
            },
            | BindingKind::Enumerator => return,
        };
        if let Some((holder, _)) = self.alloc_size_holder(subject) {
            _ = self.attributes.alloc_sizes.entry(holder).or_insert(sizes);
        }
    }

    /// Gives the body's binding of a parameter its prototype binding's
    /// `alloc_size`.
    pub(in crate::translation_phases::semantic_analysis) fn inherit_pointer_alloc_size(
        &mut self,
        prototype: usize,
        body: usize,
    ) {
        if let Some(&sizes) = self
            .attributes
            .alloc_sizes
            .get(&FormatHolder::Binding(prototype))
        {
            _ = self
                .attributes
                .alloc_sizes
                .insert(FormatHolder::Binding(body), sizes);
        }
    }

    /// Where `alloc_size` on `subject` is kept, and the function type it
    /// describes: a function's entity, or a pointer, member or typedef whose
    /// type is a function or points to one.
    fn alloc_size_holder(
        &mut self,
        subject: Subject,
    ) -> Option<(FormatHolder, super::super::TypeId)> {
        let (holder, ty) = match subject {
            | Subject::Function { binding, .. } =>
                return Some((
                    FormatHolder::Entity(self.entity_of(binding)),
                    self.bindings[binding].ty,
                )),
            | Subject::Object { binding, .. } | Subject::Parameter(Some(binding)) => {
                let data = self.bindings[binding];
                let holder = if data.linkage == Linkage::None {
                    FormatHolder::Binding(binding)
                } else {
                    FormatHolder::Entity(self.entity_of(binding))
                };
                (holder, data.ty)
            },
            | Subject::Typedef(Some(binding))
                if self.bindings[binding].kind == BindingKind::Typedef =>
                (FormatHolder::Binding(binding), self.bindings[binding].ty),
            | Subject::Member(Some((tag, name, ty))) => (FormatHolder::Member(tag, name.name), ty),
            | _ => return None,
        };
        let ty = self.types.non_atomic(ty);
        let function = if matches!(self.types.nodes[ty.index], TypeKind::Function { .. }) {
            ty
        } else {
            self.pointer_target(ty)?
        };
        matches!(self.types.nodes[function.index], TypeKind::Function { .. })
            .then_some((holder, function))
    }

    /// The holder of the `alloc_size` that applies to a call of `e`: the
    /// function it names, or the pointer or member it calls through, after
    /// parentheses and `*`.
    fn callee_holder(&mut self, mut e: &'tu Expression<'tu>) -> Option<FormatHolder> {
        loop {
            match e.kind {
                | ExpressionType::Parenthesized { expression } => e = expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection | UnaryOperator::Extension,
                    operand_expression,
                } => e = operand_expression,
                | _ => break,
            }
        }
        match e.kind {
            | ExpressionType::Identifier(_) => {
                let binding = self.expression_info(e).binding?;
                let data = self.bindings[binding];
                match data.kind {
                    | BindingKind::Function => Some(FormatHolder::Entity(self.entity_of(binding))),
                    | BindingKind::Object | BindingKind::Parameter
                        if data.linkage == Linkage::None =>
                        Some(FormatHolder::Binding(binding)),
                    | BindingKind::Object => Some(FormatHolder::Entity(self.entity_of(binding))),
                    | _ => None,
                }
            },
            | ExpressionType::DirectMember {
                base_expression,
                member,
            }
            | ExpressionType::IndirectMember {
                base_expression,
                member,
            } => {
                let mut ty = self
                    .types
                    .non_atomic(self.expression_info(base_expression).ty);
                if matches!(e.kind, ExpressionType::IndirectMember { .. }) {
                    ty = self.types.non_atomic(self.pointer_target(ty)?);
                }
                let TypeKind::Tag(tag) = self.types.nodes[ty.index] else {
                    return None;
                };
                Some(FormatHolder::Member(tag, member.name))
            },
            | _ => None,
        }
    }
}
