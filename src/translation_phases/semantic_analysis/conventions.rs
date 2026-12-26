//! Calling conventions as part of function types: a convention the
//! identity's compiler keeps in the type on the target (`vectorcall` in
//! Clang; `ms_abi` on Linux in both compilers; `regparm` in Clang on x86-64)
//! is carried in [`FunctionAbi`], so compatibility, composite types,
//! conversions, `_Generic` and `__builtin_types_compatible_p` tell the two
//! apart with no rule of their own. Which conventions do so is measured,
//! per spelling, target and compiler, by `scripts/convention_types.py`
//! (`catalog::convention_in_type`); a convention the compiler ignores, or
//! one that is the target's own, leaves the plain type. Code generation is
//! unchanged: a convention bcc does not implement is still refused by name
//! where code is generated (`attributes.rs`), whatever the type says.
//!
//! A convention written among the declaration specifiers, before the whole
//! declaration or after its declarator applies to the function type nearest
//! the declared name: the declared function, or the function a declared
//! pointer points to. One written inside a declarator, before a `*` or as a
//! Microsoft keyword, applies to the function nearest that place. This is
//! Clang's distribution of function type attributes
//! (`distributeFunctionTypeAttr` in `clang/lib/Sema/SemaType.cpp`), which
//! GCC's placement rules give for these shapes too.
//! C99: §6.2.7 paragraph 1, p. 46; PDF p. 58 (compatible types), and
//! §6.7.5.3 paragraph 15, p. 118; PDF p. 130 (compatible function types),
//! extended by the conventions of Clang's Attributes Reference, "Calling
//! Conventions", and GCC's manual, "x86 Function Attributes".

use super::{
    Analyzer,
    DeclaredAlignment,
    attributes::{
        CatalogRule,
        catalog_rule,
        clang_knows_written,
        convention_in_type,
        unsupported_convention,
    },
    types::{
        Convention,
        FunctionAbi,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::CompilerIdentity,
    translation_phases::{
        parsing::{
            AttributePosition,
            AttributeSpecifier,
            AttributeSyntax,
            SpecifierExtension,
            SpecifierExtensionKind,
            declaration_syntax::DirectDeclarator,
            syntax::{
                Expression,
                ExpressionType,
                Identifier,
                UnaryOperator,
            },
        },
        preprocessing::KeywordTokenType,
    },
    util::bump::ArenaVec,
};

/// What one attribute specifier, or a keyword, writes about a function
/// type's convention.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct WrittenConvention {
    /// The convention it gives the type, and whether GCC's `[[gnu::]]`
    /// spelling wrote it.
    convention:          Option<(Convention, bool)>,
    /// The `regparm` count it gives the type.
    regparm:             Option<u8>,
    /// Whether it writes a calling convention at all, one that changes
    /// nothing included (`stdcall` on x86-64), which Clang remembers for
    /// a redeclaration (`err_cconv_change`); `device_kernel` is no such
    /// written convention to Clang.
    pub(super) explicit: bool,
    /// Where the convention giving the type was written, at which Clang
    /// refuses it on a variadic function.
    source:              Option<crate::translation_phases::SourceVectors>,
}

impl WrittenConvention {
    fn merge(self, later: Self) -> Self {
        Self {
            convention: later.convention.or(self.convention),
            regparm:    later.regparm.or(self.regparm),
            explicit:   self.explicit || later.explicit,
            source:     if later.convention.is_some() {
                later.source
            } else {
                self.source
            },
        }
    }

    const fn changes_type(self) -> bool {
        self.convention.is_some() || self.regparm.is_some()
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// What `specifier` writes about a function type's convention.
    pub(super) fn specifier_convention(
        &self,
        specifier: &AttributeSpecifier<'tu>,
    ) -> WrittenConvention {
        let configuration = self.context.configuration;
        let gcc = configuration.compiler_identity() == CompilerIdentity::Gcc;
        let target = configuration.target();
        let mut written = WrittenConvention::default();
        for attribute in super::attributes::written_attributes(specifier, self.context) {
            // A convention Clang knows but not for the target, which it
            // warns of and then ignores as unknown, is still written.
            if !gcc
                && attribute.name != "device_kernel"
                && clang_knows_written(specifier.syntax, attribute.namespace, attribute.name)
                && unsupported_convention(attribute.name, target).is_some()
            {
                written.explicit = true;
            }
            let Some(rule) = catalog_rule(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
                configuration,
            ) else {
                continue;
            };
            let in_type = convention_in_type(
                Some(specifier.syntax),
                attribute.namespace,
                attribute.name,
                target,
                gcc,
            );
            if attribute.name == "regparm" {
                if in_type {
                    written.regparm = Some(self.regparm_count(attribute.arguments));
                }
                continue;
            }
            if !matches!(rule, CatalogRule::Convention(_)) {
                continue;
            }
            written.explicit |= attribute.name != "device_kernel";
            if in_type && let Some(convention) = Convention::from_name(attribute.name) {
                let standard = gcc && specifier.syntax == AttributeSyntax::Standard;
                written.convention = Some((convention, standard));
                written.source = Some(attribute.scope_source);
            }
        }
        written
    }

    /// What `specifier`, written inside a declarator (before a `*`, after
    /// a name, or in a type name's abstract declarator), writes about the
    /// function type nearest it. Clang takes a GNU-spelled
    /// `device_kernel` there as the declaration's attribute alone and
    /// leaves the type plain.
    /// Clang: `Sema::handleDeviceKernelAttr` in
    /// `clang/lib/Sema/SemaDeclAttr.cpp`.
    pub(super) fn declarator_convention(
        &self,
        specifier: &AttributeSpecifier<'tu>,
    ) -> WrittenConvention {
        let mut written = self.specifier_convention(specifier);
        if self.context.configuration.compiler_identity() != CompilerIdentity::Gcc
            && specifier.syntax != AttributeSyntax::Standard
            && matches!(written.convention, Some((Convention::DeviceKernel, _)))
        {
            written.convention = None;
            written.source = None;
        }
        written
    }

    /// What a Microsoft convention keyword writes: `__vectorcall` keeps its
    /// convention in the type where the compiler does; `__cdecl`,
    /// `__stdcall`, `__fastcall` and `__thiscall` are x86-32 conventions,
    /// the default on x86-64, but still written.
    pub(super) fn keyword_convention(
        &self,
        keyword: KeywordTokenType,
        source: crate::translation_phases::SourceVectors,
    ) -> WrittenConvention {
        let name = match keyword {
            | KeywordTokenType::Vectorcall => "vectorcall",
            | KeywordTokenType::Cdecl => "cdecl",
            | KeywordTokenType::Stdcall => "stdcall",
            | KeywordTokenType::Fastcall => "fastcall",
            | KeywordTokenType::Thiscall => "thiscall",
            | _ => return WrittenConvention::default(),
        };
        let configuration = self.context.configuration;
        let gcc = configuration.compiler_identity() == CompilerIdentity::Gcc;
        let in_type = convention_in_type(None, None, name, configuration.target(), gcc);
        WrittenConvention {
            convention: in_type
                .then(|| Convention::from_name(name))
                .flatten()
                .map(|convention| (convention, false)),
            regparm:    None,
            explicit:   true,
            source:     Some(source),
        }
    }

    /// The count `regparm(N)` writes, as far as a type keeps it (0 to 3;
    /// another is reported where the attribute is checked).
    fn regparm_count(
        &self,
        arguments: Option<&[crate::translation_phases::preprocessing::Token]>,
    ) -> u8 {
        arguments
            .and_then(|tokens| tokens.first())
            .and_then(|token| {
                self.context
                    .string_cache
                    .at(token.contents)
                    .trim_end_matches('\0')
                    .parse::<u8>()
                    .ok()
            })
            .map_or(0, |count| count.min(3))
    }

    /// `ty` with the convention `written` gives the function type nearest
    /// it: `ty` itself, or what a pointer or array in `ty` leads to.
    pub(super) fn with_written_convention(
        &mut self,
        ty: TypeId,
        written: WrittenConvention,
    ) -> TypeId {
        if !written.changes_type() {
            return ty;
        }
        let mut derived = ArenaVec::new_in(self.scratch);
        let mut current = ty;
        let function = loop {
            match self.types.nodes[current.index] {
                | TypeKind::Pointer(next) | TypeKind::Array(next, _) => {
                    derived.push(current);
                    current = next;
                },
                | TypeKind::Function { .. } => break current,
                | _ => return ty,
            }
        };
        let TypeKind::Function {
            result,
            parameters,
            prototype,
            variadic,
            mut abi,
        } = self.types.nodes[function.index]
        else {
            return ty;
        };
        if let Some((convention, standard)) = written.convention {
            abi = abi.with_convention(convention, standard);
            // Clang refuses a convention that cannot take a variable
            // argument list on a variadic function, where it was written.
            if variadic
                && matches!(
                    convention,
                    Convention::Vectorcall
                        | Convention::Regcall
                        | Convention::Swiftcall
                        | Convention::Swiftasynccall
                )
                && let Some(source) = written.source
            {
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "variadic function cannot use {} calling convention",
                    convention.name()
                );
                self.convention_error(text, source);
            }
        }
        if let Some(count) = written.regparm {
            abi = abi.with_regparm(count);
        }
        let mut rebuilt = self
            .types
            .intern(TypeKind::Function {
                result,
                parameters,
                prototype,
                variadic,
                abi,
            })
            .qualified(function.qualifiers);
        rebuilt.alignment = function.alignment;
        while let Some(outer) = derived.pop() {
            let kind = match self.types.nodes[outer.index] {
                | TypeKind::Pointer(_) => TypeKind::Pointer(rebuilt),
                | TypeKind::Array(_, bound) => TypeKind::Array(rebuilt, bound),
                | _ => return ty,
            };
            let mut next = self.types.intern(kind).qualified(outer.qualifiers);
            next.alignment = outer.alignment;
            rebuilt = next;
        }
        rebuilt
    }

    /// The declared type `ty` with the conventions its declaration writes
    /// for the declared entity: among the specifiers
    /// (`declaration.extensions`), after the declarator, and on a structure
    /// member's declarator. Records for the binding that follows whether the
    /// declaration wrote a calling convention for a declared function, which
    /// Clang compares with an earlier declaration's
    /// ([`Self::merge_redeclared_convention`]).
    pub(super) fn declared_convention(
        &mut self,
        ty: TypeId,
        declaration: DeclaredAlignment<'tu>,
    ) -> TypeId {
        let mut written = self.chain_convention(declaration.extensions);
        written = written.merge(self.chain_convention(declaration.attributes));
        let mut entity_keyword = WrittenConvention::default();
        if let Some(declarator) = declaration.declarator {
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Attributes(attribute)
                        if attribute.position == AttributePosition::AfterDeclarator =>
                        written = written.merge(self.specifier_convention(attribute)),
                    // A keyword or attribute in the declarator itself
                    // applied as the declarator was typed; it is still
                    // written for the declared entity.
                    | DirectDeclarator::MsModifier(keyword, source) =>
                        entity_keyword =
                            entity_keyword.merge(self.keyword_convention(keyword, source)),
                    | DirectDeclarator::Attributes(attribute) =>
                        entity_keyword = entity_keyword.merge(self.specifier_convention(attribute)),
                    | _ => {},
                }
            }
        }
        let mut ty = self.with_written_convention(ty, written);
        // Clang gives a `device_kernel` among a function's specifiers to the
        // function its result points to as well.
        if matches!(written.convention, Some((Convention::DeviceKernel, _)))
            && let TypeKind::Function {
                result,
                parameters,
                prototype,
                variadic,
                abi,
            } = self.types.nodes[ty.index]
            && matches!(self.types.nodes[result.index], TypeKind::Pointer(_))
        {
            let result = self.with_written_convention(result, written);
            let mut rebuilt = self
                .types
                .intern(TypeKind::Function {
                    result,
                    parameters,
                    prototype,
                    variadic,
                    abi,
                })
                .qualified(ty.qualifiers);
            rebuilt.alignment = ty.alignment;
            ty = rebuilt;
        }
        self.convention_written = matches!(self.types.nodes[ty.index], TypeKind::Function { .. })
            && (written.explicit || entity_keyword.explicit);
        ty
    }

    /// Clang refuses a convention that needs a prototype on a function
    /// declared with `()`, which gives no information about its parameters
    /// (C99 §6.7.5.3 paragraph 14, p. 119; PDF p. 131), at its name; a
    /// definition, old-style or with `()`, is no such declaration, nor is a
    /// pointer to one.
    /// Clang: `diag::err_cconv_knr` in `Sema::ActOnFunctionDeclarator`,
    /// `clang/lib/Sema/SemaDecl.cpp`.
    pub(super) fn unprototyped_convention(
        &mut self,
        ty: TypeId,
        declarator: Option<crate::translation_phases::parsing::declaration_syntax::Declarator<'tu>>,
    ) {
        if let TypeKind::Function {
            prototype: false,
            abi,
            ..
        } = self.types.nodes[ty.index]
            && matches!(
                abi.convention(),
                Convention::Vectorcall
                    | Convention::Regcall
                    | Convention::Swiftcall
                    | Convention::Swiftasynccall
                    | Convention::DeviceKernel
            )
            && let Some(declarator) = declarator
            && declarator.kind.iter().any(|direct| {
                matches!(direct, DirectDeclarator::KAndRStyleFunction { parameters } if parameters.is_empty())
            })
            && let Some(name) = declarator.kind.iter().find_map(|direct| match direct {
                | DirectDeclarator::Identifier(name) => Some(name.source_vectors),
                | _ => None,
            })
        {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "function with no prototype cannot use the {} calling convention",
                abi.convention().name()
            );
            self.convention_error(text, name);
        }
    }

    /// `base`, the type a pointer declarator `d` points to, with the
    /// conventions `d` writes before its `*` (an attribute or a keyword
    /// among its direct declarators), which [`Self::direct`] then leaves
    /// alone.
    pub(super) fn pointee_conventions(
        &mut self,
        d: crate::translation_phases::parsing::declaration_syntax::Declarator<'tu>,
        base: TypeId,
    ) -> TypeId {
        let mut written = WrittenConvention::default();
        for direct in d.kind {
            let item = match *direct {
                | DirectDeclarator::Attributes(attribute)
                    if attribute.position != AttributePosition::AfterDeclarator =>
                    self.declarator_convention(attribute),
                | DirectDeclarator::MsModifier(keyword, source) =>
                    self.keyword_convention(keyword, source),
                | _ => continue,
            };
            if item.changes_type() || item.explicit {
                _ = self
                    .pointee_conventions
                    .insert(std::ptr::from_ref(direct).addr());
                written = written.merge(item);
            }
        }
        self.with_written_convention(base, written)
    }

    /// What the attribute specifiers of `chain` write together.
    fn chain_convention(&self, chain: Option<&'tu SpecifierExtension<'tu>>) -> WrittenConvention {
        let mut written = WrittenConvention::default();
        let mut current = chain;
        // The chain holds the specifiers in reverse source order, and a
        // later one wins.
        let mut items = ArenaVec::new_in(self.scratch);
        while let Some(item) = current {
            items.push(item);
            current = item.next;
        }
        for item in items.iter().rev() {
            match item.kind {
                | SpecifierExtensionKind::Attributes(attribute) =>
                    written = written.merge(self.specifier_convention(attribute)),
                | SpecifierExtensionKind::MsModifier(keyword) =>
                    written = written.merge(self.keyword_convention(keyword, item.source_vectors)),
                | _ => {},
            }
        }
        written
    }

    /// The function type of `binding`'s earlier declaration, `old`, and of a
    /// redeclaration, `new`, under Clang's rules: a redeclaration that
    /// writes no calling convention takes the earlier one's, and one that
    /// writes another is an error naming both (or saying the first declared
    /// none), at the redeclaration's name; `regparm` likewise. GCC takes
    /// neither: different conventions make the types incompatible, the
    /// usual "conflicting types". Returns the type to compare, or `None`
    /// once an error is reported.
    /// Clang: `Sema::MergeFunctionDecl` in `clang/lib/Sema/SemaDecl.cpp`.
    pub(super) fn merge_redeclared_convention(
        &mut self,
        old: TypeId,
        new: TypeId,
        new_written: bool,
        first: usize,
        name: Identifier,
    ) -> Option<TypeId> {
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            return Some(new);
        }
        let (
            TypeKind::Function { abi: old_abi, .. },
            TypeKind::Function {
                result,
                parameters,
                prototype,
                variadic,
                abi: new_abi,
            },
        ) = (self.types.nodes[old.index], self.types.nodes[new.index])
        else {
            return Some(new);
        };
        let mut abi = new_abi;
        if old_abi.convention() != new_abi.convention() {
            if new_written {
                let first_written = self.written_conventions.contains(&first);
                let first_convention = match self.types.nodes[self.bindings[first].ty.index] {
                    | TypeKind::Function { abi, .. } => abi.convention(),
                    | _ => old_abi.convention(),
                };
                self.cconv_change(
                    name,
                    new_abi.convention(),
                    first_written.then_some(first_convention),
                    first,
                );
                return None;
            }
            abi = abi.with_convention(old_abi.convention(), old_abi.standard_spelling());
        }
        if old_abi.regparm() != new_abi.regparm() {
            if let Some(count) = new_abi.regparm() {
                self.regparm_change(name, count, old_abi.regparm(), first);
                return None;
            }
            if let Some(count) = old_abi.regparm() {
                abi = abi.with_regparm(count);
            }
        }
        if abi == new_abi {
            return Some(new);
        }
        Some(
            self.types
                .intern(TypeKind::Function {
                    result,
                    parameters,
                    prototype,
                    variadic,
                    abi,
                })
                .qualified(new.qualifiers),
        )
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// A redeclaration of `name` with the type `ty`, incompatible with the
    /// earlier declaration `old`, in Clang's or GCC's words where the
    /// diagnostic format is theirs and both types can be spelled: Clang's
    /// "conflicting types for 'f'" for a function and "redeclaration of 'p'
    /// with a different type: 'T' vs 'U'" for an object, with "previous
    /// declaration is here"; GCC's "conflicting types for 'f'; have 'T'" with
    /// "previous declaration of 'f' with type 'U'" (or "definition", where
    /// the earlier declaration `earlier` defines it). Returns whether it
    /// reported. C99 §6.7 paragraph 4, p. 97; PDF p. 109, and §6.2.7
    /// paragraph 2, p. 46; PDF p. 58.
    pub(super) fn worded_redeclaration(
        &mut self,
        name: Identifier,
        kind: super::BindingKind,
        ty: TypeId,
        earlier: usize,
    ) -> bool {
        use crate::configuration::DiagnosticFormat as F;
        let old = self.bindings[earlier];
        let format = self.context.configuration.diagnostic_format();
        let gcc = match format {
            | F::Gcc => true,
            | F::Clang => false,
            | _ => return false,
        };
        let (Some(new_type), Some(old_type)) =
            (self.type_spelling(ty, gcc), self.type_spelling(old.ty, gcc))
        else {
            return false;
        };
        let spelled = self.context.string_cache.at(name.name);
        let (text, note) = if gcc {
            (
                crate::diagnostics::format_in!(
                    self.scratch,
                    "conflicting types for '{spelled}'; have '{new_type}'"
                ),
                crate::diagnostics::format_in!(
                    self.scratch,
                    "previous {} of '{spelled}' with type '{old_type}'",
                    if kind == super::BindingKind::Function
                        && self.function_body_site(self.function_identity(earlier))
                            == Some(old.name.source_vectors)
                    {
                        "definition"
                    } else {
                        "declaration"
                    }
                ),
            )
        } else if kind == super::BindingKind::Function {
            (
                crate::diagnostics::format_in!(self.scratch, "conflicting types for '{spelled}'"),
                "previous declaration is here",
            )
        } else {
            (
                crate::diagnostics::format_in!(
                    self.scratch,
                    "redeclaration of '{spelled}' with a different type: '{new_type}' vs \
                     '{old_type}'"
                ),
                "previous declaration is here",
            )
        };
        let text = self.context.string_cache.intern(text);
        let mut related = super::RelatedNotes::default();
        related.notes[0] = Some((
            self.context.file_location(old.name.source_vectors),
            self.context.string_cache.intern(note),
        ));
        self.with_related_notes(related, |analyzer| {
            analyzer.error_with_notes(
                super::SemanticErrorKind::ConventionMismatch,
                name.source_vectors,
                Some(text),
            );
        });
        true
    }

    /// Clang's warning about the cast `e`, of `operand` of type `from` to
    /// `target`, that gives a function of the default calling convention,
    /// named by `operand` or by `&` of it, a pointer to a function of
    /// another: "cast between incompatible calling conventions 'cdecl' and
    /// 'vectorcall'; ...", at the cast, with a note at the function's name
    /// suggesting the convention. A function of another convention, or a
    /// cast to the default one, is taken as written on purpose. GCC has no
    /// such warning. The cast itself is valid: C99 §6.3.2.3 paragraph 8,
    /// p. 48; PDF p. 60.
    /// Clang: `DiagnoseCallingConvCast` in `clang/lib/Sema/SemaCast.cpp`.
    pub(super) fn cast_calling_convention(
        &mut self,
        e: &'tu Expression<'tu>,
        target: TypeId,
        from: TypeId,
        operand: &'tu Expression<'tu>,
    ) {
        if !matches!(
            self.context.configuration.compiler_identity(),
            CompilerIdentity::Clang | CompilerIdentity::ClangCl
        ) {
            return;
        }
        let (Some(to), Some(source)) = (self.pointer_target(target), self.pointer_target(from))
        else {
            return;
        };
        let (TypeKind::Function { abi: to, .. }, TypeKind::Function { abi: source, .. }) =
            (self.types.nodes[to.index], self.types.nodes[source.index])
        else {
            return;
        };
        let wanted = to.convention();
        if wanted == Convention::Default || source.convention() != Convention::Default {
            return;
        }
        let mut named = Self::without_parentheses(operand);
        if let ExpressionType::Unary {
            operator: UnaryOperator::AddressOf,
            operand_expression,
        } = named.kind
        {
            named = Self::without_parentheses(operand_expression);
        }
        let ExpressionType::Identifier(_) = named.kind else {
            return;
        };
        let Some(binding) = self.expression_info(named).binding else {
            return;
        };
        if self.bindings[binding].kind != super::BindingKind::Function {
            return;
        }
        let function = self.bindings[binding].name;
        let spelled = self.context.string_cache.at(function.name);
        let text = crate::diagnostics::format_in!(
            self.scratch,
            "cast between incompatible calling conventions 'cdecl' and '{}'; calls through this \
             pointer may abort at runtime",
            wanted.name()
        );
        let note = crate::diagnostics::format_in!(
            self.scratch,
            "consider defining '{spelled}' with the '{}' calling convention",
            wanted.name()
        );
        let text = self.context.string_cache.intern(text);
        let mut related = super::RelatedNotes::default();
        related.notes[0] = Some((
            self.context.file_location(function.source_vectors),
            self.context.string_cache.intern(note),
        ));
        let at = crate::translation_phases::Context::first_token_vector(e.source_vectors);
        self.with_related_notes(related, |analyzer| {
            analyzer.error_with_notes(
                super::SemanticErrorKind::CastCallingConvention,
                at,
                Some(text),
            );
        });
    }

    /// One of Clang's errors about a convention, in its words, where Clang
    /// puts it: the start of `at`.
    fn convention_error(&mut self, text: &str, at: crate::translation_phases::SourceVectors) {
        let text = self.context.string_cache.intern(text);
        let at = self.context.retain_source_start(at);
        self.error(
            super::SemanticErrorKind::ConventionMismatch,
            at,
            Some(text),
            None,
        );
    }

    /// Clang's error for a redeclaration that writes another calling
    /// convention than the first declaration, `first`, has: "function
    /// declared 'vectorcall' here was previously declared 'regcall'", or
    /// "... without calling convention" where the first wrote none.
    fn cconv_change(
        &mut self,
        name: Identifier,
        new: Convention,
        first: Option<Convention>,
        first_binding: usize,
    ) {
        let text = match first {
            | Some(old) => crate::diagnostics::format_in!(
                self.scratch,
                "function declared '{}' here was previously declared '{}'",
                new.name(),
                old.name()
            ),
            | None => crate::diagnostics::format_in!(
                self.scratch,
                "function declared '{}' here was previously declared without calling convention",
                new.name()
            ),
        };
        let text = self.context.string_cache.intern(text);
        let previous = self.bindings[first_binding].name.source_vectors;
        self.error(
            super::SemanticErrorKind::ConventionMismatch,
            name.source_vectors,
            Some(text),
            Some(previous),
        );
    }

    /// Clang's error for a redeclaration that writes another `regparm` than
    /// the earlier declaration, `first`.
    fn regparm_change(&mut self, name: Identifier, new: u8, old: Option<u8>, first_binding: usize) {
        let text = match old {
            | Some(old) => crate::diagnostics::format_in!(
                self.scratch,
                "function declared with regparm({new}) attribute was previously declared with the \
                 regparm({old}) attribute"
            ),
            | None => crate::diagnostics::format_in!(
                self.scratch,
                "function declared with regparm({new}) attribute was previously declared without \
                 the regparm attribute"
            ),
        };
        let text = self.context.string_cache.intern(text);
        let previous = self.bindings[first_binding].name.source_vectors;
        self.error(
            super::SemanticErrorKind::ConventionMismatch,
            name.source_vectors,
            Some(text),
            Some(previous),
        );
    }
}

/// The abi of a function type, or the default for any other.
pub(super) const fn function_abi(kind: TypeKind<'_>) -> FunctionAbi {
    match kind {
        | TypeKind::Function { abi, .. } => abi,
        | _ => FunctionAbi::DEFAULT,
    }
}
