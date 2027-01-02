//! Entity attributes: validation at each declaration with Clang's
//! applicability diagnostics, merging over the declarations of one entity,
//! and translation-unit completion of aliases and constructor/destructor
//! registrations. `cleanup` resolves its function here; its control region
//! opens after the variable's initializer.
//! GNU extension: GCC manual, "Common Function Attributes" and "Common
//! Variable Attributes".
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Variable-Attributes.html>
//! Clang extension: Clang Attributes Reference.
//! <https://clang.llvm.org/docs/AttributeReference.html>
//! C99: §6.2.2p2, p. 30; PDF p. 42 (linked declarations denote one entity);
//! §6.2.4p5, p. 32; PDF p. 44 (automatic lifetime ends with the block).

use rustc_hash::FxBuildHasher;

use super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        BindingKind,
        Duration,
        Linkage,
        Namespace,
        ObjectSize,
        PredicateKind,
        ScopeKind,
        SemanticErrorKind,
        TypeId,
        facts::{
            AliasFacts,
            AttributeRefusal,
            BindingId,
            CleanupKind,
            DllStorage,
            EntityAttributes,
            EntityId,
            FormatAttribute,
            InitFunctionFacts,
            InitFunctionKind,
            Inlining,
            RegionKind,
            SymbolFacts,
            UnsupportedAttribute,
            Visibility,
            WeakrefFacts,
        },
        types::{
            Scalar,
            TypeKind,
        },
    },
    catalog::{
        Rule,
        rule,
    },
    dll::DllState,
    written::WrittenAttribute,
};
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticGroup,
        RuleSet,
    },
    diagnostics::format_in,
    translation_phases::{
        SourceVectors,
        parsing::syntax::Expression,
        preprocessing::{
            LiteralEncoding,
            StringTokenType,
            TokenType,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaSet,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// What a declaration's attributes apply to.
#[derive(Clone, Copy, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum Subject {
    Function {
        binding:    usize,
        definition: bool,
    },
    Object {
        binding:    usize,
        definition: bool,
        /// The declarator's suffix-list identity, keying its cleanup.
        declarator: usize,
    },
    /// The binding of a declared typedef, which an `unused` attribute exempts.
    Typedef(Option<usize>),
    /// The binding of a declared parameter, for the same.
    Parameter(Option<usize>),
    /// A structure or union member: its tag, its name and its type, when
    /// it has a name.
    Member(
        Option<(
            usize,
            crate::translation_phases::parsing::syntax::Identifier,
            TypeId,
        )>,
    ),
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Applies one attribute list to `subject`. A redeclaration of a
    /// defined entity cannot add attributes: as in Clang, each attribute
    /// not already written before the definition is ignored with a warning.
    pub(super) fn entity_attribute_list(
        &mut self,
        subject: Subject,
        specifier: &'tu AttributeSpecifier<'tu>,
    ) {
        // A declaration Clang refused as a version of a multiversioned
        // function redeclares nothing (`target_versions.rs`).
        if let Subject::Function { binding, .. } = subject
            && self.rejected_version(binding)
        {
            return;
        }
        let linked = self.attribute_entity(subject);
        for attribute in self.written_attributes(specifier) {
            if self
                .attributes
                .copy_filter
                .is_some_and(|names| !names.contains(&attribute.name))
            {
                continue;
            }
            self.note_attribute_references(subject, specifier, attribute);
            // GCC ignores `scalar_storage_order` with a warning on anything
            // declared but a typedef, which `storage_order.rs` checks.
            if self.is_storage_order(specifier.syntax, attribute) {
                if !matches!(subject, Subject::Typedef(_))
                    && self.storage_order_argument(attribute).is_ok()
                {
                    self.ignored(attribute);
                }
                continue;
            }
            self.check_strub(Some(subject), specifier, attribute);
            let Some(rule) = rule(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
                self.context.configuration,
            ) else {
                continue;
            };
            // Clang's `device_kernel`, a calling convention it warns its
            // targets other than the GPU and OpenCL ones do not support,
            // applies to functions alone: on a function it gets that
            // warning (and is refused by name where Clang applies it
            // regardless, `catalog::applied_convention`), on anything else
            // Clang's error.
            // Clang: `handleDeviceKernelAttr` in
            // `clang/lib/Sema/SemaDeclAttr.cpp`.
            if attribute.name == "device_kernel" && !self.gcc_identity() {
                let spelled = match attribute.namespace {
                    | Some(namespace) => format_in!(self.scratch, "{namespace}::device_kernel"),
                    | None => "device_kernel",
                };
                if matches!(subject, Subject::Function { .. }) {
                    // Clang moves a `device_kernel` among the specifiers to
                    // the first function it declares; the declarators after
                    // it do not see it.
                    self.attributes.device_kernel_taken = true;
                    let name = self.context.string_cache.intern(spelled);
                    let at = self.context.retain_source_start(attribute.scope_source);
                    self.error(SemanticErrorKind::IgnoredConvention, at, Some(name), None);
                    // It is still the declaration's attribute, which a
                    // redeclaration cannot add after the definition.
                    _ = self.ignored_after_definition(linked, attribute.name, at);
                } else if !self.attributes.device_kernel_taken {
                    // Where the attribute begins, its namespace included.
                    let at = self.context.retain_source_start(attribute.scope_source);
                    let text = format_in!(
                        self.scratch,
                        "'{spelled}' attribute only applies to functions"
                    );
                    self.target_refusal(text, at);
                }
                continue;
            }
            // A standard list in a type position takes main's path (GCC
            // says the attribute does not apply to types).
            if attribute.name == "tls_model"
                && self.gcc_identity()
                && !(specifier.syntax
                    == crate::translation_phases::parsing::AttributeSyntax::Standard
                    && specifier.position
                        != crate::translation_phases::parsing::AttributePosition::Entity)
            {
                self.gcc_tls_model(subject, attribute);
                // Recorded as written before the definition, as main's path
                // records it, for a later declaration's check.
                if let Some((entity, None)) = linked {
                    let name = self.context.string_cache.intern(attribute.name);
                    _ = self.attributes.before_definition.insert((entity, name), ());
                }
                continue;
            }
            // A statement's attribute, which no declaration takes.
            if attribute.name == "fallthrough" {
                if let Some(form) = super::written::fallthrough_form(specifier, self.context) {
                    self.check_fallthrough_on_declaration(form);
                }
                continue;
            }
            // GCC reads a `target` on a redeclaration after the definition
            // for the whole function.
            // Clang takes a standard spelling of the use diagnostics'
            // attributes after the definition (`checkNewAttributesAfterDef`).
            let marks_use = matches!(
                attribute.name,
                "deprecated" | "unavailable" | "nodiscard" | "warn_unused_result"
            );
            let late_standard = marks_use
                && specifier.syntax
                    == crate::translation_phases::parsing::AttributeSyntax::Standard
                && !self.gcc_identity();
            // A convention Clang does not support on the target, which it
            // has warned of, it drops.
            let dropped = !self.gcc_identity()
                && super::catalog::unsupported_convention(
                    attribute.name,
                    self.context.configuration.target(),
                )
                .is_some();
            // Those taken after the definition, or dropped before it.
            let exempt = dropped || late_standard || (rule == Rule::Target && self.gcc_identity());
            let ignored = follows_definition(rule, attribute.name)
                && !exempt
                && self.ignored_after_definition(linked, attribute.name, attribute.source);
            // GCC marks the entity anyway; Clang's mark is gone.
            if ignored && marks_use && !self.gcc_identity() {
                self.availability_ignored(specifier, attribute.index);
            }
            // Clang's warning says what it means: it ignored the attribute.
            if self.unused.tracking
                && (!ignored
                    || self.context.configuration.compiler_identity() == CompilerIdentity::Gcc)
                && (rule == Rule::Cleanup
                    || rule == Rule::Used
                    || rule == Rule::Constructor
                    || rule == Rule::Destructor
                    || matches!(attribute.name, "unused" | "maybe_unused"))
                && let Subject::Function { binding, .. }
                | Subject::Object { binding, .. }
                | Subject::Parameter(Some(binding)) = subject
            {
                self.exempt_from_unused(binding);
            }
            if self.unused.tracking
                && let Subject::Typedef(Some(binding)) = subject
            {
                self.note_typedef_attribute(binding, attribute.name);
            }
            if ignored {
                continue;
            }
            if matches!(rule, Rule::Weak | Rule::Weakref)
                && self.weak_after_static(subject, attribute)
            {
                continue;
            }
            if attribute.name == "weakref"
                && let Subject::Function { binding, .. } | Subject::Object { binding, .. } = subject
                // GCC ignores a bare weakref on an external declaration
                // unless an alias gives it a target, which then fails.
                && !(self.gcc_identity()
                    && attribute.arguments.is_none()
                    && self.bindings[binding].linkage != Linkage::Internal)
            {
                let entity = self.entity_of(binding);
                self.attributes.entity(entity).weak_reference = true;
            }
            // What `-Wunterminated-string-initialization` reads
            // (`Analyzer::unterminated_string`).
            if attribute.name == "nonstring" {
                self.apply_nonstring(subject, attribute);
            }
            if matches!(attribute.name, "const" | "pure")
                && let Subject::Function { binding, .. } = subject
            {
                let entity = self.entity_of(binding);
                self.attributes.entity(entity).pure = true;
            }
            if let Subject::Function { binding, .. } = subject
                && !self.gcc_identity()
            {
                self.note_clone_blocker(binding, rule, attribute);
                if self.versions_apply() {
                    self.note_version_attribute(binding, rule, attribute.name, attribute.source);
                }
            }
            match rule {
                | Rule::CallDiagnostic => self.apply_call_diagnostic(subject, specifier, attribute),
                | Rule::Aligned => match subject {
                    | Subject::Function { binding, .. } => {
                        if let Some(alignment) = self
                            .function_alignment(specifier, attribute.index)
                            .and_then(|alignment| u32::try_from(alignment).ok())
                        {
                            let entity = self.entity_of(binding);
                            let attributes = self.attributes.entity(entity);
                            attributes.code_alignment = attributes.code_alignment.max(alignment);
                        }
                    },
                    | Subject::Object { binding, .. } => self.declares_alignment(binding),
                    | _ => {},
                },
                | Rule::Weak => self.weak_attribute(subject, attribute),
                | Rule::Alias => self.alias_attribute(subject, attribute, false),
                | Rule::Ifunc => self.ifunc_attribute(subject, attribute),
                | Rule::Weakref => self.weakref_attribute(subject, attribute),
                | Rule::Section => self.section_attribute(subject, attribute),
                | Rule::Used => self.used_attribute(subject, attribute),
                | Rule::Visibility => self.visibility_attribute(subject, attribute),
                | Rule::Constructor | Rule::Destructor =>
                    self.init_attribute(subject, specifier, attribute, rule == Rule::Constructor),
                | Rule::Cleanup => self.cleanup_attribute(subject, attribute),
                | Rule::ReturnsTwice => self.returns_twice_attribute(subject, attribute),
                | Rule::Nothrow => self.nothrow_attribute(subject, attribute),
                | Rule::Interrupt => self.interrupt_attribute(subject, attribute),
                // GCC gives a standard list after a type specifier with no
                // function type to that type, which it says it ignores
                // (`Analyzer::specifier_type_convention`): nothing on the
                // function.
                | Rule::NoCallerSaved
                    if self.gcc_identity()
                        && specifier.syntax
                            == crate::translation_phases::parsing::AttributeSyntax::Standard
                        && specifier.position
                            == crate::translation_phases::parsing::AttributePosition::AfterSpecifier
                        && !self.attributes.specifier_function => {},
                | Rule::NoCallerSaved => self.no_caller_saved_attribute(subject, attribute),
                // Off System V bcc refuses it by name where it generates
                // code, but Clang's calls from such a function still warn
                // (`check_machine_entry_call`).
                | Rule::Convention(_)
                    if attribute.name == "no_caller_saved_registers" && !self.gcc_identity() =>
                    if let Subject::Function { binding, .. } = subject {
                        let entity = self.entity_of(binding);
                        self.attributes.entity(entity).no_caller_saved = true;
                        self.attributes.machine_entries = true;
                    },
                | Rule::Naked => self.naked_attribute(subject, attribute),
                | Rule::Nonnull => self.nonnull_attribute(subject, specifier, attribute),
                | Rule::Format => self.format_attribute(subject, attribute),
                | Rule::FormatArg => self.format_arg_attribute(subject, attribute),
                | Rule::AllocSize => self.alloc_size_attribute(subject, attribute),
                // On a typedef it names the type, which type construction
                // checks; anything else declared is not a union type.
                | Rule::TransparentUnion if !matches!(subject, Subject::Typedef(_)) => self.error(
                    SemanticErrorKind::TransparentUnionNotUnion,
                    attribute.source,
                    None,
                    None,
                ),
                | Rule::SelectAny => self.select_any_attribute(subject, attribute),
                | Rule::Common(common) => self.common_attribute(subject, attribute, common),
                | Rule::DllImport => self.dll_attribute(subject, attribute, DllStorage::Import),
                | Rule::DllExport => self.dll_attribute(subject, attribute, DllStorage::Export),
                | Rule::Target => self.target_attribute(subject, attribute),
                | Rule::TargetClones => self.target_clones_attribute(subject, attribute),
                | Rule::Optimize => self.optimize_attribute(subject, attribute),
                | Rule::NoInline => self.inline_attribute(subject, attribute, Inlining::Never),
                | Rule::AlwaysInline => self.inline_attribute(subject, attribute, Inlining::Always),
                | Rule::NoStackProtector => self.no_stack_protector(subject, attribute),
                | Rule::NoSplitStack => self.no_split_stack(subject, attribute),
                | Rule::StackProtect => self.stack_protect(subject, attribute),
                | Rule::NoInstrument => self.no_instrument(subject, attribute),
                | Rule::NoSanitize => self.no_sanitize(subject, attribute),
                | Rule::ReturnsNonnull => self.returns_nonnull(subject, attribute),
                | Rule::Copy if self.gcc_identity() && self.attributes.copy_filter.is_none() =>
                    self.copy_attribute(subject, specifier, attribute),
                | _ => {},
            }
        }
    }

    /// MSVC `__forceinline` on a function: the parser already records it as
    /// the `inline` function specifier, so the definition takes the inline
    /// linkage of the target (C99 inline definitions on GNU targets, the
    /// Microsoft ABI's COMDAT linkage on MSVC); this adds the
    /// `always_inline` request, as Clang's `AlwaysInlineAttr` spelled
    /// `__forceinline` does. Like that attribute it is ignored with a
    /// warning on a redeclaration after the definition, `noinline` still
    /// prevails, and on anything but a function it adds nothing to the
    /// diagnostic that `inline` there already gets.
    /// C99: §6.7.4 paragraphs 5-7, pp. 112-113; PDF pp. 124-125.
    /// MSVC extension: Microsoft Learn, "inline, __inline, __forceinline".
    /// <https://learn.microsoft.com/en-us/cpp/cpp/inline-functions-cpp>
    pub(super) fn forceinline(&mut self, subject: Subject, source: SourceVectors) {
        let Subject::Function { binding, .. } = subject else {
            return;
        };
        let linked = self.attribute_entity(subject);
        if self.ignored_after_definition(linked, "always_inline", source) {
            return;
        }
        let entity = self.entity_of(binding);
        let attributes = self.attributes.entity(entity);
        if attributes.inlining != Inlining::Never {
            attributes.inlining = Inlining::Always;
        }
    }

    /// The linked entity a function or object declaration names, with the
    /// source of its definition when an earlier declaration supplied one.
    pub(super) fn attribute_entity(
        &mut self,
        subject: Subject,
    ) -> Option<(EntityId, Option<SourceVectors>)> {
        match subject {
            | Subject::Function { binding, .. } | Subject::Object { binding, .. }
                if self.bindings[binding].linkage != Linkage::None =>
                Some((self.entity_of(binding), self.earlier_definition(binding))),
            | _ => None,
        }
    }

    /// The references an attribute's arguments make, which analyzing them
    /// does not always record. Both compilers parse an argument as an
    /// expression, so `cleanup(c)` and `malloc(d)` refer to their functions;
    /// GCC does so for an attribute it does not know too. A string names its
    /// target for GCC's `alias` and `weakref` and both compilers' `ifunc`.
    fn note_attribute_references(
        &mut self,
        subject: Subject,
        specifier: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) {
        if !self.unused.tracking {
            return;
        }
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let known = rule(
            specifier.syntax,
            attribute.namespace,
            attribute.name,
            self.context.configuration,
        )
        .is_some();
        for token in attribute.arguments.unwrap_or_default() {
            match token.kind {
                | TokenType::Identifier if known || gcc => {
                    if let Some(entry) = self.lookup(Namespace::Ordinary, token.contents)
                        && matches!(
                            self.bindings[entry.binding].kind,
                            BindingKind::Function | BindingKind::Object | BindingKind::Parameter
                        )
                    {
                        self.note_reference(entry.binding, false, false);
                    }
                },
                | TokenType::String(StringTokenType::String(id))
                    if attribute.name == "ifunc"
                        || (gcc && matches!(attribute.name, "alias" | "weakref")) =>
                    if let Some(target) = self.context.literal_text_in(self.scratch, id, false) {
                        self.exempt_symbol_target(target);
                    },
                | _ => {},
            }
        }
        if gcc
            && attribute.name == "weakref"
            && let Subject::Function { binding, .. } = subject
        {
            self.note_weak_reference(binding);
        }
    }

    /// Whether an attribute named `name` (underscores trimmed) is ignored,
    /// with Clang's warning, because a redeclaration adds it after the
    /// definition; before the definition it is recorded as written there.
    pub(super) fn ignored_after_definition(
        &mut self,
        linked: Option<(EntityId, Option<SourceVectors>)>,
        name: &str,
        source: SourceVectors,
    ) -> bool {
        let Some((entity, definition)) = linked else {
            return false;
        };
        let name = self.context.string_cache.intern(name);
        match definition {
            | Some(definition)
                if !self
                    .attributes
                    .before_definition
                    .contains_key(&(entity, name)) =>
            {
                self.error(
                    SemanticErrorKind::AttributeAfterDefinition,
                    source,
                    None,
                    Some(definition),
                );
                true
            },
            | Some(_) => false,
            | None => {
                _ = self.attributes.before_definition.insert((entity, name), ());
                false
            },
        }
    }

    /// Opens a cleanup variable's control region once its declarator and
    /// initializer are complete, so no exit from the initializer calls it.
    /// GNU extension: GCC manual, "Common Variable Attributes", cleanup.
    pub(in crate::translation_phases::semantic_analysis) fn open_cleanup(
        &mut self,
        declarator: usize,
    ) {
        let Some((variable, function, source, reference)) =
            self.attributes.pending_cleanups.remove(&declarator)
        else {
            return;
        };
        if self.functions.current.is_none() {
            return;
        }
        // The variable's scope calls the function, so the enclosing body
        // uses it where the attribute names it. C99: §6.9p3, p. 140; PDF p.
        // 152.
        let before = self.reference_count();
        self.record_binding_use(function, reference);
        let omitted = self.functions.dead || self.functions.elided;
        if omitted {
            self.elide_references(before..self.reference_count());
        }
        if self.reachability.cleanup_variables.last() != Some(&variable) {
            self.reachability.cleanup_variables.push(variable);
        }
        _ = self.control.open(
            self.scope,
            RegionKind::CleanupDeclaration(BindingId(variable)),
            if omitted {
                CleanupKind::None
            } else {
                CleanupKind::Call {
                    variable: BindingId(variable),
                    function: BindingId(function),
                }
            },
            source,
        );
    }

    /// Whether a declaration so far gives the entity of `binding` GNU
    /// `weak`, so that its address may be null.
    /// GNU extension: GCC manual, "Common Function Attributes", `weak`.
    pub(in crate::translation_phases::semantic_analysis) fn declared_weak(
        &mut self,
        binding: usize,
    ) -> bool {
        let entity = self.entity_of(binding);
        self.attributes
            .entities
            .get(&entity)
            .is_some_and(|attributes| attributes.weak || attributes.weak_reference)
    }

    /// GCC's rule for `weak` or a bare `weakref` on a redeclaration that
    /// does not write `static` of an entity an earlier `static`
    /// declaration gave internal linkage (C99 §6.2.2p4), unless that
    /// entity is a weakref already: "weak declaration being applied to an
    /// already existing static definition", in place of the attribute's
    /// own checks. Whether it applied.
    /// GNU extension: GCC manual, "Common Function Attributes", `weak`,
    /// `weakref`.
    fn weak_after_static(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) -> bool {
        let (Subject::Function { binding, .. } | Subject::Object { binding, .. }) = subject else {
            return false;
        };
        if !self.gcc_identity()
            || self.attributes.declaration_static
            || self.bindings[binding].linkage != Linkage::Internal
            || attribute.name == "weakref" && attribute.arguments.is_some()
        {
            return false;
        }
        let entity = self.entity_of(binding);
        if self
            .attributes
            .entities
            .get(&entity)
            .is_some_and(|attributes| attributes.weak_reference)
        {
            return false;
        }
        self.error(
            SemanticErrorKind::WeakAfterStatic,
            attribute.source,
            Some(self.bindings[binding].name.name),
            None,
        );
        true
    }

    /// GCC `weak`: external entities only; Clang rejects internal and
    /// absent linkage. Parameters are ignored silently, as in Clang.
    fn weak_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        match subject {
            | Subject::Function { binding, .. } | Subject::Object { binding, .. } => {
                let entity = self.entity_of(binding);
                if self.bindings[binding].linkage == Linkage::External {
                    self.attributes.entity(entity).weak = true;
                } else if self.gcc_identity()
                    && !self.attributes.declaration_static
                    && self
                        .attributes
                        .entities
                        .get(&entity)
                        .is_some_and(|attributes| attributes.weak_reference)
                {
                    // GCC: a weakref is weak already, and an extern
                    // redeclaration may say so again.
                } else {
                    self.error(
                        SemanticErrorKind::WeakInternal,
                        attribute.source,
                        None,
                        None,
                    );
                }
            },
            | Subject::Parameter(_) => {},
            | Subject::Typedef(_) | Subject::Member(_) => self.ignored(attribute),
        }
    }

    /// GCC `returns_twice` on a function: the entity's retained
    /// returns-twice fact, which lowering projects onto the IR function so
    /// the optimizer and back ends keep the caller's frame valid for a
    /// second return. Elsewhere it is ignored with a warning, as in Clang.
    /// GNU extension: GCC manual, "Common Function Attributes",
    /// `returns_twice`.
    fn returns_twice_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        if let Subject::Function { binding, .. } = subject {
            let entity = self.entity_of(binding);
            self.attributes.entity(entity).returns_twice = true;
        } else {
            self.ignored(attribute);
        }
    }

    /// GNU `nothrow` on a function: the entity's retained fact that its
    /// calls never unwind, so lowering gives them no unwind edge under
    /// `-fexceptions` (glibc's `__THROW` spells it). Elsewhere it is
    /// ignored, as in GCC and Clang. Without `-fexceptions` nothing reads
    /// the fact, and it is not kept: glibc marks almost every function it
    /// declares, each of which would otherwise get an attribute record.
    /// GNU extension: GCC manual, "Common Function Attributes", `nothrow`.
    fn nothrow_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) || !self.context.configuration.exceptions() {
            return;
        }
        if let Subject::Function { binding, .. } = subject {
            let entity = self.entity_of(binding);
            self.attributes.entity(entity).nothrow = true;
        }
    }

    /// What analysis keeps of a direct call once its callee is known: the
    /// machine-entry check and the record `note_unwinding_call` makes.
    pub(in crate::translation_phases::semantic_analysis) fn note_direct_call(
        &mut self,
        call: &'tu Expression<'tu>,
        callee: Option<usize>,
    ) {
        self.check_machine_entry_call(call, callee);
        self.note_unwinding_call(call, callee);
    }

    /// Records a direct call of the function `callee` names, if any, made
    /// while no declaration of it so far says `nothrow`: lowering guards it
    /// under `-fexceptions` even if a later declaration adds `nothrow`, as
    /// Clang does for the calls before that declaration. Whether one says
    /// `pure` or `const` by then goes with it, for Clang's rules.
    /// Only lowering under `-fexceptions` reads the record, so without the
    /// option none is made.
    /// GNU extension: GCC manual, "Common Function Attributes", `nothrow`.
    pub(in crate::translation_phases::semantic_analysis) fn note_unwinding_call(
        &mut self,
        call: &'tu Expression<'tu>,
        callee: Option<usize>,
    ) {
        if !self.context.configuration.exceptions() {
            return;
        }
        let Some(callee) =
            callee.filter(|&binding| self.bindings[binding].kind == BindingKind::Function)
        else {
            return;
        };
        let entity = self.entity_of(callee);
        let attributes = self.attributes.entities.get(&entity);
        if attributes.is_some_and(|attributes| attributes.nothrow) {
            return;
        }
        let pure = attributes.is_some_and(|attributes| attributes.pure);
        _ = self
            .unwinding_calls
            .insert(std::ptr::from_ref(call).addr(), pure);
    }

    /// Whether a declaration of function `binding` says `returns_twice`.
    pub(in crate::translation_phases::semantic_analysis) fn declared_returns_twice(
        &mut self,
        binding: usize,
    ) -> bool {
        let entity = self.entity_of(binding);
        self.attributes
            .entities
            .get(&entity)
            .is_some_and(|attributes| attributes.returns_twice)
    }

    /// Microsoft `selectany` on an object with external linkage; on a
    /// function or an object without external linkage it is Clang's error.
    /// A typedef keeps it silently, as in Clang.
    /// MSVC extension: Microsoft Learn, "selectany".
    /// <https://learn.microsoft.com/en-us/cpp/cpp/selectany>
    fn select_any_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        match subject {
            | Subject::Object {
                binding,
                definition,
                ..
            } if self.bindings[binding].linkage == Linkage::External => {
                let entity = self.entity_of(binding);
                self.attributes.entity(entity).select_any = true;
                // An `extern` declaration without an initializer defines it.
                if !definition {
                    self.select_any_definition(binding);
                }
            },
            | Subject::Typedef(_) => {},
            | _ => self.error(
                SemanticErrorKind::SelectAnySubject,
                attribute.source,
                None,
                None,
            ),
        }
    }

    /// GCC `common` and `nocommon` on an object with external linkage decide
    /// whether its tentative definition is a common symbol, which lowering
    /// reads: `common` on any of its declarations wins, silently, as in
    /// Clang (GCC instead warns and keeps the attribute it met first).
    /// Elsewhere they are ignored with a warning.
    /// GNU extension: GCC manual, "Common Variable Attributes".
    fn common_attribute(
        &mut self,
        subject: Subject,
        attribute: WrittenAttribute<'_>,
        common: bool,
    ) {
        if !self.no_arguments(attribute) {
            return;
        }
        match subject {
            | Subject::Object { binding, .. }
                if self.bindings[binding].linkage == Linkage::External =>
            {
                let entity = self.entity_of(binding);
                let attributes = self.attributes.entity(entity);
                attributes.common = Some(common || attributes.common == Some(true));
            },
            | _ => self.ignored(attribute),
        }
    }

    /// GCC `noinline`, `noipa` and `always_inline` on a function; `never`
    /// prevails over `always`. Elsewhere they are ignored with a warning,
    /// as in Clang.
    /// GNU extension: GCC manual, "Common Function Attributes".
    fn inline_attribute(
        &mut self,
        subject: Subject,
        attribute: WrittenAttribute<'_>,
        inlining: Inlining,
    ) {
        if !self.no_arguments(attribute) {
            return;
        }
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let entity = self.entity_of(binding);
        if self.gcc_identity() {
            if self.attributes.entity(entity).clones.is_some()
                && self.inlining_conflicts_with_clones(inlining, attribute.name, attribute.source)
            {
                return;
            }
        } else {
            // Clang names the attribute as written, with its namespace.
            let base = if inlining == Inlining::Always {
                "always_inline"
            } else {
                "noinline"
            };
            let spelled = match attribute.namespace {
                | Some(namespace) => format_in!(self.scratch, "{namespace}::{base}"),
                | None => base,
            };
            let name = self.context.string_cache.intern(spelled);
            if self.attributes.declaration.clones {
                self.clone_inlining_conflict(name, binding);
                return;
            }
            if self.attributes.declaration.inlining.is_none() {
                self.attributes.declaration.inlining = Some(name);
            }
        }
        let attributes = self.attributes.entity(entity);
        if attributes.inlining != Inlining::Never {
            attributes.inlining = inlining;
        }
    }

    /// GCC's and Clang's `no_instrument_function` on a function, which it
    /// keeps out of `-pg` and `-finstrument-functions`; elsewhere it is
    /// ignored with a warning.
    /// GNU extension: GCC manual, "Common Function Attributes".
    fn no_instrument(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let entity = self.entity_of(binding);
        self.attributes.entity(entity).no_instrument = true;
    }

    /// GCC's and Clang's `no_stack_protector` on a function, which it keeps
    /// out of `-fstack-protector`; elsewhere it is ignored with a warning.
    /// GNU extension: GCC manual, "Common Function Attributes".
    fn no_stack_protector(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let entity = self.entity_of(binding);
        self.attributes.entity(entity).no_stack_protector = true;
    }

    /// GCC's `no_split_stack` on a function, which it keeps out of
    /// `-fsplit-stack` (`crate::ir::split_stack`); elsewhere it is ignored
    /// with a warning. GNU extension: GCC manual, "Common Function
    /// Attributes".
    fn no_split_stack(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let entity = self.entity_of(binding);
        self.attributes.entity(entity).no_split_stack = true;
    }

    /// GCC's `stack_protect` on a function: a guard under
    /// `-fstack-protector`, `-strong` and `-explicit` whatever its objects
    /// (`crate::ir::stack_protection`). Clang does not know the attribute
    /// and ignores it with its unknown-attribute warning, as bcc does under
    /// the other identities. On targets without bcc's stack protector (all
    /// but Linux) GCC's identity ignores it with a warning.
    /// GNU extension: GCC manual, "Common Function Attributes",
    /// `stack_protect`.
    fn stack_protect(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.gcc_identity() {
            let name = self.context.string_cache.intern(attribute.name);
            self.error(
                SemanticErrorKind::UnknownAttribute,
                attribute.scope_source,
                Some(name),
                None,
            );
            return;
        }
        if !self.no_arguments(attribute) {
            return;
        }
        // bcc guards frames on its Linux targets only: elsewhere the
        // attribute is ignored with a warning, as the options are.
        let linux = matches!(
            self.context.configuration.target(),
            crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
        );
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        if !linux {
            self.ignored(attribute);
            return;
        }
        let entity = self.entity_of(binding);
        self.attributes.entity(entity).stack_protect = true;
    }

    /// `no_sanitize_address`, `no_sanitize_thread` and `no_sanitize("name", …)`
    /// on a function. An unknown or other sanitizer's name changes nothing
    /// here, since bcc has only these. GCC reads a comma-separated list in one
    /// string, and Clang takes that as one unknown name.
    /// GNU extension: GCC manual, "Common Function Attributes".
    fn no_sanitize(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        use crate::target::sanitizers::{
            Named,
            UbChecks,
        };
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let gcc = self.gcc_identity();
        let mut address = attribute.name == "no_sanitize_address";
        let mut thread = attribute.name == "no_sanitize_thread";
        let mut undefined = if attribute.name == "no_sanitize_undefined" {
            UbChecks::all()
        } else {
            UbChecks::empty()
        };
        for token in attribute.arguments.unwrap_or_default() {
            let TokenType::String(StringTokenType::String(id)) = token.kind else {
                continue;
            };
            let Some(text) = self.context.literal_text_in(self.scratch, id, false) else {
                continue;
            };
            let mut note = |name: &str| match Named::of(name, !gcc) {
                | Some(Named::Address) => address = true,
                | Some(Named::Thread) => thread = true,
                | Some(Named::All) => {
                    (address, thread) = (true, true);
                    undefined = UbChecks::all();
                },
                | Some(Named::Checks(checks)) => undefined |= checks,
                | _ => {},
            };
            if gcc {
                text.split(',').for_each(&mut note);
            } else {
                note(text);
            }
        }
        let entity = self.entity_of(binding);
        let attributes = self.attributes.entity(entity);
        attributes.no_sanitize_address |= address;
        attributes.no_sanitize_thread |= thread;
        attributes.no_sanitize_undefined |= undefined;
    }

    /// `returns_nonnull` on a function returning a pointer: the result is
    /// never null. On another function GCC and Clang only warn, and the
    /// attribute has no effect.
    /// GNU extension: GCC manual, "Common Function Attributes".
    fn returns_nonnull(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let TypeKind::Function { result, .. } = self.types.nodes[self.bindings[binding].ty.index]
        else {
            return;
        };
        if self.pointer_target(result).is_none() {
            self.ignored(attribute);
            return;
        }
        let entity = self.entity_of(binding);
        let attributes = self.attributes.entity(entity);
        attributes.returns_nonnull = attributes.returns_nonnull.or(Some(attribute.source));
    }

    /// Gives every linked function that the external-symbol contract says
    /// may return twice the same retained fact as GNU `returns_twice`:
    /// glibc declares `_setjmp` and `__sigsetjmp` without the attribute, and
    /// GCC and Clang recognize these names alone. Only the external
    /// spelling counts; an internal or local function of that name is
    /// another entity. C99: §7.13 paragraph 3, p. 243; PDF p. 255 (a program
    /// may not define `setjmp` itself); §6.2.2 paragraph 4, pp. 30-31; PDF
    /// pp. 42-43.
    fn external_returns_twice(&mut self) {
        for binding in 0..self.bindings.len() {
            let data = self.bindings[binding];
            if data.kind == BindingKind::Function
                && data.linkage == Linkage::External
                && crate::builtins::returns_twice(self.context.string_cache.at(data.name.name))
            {
                let entity = self.entity_of(binding);
                self.attributes.entity(entity).returns_twice = true;
            }
        }
    }

    /// GCC's and Clang's `weakref("target")` or `weakref` beside an `alias`, on
    /// a declaration with internal linkage: another name for `target`, whose
    /// uses are weak unless this unit declares the target itself.
    /// GNU extension: GCC manual, "Common Function Attributes", weakref.
    fn weakref_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let (Subject::Function { binding, .. } | Subject::Object { binding, .. }) = subject else {
            self.ignored(attribute);
            return;
        };
        // GCC checks a bare weakref's linkage only once an alias gives it
        // a target (`finish_weakrefs`); without one it is ignored.
        let bare_gcc = attribute.arguments.is_none() && self.gcc_identity();
        if self.bindings[binding].linkage != Linkage::Internal && !bare_gcc {
            self.error(
                SemanticErrorKind::WeakrefLinkage,
                attribute.source,
                Some(self.bindings[binding].name.name),
                None,
            );
            return;
        }
        let entity = self.entity_of(binding);
        if self.bindings[binding].linkage == Linkage::Internal {
            self.attributes.entity(entity).weak = true;
        }
        // With no target, the `alias` beside it names one.
        if attribute.arguments.is_some() {
            let identity = self.function_identity(binding);
            // A weakref with a target defines its name, as an alias does:
            // GCC refuses a second one as a redefinition.
            if let Some(&previous) = self.attributes.alias_names.get(&identity)
                && previous != binding
                && self.gcc_identity()
            {
                self.error(
                    SemanticErrorKind::DuplicateDefinition,
                    self.bindings[binding].name.source_vectors,
                    Some(self.bindings[binding].name.name),
                    Some(self.bindings[previous].name.source_vectors),
                );
                return;
            }
            _ = self.attributes.alias_names.insert(identity, binding);
            let Some(target) = self.string_argument(attribute) else {
                return;
            };
            let target = self.context.string_cache.intern(target);
            self.attributes
                .weakrefs
                .push(WeakrefRequest { binding, target });
        } else {
            self.attributes
                .bare_weakrefs
                .push((binding, attribute.source));
        }
    }

    /// GCC's and Clang's `ifunc("resolver")`: a declaration whose definition
    /// is a resolver's choice when the program loads, and otherwise an
    /// alias's kin; on anything but a function it is ignored with a warning.
    /// The spelling table knows it on glibc's targets alone, as Clang does. GNU
    /// extension: GCC manual, "Common Function Attributes".
    fn ifunc_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !matches!(subject, Subject::Function { .. }) {
            self.ignored(attribute);
            return;
        }
        self.alias_attribute(subject, attribute, true);
    }

    /// GCC `alias("target")` on a declaration that is not a definition;
    /// the target is resolved when the translation unit is complete.
    fn alias_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>, ifunc: bool) {
        let Some(target) = self.string_argument(attribute) else {
            return;
        };
        let (binding, definition) = match subject {
            | Subject::Function {
                binding,
                definition,
            }
            | Subject::Object {
                binding,
                definition,
                ..
            } if self.bindings[binding].linkage != Linkage::None => (binding, definition),
            // An alias names a symbol: Clang rejects it on anything else.
            | _ => {
                let name = self.context.string_cache.intern(attribute.name);
                self.error(
                    SemanticErrorKind::AttributeSubject,
                    attribute.source,
                    Some(name),
                    None,
                );
                return;
            },
        };
        if definition {
            self.error(
                SemanticErrorKind::AliasDefinition,
                attribute.source,
                Some(self.bindings[binding].name.name),
                None,
            );
            return;
        }
        let identity = self.function_identity(binding);
        if let Some(&previous) = self.attributes.alias_names.get(&identity) {
            if previous != binding {
                self.error(
                    SemanticErrorKind::DuplicateDefinition,
                    self.bindings[binding].name.source_vectors,
                    Some(self.bindings[binding].name.name),
                    Some(self.bindings[previous].name.source_vectors),
                );
            }
            return;
        }
        _ = self.attributes.alias_names.insert(identity, binding);
        let target = self.context.string_cache.intern(target);
        self.attributes.aliases.push(AliasRequest {
            binding,
            target,
            source: attribute.source,
            // Block aliases are semantic definitions for redeclaration
            // diagnostics, but Clang never emits or resolves their targets.
            emitted: self.scopes[self.scope].kind == ScopeKind::File,
            ifunc,
            pragma: false,
        });
    }

    /// GCC `section("name")` on functions and static-storage objects. TCC
    /// places only those in the section too, but says nothing of the
    /// attribute on anything else, as a typedef or a member: it reads the
    /// attribute with the declaration's others and only a static
    /// definition looks at it (`decl_initializer_alloc` and `gen_function`
    /// in `tccgen.c`).
    fn section_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let Some(section) = self.string_argument(attribute) else {
            return;
        };
        let symbol = match subject {
            | Subject::Function { .. } => true,
            | Subject::Object { binding, .. } =>
                self.bindings[binding].duration.is_static_or_thread(),
            | _ => false,
        };
        if !symbol && self.context.configuration.compiler_identity() == CompilerIdentity::Tcc {
            return;
        }
        let Some(binding) = self.static_subject(subject, attribute, true) else {
            return;
        };
        if !crate::ir::valid_section_name(section) {
            self.refuse(UnsupportedAttribute::SectionName, attribute.source);
            return;
        }
        let entity = self.entity_of(binding);
        let previous = self.attributes.sections.get(&entity).copied();
        let written = self.attributes.entity(entity).section;
        if let (Some(written), Some(previous)) = (written, previous)
            && written != section
        {
            self.error(
                SemanticErrorKind::SectionMismatch,
                attribute.source,
                None,
                Some(previous),
            );
        }
        self.attributes.entity(entity).section = Some(section);
        _ = self.attributes.sections.insert(entity, attribute.source);
    }

    /// GCC's `tls_model`, written or carried by `copy`, under its identity:
    /// GCC's warnings where it ignores the attribute (on anything but a
    /// variable, and on a variable without thread storage duration) and its
    /// error for an argument that names no model. Otherwise it is accepted
    /// and not applied, silently as GCC accepts it: bcc chooses each access
    /// model itself, the general-dynamic one where the variable may be
    /// another module's, which is correct for every model the attribute can
    /// name. Clang's identity keeps it silently.
    /// GNU extension: GCC manual, "Common Variable Attributes", `tls_model`.
    fn gcc_tls_model(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let at = self.declaration_caret(attribute.source);
        let named = match subject {
            | Subject::Function { binding, .. }
            | Subject::Object { binding, .. }
            | Subject::Parameter(Some(binding))
            | Subject::Typedef(Some(binding)) => Some(self.bindings[binding].name.name),
            | Subject::Member(Some((_, name, _))) => Some(name.name),
            | _ => None,
        };
        let name = named.map_or("", |name| self.context.string_cache.at(name));
        let group = DiagnosticGroup::GccAttributes;
        let thread = match subject {
            | Subject::Object { binding, .. } =>
                self.bindings[binding].duration == Duration::Thread,
            | _ => {
                let message = format_in!(
                    self.scratch,
                    "'tls_model' attribute ignored because '{name}' is not a variable"
                );
                self.attribute_warning(group, message, at);
                return;
            },
        };
        if !thread {
            let message = format_in!(
                self.scratch,
                "'tls_model' attribute ignored because '{name}' does not have thread storage \
                 duration"
            );
            self.attribute_warning(group, message, at);
            return;
        }
        // A copied model was checked where it is written.
        if self.attributes.copy_filter.is_none()
            && let Some(model) = self.string_argument(attribute)
            && !matches!(
                model,
                "local-exec" | "initial-exec" | "local-dynamic" | "global-dynamic"
            )
        {
            self.attribute_refusal(
                "'tls_model' argument must be one of 'local-exec', 'initial-exec', \
                 'local-dynamic', or 'global-dynamic'",
                at,
            );
        }
    }

    /// Where GCC points a declaration's attribute diagnostics: the first
    /// token of the declaration, or `fallback` (the attribute) when the
    /// declaration has no specifiers to point at (an implicit `int`).
    pub(super) fn declaration_caret(&self, fallback: SourceVectors) -> SourceVectors {
        self.attributes
            .declaration_start
            .map(crate::translation_phases::Context::first_token_vector)
            .filter(|at| at.length() != 0)
            .unwrap_or(fallback)
    }

    /// Where GCC reports a fault of an attribute at the declaration it is
    /// written on (and Clang `nonstring`'s): its specifiers, or where an
    /// implicit `int` leaves it none, the site [`Self::enter_declaration`]
    /// chose; `fallback` (the attribute) outside a declaration. A
    /// diagnostic's range holds a token.
    /// C99: §6.7.2 paragraph 2, pp. 99-100; PDF pp. 111-112; GNU extension:
    /// GCC manual, "Attribute Syntax".
    pub(in crate::translation_phases::semantic_analysis) fn declaration_site(
        &self,
        fallback: SourceVectors,
    ) -> SourceVectors {
        match self.attributes.declaration_start {
            | Some(start) if start.length() != 0 => start,
            | Some(_) => self.attributes.implicit_int_site.unwrap_or(fallback),
            | None => fallback,
        }
    }

    /// Records the declaration whose attributes apply next: its specifiers
    /// and, where they are empty (an implicit `int`), where each compiler
    /// reports the declaration's attribute faults instead. Clang points at
    /// the declaration's first token, `first`. GCC does too when the
    /// declarator begins on that token's line, and otherwise at the first
    /// token of the declarator's line (`f(),\n    g() ...` at `g`).
    pub(in crate::translation_phases::semantic_analysis) fn enter_declaration(
        &mut self,
        specifiers: SourceVectors,
        first: SourceVectors,
        declarator: SourceVectors,
    ) {
        self.attributes.declaration_start = Some(specifiers);
        self.attributes.implicit_int_site = (specifiers.length() == 0)
            .then(|| self.implicit_int_site(first, declarator))
            .filter(|site| site.length() != 0);
    }

    fn implicit_int_site(
        &mut self,
        first: SourceVectors,
        declarator: SourceVectors,
    ) -> SourceVectors {
        let first = crate::translation_phases::Context::first_token_vector(first);
        if !self.gcc_identity() || first.length() == 0 || declarator.length() == 0 {
            return first;
        }
        let declarator = crate::translation_phases::Context::first_token_vector(declarator);
        let line = |vector: &crate::translation_phases::SourceVector| {
            (vector.source_file_index, vector.line)
        };
        if line(self.context.file_vector(first)) == line(self.context.file_vector(declarator)) {
            first
        } else {
            self.context.first_token_on_line(declarator)
        }
    }

    /// GCC `used` on functions and static-storage objects.
    fn used_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.no_arguments(attribute) {
            return;
        }
        if let Some(binding) = self.static_subject(subject, attribute, false) {
            let entity = self.entity_of(binding);
            self.attributes.entity(entity).used = true;
        }
    }

    /// GCC `visibility("default" | "hidden" | "internal" | "protected")`;
    /// `internal` is hidden, as in Clang. An entity with internal linkage
    /// has no symbol visibility: Clang accepts the attribute there silently
    /// and emits the symbol with default visibility.
    fn visibility_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let Some(value) = self.string_argument(attribute) else {
            return;
        };
        let visibility = match value {
            | "default" => Visibility::Default,
            | "hidden" | "internal" => Visibility::Hidden,
            | "protected" => Visibility::Protected,
            | _ => {
                let value = self.context.string_cache.intern(value);
                self.error(
                    SemanticErrorKind::InvalidVisibility,
                    attribute.source,
                    Some(value),
                    None,
                );
                return;
            },
        };
        match subject {
            | Subject::Function { binding, .. } | Subject::Object { binding, .. }
                if self.bindings[binding].linkage != Linkage::None =>
                if self.bindings[binding].linkage == Linkage::External {
                    let entity = self.entity_of(binding);
                    self.attributes.entity(entity).visibility = Some(visibility);
                },
            // Clang ignores visibility silently on members, parameters and
            // local variables, and with a warning on typedefs.
            | Subject::Typedef(_) => self.ignored(attribute),
            | _ => {},
        }
    }

    /// GCC `constructor`/`destructor` with an optional priority: an integer
    /// constant from 0 to 65535, where 0-100 are reserved (GCC's
    /// `-Wprio-ctor-dtor`; bundled Clang accepts any priority silently).
    fn init_attribute(
        &mut self,
        subject: Subject,
        specifier: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
        constructor: bool,
    ) {
        let name = self.context.string_cache.intern(attribute.name);
        if attribute.argument_count(self.context) > 1 {
            self.error(
                SemanticErrorKind::AttributeArguments,
                attribute.source,
                Some(name),
                None,
            );
            return;
        }
        let priority = if attribute.argument_count(self.context) == 0 {
            65_535
        } else {
            let info = specifier
                .arguments
                .iter()
                .find(|argument| argument.index == attribute.index)
                .map(|argument| self.expression_info(argument.expression));
            // An operand that is already in error, such as an undeclared
            // identifier, has its diagnostic.
            if info.is_some_and(|info| self.types.unanalyzed(info.ty)) {
                return;
            }
            let value = info.and_then(|info| info.integer.filter(|_| info.ice));
            let Some(value) = value.and_then(super::super::Integer::to_i128) else {
                self.error(
                    SemanticErrorKind::AttributeRequiresConstant,
                    attribute.source,
                    Some(name),
                    None,
                );
                return;
            };
            let Ok(priority) = u16::try_from(value) else {
                self.error(
                    SemanticErrorKind::InvalidPriority,
                    attribute.source,
                    Some(name),
                    None,
                );
                return;
            };
            if priority <= 100 {
                self.error(
                    SemanticErrorKind::ReservedPriority,
                    attribute.source,
                    Some(name),
                    None,
                );
            }
            priority
        };
        let Subject::Function { binding, .. } = subject else {
            self.ignored(attribute);
            return;
        };
        let entity = self.entity_of(binding);
        let entry = self
            .attributes
            .initializers
            .entry(entity)
            .or_insert((None, None));
        if constructor {
            entry.0 = Some(priority);
        } else {
            entry.1 = Some(priority);
        }
    }

    /// GCC `cleanup(function)` on an automatic variable: the function takes
    /// one parameter to which a pointer to the variable converts, ignoring
    /// discarded qualifiers as Clang does.
    fn cleanup_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let Subject::Object {
            binding,
            declarator,
            ..
        } = subject
        else {
            self.ignored(attribute);
            return;
        };
        let variable = self.bindings[binding];
        if variable.duration != Duration::Automatic || variable.kind != BindingKind::Object {
            self.ignored(attribute);
            return;
        }
        let name = self.context.string_cache.intern(attribute.name);
        let arguments = attribute.arguments.unwrap_or_default();
        if attribute.argument_count(self.context) != 1 {
            self.error(
                SemanticErrorKind::AttributeArguments,
                attribute.source,
                Some(name),
                None,
            );
            return;
        }
        let identifier = match arguments {
            | [token] if matches!(token.kind, TokenType::Identifier) => *token,
            | _ => {
                self.error(
                    SemanticErrorKind::CleanupNotFunction,
                    arguments
                        .first()
                        .map_or(attribute.source, |t| t.source_vectors),
                    None,
                    None,
                );
                return;
            },
        };
        let Some(entry) = self.lookup(Namespace::Ordinary, identifier.contents) else {
            self.error(
                SemanticErrorKind::UndeclaredIdentifier,
                identifier.source_vectors,
                Some(identifier.contents),
                None,
            );
            return;
        };
        let function = self.bindings[entry.binding];
        if function.kind != BindingKind::Function {
            self.error(
                SemanticErrorKind::CleanupNotFunction,
                identifier.source_vectors,
                Some(identifier.contents),
                None,
            );
            return;
        }
        // Clang cleanup requires one function, rather than resolving the
        // overload set as an ordinary source call would. Redeclarations of
        // the same mangled identity remain a single function.
        let identity = self.function_identity(entry.binding);
        let mut candidate = self.overload_previous.get(&entry.binding).copied();
        while let Some(binding) = candidate {
            let overloaded = self
                .function_extensions
                .function(entry.binding)
                .is_some_and(|contract| contract.overloadable)
                || self
                    .function_extensions
                    .function(binding)
                    .is_some_and(|contract| contract.overloadable);
            if overloaded && self.function_identity(binding) != identity {
                self.error(
                    SemanticErrorKind::CleanupOverloadSet,
                    identifier.source_vectors,
                    Some(identifier.contents),
                    Some(self.bindings[binding].name.source_vectors),
                );
                return;
            }
            candidate = self.overload_previous.get(&binding).copied();
        }
        if self.types.unanalyzed(function.ty) || self.types.unanalyzed(variable.ty) {
            return;
        }
        let TypeKind::Function { parameters, .. } = self.types.nodes[function.ty.index] else {
            return;
        };
        let [parameter] = parameters else {
            self.error(
                SemanticErrorKind::CleanupParameterCount,
                identifier.source_vectors,
                Some(identifier.contents),
                None,
            );
            return;
        };
        let parameter = self.types.non_atomic(*parameter);
        let compatible = match self.types.nodes[parameter.index] {
            | TypeKind::Pointer(target) =>
                matches!(
                    self.types.nodes[target.index],
                    TypeKind::Scalar(Scalar::Void)
                ) || self
                    .types
                    .composite(target.unqualified(), variable.ty.unqualified())
                    .is_some(),
            | _ => false,
        };
        if !compatible {
            self.error(
                SemanticErrorKind::CleanupParameterType,
                identifier.source_vectors,
                Some(identifier.contents),
                None,
            );
            return;
        }
        if let Some(contract) = self.function_extensions.function(entry.binding)
            && let Some(size) = contract.sizes.first()
        {
            // The synthetic actual is &variable, so every mode bounds its
            // entire object. VLA bounds use the retained runtime size DAG.
            // C99: §6.5.3.4p2, p. 80; PDF p. 92.
            let value = if let Some(layout) = self.types.layout(variable.ty) {
                ObjectSize::Constant(layout.size)
            } else if size.dynamic && self.variably_modified(variable.ty) {
                ObjectSize::Dynamic {
                    ty:     variable.ty,
                    offset: 0,
                    cap:    None,
                }
            } else {
                ObjectSize::Constant(if size.mode >= 2 { 0 } else { u64::MAX })
            };
            _ = self
                .function_extensions
                .cleanup_sizes
                .insert(binding, value);
        }
        // Clang asks about the function's use as it resolves it; GCC does
        // not.
        if self.context.configuration.compiler_identity().rules() == RuleSet::Clang {
            self.check_identifier_availability(
                entry.binding,
                crate::translation_phases::parsing::syntax::Identifier {
                    name:           identifier.contents,
                    source_vectors: identifier.source_vectors,
                },
            );
        }
        if let Some(contract) = self.function_extensions.function(entry.binding) {
            if let Some(message) = contract.unavailable {
                self.call_attribute_diagnostic(identifier.source_vectors, message, false);
            }
            // Cleanup bypasses enable_if candidate filtering, but diagnoses
            // the call with its actual nonnull automatic-object address.
            for predicate in contract.predicates {
                if predicate.kind != PredicateKind::Enable
                    && self
                        .cleanup_predicate_value(
                            predicate.parameters,
                            predicate.expression,
                            binding,
                        )
                        .is_some_and(|value| !value.is_zero())
                {
                    self.call_attribute_diagnostic(
                        identifier.source_vectors,
                        predicate.message,
                        predicate.kind == PredicateKind::Warning,
                    );
                }
            }
        }
        // Clang's graph destroys the object where its scope ends, which the
        // uninitialized-values graph does not model.
        self.uninitialized.unsupported = true;
        _ = self.attributes.pending_cleanups.insert(
            declarator,
            (
                binding,
                entry.binding,
                variable.name.source_vectors,
                crate::translation_phases::parsing::syntax::Identifier {
                    name:           identifier.contents,
                    source_vectors: identifier.source_vectors,
                },
            ),
        );
    }

    /// The binding of a function or static- or thread-storage object (Clang
    /// places a thread-local object in a named section too). Anything else
    /// is an error for `section`, which names a symbol's section, and a
    /// warning for `used`.
    fn static_subject(
        &mut self,
        subject: Subject,
        attribute: WrittenAttribute<'_>,
        symbol_error: bool,
    ) -> Option<usize> {
        match subject {
            | Subject::Function { binding, .. } => Some(binding),
            | Subject::Object { binding, .. }
                if matches!(
                    self.bindings[binding].duration,
                    Duration::Static | Duration::Thread
                ) =>
                Some(binding),
            | _ if symbol_error => {
                let name = self.context.string_cache.intern(attribute.name);
                self.error(
                    SemanticErrorKind::AttributeSubject,
                    attribute.source,
                    Some(name),
                    None,
                );
                None
            },
            | _ => {
                self.ignored(attribute);
                None
            },
        }
    }

    pub(super) fn ignored(&mut self, attribute: WrittenAttribute<'_>) {
        let name = self.context.string_cache.intern(attribute.name);
        self.error(
            SemanticErrorKind::IgnoredAttribute,
            attribute.source,
            Some(name),
            None,
        );
    }

    pub(super) fn no_arguments(&mut self, attribute: WrittenAttribute<'_>) -> bool {
        if attribute.arguments.is_none() {
            return true;
        }
        let name = self.context.string_cache.intern(attribute.name);
        self.error(
            SemanticErrorKind::AttributeArguments,
            attribute.source,
            Some(name),
            None,
        );
        false
    }

    /// The text of a single string-literal argument, or an error. An
    /// encoding prefix has no effect on the text, with Clang's warning.
    pub(super) fn string_argument(&mut self, attribute: WrittenAttribute<'_>) -> Option<&'tu str> {
        let arguments = attribute.arguments.unwrap_or_default();
        let mut text: Option<&str> = None;
        let mut valid = !arguments.is_empty();
        for token in arguments {
            let (id, wide) = match token.kind {
                | TokenType::String(StringTokenType::String(id)) => (id, false),
                | TokenType::String(StringTokenType::WideString(id)) => (id, true),
                | TokenType::String(StringTokenType::EncodedString(id, encoding)) =>
                    (id, encoding != LiteralEncoding::Utf8),
                | _ => {
                    valid = false;
                    break;
                },
            };
            if !matches!(token.kind, TokenType::String(StringTokenType::String(_))) {
                self.error(
                    SemanticErrorKind::UnevaluatedStringPrefix,
                    token.source_vectors,
                    None,
                    None,
                );
            }
            let Some(part) = self.context.literal_text_in(self.scratch, id, wide) else {
                valid = false;
                break;
            };
            text = Some(match text {
                | None => part,
                | Some(previous) =>
                    crate::diagnostics::format_in!(self.scratch, "{previous}{part}"),
            });
        }
        match text.filter(|_| valid) {
            | Some(text) => Some(self.types.tu.alloc_str(text)),
            | None => {
                let name = self.context.string_cache.intern(attribute.name);
                self.error(
                    SemanticErrorKind::AttributeArguments,
                    attribute.source,
                    Some(name),
                    None,
                );
                None
            },
        }
    }

    /// GCC `aligned` on a function: its requested code alignment, or the
    /// default maximum alignment without an operand.
    fn function_alignment(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        index: usize,
    ) -> Option<u64> {
        let has_operand = specifier
            .tokens
            .get(index + 1)
            .is_some_and(|token| self.context.string_cache.at(token.contents) == "(");
        let value = if has_operand {
            self.attribute_alignment(specifier, index)?
        } else {
            16
        };
        (value.is_power_of_two()
            && value <= 1 << 31
            && self.honours_alignment(value, specifier.source_vectors))
        .then_some(value)
    }

    /// Whether a declaration of the linked name `name` has an `alias`
    /// attribute; its object takes storage from the target, so no tentative
    /// definition completes it. GNU extension: GCC manual, "Common Variable
    /// Attributes", alias. C99: §6.9.2p2, p. 143; PDF p. 155.
    pub(in crate::translation_phases::semantic_analysis) fn declares_alias(
        &self,
        name: StringCacheId,
    ) -> bool {
        self.attributes.alias_names.contains_key(&name)
    }

    pub(in crate::translation_phases::semantic_analysis) fn entity_of(
        &mut self,
        binding: usize,
    ) -> EntityId {
        self.correspondence.entity(binding, self.bindings[binding])
    }

    /// The code alignment GNU `aligned` gave function `binding` so far, if
    /// any; `__alignof__` of the function reads it.
    /// GNU extension: GCC manual, "Common Function Attributes", aligned.
    pub(in crate::translation_phases::semantic_analysis) fn code_alignment(
        &mut self,
        binding: usize,
    ) -> Option<u32> {
        let entity = self.entity_of(binding);
        self.attributes
            .entities
            .get(&entity)
            .map(|attributes| attributes.code_alignment)
            .filter(|&alignment| alignment > 0)
    }

    /// Whether a declaration of function `binding` says `naked`.
    pub(in crate::translation_phases::semantic_analysis) fn declared_naked(
        &mut self,
        binding: usize,
    ) -> bool {
        let entity = self.entity_of(binding);
        self.attributes
            .entities
            .get(&entity)
            .is_some_and(|attributes| attributes.naked)
    }

    /// Whether GNU `nonstring` applies to `subject` as Clang applies it,
    /// reporting under Clang's rules where it does not: a standard
    /// `[[...]]` sequence after a declaration specifier appertains to the
    /// type, an error; one after an array declarator appertains to the
    /// array type, ignored with `-Wignored-attributes`; and a variable or
    /// member of no character array or pointer type is ignored with the
    /// same warning, at the declaration. GCC's identity notes it wherever
    /// written, as before.
    /// Clang: `handleNonStringAttr` in `clang/lib/Sema/SemaDeclAttr.cpp`.
    fn nonstring_applies(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) -> bool {
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let spelled = match attribute.namespace {
            | Some(namespace) => format_in!(self.scratch, "{namespace}::{}", attribute.name),
            | None => attribute.name,
        };
        if clang && attribute.argument_count(self.context) > 0 {
            let message = format_in!(self.scratch, "'{spelled}' attribute takes no arguments");
            self.nonstring_placement(message, None, attribute.source);
            return false;
        }
        // An attribute of a type position applies to no declaration; Clang's
        // rules report it (`Analyzer::type_position_attributes`).
        if self.attributes.type_position.is_some() {
            return false;
        }
        let ty = match subject {
            | Subject::Object { binding, .. } | Subject::Parameter(Some(binding)) =>
                self.bindings[binding].ty,
            | Subject::Member(Some((_, _, ty))) => ty,
            | Subject::Typedef(_) | Subject::Function { .. } if clang => {
                let message = format_in!(
                    self.scratch,
                    "'{spelled}' attribute only applies to variables and non-static data members"
                );
                self.nonstring_placement(
                    message,
                    Some(DiagnosticGroup::IgnoredAttributes),
                    attribute.source,
                );
                return false;
            },
            | _ => return !clang,
        };
        let mut element = ty;
        while let TypeKind::Array(inner, _) = self.types.nodes[element.index] {
            element = inner;
        }
        let element = match self.types.nodes[ty.index] {
            | TypeKind::Pointer(pointee) => pointee,
            | _ => element,
        };
        let character = matches!(
            self.types.nodes[element.index],
            TypeKind::Scalar(Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar)
        ) && (element != ty);
        if !character && clang {
            if let Some(spelling) = self.type_spelling(ty, false) {
                let message = format_in!(
                    self.scratch,
                    "'{spelled}' attribute only applies to fields or variables of character array \
                     type; type is '{spelling}'"
                );
                let at = self.declaration_site(attribute.source);
                self.nonstring_placement(message, Some(DiagnosticGroup::IgnoredAttributes), at);
            }
            return false;
        }
        character || !clang
    }

    /// Reports `attribute`, written where it appertains to a type that
    /// Clang does not take it for, in Clang's words: `ignored` with a
    /// `-Wignored-attributes` warning, else an error
    /// (`Analyzer::type_position_attributes`).
    pub(super) fn type_position_attribute(
        &mut self,
        attribute: WrittenAttribute<'_>,
        ignored: bool,
    ) {
        let spelled = match attribute.namespace {
            | Some(namespace) => format_in!(self.scratch, "{namespace}::{}", attribute.name),
            | None => attribute.name,
        };
        let (message, group) = if ignored {
            (
                format_in!(
                    self.scratch,
                    "attribute '{spelled}' ignored, because it cannot be applied to a type"
                ),
                Some(DiagnosticGroup::IgnoredAttributes),
            )
        } else {
            (
                format_in!(
                    self.scratch,
                    "'{spelled}' attribute cannot be applied to types"
                ),
                None,
            )
        };
        let spelling = self.context.string_cache.intern(spelled);
        let message = self.context.string_cache.intern(message);
        let kind = SemanticErrorKind::TypePositionAttribute(group, spelling);
        // The diagnostic fails the unit, an error or a warning `-Werror`
        // promotes, but leaves the declaration valid: Clang drops the
        // attribute and goes on checking it.
        // Clang points at the attribute with a caret alone.
        let at = self.context.retain_source_start(attribute.scope_source);
        let errors = self.semantic_errors;
        match group {
            | Some(group) => self.group_diagnostic(group, kind, at, Some(message), None),
            | None => self.error(kind, at, Some(message), None),
        }
        self.semantic_errors = errors;
    }

    /// Reports an attribute where Clang does not apply it, in Clang's
    /// words: a warning in `group`, or an error.
    fn nonstring_placement(
        &mut self,
        message: &str,
        group: Option<DiagnosticGroup>,
        source: SourceVectors,
    ) {
        let message = self.context.string_cache.intern(message);
        let kind = SemanticErrorKind::NonstringPlacement(group);
        // The diagnostic fails the unit, an error or a warning `-Werror`
        // promotes, but leaves the declaration valid: Clang drops the
        // attribute and goes on checking it.
        let errors = self.semantic_errors;
        match group {
            | Some(group) => self.group_diagnostic(group, kind, source, Some(message), None),
            | None => self.error(kind, source, Some(message), None),
        }
        self.semantic_errors = errors;
    }

    /// Notes GNU `nonstring` on `subject`, an object or a member, where it
    /// applies (`Analyzer::nonstring_applies`), for
    /// `-Wunterminated-string-initialization`
    /// (`Analyzer::unterminated_string`).
    pub(super) fn apply_nonstring(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.nonstring_applies(subject, attribute) {
            return;
        }
        let key = match subject {
            | Subject::Object { binding, .. } => Nonstring::Object(self.entity_of(binding)),
            | Subject::Member(Some((tag, name, _))) => Nonstring::Member(tag, name.name),
            | _ => return,
        };
        _ = self.attributes.nonstring.insert(key, ());
    }

    /// Whether GNU `nonstring` silences `-Wunterminated-string-initialization`
    /// for a string that initializes `holder`'s array or an element of it:
    /// the declaration the string's array belongs to, through arrays only,
    /// says it holds no string, the object's own or the member's. A string
    /// in a compound literal, or in a member no name reaches, has none.
    /// Clang: `CheckStringInit` in `clang/lib/Sema/SemaInit.cpp`, which walks
    /// up the initialized entity's array parents to a declaration.
    pub(in crate::translation_phases::semantic_analysis) fn nonstring_silences(
        &mut self,
        holder: crate::translation_phases::semantic_analysis::cl_warnings::ClTarget,
    ) -> bool {
        use crate::translation_phases::semantic_analysis::cl_warnings::ClTarget;
        let key = match holder {
            | ClTarget::Binding(binding, _) => Nonstring::Object(self.entity_of(binding)),
            | ClTarget::Member(tag, name, _) => Nonstring::Member(tag, name),
            | ClTarget::Unknown => return false,
        };
        self.attributes.nonstring.contains_key(&key)
    }

    /// A declaration of object `binding` specifies its alignment.
    pub(super) fn declares_alignment(&mut self, binding: usize) {
        let entity = self.entity_of(binding);
        self.attributes.entity(entity).declared_alignment = true;
    }

    /// Registers constructors and destructors in definition order and retains
    /// entity attributes. Alias targets are resolved after emitted ABI names.
    /// GNU extension: GCC manual, "Common Function Attributes", alias.
    pub(in crate::translation_phases::semantic_analysis) fn finish_attributes(
        &mut self,
    ) -> SymbolFacts<'tu> {
        let tu = self.types.tu;
        self.finish_copies();
        self.finish_counts();
        self.finish_weak_pragmas();
        self.finish_clones();
        self.finish_versions();
        self.finish_call_diagnostics();
        self.external_returns_twice();
        self.check_machine_entries();
        let mut init_functions = ArenaVec::new_in(tu);
        for index in 0..self.definitions.len() {
            let definition = self.definitions[index];
            if !matches!(
                definition.kind,
                super::super::DefinitionKind::Function
                    | super::super::DefinitionKind::DiscardableFunction
            ) {
                continue;
            }
            let entity = self.entity_of(definition.binding);
            let attributes = self
                .attributes
                .entities
                .get(&entity)
                .copied()
                .unwrap_or_default();
            // Diagnose emitted definitions after redeclarations have supplied
            // their final section. Unused static and inline-only bodies may
            // never be emitted; the native emitter checks any it does emit.
            // GNU extension: section attributes on ELF.
            if matches!(
                self.context.configuration.target(),
                crate::target::Target::LinuxGnu | crate::target::Target::LinuxMusl
            ) && matches!(definition.kind, super::super::DefinitionKind::Function)
                && (self.bindings[definition.binding].linkage == Linkage::External
                    || attributes.used)
                && let Some(section) = attributes.section
                && crate::target::sections::ElfSectionKind::named(section).is_bss()
            {
                let name = self.context.string_cache.intern(section);
                self.error(
                    SemanticErrorKind::BssFunction,
                    self.bindings[definition.binding].name.source_vectors,
                    Some(name),
                    None,
                );
            }
            let Some(&(constructor, destructor)) = self.attributes.initializers.get(&entity) else {
                continue;
            };
            let binding = self.bindings[definition.binding];
            if let TypeKind::Function {
                parameters,
                variadic,
                ..
            } = self.types.nodes[binding.ty.index]
                && (!parameters.is_empty() || variadic)
            {
                self.refuse(
                    UnsupportedAttribute::InitFunctionParameters,
                    binding.name.source_vectors,
                );
            }
            for (priority, kind) in [
                (constructor, InitFunctionKind::Constructor),
                (destructor, InitFunctionKind::Destructor),
            ] {
                if let Some(priority) = priority {
                    init_functions.push(InitFunctionFacts {
                        kind,
                        priority,
                        binding: definition.binding,
                    });
                }
            }
        }
        let mut entities = ArenaMap::with_hasher_in(FxBuildHasher, tu);
        entities.extend(self.attributes.entities.iter().map(|(&k, &v)| (k, v)));
        SymbolFacts {
            entities,
            conventions: tu.alloc_slice_copy(&self.attributes.conventions),
            init_functions: init_functions.leak(),
            aliases: &[],
            weakrefs: &[],
            refusals: tu.alloc_slice_copy(&self.attributes.refusals),
        }
    }

    /// `#pragma weak NAME` makes the external entity `NAME` weak: its
    /// definition yields to a strong one at link time and an undefined
    /// reference may stay undefined, as GNU `weak` does (gnulib's check
    /// whether imported symbols can be declared weak links a call of an
    /// undefined function that only the pragma makes weak). GCC applies the
    /// pragma wherever it appears; Clang leaves strong a definition it has
    /// emitted before the pragma (`void f(void) {}` then `#pragma weak f`),
    /// and applies only the pragmas in `applied` (`weak_pragmas.rs`).
    /// GNU extension: GCC manual, "Weak Pragmas".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Weak-Pragmas.html>
    pub(super) fn apply_weak_pragmas(&mut self, applied: Option<&ArenaMap<'_, StringCacheId, ()>>) {
        let gcc = self.gcc_identity();
        for index in 0..self.context.weak_pragmas.len() {
            let (_, name, _) = self.context.weak_pragmas[index];
            if applied.is_some_and(|applied| !applied.contains_key(&name)) {
                continue;
            }
            if !gcc
                && self
                    .functions
                    .emission
                    .defined_before_weak_pragma
                    .contains_key(&name)
            {
                continue;
            }
            for binding in 0..self.bindings.len() {
                if self.bindings[binding].name.name != name {
                    continue;
                }
                match self.bindings[binding].linkage {
                    | Linkage::External => {
                        let entity = self.entity_of(binding);
                        self.attributes.entity(entity).weak = true;
                    },
                    // GCC: "weak declaration of 'f' must be public", for a
                    // `static` declaration before the pragma; Clang leaves
                    // the entity as it is.
                    | Linkage::Internal
                        if gcc
                            && self
                                .functions
                                .emission
                                .declared_before_weak_pragma
                                .contains_key(&name) =>
                    {
                        self.error(
                            SemanticErrorKind::WeakInternal,
                            self.bindings[binding].name.source_vectors,
                            Some(name),
                            None,
                        );
                        break;
                    },
                    | _ => {},
                }
            }
        }
    }

    /// Resolves target strings against emitted symbols after ABI finalization.
    /// Semantic overload identities are deliberately not linker spellings.
    /// Resolves each `weakref`, whose target need not exist: a declaration of
    /// it in this unit makes the uses ordinary ones. A bare `weakref` takes the
    /// `alias` beside it, and under GCC's rules also one on a redeclaration
    /// (`static f __attribute__ ((weakref)); extern f __attribute__ ((alias
    /// ("g")));`, as GCC's `attr-weakref-1` declares), whose target therefore
    /// need not be defined either. Clang requires that `alias` on the same
    /// declaration, and without one GCC is left with a declaration.
    fn finish_weakrefs(&mut self, symbols: &mut SymbolFacts<'tu>) {
        let tu = self.types.tu;
        for index in 0..self.attributes.bare_weakrefs.len() {
            let (binding, source) = self.attributes.bare_weakrefs[index];
            let entity = self.entity_of(binding);
            let gcc = self.gcc_identity();
            let mut alias = None;
            for position in 0..self.attributes.aliases.len() {
                let declared = self.attributes.aliases[position].binding;
                if declared == binding || gcc && self.entity_of(declared) == entity {
                    alias = Some(position);
                    break;
                }
            }
            match alias {
                | Some(_) if self.bindings[binding].linkage != Linkage::Internal => self.error(
                    SemanticErrorKind::WeakrefLinkage,
                    source,
                    Some(self.bindings[binding].name.name),
                    None,
                ),
                | Some(alias) => {
                    let request = self.attributes.aliases.remove(alias);
                    self.attributes.weakrefs.push(WeakrefRequest {
                        binding,
                        target: request.target,
                    });
                },
                | None if !self.gcc_identity() => self.error(
                    SemanticErrorKind::WeakrefAlias,
                    source,
                    Some(self.bindings[binding].name.name),
                    None,
                ),
                | None => {
                    // Once per entity, and not where another declaration's
                    // `weakref ("target")` gives it a target.
                    let entity = self.entity_of(binding);
                    let mut named = false;
                    for request in 0..self.attributes.weakrefs.len() {
                        let other = self.attributes.weakrefs[request].binding;
                        named |= self.entity_of(other) == entity;
                    }
                    for earlier in 0..index {
                        let other = self.attributes.bare_weakrefs[earlier].0;
                        named |= self.entity_of(other) == entity;
                    }
                    if !named {
                        self.error(
                            SemanticErrorKind::WeakrefWithoutAlias,
                            source,
                            Some(self.bindings[binding].name.name),
                            None,
                        );
                    }
                },
            }
        }
        let mut weakrefs = ArenaVec::new_in(tu);
        let mut cycle_reported = false;
        for index in 0..self.attributes.weakrefs.len() {
            let request = self.attributes.weakrefs[index];
            let cycle = self.weakref_cycle(request.target);
            if cycle && self.gcc_identity() && !cycle_reported {
                cycle_reported = true;
                self.error(
                    SemanticErrorKind::AliasCycle,
                    self.bindings[request.binding].name.source_vectors,
                    Some(self.bindings[request.binding].name.name),
                    None,
                );
            }
            // A target this unit only declares is what the weakref names, and
            // so stays weak unless something else refers to it. One in a cycle
            // has nothing to reach, which Clang leaves to the run.
            let target = self
                .linked_entity(request.target)
                .filter(|&(target, defined)| {
                    !cycle
                        && target != request.binding
                        && (defined || self.is_weakref_name(self.bindings[target].name.name))
                })
                .map(|(target, _)| target);
            weakrefs.push(WeakrefFacts {
                binding: request.binding,
                name: request.target,
                target,
            });
        }
        symbols.weakrefs = weakrefs.leak();
    }

    /// Whether a declaration of `name` is itself a `weakref`.
    fn is_weakref_name(&self, name: StringCacheId) -> bool {
        self.attributes
            .weakrefs
            .iter()
            .any(|request| self.bindings[request.binding].name.name == name)
    }

    /// Whether following `weakref`s from `name` never reaches anything else.
    fn weakref_cycle(&self, mut name: StringCacheId) -> bool {
        for _ in 0..=self.attributes.weakrefs.len() {
            let next = self
                .attributes
                .weakrefs
                .iter()
                .find(|request| self.bindings[request.binding].name.name == name);
            let Some(next) = next else {
                return false;
            };
            name = next.target;
        }
        true
    }

    pub(in crate::translation_phases::semantic_analysis) fn finish_aliases(
        &mut self,
        symbols: &mut SymbolFacts<'tu>,
    ) {
        self.finish_weakrefs(symbols);
        if self.attributes.aliases.is_empty() {
            return;
        }
        let tu = self.types.tu;
        let mut aliases = ArenaVec::new_in(tu);
        let names = self.alias_symbols();
        let clang_rules = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let labels = self.assembler_labels();
        for index in 0..self.attributes.aliases.len() {
            let request = self.attributes.aliases[index];
            let alias = self.bindings[request.binding];
            // A pragma's alias whose name the unit defines, an `inline` body
            // included; Clang's alias takes a tentative definition after it
            // in, as GCC does not.
            if self
                .linked_entity(self.function_identity(request.binding))
                .is_some_and(|(_, defined)| defined)
                || request.pragma
                    && if clang_rules {
                        self.has_body_or_initializer(request.binding)
                    } else {
                        self.has_any_definition(request.binding)
                    }
            {
                self.error(
                    SemanticErrorKind::AliasDefinition,
                    request.source,
                    Some(alias.name.name),
                    None,
                );
                continue;
            }
            // Clang's alias of a pragma keeps its own name where a later
            // declaration gives the name an assembler label, which bcc
            // refuses by name.
            if request.pragma
                && clang_rules
                && labels.contains_key(&self.function_identity(request.binding))
            {
                self.refuse(UnsupportedAttribute::WeakPragmaAliasLabel, request.source);
                continue;
            }
            // Both compilers resolve an alias as they generate code.
            if !request.emitted || self.context.configuration.syntax_only() {
                continue;
            }
            let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
            let (target, indirect) = match names.resolve(request.target) {
                // Clang's multiversioned function is an indirect function,
                // which no alias may name.
                | Ok((target, _)) if clang && self.has_clones(target) => {
                    self.error(SemanticErrorKind::AliasTarget, request.source, None, None);
                    continue;
                },
                | Ok(resolved) => resolved,
                | Err(SemanticErrorKind::AliasTarget) if request.ifunc && clang => {
                    self.error(SemanticErrorKind::IfuncTarget, request.source, None, None);
                    continue;
                },
                // A version's symbol, which Clang's alias may name.
                | Err(SemanticErrorKind::AliasTarget) if self.names_version(request.target) => {
                    self.refuse_version_alias(request.source);
                    continue;
                },
                // An alias of a pragma's alias bcc refused by name is
                // refused with it.
                | Err(SemanticErrorKind::AliasTarget)
                    if request.pragma && self.weak_alias_refused(request.target) =>
                {
                    self.refuse(UnsupportedAttribute::WeakPragmaAlias, request.source);
                    continue;
                },
                | Err(kind) => {
                    self.error(kind, request.source, None, None);
                    continue;
                },
            };
            // An `ifunc` whose resolver is itself an indirect function:
            // Clang wants a definition; GCC takes the indirect function as
            // the resolver, so its type must return a pointer.
            if request.ifunc
                && let Some(resolver) = indirect
            {
                let returns_pointer = match self.types.nodes[self.bindings[resolver].ty.index] {
                    | TypeKind::Function { result, .. } =>
                        matches!(self.types.nodes[result.index], TypeKind::Pointer(_)),
                    | _ => false,
                };
                if clang || !returns_pointer {
                    self.error(
                        if clang {
                            SemanticErrorKind::IfuncTarget
                        } else {
                            SemanticErrorKind::IfuncResolver
                        },
                        request.source,
                        None,
                        Some(self.bindings[resolver].name.source_vectors),
                    );
                    continue;
                }
                aliases.push(AliasFacts {
                    binding: request.binding,
                    target,
                    source: request.source,
                    ifunc: true,
                });
                continue;
            }
            // An alias of a GNU indirect function is another name for it,
            // which GCC and Clang emit as one more indirect function symbol
            // with the same resolver; its type is the function's, not the
            // resolver's.
            // GNU extension: GCC manual, "Common Function Attributes",
            // alias/ifunc.
            let request = AliasRequest {
                ifunc: request.ifunc || indirect.is_some(),
                ..request
            };
            let definition = self.bindings[indirect.unwrap_or(target)];
            let function = alias.kind == BindingKind::Function;
            if function != (definition.kind == BindingKind::Function) {
                self.error(
                    SemanticErrorKind::AliasKind,
                    request.source,
                    None,
                    Some(definition.name.source_vectors),
                );
                continue;
            }
            // A resolver returns the function to call, and its type says
            // nothing else has to match the declaration's.
            if request.ifunc && indirect.is_none() {
                let resolver = self.bindings[target].ty;
                let returns_pointer = match self.types.nodes[resolver.index] {
                    | TypeKind::Function { result, .. } =>
                        matches!(self.types.nodes[result.index], TypeKind::Pointer(_)),
                    | _ => false,
                };
                if !returns_pointer {
                    self.error(
                        SemanticErrorKind::IfuncResolver,
                        request.source,
                        None,
                        Some(definition.name.source_vectors),
                    );
                    continue;
                }
                aliases.push(AliasFacts {
                    binding: request.binding,
                    target,
                    source: request.source,
                    ifunc: true,
                });
                continue;
            }
            // An alias of a thread-local object is itself thread-local, as
            // Clang emits it. Clang also accepts an alias whose storage
            // duration differs from its target's and emits an alias that
            // addresses the wrong storage (one copy per thread or one shared
            // copy), so bcc refuses it.
            // C11: §6.2.4p4, p. 38; PDF p. 56.
            if (alias.duration == Duration::Thread) != (definition.duration == Duration::Thread) {
                self.refuse(UnsupportedAttribute::AliasThreadLocal, request.source);
                continue;
            }
            if function
                && !self.types.unanalyzed(alias.ty)
                && !self.types.unanalyzed(definition.ty)
                && self.types.composite(alias.ty, definition.ty).is_none()
            {
                self.error(
                    SemanticErrorKind::AliasTypeMismatch,
                    request.source,
                    None,
                    Some(definition.name.source_vectors),
                );
            }
            aliases.push(AliasFacts {
                binding: request.binding,
                target,
                source: request.source,
                ifunc: request.ifunc,
            });
        }
        symbols.aliases = aliases.leak();
        symbols.refusals = tu.alloc_slice_copy(&self.attributes.refusals);
    }

    /// DLL storage depends on generated references in alias and initialization
    /// roots, which are known only after aliases resolve to emitted names.
    pub(in crate::translation_phases::semantic_analysis) fn finish_emitted_attributes(
        &mut self,
        symbols: &mut SymbolFacts<'tu>,
    ) {
        self.finish_dll_references(symbols);
        self.finish_dll();
        symbols
            .entities
            .extend(self.attributes.entities.iter().map(|(&k, &v)| (k, v)));
    }

    pub(super) fn alias_bindings(&self) -> impl Iterator<Item = usize> + '_ {
        self.attributes
            .aliases
            .iter()
            .filter(|request| request.emitted)
            .map(|request| request.binding)
    }

    /// Provisional targets make alias-reachable bodies participate in ABI
    /// numbering before unused declarations. Final validation follows naming.
    pub(super) fn alias_targets(&self) -> ArenaVec<'s, (usize, usize)> {
        let names = self.alias_symbols();
        let mut targets = ArenaVec::new_in(self.scratch);
        for request in &self.attributes.aliases {
            if request.emitted
                && let Ok((target, _)) = names.resolve(request.target)
            {
                targets.push((request.binding, target));
            }
        }
        targets
    }

    /// The symbols aliases may name, by their linker spellings: an
    /// assembler label replaces the name it labels, as GCC and Clang both
    /// resolve an alias's target and emit its own name by the symbol, not by
    /// the C identifier (`int x __asm__ ("y")` is the target `"y"`, and
    /// `"x"` names nothing).
    /// GNU extension: GCC manual, "Common Function Attributes", `alias`, and
    /// "Asm Labels".
    fn alias_symbols(&self) -> AliasSymbols<'s> {
        let mut names = AliasSymbols {
            aliases:     ArenaMap::with_hasher_in(FxBuildHasher, self.scratch),
            definitions: ArenaMap::with_hasher_in(FxBuildHasher, self.scratch),
        };
        let labels = self.assembler_labels();
        for request in &self.attributes.aliases {
            if request.emitted
                && let Some(name) = self.alias_symbol(request.binding, &labels)
            {
                _ = names.aliases.insert(
                    name,
                    (request.target, request.ifunc.then_some(request.binding)),
                );
            }
        }
        for (binding, data) in self.bindings.iter().enumerate() {
            if data.linkage != Linkage::None
                && let Some((latest, defined)) = self.linked_entity(self.function_identity(binding))
                && let Some(name) = self.alias_symbol(latest, &labels)
            {
                // Entities of other C names may share a symbol (`int f
                // (void) __asm__ ("g")` and `extern int g (void)`): the
                // definition is the symbol's, whichever is declared last.
                let entry = names.definitions.entry(name).or_insert((latest, defined));
                if defined && !entry.1 {
                    *entry = (latest, defined);
                }
            }
        }
        names
    }

    /// The assembler label of each linked entity that has one, by its
    /// identity: the first, as entity facts keep it; `None` for a label no
    /// alias names, whose text was never interned.
    pub(super) fn assembler_labels(&self) -> ArenaMap<'s, StringCacheId, Option<StringCacheId>> {
        let mut labels = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        for request in &self.symbol_requests {
            let Some((declarator, name)) = request.label() else {
                continue;
            };
            let Some(binding) = self.correspondence.binding_of(declarator) else {
                continue;
            };
            if self.bindings[binding].linkage == Linkage::None {
                continue;
            }
            _ = labels
                .entry(self.function_identity(binding))
                .or_insert_with(|| self.context.string_cache.get_id_from_string(name));
        }
        labels
    }

    /// The symbol `binding` is emitted as: its assembler label, its ABI
    /// name or its identifier. `None` for a label no alias can name.
    fn alias_symbol(
        &self,
        binding: usize,
        labels: &ArenaMap<'s, StringCacheId, Option<StringCacheId>>,
    ) -> Option<StringCacheId> {
        let identity = self.function_identity(binding);
        if let Some(&label) = labels.get(&identity) {
            return label;
        }
        Some(
            self.function_extensions
                .abi_names
                .get(&identity)
                .copied()
                .unwrap_or(self.bindings[binding].name.name),
        )
    }
}

/// Linker spellings, independent of the semantic identities that merge C
/// declarations. Following at most one edge per alias detects every cycle.
struct AliasSymbols<'s> {
    /// Each alias's target, and the alias's binding if it is an indirect
    /// function, whose target is its resolver.
    aliases:     ArenaMap<'s, StringCacheId, (StringCacheId, Option<usize>)>,
    definitions: ArenaMap<'s, StringCacheId, (usize, bool)>,
}

impl AliasSymbols<'_> {
    /// The definition `name` finally names, and the first indirect function
    /// on the way, whose resolver that definition is.
    fn resolve(
        &self,
        mut name: StringCacheId,
    ) -> Result<(usize, Option<usize>), SemanticErrorKind> {
        let mut indirect = None;
        for _ in 0..=self.aliases.len() {
            if let Some(&(next, ifunc)) = self.aliases.get(&name) {
                indirect = indirect.or(ifunc);
                name = next;
            } else {
                return match self.definitions.get(&name) {
                    | Some(&(target, true)) => Ok((target, indirect)),
                    | _ => Err(SemanticErrorKind::AliasTarget),
                };
            }
        }
        Err(SemanticErrorKind::AliasCycle)
    }
}

/// Whether an attribute that a redeclaration adds after the definition is
/// ignored, as Clang's `checkNewAttributesAfterDef` does. Type attributes
/// (layouts, conventions and `noreturn`, which Clang keeps in the function
/// type) still apply; a late `alias` is the alias-definition error.
fn follows_definition(rule: Rule, name: &str) -> bool {
    !matches!(
        rule,
        Rule::Representation
            | Rule::TransparentUnion
            | Rule::Convention(_)
            | Rule::Interrupt
            | Rule::NoCallerSaved
            | Rule::RecordLayout
            | Rule::Alias
            | Rule::CallDiagnostic
            | Rule::Copy
    ) && name != "noreturn"
}

/// What one declaration writes of `target_clones` and the inlining
/// attributes.
#[derive(Clone, Copy, Default)]
pub(super) struct DeclarationClones {
    /// The first inlining attribute written, `noinline` or `always_inline`
    /// as spelled.
    pub(super) inlining: Option<StringCacheId>,
    /// Whether Clang's refusal of the two together was reported: once a
    /// declaration.
    pub(super) reported: bool,
    /// Whether `target_clones` is written.
    pub(super) clones:   bool,
}

/// Attribute work in semantic scratch.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact about the list or declaration being checked."
)]
pub(in crate::translation_phases::semantic_analysis) struct AttributeState<'tu, 's> {
    /// Specifier lists already checked by name, by address.
    pub(in crate::translation_phases::semantic_analysis) checked: ArenaMap<'s, usize, ()>,
    /// The list being checked is a statement's: the statement it marks.
    pub(in crate::translation_phases::semantic_analysis) on_statement: Option<SourceVectors>,
    /// The list being checked is among declaration specifiers.
    pub(in crate::translation_phases::semantic_analysis) in_specifiers: bool,
    /// The declaration being checked declares only what no convention
    /// among its specifiers reaches a function type in
    /// (`Analyzer::convention_target_warnings_withheld`).
    pub(in crate::translation_phases::semantic_analysis) objects_only: bool,
    /// The list being checked follows the name or a suffix of a declarator
    /// that gives its entity
    /// no function type a convention there applies to
    /// (`Analyzer::declarator_reaches_function`).
    pub(in crate::translation_phases::semantic_analysis) after_object: bool,
    /// The declaration specifiers being checked give a type a convention
    /// in a standard list after them reaches a function through
    /// (`Analyzer::specifier_type_convention`): a typedef name of one, or
    /// `typeof`.
    pub(in crate::translation_phases::semantic_analysis) specifier_function: bool,
    /// The list being checked follows a `*` of the declarator.
    pub(in crate::translation_phases::semantic_analysis) pointer_level: bool,
    /// Where GCC places a warning about a type attribute after the
    /// declaration's tag specifier: the tag's name.
    pub(in crate::translation_phases::semantic_analysis) gcc_tag_site: Option<SourceVectors>,
    /// The typedef name among the specifiers being checked, with its type,
    /// by which Clang names a type it derives (`'p2 *' (aka 'int ***')`).
    /// The lists being checked are a structure's, union's or enumeration's
    /// own (before the tag, or after the body).
    pub(in crate::translation_phases::semantic_analysis) tag_lists: bool,
    pub(in crate::translation_phases::semantic_analysis) specifier_sugar:
        Option<(TypeId, StringCacheId)>,
    /// Under GCC's identity, where the first `ms_abi` among the specifiers
    /// of the declaration being checked stands (file, offset), after which
    /// GCC says nothing of `cdecl` and the other x86-32 conventions.
    pub(in crate::translation_phases::semantic_analysis) gcc_ms_abi: Option<(u32, u32)>,
    /// Whether a declarator of the declaration being analyzed has taken
    /// Clang's GNU `device_kernel` from its specifiers.
    pub(in crate::translation_phases::semantic_analysis) device_kernel_taken: bool,
    /// Whether no declarator of the declaration being analyzed writes a
    /// function, where Clang reads a convention among the specifiers once
    /// only, for the declaration, not again for a function type.
    pub(in crate::translation_phases::semantic_analysis) no_function_declarator: bool,
    /// The attribute lists written in a type name (a cast's, `sizeof`'s, a
    /// compound literal's), by address, outside its parameters: Clang
    /// ignores a declaration attribute there (`device_kernel`).
    pub(in crate::translation_phases::semantic_analysis) type_name_lists: ArenaMap<'s, usize, ()>,
    /// What the declaration being applied writes of `target_clones` and
    /// the inlining attributes, which Clang refuses together on one
    /// declaration only (`target_clones.rs`).
    pub(super) declaration: DeclarationClones,
    /// Under GCC's identity, each entity's written attribute lists, for a
    /// later `copy` naming it (`copy.rs`).
    pub(super) written_lists: ArenaMap<'s, EntityId, &'s super::copy::WrittenList<'tu, 's>>,
    /// Under GCC's identity, each list with a `copy`, by address, where
    /// written; and those a case bcc carries handled (`copy.rs`).
    pub(super) copy_lists: ArenaVec<'s, super::copy::CopyList>,
    pub(super) copy_handled: ArenaMap<'s, usize, ()>,
    /// Under GCC's identity, the GNU lists, by address, written where GCC
    /// gives `copy` to a type: after a `*` and at the start of a
    /// parenthesized declarator (`copy.rs`).
    pub(super) copy_type_lists: ArenaMap<'s, usize, ()>,
    /// Under GCC's identity, the lists after a `*`, of either syntax, whose
    /// pointer type a `copy` naming a function leaves alone; and the lists
    /// written where they type the declared function's own type, which a
    /// `copy` naming a function that does not return makes not return
    /// (`copy.rs`).
    pub(super) copy_pointer_lists: ArenaMap<'s, usize, ()>,
    pub(super) copy_function_lists: ArenaMap<'s, usize, ()>,
    /// Under GCC's identity, the lists that type a function type, the
    /// declared function's own or another (`copy.rs`).
    pub(super) copy_function_type_lists: ArenaMap<'s, usize, ()>,
    /// Under GCC's identity, the lists of a structure or union (true) or an
    /// enumeration (false) specifier, which GCC gives to that type.
    pub(super) copy_tag_lists: ArenaMap<'s, usize, bool>,
    /// Under GCC's identity, GNU lists inside a parenthesized declarator
    /// after its name or pointer, which GCC's grammar does not take: a
    /// `copy` there is refused (`copy.rs`).
    pub(super) copy_unplaced_lists: ArenaMap<'s, usize, ()>,
    /// Under GCC's identity, what the type of each function's or
    /// variable's declarations carries, merged by entity, and of each
    /// typedef, by binding; the tag each structure, union or enumeration
    /// specifier names, by address, and the attributes each tag's lists
    /// write (`copy/marks.rs`).
    pub(super) copy_marks: ArenaMap<'s, EntityId, &'s [super::copy::TypeMark<'s>]>,
    pub(super) copy_typedef_marks: ArenaMap<'s, usize, &'s [super::copy::TypeMark<'s>]>,
    pub(super) copy_tag_specifiers: ArenaMap<'s, usize, usize>,
    pub(super) copy_tag_names: ArenaMap<'s, usize, &'s [&'s str]>,
    /// While a declaration's marks are recorded, the function or variable
    /// it declares (`copy/marks.rs`).
    pub(super) copy_marking: Option<EntityId>,
    /// Under GCC's identity, each typedef's own attribute lists, and the
    /// alignment the typedef a function's or variable's declaration
    /// specifiers name asks for, by entity (`copy/marks.rs`).
    pub(super) copy_typedef_lists: ArenaMap<'s, usize, &'s [&'tu AttributeSpecifier<'tu>]>,
    pub(super) copy_specifier_alignments: ArenaMap<'s, EntityId, u32>,
    /// Counts untagged records name without declaring them, which a record
    /// taking one as an anonymous member may declare (`counted_by.rs`).
    pub(super) pending_counts: ArenaVec<'s, super::counted_by::PendingCount>,
    /// While `copy` applies a declaration's lists to another, the names it
    /// carries; every other attribute of those lists is passed over.
    pub(super) copy_filter: Option<&'s [&'s str]>,
    pub(in crate::translation_phases::semantic_analysis) refusals: ArenaVec<'s, AttributeRefusal>,
    pub(in crate::translation_phases::semantic_analysis) conventions:
        ArenaVec<'s, super::super::ConventionFacts>,
    pub(super) entities: ArenaMap<'s, EntityId, EntityAttributes<'tu>>,
    /// Whether any entity has `interrupt` or `no_caller_saved_registers` yet:
    /// until one does, a call has nothing to check.
    pub(super) machine_entries: bool,
    pub(super) call_diagnostics:
        ArenaMap<'s, (usize, usize), super::call_diagnostics::ParsedDiagnostic>,
    sections: ArenaMap<'s, EntityId, SourceVectors>,
    /// Constructor and destructor priorities requested for an entity.
    initializers: ArenaMap<'s, EntityId, (Option<u16>, Option<u16>)>,
    pub(super) aliases: ArenaVec<'s, AliasRequest>,
    weakrefs: ArenaVec<'s, WeakrefRequest>,
    bare_weakrefs: ArenaVec<'s, (usize, SourceVectors)>,
    /// Stable linked semantic identities with an alias request, one each.
    pub(super) alias_names: ArenaMap<'s, StringCacheId, usize>,
    /// The objects declared GNU `nonstring`, and the records with a member
    /// that is.
    pub(super) nonstring: ArenaMap<'s, Nonstring, ()>,
    /// The `#pragma weak` lines analysis has reached (`weak_pragmas.rs`).
    pub(super) weak: super::weak_pragmas::WeakPragmaState<'s>,
    /// Validated cleanups by declarator identity, waiting for the end of
    /// their declarator's initializer, with the attribute's use of the
    /// function.
    pending_cleanups: ArenaMap<
        's,
        usize,
        (
            usize,
            usize,
            SourceVectors,
            crate::translation_phases::parsing::syntax::Identifier,
        ),
    >,
    /// Gotos written in the initializers of cleanup variables, by statement
    /// address, with each such variable.
    pub(in crate::translation_phases::semantic_analysis) initializing_jumps:
        ArenaVec<'s, (usize, usize)>,
    /// The attribute names written on an entity's declarations up to and
    /// including its definition.
    before_definition: ArenaMap<'s, (EntityId, StringCacheId), ()>,
    /// The DLL attributes of the declaration being processed (`dll.rs`).
    pub(super) pending_dll: ArenaVec<'s, (DllStorage, SourceVectors)>,
    /// The declaration that last wrote each entity's `target`
    /// (`function_target.rs`).
    pub(super) targets: ArenaMap<'s, EntityId, super::function_target::TargetWriter<'s>>,
    /// Under Clang's identity, the first attribute each function entity was
    /// given that Clang refuses beside `target_clones`, and where
    /// (`target_clones.rs`).
    pub(super) clone_blockers: ArenaMap<'s, EntityId, (&'s str, SourceVectors)>,
    /// Clang's `target` multiversioning (`target_versions.rs`).
    pub(in crate::translation_phases::semantic_analysis) versions:
        super::target_versions::VersionState<'s>,
    /// Each entity's DLL storage so far.
    pub(super) dll: ArenaMap<'s, EntityId, DllState>,
    /// Where the declaration whose attributes apply begins, which GCC
    /// reports a `format` attribute's faults at.
    pub(in crate::translation_phases::semantic_analysis) declaration_start: Option<SourceVectors>,
    /// Where that declaration's attribute faults are reported when an
    /// implicit `int` leaves it no specifiers
    /// ([`Analyzer::enter_declaration`]).
    pub(in crate::translation_phases::semantic_analysis) implicit_int_site: Option<SourceVectors>,
    /// Where the declaration or definition being analyzed begins, at whose
    /// first token GCC reports an attribute it ignores or does not know.
    pub(in crate::translation_phases::semantic_analysis) gcc_site: Option<SourceVectors>,
    /// Whether the attribute list being applied is a standard `[[...]]`
    /// sequence that appertains to a type rather than to the declared
    /// entity (`Analyzer::type_attribute_lists`), where Clang does not
    /// apply `nonstring`: `Some(true)` after a declaration specifier,
    /// `Some(false)` after an array or function declarator.
    pub(super) type_position: Option<bool>,
    /// The attribute lists of a type position already given their verdict
    /// (`Analyzer::type_position_verdict`), by address: the declarators of
    /// one declaration share a list, and the declaration and the list's own
    /// check both reach it.
    pub(super) type_lists_reported: ArenaMap<'s, usize, ()>,
    /// The `optimize` lists of the declaration being analyzed, a pragma's
    /// first (`optimize.rs`).
    pub(super) optimize_texts: ArenaVec<'s, super::optimize::OptimizeText<'s>>,
    /// Whether the declaration whose attributes apply writes `static`,
    /// which GCC's `weak` and `weakref` rules read.
    pub(in crate::translation_phases::semantic_analysis) declaration_static: bool,
    /// The `format` attributes of function pointers and members that
    /// point to functions (`formats.rs`).
    pub(super) pointer_formats: ArenaMap<'s, FormatHolder, FormatAttribute>,
    /// The `alloc_size` attributes of functions, of pointers and members
    /// that point to them, and of typedefs of either (`alloc_size.rs`).
    pub(super) alloc_sizes: ArenaMap<'s, FormatHolder, super::super::facts::AllocSize>,
    /// Each function's `nonnull` attributes in the order Clang keeps them
    /// on its latest declaration: those of earlier declarations first, and
    /// each declaration's in source order (`Decl::addAttr` puts inherited
    /// attributes first; `NonNullAttr` inherits even when present).
    pub(super) nonnull: ArenaMap<'s, EntityId, &'s [super::nonnull::NonnullAttribute<'s>]>,
    /// Where Clang's `nonnull` was first written on the parameter whose
    /// attributes are being applied.
    pub(in crate::translation_phases::semantic_analysis) parameter_nonnull: Option<SourceVectors>,
    /// Where Clang's `nonnull` was first written on each parameter binding
    /// itself, which is all that makes the parameter of a prototype
    /// nonnull: its declaration has no function yet.
    pub(in crate::translation_phases::semantic_analysis) own_nonnull:
        ArenaMap<'s, usize, SourceVectors>,
    /// The parameters an assignment writes or whose address `&` takes, as
    /// written, without parentheses: Clang stops calling a `nonnull` one
    /// nonnull from then on (`RecordModifiableNonNullParam` in
    /// `SemaExpr.cpp`, `FunctionScopeInfo::ModifiedNonNullParams`).
    pub(super) modified_parameters: ArenaSet<'s, usize>,
    /// The `deprecated` and `unavailable` attributes (`availability.rs`).
    pub(in crate::translation_phases::semantic_analysis) availability:
        super::availability::AvailabilityState<'s>,
    /// The `nodiscard` and `warn_unused_result` attributes (`discard.rs`).
    pub(super) discard: super::discard::DiscardState<'s>,
}

/// What holds a function pointer's `format` or `alloc_size` attribute: a
/// linked object's (or function's) entity, an unlinked object, parameter or
/// typedef, or a member of a tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::translation_phases::semantic_analysis) enum FormatHolder {
    Entity(EntityId),
    Binding(usize),
    Member(usize, StringCacheId),
}

impl<'tu, 's> AttributeState<'tu, 's> {
    /// A constructor or destructor is retained at its definition.
    pub(in crate::translation_phases::semantic_analysis) fn init_function(
        &self,
        entity: EntityId,
    ) -> bool {
        self.initializers.contains_key(&entity)
    }

    pub(in crate::translation_phases::semantic_analysis) fn new(scratch: &'s Bump) -> Self {
        Self {
            checked: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            on_statement: None,
            in_specifiers: false,
            objects_only: false,
            after_object: false,
            specifier_function: false,
            pointer_level: false,
            gcc_tag_site: None,
            specifier_sugar: None,
            tag_lists: false,
            gcc_ms_abi: None,
            device_kernel_taken: false,
            no_function_declarator: false,
            type_name_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            declaration: DeclarationClones::default(),
            written_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_filter: None,
            copy_lists: ArenaVec::new_in(scratch),
            copy_handled: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_type_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_pointer_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_function_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_function_type_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_tag_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_unplaced_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_marks: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_typedef_marks: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_tag_specifiers: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_tag_names: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_marking: None,
            copy_typedef_lists: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            copy_specifier_alignments: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            pending_counts: ArenaVec::new_in(scratch),
            refusals: ArenaVec::new_in(scratch),
            conventions: ArenaVec::new_in(scratch),
            entities: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            machine_entries: false,
            call_diagnostics: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            sections: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            initializers: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            aliases: ArenaVec::new_in(scratch),
            weakrefs: ArenaVec::new_in(scratch),
            bare_weakrefs: ArenaVec::new_in(scratch),
            alias_names: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            weak: super::weak_pragmas::WeakPragmaState::new_in(scratch),
            nonstring: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            pending_cleanups: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            before_definition: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            initializing_jumps: ArenaVec::new_in(scratch),
            pending_dll: ArenaVec::new_in(scratch),
            targets: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            clone_blockers: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            versions: super::target_versions::VersionState::new(scratch),
            dll: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            declaration_start: None,
            implicit_int_site: None,
            gcc_site: None,
            type_position: None,
            type_lists_reported: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            optimize_texts: ArenaVec::new_in(scratch),
            declaration_static: false,
            pointer_formats: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            alloc_sizes: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            nonnull: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            parameter_nonnull: None,
            own_nonnull: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            modified_parameters: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            availability: super::availability::AvailabilityState::new(scratch),
            discard: super::discard::DiscardState::new(scratch),
        }
    }

    /// The cleanup variables whose initializers are being analyzed: their
    /// regions open once the initializer is complete.
    pub(in crate::translation_phases::semantic_analysis) fn initializing_cleanups(
        &self,
    ) -> impl Iterator<Item = usize> {
        self.pending_cleanups
            .values()
            .map(|&(variable, ..)| variable)
    }

    pub(super) fn entity(&mut self, entity: EntityId) -> &mut EntityAttributes<'tu> {
        self.entities.entry(entity).or_default()
    }
}

/// A `weakref` declaration and the name of its target.
#[derive(Debug, Clone, Copy)]
struct WeakrefRequest {
    binding: usize,
    target:  StringCacheId,
}

/// What GNU `nonstring` was written on (`Analyzer::nonstring_silences`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Nonstring {
    Object(EntityId),
    /// Member `name` of the record with tag `.0`.
    Member(usize, StringCacheId),
}

/// An alias declaration and the name of its target.
#[derive(Debug, Clone, Copy)]
pub(super) struct AliasRequest {
    pub(super) binding: usize,
    pub(super) target:  StringCacheId,
    pub(super) source:  SourceVectors,
    pub(super) emitted: bool,
    pub(super) ifunc:   bool,
    /// `#pragma weak NAME = TARGET` asked for it.
    pub(super) pragma:  bool,
}
