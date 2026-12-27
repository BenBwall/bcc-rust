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
    convention:               Option<(Convention, bool)>,
    /// Whether the first convention written stands, as in Clang
    /// ([`Self::merge`]).
    first_wins:               bool,
    /// The `regparm` count it gives the type.
    regparm:                  Option<u8>,
    /// Whether it gives the type Clang's `no_caller_saved_registers`.
    no_caller_saved:          bool,
    /// How that attribute was spelled, which Clang's redeclaration error
    /// names.
    no_caller_saved_spelling: Option<&'static str>,
    /// Whether it writes a calling convention at all, one that changes
    /// nothing included (`stdcall` on x86-64), which Clang remembers for
    /// a redeclaration (`err_cconv_change`); `device_kernel` is no such
    /// written convention to Clang.
    pub(super) explicit:      bool,
    /// Where the convention giving the type was written, at which Clang
    /// refuses it on a variadic function.
    source:                   Option<crate::translation_phases::SourceVectors>,
    /// The first convention written, as spelled, where, and whether in a
    /// standard attribute list, which a declarator with no function type for
    /// it is warned of ([`Analyzer::convention_on_object`]).
    named: Option<(&'static str, crate::translation_phases::SourceVectors, bool)>,
}

impl WrittenConvention {
    /// What `self` and the conventions written after it write together.
    /// Clang keeps the first convention a declaration writes, an ignored one
    /// (which means `cdecl`) included, and refuses a later different one
    /// ("vectorcall and cdecl attributes are not compatible"); its
    /// `device_kernel` yields to any other. GCC drops a convention it
    /// ignores, and the later one stands.
    fn merge(self, later: Self) -> Self {
        let first_wins = self.first_wins || later.first_wins;
        let (convention, source) = if first_wins && self.explicit {
            (self.convention, self.source)
        } else if (first_wins && later.explicit) || later.convention.is_some() {
            (later.convention, later.source)
        } else {
            (self.convention, self.source)
        };
        Self {
            convention,
            first_wins,
            regparm: later.regparm.or(self.regparm),
            no_caller_saved: self.no_caller_saved || later.no_caller_saved,
            no_caller_saved_spelling: self
                .no_caller_saved_spelling
                .or(later.no_caller_saved_spelling),
            explicit: self.explicit || later.explicit,
            source,
            named: self.named.or(later.named),
        }
    }

    const fn changes_type(self) -> bool {
        self.convention.is_some() || self.regparm.is_some() || self.no_caller_saved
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
        let mut written = WrittenConvention {
            first_wins: !gcc,
            ..WrittenConvention::default()
        };
        for attribute in super::attributes::written_attributes(specifier, self.context) {
            // A convention Clang knows but not for the target, which it
            // warns of and then ignores as unknown, is still written; one it
            // refuses there (`regparm` on WebAssembly) is not.
            if !gcc
                && attribute.name != "device_kernel"
                && clang_knows_written(specifier.syntax, attribute.namespace, attribute.name)
                && unsupported_convention(attribute.name, target)
                    == Some(super::attributes::UnsupportedConvention::Warning)
            {
                // It means `cdecl`, which an earlier `device_kernel` yields
                // to, and stands against a later convention
                // ([`WrittenConvention::merge`]).
                if !written.explicit {
                    written.convention = None;
                    written.source = None;
                }
                written.explicit = true;
                // Clang still says it applies to function types alone.
                if let Some(name) = convention_spelling(attribute.name)
                    && written.named.is_none()
                {
                    written.named = Some((
                        name,
                        attribute.scope_source,
                        specifier.syntax == AttributeSyntax::Standard,
                    ));
                }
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
            if attribute.name != "device_kernel"
                && let Some(name) = convention_spelling(attribute.name)
                && written.named.is_none()
                && (gcc
                    || unsupported_convention(attribute.name, target)
                        != Some(super::attributes::UnsupportedConvention::InvalidPlatform))
                && (matches!(rule, CatalogRule::Convention(_))
                    || matches!(attribute.name, "regparm" | "no_caller_saved_registers"))
            {
                written.named = Some((
                    name,
                    attribute.scope_source,
                    specifier.syntax == AttributeSyntax::Standard,
                ));
            }
            if attribute.name == "no_caller_saved_registers" {
                written.no_caller_saved |= in_type;
                if in_type && written.no_caller_saved_spelling.is_none() {
                    written.no_caller_saved_spelling = Some(match attribute.namespace {
                        | Some("gnu") => "gnu::no_caller_saved_registers",
                        | Some(_) => "clang::no_caller_saved_registers",
                        | None => "no_caller_saved_registers",
                    });
                }
                continue;
            }
            if attribute.name == "regparm" {
                if in_type {
                    written.regparm = self.regparm_count(attribute.arguments);
                }
                continue;
            }
            if !matches!(rule, CatalogRule::Convention(_)) {
                continue;
            }
            // Clang keeps the first convention written, and its
            // `device_kernel` yields to any other
            // ([`WrittenConvention::merge`]).
            let earlier = written.explicit;
            written.explicit |= attribute.name != "device_kernel";
            if !gcc && earlier {
                continue;
            }
            if !gcc && attribute.name != "device_kernel" {
                written.convention = None;
                written.source = None;
            }
            if !gcc && attribute.name == "device_kernel" && written.convention.is_some() {
                continue;
            }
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
            | KeywordTokenType::Pascal => "pascal",
            | KeywordTokenType::Regcall => "regcall",
            | _ => return WrittenConvention::default(),
        };
        let configuration = self.context.configuration;
        let gcc = configuration.compiler_identity() == CompilerIdentity::Gcc;
        let in_type = convention_in_type(None, None, name, configuration.target(), gcc);
        WrittenConvention {
            convention:               in_type
                .then(|| Convention::from_name(name))
                .flatten()
                .map(|convention| (convention, false)),
            first_wins:               !gcc,
            regparm:                  None,
            no_caller_saved:          false,
            no_caller_saved_spelling: None,
            explicit:                 true,
            source:                   Some(source),
            named:                    Some((
                match keyword {
                    | KeywordTokenType::Vectorcall => "__vectorcall",
                    | KeywordTokenType::Cdecl => "__cdecl",
                    | KeywordTokenType::Stdcall => "__stdcall",
                    | KeywordTokenType::Fastcall => "__fastcall",
                    | KeywordTokenType::Pascal => "__pascal",
                    | KeywordTokenType::Regcall => "__regcall",
                    | _ => "__thiscall",
                },
                source,
                false,
            )),
        }
    }

    /// The count `regparm(N)` writes, if Clang takes it (0 to
    /// [`FunctionAbi::MAX_REGPARM`]); [`Self::regparm_argument`] reports
    /// another, which leaves the type alone.
    fn regparm_count(
        &self,
        arguments: Option<&[crate::translation_phases::preprocessing::Token]>,
    ) -> Option<u8> {
        match self.regparm_argument(arguments) {
            | RegparmArgument::Count(count) => u8::try_from(count)
                .ok()
                .filter(|count| *count <= FunctionAbi::MAX_REGPARM),
            | _ => None,
        }
    }

    /// What the argument of `regparm` is: a count, written as an integer
    /// literal or its negation, none, or something else.
    pub(super) fn regparm_argument(
        &self,
        arguments: Option<&[crate::translation_phases::preprocessing::Token]>,
    ) -> RegparmArgument {
        let number = |token: &crate::translation_phases::preprocessing::Token| {
            self.context
                .string_cache
                .at(token.contents)
                .trim_end_matches('\0')
                .parse::<i64>()
                .ok()
        };
        match arguments.unwrap_or_default() {
            | [] => RegparmArgument::Missing,
            | [count] => number(count).map_or(RegparmArgument::Other, RegparmArgument::Count),
            | [sign, count]
                if self
                    .context
                    .string_cache
                    .at(sign.contents)
                    .trim_end_matches('\0')
                    == "-" =>
                number(count).map_or(RegparmArgument::Other, |count| {
                    RegparmArgument::Count(-count)
                }),
            | _ => RegparmArgument::Other,
        }
    }

    /// Each compiler's warning about a convention among the specifiers of
    /// a declarator whose type `ty` gives it no function type: Clang's
    /// "'vectorcall' only applies to function types; type here is 'int'"
    /// at the attribute, for a type with no function through its pointers
    /// and arrays, and GCC's "'`ms_abi`' attribute only applies to function
    /// types" at the declaration, for one that is no function or pointer
    /// to one. Each compiler gives it for each such declarator, in place of
    /// what it says of the convention otherwise
    /// ([`Self::convention_target_warnings_withheld`]).
    /// Clang: `diag::warn_type_attribute_wrong_type` in
    /// `clang/lib/Sema/SemaType.cpp`; GCC: `handle_cconv_attribute` in
    /// `gcc/config/i386/i386-options.cc`.
    fn convention_on_object(&mut self, ty: TypeId, written: WrittenConvention) {
        let Some((name, at, standard)) = written.named else {
            return;
        };
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let reached = if gcc {
            self.function_within_one_pointer(ty)
        } else {
            self.function_reachable(ty)
        };
        // Clang also checks `preserve_none` as a declaration's attribute,
        // for a function or a function pointer: an object with no function
        // type is told once more in the GNU spelling, and one with a function
        // behind more than one pointer once more for the type in that
        // spelling too (in a standard list Clang reads it for the
        // declaration alone).
        if !gcc
            && name == "preserve_none"
            && !self.context.configuration.target().is_wasm()
            && !self.function_within_one_pointer(ty)
        {
            let at = self.context.retain_source_start(at);
            let text = self.context.string_cache.intern(if standard {
                "'clang::preserve_none' attribute only applies to functions and function pointers"
            } else {
                "'preserve_none' attribute only applies to functions and function pointers"
            });
            if reached {
                self.error(
                    super::SemanticErrorKind::ConventionOnObject,
                    at,
                    Some(text),
                    None,
                );
                if !standard {
                    self.error(
                        super::SemanticErrorKind::ConventionOnObject,
                        at,
                        Some(text),
                        None,
                    );
                }
                return;
            }
            self.convention_object_warning(name, ty, at);
            if !standard {
                self.error(
                    super::SemanticErrorKind::ConventionOnObject,
                    at,
                    Some(text),
                    None,
                );
            }
            return;
        }
        if reached {
            return;
        }
        self.convention_object_warning(name, ty, at);
    }

    /// The warning of [`Self::convention_on_object`] about `name`, written
    /// at `at`, on a declarator of type `ty`.
    fn convention_object_warning(
        &mut self,
        name: &str,
        ty: TypeId,
        at: crate::translation_phases::SourceVectors,
    ) {
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let (text, at) = if gcc {
            let Some(site) = self.attributes.gcc_site else {
                return;
            };
            (
                crate::diagnostics::format_in!(
                    self.scratch,
                    "'{name}' attribute only applies to function types"
                ),
                crate::translation_phases::Context::first_token_vector(site),
            )
        } else {
            let Some(spelled) = self.type_spelling(ty, false) else {
                return;
            };
            // Clang names an attribute a macro wrote by the macro
            // (`ParsedAttr::getMacroIdentifier`): MinGW's `__cdecl`.
            let shown = if name.starts_with("__") {
                name
            } else {
                match self.context.immediate_macro_name(at) {
                    | Some(macro_name) =>
                        crate::diagnostics::format_in!(self.scratch, "{macro_name}"),
                    | None => name,
                }
            };
            (
                crate::diagnostics::format_in!(
                    self.scratch,
                    "'{shown}' only applies to function types; type here is '{spelled}'"
                ),
                self.context.retain_source_start(at),
            )
        };
        let text = self.context.string_cache.intern(text);
        self.error(
            super::SemanticErrorKind::ConventionOnObject,
            at,
            Some(text),
            None,
        );
    }

    /// Whether no declarator of `declaration` declares a function or what
    /// gives the identity's compiler one for a convention among the
    /// specifiers, read from the syntax (a typedef name or `typeof` among
    /// the specifiers may hide one, and counts as one): each declarator then
    /// gets [`Self::convention_on_object`]'s warning, in place of what the
    /// compiler says of the convention on the declaration.
    pub(super) fn convention_target_warnings_withheld(
        &self,
        declaration: &crate::translation_phases::parsing::declaration_syntax::Declaration<'tu>,
    ) -> bool {
        use crate::translation_phases::parsing::declaration_syntax::TypeSpecifiers;
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        !declaration.init_declarators.is_empty()
            && !matches!(
                declaration.declaration_specifiers.type_specifiers,
                TypeSpecifiers::TypedefName(_) | TypeSpecifiers::Extended(_)
            )
            && declaration.init_declarators.iter().all(|init| {
                let mut derivations = ArenaVec::new_in(self.scratch);
                declarator_derivations(init.declarator, &mut derivations);
                let reached = if gcc {
                    matches!(
                        derivations.as_slice(),
                        [Derivation::Function, ..]
                            | [Derivation::Pointer, Derivation::Function, ..]
                    )
                } else {
                    derivations.contains(&Derivation::Function)
                };
                !reached
            })
    }

    /// Whether no declarator of `declaration` writes a function (`(`...`)`)
    /// anywhere, whatever its specifiers' type.
    pub(super) fn no_function_declarator(
        declaration: &crate::translation_phases::parsing::declaration_syntax::Declaration<'tu>,
    ) -> bool {
        declaration
            .init_declarators
            .iter()
            .all(|init| !declarator_writes_function(init.declarator))
    }

    /// Whether a function type is in `ty` through its pointers and arrays,
    /// where Clang puts a convention among the specifiers.
    pub(super) fn function_reachable(&self, ty: TypeId) -> bool {
        self.types.reaches_function(ty)
    }

    /// Whether the entity `declarator` declares with the specifiers' type
    /// `base` has a function type a convention written after the
    /// declarator applies to: for Clang, one reached through its pointers
    /// and arrays; for GCC, the entity itself or one pointer deep.
    pub(super) fn declarator_reaches_function(
        &self,
        declarator: crate::translation_phases::parsing::declaration_syntax::Declarator<'_>,
        base: TypeId,
    ) -> bool {
        let mut derivations = ArenaVec::new_in(self.scratch);
        declarator_derivations(declarator, &mut derivations);
        let base_is_function = matches!(self.types.nodes[base.index], TypeKind::Function { .. });
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            match derivations.as_slice() {
                | [] => self.function_within_one_pointer(base),
                | [Derivation::Pointer] => base_is_function,
                | [Derivation::Function, ..] | [Derivation::Pointer, Derivation::Function, ..] =>
                    true,
                | _ => false,
            }
        } else {
            derivations.contains(&Derivation::Function) || self.function_reachable(base)
        }
    }

    /// `ty`, the type declaration specifiers give, with the conventions a
    /// standard list after a type specifier among them, `specifier`, writes:
    /// the list appertains to the specifier's type (C23 §6.7.1 paragraph 9,
    /// p. 98; PDF p. 111), as PR #562 reads the other type attributes there,
    /// so it reaches the function that type is or points to (a typedef
    /// name's) and never the function a declarator derives from it. Where
    /// the type has none, each compiler says so once for the list: Clang's
    /// "'`ms_abi`' only applies to function types; type here is 'int'" at
    /// the attribute and GCC's "'`ms_abi`' attribute only applies to
    /// function types" at the declaration, and the declared function stays
    /// plain.
    /// Clang: `processTypeAttrs` in `clang/lib/Sema/SemaType.cpp`; GCC:
    /// `handle_cconv_attribute` in `gcc/config/i386/i386-options.cc`.
    pub(super) fn specifier_type_convention(
        &mut self,
        ty: TypeId,
        specifier: &AttributeSpecifier<'tu>,
    ) -> TypeId {
        if specifier.syntax != AttributeSyntax::Standard
            || specifier.position != AttributePosition::AfterSpecifier
        {
            return ty;
        }
        let written = self.specifier_convention(specifier);
        let Some((name, at, _)) = written.named else {
            return ty;
        };
        // Clang's `device_kernel` there is its "cannot be applied to types"
        // error, and the declared function's all the same
        // (`Self::chain_convention`).
        if matches!(written.convention, Some((Convention::DeviceKernel, _)))
            && self.context.configuration.compiler_identity() != CompilerIdentity::Gcc
        {
            return ty;
        }
        if self.type_reaches_function(ty) {
            return self.with_written_convention(ty, written);
        }
        // Clang names the type without its qualifiers (`const int [[...]]`
        // says 'int'); GCC places the warning at a tag's name
        // (`struct s [[gnu::ms_abi]] *f(int)`).
        let site = self.attributes.gcc_site;
        self.attributes.gcc_site = self.attributes.gcc_tag_site.or(site);
        self.convention_object_warning(name, ty.unqualified(), at);
        self.attributes.gcc_site = site;
        ty
    }

    /// Whether a convention written for the type `ty` reaches a function:
    /// for Clang through its pointers and arrays, for GCC `ty` itself or one
    /// pointer deep.
    fn type_reaches_function(&self, ty: TypeId) -> bool {
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            self.function_within_one_pointer(ty)
        } else {
            self.function_reachable(ty)
        }
    }

    /// Whether the type `spec` gives may reach a function for a convention
    /// after it ([`Self::specifier_type_convention`]): a typedef name's
    /// type that does, or `typeof`, which the syntax does not tell.
    pub(super) fn specifier_type_reaches_function(
        &self,
        spec: crate::translation_phases::parsing::declaration_syntax::DeclarationSpecifiers<'tu>,
    ) -> bool {
        use crate::translation_phases::parsing::declaration_syntax::TypeSpecifiers;
        match spec.type_specifiers {
            | TypeSpecifiers::TypedefName(name) => self
                .lookup(super::Namespace::Ordinary, name.name)
                .is_some_and(|entry| self.type_reaches_function(self.bindings[entry.binding].ty)),
            | TypeSpecifiers::Extended(_) => true,
            | _ => false,
        }
    }

    /// Whether `ty` is a function type or a pointer to one.
    fn function_within_one_pointer(&self, ty: TypeId) -> bool {
        match self.types.nodes[ty.index] {
            | TypeKind::Function { .. } => true,
            | TypeKind::Pointer(next) =>
                matches!(self.types.nodes[next.index], TypeKind::Function { .. }),
            | _ => false,
        }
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
        if written.no_caller_saved {
            abi = abi.with_no_caller_saved();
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
        if declaration.declarator.is_some() {
            self.convention_on_object(ty, written);
        }
        // GCC applies a type attribute among the specifiers to the declared
        // function or to the function one pointer points to; deeper, it
        // ignores it ("only applies to function types").
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
            && !self.function_within_one_pointer(ty)
        {
            written.convention = None;
            written.regparm = None;
        }
        let mut entity_keyword = WrittenConvention::default();
        if let Some(declarator) = declaration.declarator {
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Attributes(attribute)
                        if attribute.position == AttributePosition::AfterDeclarator =>
                    {
                        let after = self.specifier_convention(attribute);
                        self.convention_on_object(ty, after);
                        written = written.merge(after);
                    },
                    // A keyword or attribute in the declarator itself
                    // applied as the declarator was typed; it is still
                    // written for the declared entity.
                    | DirectDeclarator::MsModifier(keyword, source) =>
                        entity_keyword =
                            entity_keyword.merge(self.keyword_convention(keyword, source)),
                    | DirectDeclarator::Attributes(attribute) => {
                        let after_name = self.specifier_convention(attribute);
                        self.convention_on_object(ty, after_name);
                        entity_keyword = entity_keyword.merge(after_name);
                    },
                    | _ => {},
                }
            }
        }
        let mut ty = self.with_written_convention(ty, written);
        // Clang gives a `device_kernel` among a function's specifiers to the
        // function its result points to as well, where the declarator writes
        // that function (`int (*f(void))(int)`), not through a typedef name.
        if matches!(written.convention, Some((Convention::DeviceKernel, _)))
            && declaration.declarator.is_some_and(|declarator| {
                declarator
                    .kind
                    .iter()
                    .any(|direct| matches!(direct, DirectDeclarator::Parenthesized(_)))
            })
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
        self.no_caller_saved_spelling = written.no_caller_saved_spelling;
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

    /// What the attribute lists after a pointer declarator's `*` write
    /// for the function the pointer points to: as among the specifiers,
    /// but Clang takes a GNU-spelled `device_kernel` there for the
    /// declaration's alone ([`Self::declarator_convention`]).
    pub(super) fn pointer_level_convention(
        &self,
        chain: Option<&'tu SpecifierExtension<'tu>>,
    ) -> WrittenConvention {
        let mut written = WrittenConvention::default();
        let mut current = chain;
        let mut items = ArenaVec::new_in(self.scratch);
        while let Some(item) = current {
            items.push(item);
            current = item.next;
        }
        for item in items.iter().rev() {
            if let SpecifierExtensionKind::Attributes(attribute) = item.kind {
                written = written.merge(self.declarator_convention(attribute));
            }
        }
        written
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
                // A standard list after a type specifier is that type's
                // (`Self::specifier_type_convention`), but for Clang's
                // `device_kernel`, which it gives the declared function after
                // its error.
                | SpecifierExtensionKind::Attributes(attribute)
                    if attribute.syntax == AttributeSyntax::Standard
                        && attribute.position == AttributePosition::AfterSpecifier =>
                {
                    // (but not after a typedef name of a function, whose own
                    // type it would be)
                    if self.context.configuration.compiler_identity() != CompilerIdentity::Gcc
                        && !self.attributes.specifier_function
                        && self.writes_device_kernel(attribute)
                    {
                        written = written.merge(WrittenConvention {
                            convention: Some((Convention::DeviceKernel, false)),
                            first_wins: true,
                            source: Some(attribute.source_vectors),
                            ..WrittenConvention::default()
                        });
                    }
                },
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
            return Some(self.gcc_old_style_convention(old, new));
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
            // Clang checks the convention a declaration without a prototype
            // takes as one it writes (`Self::unprototyped_convention`).
            if !prototype
                && parameters.is_empty()
                && !self.functions.old_style_definition
                && matches!(
                    old_abi.convention(),
                    Convention::Vectorcall
                        | Convention::Regcall
                        | Convention::Swiftcall
                        | Convention::Swiftasynccall
                        | Convention::DeviceKernel
                )
            {
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "function with no prototype cannot use the {} calling convention",
                    old_abi.convention().name()
                );
                self.convention_error(text, name.source_vectors);
            }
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
        if old_abi.no_caller_saved() != new_abi.no_caller_saved() {
            if new_abi.no_caller_saved() {
                let spelled = self
                    .no_caller_saved_spelling
                    .unwrap_or("no_caller_saved_registers");
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "function declared with '{spelled}' attribute was previously declared without \
                     the '{spelled}' attribute"
                );
                self.redeclaration_error(name, text, first);
                return None;
            }
            abi = abi.with_no_caller_saved();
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
    /// Under GCC's identity, the type `new` of a redeclaration of a function
    /// of type `old`: a definition with an identifier list that writes no
    /// calling convention takes the earlier declaration's (GCC 14 accepts
    /// `__attribute__((ms_abi)) int f(); int f(a) int a; {}` and `int
    /// __attribute__((ms_abi)) f(int);` before it), where any other
    /// redeclaration, a prototyped definition among them, keeps its own and
    /// conflicts. One whose type has a convention keeps it, and conflicts
    /// with an earlier declaration without it (`Self::knr_keeps_prototype`).
    /// GCC: `store_parm_decls_oldstyle` and `duplicate_decls` in
    /// `gcc/c/c-decl.cc`.
    fn gcc_old_style_convention(&mut self, old: TypeId, new: TypeId) -> TypeId {
        if !self.functions.old_style_definition {
            return new;
        }
        let (
            TypeKind::Function { abi: old_abi, .. },
            TypeKind::Function {
                result,
                parameters,
                prototype,
                variadic,
                abi,
            },
        ) = (self.types.nodes[old.index], self.types.nodes[new.index])
        else {
            return new;
        };
        // Whether the definition writes a convention is its type's: one the
        // target ignores (`sysv_abi` on Linux) writes nothing GCC keeps.
        if abi == old_abi || !abi.is_default() {
            return new;
        }
        self.types
            .intern(TypeKind::Function {
                result,
                parameters,
                prototype,
                variadic,
                abi: old_abi,
            })
            .qualified(new.qualifiers)
    }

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
        // Clang says a `regparm(0)` declaration was declared without one.
        let text = match old.filter(|&count| count != 0) {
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
        self.redeclaration_error(name, text, first_binding);
    }

    /// Clang's error `text` about the redeclaration `name` of the function
    /// first declared as `first_binding`, at the redeclaration's name, with
    /// "previous declaration is here".
    fn redeclaration_error(&mut self, name: Identifier, text: &str, first_binding: usize) {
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

/// The name of a calling convention attribute as Clang and GCC print it
/// (`pcs` for `pcs("aapcs")`), if `name` is one.
fn convention_spelling(name: &str) -> Option<&'static str> {
    const NAMES: [&str; 25] = [
        "cdecl",
        "stdcall",
        "fastcall",
        "thiscall",
        "vectorcall",
        "pascal",
        "regparm",
        "ms_abi",
        "sysv_abi",
        "regcall",
        "preserve_most",
        "preserve_all",
        "preserve_none",
        "swiftcall",
        "swiftasynccall",
        "intel_ocl_bicc",
        "pcs",
        "aarch64_vector_pcs",
        "aarch64_sve_pcs",
        "riscv_vector_cc",
        "riscv_vls_cc",
        "m68k_rtd",
        "device_kernel",
        "no_callee_saved_registers",
        "no_caller_saved_registers",
    ];
    NAMES
        .into_iter()
        .find(|candidate| *candidate == name.trim_matches('_'))
}

/// The argument of a `regparm` attribute.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RegparmArgument {
    /// None was written.
    Missing,
    /// An integer, which may be out of range.
    Count(i64),
    /// Something bcc does not evaluate here.
    Other,
}

/// A derivation a declarator adds to its type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Derivation {
    Pointer,
    Array,
    Function,
}

/// The derivations `declarator` adds, the one nearest its name first.
fn declarator_derivations(
    declarator: crate::translation_phases::parsing::declaration_syntax::Declarator<'_>,
    out: &mut ArenaVec<'_, Derivation>,
) {
    for direct in declarator.kind.as_slice() {
        match *direct {
            | DirectDeclarator::Parenthesized(inner) =>
                declarator_derivations(inner.declarator, out),
            | DirectDeclarator::KAndRStyleFunction { .. } | DirectDeclarator::Function { .. } =>
                out.push(Derivation::Function),
            | DirectDeclarator::Array { .. } => out.push(Derivation::Array),
            | _ => {},
        }
    }
    for _ in declarator.pointer.levels.as_slice() {
        out.push(Derivation::Pointer);
    }
}

/// Whether `declarator` writes a function derivation anywhere.
fn declarator_writes_function(
    declarator: crate::translation_phases::parsing::declaration_syntax::Declarator<'_>,
) -> bool {
    declarator
        .kind
        .as_slice()
        .iter()
        .any(|direct| match *direct {
            | DirectDeclarator::Parenthesized(inner) =>
                declarator_writes_function(inner.declarator),
            | DirectDeclarator::KAndRStyleFunction { .. } | DirectDeclarator::Function { .. } =>
                true,
            | _ => false,
        })
}
