//! Phase-7 attribute pass. Each attribute specifier is checked once by name
//! (`catalog.rs`): unknown names warn as Clang's `-Wunknown-attributes`,
//! conventions are checked against the target, dropped meanings warn and
//! unimplementable ones become retained capability refusals. Declarations
//! then apply the attributes that describe their entity (`entities.rs`):
//! weak, alias, section, used, visibility, code alignment, constructors,
//! destructors and cleanup functions, with Clang's applicability
//! diagnostics. Translation-unit completion resolves aliases and registers
//! constructor and destructor definitions; `cleanup` opens a control region
//! after its variable's initializer. Representation attributes (`packed`,
//! `aligned`, `mode`) stay with type construction in `layout.rs`.
//!
//! For `static int n __attribute__((cleanup(drop))) = 1;` in a block, the
//! name pass accepts `cleanup`; the declaration pass reports that `cleanup`
//! only applies to automatic variables and ignores it. For an automatic
//! `int n`, it resolves `drop`, checks that it takes one parameter that
//! `&n` converts to, and opens the cleanup region once `= 1` is analyzed.
//!
//! Read [`Analyzer::check_attribute_list`] and
//! [`Analyzer::declaration_attributes`] first, then `entities.rs`.
//!
//! - `written.rs` splits a specifier into attribute entries;
//! - `catalog.rs` gives every known name its rule;
//! - `entities.rs` applies entity attributes and finalizes them;
//! - `availability.rs` reports uses of `deprecated` and `unavailable`
//!   declarations;
//! - `discard.rs` reports discarded calls to `nodiscard` and
//!   `warn_unused_result` functions;
//! - `alloc_size.rs` keeps GNU `alloc_size` and records the calls it sizes;
//! - `nonnull.rs` keeps GNU `nonnull` as GCC and Clang read it, and checks the
//!   arguments of calls against it;
//! - `function_target.rs` reads x86 `target` as GCC and Clang do;
//! - `target_versions.rs` reads Clang's `target` multiversioning;
//! - `jumps.rs` forbids jumps into cleanup scopes and indirect jumps across
//!   them;
//! - `layout.rs` retains packing, alignment and scalar machine modes;
//! - `storage_order.rs` applies GCC's `scalar_storage_order` under its
//!   identity;
//! - `hardbool.rs` makes GCC's `hardbool` types under its identity;
//! - `transparent.rs` makes qualifying unions transparent.
//! - `mangling.rs` gives overloads their stable semantic Itanium identities;
//! - `abi_names.rs` assigns emitted names at first reachable use;
//! - `msvc_mangling.rs` implements Microsoft C overload names;
//! - `written_types.rs` retains Microsoft written function-type metadata;
//! - `abi_types.rs` compares substitution types without storage alignment.
//!
//! C99: §6.7, p. 97; PDF p. 109 (declarations, extended by GNU attributes);
//! §6.2.2p2, p. 30; PDF p. 42 (linked declarations share one entity).
//! C23: §6.7.13.2p1-3, pp. 142-143; PDF pp. 155-156.
//! GNU extension: GCC manual, "Attribute Syntax".
//! <https://gcc.gnu.org/onlinedocs/gcc/Attribute-Syntax.html>

mod abi_names;
mod abi_types;
mod alloc_size;
mod availability;
mod call_diagnostics;
mod catalog;
mod copy;
mod counted_by;
mod discard;
mod dll;
mod entities;
mod formats;
mod function_target;
mod functions;
mod hardbool;
mod jumps;
mod layout;
mod machine_entry;
mod mangling;
mod msvc_mangling;
mod nonnull;
mod optimize;
mod overloads;
mod predicates;
mod storage_order;
mod strub;
mod target_clones;
mod target_versions;
mod transparent;
mod weak_pragmas;
mod written;
mod written_types;

pub(super) use availability::{
    AvailabilityWork,
    Level as AvailabilityLevel,
};
pub(super) use catalog::{
    Rule as CatalogRule,
    UnsupportedConvention,
    clang_knows_written,
    convention_in_type,
    rule as catalog_rule,
    unsupported_convention,
};
pub(crate) use catalog::{
    clang_attribute_version,
    gcc_attribute_version,
};
pub(super) use entities::{
    AttributeState,
    FormatHolder,
    Subject,
};
pub(super) use function_target::TargetReplay;
pub(super) use target_versions::VersionBinding;
pub(crate) use written::AttributeGroups;
pub(super) use written::{
    FallthroughForm,
    MustTailForm,
    fallthrough_form,
    known_names,
    musttail_form,
    written as written_attributes,
};

use super::{
    Analyzer,
    AttributeSpecifier,
    Declarator,
    DirectDeclarator,
    SemanticErrorKind,
    SpecifierExtension,
    SpecifierExtensionKind,
    TypeName,
    facts::{
        AttributeRefusal,
        UnsupportedAttribute,
    },
};
use crate::{
    target::Target,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributePosition,
            AttributeSyntax,
        },
        preprocessing::{
            KeywordTokenType,
            OperatorTokenType,
            Token,
            TokenType,
        },
    },
    util::bump::ArenaVec,
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Checks every attribute name of `specifier` once, wherever it appears:
    /// declarations, type names, pointers, members, tags and statements.
    /// GNU extension: GCC manual, "Attribute Syntax".
    pub(super) fn check_attribute_list(&mut self, specifier: &'tu AttributeSpecifier<'tu>) {
        if specifier.recovered
            || self
                .attributes
                .checked
                .insert(std::ptr::from_ref(specifier).addr(), ())
                .is_some()
        {
            return;
        }
        self.type_position_verdict(specifier);
        let windows = matches!(
            self.context.configuration.target(),
            Target::WindowsGnu | Target::WindowsMsvc
        );
        for attribute in self.written_attributes(specifier) {
            self.note_marking_attribute(specifier, attribute.name);
            if self.device_kernel_in_type_name(specifier, attribute) {
                continue;
            }
            // A type name declares no entity for `entities.rs` to check.
            if self
                .attributes
                .type_name_lists
                .contains_key(&std::ptr::from_ref(specifier).addr())
            {
                self.check_strub(None, specifier, attribute);
            }
            if !self.gcc_identity() && self.clang_unsupported_convention(specifier, attribute) {
                continue;
            }
            let Some(rule) = catalog::rule(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
                self.context.configuration,
            ) else {
                // GCC's identity knows `scalar_storage_order`, which
                // Clang's catalog lacks (`storage_order.rs`).
                if self.is_storage_order(specifier.syntax, attribute) {
                    self.check_storage_order(attribute);
                    continue;
                }
                // GCC's identity knows `hardbool` too, which type
                // construction applies and checks (`hardbool.rs`).
                if self.is_hardbool(specifier.syntax, attribute) {
                    continue;
                }
                if self.unknown_to_clang(specifier, attribute) {
                    continue;
                }
                let spelling = match attribute.namespace {
                    | Some(namespace) => crate::diagnostics::format_in!(
                        self.scratch,
                        "{namespace}::{}",
                        attribute.name
                    ),
                    | None => attribute.name,
                };
                // Clang reports every unknown `__declspec` name, wrapped
                // GNU spellings included, as unsupported in that spelling.
                // GCC 14 words every attribute it leaves on a statement by
                // its name alone (`c_warn_unused_attributes` in
                // `c-parser.cc`), in the group of the unknown ones.
                let kind = if specifier.syntax == AttributeSyntax::Msvc {
                    SemanticErrorKind::UnsupportedDeclspec
                } else if self.attributes.on_statement.is_some() && self.gcc_identity() {
                    SemanticErrorKind::UnknownStatementAttribute
                } else {
                    SemanticErrorKind::UnknownAttribute
                };
                let name = self.context.string_cache.intern(spelling);
                // Clang points at where the attribute begins, its namespace
                // if it has one (`Sema::DiagnoseUnknownAttribute`). GCC
                // reports one on a statement at the first token on the
                // line where the statement begins (`input_location` there).
                let at = if kind == SemanticErrorKind::UnknownAttribute && !self.gcc_identity() {
                    self.attribute_extent(specifier, attribute)
                } else if kind == SemanticErrorKind::UnknownAttribute {
                    self.gcc_declaration_report(kind, attribute.source, name);
                    continue;
                } else if kind == SemanticErrorKind::UnknownStatementAttribute
                    && let Some(statement) = self.attributes.on_statement
                {
                    // That place may come before the function's name; GCC
                    // still names the function, and reports it in the order
                    // it reads the statement.
                    let at = self.context.first_token_on_line(statement);
                    self.gcc_anchored_report(kind, at, name, statement, true);
                    continue;
                } else {
                    attribute.source
                };
                self.error(kind, at, Some(name), None);
                continue;
            };
            if attribute.name == "regparm" && !self.context.configuration.target().is_wasm() {
                self.check_regparm(attribute);
            }
            // What the identity's compiler does with a convention on this
            // target, measured from its code (`catalog::applied_convention`):
            // one it does not apply leaves the target's own, and one it
            // applies, which bcc implements only as the target's own, is
            // refused by name. GCC's identity off Linux keeps the catalog's
            // rule, unmeasured.
            let rule = match rule {
                | catalog::Rule::Convention(convention) => match catalog::applied_convention(
                    specifier.syntax,
                    attribute.namespace,
                    attribute.name,
                    self.context.configuration.target(),
                    self.gcc_identity(),
                ) {
                    | Some(false)
                        if matches!(
                            convention,
                            catalog::Convention::Other
                                | catalog::Convention::Microsoft
                                | catalog::Convention::SystemV
                        ) =>
                        catalog::Rule::Convention(catalog::Convention::Default),
                    | Some(true)
                        if matches!(
                            convention,
                            catalog::Convention::Default
                                | catalog::Convention::X86
                                | catalog::Convention::Pascal
                        ) =>
                        catalog::Rule::Convention(catalog::Convention::Other),
                    | _ => rule,
                },
                | rule => rule,
            };
            if let catalog::Rule::Convention(convention) = rule {
                use super::CallingConvention as C;
                let resolved = match convention {
                    | catalog::Convention::Microsoft if !windows => C::Unsupported,
                    | catalog::Convention::SystemV if windows => C::Unsupported,
                    | catalog::Convention::Other => C::Unsupported,
                    | _ if windows => C::Microsoft,
                    | _ => C::SystemV,
                };
                self.retain_convention(resolved, specifier.source_vectors);
            }
            let refusal = match rule {
                | catalog::Rule::CallDiagnostic => {
                    self.check_call_diagnostic(specifier, attribute);
                    None
                },
                | catalog::Rule::Convention(convention) => match convention {
                    // GCC knows `cdecl` and ignores it on x86-64 outside
                    // Windows, with its warning.
                    | catalog::Convention::Default
                        if self.gcc_identity()
                            && !windows
                            && attribute.name == "cdecl"
                            && !self.convention_warning_withheld()
                            && !self.after_gcc_ms_abi(attribute.source) =>
                    {
                        let name = self.context.string_cache.intern(attribute.name);
                        self.gcc_declaration_report(
                            SemanticErrorKind::IgnoredConvention,
                            attribute.source,
                            name,
                        );
                        None
                    },
                    | catalog::Convention::Default => None,
                    | catalog::Convention::X86 | catalog::Convention::Pascal => {
                        // Clang's identities warn from Clang's own table
                        // (`Self::clang_unsupported_convention`).
                        if self.gcc_identity()
                            && (!windows || convention == catalog::Convention::Pascal)
                            && !self.convention_warning_withheld()
                            && !self.after_gcc_ms_abi(attribute.source)
                        {
                            let name = self.context.string_cache.intern(attribute.name);
                            self.gcc_declaration_report(
                                SemanticErrorKind::IgnoredConvention,
                                attribute.source,
                                name,
                            );
                        }
                        None
                    },
                    | catalog::Convention::Microsoft =>
                        (!windows).then_some(UnsupportedAttribute::CallingConvention),
                    | catalog::Convention::SystemV =>
                        windows.then_some(UnsupportedAttribute::CallingConvention),
                    | catalog::Convention::Other => Some(UnsupportedAttribute::CallingConvention),
                },
                // GCC implements `target_version` on AArch64 and RISC-V
                // only and ignores it on bcc's targets with its warning;
                // Clang does not know it there (`catalog::rule`).
                // GNU extension: GCC manual, "Common Function Attributes",
                // `target_version`.
                | catalog::Rule::Unsupported(UnsupportedAttribute::Multiversioning)
                    if attribute.name == "target_version" && self.gcc_identity() =>
                {
                    self.gcc_target_version(attribute);
                    None
                },
                | catalog::Rule::Unsupported(capability) => Some(capability),
                | catalog::Rule::Naked if !self.gcc_identity() => Some(UnsupportedAttribute::Naked),
                | catalog::Rule::Copy => {
                    self.note_copy(specifier, attribute);
                    None
                },
                | catalog::Rule::Ignored => {
                    let name = self.context.string_cache.intern(attribute.name);
                    self.error(
                        SemanticErrorKind::IgnoredAttribute,
                        attribute.source,
                        Some(name),
                        None,
                    );
                    None
                },
                | _ => None,
            };
            if let Some(capability) = refusal {
                self.refuse(capability, specifier.source_vectors);
            }
        }
    }

    /// Where `attribute` of `specifier` is written, from its namespace
    /// through its name, and for a GNU or `__declspec` list through its
    /// arguments' closing parenthesis, as Clang ranges an attribute in its
    /// diagnostics (`ParsedAttr::getRange`).
    fn attribute_extent(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: written::WrittenAttribute<'_>,
    ) -> SourceVectors {
        let mut extent = Some(attribute.scope_source);
        // Clang ranges a GNU attribute through its arguments, a standard one
        // through its name.
        let last = match attribute.arguments {
            | Some(arguments) if specifier.syntax != AttributeSyntax::Standard =>
                specifier.tokens.get(attribute.index + 2 + arguments.len()),
            | _ => specifier.tokens.get(attribute.index),
        };
        for token in specifier
            .tokens
            .get(attribute.index)
            .into_iter()
            .chain(last)
        {
            self.context.merge_into(&mut extent, token.source_vectors);
        }
        extent.unwrap_or(attribute.source)
    }

    /// The entries of `specifier`, with names copied to semantic scratch so
    /// diagnostics can be reported while visiting them.
    fn written_attributes(
        &self,
        specifier: &AttributeSpecifier<'tu>,
    ) -> ArenaVec<'s, written::WrittenAttribute<'s>> {
        self.copy_written_attributes(specifier, |_| true, false)
    }

    /// The entries of `specifier` named one of `names`, copied as
    /// [`Self::written_attributes`] copies them. A pass that reads only a
    /// few attributes copies only those: the declarations of system
    /// headers carry several attributes each, which every such pass would
    /// otherwise copy again.
    fn written_attributes_named(
        &self,
        specifier: &AttributeSpecifier<'tu>,
        names: &[&str],
    ) -> ArenaVec<'s, written::WrittenAttribute<'s>> {
        self.copy_written_attributes(specifier, |name| names.contains(&name), false)
    }

    /// The entries of `specifier` whose name `wanted` accepts, their names
    /// copied to semantic scratch. Their arguments stay the specifier's
    /// own tokens, which live as long as the syntax tree: an attribute
    /// nested in another's arguments lies inside every enclosing list, so
    /// copying each list's arguments would copy the innermost tokens once
    /// per level.
    /// With `every`, the attributes a type position ignores
    /// (`written::written`) are copied too, for the pass that reports them.
    fn copy_written_attributes(
        &self,
        specifier: &AttributeSpecifier<'tu>,
        wanted: impl Fn(&str) -> bool,
        every: bool,
    ) -> ArenaVec<'s, written::WrittenAttribute<'s>> {
        let scratch = self.scratch;
        let tokens: &'tu [Token] = specifier.tokens;
        let mut list = ArenaVec::new_in(scratch);
        let attributes: &mut dyn Iterator<Item = written::WrittenAttribute<'_>> = if every {
            &mut written::every_written(specifier, self.context)
        } else {
            &mut written::written(specifier, self.context)
        };
        for attribute in attributes.filter(|attribute| wanted(attribute.name)) {
            list.push(written::WrittenAttribute {
                namespace:    attribute.namespace.map(|n| &*scratch.alloc_str(n)),
                name:         scratch.alloc_str(attribute.name),
                index:        attribute.index,
                // The arguments follow the name and its opening parenthesis.
                arguments:    attribute
                    .arguments
                    .map(|arguments| &tokens[attribute.index + 2..][..arguments.len()]),
                source:       attribute.source,
                scope_source: attribute.scope_source,
            });
        }
        list
    }

    /// Records the attribute lists `name` writes in its specifiers and its
    /// abstract declarator, but not in a parameter's declaration, which
    /// declares something (`AttributeState::type_name_lists`).
    pub(super) fn note_type_name_attributes(&mut self, name: &'tu TypeName<'tu>) {
        let mut chain = name.declaration_specifiers.extensions;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                _ = self
                    .attributes
                    .type_name_lists
                    .insert(std::ptr::from_ref(specifier).addr(), ());
            }
            chain = item.next;
        }
        let mut pending = name.declarator;
        while let Some(declarator) = pending.take() {
            for level in declarator.pointer.levels {
                let mut chain = level.attributes;
                while let Some(item) = chain {
                    if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                        _ = self
                            .attributes
                            .type_name_lists
                            .insert(std::ptr::from_ref(specifier).addr(), ());
                    }
                    chain = item.next;
                }
            }
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Attributes(specifier) => {
                        _ = self
                            .attributes
                            .type_name_lists
                            .insert(std::ptr::from_ref(specifier).addr(), ());
                    },
                    | DirectDeclarator::Parenthesized(inner) => pending = Some(inner.declarator),
                    | _ => {},
                }
            }
        }
    }

    /// Under Clang's rules, Clang's `device_kernel` in a type name: Clang
    /// takes it as a declaration's attribute, so where no declaration is,
    /// it warns that it ignored the attribute when parsing the type and
    /// compiles the type plain (whether bcc would apply it or not).
    /// Clang: `Parser::ParseTypeName` and `diag::warn_type_attribute_
    /// ignored_when_parsing_type` (`ProcessDeclAttributeList` with
    /// `DeclAttrsMode::IgnoreTypeAttrs`) in `clang/lib/Parse/ParseDecl.cpp`.
    fn device_kernel_in_type_name(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: written::WrittenAttribute<'_>,
    ) -> bool {
        if self.gcc_identity()
            || attribute.name != "device_kernel"
            || specifier.syntax == AttributeSyntax::Standard
            || !self
                .attributes
                .type_name_lists
                .contains_key(&std::ptr::from_ref(specifier).addr())
        {
            return false;
        }
        let name = self.context.string_cache.intern(attribute.name);
        self.error(
            SemanticErrorKind::IgnoredParsingType,
            attribute.source,
            Some(name),
            None,
        );
        true
    }

    /// Checks the attribute lists and MSVC modifiers of a specifier chain.
    pub(super) fn check_extension_chain(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        while let Some(item) = chain {
            match item.kind {
                // A standard list after a type specifier appertains to that
                // specifier's type (C23 §6.7.1 paragraph 9, p. 98; PDF
                // p. 111): of a convention on a type with no function for
                // it, each compiler says only that it applies to function
                // types (`Analyzer::specifier_type_convention`).
                | SpecifierExtensionKind::Attributes(specifier)
                    if self.attributes.in_specifiers
                        && specifier.syntax == AttributeSyntax::Standard
                        && specifier.position == AttributePosition::AfterSpecifier
                        && !self.attributes.specifier_function =>
                {
                    self.attributes.after_object = true;
                    self.check_after_specifier_list(specifier);
                    self.attributes.after_object = false;
                },
                | SpecifierExtensionKind::Attributes(specifier)
                    if self.attributes.in_specifiers
                        && specifier.syntax == AttributeSyntax::Standard
                        && specifier.position == AttributePosition::AfterSpecifier =>
                    self.check_after_specifier_list(specifier),
                | SpecifierExtensionKind::Attributes(specifier) =>
                    self.check_attribute_list(specifier),
                | SpecifierExtensionKind::MsModifier(keyword) =>
                    self.check_ms_modifier(keyword, item.source_vectors),
                | _ => {},
            }
            chain = item.next;
        }
    }

    /// Checks a standard list after a type specifier, which GCC reports at
    /// a tag's name where the specifier is a tag's (`struct s [[gnu::x]]`).
    fn check_after_specifier_list(&mut self, specifier: &'tu AttributeSpecifier<'tu>) {
        let site = self.attributes.gcc_site;
        self.attributes.gcc_site = self.attributes.gcc_tag_site.or(site);
        self.check_attribute_list(specifier);
        self.attributes.gcc_site = site;
    }

    /// Checks a declarator's own attribute lists, pointer-level lists and
    /// MSVC modifiers, excluding grouped children (visited on their own).
    /// Each compiler says of a convention after the name or the suffix of
    /// a declarator whose entity, of the specifiers' type `base`, has no
    /// function type for it only that it applies to function types
    /// (`Analyzer::convention_on_object`).
    pub(super) fn check_declarator_attributes(
        &mut self,
        declarator: Declarator<'tu>,
        base: super::TypeId,
    ) {
        if self.gcc_identity() {
            self.note_copy_type_lists(declarator);
        }
        for level in declarator.pointer.levels {
            self.check_extension_chain(level.attributes);
        }
        for direct in declarator.kind {
            match *direct {
                | DirectDeclarator::Attributes(specifier) => {
                    self.attributes.after_object =
                        !self.declarator_reaches_function(declarator, base);
                    self.check_attribute_list(specifier);
                    self.attributes.after_object = false;
                },
                | DirectDeclarator::MsModifier(keyword, source) =>
                    self.check_ms_modifier(keyword, source),
                | _ => {},
            }
        }
    }

    /// Under Clang's rules, Clang's verdict on a calling convention it knows
    /// in this spelling but the target does not support
    /// (`catalog::unsupported_convention`): a `-Wignored-attributes`
    /// warning, after which the attribute goes on to its rule, or an error,
    /// which is all Clang says of it (whether to skip the attribute).
    /// Clang: `Sema::CheckCallingConvAttr` in
    /// `clang/lib/Sema/SemaDeclAttr.cpp`.
    fn clang_unsupported_convention(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: written::WrittenAttribute<'_>,
    ) -> bool {
        // `device_kernel` applies to functions alone, which its entity
        // check knows (`Analyzer::entity_attribute_list`).
        if attribute.name == "device_kernel"
            || !clang_knows_written(specifier.syntax, attribute.namespace, attribute.name)
        {
            return false;
        }
        let Some(verdict) =
            unsupported_convention(attribute.name, self.context.configuration.target())
        else {
            return false;
        };
        let spelled = match attribute.namespace {
            | Some(namespace) =>
                crate::diagnostics::format_in!(self.scratch, "{namespace}::{}", attribute.name),
            | None => attribute.name,
        };
        // Clang points at the attribute with a caret alone
        // (`clang_names_no_range`), and notes the macro it came from.
        let at = crate::translation_phases::Context::first_token_vector(attribute.scope_source);
        match verdict {
            | UnsupportedConvention::Warning => {
                if (specifier.syntax != AttributeSyntax::Gnu && !self.attributes.after_object)
                    || !self.convention_warning_withheld()
                {
                    let name = self.context.string_cache.intern(spelled);
                    self.error(SemanticErrorKind::IgnoredConvention, at, Some(name), None);
                }
                // In a type position Clang says no more of a convention bcc's
                // catalog leaves unknown (`riscv_vector_cc` on x86-64);
                // elsewhere it also gives its unknown-attribute warning. A
                // GNU spelling in a type name is such a type position; among
                // a declaration's specifiers Clang warns of it as unknown
                // twice, for the declaration and for the function type a
                // declarator writes.
                let unknown = catalog::rule(
                    specifier.syntax,
                    attribute.namespace,
                    attribute.name,
                    self.context.configuration,
                )
                .is_none();
                if specifier.syntax == AttributeSyntax::Standard {
                    return unknown && specifier.position != AttributePosition::Entity;
                }
                if !unknown {
                    return false;
                }
                if self
                    .attributes
                    .type_name_lists
                    .contains_key(&std::ptr::from_ref(specifier).addr())
                {
                    return true;
                }
                // Clang reads it once for the declaration and once more for
                // a function type a declarator writes.
                if self.attributes.in_specifiers && !self.attributes.no_function_declarator {
                    let name = self.context.string_cache.intern(spelled);
                    let at = self.attribute_extent(specifier, attribute);
                    self.error(SemanticErrorKind::UnknownAttribute, at, Some(name), None);
                }
                false
            },
            // After a type specifier with no function type for it, Clang
            // says only that the convention applies to function types
            // (`Analyzer::specifier_type_convention`).
            | UnsupportedConvention::Error if self.attributes.after_object => true,
            // Clang refuses an unsupported convention only where it lands on
            // a function type
            // (`Analyzer::with_written_convention`); on an object it says
            // only that the convention applies to function types.
            // (Among a tag's own GNU lists, which no function type follows,
            // Clang refuses it there.)
            | UnsupportedConvention::Error => {
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "'{spelled}' calling convention is not supported for this target"
                );
                if self.attributes.tag_lists && specifier.syntax == AttributeSyntax::Gnu {
                    self.target_refusal(text, at);
                } else {
                    let text = self.context.string_cache.intern(text);
                    self.deferred_refusals.push((at, text));
                }
                true
            },
            // Among a tag's own GNU lists Clang does not check `regparm`.
            | UnsupportedConvention::InvalidPlatform
                if self.attributes.tag_lists && specifier.syntax == AttributeSyntax::Gnu =>
                true,
            // `regparm`'s refusal is the declaration's, wherever it lands.
            | UnsupportedConvention::InvalidPlatform => {
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "'{}' is not valid on this platform",
                    attribute.name
                );
                self.target_refusal(text, at);
                true
            },
        }
    }

    /// Under Clang's rules, what an attribute bcc knows but Clang does not
    /// still asks before its unknown-attribute warning (whether to skip
    /// that warning):
    /// - Clang reads GNU `target_version`'s argument as a string literal and
    ///   rejects any other, saying nothing more.
    /// - GCC's `no_callee_saved_registers` changes which registers a call
    ///   preserves: Clang ignores it, and a caller compiled so keeps values in
    ///   registers a GCC-compiled callee does not preserve. In a spelling GCC
    ///   applies (`__attribute__`, `[[gnu::]]`; it ignores `[[clang::]]`,
    ///   `catalog::gcc_applies_convention`) bcc warns as Clang does and refuses
    ///   the function by name when it generates code, as an attribute needed
    ///   for a correct call is honored or refused, never dropped.
    ///
    /// Clang: `Parser::ParseAttributeArgsCommon` in
    /// `clang/lib/Parse/ParseDecl.cpp`.
    /// GNU extension: GCC manual, "x86 Function Attributes",
    /// `no_callee_saved_registers`.
    fn unknown_to_clang(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: written::WrittenAttribute<'_>,
    ) -> bool {
        if self.gcc_identity() {
            return false;
        }
        if attribute.name == "target_version"
            && specifier.syntax == AttributeSyntax::Gnu
            && let Some(arguments) = attribute.arguments
            && let Some(first) = arguments.first()
            && !string_literal_argument(arguments)
        {
            // Clang points at the argument with a caret alone.
            let at = self.context.retain_source_start(first.source_vectors);
            self.target_refusal(
                "expected string literal as argument of 'target_version' attribute",
                at,
            );
            return true;
        }
        if attribute.name == "no_callee_saved_registers"
            && specifier.syntax != AttributeSyntax::Msvc
            && catalog::gcc_applies_convention(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
            )
        {
            self.refuse(
                UnsupportedAttribute::CallingConvention,
                specifier.source_vectors,
            );
        }
        false
    }

    /// GCC's `target_version` under its identity: GCC implements it on
    /// 64-bit Arm and RISC-V only and ignores it on bcc's targets with its
    /// warning, after checking its one argument: another number of them,
    /// or an identifier nothing declares, is GCC's error.
    /// GNU extension: GCC manual, "Common Function Attributes",
    /// `target_version`.
    fn gcc_target_version(&mut self, attribute: written::WrittenAttribute<'_>) {
        if attribute.argument_count(self.context) != 1 {
            self.target_refusal(
                "wrong number of arguments specified for 'target_version' attribute",
                attribute.source,
            );
            return;
        }
        if let Some(&[token]) = attribute.arguments
            && matches!(token.kind, TokenType::Identifier)
            && self
                .lookup(super::scopes::Namespace::Ordinary, token.contents)
                .is_none()
        {
            self.error(
                SemanticErrorKind::UndeclaredOutsideFunction,
                token.source_vectors,
                Some(token.contents),
                None,
            );
        }
        self.target_warning(
            crate::configuration::DiagnosticGroup::GccAttributes,
            "'target_version' attribute is not supported on this machine",
            attribute.source,
        );
    }

    /// `__vectorcall` is not the x86-64 C convention; Clang leaves the other
    /// MSVC convention keywords at the default there.
    /// MSVC extension: Microsoft Learn, "Argument Passing and Naming
    /// Conventions". <https://learn.microsoft.com/en-us/cpp/cpp/argument-passing-and-naming-conventions>
    fn check_ms_modifier(&mut self, keyword: KeywordTokenType, source: SourceVectors) {
        use super::CallingConvention as C;
        // Clang warns of a convention keyword the target does not support,
        // in the keyword's spelling (`'__stdcall' calling convention is not
        // supported for this target` outside Windows), as of the attribute.
        let name = match keyword {
            | KeywordTokenType::Cdecl => Some("cdecl"),
            | KeywordTokenType::Stdcall => Some("stdcall"),
            | KeywordTokenType::Fastcall => Some("fastcall"),
            | KeywordTokenType::Thiscall => Some("thiscall"),
            | KeywordTokenType::Vectorcall => Some("vectorcall"),
            | KeywordTokenType::Pascal => Some("pascal"),
            | KeywordTokenType::Regcall => Some("regcall"),
            | _ => None,
        };
        if !self.gcc_identity()
            && let Some(name) = name
            && unsupported_convention(name, self.context.configuration.target())
                == Some(UnsupportedConvention::Warning)
            && !self.convention_warning_withheld()
        {
            let spelled = crate::diagnostics::format_in!(self.scratch, "__{name}");
            let spelled = self.context.string_cache.intern(spelled);
            let at = crate::translation_phases::Context::first_token_vector(source);
            self.error(
                SemanticErrorKind::IgnoredConvention,
                at,
                Some(spelled),
                None,
            );
        }
        // Clang applies a keyword where its code says so, measured in that
        // spelling (`catalog::keyword_applied`: `__regcall` on x86-64, not on
        // WebAssembly); GCC knows none, and its identity refuses the two
        // that change code anywhere.
        let refused = if self.gcc_identity() {
            matches!(
                keyword,
                KeywordTokenType::Vectorcall | KeywordTokenType::Regcall
            )
        } else {
            name.is_some_and(|name| {
                catalog::keyword_applied(name, self.context.configuration.target())
            })
        };
        let convention = if refused {
            self.refuse(UnsupportedAttribute::CallingConvention, source);
            C::Unsupported
        } else if matches!(
            keyword,
            KeywordTokenType::Vectorcall | KeywordTokenType::Regcall
        ) {
            if matches!(
                self.context.configuration.target(),
                Target::WindowsGnu | Target::WindowsMsvc
            ) {
                C::Microsoft
            } else {
                C::SystemV
            }
        } else if matches!(
            keyword,
            KeywordTokenType::Cdecl
                | KeywordTokenType::Stdcall
                | KeywordTokenType::Fastcall
                | KeywordTokenType::Thiscall
                | KeywordTokenType::Pascal
        ) {
            if matches!(
                self.context.configuration.target(),
                Target::WindowsGnu | Target::WindowsMsvc
            ) {
                C::Microsoft
            } else {
                C::SystemV
            }
        } else {
            return;
        };
        self.retain_convention(convention, source);
    }

    /// GCC's report `kind` of an attribute written at `attribute` that it
    /// places at the declaration's first token
    /// ([`Self::gcc_declaration_site`]), in the function the attribute is
    /// in (a compound literal's type, a block-scope declaration), though
    /// that place may come before the function's name.
    fn gcc_declaration_report(
        &mut self,
        kind: SemanticErrorKind,
        attribute: SourceVectors,
        name: crate::util::string_cache::StringCacheId,
    ) {
        let at = self.gcc_declaration_site(attribute);
        self.gcc_anchored_report(kind, at, name, attribute, false);
    }

    /// GCC's report `kind`, placed at `at`, about an attribute in the
    /// function being compiled where `read` was read: named in that
    /// function, though `at` may come before the function's name, and with
    /// `reading_order`, ordered where `read` was read.
    fn gcc_anchored_report(
        &mut self,
        kind: SemanticErrorKind,
        at: SourceVectors,
        name: crate::util::string_cache::StringCacheId,
        read: SourceVectors,
        reading_order: bool,
    ) {
        let anchor = self.context.file_location(read);
        let outer = std::mem::replace(&mut self.function_anchor, anchor);
        let order = if reading_order && self.report_order == super::errors::ReportOrder::AtSite {
            super::errors::ReportOrder::ReadAt(read)
        } else {
            self.report_order
        };
        let outer_order = std::mem::replace(&mut self.report_order, order);
        self.error(kind, at, Some(name), None);
        self.report_order = outer_order;
        self.function_anchor = outer;
    }

    /// Each compiler's word on `regparm`'s argument on x86-64: Clang refuses
    /// a missing one and a count outside 0 to 6, and GCC warns of one above
    /// 6; either leaves the type alone
    /// (`Analyzer::regparm_count`).
    /// Clang: `Sema::CheckRegparmAttr` in `clang/lib/Sema/SemaDeclAttr.cpp`;
    /// GCC: `ix86_handle_cconv_attribute` in
    /// `gcc/config/i386/i386-options.cc`.
    fn check_regparm(&mut self, attribute: written::WrittenAttribute<'_>) {
        use super::conventions::RegparmArgument as A;
        let argument = self.regparm_argument(attribute.arguments);
        let maximum = i64::from(super::types::FunctionAbi::MAX_REGPARM);
        if self.gcc_identity() {
            if let A::Count(count) = argument
                && count > maximum
            {
                let at = self.gcc_declaration_site(attribute.source);
                self.attribute_warning(
                    crate::configuration::DiagnosticGroup::GccAttributes,
                    "argument to 'regparm' attribute larger than 6",
                    at,
                );
            }
            return;
        }
        let text = match argument {
            | A::Missing => "'regparm' attribute takes one argument",
            | A::Count(count) if !(0..=maximum).contains(&count) =>
                "'regparm' parameter must be between 0 and 6 inclusive",
            | _ => return,
        };
        let at = self.context.retain_source_start(attribute.scope_source);
        self.attribute_refusal(text, at);
    }

    /// Whether `specifier` writes Clang's `device_kernel`, whatever its
    /// position: in a type position Clang refuses it ("cannot be applied to
    /// types") and still gives it the declared function.
    pub(super) fn writes_device_kernel(&self, specifier: &AttributeSpecifier<'tu>) -> bool {
        written::every_written(specifier, self.context).any(|attribute| {
            attribute.name == "device_kernel" && matches!(attribute.namespace, None | Some("clang"))
        })
    }

    /// Whether a declaration's specifiers are checked, of which no
    /// declarator reaches a function type: each compiler then says of the
    /// convention only that it applies to function types
    /// (`Analyzer::convention_target_warnings_withheld`).
    const fn convention_warning_withheld(&self) -> bool {
        (self.attributes.objects_only && self.attributes.in_specifiers)
            || self.attributes.after_object
    }

    /// Under GCC's identity, where the first GNU-spelled `ms_abi` in the
    /// specifier chain `chain` stands, if one does.
    pub(super) fn gcc_ms_abi_order(
        &self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) -> Option<(u32, u32)> {
        if !self.gcc_identity() {
            return None;
        }
        let mut first: Option<(u32, u32)> = None;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                for attribute in self.written_attributes(specifier) {
                    if attribute.name == "ms_abi"
                        && matches!(
                            (specifier.syntax, attribute.namespace),
                            (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
                        )
                    {
                        let order = self.source_order(attribute.source);
                        first = Some(first.map_or(order, |first| first.min(order)));
                    }
                }
            }
            chain = item.next;
        }
        first
    }

    /// Whether GCC has made the function `ms_abi` before the attribute at
    /// `source`: it then says nothing of `cdecl` and the other x86-32
    /// conventions ("Do not warn when emulating the MS ABI").
    /// GCC: `ix86_handle_cconv_attribute` in
    /// `gcc/config/i386/i386-options.cc`.
    fn after_gcc_ms_abi(&self, source: SourceVectors) -> bool {
        self.attributes
            .gcc_ms_abi
            .is_some_and(|ms_abi| ms_abi < self.source_order(source))
    }

    /// Where `source` begins in its file, to put what one declaration
    /// writes in source order.
    fn source_order(&self, source: SourceVectors) -> (u32, u32) {
        let vector = self.context.file_vector(source);
        (vector.source_file_index, vector.index)
    }

    /// Where GCC reports an attribute it ignores or does not know on a
    /// declaration: the declaration's first token (`decl_attributes` in
    /// `attribs.cc` warns at the declaration), else the attribute itself.
    fn gcc_declaration_site(&self, attribute: SourceVectors) -> SourceVectors {
        self.attributes.gcc_site.map_or(
            attribute,
            crate::translation_phases::Context::first_token_vector,
        )
    }

    fn retain_convention(&mut self, convention: super::CallingConvention, source: SourceVectors) {
        if !self.tainted {
            self.attributes.conventions.push(super::ConventionFacts {
                convention,
                source,
                owner: self.functions.reference_function,
            });
        }
    }

    /// Retains an accepted attribute whose meaning code generation lacks.
    pub(super) fn refuse(&mut self, capability: UnsupportedAttribute, source: SourceVectors) {
        if !self.tainted {
            self.attributes.refusals.push(AttributeRefusal {
                capability,
                source,
                owner: self.functions.reference_function,
            });
        }
    }

    /// Two calling conventions on one function declaration, each
    /// compiler's error: Clang names each convention it does not ignore by
    /// what it means on the target (the target's own one as `cdecl`, which
    /// `regparm` leaves alone) and refuses every later one that differs
    /// from the first, at its attribute; GCC refuses `ms_abi` with
    /// `sysv_abi`, at the declaration. Measured from Clang 23 and GCC 14 on
    /// every pair of the 24 conventions.
    /// Clang: `Sema::CheckCallingConvAttr` and `diag::err_attributes_are_
    /// not_compatible` in `clang/lib/Sema/SemaType.cpp`.
    /// GNU extension: GCC manual, "x86 Function Attributes", `ms_abi`.
    /// Clang counts a Microsoft convention keyword (`__cdecl`) among the
    /// declaration's specifiers or in its declarator as it counts the
    /// attribute, in source order with them.
    fn check_convention_conflicts(
        &mut self,
        lists: &[&'tu AttributeSpecifier<'tu>],
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) {
        let target = self.context.configuration.target();
        let gcc = self.gcc_identity();
        let mut first: Option<&'static str> = None;
        let (mut microsoft, mut system_v) = (false, false);
        // Clang's conventions in source order: where each begins, what it
        // means on the target and where Clang reports it.
        let mut written = ArenaVec::new_in(self.scratch);
        if !gcc {
            let mut keywords = ArenaVec::new_in(self.scratch);
            let mut chain = specifiers;
            while let Some(item) = chain {
                if let SpecifierExtensionKind::MsModifier(keyword) = item.kind {
                    keywords.push((keyword, item.source_vectors));
                }
                chain = item.next;
            }
            for direct in declarator.map_or(&[][..], |declarator| declarator.kind.as_slice()) {
                if let DirectDeclarator::MsModifier(keyword, source) = *direct
                    && !self
                        .pointee_conventions
                        .contains(&std::ptr::from_ref(direct).addr())
                {
                    keywords.push((keyword, source));
                }
            }
            // A keyword after a `*` (which the parser keeps with its level).
            for level in
                declarator.map_or(&[][..], |declarator| declarator.pointer.levels.as_slice())
            {
                let mut chain = level.attributes;
                while let Some(item) = chain {
                    if let SpecifierExtensionKind::MsModifier(keyword) = item.kind {
                        keywords.push((keyword, item.source_vectors));
                    }
                    chain = item.next;
                }
            }
            for (keyword, source) in keywords {
                let name = match keyword {
                    | KeywordTokenType::Cdecl => "cdecl",
                    | KeywordTokenType::Stdcall => "stdcall",
                    | KeywordTokenType::Fastcall => "fastcall",
                    | KeywordTokenType::Thiscall => "thiscall",
                    | KeywordTokenType::Vectorcall => "vectorcall",
                    | KeywordTokenType::Pascal => "pascal",
                    | KeywordTokenType::Regcall => "regcall",
                    | _ => continue,
                };
                if let Some(meaning) = clang_convention_meaning(name, target) {
                    written.push((self.source_order(source), meaning, source));
                }
            }
        }
        for &specifier in lists {
            if specifier.recovered {
                continue;
            }
            for attribute in self.written_attributes(specifier) {
                if gcc {
                    if matches!(
                        (specifier.syntax, attribute.namespace),
                        (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
                    ) {
                        microsoft |= attribute.name == "ms_abi";
                        system_v |= attribute.name == "sysv_abi";
                    }
                    continue;
                }
                if !clang_knows_written(specifier.syntax, attribute.namespace, attribute.name) {
                    continue;
                }
                let Some(meaning) = clang_convention_meaning(attribute.name, target) else {
                    continue;
                };
                written.push((
                    self.source_order(attribute.scope_source),
                    meaning,
                    attribute.scope_source,
                ));
            }
        }
        written.sort_by_key(|&(order, _, _)| order);
        for &(_, meaning, source) in &written {
            match first {
                | None => first = Some(meaning),
                | Some(previous) if previous != meaning => {
                    let message = crate::diagnostics::format_in!(
                        self.scratch,
                        "{meaning} and {previous} attributes are not compatible"
                    );
                    let at = self.context.retain_source_start(source);
                    self.attribute_refusal(message, at);
                },
                | Some(_) => {},
            }
        }
        if microsoft && system_v {
            let list = lists.first().map(|list| list.source_vectors);
            let at = match self.attributes.declaration_start {
                | Some(_) => Some(self.declaration_site(list.unwrap_or_default()))
                    .filter(|at| at.length() != 0),
                | None => list,
            };
            // GCC ranges its error over the declaration's first token.
            if let Some(at) = at {
                let at = crate::translation_phases::Context::first_token_vector(at);
                self.attribute_refusal("'ms_abi' and 'sysv_abi' attributes are not compatible", at);
            }
        }
    }

    /// Applies the entity attributes of one declaration: those of its
    /// specifiers, its declarator, pointer levels and grouped declarators.
    /// GNU attributes in any of these positions describe the declaration,
    /// as in Clang. C99: §6.7, p. 97; PDF p. 109.
    pub(super) fn declaration_attributes(
        &mut self,
        subject: Subject,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) {
        let mut chain = specifiers;
        while let Some(item) = chain {
            // C11 §6.7.5p6: zero has no effect, including on target storage
            // minima; only nonzero `_Alignas` gives the object its alignment.
            if let SpecifierExtensionKind::Alignment(operand) = item.kind
                && let Subject::Object { binding, .. } = subject
            {
                let alignment = match operand {
                    | super::SyntaxOperand::Expression(expression) => self
                        .expression_info(expression)
                        .integer
                        .and_then(super::Integer::to_u64),
                    | super::SyntaxOperand::Type(_) =>
                        self.types.alignment(self.operand_type(operand)),
                };
                if alignment.is_some_and(|alignment| alignment != 0) {
                    self.declares_alignment(binding);
                }
            }
            if item.kind == SpecifierExtensionKind::MsModifier(KeywordTokenType::Forceinline) {
                self.forceinline(subject, item.source_vectors);
            }
            chain = item.next;
        }
        self.type_position_attributes(specifiers, declarator);
        self.attributes.declaration = entities::DeclarationClones::default();
        let lists = self.declaration_attribute_lists(specifiers, declarator);
        // Clang refuses two conventions on any function type it builds: a
        // function's, a typedef's or one an object points to. Only a
        // declaration that writes an attribute list or a Microsoft modifier
        // can write two, and only for one does the type's pointer chain get
        // walked, which costs its depth.
        let writes = !lists.is_empty() || writes_ms_modifier(specifiers, declarator);
        let function_type = writes
            && match subject {
                | Subject::Function { .. } => true,
                | Subject::Object { binding, .. } | Subject::Typedef(Some(binding)) =>
                    self.function_reachable(self.bindings[binding].ty),
                | _ => false,
            };
        if function_type {
            self.check_convention_conflicts(&lists, specifiers, declarator);
        }
        let typed = self.type_attribute_lists(specifiers, declarator);
        self.pragma_target_attribute(subject, true);
        let pointer_lists = pointer_level_lists(declarator, self.scratch);
        for &specifier in &lists {
            if !specifier.recovered {
                self.attributes.type_position = typed
                    .iter()
                    .find(|&&(list, _)| std::ptr::eq(list, specifier))
                    .map(|&(_, after_specifier)| after_specifier);
                self.attributes.pointer_level = pointer_lists
                    .iter()
                    .any(|&list| std::ptr::eq(list, specifier));
                self.entity_attribute_list(subject, specifier);
            }
        }
        self.attributes.type_position = None;
        // A list in a type position gives its attributes to that type,
        // which a `copy` reads only where GCC reads that type
        // (`copy/marks.rs`), not to the declaration.
        if self.gcc_identity()
            && let Subject::Function { binding, .. } | Subject::Object { binding, .. } = subject
        {
            let mut declared = ArenaVec::new_in(self.scratch);
            declared.extend(
                lists
                    .iter()
                    .copied()
                    .filter(|&list| !typed.iter().any(|&(typed, _)| std::ptr::eq(typed, list))),
            );
            self.record_written_lists(binding, &declared);
        }
        self.attributes.pointer_level = false;
        self.finish_optimize(subject);
        self.pragma_target_attribute(subject, false);
        if let (Subject::Function { binding, .. }, Some(declarator)) = (subject, declarator) {
            self.keep_parameter_nonnull(binding, declarator);
        }
        let defines = matches!(
            subject,
            Subject::Function {
                definition: true,
                ..
            } | Subject::Object {
                definition: true,
                ..
            }
        );
        self.subject_availability(subject, specifiers, declarator, defines);
        if let Subject::Function { binding, .. } = subject {
            self.function_discard(binding, specifiers, declarator, defines);
        }
    }

    /// Source-ordered lists on this declaration, excluding nested function
    /// parameters, whose attributes have their own semantic subject.
    pub(super) fn declaration_attribute_lists(
        &self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> ArenaVec<'s, &'tu AttributeSpecifier<'tu>> {
        let mut lists = ArenaVec::new_in(self.scratch);
        let mut chain = specifiers;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                lists.push(specifier);
            }
            chain = item.next;
        }
        // Chains are linked in reverse source order.
        lists.reverse();
        let mut declarators = ArenaVec::new_in(self.scratch);
        declarators.extend(declarator);
        while let Some(declarator) = declarators.pop() {
            for level in declarator.pointer.levels {
                let start = lists.len();
                let mut chain = level.attributes;
                while let Some(item) = chain {
                    if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                        lists.push(specifier);
                    }
                    chain = item.next;
                }
                lists[start..].reverse();
            }
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Attributes(specifier) => lists.push(specifier),
                    | DirectDeclarator::Parenthesized(group) => declarators.push(group.declarator),
                    | _ => {},
                }
            }
        }
        // Clang applies no attribute of a type position to the declared
        // entity (`Analyzer::type_position_attributes`).
        if !self.gcc_identity() {
            let typed = self.type_attribute_lists(specifiers, declarator);
            lists.retain(|list| !typed.iter().any(|&(typed, _)| std::ptr::eq(typed, *list)));
        }
        lists
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// What a bound declaration declares, for its entity attributes. An
    /// object declaration counts as a definition with an initializer, and at
    /// file scope also without a storage class (an external tentative
    /// definition). GCC and Clang accept `alias` on a `static` tentative
    /// declaration, so it does not count.
    /// C99: §6.7p5, p. 97; PDF p. 109; §6.9.2p1-2, p. 143; PDF p. 155.
    pub(super) fn declaration_subject(
        &self,
        binding: usize,
        declarator: Declarator<'tu>,
        specifiers: super::DeclarationSpecifiers<'tu>,
        initialized: bool,
    ) -> Subject {
        let data = self.bindings[binding];
        match data.kind {
            | super::BindingKind::Function => Subject::Function {
                binding,
                definition: false,
            },
            | super::BindingKind::Object => Subject::Object {
                binding,
                definition: initialized
                    || (self.scopes[data.scope].kind == super::ScopeKind::File
                        && specifiers.storage_class.is_none()),
                declarator: declarator.kind.as_slice().as_ptr().addr(),
            },
            | super::BindingKind::Parameter => Subject::Parameter(Some(binding)),
            | super::BindingKind::Typedef | super::BindingKind::Enumerator =>
                Subject::Typedef(Some(binding)),
        }
    }
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Applies GNU `alloc_size` written in a member declaration's
    /// specifiers to the member `named`, as GCC gives the attribute to the
    /// member's function type (`struct S { __attribute__ ((alloc_size (1)))
    /// void *(*get) (size_t); }`); other specifier attributes describe the
    /// member's type, which type construction reads.
    /// GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.
    /// Notes GNU `nonstring` written in a member declaration's specifiers
    /// for the member `named` declares, which
    /// `-Wunterminated-string-initialization` reads: GNU's applies to every
    /// declarator, and a leading standard one too, but not one after a
    /// specifier, which appertains to the type. One written after the
    /// declarator is an entity attribute.
    pub(super) fn member_specifier_nonstring(
        &mut self,
        named: Option<(
            usize,
            crate::translation_phases::parsing::syntax::Identifier,
            super::TypeId,
        )>,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        self.type_position_attributes(specifiers, None);
        if named.is_none() {
            return;
        }
        let lists = self.declaration_attribute_lists(specifiers, None);
        let typed = self.type_attribute_lists(specifiers, None);
        for &specifier in &lists {
            if specifier.recovered {
                continue;
            }
            for attribute in self.written_attributes_named(specifier, &["nonstring"]) {
                if catalog::rule(
                    specifier.syntax,
                    attribute.namespace,
                    attribute.name,
                    self.context.configuration,
                )
                .is_none()
                {
                    continue;
                }
                self.attributes.type_position = typed
                    .iter()
                    .find(|&&(list, _)| std::ptr::eq(list, specifier))
                    .map(|&(_, after_specifier)| after_specifier);
                self.apply_nonstring(Subject::Member(named), attribute);
            }
        }
        self.attributes.type_position = None;
    }

    /// The standard attribute lists of a declaration's `specifiers` and
    /// `declarator` that appertain to a type rather than to the declared
    /// entity, each with whether it follows a declaration specifier: the
    /// parser records each list's position (`AttributePosition`), after a
    /// declaration specifier (C23 §6.7.1 paragraph 9, p. 98; PDF p. 111) or
    /// after a `*`, an array or a function declarator (§6.7.7.2 paragraph
    /// 1, p. 127; PDF p. 140; §6.7.7.3 paragraph 1 and §6.7.7.4 paragraph 1,
    /// pp. 128-130; PDF pp. 141-143), so a leading sequence of any length,
    /// however written or expanded, stays the declaration's.
    pub(super) fn type_attribute_lists(
        &self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> ArenaVec<'s, (&'tu AttributeSpecifier<'tu>, bool)> {
        let mut typed = ArenaVec::new_in(self.scratch);
        let push = |typed: &mut ArenaVec<'s, _>, chain: Option<&'tu SpecifierExtension<'tu>>| {
            for item in std::iter::successors(chain, |item| item.next) {
                if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                    push_typed(typed, specifier);
                }
            }
        };
        push(&mut typed, specifiers);
        let mut declarators = ArenaVec::new_in(self.scratch);
        declarators.extend(declarator);
        while let Some(declarator) = declarators.pop() {
            for level in declarator.pointer.levels {
                push(&mut typed, level.attributes);
            }
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Attributes(specifier) => push_typed(&mut typed, specifier),
                    | DirectDeclarator::Parenthesized(group) => declarators.push(group.declarator),
                    | _ => {},
                }
            }
        }
        typed
    }

    /// Under Clang's rules, gives each attribute of a type position of
    /// `specifiers` and `declarator` (`Self::type_attribute_lists`) its
    /// verdict (`Self::type_position_verdict`), before the declaration's
    /// own attributes apply.
    pub(super) fn type_position_attributes(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) {
        if self.gcc_identity() {
            return;
        }
        for (specifier, _) in self.type_attribute_lists(specifiers, declarator) {
            self.type_position_verdict(specifier);
        }
    }

    /// Under Clang's rules, gives each attribute of `specifier`, a standard
    /// list in a type position, that Clang takes for no type its verdict,
    /// in Clang's words: an attribute Clang does not know is unknown, but
    /// after a declarator any `gnu::` one is ignored with a warning, as GCC
    /// takes it there; any other is an error. A type attribute
    /// (`vector_size`, `address_space`, a calling convention) applies as
    /// before, and no other attribute reaches anything else
    /// (`written::written`). Each list gets its verdict once, whether a
    /// declaration or a type name holds it.
    /// Clang: `ParseDeclarationSpecifiers` in `clang/lib/Parse/ParseDecl.cpp`
    /// and `processTypeAttrs` in `clang/lib/Sema/SemaType.cpp`.
    fn type_position_verdict(&mut self, specifier: &'tu AttributeSpecifier<'tu>) {
        let after_specifier = match specifier.position {
            | AttributePosition::AfterSpecifier => true,
            | AttributePosition::AfterDeclarator => false,
            | AttributePosition::Entity => return,
        };
        if self.gcc_identity()
            || specifier.syntax != AttributeSyntax::Standard
            || specifier.recovered
            || self
                .attributes
                .type_lists_reported
                .insert(std::ptr::from_ref(specifier).addr(), ())
                .is_some()
        {
            return;
        }
        for attribute in self.copy_written_attributes(specifier, |_| true, true) {
            let Some(verdict) = catalog::type_position_verdict(
                attribute.namespace,
                attribute.name,
                after_specifier,
                self.context.configuration,
            ) else {
                continue;
            };
            if verdict == catalog::TypePositionVerdict::Unknown {
                let spelling = match attribute.namespace {
                    | Some(namespace) => crate::diagnostics::format_in!(
                        self.scratch,
                        "{namespace}::{}",
                        attribute.name
                    ),
                    | None => attribute.name,
                };
                let name = self.context.string_cache.intern(spelling);
                let at = self.attribute_extent(specifier, attribute);
                self.error(SemanticErrorKind::UnknownAttribute, at, Some(name), None);
                continue;
            }
            self.type_position_attribute(
                attribute,
                verdict == catalog::TypePositionVerdict::Ignored,
            );
        }
    }

    pub(super) fn member_specifier_alloc_size(
        &mut self,
        named: Option<(
            usize,
            crate::translation_phases::parsing::syntax::Identifier,
            super::TypeId,
        )>,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        let lists = self.declaration_attribute_lists(specifiers, None);
        for &specifier in &lists {
            if specifier.recovered {
                continue;
            }
            for attribute in self.written_attributes_named(specifier, &["alloc_size"]) {
                if catalog::rule(
                    specifier.syntax,
                    attribute.namespace,
                    attribute.name,
                    self.context.configuration,
                ) != Some(catalog::Rule::AllocSize)
                {
                    continue;
                }
                self.alloc_size_attribute(Subject::Member(named), attribute);
            }
        }
    }
}

/// What Clang 23 takes the calling convention `name` to mean on `target`,
/// as its incompatibility error names it: the target's own convention is
/// `cdecl`, which every convention it ignores there also leaves; `None` for
/// one that never conflicts (`regparm`, `device_kernel`,
/// `no_callee_saved_registers`) or no convention.
fn clang_convention_meaning(name: &str, target: Target) -> Option<&'static str> {
    let x86 = !target.is_wasm();
    let windows = matches!(target, Target::WindowsGnu | Target::WindowsMsvc);
    Some(match name {
        | "swiftcall" => "swiftcall",
        | "swiftasynccall" => "swiftasynccall",
        | "vectorcall" if x86 => "vectorcall",
        | "regcall" if x86 => "regcall",
        | "preserve_most" if x86 => "preserve_most",
        | "preserve_all" if x86 => "preserve_all",
        | "preserve_none" if x86 => "preserve_none",
        | "intel_ocl_bicc" if x86 => "intel_ocl_bicc",
        | "ms_abi" if x86 && !windows => "ms_abi",
        | "sysv_abi" if x86 && windows => "sysv_abi",
        | "cdecl" | "stdcall" | "fastcall" | "thiscall" | "pascal" | "vectorcall" | "regcall"
        | "preserve_most" | "preserve_all" | "preserve_none" | "intel_ocl_bicc" | "ms_abi"
        | "sysv_abi" | "pcs" | "aarch64_vector_pcs" | "aarch64_sve_pcs" | "riscv_vector_cc"
        | "riscv_vls_cc" | "m68k_rtd" => "cdecl",
        | _ => return None,
    })
}

/// Whether the first of `arguments` is a string literal as Clang reads
/// one: within any number of enclosing parentheses, one or more string
/// literal tokens, which concatenate (a macro has expanded already).
/// Clang parses the argument as an expression and takes a string literal
/// with its parentheses ignored; a name, a number, a cast, a comma
/// expression or a `_Generic` is no string literal, whatever its value.
/// Clang: `Parser::ParseAttributeArgsCommon` in
/// `clang/lib/Parse/ParseDecl.cpp` (`Expr::IgnoreParens`).
fn string_literal_argument(arguments: &[Token]) -> bool {
    let is = |token: &Token, operator: OperatorTokenType| matches!(token.kind, TokenType::Operator(actual) if actual == operator);
    // The first argument: the tokens before a comma outside parentheses.
    let mut depth = 0usize;
    let end = arguments
        .iter()
        .position(|token| {
            if is(token, OperatorTokenType::OpeningParenthesis) {
                depth += 1;
            } else if is(token, OperatorTokenType::ClosingParenthesis) {
                depth = depth.saturating_sub(1);
            }
            depth == 0 && is(token, OperatorTokenType::Comma)
        })
        .unwrap_or(arguments.len());
    let mut first = &arguments[..end];
    // Strip parentheses that enclose the whole argument.
    while let [open, inner @ .., close] = first
        && is(open, OperatorTokenType::OpeningParenthesis)
        && is(close, OperatorTokenType::ClosingParenthesis)
        && {
            let mut depth = 0usize;
            inner.iter().all(|token| {
                if is(token, OperatorTokenType::OpeningParenthesis) {
                    depth += 1;
                } else if is(token, OperatorTokenType::ClosingParenthesis) {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                true
            })
        }
    {
        first = inner;
    }
    !first.is_empty()
        && first
            .iter()
            .all(|token| matches!(token.kind, TokenType::String(_)))
}

/// The attribute lists after a `*` of `declarator` and the declarators it
/// groups.
fn pointer_level_lists<'tu, 's>(
    declarator: Option<Declarator<'tu>>,
    scratch: &'s crate::util::bump::Bump,
) -> ArenaVec<'s, &'tu AttributeSpecifier<'tu>> {
    let mut lists = ArenaVec::new_in(scratch);
    let mut declarators = ArenaVec::new_in(scratch);
    declarators.extend(declarator);
    while let Some(declarator) = declarators.pop() {
        for level in declarator.pointer.levels {
            let mut chain = level.attributes;
            while let Some(item) = chain {
                if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                    lists.push(specifier);
                }
                chain = item.next;
            }
        }
        for direct in declarator.kind {
            if let DirectDeclarator::Parenthesized(group) = *direct {
                declarators.push(group.declarator);
            }
        }
    }
    lists
}

/// Whether `specifiers` or `declarator` writes a Microsoft modifier
/// (`__cdecl`, `__ptr64`).
fn writes_ms_modifier(
    mut specifiers: Option<&SpecifierExtension<'_>>,
    declarator: Option<Declarator<'_>>,
) -> bool {
    while let Some(item) = specifiers {
        if matches!(item.kind, SpecifierExtensionKind::MsModifier(_)) {
            return true;
        }
        specifiers = item.next;
    }
    declarator.is_some_and(|declarator| {
        declarator
            .kind
            .iter()
            .any(|direct| matches!(direct, DirectDeclarator::MsModifier(..)))
            || declarator.pointer.levels.iter().any(|level| {
                let mut chain = level.attributes;
                while let Some(item) = chain {
                    if matches!(item.kind, SpecifierExtensionKind::MsModifier(_)) {
                        return true;
                    }
                    chain = item.next;
                }
                false
            })
    })
}

/// Adds `specifier` to `typed` if it is a standard list in a type
/// position, with whether it follows a declaration specifier.
fn push_typed<'tu>(
    typed: &mut ArenaVec<'_, (&'tu AttributeSpecifier<'tu>, bool)>,
    specifier: &'tu AttributeSpecifier<'tu>,
) {
    if specifier.syntax == AttributeSyntax::Standard {
        match specifier.position {
            | AttributePosition::AfterSpecifier => typed.push((specifier, true)),
            | AttributePosition::AfterDeclarator => typed.push((specifier, false)),
            | AttributePosition::Entity => {},
        }
    }
}

/// Whether `specifier` writes `noreturn` as a function type attribute (in
/// GNU, `gnu::` or `__declspec` spelling) and whether as a declaration
/// attribute (standard `[[noreturn]]` or `[[_Noreturn]]`), as Clang tells
/// its `NoReturnAttr` type attribute from `CXX11NoReturnAttr`.
/// C23: §6.7.13.7 paragraphs 1-5, p. 147; PDF p. 160.
/// GNU extension: GCC manual, "Common Function Attributes", `noreturn`.
pub(super) fn noreturn_spelling(
    specifier: &AttributeSpecifier<'_>,
    context: &crate::translation_phases::Context<'_>,
) -> (bool, bool) {
    let mut spelling = (false, false);
    for attribute in written::written(specifier, context) {
        if !matches!(attribute.name, "noreturn" | "Noreturn")
            || catalog::rule(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
                context.configuration,
            )
            .is_none()
        {
            continue;
        }
        if specifier.syntax == AttributeSyntax::Standard && attribute.namespace.is_none() {
            spelling.1 = true;
        } else {
            spelling.0 = true;
        }
    }
    spelling
}

/// Whether `specifier` writes `weak` or Clang's `weak_import`, which make a
/// declared function or object weak for Clang's evaluator
/// (`ValueDecl::isWeak`), although bcc drops `weak_import`.
/// GNU extension: GCC manual, "Common Function Attributes", `weak`.
pub(super) fn weak_spelling(
    specifier: &AttributeSpecifier<'_>,
    context: &crate::translation_phases::Context<'_>,
) -> bool {
    written::written(specifier, context).any(|attribute| {
        matches!(attribute.name, "weak" | "weak_import")
            && catalog::rule(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
                context.configuration,
            )
            .is_some()
    })
}

/// Whether a declaration's specifiers or declarator carry any attribute
/// list, so that its end must be marked for a possible cleanup region.
pub(super) fn written_on(
    specifiers: Option<&SpecifierExtension<'_>>,
    declarator: Declarator<'_>,
) -> bool {
    specifiers.is_some()
        || declarator
            .pointer
            .levels
            .iter()
            .any(|level| level.attributes.is_some())
        || declarator.kind.iter().any(|direct| {
            matches!(
                direct,
                DirectDeclarator::Attributes(_) | DirectDeclarator::Parenthesized(_)
            )
        })
}
