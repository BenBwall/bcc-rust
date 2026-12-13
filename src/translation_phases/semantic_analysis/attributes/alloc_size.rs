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
        SemanticErrorKind,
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
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticGroup,
    },
    diagnostics::format_in,
    translation_phases::{
        SourceVectors,
        parsing::declaration_syntax::TypeSpecifiers,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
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

    /// Checks and keeps `alloc_size` on `subject`, as each compiler checks
    /// it: one or two operands (GCC and Clang refuse others), on a
    /// prototyped function type that returns a pointer (both ignore it
    /// with a warning otherwise), each an integer constant naming an
    /// integer parameter from one (GCC warns and ignores it, Clang refuses
    /// it; GCC's integers leave out `_Bool`). Only a kept attribute sizes
    /// anything, so a call through one always returns a pointer.
    pub(super) fn alloc_size_attribute(
        &mut self,
        subject: Subject,
        attribute: WrittenAttribute<'_>,
    ) {
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let site = if gcc {
            self.attributes
                .declaration_start
                .unwrap_or(attribute.source)
        } else {
            attribute.source
        };
        let (count, operands) = self.format_operands(attribute.arguments);
        if !(1..=2).contains(&count) {
            self.alloc_size_refusal(
                site,
                match (gcc, count) {
                    | (true, _) => "wrong number of arguments specified for 'alloc_size' attribute",
                    | (false, 0) => "'alloc_size' attribute takes at least 1 argument",
                    | (false, _) => "'alloc_size' attribute takes no more than 2 arguments",
                },
            );
            return;
        }
        let Some((holder, function)) = self.alloc_size_holder(subject) else {
            self.alloc_size_warning(
                gcc,
                site,
                if gcc {
                    "'alloc_size' attribute only applies to function types"
                } else {
                    "'alloc_size' attribute only applies to non-K&R-style functions"
                },
            );
            return;
        };
        let TypeKind::Function {
            result,
            parameters,
            prototype,
            ..
        } = self.types.nodes[function.index]
        else {
            return;
        };
        if self.pointer_target(result).is_none() {
            let words = if gcc {
                let ty = self.type_spelling(result, true).unwrap_or_default();
                format_in!(
                    self.scratch,
                    "'alloc_size' attribute ignored on a function returning '{ty}'"
                )
            } else {
                "'alloc_size' attribute only applies to return values that are pointers"
            };
            self.alloc_size_warning(gcc, site, words);
            return;
        }
        // GCC accepts the attribute on a function without a prototype, but
        // nothing here can check its operands; it sizes nothing.
        if !prototype {
            if !gcc {
                self.alloc_size_warning(
                    gcc,
                    site,
                    "'alloc_size' attribute only applies to non-K&R-style functions",
                );
            }
            return;
        }
        let mut positions = [0_u32; 2];
        for (number, (position, tokens)) in
            positions.iter_mut().zip(operands).take(count).enumerate()
        {
            let number = number + 1;
            let argument = if count == 1 {
                "argument"
            } else {
                format_in!(self.scratch, "argument {number}")
            };
            let mut at = 0;
            let value = self
                .index_expression(tokens, &mut at, 0)
                .filter(|_| at == tokens.len());
            let Some(value) = value else {
                let text = self.operand_text(tokens);
                let words = if gcc {
                    format_in!(
                        self.scratch,
                        "'alloc_size' attribute {argument} value '{text}' is not an integer \
                         constant"
                    )
                } else {
                    format_in!(
                        self.scratch,
                        "'alloc_size' attribute requires parameter {number} to be an integer \
                         constant"
                    )
                };
                self.alloc_size_fault(gcc, site, words);
                return;
            };
            let in_range = usize::try_from(value)
                .ok()
                .filter(|&index| (1..=parameters.len()).contains(&index));
            let Some(index) = in_range else {
                let words = if !gcc {
                    format_in!(
                        self.scratch,
                        "'alloc_size' attribute parameter {number} is out of bounds"
                    )
                } else if value == 0 {
                    format_in!(
                        self.scratch,
                        "'alloc_size' attribute {argument} value '0' does not refer to a function \
                         parameter"
                    )
                } else {
                    let count = parameters.len();
                    format_in!(
                        self.scratch,
                        "'alloc_size' attribute {argument} value '{value}' exceeds the number of \
                         function parameters {count}"
                    )
                };
                self.alloc_size_fault(gcc, site, words);
                return;
            };
            let parameter = parameters[index - 1];
            let integer = self.integer_type(parameter).is_some()
                && !(gcc && self.converts_as_bool(self.types.non_atomic(parameter)));
            if !integer {
                let words = if gcc {
                    let ty = self.type_spelling(parameter, true).unwrap_or_default();
                    format_in!(
                        self.scratch,
                        "'alloc_size' attribute {argument} value '{value}' refers to parameter \
                         type '{ty}'"
                    )
                } else {
                    "'alloc_size' attribute argument may only refer to a function parameter of \
                     integer type"
                };
                self.alloc_size_fault(gcc, site, words);
                return;
            }
            *position = u32::try_from(index - 1).unwrap_or(u32::MAX);
        }
        let sizes = AllocSize {
            size:  positions[0],
            count: (count == 2).then_some(positions[1]),
        };
        _ = self.attributes.alloc_sizes.insert(holder, sizes);
    }

    /// An operand's tokens as written, for GCC's words.
    fn operand_text(&self, tokens: &[crate::translation_phases::preprocessing::Token]) -> &'s str {
        let mut text = crate::util::bump::ArenaString::new_in(self.scratch);
        for token in tokens {
            text.push_str(self.context.string_cache.at(token.contents));
        }
        text.into_str()
    }

    /// An operand fault: GCC warns and ignores the attribute, Clang refuses
    /// it.
    fn alloc_size_fault(&mut self, gcc: bool, site: SourceVectors, words: &str) {
        if gcc {
            self.alloc_size_warning(gcc, site, words);
        } else {
            self.alloc_size_refusal(site, words);
        }
    }

    /// What one compiler warns of an `alloc_size` attribute it ignores, in
    /// its words: GCC under `-Wattributes`, Clang under
    /// `-Wignored-attributes`.
    fn alloc_size_warning(&mut self, gcc: bool, site: SourceVectors, words: &str) {
        let group = if gcc {
            DiagnosticGroup::GccAttributes
        } else {
            DiagnosticGroup::IgnoredAttributes
        };
        let name = self.context.string_cache.intern(words);
        self.group_diagnostic(
            group,
            SemanticErrorKind::AllocSizeAttribute(group),
            site,
            Some(name),
            None,
        );
    }

    /// What one compiler refuses of an `alloc_size` attribute, in its words.
    fn alloc_size_refusal(&mut self, site: SourceVectors, words: &str) {
        let name = self.context.string_cache.intern(words);
        self.error(
            SemanticErrorKind::InvalidAllocSizeAttribute,
            site,
            Some(name),
            None,
        );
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
                    | BindingKind::Object | BindingKind::Parameter
                        if data.linkage == Linkage::None =>
                        Some(FormatHolder::Binding(binding)),
                    | BindingKind::Function | BindingKind::Object =>
                        Some(FormatHolder::Entity(self.entity_of(binding))),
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
