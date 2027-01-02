//! Semantic analysis checks the finished syntax tree and retains its types,
//! bindings, scopes, expression results and definitions. Each external
//! declaration starts one explicit stack of continuations. The driver pops a
//! continuation, performs its step and pushes any remaining work. Scratch maps
//! and stacks are dropped after translation-unit checks; the retained results
//! stay in the translation-unit arena. Semantic lookup is independent of the
//! parser's typedef lookup.
//!
//! For `int x = 1;`, the loop first resolves `int`, constructs the declarator
//! and installs `x` in file scope. It then visits the initializer's literal,
//! records its type and checks the conversion to `x`'s type. Translation-unit
//! completion checks the definition before returning the retained graph.
//!
//! Read [`analyze`], [`Analyzer::step`], [`Work`] and [`Analyzer`] first. Then
//! follow the dispatched method into the file for that concern.
//! [`SemanticTranslationUnit`] describes what callers retain;
//! [`SemanticTranslationUnit::inspect`] shows it. The `pub(crate)` re-exports
//! below name the retained vocabulary that lowering matches on.
//!
//! - Driver storage and names: `state.rs` initializes the analyzer and checks
//!   stack balance; `collection.rs` builds scratch lists; `scopes.rs` installs,
//!   finds and restores names; `results.rs` defines the retained output.
//! - Syntax and constraints: `traversal.rs` schedules child syntax;
//!   `declarations.rs` constructs types and bindings; `enumerations.rs`
//!   declares enumerations, their fixed underlying types and enumerators;
//!   `inference.rs` types C23 `auto` and GNU `__auto_type` objects from their
//!   initializers; `expressions.rs` and `expressions/` type expressions and
//!   conversions; `initializers.rs` walks subobjects; `statements.rs` checks
//!   jumps and returns; `functions.rs` checks definitions and completes the
//!   translation unit; `emission.rs` models which code Clang's code generation
//!   skips in folded switches and after calls that do not return.
//! - Retained facts: `facts/` records lexical/VM/block-expression regions and
//!   resolved destinations on the same work stack, then finalizes compact
//!   transitions using iterative heavy-light indexing. It also retains
//!   declaration/parameter correspondence, typed bound sites, size DAGs,
//!   expression effect summaries and effects-only evaluation recipes.
//! - Types and values: `types.rs` interns and compares types and computes
//!   layouts; `integer.rs` evaluates integer constants, and
//!   `exceptional_constants.rs` folds what GCC and Clang fold of those §6.6p4
//!   leaves without a value; `address_truth.rs` folds what an address's truth
//!   decides; `constants.rs` folds floating values, and
//!   `floating_environment.rs` keeps from folding what runs in an accessible
//!   floating environment.
//! - Language extensions: `assembly.rs` and `assembly/` check GNU `asm`
//!   statements' constraints, operands, clobbers and templates; `generic.rs`
//!   selects C11 generic associations; `type_generic.rs` checks GNU type
//!   selections and math calls; `vectors.rs` constructs vector types and checks
//!   operators; `attributes.rs` and `attributes/` check attribute names once,
//!   apply entity attributes (weak, alias, section, constructors, cleanup) and
//!   retain packing, alignment and scalar machine modes; `bound_sites.rs`
//!   retains typeof operand execution at written type sites; `builtins.rs` and
//!   `builtins/` recognize and check header intrinsics, atomics and x86 calls.
//! - Diagnostics and inspection: `compiler_parity.rs` reports and refuses what
//!   only GCC or Clang does under a personality; `always_nonnull.rs` reports
//!   Clang's pointers that are never null; `diagnostics.rs` reports constraints
//!   and extensions; `errors.rs` defines diagnostic kinds and renders them;
//!   `inspection.rs` formats retained results. `tests.rs` and `tests/` exercise
//!   these paths.
//!
//! C99: §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22 (translation phase 7).
//! C99: §6.2.1-§6.2.4, pp. 29-32; PDF pp. 41-44 (scopes, linkage and duration).
//! C99: §6.7-§6.7.7, pp. 97-124; PDF pp. 109-136 (declarations and type names).
//! C99: §6.3, pp. 42-48; PDF pp. 54-60; §6.5, pp. 67-94; PDF pp. 79-106
//! (conversions and expressions).
//! C99: §6.7.8, pp. 125-130; PDF pp. 137-142 (initializers).
//! C99: §6.8-§6.9.2, pp. 131-144; PDF pp. 143-156 (statements and definitions).
//! Backend control-flow and emitted code are not constructed.

// Driver storage and names
mod collection;
mod results;
mod scopes;
mod state;

// Syntax traversal and constraints
mod cl_warnings;
mod declarations;
mod emission;
mod enumerations;
mod expressions;
mod facts;
mod format;
mod functions;
mod implicit;
mod implicit_conversions;
mod inference;
mod initializers;
mod main_function;
mod missing_fields;
mod parameter_notes;
mod parentheses;
mod predefined;
mod prototype_warnings;
mod prototypes;
mod reachability;
mod shadowing;
mod sign_compare;
mod statements;
mod traversal;
mod type_limits;
mod uninitialized;
mod unused;
mod value_warnings;

// Types and constant values
mod address_truth;
mod bool_operation;
mod clang_constants;
mod comma_initializers;
mod compiler_parity;
mod constants;
mod decimal;
mod exceptional_constants;
mod excess;
mod floating_environment;
mod integer;
mod named_constants;
mod types;
mod wide_integers;

// Language extensions and builtin calls
mod assembly;
mod attributes;
mod bound_sites;
mod builtins;
mod conventions;
mod generic;
mod object_sizes;
mod packing;
mod type_generic;
mod vectors;

// Diagnostics and inspection
mod always_nonnull;
mod compiler_wording;
mod diagnostics;
mod errors;
mod inspection;

use std::cell::Cell;

pub(crate) use attributes::{
    AttributeGroups,
    clang_attribute_version,
    gcc_attribute_version,
};
pub(crate) use builtins::gcc_floating_immediate;
use collection::Collection;
pub(crate) use constants::Floating;
pub(crate) use decimal::{
    decimal_constant,
    decimal_float_bits,
};
pub(crate) use errors::{
    ClErrorCode,
    EditText,
    MachineEntryFault,
    NoteEdit,
    ParameterNote,
    RelatedNotes,
    ReportOrder,
    SemanticError,
    SemanticErrorKind,
    VersionNote,
};
pub(crate) use excess::{
    excess_expression,
    folded_constant,
};
pub(crate) use expressions::{
    ConstantClass,
    ConstantFolding,
    Conversion,
    ConversionKind,
    ExpressionInfo,
    ReverseStorage,
    ValueCategory,
    VectorRole,
};
pub(crate) use facts::*;
pub(crate) use integer::Integer;
pub(crate) use named_constants::ConstantPlace;
pub(crate) use results::{
    Binding,
    BindingKind,
    BindingOrigin,
    BoundSiteFacts,
    Definition,
    DefinitionKind,
    Duration,
    EntityReference,
    FlexibleArray,
    FunctionRecord,
    LayoutRefusal,
    Linkage,
    RecordLayouts,
    RetainedEnumerator,
    Scope,
    ScopeKind,
    SemanticTranslationUnit,
};
use rustc_hash::FxBuildHasher;
use scopes::{
    Entry,
    Namespace,
};
use types::TypeInterner;
#[expect(
    unused_imports,
    reason = "The retained semantic vocabulary is the crate interface for lowering and inspection."
)]
pub(crate) use types::{
    ArrayBound,
    Field,
    FieldPath,
    Hardbool,
    Layout,
    Member,
    Parameter,
    Scalar,
    Segment,
    SegmentBase,
    Tag,
    TagKind,
    TypeId,
    TypeKind,
    Types,
    UnmodeledType,
    VariableRecord,
};
pub(crate) use wide_integers::{
    WideId,
    WideIntegers,
    WideStore,
    WideValues,
};

use super::{
    Context,
    DiagnosticPolicy,
    SourceVectors,
    parsing::{
        AttributeSpecifier,
        AttributeSyntax,
        ExtendedType,
        InterchangeFloat,
        ParsedTranslationUnit,
        SpecifierExtension,
        SpecifierExtensionKind,
        SyntaxOperand,
        declaration_syntax::{
            Declaration,
            DeclarationSpecifiers,
            Declarator,
            DesignatorType,
            DirectDeclarator,
            Enumerator,
            Initializer,
            InitializerType,
            ParameterDeclaration,
            StructDeclaration,
            StructDeclarator,
            TypeName,
            TypeQualifiers,
            TypeSpecifiers,
        },
        syntax::{
            BinaryOperator,
            BlockItem,
            ConditionalExpression,
            Constant,
            Expression,
            ExpressionSlot,
            ExpressionType,
            ExternalDeclaration,
            FunctionDefinition,
            Identifier,
            Statement,
            StorageClass,
            UnaryOperator,
        },
    },
};
use crate::{
    configuration::CStandard,
    util::{
        arena_list::ArenaList,
        bump::{
            ArenaMap,
            ArenaSet,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// Runs declaration analysis only after the complete immutable syntax tree
/// exists. C99: §5.1.1.2p1, pp. 9-10; PDF pp. 21-22.
pub(crate) fn analyze<'tu>(
    context: &mut Context<'tu>,
    unit: &ParsedTranslationUnit<'tu>,
) -> SemanticTranslationUnit<'tu> {
    context.begin_diagnostic_phase(crate::translation_phases::DiagnosticPhase::Semantic);
    let scratch = Bump::new();
    let mut analyzer = Analyzer::new(context, &scratch);
    // What these find is reported at its own place, though found before
    // analysis reads the unit (`ReportOrder::AtOwnPlace`).
    analyzer.with_report_order(ReportOrder::AtOwnPlace, |analyzer| {
        analyzer.record_weak_names(unit.external_declarations(), unit.root_ends());
        analyzer.check_fenv_placement(unit.root_ends());
    });
    analyzer.error_stop = analyzer.error_stop_from_here();
    let mut target_regions = attributes::TargetReplay::new_in(&scratch);
    for (index, &root) in unit.external_declarations().iter().enumerate() {
        if analyzer.past_error_limit() {
            break;
        }
        analyzer.assert_balanced();
        let start = unit.root_starts().get(index).copied().unwrap_or(usize::MAX);
        analyzer.pragma_target = analyzer.replay_target_pragmas(&mut target_regions, start);
        target_regions.enter(root, start, unit.root_ends().get(index).copied());
        analyzer.functions.emission.root_end =
            unit.root_ends().get(index).copied().unwrap_or(usize::MAX);
        analyzer.functions.emission.root_start = start;
        analyzer.fenv_access = analyzer.file_fenv_access(analyzer.functions.emission.root_end);
        let round = analyzer.file_fenv_round(analyzer.functions.emission.root_end);
        analyzer.set_static_rounding(round);
        if let Some(direction) = round
            && let ExternalDeclaration::FunctionDefinition(definition)
            | ExternalDeclaration::RecoveredFunctionDefinition(definition) = root
        {
            _ = analyzer
                .context
                .fenv_functions
                .insert(std::ptr::from_ref(definition).addr(), direction);
        }
        analyzer.reach_weak_pragmas(start);
        analyzer.work.push(Work::Root(root));
        while let Some(work) = analyzer.work.pop() {
            analyzer.step(work);
        }
        analyzer.leave_weak_pragma_root(root);
    }
    analyzer.assert_balanced();
    analyzer.finish_target_pragmas(&mut target_regions);
    analyzer.set_static_rounding(None);
    analyzer.finish_translation_unit();
    analyzer.check_late_register_clobbers();
    let mut symbols = analyzer.finish_attributes();
    analyzer.finish_function_abi(&symbols);
    analyzer.finish_aliases(&mut symbols);
    analyzer.finish_emitted_attributes(&mut symbols);
    analyzer.check_builtin_designators();
    let index = analyzer.retain_expression_index();
    let sizes = SizeFacts::retain(&analyzer.types, &scratch);
    analyzer.retain_runtime_bounds(&sizes);
    let type_names =
        analyzer
            .types
            .tu
            .alloc_slice_fill_iter(analyzer.type_names.iter().enumerate().map(
                |(index, &(syntax, resolved))| {
                    let id = TypeNameId(index);
                    _ = analyzer
                        .retained_type_names
                        .insert(type_name_identity(syntax), id);
                    let size_query = analyzer
                        .type_name_sites
                        .get(&type_name_identity(syntax))
                        .copied()
                        .map(|site| SizeQueryFacts {
                            site,
                            formula: sizes.formula(resolved),
                            operand: None,
                        });
                    TypeNameFacts {
                        id,
                        syntax,
                        resolved,
                        size_query,
                    }
                },
            ));
    let unit_arena = analyzer.types.tu;
    let symbol_requests = analyzer.symbol_requests;
    let mut global_registers = ArenaVec::new_in(&scratch);
    global_registers.extend(
        analyzer
            .global_registers
            .iter()
            .map(|variable| (variable.name, variable.register)),
    );
    let mut optional_local_bindings = ArenaMap::with_hasher_in(FxBuildHasher, unit_arena);
    for (&scope, &()) in &analyzer.functions.optional_local_bindings {
        _ = optional_local_bindings.insert(scope, ());
    }
    let mut result = SemanticTranslationUnit {
        entities: EntityFacts::empty(analyzer.types.tu),
        references: analyzer.references.leak(),
        resolved: analyzer.resolved.retain(),
        correspondence: analyzer.correspondence.retain(),
        sizes,
        runtime_bounds: analyzer.runtime_bounds.leak(),
        control: analyzer.control.retain(analyzer.types.tu),
        effects: analyzer.effects.retain(),
        expression_actions: analyzer.expression_actions,
        unwinding_calls: analyzer.unwinding_calls,
        symbols,
        function_extensions: analyzer.function_extensions,
        assembly: AssemblyFacts {
            statements: analyzer.assembly,
        },
        expressions: analyzer.expressions.leak(),
        expression_indices: analyzer.expression_indices,
        flexible_arrays: analyzer.flexible_arrays,
        initializers: analyzer.initializers,
        conversions: index.conversions,
        conversion_starts: index.conversion_starts,
        types: analyzer.types.finish(),
        bindings: analyzer.bindings.leak(),
        definitions: analyzer.definitions.leak(),
        optional_local_bindings,
        external_redeclarations: unit_arena
            .alloc_slice_copy(&analyzer.functions.external_redeclarations),
        functions: analyzer.function_records.leak(),
        enumerators: analyzer.enumerators.leak(),
        scopes: analyzer.scopes.leak(),
        type_names,
        type_name_indices: analyzer.retained_type_names,
        declaration_sites: analyzer.declaration_sites,
        definition_bounds: analyzer.definition_bounds,
        hoisted_layouts: analyzer.layouts.hoisted,
        size_query_sites: analyzer.size_query_sites,
        tag_declarations: analyzer.tag_declarations.leak(),
        wide_integers: analyzer.wide.into_values(),
        named_constants: analyzer.named_constants,
        union_cast_members: analyzer.union_cast_members,
        musttail_calls: analyzer.musttail_calls,
        errors: analyzer.error_diagnostics,
    };
    result.entities = EntityFacts::retain(
        context,
        &result,
        &scratch,
        unit_arena,
        &symbol_requests,
        &global_registers,
    );
    initializers::bss::check(context, &mut result, &scratch);
    #[cfg(feature = "memory-trace")]
    crate::util::trace::checkpoint("analysis finished, scratch held");
    result
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Iterative declaration/type/constant continuations.
    /// C99: §6.6, pp. 95-96; PDF pp. 107-108; §6.7, pp. 97-124; PDF pp.
    /// 109-136.
    #[expect(
        clippy::too_many_lines,
        reason = "The single iterative driver dispatches typed continuations; algorithms live in \
                  concern modules."
    )]
    fn step(&mut self, work: Work<'tu, 's>) {
        self.functions.emission.work_popped(self.work.len());
        match work {
            | Work::Root(root) => match root {
                | ExternalDeclaration::Declaration(d)
                | ExternalDeclaration::RecoveredDeclaration(d) =>
                    self.work.push(Work::Declaration(d)),
                | ExternalDeclaration::FunctionDefinition(f)
                | ExternalDeclaration::RecoveredFunctionDefinition(f) =>
                    self.work.push(Work::Function(f)),
                | ExternalDeclaration::Error(_) | ExternalDeclaration::Asm(_) => {},
            },
            | Work::RestoreTaint(old) => self.tainted = old,
            | Work::RestoreParameterMode(old) => self.old_parameter_mode = old,
            | Work::RuntimeBound(runtime) => self.runtime_bound = runtime,
            | Work::MainDeclarator(main) => self.main_declarator = main,
            | Work::PopScope => self.leave(),
            | Work::FunctionWork(work) => self.function_work(work),
            | Work::StatementWork(work) => self.statement_work(work),
            | Work::DiscardType => {
                _ = self.values.pop();
            },
            | Work::EnumUnderlying(tag, apply, source) => self.enum_underlying(tag, apply, source),
            | Work::BitIntWidth(width, signed, source, errors_before) =>
                self.bit_int_width(width, signed, source, errors_before),
            | Work::UnknownType(reason) => {
                _ = self.take_type();
                let ty = self.types.unmodeled(reason);
                self.values.push(ty);
            },
            | Work::Declaration(d) => {
                self.attributes.gcc_site = Some(gcc_declaration_start(
                    d.declaration_specifiers.source_vectors,
                    d.source_vectors,
                ));
                self.attributes.gcc_ms_abi =
                    self.gcc_ms_abi_order(d.declaration_specifiers.extensions);
                self.attributes.device_kernel_taken = false;
                self.attributes.no_function_declarator = Self::no_function_declarator(d);
                _ = self.declaration_sites.insert(
                    std::ptr::from_ref(d).addr(),
                    BoundSiteFacts {
                        bounds:              &[],
                        ty:                  self.types.unknown(),
                        operand_evaluations: &[],
                    },
                );
                if let Some(assertion) = d.assertion {
                    self.taint(assertion.recovered);
                    // `__extension__ _Static_assert(...)` keeps its mark in
                    // otherwise empty specifiers.
                    self.enter_extension_declaration(d.declaration_specifiers);
                    self.work.push(Work::RequireConstant(
                        assertion.expression,
                        Some(assertion),
                        self.semantic_errors,
                    ));
                    self.work.push(Work::Eval(assertion.expression));
                    self.constant_expression(
                        assertion.expression,
                        exceptional_constants::ConstantSite::StaticAssertion,
                    );
                    return;
                }
                self.taint(d.recovered);
                // GCC lays out a record between the declarators.
                let several =
                    (d.init_declarators.len() > 1).then_some(LayoutRefusal::SeveralDeclarators);
                self.begin_layout_target(std::ptr::from_ref(d).addr(), several);
                self.enter_extension_declaration(d.declaration_specifiers);
                self.validate_declaration_list_item(d);
                self.report_empty_declaration(d);
                self.constexpr_declaration(d);
                self.implicit_declaration_defaults(d);
                // Clang reads the uses in the specifiers against the first
                // declarator's declaration, and each declarator's own
                // against its own.
                let marked = self.declaration_availability_context(d);
                if marked {
                    self.work
                        .push(Work::Availability(attributes::AvailabilityWork::Leave));
                }
                self.work
                    .push(Work::DeclarationBase(d, self.types.runtime_bounds.len()));
                if marked {
                    let level = self.declaration_availability_level(
                        d.declaration_specifiers.extensions,
                        d.init_declarators.first().map(|init| init.declarator),
                    );
                    self.availability_work(attributes::AvailabilityWork::Enter(level));
                }
                if d.init_declarators.is_empty() {
                    self.bare_enum_declaration(d.declaration_specifiers);
                }
                self.attributes.objects_only = self.convention_target_warnings_withheld(d);
                self.spec(d.declaration_specifiers, d.init_declarators.is_empty());
                self.attributes.objects_only = false;
            },
            | Work::DeclarationBase(d, bound_start) => {
                let base = self.take_type();
                if let Some(operand_evaluations) =
                    self.spec_evaluations(d.declaration_specifiers.type_specifiers)
                {
                    // GNU: the declaration that defines a record with a
                    // member of variable size evaluates its bounds, once,
                    // however many declarators share it.
                    let bounds = self.with_member_bounds(
                        self.spec_bounds(d.declaration_specifiers.type_specifiers),
                        bound_start,
                    );
                    self.record_bound_origins(bounds, BoundEvaluationSite::Specifiers);
                    _ = self.declaration_sites.insert(
                        std::ptr::from_ref(d).addr(),
                        BoundSiteFacts {
                            bounds,
                            ty: base,
                            operand_evaluations,
                        },
                    );
                } else {
                    _ = self.declaration_sites.remove(&std::ptr::from_ref(d).addr());
                }
                if matches!(
                    d.declaration_specifiers.storage_class,
                    Some(StorageClass::Typedef | StorageClass::Register)
                ) {
                    self.reject_standard_alignment(d.declaration_specifiers.extensions);
                } else if d.init_declarators.is_empty() {
                    self.useless_standard_alignment(d.declaration_specifiers);
                }
                if d.init_declarators.is_empty() {
                    self.misplaced_transparent_union(d.declaration_specifiers);
                }
                let inferred = inference::inferred(d.declaration_specifiers);
                for (index, init) in d.init_declarators.iter().enumerate().rev() {
                    if attributes::written_on(d.declaration_specifiers.extensions, init.declarator)
                    {
                        self.work.push(Work::DeclarationEnd(
                            init.declarator.kind.as_slice().as_ptr().addr(),
                        ));
                    }
                    if inferred {
                        self.work.push(Work::InferDeclarator(d, index));
                        continue;
                    }
                    if let Some(initializer) = init.initializer {
                        self.work
                            .push(Work::InitializeDeclaration(init.declarator, initializer));
                    }
                    self.work.push(Work::DeclarationDeclarator(
                        init.declarator,
                        d.declaration_specifiers,
                        base,
                        init.initializer.is_some(),
                    ));
                    if self.availability_entered(d) {
                        let level = self.declaration_availability_level(
                            d.declaration_specifiers.extensions,
                            Some(init.declarator),
                        );
                        self.work
                            .push(Work::Availability(attributes::AvailabilityWork::Replace(
                                level,
                            )));
                    }
                }
            },
            | Work::DeclarationDeclarator(d, spec, base, initialized) => {
                // Thread storage is no context Clang's fold is measured in:
                // the declaration keeps `main`'s rules, through its binding.
                if !self.main_declarator
                    && self.clang_declarator_rules()
                    && self.thread_storage(spec.extensions)
                {
                    self.work.push(Work::MainDeclarator(false));
                    self.main_declarator = true;
                }
                self.work.push(Work::Bind(
                    d,
                    spec,
                    initialized,
                    self.types.runtime_bounds.len(),
                ));
                self.work.push(Work::DeclaredAlignment(DeclaredAlignment {
                    extensions: spec.extensions,
                    attributes: None,
                    declarator: Some(d),
                    base,
                    can_weaken: spec.storage_class == Some(StorageClass::Typedef),
                    microsoft_object: true,
                }));
                self.work.push(Work::Declarator(
                    d,
                    base,
                    false,
                    // C99 §6.7.5.2p2: function declarations cannot have
                    // variably modified types; do not recover return bounds.
                    // Clang recovers bounds only where the type could not
                    // be variably modified: a block-scope static pointer to
                    // an array keeps its bounds, an extern one does not.
                    // Clang also folds the bound of an array an initializer
                    // initializes (`int a[n] = { 0 };`), which a variable
                    // length array may not have (C99 §6.7.8p3, p. 125; PDF
                    // p. 137).
                    functions::function_derivation(d, self.scratch).is_none()
                        && (self.scope == 0
                            || spec.storage_class == Some(StorageClass::Extern)
                            || (spec.storage_class == Some(StorageClass::Static)
                                && !self.declares_pointer(d))),
                ));
            },
            | Work::Bind(d, s, initialized, bound_start) => {
                let ty = self.take_type();
                self.work
                    .push(Work::BindReady(d, s, initialized, bound_start, ty));
                self.prepare_function_attributes(d, s.extensions);
            },
            | Work::BindReady(d, s, initialized, bound_start, ty) => {
                let ty = self.declared_fold(d, s, initialized, ty);
                let s = self.dll_import_storage(s, d, ty);
                let prior = self.bindings.len();
                let errors_before = self.semantic_errors;
                self.bind_declaration(d, s, ty, initialized);
                // Clang folds nothing that reads an object of a declaration it
                // refused ([`Self::reads_erred_binding`]).
                if self.semantic_errors != errors_before
                    && let Some(entry) = d
                        .identifier()
                        .and_then(|name| self.lookup(Namespace::Ordinary, name.name))
                {
                    _ = self.erred_bindings.insert(entry.binding);
                }
                let bounds = self.bound_actions(ty, bound_start);
                let binding = (self.bindings.len() > prior).then(|| self.bindings.len() - 1);
                if let Some(binding) = binding {
                    if matches!(
                        self.bindings[binding].kind,
                        BindingKind::Object | BindingKind::Parameter
                    ) && let Some(&alignment) = self
                        .declarator_alignments
                        .get(&d.kind.as_slice().as_ptr().addr())
                    {
                        _ = self.binding_alignments.insert(binding, alignment);
                    }
                    _ = self.binding_bounds.insert(binding, bounds);
                }
                let accepted = binding.filter(|&binding| {
                    if self.semantic_errors != errors_before || self.tainted {
                        return false;
                    }

                    d.identifier().is_some_and(|name| {
                        self.lookup(Namespace::Ordinary, name.name)
                            .is_some_and(|entry| entry.binding == binding)
                    })
                });
                let parameters = self.prototype_parameter_facts(d);
                let id = self.correspondence.declaration(
                    d,
                    accepted.map(|i| (i, self.bindings[i])),
                    BoundSiteFacts {
                        ty,
                        bounds,
                        operand_evaluations: &[],
                    },
                    parameters,
                );
                self.record_bound_origins(bounds, BoundEvaluationSite::Declaration(id));
                // GCC's warnings about a global register variable, held
                // back until the occurrence above was accepted.
                self.global_register_warnings();
                if let Some(binding) = binding {
                    let subject = self.declaration_subject(binding, d, s, initialized);
                    let first = self.attributes.gcc_site.unwrap_or(d.source_vectors);
                    self.enter_declaration(s.source_vectors, first, d.source_vectors);
                    self.attributes.declaration_static =
                        s.storage_class == Some(StorageClass::Static);
                    self.attributes.availability.specifiers_start = s.source_vectors;
                    self.declaration_attributes(subject, s.extensions, Some(d));
                    self.record_copy_type_marks(binding, s, Some(d));
                    self.inherit_typedef_alloc_size(binding, s);
                    self.declaration_dll(subject, s, initialized);
                }
                if self.attributes.availability.marked {
                    self.declarator_specifier_availability(s, d);
                }
            },
            | Work::DeclarationEnd(declarator) => self.open_cleanup(declarator),
            | Work::Availability(work) => self.availability_work(work),
            | Work::Function(f) => {
                self.attributes.gcc_site = Some(gcc_declaration_start(
                    f.declaration_specifiers.source_vectors,
                    f.source_vectors,
                ));
                self.attributes.gcc_ms_abi =
                    self.gcc_ms_abi_order(f.declaration_specifiers.extensions);
                self.attributes.device_kernel_taken = false;
                self.attributes.no_function_declarator = false;
                if self.refuse_definition_in_signature(f) {
                    return;
                }
                self.taint(f.recovered);
                self.enter_extension_declaration(f.declaration_specifiers);
                if Self::constexpr_storage(f.declaration_specifiers.extensions) {
                    self.error(
                        SemanticErrorKind::InvalidConstexpr(errors::ConstexprFault::NotObject),
                        f.declarator.source_vectors,
                        f.declarator.identifier().map(|name| name.name),
                        None,
                    );
                }
                self.implicit_return_type(f);
                self.prepare_function(f);
                self.begin_definition_layouts();
                // Clang reports no use in a marked function's definition.
                let level = self.declaration_availability_level(
                    f.declaration_specifiers.extensions,
                    Some(f.declarator),
                );
                let marked = level != attributes::AvailabilityLevel::None;
                if marked {
                    self.work
                        .push(Work::Availability(attributes::AvailabilityWork::Leave));
                }
                self.work
                    .push(Work::FunctionBase(f, self.types.runtime_bounds.len()));
                if marked {
                    self.availability_work(attributes::AvailabilityWork::Enter(level));
                }
                _ = self.misplaced_inference(
                    f.declaration_specifiers.type_specifiers,
                    inference::InferenceFault::FunctionDeclarator,
                    f.declaration_specifiers.source_vectors,
                );
                self.spec(f.declaration_specifiers, false);
            },
            | Work::FunctionBase(f, bound_start) => {
                let base = self.take_type();
                self.hardbool_function(f.declaration_specifiers.extensions, f.declarator);
                self.work.push(Work::FunctionBody(f, bound_start));
                self.work
                    .push(Work::Declarator(f.declarator, base, false, false));
            },
            | Work::FunctionBody(f, bound_start) => {
                let ty = self.take_type();
                // A definition's conventions are part of its type, as a
                // declaration's are (`Self::declared_convention`).
                let ty = self.declared_convention(
                    ty,
                    DeclaredAlignment {
                        extensions:       f.declaration_specifiers.extensions,
                        attributes:       None,
                        declarator:       Some(f.declarator),
                        base:             ty,
                        can_weaken:       false,
                        microsoft_object: false,
                    },
                );
                self.end_definition_layouts();
                // GNU: a nested function's own type may be variably
                // modified; its definer evaluates the bounds written in its
                // result and specifiers where the definition is, as GCC
                // does. Its parameters' are its own, at entry.
                let bounds =
                    self.with_member_bounds(self.bound_actions(ty, bound_start), bound_start);
                if !bounds.is_empty() {
                    self.record_bound_origins(bounds, BoundEvaluationSite::Specifiers);
                    _ = self
                        .definition_bounds
                        .insert(std::ptr::from_ref(f).addr(), bounds);
                }
                self.work.push(Work::FunctionBodyReady(f, ty));
                self.prepare_function_attributes(f.declarator, f.declaration_specifiers.extensions);
            },
            | Work::FunctionBodyReady(f, ty) => self.function_body(f, ty),
            | Work::OldSignature(f) => self.old_signature(f),
            // Past the error limit a function's remaining block items are
            // left unread; each is whole, so the work around them stays
            // balanced.
            | Work::BlockItem(_) if self.past_error_limit() => {},
            | Work::BlockItem(item) => match item {
                | BlockItem::Declaration(d) => {
                    if !self.functions.elided && self.folded_declaration_elided() {
                        self.work
                            .push(Work::FunctionWork(functions::FunctionWork::RestoreElided(
                                false,
                            )));
                        self.functions.elided = true;
                    }
                    self.unsummarized_block_item();
                    self.work.push(Work::Declaration(d));
                },
                | BlockItem::Statement(s) => self.work.push(Work::Statement(s, true)),
                | BlockItem::FunctionDefinition(f) => {
                    self.unsummarized_block_item();
                    self.work.push(Work::Function(f));
                },
            },
            | Work::Statement(statement, new_scope) => self.statement(statement, new_scope),
            | Work::Expression(expression) => self.expression(expression),
            | Work::ExpressionDone(e) => {
                self.expression_done(e);
                self.complete_conditional_elision(e);
                // The blocks `e` creates depend on its type.
                self.expression_emitted(e);
                self.leave_expression(e);
            },
            | Work::SkippedOperand(condition, live, begin) => {
                self.cl_skipped_operand(condition, live, begin);
                let info = self.expression_info(condition);
                if Self::constant_truth(info) == Some(!live) {
                    if begin {
                        self.inhibited_evaluations += 1;
                    } else {
                        self.inhibited_evaluations -= 1;
                    }
                }
            },
            | Work::Unevaluated(enter) =>
                if enter {
                    self.inhibited_evaluations += 1;
                    self.unevaluated_operands += 1;
                } else {
                    self.inhibited_evaluations -= 1;
                    self.unevaluated_operands -= 1;
                },
            | Work::TranslationNans(enter) =>
                if enter {
                    self.translation_nans += 1;
                } else {
                    self.translation_nans -= 1;
                },
            | Work::LeaveRuntimeNans(previous) => self.runtime_floor = previous,
            | Work::RestoreFenvAccess(previous) => self.fenv_access = previous,
            | Work::RestoreFenvRound(previous) => self.set_static_rounding(previous),
            | Work::ArrayBoundTyping(typing) => self.array_bound_typing = typing,
            | Work::DropCompletedChecks(completion) => self.drop_completed_checks(completion),
            | Work::LeaveExtension => self.extension_declarations -= 1,
            | Work::ConstantContext => self.constant_contexts += 1,
            | Work::ConstantContextEnd(site) => {
                self.constant_contexts -= 1;
                self.constant_site = site;
            },
            | Work::GenericAssociation(generic, name, enter) =>
                if self.unmatched_association(generic, name) {
                    if enter {
                        self.inhibited_evaluations += 1;
                    } else {
                        self.inhibited_evaluations -= 1;
                    }
                },
            | Work::RestoreFullExpression(depth, start, negations, completion) => {
                // The holding full expression's conversions resume, and a
                // nested one's candidates are its own.
                if let Some((first, bit_field)) = self.implicit_conversions.nested.pop() {
                    self.implicit_conversions.start = (first, bit_field);
                }
                self.expression_depth = depth;
                self.full_expression_start = start;
                self.negations_start = negations;
                self.restore_completed_checks(completion);
            },
            | Work::FinishInitializerChecks(initializer, completion) => {
                self.finish_completed_checks(reachability::Completed::Initializer(initializer));
                self.restore_completed_checks(completion);
            },
            | Work::ValueExpression(e) => {
                let info = self.expression_info(e);
                _ = self.converted(info);
            },
            | Work::CompoundInitializer(e, initializer) => {
                self.work.push(Work::ExpressionDone(e));
                self.begin_nested_full_expressions(reachability::Nested::CompoundLiteral);
                self.work.push(Work::Initializer(initializer));
            },
            | Work::InitializeDeclaration(declarator, initializer) => {
                // Clang checks the conversions of the whole initializer once
                // it is done (`Sema::AddInitializerToDecl`).
                if self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Clang
                {
                    let completion =
                        self.begin_completed_checks(reachability::Nested::Initializer(initializer));
                    self.work
                        .push(Work::FinishInitializerChecks(initializer, completion));
                }
                let automatic = declarator
                    .identifier()
                    .and_then(|n| self.lookup(Namespace::Ordinary, n.name))
                    .is_some_and(|entry| {
                        self.bindings[entry.binding].duration == Duration::Automatic
                    });
                let labeled = automatic
                    && self.functions.dead
                    && self.initializer_contains_label(initializer);
                let omitted = automatic && self.functions.dead && !labeled;
                if labeled {
                    // Clang EmitAutoVarInit ensures an insertion point for a
                    // label, so the code after the declaration is emitted too.
                    self.functions.dead = false;
                }
                self.correspondence
                    .initializer(declarator, initializer, omitted);
                self.work
                    .push(Work::FunctionWork(functions::FunctionWork::RestoreElided(
                        self.functions.elided,
                    )));
                self.functions.elided |= omitted;
                self.work
                    .push(Work::RestoreReferenceOwner(self.functions.initializer));
                self.work.push(Work::RestoreInitializerValue(
                    self.functions.initializer_value,
                ));
                self.functions.initializer_value = None;
                if let Some(entry) = declarator
                    .identifier()
                    .and_then(|n| self.lookup(Namespace::Ordinary, n.name))
                {
                    self.work
                        .push(Work::InitializeDone(entry.binding, initializer));
                    self.functions.initializer = Some(entry.binding);
                }
                self.work.push(Work::Initializer(initializer));
            },
            | Work::InferDeclarator(d, index) => self.infer_declarator(d, index),
            | Work::InferType(d, index) => self.infer_type(d, index),
            | Work::InferQualified(d, index) => self.infer_binding(d, index),
            | Work::InferInitialization(d, index, omitted, references) =>
                self.infer_initialization(d, index, omitted, references),
            | Work::EndInference => {
                _ = self.inferences.pop();
            },
            | Work::EndUnderspecified => self.underspecified -= 1,
            | Work::InitializeDone(binding, initializer) => {
                self.record_constant_initializer(binding, initializer);
                self.initialize_declaration(binding, initializer);
                if let Some(errors_before) = self.constexpr_objects.remove(&binding) {
                    self.constexpr_initialized(binding, initializer, errors_before);
                }
                self.finish_initializer_value_retention(binding, initializer);
                self.finish_aggregate_initializer_emission(binding, initializer);
                if !self.bool_negations.is_empty() {
                    self.flush_negations(None, 0);
                }
            },
            | Work::RestoreReferenceOwner(owner) => self.functions.initializer = owner,
            | Work::RestoreInitializerValue(value) => self.functions.initializer_value = value,
            | Work::RestoreReferenceFunction(owner) => self.functions.reference_function = owner,
            | Work::Condition(slot, integer, statement) => {
                self.check_condition(slot, integer, statement);
                if integer {
                    self.check_switch_condition(statement, slot);
                } else {
                    self.check_condition_parentheses(slot);
                    if self.unused.cl {
                        self.check_constant_condition_as_cl(slot);
                    }
                }
            },
            | Work::RequireConstant(e, assertion, before) => {
                let value = self.integers.pop().flatten();
                if self.semantic_errors == before && !self.unanalyzed_constant(e) {
                    if value.is_none() {
                        self.error(
                            SemanticErrorKind::InvalidConstant,
                            e.source_vectors,
                            None,
                            None,
                        );
                    } else if let Some(assertion) = assertion
                        && value.is_some_and(Integer::is_zero)
                    {
                        let message = assertion.message.map(|token| {
                            let text = match token.kind {
                                | super::preprocessing::TokenType::String(
                                    super::preprocessing::StringTokenType::String(id),
                                ) => self.context.literal_text_in(self.scratch, id, false),
                                | _ => None,
                            };
                            text.map_or(token.contents, |text| {
                                self.context.string_cache.intern(text)
                            })
                        });
                        // Clang reports it once it has read the token after
                        // the assertion's `;`, its one token of lookahead
                        // (`ReportOrder::Reached`).
                        let order = if self.context.configuration.compiler_identity().rules()
                            == crate::configuration::RuleSet::Clang
                            && self.report_order == ReportOrder::AtSite
                        {
                            ReportOrder::Reached(Context::last_source_vector(
                                assertion.source_vectors,
                            ))
                        } else {
                            self.report_order
                        };
                        self.with_report_order(order, |analyzer| {
                            analyzer.error(
                                SemanticErrorKind::FailedAssertion,
                                e.source_vectors,
                                message,
                                None,
                            );
                        });
                    }
                }
            },
            | Work::Slot(slot) => self.expression_slot(slot),
            | Work::Initializer(initializer) => {
                self.taint(initializer.recovered);
                match initializer.kind {
                    | InitializerType::AssignmentExpression(e) => {
                        self.initializer_value_context(e);
                        self.work.push(Work::RestoreInitializerValue(
                            self.functions.initializer_value,
                        ));
                        _ = self
                            .functions
                            .initializer_value
                            .get_or_insert(std::ptr::from_ref(e).addr());
                        self.work.push(Work::Expression(e));
                    },
                    | InitializerType::InitializerList(list) => {
                        for element in list.elements.iter().rev() {
                            self.work.push(Work::Initializer(element.initializer));
                            if let Some(designation) = element.designation {
                                for designator in designation.designators.iter().rev() {
                                    match designator.kind {
                                        | DesignatorType::Array(e) => {
                                            self.work.push(Work::TranslationNans(false));
                                            self.work.push(Work::Expression(e.expression()));
                                            self.work.push(Work::TranslationNans(true));
                                        },
                                        | DesignatorType::Range(r) => {
                                            self.work.push(Work::TranslationNans(false));
                                            self.work.push(Work::Expression(r.upper.expression()));
                                            self.work.push(Work::Expression(r.lower.expression()));
                                            self.work.push(Work::TranslationNans(true));
                                        },
                                        | _ => {},
                                    }
                                }
                            }
                        }
                    },
                }
            },
            | Work::TypeofDone(syntax) => self.finish_typeof(syntax),
            | Work::EndLayoutTarget => self.end_layout_target(),
            | Work::EndStatementExpressionLayouts(start) =>
                self.end_statement_expression_layouts(start),
            | Work::VectorAttributes(chain, site) => {
                self.work.push(Work::VectorAttributesDone(chain, site));
                self.attribute_chain_operands(chain);
            },
            | Work::VectorAttributesDone(chain, site) => {
                let base = self.take_type();
                let ty = self.vector_attribute_chain(base, chain, site);
                self.values.push(ty);
            },
            | Work::DeclaredAlignment(alignment) => {
                let ty = self.take_type();
                let ty = self.hardbool_declaration(ty, alignment);
                let ty = self.declared_convention(ty, alignment);
                self.unprototyped_convention(ty, alignment.declarator);
                let ty = self.declared_alignment(ty, alignment);
                self.values.push(ty);
            },
            | Work::VectorDeclaratorAttributes(list) => {
                let mut ty = self.take_type();
                let member = self.member_declarators.contains(&list.as_ptr().addr());
                for direct in list {
                    if let DirectDeclarator::Attributes(a) = direct {
                        ty = self.mode_attribute(ty, a, false);
                    }
                }
                for construction in [true, false] {
                    for direct in list {
                        if let DirectDeclarator::Attributes(a) = direct
                            && vectors::constructs_vector(a, self.context) == construction
                        {
                            ty = if self.layout_attribute(a) {
                                self.types.unmodeled(UnmodeledType::ExtendedVector)
                            } else {
                                self.vector_attribute(ty, a, true, member)
                            };
                        }
                    }
                }
                self.values.push(ty);
            },
            | Work::Spec(s, q, source, force) => {
                self.work.push(Work::SpecDone(s, q, source, force));
                let (attributes, tag_site) = match s {
                    | TypeSpecifiers::StructOrUnion(record) => (
                        record.attributes,
                        record
                            .identifier
                            .map_or(record.source_vectors, |name| name.source_vectors),
                    ),
                    | TypeSpecifiers::Enum(enumeration) => (
                        enumeration.attributes,
                        enumeration
                            .name
                            .map_or(enumeration.source_vectors, |name| name.source_vectors),
                    ),
                    | _ => (None, source),
                };
                self.hardbool_tag(attributes, tag_site);
                if self.unused.missing_fields {
                    self.note_tag_specifier(s);
                }
                self.attributes.tag_lists = true;
                self.check_extension_chain(attributes);
                self.attributes.tag_lists = false;
                self.attribute_chain_operands(attributes);
            },
            | Work::SpecDone(s, q, source, force) => self.resolve_spec(s, q, source, force),
            | Work::Atomic(source) => {
                let value = self.take_type();
                let ty = self.atomic_type(value, source, true);
                self.values.push(ty);
            },
            | Work::Qualify(q, source) => {
                let mut ty = self.take_type();
                let q = if q.contains(TypeQualifiers::ATOMIC) {
                    ty = self.atomic_type(ty, source, false);
                    q - TypeQualifiers::ATOMIC
                } else {
                    q
                };
                if !(q
                    - (TypeQualifiers::CONST | TypeQualifiers::VOLATILE | TypeQualifiers::RESTRICT))
                    .is_empty()
                {
                    let ty = self.types.unmodeled(UnmodeledType::PointerModifier);
                    self.values.push(ty);
                    return;
                }
                let mut arrays = ArenaVec::new_in(self.scratch);
                while let TypeKind::Array(element, bound) = self.types.nodes[ty.index] {
                    arrays.push((bound, ty.alignment));
                    ty = element;
                }
                if matches!(self.types.nodes[ty.index], TypeKind::Function { .. }) && !q.is_empty()
                {
                    self.validate_qualifiers(ty.qualified(q), source);
                    // GCC's is a `-Wpedantic` report (`ISO C forbids
                    // qualified function types`), which `__extension__`
                    // silences, unless a pragma inside the mark set the
                    // `pedantic` flag again; Clang warns by default.
                    if !self.gcc_under_extension()
                        || self.context.gcc_pedantic_set_inside_mark(
                            crate::configuration::FeatureOrigin::Gnu,
                            source,
                        )
                    {
                        self.error(SemanticErrorKind::QualifiedFunction, source, None, None);
                    }
                } else {
                    ty = ty.qualified(q);
                    // C99 §6.7.3p2,p8: an array typedef qualifies its
                    // element, which must itself admit restrict.
                    self.validate_qualifiers(ty, source);
                }
                while let Some((bound, alignment)) = arrays.pop() {
                    ty = self
                        .types
                        .intern(TypeKind::Array(ty, bound))
                        .with_alignment(alignment);
                }
                self.values.push(ty);
            },
            | Work::TypeName(name, fold_bounds) => {
                if let Some(site) = self.type_name_sites.get(&type_name_identity(name)) {
                    self.values.push(site.ty);
                    return;
                }
                self.note_type_name_attributes(name);
                // A record the specifiers define writes its members' bounds
                // before the declarator's.
                self.work.push(Work::TypeNameBase(
                    name,
                    fold_bounds,
                    self.types.runtime_bounds.len(),
                ));
                _ = self.misplaced_inference(
                    name.declaration_specifiers.type_specifiers,
                    inference::InferenceFault::NotAllowedHere,
                    name.declaration_specifiers.source_vectors,
                );
                self.spec(name.declaration_specifiers, false);
            },
            | Work::TypeNameBase(name, fold_bounds, member_start) => {
                let base = self.take_type();
                self.work.push(Work::TypeNameDone(
                    name,
                    self.types.runtime_bounds.len(),
                    member_start,
                ));
                self.reject_standard_alignment(name.declaration_specifiers.extensions);
                self.work.push(Work::DeclaredAlignment(DeclaredAlignment {
                    extensions: name.declaration_specifiers.extensions,
                    attributes: None,
                    declarator: name.declarator,
                    base,
                    can_weaken: true,
                    microsoft_object: false,
                }));
                if let Some(d) = name.declarator {
                    self.work
                        .push(Work::Declarator(d, base, false, fold_bounds));
                } else {
                    self.values.push(base);
                }
            },
            | Work::TypeNameDone(name, bound_start, member_start) => {
                // Clang folds a compound literal's variable length array type
                // whole (`BuildCompoundLiteralExpr`).
                if let Some(&site) = self
                    .compound_literal_names
                    .get(&std::ptr::from_ref(name).addr())
                    && let Some(&ty) = self.values.last()
                {
                    let attempt = self.clang_variable_array(ty)
                        && self.declarator_writes_bounds(name.declarator, ty);
                    let fixed = self.clang_fix_type(ty, attempt, site);
                    if let Some(top) = self.values.last_mut() {
                        *top = fixed;
                    }
                }
                if self.attributes.availability.marked {
                    self.report_specifier_availability(
                        name.declaration_specifiers.type_specifiers,
                        name.source_vectors,
                        attributes::AvailabilityLevel::None,
                        attributes::AvailabilityLevel::None,
                    );
                }
                if let Some(&ty) = self.values.last() {
                    if self.context.configuration.target() == crate::target::Target::WindowsMsvc {
                        let written = self
                            .written_function_types(name.declaration_specifiers, name.declarator);
                        _ = self
                            .function_extensions
                            .written_type_names
                            .insert(type_name_identity(name), written);
                    }
                    let bounds = self.site_bounds(
                        ty,
                        bound_start,
                        member_start,
                        name.declaration_specifiers.type_specifiers,
                    );
                    self.record_bound_origins(
                        bounds,
                        BoundEvaluationSite::TypeName(self.type_names.len()),
                    );
                    self.type_names.push((name, ty));
                    _ = self
                        .resolved_type_names
                        .insert(type_name_identity(name), ty);
                    if let Some(operand_evaluations) =
                        self.spec_evaluations(name.declaration_specifiers.type_specifiers)
                    {
                        _ = self.type_name_sites.insert(
                            type_name_identity(name),
                            BoundSiteFacts {
                                bounds: self.site_bounds(
                                    ty,
                                    bound_start,
                                    member_start,
                                    name.declaration_specifiers.type_specifiers,
                                ),
                                ty,
                                operand_evaluations,
                            },
                        );
                    }
                    // GNU: the expression the type name is in lays out a
                    // record it defines where it is evaluated, unless the
                    // type name is part of a member's type.
                    self.claim_member_bounds(member_start);
                    self.return_member_bounds(bounds, member_start, bound_start, ty);
                }
            },
            | Work::Declarator(d, base, parameter, fold_bounds) => {
                if !self.main_declarator && self.unmeasured_declarator(d, base) {
                    self.work.push(Work::MainDeclarator(false));
                    self.main_declarator = true;
                }
                self.check_declarator_attributes(d, base);
                self.work
                    .push(Work::DeclaratorDone(d, base, parameter, fold_bounds));
                for level in d.pointer.levels {
                    self.attribute_chain_operands(level.attributes);
                }
                for direct in d.kind {
                    if let DirectDeclarator::Attributes(attribute) = direct {
                        self.attribute_operands(attribute);
                    }
                }
            },
            | Work::DeclaratorDone(d, mut base, parameter, fold_bounds) => {
                self.record_symbol_requests(d);
                // A convention written before this declarator's `*` applies
                // to the function the pointer points to (`int (__vectorcall
                // *g(void))(int)`), not to what the declarator declares.
                if !d.pointer.levels.is_empty() {
                    base = self.pointee_conventions(d, base);
                }
                self.device_kernel_after_name(d);
                for (index, level) in d.pointer.levels.iter().enumerate() {
                    if !(level.qualifiers
                        - (TypeQualifiers::CONST
                            | TypeQualifiers::VOLATILE
                            | TypeQualifiers::RESTRICT
                            | TypeQualifiers::ATOMIC))
                        .is_empty()
                    {
                        base = self.types.unmodeled(UnmodeledType::PointerModifier);
                        continue;
                    }
                    if let Some(reason) = self.unmodeled_extension_reason(level.attributes) {
                        base = self.types.unmodeled(reason);
                        continue;
                    }
                    // A convention after the `*` lands where each compiler
                    // lands it (`Self::convention_landing`).
                    base = self.pointer_level_conventions(d, index, base);
                    base = self.types.intern(TypeKind::Pointer(base));
                    if level.qualifiers.contains(TypeQualifiers::ATOMIC) {
                        base = self.atomic_type(base, d.source_vectors, false);
                    }
                    base = base.qualified(level.qualifiers - TypeQualifiers::ATOMIC);
                    let mut chain = level.attributes;
                    while let Some(item) = chain {
                        if let SpecifierExtensionKind::Attributes(attribute) = item.kind {
                            base = self.mode_attribute(base, attribute, false);
                            base = self.vector_attribute(base, attribute, true, false);
                        }
                        chain = item.next;
                    }
                    self.validate_qualifiers(base, d.source_vectors);
                }
                self.values.push(base);
                // GNU attributes extend C99 §6.7: an alignment suffix applies
                // to the declared array, not to its element type.
                let vector = d.kind.iter().any(|direct| {
                    matches!(direct, DirectDeclarator::Attributes(a)
                        if vectors::declared_type_attribute(a, self.context))
                });
                if vector {
                    self.work.push(Work::VectorDeclaratorAttributes(d.kind));
                }
                for direct in d.kind {
                    if vector && matches!(direct, DirectDeclarator::Attributes(_)) {
                        continue;
                    }
                    self.work.push(Work::Direct(
                        direct,
                        d.source_vectors,
                        parameter,
                        fold_bounds,
                    ));
                }
            },
            | Work::Direct(d, source, parameter, fold_bounds) =>
                self.direct(d, source, parameter, fold_bounds),
            | Work::ArrayDone(element, q, expression, source, errors_before, fold_bounds) => {
                let mut value = self.integers.pop().flatten();
                let info = self.expression_info(expression);
                // C99 §6.7.5.2p4, pp. 116-117; PDF pp. 128-129:
                // a folded pointer expression is not an ICE. Clang recovers
                // declarations requiring a constant bound with a warning.
                // Automatic arrays and type names (including within sizeof)
                // retain their variable bounds.
                // GCC never folds a bound that reads `__builtin_assoc_barrier`.
                if !info.ice && info.assoc_barrier {
                    value = None;
                }
                let clang = self.clang_declarator_rules() && !self.main_declarator;
                // An integer constant expression to Clang (a builtin call it
                // evaluates) is no variable length array, but a read its
                // evaluation notes still draws the warning.
                let clang_ice = clang && !info.ice && self.clang_ice_value(expression);
                let noted = clang_ice && self.clang_fold_note(expression).is_some();
                // A value Clang's fold reads from a `const` object (C99
                // §6.6p10, p. 96; PDF p. 108).
                let read = clang
                    && !self.reads_erred_binding(expression)
                    && !clang_ice
                    && (self
                        .clang_folded_bounds
                        .contains(&std::ptr::from_ref(expression).addr())
                        || (info.integer.is_some() && !info.folding.exceptional()))
                    && !info.ice;
                // Whether a warning says the bound was folded.
                let mut folded = false;
                if self.main_declarator {
                    value = self.main_array_bound(value, info, expression, source, fold_bounds);
                } else if value.is_some() && (noted || (clang_ice && info.folding.exceptional())) {
                    folded = true;
                    // Reported where the evaluation notes the read, else
                    // at the bound (an overflow's note is another).
                    let site = self.clang_fold_site(expression);
                    self.error(SemanticErrorKind::FoldedArrayBound, site, None, None);
                } else if value.is_some()
                    && !read
                    && !clang_ice
                    && (info.folding.exceptional()
                        || (info.integer.is_none()
                            && self.context.configuration.folds_exceptional_constants()))
                    && self.context.configuration.compiler_identity().rules()
                        == crate::configuration::RuleSet::Clang
                {
                    // Clang folds these in every scope, as a warning at the
                    // bound says.
                    folded = true;
                    let site = self.clang_fold_site(expression);
                    self.error(SemanticErrorKind::FoldedArrayBound, site, None, None);
                } else if value.is_some()
                    && !info.ice
                    && (info.folded_address() || self.clang_folds_comma(expression) || read)
                {
                    if clang {
                        // Clang folds a variably modified type whole, where its
                        // declaration asks (`Self::clang_fix_type`): the bound
                        // stays variable length until then.
                        if let Some(size) = value.and_then(Integer::to_u64) {
                            _ = self.deferred_bounds.insert(
                                std::ptr::from_ref(expression).addr(),
                                DeferredBound { size },
                            );
                            // Clang's code computes the array's size as a
                            // constant where it emits the bound as one.
                            if self.clang_code_constant(expression, true) {
                                _ = self
                                    .code_bounds
                                    .insert(std::ptr::from_ref(expression).addr(), size);
                            }
                        }
                        value = None;
                    } else if fold_bounds {
                        folded = true;
                        self.error(SemanticErrorKind::FoldedArrayBound, source, None, None);
                    } else {
                        value = None;
                    }
                }
                // A bound Clang's evaluator does not fold may still be a
                // constant in its code (`sizeof(int[n])`, `(g, 4)`).
                if clang
                    && value.is_none()
                    && !info.ice
                    && !self
                        .deferred_bounds
                        .contains_key(&std::ptr::from_ref(expression).addr())
                    && self.clang_code_constant(expression, false)
                    && let Some(size) = self.code_bound_value(expression)
                {
                    _ = self
                        .code_bounds
                        .insert(std::ptr::from_ref(expression).addr(), size);
                }
                if self.non_integer_bound(expression) {
                    self.error(SemanticErrorKind::InvalidArrayBound, source, None, None);
                    self.values.push(self.types.unknown());
                    return;
                }
                if value.is_none()
                    && (self.semantic_errors > errors_before
                        || self.unanalyzed_constant(expression))
                {
                    self.values.push(self.types.unknown());
                    return;
                }
                let bound = if let Some(value) = value {
                    if value.signed && value.value < 0 {
                        self.error(SemanticErrorKind::InvalidArrayBound, source, None, None);
                        self.values.push(self.types.unknown());
                        return;
                    }
                    // A bound beyond i128 is far beyond any object size.
                    if !self.validate_array_size(
                        element,
                        value.to_i128().unwrap_or(i128::MAX),
                        source,
                    ) {
                        self.values.push(self.types.unknown());
                        return;
                    }
                    if value.is_zero() {
                        let mut literal = expression;
                        while let ExpressionType::Parenthesized { expression, .. } = literal.kind {
                            literal = expression;
                        }
                        // Clang says nothing of a zero it folded.
                        if !matches!(literal.kind, ExpressionType::Constant(Constant::Integer(_)))
                            && !self.tainted
                            && (!clang || !folded)
                        {
                            self.report_extension(
                                crate::configuration::Feature::ZeroLengthArrays,
                                "zero-length array",
                                expression.source_vectors,
                            );
                        }
                    }
                    value
                        .to_u64()
                        .map_or_else(|| self.variable_bound(expression), ArrayBound::Constant)
                } else {
                    self.report_variable_length_array(expression);
                    self.variable_bound(expression)
                };
                let ty = self
                    .types
                    .intern(TypeKind::Array(element, bound))
                    .qualified(q);
                self.values.push(ty);
            },
            | Work::FunctionParameters(list, index, params, result, variadic, source, identity) =>
                if let Some(&p) = list.as_slice().get(index) {
                    self.work.push(Work::FunctionParameters(
                        list,
                        index + 1,
                        params,
                        result,
                        variadic,
                        source,
                        identity,
                    ));
                    self.work.push(Work::ParameterBase(
                        p,
                        params,
                        std::ptr::from_ref(&list.as_slice()[index]).addr(),
                        self.types.runtime_bounds.len(),
                    ));
                    self.implicit_parameter_type(p.declaration_specifiers, p.declarator);
                    // A C23 `auto` parameter already reports its storage
                    // class.
                    if p.declaration_specifiers.storage_class.is_none() {
                        _ = self.misplaced_inference(
                            p.declaration_specifiers.type_specifiers,
                            inference::InferenceFault::NotAllowedHere,
                            p.declaration_specifiers.source_vectors,
                        );
                    }
                    self.spec(p.declaration_specifiers, false);
                } else {
                    let scope = self.scope;
                    let params = params.finish(self.types.tu, self.scratch);
                    self.leave();
                    let mut parameters = ArenaVec::new_in(self.scratch);
                    let void = matches!(params,[Parameter {name:None,ty,..}] if matches!(self.types.nodes[ty.index],TypeKind::Scalar(Scalar::Void)) && ty.qualifiers.is_empty());
                    for p in params {
                        if !void {
                            if matches!(
                                self.types.nodes[p.ty.index],
                                TypeKind::Scalar(Scalar::Void)
                            ) {
                                self.error(
                                    SemanticErrorKind::InvalidParameter,
                                    source,
                                    p.name.map(|n| n.name),
                                    None,
                                );
                            }
                            parameters.push(p.ty.unqualified());
                        }
                    }
                    let prototype =
                        !list.is_empty() || self.context.configuration.standard() >= CStandard::C23;
                    let parameters = self.types.tu.alloc_slice_copy(&parameters);
                    _ = self.parameters.insert(identity, (params, scope));
                    let ty = self.types.intern(TypeKind::Function {
                        result,
                        parameters,
                        prototype,
                        variadic,
                        abi: types::FunctionAbi::DEFAULT,
                    });
                    let ty = self.with_inward_conventions(identity, ty);
                    self.values.push(ty);
                },
            | Work::ParameterBase(p, params, identity, member_start) => {
                let base = self.take_type();
                self.work.push(Work::ParameterDone(
                    p,
                    params,
                    self.types.runtime_bounds.len(),
                    identity,
                    member_start,
                ));
                self.reject_standard_alignment(p.declaration_specifiers.extensions);
                self.work.push(Work::DeclaredAlignment(DeclaredAlignment {
                    extensions: p.declaration_specifiers.extensions,
                    attributes: None,
                    declarator: p.declarator,
                    base,
                    can_weaken: false,
                    microsoft_object: false,
                }));
                if let Some(d) = p.declarator {
                    self.validate_parameter_arrays(d);
                    self.work.push(Work::Declarator(d, base, true, false));
                } else {
                    self.values.push(base);
                }
            },
            | Work::ParameterDone(p, params, bound_start, _identity, member_start) => {
                let mut ty = self.take_type();
                let written_functions =
                    self.written_function_types(p.declaration_specifiers, p.declarator);
                let original = ty;
                let site = self
                    .spec_evaluations(p.declaration_specifiers.type_specifiers)
                    .map(|operand_evaluations| BoundSiteFacts {
                        ty: original,
                        operand_evaluations,
                        bounds: self.site_bounds(
                            original,
                            bound_start,
                            member_start,
                            p.declaration_specifiers.type_specifiers,
                        ),
                    });
                // GNU: a record a parameter's type defines is laid out on
                // entry, with the parameter, so the bounds of its members
                // are the parameter's, not the function definition's, whose
                // definer could not see the parameters. A prototype's
                // parameter is never entered.
                self.parameter_layouts(member_start, bound_start);
                self.claim_member_bounds(member_start);
                let array_minimum = if let TypeKind::Array(_, bound) = self.types.nodes[ty.index] {
                    p.declarator
                        .filter(|d| {
                            d.kind.iter().any(|d| {
                                matches!(
                                    d,
                                    DirectDeclarator::Array {
                                        is_static: true,
                                        ..
                                    }
                                )
                            })
                        })
                        .map(|_| bound)
                } else {
                    None
                };
                ty = match self.types.nodes[ty.index] {
                    | TypeKind::Array(element, _) => self
                        .types
                        .intern(TypeKind::Pointer(element))
                        .qualified(ty.qualifiers),
                    | TypeKind::Function { .. } => self.types.intern(TypeKind::Pointer(ty)),
                    | _ => ty,
                };
                let name = p.declarator.and_then(Declarator::identifier);
                // C23 §6.7.7.4p2: `constexpr` is no parameter's storage
                // class either.
                if p.declaration_specifiers
                    .storage_class
                    .is_some_and(|s| s != StorageClass::Register)
                    || self.thread_storage(p.declaration_specifiers.extensions)
                    || Self::constexpr_storage(p.declaration_specifiers.extensions)
                {
                    self.error(
                        SemanticErrorKind::InvalidParameter,
                        p.source_vectors,
                        name.map(|n| n.name),
                        None,
                    );
                }
                // Clang refuses a storage-only `__fp16` parameter.
                if self.storage_half(ty) {
                    self.error(
                        SemanticErrorKind::Fp16Parameter,
                        p.source_vectors,
                        name.map(|n| n.name),
                        None,
                    );
                }
                // C99 §6.7.4p2: parameters declare objects, including
                // declarators adjusted from function types.
                if p.declaration_specifiers.function_specifiers.is_inline {
                    self.error(
                        SemanticErrorKind::InlineParameter,
                        p.source_vectors,
                        name.map(|n| n.name),
                        None,
                    );
                }
                let binding = name.map(|name| {
                    self.bind(
                        name,
                        ty,
                        BindingKind::Parameter,
                        Linkage::None,
                        Duration::Automatic,
                        None,
                    );
                    let binding = self.bindings.len() - 1;
                    if let Some(&alignment) = p.declarator.and_then(|d| {
                        self.declarator_alignments
                            .get(&d.kind.as_slice().as_ptr().addr())
                    }) {
                        _ = self.binding_alignments.insert(binding, alignment);
                    }
                    self.retain_written_parameter(binding, original, written_functions);
                    self.record_parameter_noreturn(binding, p.declaration_specifiers, p.declarator);
                    if let Some(minimum) = array_minimum {
                        _ = self
                            .correspondence
                            .parameter_minimums
                            .insert(binding, minimum);
                    }
                    binding
                });
                if let Some(site) = site {
                    self.record_bound_origins(
                        site.bounds,
                        BoundEvaluationSite::Parameter(self.next_parameter),
                    );
                }
                self.attributes.parameter_nonnull = None;
                self.attributes.availability.specifiers_start =
                    p.declaration_specifiers.source_vectors;
                self.declaration_attributes(
                    attributes::Subject::Parameter(binding),
                    p.declaration_specifiers.extensions,
                    p.declarator,
                );
                if let Some(binding) = binding {
                    self.inherit_typedef_alloc_size(binding, p.declaration_specifiers);
                }
                if self.attributes.availability.marked {
                    self.report_specifier_availability(
                        p.declaration_specifiers.type_specifiers,
                        p.source_vectors,
                        attributes::AvailabilityLevel::None,
                        attributes::AvailabilityLevel::None,
                    );
                }
                // An unnamed parameter's type is known only here.
                let nonnull = self
                    .attributes
                    .parameter_nonnull
                    .take()
                    .filter(|_| self.pointer_target(ty).is_some());
                if let (Some(binding), Some(site)) = (binding, nonnull) {
                    _ = self.attributes.own_nonnull.insert(binding, site);
                }
                self.next_parameter += 1;
                params.push(
                    self.scratch,
                    Parameter {
                        written_functions,
                        site,
                        binding,
                        name,
                        ty,
                        array_minimum,
                        original,
                        nonnull,
                    },
                );
            },
            | Work::RecordMembers(tag, list, index, members) => {
                if let Some(&member) = list.as_slice().get(index) {
                    self.work
                        .push(Work::RecordMembers(tag, list, index + 1, members));
                    // A marked member declaration ends before the next
                    // member and before the record's own checks.
                    self.enter_extension_chain(member.extensions);
                    if let Some(assertion) = member.assertion {
                        self.taint(assertion.recovered);
                        self.work.push(Work::RequireConstant(
                            assertion.expression,
                            Some(assertion),
                            self.semantic_errors,
                        ));
                        self.work.push(Work::Eval(assertion.expression));
                        self.constant_expression(
                            assertion.expression,
                            exceptional_constants::ConstantSite::StaticAssertion,
                        );
                        return;
                    }
                    self.check_extension_chain(member.extensions);
                    self.implicit_member_type(member);
                    self.work.push(Work::RecordMemberBase(tag, member, members));
                    self.work.push(Work::VectorAttributes(
                        member.extensions,
                        vectors::AttributeSite::MemberSpecifiers {
                            type_after: member.type_after_attributes,
                        },
                    ));
                    _ = self.misplaced_inference(
                        member.type_specifiers,
                        inference::InferenceFault::NotAllowedHere,
                        member.source_vectors,
                    );
                    self.work.push(Work::Spec(
                        member.type_specifiers,
                        member.type_qualifiers,
                        member.source_vectors,
                        false,
                    ));
                    let mut extension = member.extensions;
                    while let Some(item) = extension {
                        if let SpecifierExtensionKind::Alignment(operand) = item.kind {
                            self.syntax_operand(operand);
                        }
                        extension = item.next;
                    }
                } else {
                    self.complete_record(tag, members.finish(self.types.tu, self.scratch));
                }
            },
            | Work::RecordMemberBase(tag, member, members) => {
                let base = self.take_type();
                let attributes = self.layout_attribute_chain(member.extensions);
                if member.struct_declarator_list.is_empty() {
                    // GCC gives a `copy` on an anonymous member to its type.
                    if self.gcc_identity() {
                        let lists = self.declaration_attribute_lists(member.extensions, None);
                        _ = self.member_copy(&lists, base, false, true, false, 0);
                    }
                    let anonymous_base = self.declared_alignment(
                        base,
                        DeclaredAlignment {
                            extensions: member.extensions,
                            attributes: None,
                            declarator: None,
                            base,
                            can_weaken: attributes.packed || self.types.tags[tag].packed.get(),
                            microsoft_object: false,
                        },
                    );
                    if let Some(anonymous) = self.anonymous_member(tag, member, anonymous_base) {
                        members.push(self.scratch, anonymous);
                    }
                }
                for &d in member.struct_declarator_list.iter().rev() {
                    self.work.push(Work::MemberBase(
                        tag,
                        d,
                        base,
                        member,
                        attributes.packed,
                        members,
                    ));
                }
                if self.unmodeled_extension(member.extensions)
                    || member
                        .struct_declarator_list
                        .iter()
                        .any(|d| self.unmodeled_extension(d.attributes))
                {
                    self.types.tags[tag].tainted.set(true);
                }
            },
            | Work::MemberBase(tag, d, base, member, spec_packed, members) => {
                self.work.push(Work::MemberBaseDone(
                    tag,
                    d,
                    base,
                    member,
                    spec_packed,
                    members,
                ));
                self.check_extension_chain(d.attributes);
                self.attribute_chain_operands(d.attributes);
            },
            | Work::MemberBaseDone(tag, d, base, member, spec_packed, members) => {
                let extensions = member.extensions;
                let packed = spec_packed
                    || self.layout_attribute_chain(d.attributes).packed
                    || d.declarator
                        .is_some_and(|decl| self.packed_declarator(decl));
                self.work.push(Work::MemberDone(
                    tag,
                    d,
                    members,
                    self.semantic_errors,
                    packed,
                    member,
                ));
                if d.bitfield_width.is_some() {
                    self.reject_standard_alignment(extensions);
                }
                self.work.push(Work::DeclaredAlignment(DeclaredAlignment {
                    extensions,
                    attributes: d.attributes,
                    declarator: d.declarator,
                    base,
                    can_weaken: packed || self.types.tags[tag].packed.get(),
                    microsoft_object: false,
                }));
                self.work.push(Work::VectorAttributes(
                    d.attributes,
                    vectors::AttributeSite::MemberDeclarator,
                ));
                if let Some(decl) = d.declarator {
                    _ = self.member_declarators.insert(decl.kind.as_ptr().addr());
                    self.work.push(Work::Declarator(decl, base, false, true));
                } else {
                    self.values.push(base);
                }
            },
            | Work::MemberDone(tag, d, members, errors_before, packed, member) => {
                let ty = self.take_type();
                let ty = if d.bitfield_width.is_some() {
                    self.plain_bit_field_type(member.type_specifiers, ty)
                } else {
                    ty
                };
                // Clang folds a member's variably modified type whole
                // (`ActOnField`). C99: §6.7.2.1 paragraph 8, p. 102; PDF
                // p. 114.
                let ty = match d.declarator {
                    | Some(declarator) => {
                        let attempt = self.declarator_writes_bounds(Some(declarator), ty);
                        self.clang_fix_type(
                            ty,
                            attempt,
                            declarator
                                .identifier()
                                .map_or(declarator.source_vectors, |name| name.source_vectors),
                        )
                    },
                    | None => ty,
                };
                if let Some(name) = d.declarator.and_then(Declarator::identifier) {
                    if self.unused.cl {
                        _ = self.cl_written_fields.insert(
                            (tag, name.name),
                            cl_warnings::Written::member(&member, d.declarator),
                        );
                    }
                    let written = self.written_function_types(
                        DeclarationSpecifiers {
                            type_specifiers: member.type_specifiers,
                            type_qualifiers: member.type_qualifiers,
                            ..DeclarationSpecifiers::default()
                        },
                        d.declarator,
                    );
                    if !written.is_empty() {
                        _ = self
                            .function_extensions
                            .written_fields
                            .insert((tag, name.name), written);
                    }
                    self.record_field_noreturn(tag, name.name, d, member, ty);
                }
                let named = d
                    .declarator
                    .and_then(Declarator::identifier)
                    .map(|name| (tag, name, ty));
                // Clang checks the member a `counted_by` names among the
                // earlier ones.
                if !self.gcc_identity() {
                    let mut lists = self.declaration_attribute_lists(member.extensions, None);
                    lists.extend(self.declaration_attribute_lists(d.attributes, d.declarator));
                    self.check_counted_by(tag, members, &lists, member.source_vectors);
                }
                // GCC reports a member's attribute faults at the member.
                let declarator = d
                    .declarator
                    .map_or_else(SourceVectors::default, |declarator| {
                        declarator.source_vectors
                    });
                self.enter_declaration(member.source_vectors, declarator, declarator);
                self.declaration_attributes(
                    attributes::Subject::Member(named),
                    d.attributes,
                    d.declarator,
                );
                self.member_specifier_alloc_size(named, member.extensions);
                self.member_specifier_nonstring(named, member.extensions);
                // A member's own specifiers mark it too.
                self.attributes.availability.specifiers_start = member.source_vectors;
                self.member_specifier_availability(named, member.extensions);
                if self.attributes.availability.marked {
                    let own = self
                        .written_level(member.extensions, d.declarator, false)
                        .max(self.written_level(d.attributes, None, false));
                    self.report_specifier_availability(
                        member.type_specifiers,
                        d.source_vectors,
                        own,
                        attributes::AvailabilityLevel::None,
                    );
                }
                let mut explicit_alignment = if self.semantic_errors == errors_before {
                    self.explicit_member_alignment(member.extensions, d.attributes, d.declarator)
                } else {
                    0
                };
                // GCC's `copy` carries an alignment and packing to a member.
                let mut packed = packed;
                let mut copied = 0;
                if self.gcc_identity() {
                    let mut lists = self.declaration_attribute_lists(member.extensions, None);
                    lists.extend(self.declaration_attribute_lists(d.attributes, d.declarator));
                    if let Some((alignment, packs)) = self.member_copy(
                        &lists,
                        ty,
                        d.bitfield_width.is_some(),
                        d.declarator.is_none(),
                        packed,
                        explicit_alignment,
                    ) {
                        packed |= packs;
                        copied = alignment;
                    }
                }
                let ty = if copied == 0 {
                    ty
                } else {
                    explicit_alignment = copied;
                    ty.with_alignment(copied)
                };
                if let Some(name) = d.declarator.and_then(Declarator::identifier)
                    && let Some(level) =
                        self.written_flex_level(member.extensions, d.attributes, d.declarator)
                {
                    _ = self.member_flex_levels.insert((tag, name.name), level);
                }
                self.work.push(Work::MemberWidth(
                    tag,
                    d,
                    ty,
                    members,
                    errors_before,
                    packed,
                    explicit_alignment,
                ));
                if let Some(width) = d.bitfield_width {
                    self.work.push(Work::Eval(width.expression()));
                    self.constant_expression(
                        width.expression(),
                        exceptional_constants::ConstantSite::BitFieldWidth(
                            d.declarator
                                .and_then(Declarator::identifier)
                                .map(|name| name.name),
                        ),
                    );
                } else {
                    self.integers.push(None);
                }
            },
            | Work::MemberWidth(tag, d, ty, members, errors_before, packed, explicit_alignment) => {
                let value = self.integers.pop().flatten();
                // C99 §6.7.2.1p2-4: retain rejected members for recovery,
                // without repeating their constraints during completion.
                let mut invalid = self.semantic_errors != errors_before;
                let width = if d.bitfield_width.is_some() {
                    let valid = value.and_then(|v| v.to_u64().and_then(|n| u32::try_from(n).ok()));
                    let bits = self
                        .integer_type(ty)
                        .filter(|_| !matches!(self.types.nodes[ty.index], TypeKind::Atomic(_)))
                        .map(|(bits, _)| bits);
                    let name = d.declarator.and_then(Declarator::identifier);
                    if valid.is_none()
                        || bits.is_none()
                        || valid > bits
                        || (valid == Some(0) && name.is_some())
                    {
                        invalid = true;
                        if !self.types.unanalyzed(ty)
                            && self.semantic_errors == errors_before
                            && !d
                                .bitfield_width
                                .is_some_and(|w| self.unanalyzed_constant(w.expression()))
                        {
                            self.error(
                                if bits.is_none() {
                                    SemanticErrorKind::InvalidBitFieldType
                                } else if value.is_none() {
                                    SemanticErrorKind::InvalidConstant
                                } else if valid.is_none() || valid > bits {
                                    SemanticErrorKind::InvalidBitFieldWidth
                                } else {
                                    SemanticErrorKind::NamedZeroWidthBitField
                                },
                                d.source_vectors,
                                name.map(|n| n.name),
                                None,
                            );
                        }
                        self.types.tags[tag].tainted.set(true);
                    }
                    valid
                } else {
                    None
                };
                let name = d.declarator.and_then(Declarator::identifier);
                if let Some(name) = name
                    && let Some(declarator) = d.declarator
                    && let Some(&alignment) = self
                        .declarator_alignments
                        .get(&declarator.kind.as_slice().as_ptr().addr())
                {
                    _ = self.member_alignments.insert((tag, name.name), alignment);
                }
                if self.variably_modified(ty) {
                    let identity = self.context.configuration.compiler_identity();
                    if identity == crate::configuration::CompilerIdentity::Gcc
                        && self.scopes[self.scope].kind != ScopeKind::File
                    {
                        // GNU extension: GCC accepts a variably modified
                        // member in block and prototype scope and lays the
                        // record out when its declaration is reached
                        // (`variable_size` in GCC's `stor-layout.cc`), as
                        // completion does (`VariableRecord`).
                        self.types.tags[tag].variable_members.set(true);
                        let record = self.types.intern(TypeKind::Tag(tag));
                        self.types.mark_variably_modified(record);
                    } else {
                        invalid = true;
                        self.error(
                            if identity.rules() == crate::configuration::RuleSet::Clang {
                                SemanticErrorKind::VariableMember
                            } else {
                                SemanticErrorKind::FileScopeVariableType
                            },
                            name.map_or(d.source_vectors, |n| n.source_vectors),
                            name.map(|n| n.name),
                            None,
                        );
                        self.types.tags[tag].tainted.set(true);
                    }
                }
                if let Some(name) = name
                    && let Some(previous) = self
                        .member_names
                        .insert((tag, name.name), name.source_vectors)
                {
                    self.error(
                        SemanticErrorKind::DuplicateMember,
                        name.source_vectors,
                        Some(name.name),
                        Some(previous),
                    );
                }
                members.push(
                    self.scratch,
                    Member {
                        name,
                        source_vectors: d.source_vectors,
                        invalid,
                        ty,
                        width,
                        offset: 0,
                        bit_offset: 0,
                        anonymous: false,
                        packed,
                        explicit_alignment,
                        placed_alignment: 0,
                    },
                );
            },
            | Work::EnumMembers(tag, list, index, previous) =>
                self.enum_member(tag, list, index, previous),
            | Work::EnumeratorDone(tag, list, index, errors_before, invalid_implicit) =>
                self.enumerator_done(tag, list, index, errors_before, invalid_implicit),
            | Work::Eval(expression) => self.evaluate(expression),
            | Work::Unary(op, source, ty) => {
                let value = self.integers.pop().flatten();
                let result = value
                    .and_then(|v| self.wide.unary(v, op))
                    .and_then(|v| self.bit_int_result(v, ty));
                if value.is_some() && result.is_none() {
                    self.exceptional_constant(source);
                }
                self.integers.push(result);
            },
            | Work::Binary(op, source, ty, common) => {
                let right = self.integers.pop().flatten();
                let left = self.integers.pop().flatten();
                // Expression typing has already reported a sign-bit shift.
                let result =
                    left.zip(right)
                        .and_then(|(l, r)| match self.bit_int_shift(op, l, r, ty) {
                            | Some((result, _)) => result,
                            | None => {
                                let (l, r) = self.hold_bit_int_operands(common, l, r);
                                self.wide
                                    .binary(l, op, r)
                                    .or_else(|| l.sign_bit_shift(op, r))
                                    .or_else(|| l.wrapping_shift(op, r).map(|(value, _)| value))
                                    .and_then(|v| self.bit_int_result(v, ty))
                            },
                        });
                if left.is_some() && right.is_some() && result.is_none() {
                    self.exceptional_constant(source);
                }
                self.integers.push(result);
            },
            | Work::Logical(op, right, source) => {
                let left = self.integers.pop().flatten();
                if let Some(l) = left {
                    if (op == BinaryOperator::LogicalAnd && l.is_zero())
                        || (op == BinaryOperator::LogicalOr && !l.is_zero())
                    {
                        self.integers
                            .push(Some(Integer::int(i128::from(!l.is_zero()))));
                    } else {
                        self.integers.push(left);
                        let int = self.types.scalar(Scalar::Int);
                        self.work.push(Work::Binary(op, source, int, None));
                        self.work.push(Work::Eval(right));
                    }
                } else {
                    self.integers.push(None);
                }
            },
            | Work::Conditional(c) =>
                if let Some(value) = self.integers.pop().flatten() {
                    let selected = if value.is_zero() {
                        c.else_expression
                    } else {
                        c.then_expression
                    };
                    if let Some((bits, signed)) = self.conditional_model(c) {
                        self.work.push(Work::ConvertInteger(bits, signed));
                    }
                    self.work.push(Work::Eval(selected));
                } else {
                    self.integers.push(None);
                },
            | Work::ConvertInteger(bits, signed) => {
                let value = self.integers.pop().flatten();
                self.integers
                    .push(value.map(|v| self.wide.convert(v, bits, signed)));
            },
            | Work::CastBase(operand, source) => {
                let ty = self.take_type();
                let mut operand = operand;
                while let ExpressionType::Parenthesized { expression } = operand.kind {
                    operand = expression;
                }
                if let ExpressionType::Constant(Constant::Float(value)) = operand.kind {
                    let result = self.float_cast(ty, value);
                    if result.is_none()
                        && self.integer_type(ty).is_some()
                        && matches!(
                            value,
                            super::preprocessing::FloatTokenType::Float(_)
                                | super::preprocessing::FloatTokenType::Double(_)
                                | super::preprocessing::FloatTokenType::LongDouble(_)
                                | super::preprocessing::FloatTokenType::Float32(_)
                                | super::preprocessing::FloatTokenType::Float64(_)
                                | super::preprocessing::FloatTokenType::Float32x(_)
                                | super::preprocessing::FloatTokenType::Float64x(_)
                                | super::preprocessing::FloatTokenType::Float16(_)
                                | super::preprocessing::FloatTokenType::BFloat16(_)
                        )
                    {
                        self.exceptional_constant(source);
                    }
                    self.integers.push(result);
                    return;
                }
                self.work.push(Work::CastDone(ty, source));
                self.work.push(Work::Eval(operand));
            },
            | Work::CastDone(ty, _source) => {
                let value = self.integers.pop().flatten();
                let result = value.zip(self.integer_type(ty)).map(|(v, (bits, signed))| {
                    if self.converts_as_bool(ty) {
                        Integer {
                            value:  i128::from(!v.is_zero()),
                            bits:   1,
                            signed: false,
                            wide:   None,
                        }
                    } else {
                        self.wide.convert(v, bits, signed)
                    }
                });
                self.integers.push(result);
            },
            | Work::SizeofDone(align, source) => {
                let ty = self.take_type();
                let gnu_unit_size = self.context.configuration.gnu_extensions()
                    && matches!(
                        self.types.nodes[ty.index],
                        TypeKind::Scalar(Scalar::Void) | TypeKind::Function { .. }
                    );
                // C11 §6.5.3.4p3: array alignment is its element alignment,
                // even when sizeof is runtime-valued (extension in C99).
                let value = if align {
                    self.types.alignment(ty)
                } else {
                    self.types.layout(ty).map(|layout| layout.size)
                }
                .or_else(|| gnu_unit_size.then_some(1));
                if value.is_none()
                    && !self.types.unanalyzed(ty)
                    // C99 §6.5.3.4p2: sizeof a VLA is not an integer
                    // constant, including when an inner dimension varies.
                    && !self.types.variably_modified(ty)
                {
                    self.error(SemanticErrorKind::InvalidConstant, source, None, None);
                }
                self.integers.push(value.map(|value| Integer {
                    value:  i128::from(value),
                    bits:   64,
                    signed: false,
                    wide:   None,
                }));
            },
        }
    }
}

/// Temporary declaration syntax used after the complete type is constructed.
/// C11: §6.7.5 paragraph 4, p. 127; PDF p. 145 (the original requirement
/// and the combined explicit request must remain distinct).
#[derive(Clone, Copy)]
struct DeclaredAlignment<'tu> {
    extensions:       Option<&'tu SpecifierExtension<'tu>>,
    attributes:       Option<&'tu SpecifierExtension<'tu>>,
    declarator:       Option<Declarator<'tu>>,
    base:             TypeId,
    can_weaken:       bool,
    microsoft_object: bool,
}

/// A bound Clang's fold gives a value, where no integer constant
/// expression does ([`Analyzer::deferred_bounds`]).
#[derive(Clone, Copy)]
struct DeferredBound {
    /// The folded number of elements.
    size: u64,
}

// Continuations compose type construction, ICE evaluation and structural
// walking. No task invokes the driver recursively, including nested
// record/function types.
#[derive(Clone, Copy)]
enum Work<'tu, 's> {
    RestoreReferenceFunction(Option<usize>),
    RestoreReferenceOwner(Option<usize>),
    RestoreInitializerValue(Option<usize>),
    DeclaredAlignment(DeclaredAlignment<'tu>),
    Root(ExternalDeclaration<'tu>),
    Declaration(&'tu Declaration<'tu>),
    /// A declaration whose specifiers are analyzed, and the number of
    /// runtime bounds before them.
    DeclarationBase(&'tu Declaration<'tu>, usize),
    DeclarationDeclarator(Declarator<'tu>, DeclarationSpecifiers<'tu>, TypeId, bool),
    BindReady(
        Declarator<'tu>,
        DeclarationSpecifiers<'tu>,
        bool,
        usize,
        TypeId,
    ),
    Bind(Declarator<'tu>, DeclarationSpecifiers<'tu>, bool, usize),
    /// A declarator and its initializer are complete; a cleanup variable's
    /// region opens here.
    DeclarationEnd(usize),
    /// Enters, replaces or leaves Clang's context for uses of `deprecated`
    /// and `unavailable` declarations.
    Availability(attributes::AvailabilityWork),
    Function(&'tu FunctionDefinition<'tu>),
    /// A function definition whose specifiers are analyzed, and the number
    /// of runtime bounds before them.
    FunctionBase(&'tu FunctionDefinition<'tu>, usize),
    FunctionBody(&'tu FunctionDefinition<'tu>, usize),
    FunctionBodyReady(&'tu FunctionDefinition<'tu>, TypeId),
    FunctionWork(functions::FunctionWork<'tu>),
    StatementWork(statements::StatementWork<'tu>),
    Statement(&'tu Statement<'tu>, bool),
    BlockItem(BlockItem<'tu>),
    Expression(&'tu Expression<'tu>),
    ExpressionDone(&'tu Expression<'tu>),
    ValueExpression(&'tu Expression<'tu>),
    CompoundInitializer(&'tu Expression<'tu>, &'tu Initializer<'tu>),
    /// Starts (`true`) or ends the operand of `?:`, `&&` or `||` taken when
    /// the condition has the truth value given, which silences evaluation
    /// warnings if it does not.
    SkippedOperand(&'tu Expression<'tu>, bool, bool),
    /// Enters (`true`) or leaves an unevaluated operand.
    Unevaluated(bool),
    /// Enters (`true`) or leaves an integer constant expression that is not
    /// scheduled as a constant context, for [`Analyzer::nan_source`].
    TranslationNans(bool),
    /// Leaves the operands of an expression that stores or calls at run time,
    /// restoring the enclosing [`Analyzer::runtime_floor`].
    LeaveRuntimeNans(Option<u32>),
    /// Enters (`true`) or leaves the typing of an array bound
    /// ([`Analyzer::array_bound_typing`]).
    ArrayBoundTyping(bool),
    /// Leaves a compound statement that set the floating environment's
    /// access, restoring the enclosing state ([`Analyzer::fenv_access`]).
    RestoreFenvAccess(bool),
    /// Leaves a compound statement that set a constant rounding mode,
    /// restoring the enclosing one ([`Analyzer::static_rounding`]).
    RestoreFenvRound(Option<crate::translation_phases::pragma_fenv::RoundingDirection>),
    /// Leaves a declaration or function definition marked `__extension__`.
    LeaveExtension,
    /// Enters a context requiring a constant.
    ConstantContext,
    /// Leaves it, for the evaluation of the constant at this site.
    ConstantContextEnd(exceptional_constants::ConstantSite),
    /// Starts (`true`) or ends an association of a generic selection whose
    /// type name is given, which GCC does not warn in unless it matches.
    GenericAssociation(
        &'tu super::parsing::GenericSelection<'tu>,
        &'tu TypeName<'tu>,
        bool,
    ),
    /// Restores the full expression around a statement expression or a
    /// compound literal, whose parts are full expressions of their own.
    RestoreFullExpression(u32, usize, usize, reachability::CompletionMark),
    /// A declaration's initializer is done, and with it, under Clang's
    /// rules, the checks of its conversions; restores the mark before it.
    FinishInitializerChecks(&'tu Initializer<'tu>, reachability::CompletionMark),
    /// The operands of an `asm` statement are done: under Clang's rules
    /// the checks of their conversions are dropped, as no full expression
    /// finishes them; restores the mark before them.
    DropCompletedChecks(reachability::CompletionMark),
    InitializeDeclaration(Declarator<'tu>, &'tu Initializer<'tu>),
    /// One init-declarator of a C23 `auto` or GNU `__auto_type`
    /// declaration, by index: its form is checked and its initializer
    /// analyzed before it is typed and bound.
    InferDeclarator(&'tu Declaration<'tu>, usize),
    /// The inferred declarator's initializer is analyzed; type it.
    InferType(&'tu Declaration<'tu>, usize),
    /// The inferred type is qualified; bind the declarator.
    InferQualified(&'tu Declaration<'tu>, usize),
    /// The inferred declarator is bound; initialize it, recording whether
    /// unreachable code omits the initialization.
    InferInitialization(&'tu Declaration<'tu>, usize, bool, functions::ReferenceMark),
    /// An inferred declarator's initializer has been analyzed.
    EndInference,
    /// A `constexpr` declaration or compound literal has been analyzed.
    EndUnderspecified,
    InitializeDone(usize, &'tu Initializer<'tu>),
    /// A controlling expression, whether it must be an integer, and the
    /// statement it controls.
    Condition(ExpressionSlot<'tu>, bool, SourceVectors),
    RequireConstant(
        &'tu Expression<'tu>,
        Option<&'tu super::parsing::StaticAssertion<'tu>>,
        usize,
    ),
    Slot(ExpressionSlot<'tu>),
    Initializer(&'tu Initializer<'tu>),
    PopScope,
    RestoreTaint(bool),
    RestoreParameterMode(bool),
    /// Sets whether exceptional evaluation makes an array bound variable
    /// rather than reporting an overflow.
    RuntimeBound(bool),
    /// Restores [`Analyzer::main_declarator`].
    MainDeclarator(bool),
    OldSignature(&'tu FunctionDefinition<'tu>),
    DiscardType,
    /// Takes the type on top of the stack as the fixed underlying type of
    /// the enumeration tag, when the flag says to, written at the source.
    EnumUnderlying(usize, bool, SourceVectors),
    VectorAttributes(Option<&'tu SpecifierExtension<'tu>>, vectors::AttributeSite),
    VectorAttributesDone(Option<&'tu SpecifierExtension<'tu>>, vectors::AttributeSite),
    VectorDeclaratorAttributes(ArenaList<'tu, DirectDeclarator<'tu>>),
    UnknownType(UnmodeledType),
    /// Checks a `_BitInt` width once its expression is typed: the width,
    /// whether the type is signed, the specifier's source and the error
    /// count before the width was analyzed.
    BitIntWidth(&'tu Expression<'tu>, bool, SourceVectors, usize),
    Spec(TypeSpecifiers<'tu>, TypeQualifiers, SourceVectors, bool),
    SpecDone(TypeSpecifiers<'tu>, TypeQualifiers, SourceVectors, bool),
    Qualify(TypeQualifiers, SourceVectors),
    TypeName(&'tu TypeName<'tu>, bool),
    /// A type name whose specifiers are typed, and where the runtime bounds
    /// they wrote began.
    TypeNameBase(&'tu TypeName<'tu>, bool, usize),
    /// A typed type name, where its declarator's runtime bounds began and
    /// where its specifiers' did.
    TypeNameDone(&'tu TypeName<'tu>, usize, usize),
    Declarator(Declarator<'tu>, TypeId, bool, bool),
    DeclaratorDone(Declarator<'tu>, TypeId, bool, bool),
    Direct(&'tu DirectDeclarator<'tu>, SourceVectors, bool, bool),
    ArrayDone(
        TypeId,
        TypeQualifiers,
        &'tu Expression<'tu>,
        SourceVectors,
        usize,
        bool,
    ),
    FunctionParameters(
        ArenaList<'tu, ParameterDeclaration<'tu>>,
        usize,
        &'s Collection<'s, Parameter<'tu>>,
        TypeId,
        bool,
        SourceVectors,
        usize,
    ),
    /// A parameter whose specifiers are typed: its list, its identity, and
    /// where the runtime bounds its specifiers wrote began.
    ParameterBase(
        ParameterDeclaration<'tu>,
        &'s Collection<'s, Parameter<'tu>>,
        usize,
        usize,
    ),
    /// A typed parameter: its list, where its declarator's runtime bounds
    /// began, its identity, and where its specifiers' did.
    ParameterDone(
        ParameterDeclaration<'tu>,
        &'s Collection<'s, Parameter<'tu>>,
        usize,
        usize,
        usize,
    ),
    RecordMembers(
        usize,
        ArenaList<'tu, StructDeclaration<'tu>>,
        usize,
        &'s Collection<'s, Member>,
    ),
    RecordMemberBase(usize, StructDeclaration<'tu>, &'s Collection<'s, Member>),
    MemberBase(
        usize,
        StructDeclarator<'tu>,
        TypeId,
        StructDeclaration<'tu>,
        bool,
        &'s Collection<'s, Member>,
    ),
    MemberBaseDone(
        usize,
        StructDeclarator<'tu>,
        TypeId,
        StructDeclaration<'tu>,
        bool,
        &'s Collection<'s, Member>,
    ),
    MemberDone(
        usize,
        StructDeclarator<'tu>,
        &'s Collection<'s, Member>,
        usize,
        bool,
        StructDeclaration<'tu>,
    ),
    MemberWidth(
        usize,
        StructDeclarator<'tu>,
        TypeId,
        &'s Collection<'s, Member>,
        usize,
        bool,
        u32,
    ),
    EnumMembers(
        usize,
        ArenaList<'tu, Enumerator<'tu>>,
        usize,
        Option<Integer>,
    ),
    EnumeratorDone(usize, ArenaList<'tu, Enumerator<'tu>>, usize, usize, bool),
    Eval(&'tu Expression<'tu>),
    /// An operator of an integer constant expression, with its result
    /// type, to which a bit-precise result converts, and for a binary one
    /// the narrow bit-precise type its operands convert to, if any
    /// (`narrow_bit_int_common`).
    Unary(UnaryOperator, SourceVectors, TypeId),
    Binary(BinaryOperator, SourceVectors, TypeId, Option<(u32, bool)>),
    Logical(BinaryOperator, &'tu Expression<'tu>, SourceVectors),
    Conditional(&'tu ConditionalExpression<'tu>),
    CastBase(&'tu Expression<'tu>, SourceVectors),
    CastDone(TypeId, SourceVectors),
    ConvertInteger(u32, bool),
    SizeofDone(bool, SourceVectors),
    Atomic(SourceVectors),
    TypeofDone(&'tu ExtendedType<'tu>),
    /// The statement or declaration that takes unevaluated record layouts
    /// ends (`bound_sites.rs`).
    EndLayoutTarget,
    /// A statement expression whose body began writing runtime bounds at
    /// this index ends (`bound_sites.rs`).
    EndStatementExpressionLayouts(usize),
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact about where analysis stands."
)]
struct Analyzer<'a, 'tu, 's> {
    references:               ArenaVec<'tu, EntityReference>,
    // Deterministic scaling-test counts: VM ancestors, offset members,
    // initializer type nodes, initializer plan steps, expressions read for
    // a side effect, implicit conversion roots walked, conversions examined
    // there, and operand ranges computed. They are absent from production
    // compilation.
    #[cfg(test)]
    review_steps:             Cell<[usize; 8]>,
    /// [`Analyzer::clang_integer_constant`] of each `case` value, in order,
    /// for the table test of Clang's integer constant expressions.
    #[cfg(test)]
    constant_probes:          ArenaVec<'s, clang_constants::ClangConstant>,
    /// Where the error limit ends analysis ([`Analyzer::past_error_limit`]).
    error_stop:               diagnostics::AnalysisErrorStop,
    context:                  &'a mut Context<'tu>,
    scratch:                  &'s Bump,
    types:                    TypeInterner<'tu, 's>,
    pack_alignments:          &'s [(usize, u32)],
    bindings:                 ArenaVec<'tu, Binding>,
    symbol_requests:          ArenaVec<'s, entities::PendingSymbolRequest<'tu>>,
    definitions:              ArenaVec<'tu, Definition>,
    /// Indexed by the function definition's traversal id.
    function_records:         ArenaVec<'tu, FunctionRecord<'tu>>,
    /// Each enumerator with its tag and value, kept only for debug
    /// information; other phases read an enumerator through its binding.
    enumerators:              ArenaVec<'tu, RetainedEnumerator>,
    scopes:                   ArenaVec<'tu, Scope>,
    type_names:               ArenaVec<'s, (&'tu TypeName<'tu>, TypeId)>,
    retained_type_names:      ArenaMap<'tu, usize, TypeNameId>,
    declaration_sites:        ArenaMap<'tu, usize, BoundSiteFacts<'tu>>,
    /// The bounds a nested function definition's own type writes, by
    /// definition identity, which its definer evaluates (GNU).
    definition_bounds:        ArenaMap<'tu, usize, &'tu [usize]>,
    type_name_sites:          ArenaMap<'s, usize, BoundSiteFacts<'tu>>,
    size_query_sites:         ArenaMap<'tu, usize, SizeQueryFacts<'tu>>,
    typeof_sites:             ArenaMap<'s, usize, BoundSiteFacts<'tu>>,
    scope:                    usize,
    entries:                  ArenaVec<'s, Entry>,
    visible:                  ArenaMap<'s, (Namespace, StringCacheId), usize>,
    external:                 ArenaMap<'s, StringCacheId, usize>,
    scope_entries:            ArenaVec<'s, &'s Collection<'s, usize>>,
    parameters:               ArenaMap<'s, usize, (&'tu [Parameter<'tu>], usize)>,
    /// The direct declarators (by address) of structure and union members,
    /// whose alignment-only attributes align the member's storage.
    member_declarators:       ArenaSet<'s, usize>,
    /// What lies inside each `( declarator )` analyzed (by address), as
    /// [`Self::unmeasured_declarator`] counts it at each nesting level.
    declarator_suffixes:      ArenaMap<'s, usize, clang_constants::DeclaratorSuffix>,
    /// Whether the declaration typed last wrote a calling convention for
    /// the function it declares ([`Self::declared_convention`]), which its
    /// binding reads.
    convention_written:       bool,
    /// How the declaration being bound spelled Clang's
    /// `no_caller_saved_registers`, which its redeclaration error names.
    no_caller_saved_spelling: Option<&'static str>,
    /// The function bindings whose declaration wrote a calling convention,
    /// which Clang compares with a redeclaration's
    /// ([`Self::merge_redeclared_convention`]).
    written_conventions:      ArenaSet<'s, usize>,
    /// The array bounds Clang's fold of a `const` object's value, not an
    /// integer constant expression, gave a value
    /// ([`Self::clang_constant_fold`]): a file-scope or static array's is
    /// a constant, with a warning, and any other's is variable length.
    clang_folded_bounds:      ArenaSet<'s, usize>,
    /// The expressions constant contexts evaluate whole
    /// ([`Self::constant_expression`]): Clang folds such a root or none of
    /// it.
    constant_roots:           ArenaSet<'s, usize>,
    /// The operands whose constant an assignment's conversion check found
    /// only by Clang's fold ([`Self::assignment_constant`]), by address:
    /// the implicit conversion walk leaves them to it.
    assignment_folds:         ArenaSet<'s, usize>,
    /// The bindings whose declaration reported an error.
    erred_bindings:           ArenaSet<'s, usize>,
    /// Where each compound literal begins, by its type name: Clang reports a
    /// type it folds there.
    compound_literal_names:   ArenaMap<'s, usize, SourceVectors>,
    /// The bounds Clang's fold gives a value without an integer constant
    /// expression, by expression: they stay variable length until their
    /// declaration folds its type whole ([`Self::clang_fix_type`]).
    deferred_bounds:          ArenaMap<'s, usize, DeferredBound>,
    /// The variable length bounds whose value Clang's generated code has
    /// as a constant ([`Self::clang_code_constant`]), by expression: what
    /// `__builtin_constant_p` and the object size queries see in function
    /// code ([`Self::code_type_size`]).
    code_bounds:              ArenaMap<'s, usize, u64>,
    /// [`Self::code_object_size`] is sizing: [`Self::code_bounds`] size
    /// variable length arrays.
    code_sizes:               Cell<bool>,
    /// A size [`Self::code_object_size`] asked for came from
    /// [`Self::code_bounds`].
    code_sized:               Cell<bool>,
    /// The direct declarators (by address) whose convention applied to a
    /// pointee before the pointer was built
    /// ([`Self::pointee_conventions`]).
    pointee_conventions:      ArenaSet<'s, usize>,
    /// The conventions Clang moves from a place outside to the function
    /// type a function declarator (by address) derives
    /// ([`Self::convention_landing`]).
    inward_conventions:       ArenaMap<'s, usize, conventions::WrittenConvention>,
    /// The conventions GCC passes on from a pointer level's list (by
    /// address) to the declaration ([`Self::convention_landing`]).
    returned_conventions:     ArenaMap<'s, usize, conventions::WrittenConvention>,
    /// What [`Self::with_written_convention`] built for a type and what was
    /// written on it, and the convention Clang refused there on a variadic
    /// function.
    /// The function declarators (by address) whose `device_kernel` after
    /// the name Clang also gives the function their result points to
    /// ([`Self::device_kernel_after_name`]).
    device_kernel_results:    ArenaSet<'s, usize>,
    /// The declarators (by their direct declarators' address) inside
    /// parentheses ([`Self::suffix_conventions`]).
    nested_declarators:       ArenaSet<'s, usize>,
    /// Clang's refusals of a convention on the target, by where it was
    /// written, given where it lands on a function type
    /// ([`Self::with_written_convention`]).
    deferred_refusals:        ArenaVec<'s, (SourceVectors, StringCacheId)>,
    written_convention_types:
        ArenaMap<'s, conventions::WrittenConventionKey, (TypeId, Option<types::Convention>)>,
    work:                     ArenaVec<'s, Work<'tu, 's>>,
    values:                   ArenaVec<'s, TypeId>,
    integers:                 ArenaVec<'s, Option<Integer>>,
    /// The exact values of folded constants of bit-precise types wider
    /// than 128 bits that `i128` does not hold.
    wide:                     WideIntegers<'tu>,
    tainted:                  bool,
    /// The operands Clang underlines beside the caret of what is reported
    /// now; see [`Self::with_highlights`].
    highlights:               [SourceVectors; 2],
    /// The notes that follow what is reported now; see
    /// [`Self::with_related_notes`].
    related_notes:            RelatedNotes,
    /// The range GCC underlines around the caret of what is reported now;
    /// see [`Self::with_gcc_extent`].
    gcc_extent:               SourceVectors,
    /// The edit Clang suggests for the conversion reported now, which its
    /// words name; see [`Self::clang_conversion_hint`].
    conversion_fix_it:        Option<errors::ConversionFixIt>,
    /// The expression or token whose location Clang takes as the context of
    /// the implicit conversion checked now (`CC` in `CheckImplicitConversion`),
    /// or an empty range when none is known; see
    /// [`Self::with_conversion_context`].
    conversion_context:       SourceVectors,
    /// Where a diagnostic reported now falls among the others; see
    /// [`Self::with_report_order`].
    report_order:             ReportOrder,
    /// A place in the function GCC names before a diagnostic reported now
    /// at a place before that function's name, or an empty range; see
    /// [`errors::SemanticError::function_anchor`].
    function_anchor:          SourceVectors,
    function_name:            Option<Identifier>,
    old_parameter_mode:       bool,
    /// Exceptional evaluation yields a variable array bound, not an error.
    runtime_bound:            bool,
    /// A declarator outside the shapes Clang's fold is measured on
    /// ([`Self::unmeasured_declarator`]) is being analyzed: its bounds take
    /// `main`'s rules unchanged ([`Self::main_array_bound`]).
    main_declarator:          bool,
    /// How many enclosing unevaluated or skipped operands silence warnings
    /// about evaluation, as GCC's `c_inhibit_evaluation_warnings` does.
    /// C99: §6.5.3.4 paragraph 2, p. 80; PDF p. 92; §6.5.13-§6.5.15,
    /// pp. 89-91; PDF pp. 101-103.
    inhibited_evaluations:    u32,
    /// How many enclosing operands are never evaluated at all, which
    /// [`Self::inhibited_evaluations`] counts with those skipped at run time.
    unevaluated_operands:     u32,
    /// How many enclosing `__extension__` operators silence `-pedantic`, as
    /// GCC's `disable_extension_diagnostics` and Clang's
    /// `ExtensionRAIIObject` do for the operand.
    /// GNU extension: GCC manual, "Alternate Keywords".
    extension_operands:       u32,
    /// How many enclosing declarations or function definitions marked
    /// `__extension__` silence `-pedantic` as an operand does, except for a
    /// folded array bound (see [`Self::report_folded_constant`]).
    /// GNU extension: GCC manual, "Alternate Keywords".
    extension_declarations:   u32,
    /// How many enclosing contexts require a constant expression: Clang's
    /// `ConstantEvaluated`, which silences its warnings about code.
    constant_contexts:        u32,
    /// How many enclosing integer constant expressions are folded during
    /// translation outside [`Self::constant_contexts`]: an array designator
    /// and a `_BitInt` width.
    translation_nans:         u32,
    /// How many constant contexts enclosed the innermost expression that
    /// stores or calls at run time, whose operands keep the hardware's NaN
    /// in a function unless a constant context nested deeper requires a
    /// constant ([`Self::nan_source`]); `None` outside every such expression.
    runtime_floor:            Option<u32>,
    /// Whether `#pragma STDC FENV_ACCESS ON` is in effect where analysis
    /// stands, or `-frounding-math` was given ([`Self::dynamic_floating`]).
    fenv_access:              bool,
    /// The `target` text the target pragmas in force where the current
    /// root begins give its functions (`attributes/function_target.rs`).
    pragma_target:            Option<crate::translation_phases::pragma_target::TargetText<'tu>>,
    /// The `optimize` lists GCC's pragmas give the functions declared in
    /// the root being analyzed (`attributes/optimize.rs`).
    pragma_optimize:          Option<crate::translation_phases::pragma_target::TargetText<'tu>>,
    /// Whether the unit names `__builtin_object_size` or
    /// `__builtin_dynamic_object_size` anywhere, without which no query
    /// reads the subobject a pointer was formed for
    /// (`object_sizes/subobjects.rs`).
    object_size_queries:      bool,
    /// Whether GCC's identity is in effect and the unit names `hardbool`
    /// anywhere, without which no declaration makes a hardbool type
    /// (`attributes/hardbool.rs`).
    hardbool_written:         bool,
    /// The direction `#pragma STDC FENV_ROUND` sets where analysis stands,
    /// if one does ([`Self::directed_rounding`]).
    static_rounding:          Option<crate::translation_phases::pragma_fenv::RoundingDirection>,
    /// The software floating library's rounding direction while
    /// [`Self::static_rounding`] names a constant mode other than to
    /// nearest, so that constants fold in it.
    soft_rounding:            Option<crate::float_parsing::RoundingScope>,
    /// Whether the expression being typed is (in) an array bound, which a
    /// function evaluates at execution time where the environment is
    /// accessible ([`Self::dynamic_floating`]).
    array_bound_typing:       bool,
    /// What requires the constant the next `Work::Eval` evaluates.
    constant_site:            exceptional_constants::ConstantSite,
    /// Expressions being typed around the current one, up to its full
    /// expression, and where that full expression's overflows start.
    expression_depth:         u32,
    full_expression_start:    usize,
    pending_overflows:        ArenaVec<'s, exceptional_constants::PendingOverflow<'tu>>,
    /// The `~` operators Clang reports once what takes their values is
    /// known, and where those of the current full expression begin.
    bool_negations:           ArenaVec<'s, bool_operation::PendingNegation<'tu>>,
    negations_start:          usize,
    /// The value of the return statement being analyzed, which converts to
    /// the function's result type once it is typed.
    return_value:             Option<usize>,
    /// Counts the initializers checked, and the count when one last
    /// reported an out-of-range value for a static bit-field under Clang's
    /// rules: Clang's evaluator stops at the first, so one initializer
    /// reports it once.
    initializer_checks:       u32,
    bit_field_overflowed:     u32,
    /// Reported constraint diagnostics, warnings included: local checks
    /// compare it with an earlier value to learn whether a check failed.
    semantic_errors:          usize,
    /// Reported diagnostics of error severity only, retained for lowering.
    error_diagnostics:        usize,
    /// Errors outside any warning group, which Clang's
    /// `DiagnosticErrorTrap` counts as unrecoverable.
    hard_errors:              usize,
    /// The errors a recovered region withheld ([`Self::taint`]): each was
    /// found, though the parser's error stands for it.
    tainted_errors:           usize,
    /// [`Self::hard_errors`] when each scope began, by scope.
    scope_hard_errors:        ArenaVec<'s, usize>,
    member_indices:           ArenaMap<'s, (usize, StringCacheId), usize>,
    member_names:             ArenaMap<'s, (usize, StringCacheId), SourceVectors>,
    tag_declarations:         ArenaVec<'tu, (usize, usize)>,
    /// The type Clang's library builtins take a stream as: that of the
    /// latest translation-unit declaration named `FILE`, a typedef or a
    /// tag ([`Self::declares_stdio_file`]).
    stdio_file:               Option<TypeId>,
    resolved_type_names:      ArenaMap<'s, usize, TypeId>,
    correspondence:           correspondence::CorrespondenceBuilder<'tu>,
    runtime_bounds:           ArenaVec<'tu, RuntimeBound<'tu>>,
    bound_origins:            ArenaMap<'s, usize, BoundEvaluationSite>,
    bound_expression_starts:  ArenaMap<'s, usize, usize>,
    /// The runtime bounds written in a record's member list, in order: the
    /// declaration or type name that defines the record evaluates them, as
    /// GCC does (GNU).
    member_bounds:            ArenaVec<'s, usize>,
    /// Record layouts no evaluation reaches (GNU; `bound_sites.rs`).
    layouts:                  bound_sites::UnevaluatedLayouts<'tu, 's>,
    /// The scope each runtime bound is written in, by bound index.
    bound_scopes:             ArenaVec<'s, usize>,
    integer_models:           ArenaMap<'s, usize, Option<(u32, bool)>>,
    resolved:                 resolved::ResolvedBuilder<'tu, 's>,
    expressions:              ArenaVec<'tu, ExpressionInfo<'tu>>,
    effects:                  effects::EffectBuilder<'tu, 's>,
    expression_actions:       ArenaMap<'tu, usize, BoundSiteFacts<'tu>>,
    /// The direct calls made before any declaration of their callee said
    /// `nothrow`, by expression address, with whether one had said `pure`
    /// or `const` by then (`expressions.rs`, `note_unwinding_call`).
    unwinding_calls:          ArenaMap<'tu, usize, bool>,
    binding_bounds:           ArenaMap<'tu, usize, &'tu [usize]>,
    next_parameter:           usize,
    function_controls:        ArenaMap<'s, usize, (FunctionControl, Option<RegionId>)>,
    expression_indices:       ArenaMap<'tu, usize, usize>,
    flexible_arrays:          ArenaMap<'tu, usize, FlexibleArray>,
    initializers:             InitializerFacts<'tu>,
    /// The initializer checker's working storage between initializers.
    initializer_buffers:      Option<initializers::CheckBuffers<'tu, 's>>,
    /// Unions whose definition requests `transparent_union`, until their
    /// completion decides whether they qualify.
    transparent_unions:       ArenaMap<'s, usize, SourceVectors>,
    /// The values and types of the arguments of the `hardbool` attribute
    /// that made each hardbool tag, for GCC's bit-field warnings
    /// (`attributes/hardbool.rs`).
    hardbool_operands:        ArenaMap<'s, usize, [Option<(Integer, TypeId)>; 2]>,
    /// Conversion records in the order they were applied, grouped by
    /// expression when analysis ends.
    conversions:              ArenaVec<'s, Conversion<'tu>>,
    const_members:            ArenaMap<'s, usize, bool>,
    /// Intrinsic alignment before an object/member declaration adds storage
    /// alignment.
    declarator_alignments:    ArenaMap<'s, usize, u32>,
    binding_alignments:       ArenaMap<'s, usize, u32>,
    /// Explicit linked-object alignment requests, independently of typedefs.
    object_alignments:        ArenaMap<'s, usize, (u32, bool)>,
    member_alignments:        ArenaMap<'s, (usize, StringCacheId), u32>,
    /// The `strict_flex_array (N)` level written on a member, by record and
    /// member name ([`Self::written_flex_level`]).
    member_flex_levels:       ArenaMap<'s, (usize, StringCacheId), u8>,
    register_bindings:        ArenaMap<'s, usize, bool>,
    /// Function declarations whose result or a parameter is spelled through a
    /// typedef name or another type specifier `cl` writes by name, which
    /// `cl`'s words for a call keep and bcc's type printer does not.
    cl_spelled_by_name:       ArenaMap<'s, usize, ()>,
    /// Typedef bindings whose specifiers wrote `signed`, themselves or
    /// through such a typedef, which `-funsigned-bitfields` leaves signed
    /// (`Analyzer::plain_bit_field_type`).
    signed_typedefs:          ArenaMap<'s, usize, ()>,
    /// How each binding's declaration wrote its type, under the `cl`
    /// identity, whose conversion warnings name it (`cl_warnings.rs`).
    cl_written:               ArenaMap<'s, usize, cl_warnings::Written<'tu>>,
    /// The same for each member, by its declaring tag and name.
    cl_written_fields:        ArenaMap<'s, (usize, StringCacheId), cl_warnings::Written<'tu>>,
    /// The binding whose declaration's initializer is being checked.
    cl_initialized:           Option<usize>,
    /// The initializer conversions of the current function's automatic
    /// objects, which `cl` reports at its end.
    cl_initializers:          ArenaVec<'s, cl_warnings::ClFinding<'s>>,
    /// The severities bcc's warning for an `optimize` attribute option it
    /// ignores was reported with, a bit each (1 a warning, 2 an error): the
    /// warning comes once per unit and severity.
    optimize_ignored:         u8,
    /// The general register each GNU local register variable names.
    register_variables:       ArenaMap<'s, usize, u8>,
    /// The SSE register each GNU local register variable in one names.
    sse_register_variables:   ArenaMap<'s, usize, u8>,
    /// The register of each GNU global register variable, by the
    /// variable's name, in declaration order.
    global_registers:         ArenaVec<'s, global_registers::GlobalRegister>,
    /// The `asm` operands that name a linked object without a register,
    /// in statements that clobber general registers: the binding, the
    /// clobbered registers and the operand, checked at the end of the unit
    /// (`assembly.rs`).
    global_register_clobbers: ArenaVec<'s, (usize, u16, SourceVectors)>,
    ice_operands:             ArenaMap<'s, (usize, bool), bool>,
    functions:                functions::State<'tu, 's>,
    parameter_notes:          parameter_notes::State<'s>,
    prototypes:               prototypes::State<'s>,
    prototype_warnings:       prototype_warnings::State<'s>,
    va_list_type:             Option<TypeId>,
    statements:               statements::State<'tu, 's>,
    unused:                   unused::UnusedState<'s>,
    reachability:             reachability::ReachabilityState<'s>,
    implicit_conversions:     implicit_conversions::ConversionState<'tu, 's>,
    uninitialized:            uninitialized::UninitializedState<'s>,
    control:                  builder::Builder<'tu, 's>,
    function_extensions:      FunctionExtensions<'tu>,
    /// Checked statement-level `asm` facts, by statement identity.
    assembly:                 ArenaMap<'tu, usize, AsmFacts<'tu>>,
    extension_parameters:     ArenaMap<'s, usize, SizeParameter>,
    overload_previous:        ArenaMap<'s, usize, usize>,
    attributes:               attributes::AttributeState<'tu, 's>,
    /// Tags whose member or enumerator list is open.
    defining:                 ArenaMap<'s, usize, ()>,
    /// C23: a structure or union defined again in its tag's scope, with the
    /// tag it redefines and where each was written, checked for matching
    /// content when the new definition completes (N3220 §6.7.3.4p1).
    tag_redefinitions:        ArenaMap<'s, usize, (usize, SourceVectors, SourceVectors)>,
    /// Least and greatest enumerator values of an open enumeration.
    enum_ranges:              ArenaMap<'s, usize, (i128, i128)>,
    /// Enumeration constants a definition again declares again, while its
    /// list is open, with that definition's tag and their own type.
    redeclared_enumerators:   ArenaMap<'s, usize, (usize, TypeId)>,
    /// Enumerations whose fixed underlying type is being analyzed.
    pending_underlying:       ArenaMap<'s, usize, ()>,
    /// The width a GNU `mode` on an open enumeration's definition gives it,
    /// with the attribute's place (`Analyzer::enum_mode`).
    enum_modes:               ArenaMap<'s, usize, (u32, SourceVectors)>,
    /// The enumerators of an open enumeration, in declaration order.
    enum_members:             ArenaMap<'s, usize, ArenaVec<'s, enumerations::OpenEnumerator>>,
    /// Inferred declarations whose initializers are being analyzed,
    /// innermost last.
    inferences:               ArenaVec<'s, inference::Inference>,
    /// The type a declaration's first inferred declarator deduced, by the
    /// declaration's identity, for Clang's check of the others.
    inferred_leaves:          ArenaMap<'s, usize, TypeId>,
    /// `constexpr` objects by binding, with the semantic error count before
    /// their initializer was analyzed.
    constexpr_objects:        ArenaMap<'s, usize, usize>,
    /// The initializer of each `constexpr` object that is a named constant,
    /// by binding; redeclarations share it.
    named_objects:            ArenaMap<'s, usize, &'tu Initializer<'tu>>,
    /// The named constant subobject an expression designates, by the
    /// expression's identity.
    named_constants:          ArenaMap<'tu, usize, ConstantPlace<'tu>>,
    /// The member a cast to a union type initializes, by the cast's
    /// identity.
    union_cast_members:       ArenaMap<'tu, usize, u32>,
    /// The calls a `musttail` attribute requires to be tail calls, by the
    /// call expression's identity.
    musttail_calls:           ArenaMap<'tu, usize, ()>,
    /// The `constexpr` declarations and compound literals being analyzed,
    /// inside which GCC rejects declaring a tag.
    underspecified:           u32,
}

// Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Tests own generated inputs and expected values outside compilation."
)]
mod tests;

/// Where GCC reports what it says of a declaration as a whole (an attribute
/// it ignores there): the declaration's first token, its first specifier's,
/// or with none (an implicit `int`, a K&R definition) its declarator's,
/// never an empty range. GCC: `decl_attributes` in `gcc/attribs.cc`.
fn gcc_declaration_start(specifiers: SourceVectors, whole: SourceVectors) -> SourceVectors {
    let site = if specifiers.length() == 0 {
        whole
    } else {
        specifiers
    };
    Context::first_token_vector(site)
}
