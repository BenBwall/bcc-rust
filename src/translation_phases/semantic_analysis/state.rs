//! Analyzer initialization and continuation-stack invariants for translation
//! phase 7. Recovered syntax taints only its scheduled work; declaration and
//! expression constraints remain in their concern modules.
//! C99: §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.

use std::cell::Cell;

use rustc_hash::FxBuildHasher;

use super::{
    Analyzer,
    Scope,
    ScopeKind,
    Work,
    collection::Collection,
    functions,
    statements,
    types::{
        TypeId,
        TypeInterner,
    },
};
use crate::{
    translation_phases::Context,
    util::bump::{
        ArenaMap,
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

impl<'c, 'tu, 's> Analyzer<'c, 'tu, 's> {
    pub(super) fn new(context: &'c mut Context<'tu>, scratch: &'s Bump) -> Self {
        let tu = context.tu_arena();
        let configuration = context.configuration;
        let target = context.configuration.layout();
        let pack_alignments = super::packing::states(context, scratch);
        let pragmas = context.has_diagnostic_pragmas();
        let object_size_queries = ["__builtin_object_size", "__builtin_dynamic_object_size"]
            .iter()
            .any(|name| context.string_cache.get_id_from_string(name).is_some());
        let hardbool_written = configuration.hardbool()
            && ["hardbool", "__hardbool__"]
                .iter()
                .any(|name| context.string_cache.get_id_from_string(name).is_some());
        let clang_rules =
            configuration.compiler_identity().rules() == crate::configuration::RuleSet::Clang;
        let prior_error = (matches!(
            configuration.compiler_identity(),
            crate::configuration::CompilerIdentity::Gcc
                | crate::configuration::CompilerIdentity::Msvc
        ) || clang_rules)
            .then(|| context.first_default_error(clang_rules))
            .flatten();
        let mut analyzer = Self {
            references: ArenaVec::new_in(tu),
            #[cfg(test)]
            review_steps: Cell::new([0; 8]),
            #[cfg(test)]
            constant_probes: ArenaVec::new_in(scratch),
            error_stop: super::diagnostics::AnalysisErrorStop::NONE,
            context,
            scratch,
            types: TypeInterner::new(tu, scratch, &target),
            pack_alignments,
            bindings: ArenaVec::new_in(tu),
            symbol_requests: ArenaVec::new_in(scratch),
            definitions: ArenaVec::new_in(tu),
            function_records: ArenaVec::new_in(tu),
            enumerators: ArenaVec::new_in(tu),
            scopes: ArenaVec::new_in(tu),
            type_names: ArenaVec::new_in(scratch),
            retained_type_names: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            declaration_sites: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            definition_bounds: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            type_name_sites: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            size_query_sites: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            typeof_sites: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            scope: 0,
            entries: ArenaVec::new_in(scratch),
            visible: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            external: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            scope_entries: ArenaVec::new_in(scratch),
            parameters: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            member_declarators: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            declarator_suffixes: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            convention_written: false,
            no_caller_saved_spelling: None,
            written_conventions: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            clang_folded_bounds: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            constant_roots: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            assignment_folds: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            erred_bindings: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            compound_literal_names: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            deferred_bounds: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            code_bounds: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            code_sizes: Cell::new(false),
            code_sized: Cell::new(false),
            pointee_conventions: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            inward_conventions: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            returned_conventions: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            written_convention_types: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            device_kernel_results: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            nested_declarators: ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            deferred_refusals: ArenaVec::new_in(scratch),
            work: ArenaVec::new_in(scratch),
            values: ArenaVec::new_in(scratch),
            integers: ArenaVec::new_in(scratch),
            wide: super::WideIntegers::new(tu),
            tainted: false,
            highlights: Default::default(),
            related_notes: super::RelatedNotes::default(),
            gcc_extent: crate::translation_phases::SourceVectors::default(),
            conversion_fix_it: None,
            conversion_context: crate::translation_phases::SourceVectors::default(),
            report_order: super::ReportOrder::AtSite,
            function_anchor: crate::translation_phases::SourceVectors::default(),
            function_name: None,
            old_parameter_mode: false,
            runtime_bound: false,
            main_declarator: false,
            inhibited_evaluations: 0,
            unevaluated_operands: 0,
            extension_operands: 0,
            extension_declarations: 0,
            constant_contexts: 0,
            translation_nans: 0,
            runtime_floor: None,
            fenv_access: false,
            pragma_target: None,
            pragma_optimize: None,
            object_size_queries,
            hardbool_written,
            static_rounding: None,
            soft_rounding: None,
            array_bound_typing: false,
            constant_site: super::exceptional_constants::ConstantSite::default(),
            expression_depth: 0,
            full_expression_start: 0,
            pending_overflows: ArenaVec::new_in(scratch),
            bool_negations: ArenaVec::new_in(scratch),
            negations_start: 0,
            return_value: None,
            initializer_checks: 0,
            bit_field_overflowed: 0,
            semantic_errors: 0,
            error_diagnostics: 0,
            hard_errors: 0,
            tainted_errors: 0,
            scope_hard_errors: ArenaVec::new_in(scratch),
            member_indices: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            member_names: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            tag_declarations: ArenaVec::new_in(tu),
            stdio_file: None,
            resolved_type_names: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            integer_models: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            resolved: super::facts::resolved::ResolvedBuilder::new(tu, scratch),
            expressions: ArenaVec::new_in(tu),
            effects: super::facts::effects::EffectBuilder::new(tu, scratch),
            expression_actions: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            unwinding_calls: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            binding_bounds: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            correspondence: super::facts::correspondence::CorrespondenceBuilder::new(tu),
            runtime_bounds: ArenaVec::new_in(tu),
            bound_origins: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            bound_expression_starts: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            member_bounds: ArenaVec::new_in(scratch),
            layouts: super::bound_sites::UnevaluatedLayouts::new(tu, scratch),
            bound_scopes: ArenaVec::new_in(scratch),
            next_parameter: 0,
            function_controls: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            expression_indices: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            flexible_arrays: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            initializers: super::facts::InitializerFacts::new(tu),
            initializer_buffers: None,
            transparent_unions: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            hardbool_operands: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            conversions: ArenaVec::new_in(scratch),
            const_members: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            declarator_alignments: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            binding_alignments: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            object_alignments: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            member_alignments: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            member_flex_levels: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            register_bindings: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            cl_spelled_by_name: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            signed_typedefs: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            cl_written: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            cl_written_fields: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            cl_initialized: None,
            cl_initializers: ArenaVec::new_in(scratch),
            optimize_ignored: 0,
            register_variables: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            sse_register_variables: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            global_registers: ArenaVec::new_in(scratch),
            global_register_clobbers: ArenaVec::new_in(scratch),
            ice_operands: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            functions: functions::State::new(scratch),
            parameter_notes: super::parameter_notes::State::new(scratch),
            prototypes: super::prototypes::State::new(scratch),
            prototype_warnings: super::prototype_warnings::State::new(scratch),
            va_list_type: None,
            statements: statements::State::new(scratch),
            unused: super::unused::UnusedState::new(scratch, configuration, pragmas, prior_error),
            reachability: super::reachability::ReachabilityState::new(scratch),
            implicit_conversions: super::implicit_conversions::ConversionState::new(
                scratch,
                &configuration,
                pragmas,
            ),
            uninitialized: super::uninitialized::UninitializedState::new(scratch),
            control: super::facts::builder::Builder::new(scratch),
            function_extensions: super::FunctionExtensions::new(tu),
            assembly: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            extension_parameters: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            overload_previous: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            attributes: super::attributes::AttributeState::new(scratch),
            defining: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            tag_redefinitions: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            enum_ranges: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            enum_members: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            enum_modes: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            pending_underlying: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            redeclared_enumerators: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            inferences: ArenaVec::new_in(scratch),
            inferred_leaves: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            constexpr_objects: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            named_objects: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            named_constants: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            union_cast_members: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            musttail_calls: ArenaMap::with_hasher_in(FxBuildHasher, tu),
            underspecified: 0,
        };
        // C23 (N3220) §6.2.7p1: records declared with the same tag are
        // compatible when their members correspond.
        analyzer.types.tag_compatibility =
            configuration.standard() >= crate::configuration::CStandard::C23;
        analyzer.types.gcc_tag_rules =
            configuration.compiler_identity().rules() == crate::configuration::RuleSet::Gcc;
        analyzer.scopes.push(Scope {
            parent: None,
            kind:   ScopeKind::File,
        });
        analyzer
            .scope_entries
            .push(scratch.alloc(Collection::new()));
        analyzer.scope_hard_errors.push(0);
        analyzer
    }

    /// Every external declaration starts and ends with empty continuation and
    /// value stacks, so an unbalanced task cannot silently feed the next root.
    pub(super) fn assert_balanced(&self) {
        debug_assert!(self.work.is_empty(), "no continuation outlives its root");
        debug_assert!(self.values.is_empty(), "no type value outlives its root");
        debug_assert!(
            self.integers.is_empty(),
            "no integer value outlives its root"
        );
        debug_assert!(
            self.effects.is_balanced(),
            "no statement-expression effect summary outlives its root"
        );
    }

    pub(super) fn take_type(&mut self) -> TypeId {
        debug_assert!(!self.values.is_empty(), "a type continuation has a value");
        self.values.pop().unwrap_or_else(|| self.types.unknown())
    }

    pub(super) fn taint(&mut self, recovered: bool) {
        self.work.push(Work::RestoreTaint(self.tainted));
        self.tainted |= recovered;
    }

    #[cfg(test)]
    pub(super) fn review_step(&self, kind: usize) {
        let mut steps = self.review_steps.get();
        steps[kind] += 1;
        self.review_steps.set(steps);
    }
}
