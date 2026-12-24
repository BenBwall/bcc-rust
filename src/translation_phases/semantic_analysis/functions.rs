//! Phase-7 function definitions and translation-unit completion.
//! C99: §6.9-§6.9.2, pp. 140-143; PDF pp. 152-155; inline definitions
//! §6.7.4p3, p. 112; PDF p. 124. This validates bodies without lowering them.

use rustc_hash::FxBuildHasher;

use super::{
    Analyzer,
    BindingKind,
    Duration,
    LabelId,
    Linkage,
    ScopeKind,
    SemanticErrorKind,
    StatementId,
    Work,
    results::{
        Definition,
        DefinitionKind,
        FunctionRecord,
    },
    scopes::Namespace,
    types::{
        ArrayBound,
        Parameter,
        Scalar,
        TypeId,
        TypeKind,
    },
};
use crate::{
    translation_phases::{
        SourceVectors,
        parsing::{
            GenericSelection,
            SpecifierExtension,
            SpecifierExtensionKind,
            declaration_syntax::{
                Declaration,
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
                TypeQualifiers,
            },
            syntax::{
                Expression,
                ExpressionType,
                FunctionDefinition,
                Identifier,
                Statement,
                StatementType,
                StorageClass,
            },
        },
    },
    util::{
        arena_list::ArenaList,
        bump::{
            ArenaMap,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Refuses a GNU nested definition inside a parameter declaration of a
    /// definition, as in `void f (int a[({ void g (void) {} 1; })]) {}`,
    /// whose body would be analyzed before the enclosing function's though
    /// numbered after it; returns whether it did. GCC accepts one; Clang's
    /// parser rejects every nested definition, so under its rules the error
    /// is already reported. GNU extension: GCC manual, "Nested Functions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nested-Functions.html>
    pub(super) fn refuse_definition_in_signature(
        &mut self,
        f: &'tu FunctionDefinition<'tu>,
    ) -> bool {
        if self.functions.open_signatures == 0 {
            return false;
        }
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Clang
        {
            self.error(
                SemanticErrorKind::NestedFunctionInParameter,
                f.declarator.source_vectors,
                f.declarator.identifier().map(|name| name.name),
                None,
            );
        }
        true
    }

    pub(super) fn prepare_function(&mut self, f: &'tu FunctionDefinition<'tu>) {
        // GCC words a definition's own declarator once it has its earlier
        // declarations (`start_function`), not as its type is derived.
        self.prototype_warnings.definition_declarator =
            function_derivation(f.declarator, self.scratch)
                .map(|direct| std::ptr::from_ref(direct).addr());
        self.work.push(Work::RestoreReferenceFunction(
            self.functions.reference_function,
        ));
        self.functions.reference_function = Some(std::ptr::from_ref(f).addr());
        self.functions.open_signatures += 1;
        // Definition parameter expressions execute on entry. Index them while
        // resolving the signature, using the same root as the later body.
        let previous = self.control.current;
        let control =
            self.control
                .start_function(self.functions.next_function, self.scope, f.source_vectors);
        _ = self
            .function_controls
            .insert(std::ptr::from_ref(f).addr(), (control, previous));
        if let Some(name) = f.declarator.identifier()
            && let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
        {
            _ = self.functions.previous.insert(
                std::ptr::from_ref(f).addr(),
                self.bindings[entry.binding].name.source_vectors,
            );
        }
    }

    /// C99: §6.9.1p2-7, pp. 141-142; PDF pp. 153-154.
    /// GNU extension: nested definitions have no linkage and reject
    /// extern/static.
    /// GNU extension: GCC manual, "Nested Functions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nested-Functions.html>
    pub(super) fn function_body(&mut self, f: &'tu FunctionDefinition<'tu>, declared_type: TypeId) {
        self.functions.open_signatures -= 1;
        let nested = self.scopes[self.scope].kind != ScopeKind::File;
        let name = f.declarator.identifier();
        let prior = self.bindings.len();
        let errors_before = self.semantic_errors;
        if nested {
            // GNU nested functions denote lexical entities, not translation-
            // unit externals. Their parser owner reports the extension.
            if matches!(
                f.declaration_specifiers.storage_class,
                Some(StorageClass::Static | StorageClass::Extern)
            ) {
                self.error(
                    SemanticErrorKind::NestedFunctionStorage,
                    f.declaration_specifiers.source_vectors,
                    name.map(|n| n.name),
                    None,
                );
            }
            if let Some(name) = name {
                self.bind(
                    name,
                    declared_type,
                    BindingKind::Function,
                    Linkage::None,
                    Duration::None,
                    None,
                );
            }
            self.nested_definition_prototype(f, declared_type);
        } else {
            self.functions.old_style_definition = f
                .declarator
                .kind
                .iter()
                .any(|direct| matches!(direct, DirectDeclarator::KAndRStyleFunction { .. }))
                || !f.declaration_list.is_empty();
            let identifiers = match function_derivation(f.declarator, self.scratch) {
                | Some(DirectDeclarator::KAndRStyleFunction { parameters }) => parameters.len(),
                | _ => 0,
            };
            self.prototypes.definition = Some(super::prototypes::Definition::new(identifiers));
            self.bind_declaration(f.declarator, f.declaration_specifiers, declared_type, false);
            self.functions.old_style_definition = false;
            if let Some(name) = name {
                self.definition_declared(f, name.source_vectors);
                if let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
                    && entry.binding >= prior
                {
                    self.definition_prototype_warnings(f, entry.binding);
                }
            }
            self.prototypes.definition = None;
            self.prototype_warnings.definition_declarator = None;
            // Clang declares a `#pragma weak` alias of the function here,
            // before its body, which may call it.
            if self.scopes[self.scope].kind == ScopeKind::File {
                self.weak_alias_targets_declared();
            }
        }
        let binding = name
            .and_then(|n| self.lookup(Namespace::Ordinary, n.name))
            .map(|e| e.binding);
        // A Microsoft intrinsic its declarations kept an intrinsic is the
        // compiler's to implement, as Clang refuses a definition of a
        // builtin function.
        if let Some(index) = binding.filter(|&index| index >= prior)
            && let Some(name) = name
            && self.bindings[index]
                .origin
                .descriptor()
                .is_some_and(|descriptor| {
                    descriptor.availability.naming == crate::builtins::NamingPolicy::Microsoft
                })
        {
            self.error(
                SemanticErrorKind::IntrinsicDefinition,
                name.source_vectors,
                Some(name.name),
                None,
            );
            self.bindings[index].origin = super::BindingOrigin::User;
        }
        _ = self.correspondence.declaration(
            f.declarator,
            binding
                .filter(|&i| i >= prior && self.semantic_errors == errors_before && !self.tainted)
                .map(|i| (i, self.bindings[i])),
            super::BoundSiteFacts {
                ty:                  declared_type,
                bounds:              &[],
                operand_evaluations: &[],
            },
            &[],
        );
        if let Some(binding) = binding.filter(|&i| i >= prior) {
            let subject = super::attributes::Subject::Function {
                binding,
                definition: true,
            };
            self.attributes.declaration_start = Some(f.declaration_specifiers.source_vectors);
            self.attributes.declaration_static =
                f.declaration_specifiers.storage_class == Some(StorageClass::Static);
            self.attributes.availability.specifiers_start = f.declaration_specifiers.source_vectors;
            self.declaration_attributes(
                subject,
                f.declaration_specifiers.extensions,
                Some(f.declarator),
            );
            self.declaration_dll(subject, f.declaration_specifiers, false);
        }
        // GCC reports a definition's specifiers whatever it says
        // (`start_function`); Clang's context holds what the definition says.
        if self.attributes.availability.marked {
            self.report_specifier_availability(
                f.declaration_specifiers.type_specifiers,
                f.declarator.source_vectors,
                super::attributes::AvailabilityLevel::None,
                super::attributes::AvailabilityLevel::None,
            );
        }
        let ty = binding.map_or_else(|| self.types.unknown(), |i| self.bindings[i].ty);
        let derivation = function_derivation(f.declarator, self.scratch);
        if derivation.is_none()
            || (!self.types.unanalyzed(ty)
                && !matches!(self.types.nodes[ty.index], TypeKind::Function { .. }))
        {
            self.error(
                SemanticErrorKind::InvalidFunctionDefinition,
                f.declarator.source_vectors,
                name.map(|n| n.name),
                None,
            );
        }
        if !nested && f.declaration_specifiers.storage_class == Some(StorageClass::Typedef) {
            self.error(
                SemanticErrorKind::FunctionDefinitionStorage,
                f.declaration_specifiers.source_vectors,
                name.map(|n| n.name),
                None,
            );
        }
        let mut result = match self.types.nodes[ty.index] {
            | TypeKind::Function { result, .. } => result,
            | _ => self.types.unknown(),
        };
        if !self.types.unanalyzed(result)
            && !matches!(
                self.types.nodes[result.index],
                TypeKind::Scalar(Scalar::Void)
            )
            && !self.complete_object(result)
        {
            self.error(
                SemanticErrorKind::IncompleteFunctionReturn,
                f.declarator.source_vectors,
                name.map(|n| n.name),
                None,
            );
            result = self.types.unknown();
        }
        if derivation.is_none()
            || matches!(
                self.types.nodes[result.index],
                TypeKind::Array(..) | TypeKind::Function { .. }
            )
        {
            result = self.types.unknown();
        }
        let (parameters, prototype_scope) = derivation
            .and_then(|d| self.parameters.get(&std::ptr::from_ref(d).addr()).copied())
            .unwrap_or((&[], 0));
        let old_style = derivation
            .is_some_and(|d| matches!(d, DirectDeclarator::KAndRStyleFunction { .. }))
            || (parameters.is_empty() && !f.declaration_list.is_empty());
        if !old_style && !f.declaration_list.is_empty() {
            self.error(
                SemanticErrorKind::InvalidDefinitionParameterList,
                f.source_vectors,
                name.map(|n| n.name),
                None,
            );
        }
        // A definition whose declaration Clang refused as a version of a
        // multiversioned function defines nothing.
        if let Some(index) = binding
            && !(self.attributes.versions.active
                && (prior..self.bindings.len()).any(|binding| self.rejected_version(binding)))
        {
            self.record_function_definition(index, f);
        }
        self.work.push(Work::FunctionWork(FunctionWork::RestoreDead(
            self.functions.dead,
        )));
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreGccUnfoldedRead(
                self.functions.gcc_unfolded_read,
            )));
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreUnvisited(
                self.functions.unvisited,
            )));
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreOrphan(
                self.functions.emission.orphan,
            )));
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreElided(
                self.functions.elided,
            )));
        self.functions.elided = false;
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreWeakHorizon(
                self.functions.emission.weak_horizon,
            )));
        self.functions.dead = false;
        self.functions.gcc_unfolded_read = false;
        self.functions.unvisited = false;
        self.functions.emission.orphan = None;
        // Clang emits this body where it is defined, or after the unit.
        self.functions.emission.weak_horizon =
            if binding.is_some_and(|index| self.emitted_where_defined(index, f)) {
                self.functions.emission.root_end
            } else {
                usize::MAX
            };
        self.work.push(Work::FunctionWork(FunctionWork::Finish(
            self.functions.current,
            self.statements.loops,
            self.statements.switch,
            self.functions.sizeof,
            self.control.targets.len(),
        )));
        self.enter(ScopeKind::Function);
        self.begin_function_reports();
        self.functions.sizeof = None;
        self.statements.loops = 0;
        self.statements.switch = None;
        let id = self.functions.next_function;
        self.functions.next_function += 1;
        debug_assert_eq!(
            id,
            self.function_records.len(),
            "records follow function ids"
        );
        let (control, previous) = self.function_controls[&std::ptr::from_ref(f).addr()];
        debug_assert_eq!(
            control.id.0, id,
            "signature and body share their function root"
        );
        self.control.regions[control.root.0].lexical_scope = super::ScopeId(self.scope);
        self.control.scope_regions[self.scope] = previous;
        self.function_records.push(FunctionRecord {
            control,
            parameter_sites: &[],
            old_style,
            parameter_facts: &[],
            syntax: f,
            binding,
            result,
            scope: self.scope,
            parameter_aliases: &[],
            assembly: false,
            va_arg_pack: false,
            builtin_setjmp: false,
            static_label: false,
            gnu_inline: self.context.configuration.gnu89_inline()
                || binding.is_some_and(|binding| {
                    self.functions
                        .entities
                        .get(&self.function_identity(binding))
                        .is_some_and(|entity| entity.gnu_inline)
                }),
        });
        self.functions.current = Some(FunctionContext {
            id,
            syntax: f,
            binding,
            result,
            parameters,
            scope: self.scope,
            name: None,
            pretty: None,
        });
        self.function_name = name;
        if old_style {
            for parameter in parameters {
                if let Some(name) = parameter.name {
                    _ = self
                        .functions
                        .old_names
                        .insert((id, name.name), name.source_vectors);
                }
            }
        }
        let mut parameter_aliases = ArenaVec::new_in(self.scratch);
        if prototype_scope != 0 {
            let entries = self.scope_entries[prototype_scope].finish(self.scratch, self.scratch);
            for &index in entries {
                let entry = self.entries[index];
                if entry.namespace == Namespace::Tag {
                    self.install(entry.name, entry.namespace, entry.binding);
                } else if entry.namespace == Namespace::Ordinary
                    && self.bindings[entry.binding].kind == BindingKind::Enumerator
                {
                    let b = self.bindings[entry.binding];
                    self.bind(b.name, b.ty, b.kind, b.linkage, b.duration, b.value);
                }
            }
        }
        if !old_style {
            let void = matches!(parameters, [Parameter { name: None, ty, .. }] if matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void)));
            let mut parameter_bindings = ArenaVec::new_in(self.scratch);
            for (parameter_index, parameter) in parameters.iter().enumerate() {
                if void {
                    continue;
                }
                parameter_bindings.push(None);
                let syntax = match derivation {
                    | Some(DirectDeclarator::Function { parameter_list, .. }) =>
                        parameter_list.as_slice().get(parameter_index),
                    | _ => None,
                };
                // C99 §6.7.5.3p4: completeness after adjustment applies even
                // when C23 permits omitting the parameter's name. Void
                // parameters were already rejected during prototype
                // construction.
                let valid = !matches!(
                    self.types.nodes[parameter.ty.index],
                    TypeKind::Scalar(Scalar::Void)
                ) && self.validate_definition_parameter(
                    parameter.ty,
                    parameter.name.map_or_else(
                        || syntax.map_or(f.declarator.source_vectors, |p| p.source_vectors),
                        |name| name.source_vectors,
                    ),
                    parameter.name.map(|name| name.name),
                );
                if let Some(name) = parameter.name {
                    // Prototype construction already diagnosed duplicate
                    // parameter/enumerator names. Replay each binding once.
                    if self
                        .lookup(Namespace::Ordinary, name.name)
                        .is_some_and(|e| e.scope == self.scope)
                    {
                        continue;
                    }
                    // Failed parameter types must not generate dependent
                    // errors in the body.
                    let parameter_type = if valid {
                        parameter.ty
                    } else {
                        self.types.unknown()
                    };
                    self.bind(
                        name,
                        parameter_type,
                        BindingKind::Parameter,
                        Linkage::None,
                        Duration::Automatic,
                        None,
                    );
                    if let Some(syntax) = syntax {
                        self.record_written_binding(
                            &syntax.declaration_specifiers,
                            syntax.declarator,
                        );
                    }
                    if let Some(prototype) = parameter.binding {
                        if self.unused.tracking {
                            self.inherit_unused_exemption(prototype, self.bindings.len() - 1);
                        }
                        self.inherit_availability(prototype, self.bindings.len() - 1);
                        if let Some(&alignment) = self.binding_alignments.get(&prototype) {
                            _ = self
                                .binding_alignments
                                .insert(self.bindings.len() - 1, alignment);
                        }
                        parameter_aliases.push((prototype, self.bindings.len() - 1));
                        if let Some(&typed) = self.functions.emission.noreturn.get(&prototype) {
                            _ = self
                                .functions
                                .emission
                                .noreturn
                                .insert(self.bindings.len() - 1, typed);
                        }
                        if let Some(&written) =
                            self.function_extensions.written_types.get(&prototype)
                        {
                            _ = self
                                .function_extensions
                                .written_types
                                .insert(self.bindings.len() - 1, written);
                        }
                        if let Some(&size) = self.extension_parameters.get(&prototype) {
                            _ = self
                                .extension_parameters
                                .insert(self.bindings.len() - 1, size);
                        }
                        self.inherit_pointer_format(prototype, self.bindings.len() - 1);
                        self.inherit_pointer_alloc_size(prototype, self.bindings.len() - 1);
                    }
                    if let Some(minimum) = parameter.array_minimum {
                        _ = self
                            .correspondence
                            .parameter_minimums
                            .insert(self.bindings.len() - 1, minimum);
                    }
                    self.record_vm(self.bindings.len() - 1);
                    if let Some(slot) = parameter_bindings.last_mut() {
                        *slot = Some(self.bindings.len() - 1);
                    }
                    // The body binding is distinct from its prototype binding.
                    // C99 §6.5.3.2p1, p. 78; PDF p. 90.
                    if matches!(derivation, Some(DirectDeclarator::Function { parameter_list, .. })
                        if parameter_list.as_slice().get(parameter_index).is_some_and(|p|
                            p.declaration_specifiers.storage_class == Some(StorageClass::Register)))
                    {
                        _ = self.register_bindings.insert(self.bindings.len() - 1, true);
                    }
                } else if !self
                    .context
                    .configuration
                    .is_native(crate::configuration::Feature::UnnamedDefinitionParameters)
                {
                    let parser_exempt = syntax.is_some_and(|p| {
                        parameters.len() == 1
                            && p.declarator.is_none()
                            && p.declaration_specifiers.type_specifiers.may_name_void()
                    });
                    // The parser already reports the C23 spelling wherever
                    // the command line alone classifies it, under a pedantic
                    // policy, or wherever Clang's `-Weverything` set its
                    // class, inside `__extension__` too under Clang's rules
                    // (GCC's `__extension__` silences it), and leaves the
                    // rest here. Do not emit the same requirement twice.
                    let source = syntax.map_or(f.declarator.source_vectors, |p| p.source_vectors);
                    if parser_exempt || self.context.unnamed_parameter_left_to_analysis(source) {
                        self.extension_error(
                            crate::configuration::Feature::UnnamedDefinitionParameters,
                            crate::translation_phases::DiagnosticPolicy::Warning,
                            SemanticErrorKind::UnnamedDefinitionParameter,
                            source,
                            None,
                        );
                    }
                }
            }
            self.validate_definition_stars(derivation);
            self.function_records[id].parameter_aliases =
                self.types.tu.alloc_slice_copy(&parameter_aliases);
            self.retain_parameter_facts(id, parameters, &parameter_bindings);
        }
        self.define_func_name(name);
        self.check_main_definition(f, ty);
        self.note_scope_end(f.body.source_vectors);
        self.work.push(Work::PopScope);
        self.work.push(Work::Statement(f.body, false));
        self.work
            .push(Work::RestoreParameterMode(self.old_parameter_mode));
        if old_style {
            self.work.push(Work::OldSignature(f));
        }
        self.old_parameter_mode = old_style;
        for &d in f.declaration_list.iter().rev() {
            self.work.push(Work::Declaration(d));
        }
    }

    pub(super) fn function_work(&mut self, work: FunctionWork<'tu>) {
        match work {
            | FunctionWork::Finish(previous, loops, switch, sizeof, targets) => {
                if let Some(current) = self.functions.current {
                    self.finish_missing_prototype(current.syntax);
                    self.identifier_list_definition(current.syntax);
                }
                self.finish_seh_function();
                self.report_reachable_warnings();
                self.check_fallthrough(true);
                let order = self.function_end_order();
                self.with_report_order(order, |analyzer| {
                    analyzer.check_return_flow();
                    analyzer.report_unused_at_function_end();
                });
                self.report_uninitialized_uses();
                self.check_fallthrough(false);
                self.finish_loop_names();
                self.functions.current = previous;
                self.functions.sizeof = sizeof;
                self.function_name = previous.and_then(|f| f.syntax.declarator.identifier());
                self.statements.loops = loops;
                self.statements.switch = switch;
                self.control.targets.truncate(targets);
            },
            | FunctionWork::CastOperand(operand) => {
                let ty = self.take_type();
                if matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void)) {
                    self.discard_expression_result(operand);
                }
                self.work.push(Work::Expression(operand));
            },
            | FunctionWork::CallArguments(callee, arguments) => {
                let callee = self.selected_designator(callee);
                if self.expression_info(callee).binding.is_some_and(|binding| {
                    self.bindings[binding]
                        .origin
                        .descriptor()
                        .is_some_and(|descriptor| {
                            matches!(
                                descriptor.operation,
                                crate::builtins::BuiltinOperation::Constant
                            )
                        })
                }) {
                    // Decide after typing whether Clang emits the operand.
                    // Every reference, definition and join shares this context.
                    let static_data = self.initializing_static();
                    self.enter_reference_context_kind(ReferenceContextKind::ConstantQuery {
                        emitted: false,
                    });
                    if let Some(&operand) = arguments.first() {
                        self.work
                            .push(Work::FunctionWork(FunctionWork::ConstantQueryEnd {
                                index: self
                                    .functions
                                    .reference_context
                                    .expect("query context entered"),
                                operand,
                                static_data,
                            }));
                    }
                }
                // A call of a function other than a builtin runs: its
                // arguments keep the hardware's NaN (`nan_source`).
                if self
                    .expression_info(callee)
                    .binding
                    .is_none_or(|binding| self.bindings[binding].origin.descriptor().is_none())
                {
                    self.enter_runtime_nans();
                }
                for &argument in arguments.iter().rev() {
                    self.work.push(Work::Expression(argument));
                }
            },
            | FunctionWork::ConstantQueryEnd {
                index,
                operand,
                static_data,
            } => {
                let emitted = !static_data && self.constant_query_operand_emitted(operand);
                self.functions.reference_contexts[index].kind =
                    ReferenceContextKind::ConstantQuery { emitted };
            },
            | FunctionWork::BranchOperandEnd(e, start) => self.end_branch_operand(e, start),
            | FunctionWork::ScalarLogicalEnd(e) => {
                if let ExpressionType::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } = e.kind
                {
                    let live = operator == super::BinaryOperator::LogicalAnd;
                    if self.folded_condition(left_expression) == Some(live)
                        && !self.expression_contains_label(left_expression)
                    {
                        self.elide_branch_operand(left_expression);
                        self.retain_branch_operand(e, right_expression);
                    } else if self.expression_info(right_expression).elided
                        && self.gcc_decided_condition(left_expression) == Some(!live)
                    {
                        // The left operand, which `DeadArm` found decides
                        // the result under GCC's rules, is its truth value.
                        self.retain_branch_operand(e, left_expression);
                    }
                }
            },
            | FunctionWork::ConditionReferences(condition, mark) => {
                let end = self.reference_count();
                if end > mark.start {
                    _ = self.functions.condition_uses.insert(
                        std::ptr::from_ref(condition).addr(),
                        ConditionUses { mark, end },
                    );
                }
            },
            | FunctionWork::RestoreSizeof(previous) => self.functions.sizeof = previous,
            | FunctionWork::RestoreReferenceContext(previous) =>
                self.functions.reference_context = previous,
            | FunctionWork::RestoreDead(dead) => self.functions.dead = dead,
            | FunctionWork::RestoreGccUnfoldedRead(read) => self.functions.gcc_unfolded_read = read,
            | FunctionWork::RestoreUnvisited(unvisited) => self.functions.unvisited = unvisited,
            | FunctionWork::RestoreOrphan(orphan) => self.functions.emission.orphan = orphan,
            | FunctionWork::RestoreElided(elided) => self.functions.elided = elided,
            | FunctionWork::RestoreSkippedOperand(skipped) =>
                self.functions.skipped_operand = skipped,
            | FunctionWork::RestoreSelections(selections) => self.functions.selections = selections,
            | FunctionWork::LeaveGeneric(skipped) => {
                self.functions.skipped_operand = skipped;
                self.functions.generic_selections -= 1;
            },
            // GCC takes only a constant expression for decided.
            | FunctionWork::DecidedOperand(left, live) => {
                let constant = self.context.configuration.compiler_identity()
                    != crate::configuration::CompilerIdentity::Gcc
                    || self.expression_info(left).ice;
                if constant && self.folded_condition(left) == Some(!live) {
                    self.functions.skipped_operand = true;
                }
            },
            | FunctionWork::RestoreWeakHorizon(horizon) =>
                self.functions.emission.weak_horizon = horizon,
            | FunctionWork::RestoreUnjoinedOrphan(orphan) =>
                self.functions.emission.orphan = self.functions.emission.orphan.and(orphan),
            | FunctionWork::RestoreSwitchDead(dead) => self.functions.switch_dead = dead,
            | FunctionWork::ThenEnd => self.functions.arm_ends.push(self.functions.dead),
            | FunctionWork::JoinArms(elided) => {
                self.functions.elided = elided;
                let then_end = self.functions.arm_ends.pop().expect("then arm ended");
                self.functions.dead &= then_end;
                self.functions.emission.orphan = None;
            },
            | FunctionWork::SwitchEnd(outer) => {
                let after = self.functions.emission.switch_after.take();
                self.functions.dead = outer || after.unwrap_or(false);
                self.functions.emission.orphan = None;
            },
            | FunctionWork::DeadStatementArm {
                owner,
                condition,
                live,
                outer,
                outer_elided,
                statement,
            } => {
                let value = self.folded_condition(condition);
                // Optional retention cannot rely on an unmodeled constant
                // fold. Keep main's required closure in this scope instead
                // of exposing its otherwise unused storage or relocations.
                if statement.is_some() && !self.statement_contains_label(owner, false) {
                    self.limit_optional_locals_for_next(condition, None);
                }
                let unlabeled = statement
                    .is_none_or(|statement| !self.statement_contains_label(statement, false));
                let skipped = value == Some(!live) && unlabeled;
                // GCC's rules also decide a condition that still runs.
                let decided = value.is_none()
                    && unlabeled
                    && self.gcc_decided_condition(condition) == Some(!live);
                self.functions.dead = outer.dead || skipped || decided;
                self.functions.unvisited = outer.unvisited || skipped || decided;
                self.functions.elided = outer_elided || skipped || decided;
                if (skipped || decided)
                    && let Some(id) = self.control.statement_id(owner)
                {
                    self.control.statements[id.0].generated = super::GeneratedControl::If(!live);
                    if decided {
                        self.retain_decided_condition(condition);
                    } else {
                        self.elide_condition_references(condition);
                        self.elide_branch_operand(condition);
                    }
                }
            },
            | FunctionWork::ConditionalArmEnd(owner, arm, orphan) => {
                // The selected visitor omits this arm. A value tail can have
                // created an orphan block while its type was still unknown;
                // it must not make a later emitted statement disappear.
                let ty = self.expression_info(arm).ty;
                let record = matches!(self.types.nodes[ty.index], TypeKind::Tag(id) if self.types.tags[id].kind != super::TagKind::Enum);
                if record {
                    self.record_aggregate_initializer_arm(owner);
                }
                if record || self.conditional_visitor_folds(owner, ty) {
                    self.functions.emission.orphan = orphan;
                }
            },
            | FunctionWork::ConditionalArm {
                owner,
                arm,
                live,
                outer,
                outer_elided,
            } => {
                let (ExpressionType::Conditional(c) | ExpressionType::OmittedConditional(c)) =
                    owner.kind
                else {
                    unreachable!("conditional arm owner");
                };
                let info = self.expression_info(c.condition_expression);
                let constant_context = self
                    .functions
                    .initializer
                    .is_some_and(|binding| self.bindings[binding].duration.is_static_or_thread());
                let value = if info.runtime_query && constant_context {
                    Self::constant_truth(info)
                } else {
                    self.folded_condition(c.condition_expression)
                };
                let skipped = value == Some(!live) && !self.expression_contains_label(arm);
                // Neither insertion-state omission nor whole-statement
                // omission is known before both operands have been typed.
                // In particular an aggregate statement-expression tail must
                // be visited. The deferred context applies visitor omission
                // to references and definitions once the result is known.
                self.functions.dead = outer.dead;
                self.functions.unvisited = outer.unvisited;
                self.functions.elided = outer_elided;
                if skipped {
                    self.work
                        .push(Work::FunctionWork(FunctionWork::ConditionalArmEnd(
                            owner,
                            arm,
                            self.functions.emission.orphan,
                        )));
                    self.enter_reference_context_kind(ReferenceContextKind::ConditionalArm {
                        owner,
                    });
                }
                self.work.push(Work::Expression(arm));
                if value.is_none() && !self.expression_contains_label(arm) {
                    self.limit_optional_locals_for_next(c.condition_expression, Some(owner));
                }
            },
            | FunctionWork::DeadArm {
                condition,
                live,
                outer,
                outer_elided,
                arm,
            } => {
                // A `__builtin_choose_expr` (no `arm`) and static initializer
                // data select by Clang's constant-context value, which
                // differs from function code's for some queries.
                let info = self.expression_info(condition);
                let constant_context = arm.is_none() || self.initializing_static();
                let value = if info.runtime_query && constant_context {
                    Self::constant_truth(info)
                } else {
                    self.folded_condition(condition)
                };
                // Clang emits a folded-away operand that holds a label, but
                // never the operand `__builtin_choose_expr` does not select.
                let skipped = value == Some(!live)
                    && arm.is_none_or(|arm| !self.expression_contains_label(arm));
                // Under GCC's rules the right operand of `d() && 0 && X` is
                // omitted too, and the left one, which still runs, decides
                // the result.
                let decided = value.is_none()
                    && arm.is_some_and(|arm| !self.expression_contains_label(arm))
                    && self.gcc_decided_condition(condition) == Some(!live);
                self.functions.dead = outer.dead || skipped || decided;
                self.functions.unvisited = outer.unvisited || skipped || decided;
                self.functions.elided = outer_elided || skipped || decided;
                if skipped {
                    self.elide_condition_references(condition);
                    if arm.is_none() {
                        self.functions.selections.unselected = true;
                        self.functions.selections.dropped = true;
                    }
                }
                if let Some(arm) = arm
                    && value.is_none()
                    && !self.expression_contains_label(arm)
                {
                    self.limit_optional_locals_for_next(condition, None);
                }
            },
            | FunctionWork::ConditionalMark(expression, index, outer, outer_elided) =>
                self.mark_conditional_arm(expression, index, outer, outer_elided),
            | FunctionWork::GenericMark(generic) => {
                let at = EmissionMark {
                    references:  self.functions.uses.len(),
                    definitions: self.definitions.len(),
                    orphan:      self.functions.emission.orphan,
                    held:        self.functions.held_warnings.len(),
                };
                let scratch = self.scratch;
                let marks = self
                    .functions
                    .generic_marks
                    .entry(std::ptr::from_ref(generic).addr())
                    .or_insert_with(|| ArenaVec::new_in(scratch));
                // The controlling operand is not emitted, and only the
                // selected association is: each starts from the block
                // around the selection ([`super::emission`]).
                if let Some(around) = marks.first()
                    && (marks.len() == 1 || marks.len() % 2 == 0)
                {
                    self.functions.emission.orphan = around.orphan;
                }
                marks.push(at);
            },
            | FunctionWork::ExpressionStatementEnd {
                expression,
                serial,
                value,
            } => self.end_expression_statement(expression, serial, value),
            | FunctionWork::StatementExpressionEnd(outer) => {
                // `StmtExprEvaluation` ensures an insertion point: a body that
                // ends skipped leaves a new block without predecessors. Only
                // an emitted statement expression does: not one in code or an
                // operand that is skipped, nor one in an unevaluated operand.
                if self.functions.dead
                    && !outer
                    && self.functions.sizeof.is_none()
                    && self.functions.reference_context.is_none()
                {
                    self.functions.emission.orphan = Some(self.functions.emission.serial);
                }
                self.functions.dead = outer;
            },
            | FunctionWork::LoopEnd(statement, outer) => {
                let infinite = match statement.kind {
                    | StatementType::While {
                        condition_expression,
                        ..
                    } =>
                        super::statements::slot_expression(condition_expression)
                            .and_then(|condition| self.generated_condition(condition))
                            == Some(true),
                    // Clang emits a condition exit for `for (;1;)`, but
                    // creates none when the condition is absent.
                    | StatementType::For(for_loop) => for_loop.condition_expression.is_none(),
                    | _ => false,
                };
                let exits = self
                    .control
                    .statement_id(statement)
                    .is_some_and(|id| self.has_generated_break(id));
                self.functions.dead = outer || (infinite && !exits);
                self.functions.emission.orphan = None;
            },
        }
    }

    /// Translation-unit completion is deterministic in declaration order.
    /// C99: §6.9p3,p5, p. 140; PDF p. 152; §6.9.2p2-3, p. 143;
    /// PDF p. 155; inline definitions §6.7.4p3,p6, p. 112; PDF p. 124.
    /// What it finds is reported at its own place, though found once the
    /// unit is analyzed, unless a check says where its compiler reports it
    /// (`ReportOrder::AtOwnPlace`).
    pub(super) fn finish_translation_unit(&mut self) {
        self.with_report_order(super::ReportOrder::AtOwnPlace, Self::finish_unit_checks);
    }

    fn finish_unit_checks(&mut self) {
        self.control.finalize(self.scratch, self.types.tu);
        for i in 0..self.control.deferred_vm_labels.len() {
            let (diagnostic, from, to) = self.control.deferred_vm_labels[i];
            let ancestry = self.control.ancestry.as_ref().expect("control finalized");
            let transition = ancestry.transition(&self.control.regions, from, to);
            if let Some(region) = ancestry.first_entered_vm(&self.control.regions, transition)
                && let Some(crate::translation_phases::TranslationError::Semantic(error)) =
                    self.context.pending_errors.iter_mut_from(diagnostic).next()
            {
                error.previous = Some(self.control.regions[region.0].source);
            }
        }
        self.finish_labels();
        for i in 0..self.functions.argument_pack_uses.len() {
            let ArgumentPackUse {
                function,
                sizeof,
                reference_context,
            } = self.functions.argument_pack_uses[i];
            if self.context_evaluated(sizeof, reference_context) {
                self.function_records[function].va_arg_pack = true;
            }
        }
        for i in 0..self.functions.pending_immediates.len() {
            let pending = self.functions.pending_immediates[i];
            if self.operand_evaluated(pending.sizeof, pending.context, pending.clang) {
                let highlights = std::mem::replace(&mut self.highlights, pending.highlights);
                self.error(pending.kind, pending.source, None, None);
                self.highlights = highlights;
            }
        }
        for i in 0..self.functions.label_address_uses.len() {
            let LabelAddressUse {
                label,
                sizeof,
                reference_context,
            } = self.functions.label_address_uses[i];
            if self.context_evaluated(sizeof, reference_context) {
                self.control.labels[label.0].evaluated = true;
            }
        }
        let mut entities = ArenaVec::new_in(self.scratch);
        entities.extend(self.functions.entities.values().copied());
        entities.sort_unstable_by_key(|entity| entity.latest);
        for mut entity in entities {
            let index = entity.latest;
            let b = self.bindings[index];
            // GNU: a global register variable is a register, which no
            // declaration defines.
            let register = b.linkage != Linkage::None
                && self
                    .global_registers
                    .iter()
                    .any(|variable| variable.name == b.name.name);
            if entity.definition.is_none()
                && entity.tentative.is_some()
                && !matches!(self.types.nodes[b.ty.index], TypeKind::Scalar(Scalar::Void))
                && !self.declares_alias(b.name.name)
                && !register
            {
                let mut ty = b.ty;
                let refused = b.linkage == Linkage::Internal
                    && !entity.extension_tentative
                    && self.internal_tentative_is_refused(ty);
                if let TypeKind::Array(element, ArrayBound::Incomplete) = self.types.nodes[ty.index]
                    && !refused
                    && !self.types.unanalyzed(ty)
                {
                    self.error(
                        SemanticErrorKind::TentativeArrayAssumedOne,
                        b.name.source_vectors,
                        Some(b.name.name),
                        None,
                    );
                    ty = self
                        .types
                        .intern(TypeKind::Array(element, ArrayBound::Constant(1)))
                        .qualified(ty.qualifiers);
                    self.bindings[index].ty = ty;
                }
                if !self.types.unanalyzed(ty) && !self.complete_object(ty) {
                    if !refused {
                        self.incomplete_tentative_definition(b.name);
                    }
                } else {
                    entity.definition = Some(b.name.source_vectors);
                    self.definitions.push(Definition {
                        elided:  false,
                        binding: index,
                        kind:    DefinitionKind::Tentative,
                    });
                }
                _ = self
                    .functions
                    .entities
                    .insert(self.function_identity(index), entity);
            }
        }
        let mut ignored = ArenaVec::new_in(self.scratch);
        for (index, context) in self.functions.sizeof_contexts.iter().enumerate() {
            ignored
                .push(self.sizeof_unevaluated(index) || context.parent.is_some_and(|p| ignored[p]));
        }
        let mut used = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        let mut ignored_references = ArenaVec::new_in(self.scratch);
        let mut ignored_definitions = ArenaVec::new_in(self.scratch);
        // A query operand is still used in an expression (C99 §6.9p3,
        // p. 140; PDF p. 152), even where Clang emits only its value.
        let mut ignored_uses = ArenaVec::new_in(self.scratch);
        let mut required_locals = ArenaVec::new_in(self.scratch);
        for (index, context) in self.functions.reference_contexts.iter().enumerate() {
            required_locals.push(
                matches!(context.kind, ReferenceContextKind::RequiredLocalsOnly { scalar_owner }
                    if scalar_owner.is_none_or(|owner| self.folded_conditional_emission(owner)
                        || self.functions.emission.potential_aggregate_arms.contains_key(&std::ptr::from_ref(owner).addr())))
                    || matches!(context.kind, ReferenceContextKind::InitializerValue { expression }
                        if self.functions.emission.overridden_values.contains_key(&std::ptr::from_ref(expression).addr()))
                    || context.parent.is_some_and(|p| required_locals[p]),
            );
            let (skip_definitions, skip_uses) = match context.kind {
                | ReferenceContextKind::ConstantQuery { emitted } => (!emitted, false),
                | ReferenceContextKind::ConditionalArm { .. } =>
                    (self.reference_context_unevaluated(index), false),
                | _ => {
                    let unevaluated = self.reference_context_unevaluated(index);
                    (unevaluated, unevaluated)
                },
            };
            ignored_definitions
                .push(skip_definitions || context.parent.is_some_and(|p| ignored_definitions[p]));
            ignored_uses.push(skip_uses || context.parent.is_some_and(|p| ignored_uses[p]));
            ignored_references.push(
                self.reference_context_unevaluated(index)
                    || context.parent.is_some_and(|p| ignored_references[p]),
            );
        }
        // sizeof/typeof evaluation is known only after its operand is typed.
        // Apply the same contexts to declarations as to references before
        // BSS validation or any backend observes the emission graph.
        for context in &self.functions.definition_contexts {
            if context
                .reference_context
                .is_some_and(|index| required_locals[index])
            {
                _ = self
                    .functions
                    .optional_local_bindings
                    .insert(self.definitions[context.definition].binding, ());
            }
            if context.sizeof.is_some_and(|index| ignored[index])
                || context
                    .reference_context
                    .is_some_and(|index| ignored_definitions[index])
            {
                self.definitions[context.definition].elided = true;
            }
        }
        let mut owners = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        for function in &self.function_records {
            if let Some(binding) = function.binding {
                _ = owners.insert(std::ptr::from_ref(function.syntax).addr(), binding);
            }
        }
        for owner in self
            .attributes
            .refusals
            .iter_mut()
            .map(|refusal| &mut refusal.owner)
            .chain(
                self.attributes
                    .conventions
                    .iter_mut()
                    .map(|convention| &mut convention.owner),
            )
            .chain(
                self.symbol_requests
                    .iter_mut()
                    .map(|request| &mut request.owner),
            )
        {
            *owner = owner.and_then(|syntax| owners.get(&syntax).copied());
        }
        let mut evaluated = ArenaVec::new_in(self.scratch);
        for i in 0..self.functions.uses.len() {
            let usage = self.functions.uses[i];
            let b = self.bindings[usage.binding];
            let owner = match usage.owner {
                | Some(ReferenceOwner::Function(syntax)) => owners.get(&syntax).copied(),
                | Some(ReferenceOwner::Object(binding)) => Some(binding),
                | None => None,
            };
            let ignored_reference = usage.reference_context.is_some_and(|index| {
                if matches!(usage.owner, Some(ReferenceOwner::Object(_))) {
                    self.reference_chain_unevaluated(index, usage.owner)
                } else {
                    ignored_references[index]
                }
            });
            if !usage.sizeof.is_some_and(|s| ignored[s]) && !ignored_reference {
                if let Some(owner) = owner {
                    // GCC's order of lowering asks where each use was.
                    if !self.unused.late_when_used.is_empty() {
                        self.unused.reference_uses.push(i);
                    }
                    self.references.push(super::EntityReference {
                        owner,
                        binding: usage.binding,
                        dead: usage.dead,
                        unlowered: usage.unlowered,
                        required_locals_only: usage
                            .reference_context
                            .is_some_and(|index| required_locals[index]),
                        initializer_value: usage.initializer_value,
                    });
                }
                if let Some(import) = usage.dll_import {
                    evaluated.push((owner, usage.binding, import, usage.dead));
                }
            }
            if let Some(function) = usage.inline_function
                && b.linkage == Linkage::Internal
                && self.is_inline_definition(function)
            {
                self.error(
                    SemanticErrorKind::InlineInternalReference,
                    usage.name.source_vectors,
                    Some(usage.name.name),
                    Some(b.name.source_vectors),
                );
            }
            if b.linkage == Linkage::Internal
                && !usage.sizeof.is_some_and(|s| ignored[s])
                && !usage
                    .reference_context
                    .is_some_and(|index| ignored_uses[index])
            {
                _ = used
                    .entry(self.function_identity(usage.binding))
                    .or_insert(usage.name);
            }
        }
        for i in 0..self.functions.inline_objects.len() {
            let object = self.functions.inline_objects[i];
            if self.is_inline_definition(object.function) {
                let name = object.binding.map(|b| self.bindings[b].name.name);
                self.error(
                    SemanticErrorKind::InlineStaticObject,
                    object.source,
                    name,
                    None,
                );
            }
        }
        let mut entities = ArenaVec::new_in(self.scratch);
        entities.extend(self.functions.entities.values().copied());
        entities.sort_unstable_by_key(|entity| entity.latest);
        // These read the errors so far, not those this loop adds.
        let unit_end_reports = self.reports_unused_at_unit_end();
        let clang_after_error = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
            && self.context.error_count() != 0;
        let gcc = self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc;
        // Both compilers report what follows once they have read the unit:
        // GCC undefined functions as `c_parse_final_cleanups` meets them,
        // then the ends of functions its middle end reaches, then what
        // nothing used; Clang at the end of the unit
        // (`Sema::ActOnEndOfTranslationUnit`).
        let order = if gcc {
            super::ReportOrder::UnitEnd
        } else {
            super::ReportOrder::SiteAtUnitEnd
        };
        let outer_order = std::mem::replace(&mut self.report_order, order);
        let mut defined = ArenaVec::new_in(self.scratch);
        for entity in entities {
            let b = self.bindings[entity.latest];
            if unit_end_reports
                && let Some(definition) = entity.definition
                && b.linkage == Linkage::Internal
                && b.kind == BindingKind::Function
            {
                if gcc {
                    defined.push((entity.latest, b.name, definition));
                } else {
                    self.report_unused_function(b.name, definition);
                }
            }
            // An alias's or an `ifunc`'s definition is its target's.
            if !clang_after_error
                && b.linkage == Linkage::Internal
                && entity.definition.is_none()
                && !self.types.unanalyzed(b.ty)
                && !self.declares_alias(self.function_identity(entity.latest))
            {
                if let Some(&usage) = used.get(&self.function_identity(entity.latest)) {
                    let declared = self.bindings[entity.first.unwrap_or(entity.latest)].name;
                    // A constraint, which GCC and Clang diagnose with a
                    // warning: another object can't supply it, so the link
                    // fails instead. Both report it at the declaration, under
                    // the settings there; Clang notes the first use.
                    if self.context.configuration.compiler_extensions() {
                        let gcc = self.context.configuration.compiler_identity()
                            == crate::configuration::CompilerIdentity::Gcc;
                        let group = if gcc {
                            crate::configuration::DiagnosticGroup::GccUndefinedInternal
                        } else {
                            crate::configuration::DiagnosticGroup::UndefinedInternal
                        };
                        // Clang's locations are points, which it marks with a
                        // caret alone.
                        let (site, used) = if gcc {
                            (declared.source_vectors, None)
                        } else {
                            (
                                self.context.retain_source_start(declared.source_vectors),
                                Some(self.context.retain_source_start(usage.source_vectors)),
                            )
                        };
                        self.group_diagnostic_read_at(
                            group,
                            SemanticErrorKind::UndefinedInternal(Some(group)),
                            site,
                            Some(declared.name),
                            used,
                            declared.source_vectors,
                        );
                    } else {
                        self.error(
                            SemanticErrorKind::UndefinedInternal(None),
                            usage.source_vectors,
                            Some(declared.name),
                            Some(declared.source_vectors),
                        );
                    }
                } else if b.kind == BindingKind::Function && !self.is_weak_reference(b.name.name) {
                    self.group_diagnostic(
                        crate::configuration::DiagnosticGroup::UnusedFunction,
                        SemanticErrorKind::UnusedStaticFunction,
                        b.name.source_vectors,
                        Some(b.name.name),
                        None,
                    );
                }
            }
        }
        self.report_late_return_flow();
        if unit_end_reports {
            self.report_unused_file_scope(&defined);
        }
        self.report_order = outer_order;
        for i in 0..self.definitions.len() {
            let definition = self.definitions[i];
            if matches!(
                definition.kind,
                DefinitionKind::Function | DefinitionKind::Inline
            ) && self.bindings[definition.binding].linkage == Linkage::External
            {
                self.definitions[i].kind = self.external_function_kind(definition);
            }
        }
        self.functions.evaluated_imports = evaluated.leak();
        self.definitions.sort_unstable_by_key(|d| d.binding);
    }

    /// The final kind of an external function definition, after every
    /// declaration. Microsoft inline bodies remain callable external
    /// definitions; their retention follows source-order emission,
    /// independently of C99 inline-only declarations, and they repeat in
    /// each unit with COMDAT linkage, as in Clang's
    /// `basicGVALinkageForFunction`. A GNU extern inline body that a
    /// plain `inline` declaration makes visible is external. An imported
    /// inline body supplies no definition, nor a C99 inline-only one except
    /// a MinGW export. The resulting definitions are the alias targets.
    /// C99 §6.7.4p6, pp. 112-113; PDF pp. 124-125; Microsoft ABI and GNU
    /// extensions under §4p6, p. 7; PDF p. 19.
    fn external_function_kind(&mut self, definition: Definition) -> DefinitionKind {
        let binding = definition.binding;
        let identity = self.function_identity(binding);
        let Some(entity) = self.functions.entities.get(&identity).copied() else {
            return definition.kind;
        };
        let source = self.bindings[binding].name.source_vectors;
        let final_body = matches!(
            entity.function_body,
            Some(FunctionBody::Replaceable(body) | FunctionBody::Unique(body)) if body == source
        );
        let exported = self.dll_storage(binding) == Some(super::DllStorage::Export);
        let microsoft = !self.context.configuration.target().c99_inline_definitions();
        let mut kind = definition.kind;
        if kind == DefinitionKind::Inline && final_body && entity.gnu_plain_inline {
            kind = DefinitionKind::Function;
        } else if kind == DefinitionKind::Function {
            if !microsoft {
                if self.inline_only_declarations(binding) && !exported {
                    kind = DefinitionKind::Inline;
                }
            } else if entity.msvc_inline.emission == InlineEmission::Discardable {
                kind = DefinitionKind::DiscardableFunction;
            }
        }
        let entity_id = self.entity_of(binding);
        if self.ends_imported(entity_id) {
            // An imported body is no definition, nor an alias target, even
            // where the body recorded one.
            kind = DefinitionKind::Inline;
            if let Some(entity) = self.functions.entities.get_mut(&identity) {
                entity.definition = None;
            }
        }
        if matches!(
            kind,
            DefinitionKind::Function | DefinitionKind::DiscardableFunction
        ) {
            if let Some(entity) = self.functions.entities.get_mut(&identity) {
                entity.definition = Some(source);
            }
            if entity.msvc_inline.inline_body && !entity.gnu_inline && (microsoft || exported) {
                self.set_inline_odr(
                    binding,
                    if entity.msvc_inline.explicit_extern || exported {
                        super::InlineOdr::Strong
                    } else {
                        super::InlineOdr::Discardable
                    },
                );
            }
        }
        kind
    }

    /// The latest binding of the linked entity `name` and whether the
    /// translation unit defines it, including completed tentative objects.
    /// C99: §6.9p5, p. 140; PDF p. 152; §6.9.2p2, p. 143; PDF p. 155.
    /// How many uses of named entities analysis has recorded, a mark for
    /// [`Self::eagerly_emitted_uses`].
    pub(super) fn use_count(&self) -> usize {
        self.functions.uses.len()
    }

    /// Whether the unit has any definition of `binding`'s entity: a body,
    /// an `inline` one included, or an object's, a tentative one included.
    pub(super) fn has_any_definition(&self, binding: usize) -> bool {
        self.functions
            .entities
            .get(&self.function_identity(binding))
            .is_some_and(|entity| {
                entity.definition.is_some()
                    || entity.tentative.is_some()
                    || entity.function_body.is_some()
            })
    }

    /// Whether the unit gives `binding`'s entity a body or an initializer,
    /// an `inline` body included.
    pub(super) fn has_body_or_initializer(&self, binding: usize) -> bool {
        self.functions
            .entities
            .get(&self.function_identity(binding))
            .is_some_and(|entity| entity.definition.is_some() || entity.function_body.is_some())
    }

    /// Whether Clang emits a definition of `binding`'s entity in the
    /// module: an external one that is no inline-only body, or one `used`
    /// or a constructor attribute retains.
    /// C99: §6.7.4 paragraph 6, pp. 112-113; PDF pp. 124-125.
    pub(super) fn emits_definition(&mut self, binding: usize) -> bool {
        if !self.has_any_definition(binding) {
            return false;
        }
        let entity = self.entity_of(binding);
        if self.retained_by_used(entity) || self.attributes.init_function(entity) {
            return true;
        }
        if self.bindings[binding].linkage != Linkage::External {
            return false;
        }
        self.bindings[binding].kind != BindingKind::Function
            || self
                .functions
                .entities
                .get(&self.function_identity(binding))
                .is_some_and(|entity| self.body_external(entity))
    }

    pub(super) fn linked_entity(&self, name: StringCacheId) -> Option<(usize, bool)> {
        self.functions
            .entities
            .get(&name)
            .map(|entity| (entity.latest, entity.definition.is_some()))
    }

    /// Whether the unit so far defines the linked entity `name`, a tentative
    /// definition included.
    /// C99: §6.9p5, p. 140; PDF p. 152; §6.9.2p2, p. 143; PDF p. 155.
    pub(super) fn defined_in_unit(&self, name: StringCacheId) -> bool {
        self.functions
            .entities
            .get(&name)
            .is_some_and(|entity| entity.definition.is_some() || entity.tentative.is_some())
    }

    /// Whether a declaration of `binding`'s function, up to this one, says
    /// `inline`, as Clang's `FunctionDecl::isInlined` inherits it.
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
    pub(super) fn inline_declared(&self, binding: usize) -> bool {
        self.functions
            .entities
            .get(&self.function_identity(binding))
            .is_some_and(|entity| entity.msvc_inline.inline_declared)
    }

    /// An applicable `dllexport` before the body keeps a Microsoft inline
    /// definition; one first written after the body is ignored.
    /// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19.
    pub(super) fn note_dll_export(&mut self, binding: usize) {
        let identity = self.function_identity(binding);
        if let Some(entity) = self.functions.entities.get_mut(&identity)
            && entity.function_body.is_none()
        {
            entity.msvc_inline.dllexport = true;
        }
    }

    /// Whether the unit so far has a body for the function `identity`, an
    /// inline definition included.
    /// C99: §6.9.1, pp. 141-142; PDF pp. 153-154.
    pub(super) fn function_body_seen(&self, identity: StringCacheId) -> bool {
        self.function_body_site(identity).is_some()
    }

    /// Where the body of the function `identity` names was read, if it was.
    pub(super) fn function_body_site(&self, identity: StringCacheId) -> Option<SourceVectors> {
        match self.functions.entities.get(&identity)?.function_body? {
            | FunctionBody::Replaceable(site) | FunctionBody::Unique(site) => Some(site),
        }
    }

    /// Where an earlier declaration defines the linked entity that `binding`
    /// redeclares: its function body or its initialized object. A tentative
    /// definition completes only at the end of the translation unit, so it
    /// does not count yet.
    /// C99: §6.9p5, p. 140; PDF p. 152; §6.9.2p2, p. 143; PDF p. 155.
    pub(super) fn earlier_definition(&self, binding: usize) -> Option<SourceVectors> {
        let b = self.bindings[binding];
        if b.linkage == Linkage::None {
            return None;
        }
        let entity = self
            .functions
            .entities
            .get(&self.function_identity(binding))?;
        let definition = match entity.function_body {
            | Some(FunctionBody::Replaceable(source) | FunctionBody::Unique(source)) =>
                Some(source),
            | None => entity.definition,
        }?;
        (definition != b.name.source_vectors).then_some(definition)
    }

    /// Definition parameters have complete adjusted object types.
    /// C99: §6.7.5.3p4, p. 118; PDF p. 130; §6.9.1p7, p. 142;
    /// PDF p. 154.
    fn validate_definition_parameter(
        &mut self,
        ty: TypeId,
        source: SourceVectors,
        name: Option<StringCacheId>,
    ) -> bool {
        if !self.types.unanalyzed(ty) && !self.complete_object(ty) {
            self.error(
                SemanticErrorKind::IncompleteDefinitionParameter,
                source,
                name,
                None,
            );
            return false;
        }
        true
    }

    /// `[*]` belongs to prototype scope, not a definition's parameter scope.
    /// C99: §6.7.5.2p4, pp. 116-117; PDF pp. 128-129; §6.9.1p7, p. 142; PDF p.
    /// 154.
    fn validate_definition_stars(&mut self, derivation: Option<&'tu DirectDeclarator<'tu>>) {
        let Some(DirectDeclarator::Function { parameter_list, .. }) = derivation else {
            return;
        };
        let mut work = ArenaVec::new_in(self.scratch);
        for parameter in *parameter_list {
            if let Some(d) = parameter.declarator {
                work.push(d);
            }
        }
        while let Some(d) = work.pop() {
            for direct in d.kind {
                match direct {
                    | DirectDeclarator::Parenthesized(p) => work.push(p.declarator),
                    | DirectDeclarator::Array {
                        is_pointer: true, ..
                    } => self.error(
                        SemanticErrorKind::DefinitionStarArray,
                        d.source_vectors,
                        d.identifier().map(|n| n.name),
                        None,
                    ),
                    // Nested function prototypes retain their own prototype
                    // scope.
                    | _ => {},
                }
            }
        }
    }

    /// Rejects empty declarations in an old-style definition parameter list.
    /// C99: §6.9.1 paragraph 6, p. 141; PDF p. 153.
    pub(super) fn validate_declaration_list_item(&mut self, d: &'tu Declaration<'tu>) {
        if self.old_parameter_mode && d.init_declarators.is_empty() && d.assertion.is_none() {
            self.error(
                SemanticErrorKind::InvalidDefinitionParameterList,
                d.source_vectors,
                None,
                None,
            );
        }
    }

    /// Records a modifiable static or thread-local compound literal `e` of
    /// type `ty` in an inline function with external linkage, which C99
    /// §6.7.4p3 forbids in an inline definition (checked once the unit
    /// shows whether the definition is one).
    /// C99: §6.7.4 paragraph 3, p. 112; PDF p. 124; C23 (N3220): §6.5.3.6
    /// paragraph 4, p. 79; PDF p. 92.
    pub(super) fn inline_static_literal(&mut self, e: &'tu Expression<'tu>, ty: TypeId) {
        if !self.types.unanalyzed(ty)
            && self.inline_object_modifiable(ty)
            && let Some(function) = self.functions.current
            && function
                .syntax
                .declaration_specifiers
                .function_specifiers
                .is_inline
            && let Some(function) = function.binding
            && self.bindings[function].linkage == Linkage::External
        {
            self.functions.inline_objects.push(InlineObject {
                function,
                binding: None,
                source: e.source_vectors,
            });
        }
    }

    /// C99: §6.9.1p6, p. 141; PDF p. 153.
    pub(super) fn validate_old_parameter(
        &mut self,
        name: Identifier,
        _spec: DeclarationSpecifiers<'tu>,
        ty: TypeId,
        initialized: bool,
    ) -> bool {
        let Some(function) = self.functions.current else {
            return true;
        };
        let mut valid = true;
        if !self
            .functions
            .old_names
            .contains_key(&(function.id, name.name))
            || initialized
        {
            valid = false;
            self.error(
                SemanticErrorKind::InvalidDefinitionParameterList,
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
        if let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
            && self.bindings[entry.binding].kind == BindingKind::Typedef
        {
            valid = false;
            self.error(
                SemanticErrorKind::InvalidDefinitionParameterList,
                name.source_vectors,
                Some(name.name),
                Some(entry.name.source_vectors),
            );
        }
        let adjusted = match self.types.nodes[ty.index] {
            | TypeKind::Array(element, _) => self.types.intern(TypeKind::Pointer(element)),
            | TypeKind::Function { .. } => self.types.intern(TypeKind::Pointer(ty)),
            | _ => ty,
        };
        self.validate_definition_parameter(adjusted, name.source_vectors, Some(name.name)) && valid
    }

    /// Missing K&R declarations use C89 implicit int through shared policy.
    /// Promoted signatures use the identical defining suffix as body bindings.
    /// C99: §6.7.5.3p15, pp. 119-120; PDF pp. 131-132; §6.9.1p6,
    /// p. 141; PDF p. 153. Implicit int is a pre-C99 extension.
    /// GCC, Clang and TCC take a parameter an identifier list declares with
    /// the type a preceding prototype gives it, when that is the type it was
    /// declared with before promotion: `void f(float); void f(a) float a;`,
    /// which C99 §6.7.5.3p15 makes incompatible. Callers pass what the
    /// prototype says, so the definition receives that. Each such parameter's
    /// position and promoted type go to `kept`, which Clang warns about.
    /// C99: §6.7.5.3p15, p. 118; PDF p. 130.
    fn keep_prototype_parameters(
        &mut self,
        binding: Option<usize>,
        parameters: &mut [TypeId],
        original_types: &[TypeId],
        kept: &mut ArenaVec<'_, (usize, TypeId)>,
    ) {
        let Some(index) = binding else {
            return;
        };
        let TypeKind::Function {
            parameters: prior,
            prototype: true,
            ..
        } = self.types.nodes[self.bindings[index].ty.index]
        else {
            return;
        };
        if prior.len() != parameters.len() {
            return;
        }
        for (ordinal, slot) in parameters.iter_mut().enumerate() {
            let declared = original_types.get(ordinal).copied().unwrap_or(*slot);
            if self.types.composite(prior[ordinal], *slot).is_none()
                && prior[ordinal].unqualified() == declared.unqualified()
            {
                kept.push((ordinal, *slot));
                *slot = prior[ordinal];
            }
        }
    }

    /// Clang's `-Wknr-promoted-parameter` for a parameter
    /// [`Self::keep_prototype_parameters`] kept.
    fn warn_knr_promoted_parameter(
        &mut self,
        parameter: Option<usize>,
        promoted: TypeId,
        ordinal: usize,
        function: Option<usize>,
    ) {
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Clang
        {
            return;
        }
        let (Some(parameter), Some(function)) = (parameter, function) else {
            return;
        };
        let TypeKind::Function {
            parameters: prior, ..
        } = self.types.nodes[self.bindings[function].ty.index]
        else {
            return;
        };
        let (Some(from), Some(to)) = (
            self.type_spelling(promoted, false),
            prior
                .get(ordinal)
                .and_then(|&ty| self.type_spelling(ty, false)),
        ) else {
            return;
        };
        let text = crate::diagnostics::format_in!(
            self.scratch,
            "promoted type '{from}' of K&R function parameter is not compatible with the \
             parameter type '{to}' declared in a previous prototype"
        );
        let name = self.context.string_cache.intern(text);
        let previous = self
            .functions
            .entities
            .get(&self.function_identity(function))
            .map(|entity| self.bindings[entity.latest].name.source_vectors);
        self.group_diagnostic(
            crate::configuration::DiagnosticGroup::KnrPromotedParameter,
            SemanticErrorKind::KnrPromotedParameter,
            self.bindings[parameter].name.source_vectors,
            Some(name),
            previous,
        );
    }

    pub(super) fn old_signature(&mut self, function: &'tu FunctionDefinition<'tu>) {
        let Some(current) = self.functions.current else {
            return;
        };
        let mut seen = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        let mut parameters = ArenaVec::new_in(self.scratch);
        let mut parameter_bindings = ArenaVec::new_in(self.scratch);
        let mut original_types = ArenaVec::new_in(self.scratch);
        for parameter in current.parameters {
            parameter_bindings.push(None);
            let Some(name) = parameter.name else {
                continue;
            };
            if let Some(previous) = seen.insert(name.name, name.source_vectors) {
                self.error(
                    SemanticErrorKind::DuplicateDeclaration,
                    name.source_vectors,
                    Some(name.name),
                    Some(previous),
                );
                continue;
            }
            let entry = self
                .lookup(Namespace::Ordinary, name.name)
                .filter(|e| e.scope == self.scope);
            let declared = if let Some(entry) = entry {
                if let Some(slot) = parameter_bindings.last_mut() {
                    *slot = Some(entry.binding);
                }
                self.bindings[entry.binding].ty
            } else {
                let int = self.types.scalar(Scalar::Int);
                self.bind(
                    name,
                    int,
                    BindingKind::Parameter,
                    Linkage::None,
                    Duration::Automatic,
                    None,
                );
                if let Some(slot) = parameter_bindings.last_mut() {
                    *slot = Some(self.bindings.len() - 1);
                }
                // GCC points at the function's name, Clang at the
                // parameter.
                let site = match current.syntax.declarator.identifier() {
                    | Some(function)
                        if self.context.configuration.diagnostic_format()
                            == crate::configuration::DiagnosticFormat::Gcc =>
                        Identifier {
                            source_vectors: function.source_vectors,
                            ..name
                        },
                    | _ => name,
                };
                self.implicit_int(SemanticErrorKind::ImplicitIntParameter, site);
                int
            };
            let promoted = match self.types.nodes[declared.index] {
                | TypeKind::Scalar(
                    Scalar::Bool
                    | Scalar::Char
                    | Scalar::SignedChar
                    | Scalar::UnsignedChar
                    | Scalar::Short
                    | Scalar::UnsignedShort,
                ) => self.types.scalar(Scalar::Int),
                | TypeKind::Scalar(Scalar::Float) => self.types.scalar(Scalar::Double),
                | _ => declared.unqualified(),
            };
            original_types.push(
                self.functions
                    .old_types
                    .get(&(current.id, name.name))
                    .copied()
                    .unwrap_or(declared),
            );
            parameters.push(promoted);
        }
        let mut sites = ArenaVec::new_in(self.scratch);
        for &declaration in function.declaration_list {
            if let Some(operand_evaluations) =
                self.spec_evaluations(declaration.declaration_specifiers.type_specifiers)
            {
                sites.push(super::BoundSiteFacts {
                    ty: self.types.unknown(),
                    operand_evaluations,
                    bounds: self.spec_bounds(declaration.declaration_specifiers.type_specifiers),
                });
            }
            for init in declaration.init_declarators {
                if let Some(name) = init.declarator.identifier()
                    && let Some(&ty) = self.functions.old_types.get(&(current.id, name.name))
                    && let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
                    && let Some(&bounds) = self.binding_bounds.get(&entry.binding)
                {
                    sites.push(super::BoundSiteFacts {
                        ty,
                        operand_evaluations: &[],
                        bounds,
                    });
                }
            }
        }
        let mut mismatched = ArenaVec::new_in(self.scratch);
        self.keep_prototype_parameters(
            current.binding,
            &mut parameters,
            &original_types,
            &mut mismatched,
        );
        self.function_records[current.id].parameter_sites = self.types.tu.alloc_slice_copy(&sites);
        self.function_records[current.id].parameter_facts =
            self.types
                .tu
                .alloc_slice_fill_iter(parameter_bindings.iter().enumerate().map(
                    |(ordinal, &binding)| {
                        let declared = binding.map_or_else(
                            || self.types.unknown(),
                            |binding| self.bindings[binding].ty,
                        );
                        let original = original_types.get(ordinal).copied().unwrap_or(declared);
                        super::ParameterFacts {
                            prototype_binding: None,
                            body_binding: binding,
                            declared,
                            promoted: parameters.get(ordinal).copied().unwrap_or(declared),
                            original,
                            site: Some(super::BoundSiteFacts {
                                ty:                  original,
                                bounds:              binding
                                    .and_then(|binding| self.binding_bounds.get(&binding).copied())
                                    .unwrap_or(&[]),
                                operand_evaluations: &[],
                            }),
                        }
                    },
                ));
        let kept_prototype = !mismatched.is_empty();
        for (ordinal, promoted) in mismatched {
            self.warn_knr_promoted_parameter(
                parameter_bindings[ordinal],
                promoted,
                ordinal,
                current.binding,
            );
        }
        let Some(index) = current.binding else {
            return;
        };
        let binding = self.bindings[index];
        let TypeKind::Function {
            result,
            parameters: prior_parameters,
            prototype,
            ..
        } = self.types.nodes[binding.ty.index]
        else {
            return;
        };
        let parameters = self.types.tu.alloc_slice_copy(&parameters);
        // A parameter the prototype's type was kept for compares with it
        // as one prototype parameter with another.
        let defined = self.types.intern(TypeKind::Function {
            result,
            parameters,
            prototype: kept_prototype,
            variadic: false,
        });
        // C99 §6.7.5.3p15: a definition's identifier list, including an empty
        // one, must match a preceding prototype's parameter count.
        if (!prototype || prior_parameters.len() == parameters.len())
            && let Some(composite) = self.types.composite(binding.ty, defined)
        {
            self.bindings[index].ty = composite;
            self.check_main_old_parameters(function, composite, &original_types);
        } else {
            let previous = self
                .functions
                .previous
                .get(&std::ptr::from_ref(function).addr())
                .copied();
            self.error(
                SemanticErrorKind::IncompatibleDeclaration,
                binding.name.source_vectors,
                Some(binding.name.name),
                previous,
            );
            self.incompatible_definition(function);
        }
    }

    /// The predefined object exists at function entry, including before its
    /// first use and when an outer object has the same spelling.
    /// C99: §6.4.2.2p1, p. 52; PDF p. 64.
    fn define_func_name(&mut self, function: Option<Identifier>) {
        let Some(function) = function else {
            return;
        };
        let name = self.context.string_cache.intern("__func__");
        let element = self
            .types
            .scalar(Scalar::Char)
            .qualified(TypeQualifiers::CONST);
        let count = self.context.string_cache.at(function.name).len() as u64 + 1;
        let ty = self
            .types
            .intern(TypeKind::Array(element, ArrayBound::Constant(count)));
        self.bind(
            Identifier {
                name,
                source_vectors: function.source_vectors,
            },
            ty,
            BindingKind::Object,
            Linkage::None,
            Duration::Static,
            None,
        );
        self.definitions.push(Definition {
            elided:  false,
            binding: self.bindings.len() - 1,
            kind:    DefinitionKind::FunctionName(function.name),
        });
        if let Some(current) = &mut self.functions.current {
            current.name = Some(self.bindings.len() - 1);
        }
    }

    /// C99: §6.9.2p1-3, p. 143; PDF p. 155; §6.7.4p3, p. 112;
    /// PDF p. 124. Definition state is separate from declaration occurrences.
    /// GNU inline attribute applicability extends §6.7.4p6, pp. 112-113;
    /// PDF pp. 124-125.
    /// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19:
    /// Clang's doesDeclarationForceExternallyVisibleDefinition retains a
    /// deferred inline body only on a forcing file-scope redeclaration.
    pub(super) fn record_declaration(
        &mut self,
        index: usize,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
        initialized: bool,
    ) {
        if self.tainted {
            return;
        }
        let binding = self.bindings[index];
        self.record_vm(index);
        if binding.kind == BindingKind::Object && (initialized || binding.linkage == Linkage::None)
        {
            if self.functions.sizeof.is_some() || self.functions.reference_context.is_some() {
                self.functions.definition_contexts.push(DefinitionContext {
                    definition:        self.definitions.len(),
                    sizeof:            self.functions.sizeof,
                    reference_context: self.functions.reference_context,
                });
            }
            self.definitions.push(Definition {
                elided:  self.functions.elided,
                binding: index,
                kind:    DefinitionKind::Object,
            });
        }
        // C11 §6.7.4p3 extends this to thread storage duration.
        if binding.kind == BindingKind::Object
            && binding.duration.is_static_or_thread()
            && (initialized || binding.linkage == Linkage::None)
            && !self.types.unanalyzed(binding.ty)
            && self.inline_object_modifiable(binding.ty)
            && let Some(function) = self.functions.current
            && function
                .syntax
                .declaration_specifiers
                .function_specifiers
                .is_inline
            && let Some(function) = function.binding
            && self.bindings[function].linkage == Linkage::External
        {
            self.functions.inline_objects.push(InlineObject {
                function,
                binding: Some(index),
                source: binding.name.source_vectors,
            });
        }
        let previous = (binding.linkage != Linkage::None)
            .then(|| {
                self.functions
                    .entities
                    .get(&self.function_identity(index))
                    .copied()
            })
            .flatten();
        self.record_noreturn(
            index,
            spec,
            declarator,
            previous.map(|entity| entity.latest),
        );
        if binding.linkage == Linkage::None {
            return;
        }
        let mut entity = previous.unwrap_or_default();
        entity.first = entity.first.or(Some(index));
        entity.latest = index;
        // A file-scope declaration may make an inline body seen before it
        // an external definition, which Clang then creates and emits.
        let forcible = binding.kind == BindingKind::Function
            && self.scopes[binding.scope].kind == ScopeKind::File
            && entity.function_body.is_some()
            && !self.body_external(&entity);
        if binding.kind == BindingKind::Function {
            let explicit_extern = spec.storage_class == Some(StorageClass::Extern);
            if self.scopes[binding.scope].kind == ScopeKind::File
                && entity.msvc_inline.emission == InlineEmission::Discardable
                && ((self.context.configuration.msvc_compatibility()
                    && explicit_extern
                    && !entity.msvc_inline.explicit_extern)
                    || (!self.context.configuration.gnu89_inline()
                        && !entity.non_inline
                        && (!spec.function_specifiers.is_inline || explicit_extern)))
            {
                entity.msvc_inline.emission = InlineEmission::Required;
            }
            // Inline propagates forward through linked declarations, even
            // from block scope. A block extern can require a later body,
            // but does not itself materialize an earlier deferred body.
            entity.msvc_inline.inline_declared |= spec.function_specifiers.is_inline;
            entity.msvc_inline.explicit_extern |= explicit_extern;
        }
        if self.scopes[binding.scope].kind == ScopeKind::File {
            if binding.kind == BindingKind::Function {
                // GNU attribute applicability extends C99 §6.7.4p6:
                // Clang ignores it without inline or after a unique body.
                entity.gnu_inline |= spec.function_specifiers.is_inline
                    && !matches!(entity.function_body, Some(FunctionBody::Unique(_)))
                    && self.has_function_attribute(spec, declarator, "gnu_inline");
                entity.can_redefine = spec.function_specifiers.is_inline
                    && spec.storage_class == Some(StorageClass::Extern)
                    && (entity.gnu_inline || self.context.configuration.gnu89_inline());
                entity.non_inline |= !spec.function_specifiers.is_inline
                    || spec.storage_class == Some(StorageClass::Extern);
                // Clang's isInlineDefinitionExternallyVisible: under GNU
                // inline semantics, any file-scope declaration that says
                // `inline` without `extern` makes the body external.
                entity.gnu_plain_inline |= spec.function_specifiers.is_inline
                    && spec.storage_class != Some(StorageClass::Extern);
            } else if binding.kind == BindingKind::Object {
                if initialized {
                    self.define_entity(index, &mut entity);
                } else if spec.storage_class.is_none()
                    || spec.storage_class == Some(StorageClass::Static)
                {
                    entity.tentative = Some(index);
                    if binding.linkage == Linkage::Internal
                        && !self.types.unanalyzed(binding.ty)
                        && !self.complete_object(binding.ty)
                    {
                        // `__extension__` silences both compilers' reports.
                        if extension_marked(spec.extensions) {
                            entity.extension_tentative = true;
                        } else {
                            self.incomplete_internal_tentative(binding.name, binding.ty);
                        }
                    }
                }
            }
        }
        if forcible && self.body_external(&entity) {
            self.functions.external_redeclarations.push(index);
        }
        _ = self
            .functions
            .entities
            .insert(self.function_identity(index), entity);
    }

    /// Whether the body of function `entity` is an external definition by
    /// the declarations so far: Clang's `isInlineDefinitionExternallyVisible`
    /// for C99 and GNU inline semantics, and its Microsoft inline retention
    /// (`doesDeclarationForceExternallyVisibleDefinition`) elsewhere.
    /// C99: §6.7.4 paragraph 6, pp. 112-113; PDF pp. 124-125. GNU extension:
    /// GCC manual, "Inline"; Microsoft ABI extension under C99: §4p6, p. 7;
    /// PDF p. 19.
    fn body_external(&self, entity: &Entity) -> bool {
        let gnu = entity.gnu_inline || self.context.configuration.gnu89_inline();
        if !gnu && !self.context.configuration.target().c99_inline_definitions() {
            entity.msvc_inline.emission == InlineEmission::Required
        } else if gnu {
            !matches!(entity.function_body, Some(FunctionBody::Replaceable(_)))
                || entity.gnu_plain_inline
        } else {
            entity.non_inline
        }
    }

    /// Inline object restrictions concern the object's own qualification,
    /// not aggregate assignment: a const member does not protect other members.
    /// C99: §6.7.4p3, p. 112; PDF p. 124; array qualification §6.7.3p8,
    /// p. 109; PDF p. 121.
    fn inline_object_modifiable(&self, mut ty: TypeId) -> bool {
        loop {
            if ty.qualifiers.contains(TypeQualifiers::CONST) {
                return false;
            }
            if let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
                ty = element;
            } else {
                return true;
            }
        }
    }

    /// C99 §6.9.2p3 says a tentative definition with internal linkage shall
    /// not have an incomplete type, outside any constraint. GCC and Clang
    /// take one, so `static const char doc[];` can come before the definition,
    /// and complete it at the end of the unit as §6.9.2p2 does for external
    /// linkage. Clang reports it only under `-pedantic`.
    fn incomplete_internal_tentative(&mut self, name: Identifier, ty: TypeId) {
        let configuration = self.context.configuration;
        if self.internal_tentative_is_refused(ty) {
            self.error(
                SemanticErrorKind::IncompleteInternalTentative,
                name.source_vectors,
                Some(name.name),
                None,
            );
        } else if configuration.reports_incomplete_internal_tentative() {
            self.report_extension_since(
                "a tentative definition with internal linkage and an incomplete type",
                crate::configuration::FeatureOrigin::Gnu,
                name.source_vectors,
            );
        }
    }

    /// A tentative definition whose type the unit never completes, which
    /// both compilers find once they have read the whole unit
    /// (`Sema::ActOnEndOfTranslationUnit`, `c_parse_final_cleanups`), after
    /// what was read up to its end.
    /// C99: §6.9.2 paragraph 2, p. 143; PDF p. 155.
    fn incomplete_tentative_definition(&mut self, name: Identifier) {
        let order = if self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc
        {
            super::ReportOrder::UnitEnd
        } else {
            super::ReportOrder::SiteAtUnitEnd
        };
        self.with_report_order(order, |analyzer| {
            analyzer.error(
                SemanticErrorKind::IncompleteTentativeDefinition,
                name.source_vectors,
                Some(name.name),
                None,
            );
        });
    }

    fn internal_tentative_is_refused(&self, ty: TypeId) -> bool {
        let array = matches!(
            self.types.nodes[ty.index],
            TypeKind::Array(_, ArrayBound::Incomplete)
        );
        self.context
            .configuration
            .refuses_incomplete_internal_tentative(array)
    }

    /// A Microsoft `selectany` declaration without an initializer defines
    /// its object, zero-initialized, even when it is `extern`, as Clang
    /// treats it: a later initialized declaration is a redefinition, and
    /// the type must be complete.
    /// MSVC extension: Microsoft Learn, "selectany"; C99: §6.9p3, p. 140;
    /// PDF p. 152; §6.7.8p10, p. 126; PDF p. 138 (zero initialization).
    pub(super) fn select_any_definition(&mut self, index: usize) {
        let b = self.bindings[index];
        let mut entity = self
            .functions
            .entities
            .get(&b.name.name)
            .copied()
            .unwrap_or_default();
        if entity.definition == Some(b.name.source_vectors) {
            return;
        }
        if !self.types.unanalyzed(b.ty) && !self.complete_object(b.ty) {
            self.incomplete_tentative_definition(b.name);
            return;
        }
        let defined = entity.definition.is_some();
        self.define_entity(index, &mut entity);
        _ = self.functions.entities.insert(b.name.name, entity);
        if !defined {
            self.definitions.push(Definition {
                elided:  false,
                binding: index,
                kind:    DefinitionKind::Tentative,
            });
        }
    }

    /// Rejects multiple definitions of an identifier with linkage.
    /// C99: §6.9 paragraph 3, p. 140; PDF p. 152.
    /// C99: §6.9 paragraph 5, p. 140; PDF p. 152.
    fn define_entity(&mut self, index: usize, entity: &mut Entity) {
        let b = self.bindings[index];
        if let Some(previous) = entity.definition {
            self.error(
                SemanticErrorKind::DuplicateDefinition,
                b.name.source_vectors,
                Some(b.name.name),
                Some(previous),
            );
        } else {
            entity.definition = Some(b.name.source_vectors);
        }
    }

    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125; §6.9p3, p. 140;
    /// PDF p. 152. Internal bodies satisfy the definition requirement even
    /// when GNU inline semantics allow replacing them.
    /// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19:
    /// Clang's basicGVALinkageForFunction defers an inlined definition
    /// without an explicit extern or applicable `dllexport`, unless
    /// `gnu_inline` applies. Export retention does not implement DLL codegen.
    fn record_function_definition(&mut self, index: usize, f: &'tu FunctionDefinition<'tu>) {
        if self.tainted || self.rejected_version(index) {
            return;
        }
        // Each version of a multiversioned function has a body of its own
        // (`attributes/target_versions.rs`).
        let version = self.attributes.versions.active && self.define_version(index);
        self.note_function_symbol(index);
        let b = self.bindings[index];
        if b.linkage == Linkage::None {
            self.definitions.push(Definition {
                elided:  false,
                binding: index,
                kind:    DefinitionKind::Function,
            });
            return;
        }
        let mut entity = self
            .functions
            .entities
            .get(&self.function_identity(index))
            .copied()
            .unwrap_or_default();
        entity.first = entity.first.or(Some(index));
        entity.latest = index;
        if let Some(FunctionBody::Unique(previous)) = entity.function_body
            && !version
        {
            // `cl`'s error C2084 names the function by its declaration, which
            // bcc writes only without a typedef name.
            // Microsoft Learn: "Compiler Error C2084".
            let spelled = if self.context.configuration.msvc_wording()
                && !self.cl_spelled_by_name.contains_key(&index)
            {
                self.msvc_function_spelling(b.ty, b.name.name)
            } else {
                None
            };
            if let Some(function) = spelled {
                let name = self.context.string_cache.at(b.name.name);
                let words = crate::diagnostics::format_in!(
                    self.scratch,
                    "function '{function}' already has a body"
                );
                let note = crate::diagnostics::format_in!(
                    self.scratch,
                    "see previous definition of '{name}'"
                );
                self.cl_error(
                    super::ClErrorCode::AlreadyHasBody,
                    b.name.source_vectors,
                    words,
                    Some((previous, note)),
                );
            } else {
                self.error(
                    SemanticErrorKind::DuplicateDefinition,
                    b.name.source_vectors,
                    Some(b.name.name),
                    Some(previous),
                );
            }
        } else {
            entity.function_body = Some(if entity.can_redefine {
                FunctionBody::Replaceable(b.name.source_vectors)
            } else {
                FunctionBody::Unique(b.name.source_vectors)
            });
        }
        // Clang's FunctionDecl::isInlined for the definition: inline
        // written on it or on an earlier declaration.
        entity.msvc_inline.inline_body = entity.msvc_inline.inline_declared;
        entity.msvc_inline.emission =
            if !self.context.configuration.target().c99_inline_definitions()
                && !entity.gnu_inline
                && entity.msvc_inline.inline_declared
                && !entity.msvc_inline.explicit_extern
                && !entity.msvc_inline.dllexport
            {
                InlineEmission::Discardable
            } else {
                InlineEmission::Required
            };
        // C99 §6.7.4p6 and §6.9p3: an internal inline body supplies the
        // required definition even when GNU semantics permit its replacement.
        if (!entity.can_redefine || b.linkage == Linkage::Internal)
            && (b.linkage == Linkage::Internal
                || !f.declaration_specifiers.function_specifiers.is_inline
                || f.declaration_specifiers.storage_class == Some(StorageClass::Extern)
                || entity.gnu_inline
                || self.context.configuration.gnu89_inline())
        {
            entity.definition = entity.function_body.map(|body| match body {
                | FunctionBody::Replaceable(source) | FunctionBody::Unique(source) => source,
            });
            entity.non_inline = true;
        }
        _ = self
            .functions
            .entities
            .insert(self.function_identity(index), entity);
        // GNU extension: GCC manual, "Inline": extern inline supplies no
        // external definition, even after an ordinary declaration. C99
        // §6.7.4p6-7 instead considers all file-scope declarations.
        // Microsoft retention is finalized separately from the C99/GNU
        // definition constraints; explicit gnu_inline keeps GNU omission.
        self.definitions.push(Definition {
            elided:  false,
            binding: index,
            kind:    if entity.can_redefine
                && b.linkage == Linkage::External
                && (entity.gnu_inline
                    || self.context.configuration.target().c99_inline_definitions())
            {
                DefinitionKind::Inline
            } else {
                DefinitionKind::Function
            },
        });
    }

    /// Retains uses needed for internal-definition and inline-reference
    /// constraints.
    /// C99: §6.9 paragraph 3, p. 140; PDF p. 152.
    /// C99: §6.7.4 paragraph 3, p. 112; PDF p. 124.
    pub(super) fn record_binding_use(&mut self, binding: usize, name: Identifier) {
        if self.tainted {
            return;
        }
        let dll_import = self.dll_reference(binding);
        let inline_function = self
            .functions
            .current
            .filter(|f| {
                f.syntax
                    .declaration_specifiers
                    .function_specifiers
                    .is_inline
            })
            .and_then(|f| f.binding)
            .filter(|&i| self.bindings[i].linkage == Linkage::External);
        // Clang emits a block-scope static object's declaration wherever it
        // visits the declaration, even after a jump (`EmitSimpleStmt`), so
        // its initializer is skipped only where the code is not visited.
        let static_local = match self.functions.initializer {
            | Some(binding) => {
                let data = self.bindings[binding];
                data.linkage == Linkage::None && data.duration.is_static_or_thread()
            },
            | None => self
                .inferences
                .last()
                .is_some_and(|inference| inference.static_local()),
        };
        self.functions.uses.push(Use {
            reference_context: self.functions.reference_context,
            owner: self.reference_owner(),
            binding,
            name,
            initializer_value: self.functions.initializer_value,
            sizeof: self.functions.sizeof,
            unevaluated: self.unevaluated_operands > 0,
            inline_function,
            dll_import,
            // Elision also removes static initializer data. Otherwise #117's
            // insertion state keeps declarations visited after a jump live.
            unlowered: self.functions.elided,
            dead: self.functions.elided
                || (self.functions.dead && (self.functions.unvisited || !static_local)),
        });
    }

    /// Whether the initializer being analyzed is a static or thread-local
    /// object's: the bound object's, or before an inferred object is bound,
    /// the one its specifiers declare.
    pub(super) fn initializing_static(&self) -> bool {
        match self.functions.initializer {
            | Some(binding) => self.bindings[binding].duration.is_static_or_thread(),
            | None => self
                .inferences
                .last()
                .is_some_and(|inference| inference.duration().is_static_or_thread()),
        }
    }

    /// Where the references of an initializer analyzed before its object is
    /// bound begin, and the owner they are recorded with.
    pub(super) fn reference_mark(&self) -> ReferenceMark {
        ReferenceMark {
            start: self.functions.uses.len(),
            owner: self.reference_owner(),
        }
    }

    /// Gives the references recorded since `mark` to `binding`, a static or
    /// thread-local object bound after its initializer was analyzed, as if
    /// it had owned them throughout. References a nested static declaration
    /// owns stay its own.
    pub(super) fn claim_references(&mut self, mark: ReferenceMark, binding: usize) {
        if !self.bindings[binding].duration.is_static_or_thread() {
            return;
        }
        for usage in &mut self.functions.uses[mark.start..] {
            if usage.owner == mark.owner {
                usage.owner = Some(ReferenceOwner::Object(binding));
            }
        }
    }

    fn reference_owner(&self) -> Option<ReferenceOwner> {
        self.functions
            .initializer
            .filter(|&binding| self.bindings[binding].duration.is_static_or_thread())
            .map(ReferenceOwner::Object)
            .or(self
                .functions
                .reference_function
                .map(ReferenceOwner::Function))
    }

    /// Captures only the condition's uses, before either arm is analyzed.
    /// Folded lowering can then omit them while retaining initializer data
    /// of static declarations collected inside an unevaluated operand.
    /// C99: §6.8.4.1p2, pp. 133-134; PDF pp. 145-146; omission follows Clang.
    pub(super) fn begin_condition_references(&mut self, condition: &'tu Expression<'tu>) {
        self.work
            .push(Work::FunctionWork(FunctionWork::ConditionReferences(
                condition,
                ConditionMark {
                    start: self.reference_count(),
                    owner: self.reference_owner(),
                },
            )));
    }

    pub(super) fn elide_condition_references(&mut self, condition: &'tu Expression<'tu>) {
        let Some(uses) = self
            .functions
            .condition_uses
            .remove(&std::ptr::from_ref(condition).addr())
        else {
            return;
        };
        let owner = uses.mark.owner;
        let mut index = self.next_condition_reference(owner, uses.mark.start);
        while index < uses.end {
            #[cfg(test)]
            {
                self.functions.condition_reference_steps += 1;
            }
            let usage = &mut self.functions.uses[index];
            if usage.owner == owner {
                usage.dead = true;
                usage.unlowered = true;
            }
            let next = self.next_condition_reference(owner, index + 1);
            _ = self
                .functions
                .condition_elisions
                .insert((owner, index), next);
            index = next;
        }
    }

    /// Successor links skip an already processed interval for this owner.
    /// Path compression bounds repeated elision of nested conditions.
    fn next_condition_reference(&mut self, owner: Option<ReferenceOwner>, start: usize) -> usize {
        let mut end = start;
        while let Some(&next) = self.functions.condition_elisions.get(&(owner, end)) {
            #[cfg(test)]
            {
                self.functions.condition_reference_steps += 1;
            }
            end = next;
        }
        let mut index = start;
        while let Some(&next) = self.functions.condition_elisions.get(&(owner, index)) {
            #[cfg(test)]
            {
                self.functions.condition_reference_steps += 1;
            }
            _ = self
                .functions
                .condition_elisions
                .insert((owner, index), end);
            index = next;
        }
        end
    }

    /// The number of references recorded so far, which marks where the
    /// references of the code analyzed next begin.
    pub(super) fn reference_count(&self) -> usize {
        self.functions.uses.len()
    }

    /// Marks the references recorded in `range` as skipped by code
    /// generation, except those of nested function bodies, which are
    /// emitted on their own.
    pub(super) fn skip_references(&mut self, range: std::ops::Range<usize>) {
        let function = self.functions.reference_function;
        for usage in &mut self.functions.uses[range] {
            if !matches!(usage.owner, Some(ReferenceOwner::Function(owner)) if Some(owner) != function)
            {
                usage.dead = true;
            }
        }
    }

    /// Marks references that lowering omits, independently of LLVM creation
    /// order. C99: §6.9p3-5, p. 140; PDF p. 152.
    pub(super) fn elide_references(&mut self, range: std::ops::Range<usize>) {
        let function = self.functions.reference_function;
        for usage in &mut self.functions.uses[range] {
            #[cfg(test)]
            {
                self.functions.condition_reference_steps += 1;
            }
            if !matches!(usage.owner, Some(ReferenceOwner::Function(owner)) if Some(owner) != function)
            {
                usage.dead = true;
                usage.unlowered = true;
            }
        }
    }

    /// Marks the references of a generic selection's controlling operand
    /// and of its unselected associations as skipped: Clang's code
    /// generation emits only the selected association. C11: §6.5.1.1p3,
    /// p. 79; PDF p. 97.
    pub(super) fn skip_unselected_generic(
        &mut self,
        generic: &'tu GenericSelection<'tu>,
        selected: Option<&'tu Expression<'tu>>,
    ) {
        let Some(marks) = self
            .functions
            .generic_marks
            .remove(&std::ptr::from_ref(generic).addr())
        else {
            return;
        };
        if marks.len() != 2 * generic.associations.len() + 2 {
            self.settle_held_warnings(marks.first().map(|mark| mark.held), None);
            return;
        }
        let mut ranges = ArenaVec::new_in(self.scratch);
        ranges.push((marks[0], marks[1]));
        let mut kept = None;
        for (index, association) in generic.associations.iter().enumerate() {
            if selected.is_none_or(|selected| !std::ptr::eq(selected, association.expression)) {
                ranges.push((marks[2 + 2 * index], marks[3 + 2 * index]));
            } else {
                // Code generation continues in the block the selected
                // association ends in.
                self.functions.emission.orphan = marks[3 + 2 * index].orphan;
                kept = Some(marks[2 + 2 * index].held..marks[3 + 2 * index].held);
            }
        }
        self.settle_held_warnings(Some(marks[0].held), kept);
        for (start, end) in ranges {
            self.elide_references(start.references..end.references);
            for definition in &mut self.definitions[start.definitions..end.definitions] {
                if definition.kind == DefinitionKind::Object {
                    definition.elided = true;
                }
            }
        }
    }

    /// Forgets the boundaries of a generic selection that typing gave up
    /// on, with the warnings held in it.
    pub(super) fn forget_generic(&mut self, generic: &'tu GenericSelection<'tu>) {
        let start = self
            .functions
            .generic_marks
            .remove(&std::ptr::from_ref(generic).addr())
            .and_then(|marks| marks.first().map(|mark| mark.held));
        self.settle_held_warnings(start, None);
    }

    /// Reports `warning` now, or, in a generic selection being analyzed,
    /// once the outermost selection is typed if it is in the associations
    /// selected ([`Self::settle_held_warnings`]). A selection outside the
    /// innermost statement expression does not hold it ([`Selections`]).
    pub(super) fn hold_warning(&mut self, warning: HeldWarning) {
        if self.functions.generic_selections == self.functions.selections.generics {
            self.report_held_warning(warning);
        } else {
            self.functions.held_warnings.push(warning);
        }
    }

    /// Keeps, of the warnings held since `start`, only those in `kept`, the
    /// selected association's, and reports those held since the innermost
    /// statement expression began once no generic selection inside it is
    /// open, as Clang checks only the selected association
    /// ([`Self::warn_if_selected`]).
    /// C11: §6.5.1.1p3, p. 79; PDF p. 97.
    fn settle_held_warnings(&mut self, start: Option<usize>, kept: Option<std::ops::Range<usize>>) {
        if let Some(start) = start {
            let kept = kept.unwrap_or(start..start);
            let held = &mut self.functions.held_warnings;
            held.copy_within(kept.clone(), start);
            held.truncate(start + kept.len());
        }
        let floor = self.functions.selections;
        if self.functions.generic_selections != floor.generics
            || self.functions.held_warnings.len() <= floor.held
        {
            return;
        }
        let held = self
            .scratch
            .alloc_slice_copy(&self.functions.held_warnings[floor.held..]);
        self.functions.held_warnings.truncate(floor.held);
        // Each warning was taken only where nothing recovered around it.
        let tainted = std::mem::replace(&mut self.tainted, false);
        for &warning in &*held {
            self.report_held_warning(warning);
        }
        self.tainted = tainted;
    }

    fn report_held_warning(&mut self, warning: HeldWarning) {
        self.with_highlights(warning.highlights, |analyzer| {
            analyzer.group_diagnostic(
                warning.group,
                warning.kind,
                warning.site,
                warning.name,
                None,
            );
        });
    }

    /// Begins the selections of a statement expression's body, whose
    /// statements Clang checks as full expressions of their own, wherever
    /// the statement expression is: the selections around it do not hold
    /// or drop their warnings ([`Selections`]).
    /// GNU extension: GCC manual, "Statement Exprs".
    pub(super) fn begin_statement_expression_selections(&mut self) {
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreSelections(
                self.functions.selections,
            )));
        self.functions.selections = Selections {
            generics:   self.functions.generic_selections,
            held:       self.functions.held_warnings.len(),
            unselected: false,
            dropped:    self.functions.selections.dropped,
        };
    }

    /// Pushes the work that enters operand `arm` of `condition`, taken when
    /// it is `live`: code generation skips it when the condition folds to
    /// the other value (`CodeGenFunction::ConstantFoldsToSimpleInteger`),
    /// unless it holds a label (`CodeGenFunction::ContainsLabel`). Without
    /// an `arm`, the operand belongs to a translation-time selection
    /// (`__builtin_choose_expr`), which labels do not keep.
    pub(super) fn dead_arm(
        &mut self,
        condition: &'tu Expression<'tu>,
        live: bool,
        arm: Option<&'tu Expression<'tu>>,
    ) {
        self.work.push(Work::FunctionWork(FunctionWork::DeadArm {
            condition,
            live,
            outer: self.skipped_state(),
            outer_elided: self.functions.elided,
            arm,
        }));
    }

    /// Whether an operand is never evaluated at all (`sizeof`, `typeof`, a
    /// `_Generic`'s controlling operand), as Clang's `isUnevaluatedContext`
    /// asks, which does not count an operand only skipped at run time.
    pub(super) fn in_unevaluated_operand(&self) -> bool {
        if self.functions.sizeof.is_some() || self.unevaluated_operands > 0 {
            return true;
        }
        let mut next = self.functions.reference_context;
        while let Some(index) = next {
            let context = self.functions.reference_contexts[index];
            if matches!(
                context.kind,
                ReferenceContextKind::Typeof(_) | ReferenceContextKind::Unevaluated
            ) {
                return true;
            }
            next = context.parent;
        }
        false
    }

    /// Where the innermost `sizeof`, in which a header checks an
    /// intrinsic's immediate (`__bcc_builtin_ia32_immediate`), stands among
    /// the operands around it ([`EnclosingOperands`]).
    pub(super) fn operands_beyond_innermost_sizeof(&self) -> EnclosingOperands {
        let sizeof = self
            .functions
            .sizeof
            .and_then(|index| self.functions.sizeof_contexts[index].parent);
        let mut typeofs = 0;
        let mut unevaluated = false;
        let mut next = self.functions.reference_context;
        while let Some(index) = next {
            let context = self.functions.reference_contexts[index];
            match context.kind {
                | ReferenceContextKind::Typeof(_) => typeofs += 1,
                | ReferenceContextKind::Unevaluated => unevaluated = true,
                | _ => {},
            }
            next = context.parent;
        }
        // An unevaluated operand that opens no typeof context: `_Generic`'s
        // controlling operand.
        if unevaluated || self.unevaluated_operands > typeofs {
            EnclosingOperands::Unevaluated
        } else if sizeof.is_none() && typeofs == 0 {
            EnclosingOperands::Evaluated
        } else {
            EnclosingOperands::Pending {
                sizeof,
                context: self.functions.reference_context,
            }
        }
    }

    /// Whether GCC leaves the code around the innermost `sizeof` (a header's
    /// immediate check, `__bcc_builtin_ia32_immediate`) out of what it
    /// expands: code after a jump or a constant condition that never runs
    /// (`if (0)`), an operand a constant `&&`, `||` or `?:` skips, the
    /// operand `__builtin_choose_expr` does not select, and a
    /// `__builtin_constant_p` operand, all of which GCC folds away before it
    /// expands a builtin. Every `_Generic` association counts as expanded:
    /// the selected one is, and which one that is is not known yet.
    ///
    /// GCC's fold depends on the optimization level: without optimization
    /// it reads no object, so `const int n = 0; if (n) ...` keeps its arm,
    /// while from `-O1` it propagates the value and drops the arm. Once
    /// this function has a condition that only reading an object decides
    /// ([`State::gcc_unfolded_read`]), code generation's skipped code is
    /// no longer known to be what GCC discards, and only the operands that
    /// no level expands count: `__builtin_choose_expr`'s unselected one, a
    /// `__builtin_constant_p` operand, and the operand an integer constant
    /// `&&` or `||` skips. `tests/integration/avx512.rs` holds the matrix
    /// of conditions measured against GCC 13 and 14.
    /// C99: §6.5.13p4, p. 89; PDF p. 101; §6.5.15p4, p. 90; PDF p. 102;
    /// §6.6p6, p. 95; PDF p. 107. GNU extension: GCC manual, "Other
    /// Builtins".
    pub(super) fn unexpanded_beyond_innermost_sizeof(&self) -> bool {
        let folded = !self.functions.gcc_unfolded_read
            && (self.functions.dead
                || self.in_reference_context(|kind| {
                    matches!(kind, ReferenceContextKind::ConditionalArm { .. })
                }));
        folded
            || (self.functions.generic_selections == 0 && self.functions.skipped_operand)
            || self.functions.selections.unselected
            || self.in_reference_context(|kind| {
                matches!(kind, ReferenceContextKind::ConstantQuery { .. })
            })
    }

    /// Whether Clang reports a warning about what runs (`DiagRuntimeBehavior`)
    /// in the expression being analyzed whether or not its control-flow
    /// graph reaches it: in a `__builtin_constant_p` operand, an association
    /// of a `_Generic` or an operand of `__builtin_choose_expr`, which its
    /// graph does not hold.
    pub(super) fn clang_reports_unreached(&self) -> bool {
        self.functions.generic_selections != 0
            || self.functions.selections.dropped
            || self.functions.selections.unselected
            || self.in_reference_context(|kind| {
                matches!(kind, ReferenceContextKind::ConstantQuery { .. })
            })
    }

    /// The innermost `sizeof` expression around the expression being
    /// analyzed, which code that is reached reaches too.
    pub(super) fn innermost_sizeof(&self) -> Option<&'tu Expression<'tu>> {
        self.functions
            .sizeof
            .map(|index| self.functions.sizeof_contexts[index].expression)
    }

    /// Whether code in sizeof context `sizeof` and reference context
    /// `context`, all analyzed, runs, by the rule of the compiler the
    /// identity follows: GCC's, that `sizeof` evaluates an operand of
    /// variable-length array type and `typeof` one of variably modified
    /// type ([`Self::context_evaluated`]), or, under Clang's rules, the
    /// same but for a type name, which Clang analyzes as unevaluated
    /// whatever its type (only an expression operand becomes potentially
    /// evaluated, `Sema::TransformToPotentiallyEvaluated`).
    /// C99: §6.5.3.4p2, p. 80; PDF p. 92.
    pub(super) fn operand_evaluated(
        &self,
        sizeof: Option<usize>,
        context: Option<usize>,
        clang: bool,
    ) -> bool {
        if !self.context_evaluated(sizeof, context) {
            return false;
        }
        if !clang {
            return true;
        }
        let mut sizeof = sizeof;
        while let Some(index) = sizeof {
            let size = self.functions.sizeof_contexts[index];
            if matches!(size.expression.kind, ExpressionType::SizeofType(_)) {
                return false;
            }
            sizeof = size.parent;
        }
        let mut context = context;
        while let Some(index) = context {
            let reference = self.functions.reference_contexts[index];
            if let ReferenceContextKind::Typeof(super::ExtendedType::Typeof {
                operand: super::SyntaxOperand::Type(_),
                ..
            }) = reference.kind
            {
                return false;
            }
            context = reference.parent;
        }
        true
    }

    /// Whether the expression being analyzed is an operand the program does
    /// not evaluate: of `sizeof`, `typeof` or `_Alignof`, of a `_Generic`, or
    /// of a `&&`, `||` or `?:` that a constant decides. GCC calls this
    /// `c_inhibit_evaluation_warnings`, and Clang's warnings about what runs
    /// stay out of it too.
    /// C99: §6.5.3.4p2, p. 80; PDF p. 92; §6.5.13p4, p. 89; PDF p. 101;
    /// §6.5.14p4, p. 89; PDF p. 101; §6.5.15p4, p. 90; PDF p. 102.
    pub(super) fn evaluation_inhibited(&self) -> bool {
        self.functions.skipped_operand || self.unevaluated_context(true)
    }

    /// [`Self::evaluation_inhibited`] for a warning that follows the
    /// association a `_Generic` selects, and that both compilers give in a
    /// `__builtin_constant_p` operand, which they fold: GCC warns in the
    /// matching and the `default` association, silencing the others as
    /// `sizeof` does ([`Self::unmatched_association`]), and Clang's
    /// control-flow graph reaches only the selected one
    /// ([`super::reachability`]).
    /// C11: §6.5.1.1p3, p. 79; PDF p. 97.
    pub(super) fn selected_evaluation_inhibited(&self) -> bool {
        let skipped = if self.functions.generic_selections == 0 {
            self.functions.skipped_operand
        } else {
            self.inhibited_evaluations != 0
        };
        skipped || self.unevaluated_context(false)
    }

    /// Whether the expression being analyzed is in an association of a
    /// `_Generic` or the operand a `__builtin_choose_expr` does not select,
    /// and in no operand the program does not evaluate: Clang queues its
    /// warnings about what runs there, and takes one in an operand its
    /// control-flow graph drops for reachable ([`super::reachability`]).
    /// C11: §6.5.1.1p3, p. 79; PDF p. 97. GNU extension: GCC manual, "Other
    /// Builtins".
    pub(super) fn in_selection_operand(&self) -> bool {
        (self.functions.generic_selections != 0 || self.functions.selections.dropped)
            && self.inhibited_evaluations == 0
            && !self.unevaluated_context(false)
    }

    /// Whether the expression being analyzed is in an operand of `sizeof`,
    /// `typeof` or `_Alignof`, a `_Generic`'s controlling operand, an
    /// operand a constant condition leaves unevaluated, or, with
    /// `constant_queries`, a `__builtin_constant_p` operand.
    fn unevaluated_context(&self, constant_queries: bool) -> bool {
        if self.functions.sizeof.is_some() {
            return true;
        }
        let mut next = self.functions.reference_context;
        while let Some(index) = next {
            let context = self.functions.reference_contexts[index];
            if match context.kind {
                | ReferenceContextKind::Typeof(_)
                | ReferenceContextKind::Unevaluated
                | ReferenceContextKind::ConditionalArm { .. } => true,
                | ReferenceContextKind::ConstantQuery { .. } => constant_queries,
                | _ => false,
            } {
                return true;
            }
            next = context.parent;
        }
        false
    }

    /// Whether the expression being analyzed is an operand of `sizeof`,
    /// `typeof` or `_Alignof`, which Clang does not analyze at all.
    /// C99: §6.5.3.4p2, p. 80; PDF p. 92.
    pub(super) fn unevaluated_operand(&self) -> bool {
        self.functions.sizeof.is_some()
            || self.in_reference_context(|kind| {
                matches!(
                    kind,
                    ReferenceContextKind::Typeof(_) | ReferenceContextKind::Unevaluated
                )
            })
    }

    /// Whether the expression being analyzed is an operand of a `_Generic`, or
    /// of a `&&`, `||` or `?:` that a constant decides: Clang analyzes it,
    /// but drops its warnings about what runs.
    /// C99: §6.5.13p4, p. 89; PDF p. 101; §6.5.14p4, p. 89; PDF p. 101;
    /// §6.5.15p4, p. 90; PDF p. 102.
    pub(super) fn skipped_operand(&self) -> bool {
        self.functions.skipped_operand
            || self.in_reference_context(|kind| {
                matches!(kind, ReferenceContextKind::ConditionalArm { .. })
            })
    }

    /// The bindings named so far outside an unevaluated operand (`sizeof`,
    /// `typeof` and the other unevaluated contexts), which Clang marks
    /// used, with the function whose body names each, if a function's does.
    pub(super) fn evaluated_uses(&self) -> impl Iterator<Item = (usize, Option<usize>)> + '_ {
        self.functions.uses.iter().filter_map(|usage| {
            if usage.sizeof.is_some() || usage.unevaluated {
                return None;
            }
            let owner = match usage.owner {
                | Some(ReferenceOwner::Function(syntax)) => self.definition_binding(syntax),
                | _ => None,
            };
            let mut next = usage.reference_context;
            while let Some(index) = next {
                let context = self.functions.reference_contexts[index];
                if matches!(
                    context.kind,
                    ReferenceContextKind::Typeof(_) | ReferenceContextKind::Unevaluated
                ) {
                    return None;
                }
                next = context.parent;
            }
            Some((usage.binding, owner))
        })
    }

    /// The binding of the function definition whose syntax is at address
    /// `syntax`: the one being analyzed, or one analyzed before.
    fn definition_binding(&self, syntax: usize) -> Option<usize> {
        let at = |function: &FunctionDefinition<'_>| std::ptr::from_ref(function).addr() == syntax;
        if let Some(current) = self.functions.current
            && at(current.syntax)
        {
            return current.binding;
        }
        self.function_records
            .iter()
            .find(|record| at(record.syntax))
            .and_then(|record| record.binding)
    }

    fn in_reference_context(&self, test: impl Fn(ReferenceContextKind<'tu>) -> bool) -> bool {
        let mut next = self.functions.reference_context;
        while let Some(index) = next {
            let context = self.functions.reference_contexts[index];
            if test(context.kind) {
                return true;
            }
            next = context.parent;
        }
        false
    }

    /// The skipped state of the code being analyzed, which an operand or
    /// arm starts from.
    pub(super) fn skipped_state(&self) -> Skipped {
        Skipped {
            dead:      self.functions.dead,
            unvisited: self.functions.unvisited,
        }
    }

    /// Loop code generation folds arithmetic truth, including floating
    /// constants, before deciding whether to create a condition exit.
    /// C99: §6.8.5p4, p. 135; PDF p. 147.
    fn generated_condition(&self, condition: &'tu Expression<'tu>) -> Option<bool> {
        let info = self.expression_info(condition);
        // Function code computes a runtime constant query itself, which IR
        // emission does not fold for a discarded comma. A query answered
        // late is an instruction too when the optimizer runs, and in Clang
        // (`llvm.is.constant`) at every level: the loop keeps its exit.
        (info.constant == super::ConstantClass::Arithmetic
            && !info.runtime_query
            && !info.late_query)
            .then(|| Self::constant_truth(info))
            .flatten()
    }

    /// Records a use of `__builtin_va_arg_pack ()` or its length in the
    /// current function, which marks the function
    /// ([`FunctionRecord::va_arg_pack`]) at the end of the unit if the use
    /// is evaluated: an operand of `sizeof` or an unselected generic
    /// association needs no argument. GNU extension: GCC manual,
    /// "Constructing Calls"; C99: §6.5.3.4p2, p. 80; PDF p. 92.
    pub(super) fn argument_pack_use(&mut self) {
        if let Some(function) = self.functions.current {
            self.functions.argument_pack_uses.push(ArgumentPackUse {
                function:          function.id,
                sizeof:            self.functions.sizeof,
                reference_context: self.functions.reference_context,
            });
        }
    }

    /// Records a use of `&&label` in the current evaluation contexts, which
    /// marks the label (`LabelFacts::evaluated`) at the end of the unit if
    /// the use is evaluated: an operand of `sizeof` with a constant
    /// result computes no address. GNU extension: GCC manual, "Labels as
    /// Values"; C99: §6.5.3.4p2, p. 80; PDF p. 92.
    pub(super) fn label_address_use(&mut self, label: LabelId) {
        self.functions.label_address_uses.push(LabelAddressUse {
            label,
            sizeof: self.functions.sizeof,
            reference_context: self.functions.reference_context,
        });
    }

    /// A generated `break` gives its innermost switch or loop an exit edge.
    /// A nested target's break cannot make an enclosing infinite loop exit.
    /// C99: §6.8.6.3p2, p. 138; PDF p. 150.
    pub(super) fn generated_break(&mut self) {
        if let Some(&(target, _)) = self.control.targets.last() {
            self.generated_break_to(target);
        }
    }

    /// A generated `break` of `target`, which a C2y named `break` names.
    /// C2y (N3355): §6.8.7.4.
    pub(super) fn generated_break_to(&mut self, target: StatementId) {
        if !self.functions.dead {
            self.functions.generated_breaks.push(GeneratedBreak {
                target,
                sizeof: self.functions.sizeof,
                reference_context: self.functions.reference_context,
            });
        }
    }

    fn has_generated_break(&self, target: StatementId) -> bool {
        self.functions.generated_breaks.iter().any(|jump| {
            jump.target == target && self.context_evaluated(jump.sizeof, jump.reference_context)
        })
    }

    /// Whether code in sizeof context `sizeof` and reference context
    /// `context`, both analyzed, is evaluated: neither they nor any context
    /// around them leaves its operand unevaluated. A `__builtin_constant_p`
    /// operand counts only when its deferred emission decision says Clang
    /// generates it, for references, definitions and joins alike.
    pub(super) fn context_evaluated(&self, sizeof: Option<usize>, context: Option<usize>) -> bool {
        let mut sizeof = sizeof;
        while let Some(index) = sizeof {
            if self.sizeof_unevaluated(index) {
                return false;
            }
            sizeof = self.functions.sizeof_contexts[index].parent;
        }
        let mut context = context;
        while let Some(index) = context {
            if self.reference_context_unevaluated(index) {
                return false;
            }
            context = self.functions.reference_contexts[index].parent;
        }
        true
    }

    /// Whether sizeof context `index` leaves its operand unevaluated: its
    /// result is constant, unless the operand has a VM type.
    /// C99: §6.5.3.4p2, p. 80; PDF p. 92.
    fn sizeof_unevaluated(&self, index: usize) -> bool {
        let info = self.expression_info(self.functions.sizeof_contexts[index].expression);
        info.ice || self.types.unanalyzed(info.ty)
    }

    /// Whether reference context `index` leaves its operand unevaluated:
    /// alignof always does, GNU typeof unless its type is VM.
    fn reference_context_unevaluated(&self, index: usize) -> bool {
        self.reference_context_unevaluated_for_owner(index, None)
    }

    /// Query operands use one decision made after typing. GNU extension:
    /// Clang's `__builtin_constant_p` and statement expressions.
    fn reference_context_unevaluated_for_owner(
        &self,
        index: usize,
        _owner: Option<ReferenceOwner>,
    ) -> bool {
        match self.functions.reference_contexts[index].kind {
            | ReferenceContextKind::ConstantQuery { emitted } => !emitted,
            | ReferenceContextKind::ConditionalArm { owner } =>
                self.folded_conditional_emission(owner),
            | ReferenceContextKind::RequiredLocalsOnly { .. }
            | ReferenceContextKind::InitializerValue { .. } => false,
            | ReferenceContextKind::Unevaluated => true,
            | ReferenceContextKind::Typeof(syntax) => self
                .typeof_sites
                .get(&std::ptr::from_ref(syntax).addr())
                .is_none_or(|site| !self.types.variably_modified(site.ty)),
        }
    }

    fn reference_chain_unevaluated(&self, mut index: usize, owner: Option<ReferenceOwner>) -> bool {
        loop {
            if self.reference_context_unevaluated_for_owner(index, owner) {
                return true;
            }
            let Some(parent) = self.functions.reference_contexts[index].parent else {
                return false;
            };
            index = parent;
        }
    }

    /// Whether a reference made so far to `entity` is evaluated, as
    /// Clang's `isUsed` records it; an operand still being analyzed counts
    /// as unevaluated. C99: §6.5.3.4p2, p. 80; PDF p. 92.
    pub(super) fn evaluated_reference(&mut self, entity: super::facts::EntityId) -> bool {
        for i in 0..self.functions.uses.len() {
            let usage = self.functions.uses[i];
            if usage.dll_import.is_none() || self.entity_of(usage.binding) != entity {
                continue;
            }
            let mut sizeof = usage.sizeof;
            let mut evaluated = true;
            while let Some(index) = sizeof {
                evaluated &= !self.sizeof_unevaluated(index);
                sizeof = self.functions.sizeof_contexts[index].parent;
            }
            let mut context = usage.reference_context;
            while let Some(index) = context {
                evaluated &= !self.reference_context_unevaluated_for_owner(index, usage.owner);
                context = self.functions.reference_contexts[index].parent;
            }
            if evaluated {
                return true;
            }
        }
        false
    }

    /// Records, for each entity, whether the unit's last evaluated
    /// reference in emitted code named an imported declaration. Code
    /// generation skips dead code ([`State::dead`]) and bodies it does not
    /// emit: a C99 inline-only (unless weak or `always_inline`) or imported
    /// body, and an internal or
    /// Microsoft discardable inline body that neither GNU `used` nor a
    /// reference from emitted code keeps, as Clang defers such definitions
    /// until their first use. An entity with no such reference, which
    /// Clang never references, stays imported when any evaluated reference
    /// in a body lowering emits named an import, dead or not: lowering
    /// still emits some code Clang skips, after a call that does not return
    /// and in a folded switch's unselected statements, and such a reference
    /// must name the import it was written with to link. Lowering emits a
    /// deferred body that any reference reaches.
    pub(super) fn finish_dll_references(&mut self, symbols: &super::facts::SymbolFacts<'tu>) {
        let evaluated = self.functions.evaluated_imports;
        let mut kinds = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        for i in 0..self.definitions.len() {
            let definition = self.definitions[i];
            let entity = self.entity_of(definition.binding);
            _ = kinds.insert(entity, definition.kind);
        }
        let mut emitted = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        let mut lowered = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        for binding in symbols
            .aliases
            .iter()
            .flat_map(|alias| [alias.binding, alias.target])
            .chain(symbols.init_functions.iter().map(|init| init.binding))
        {
            let entity = self.entity_of(binding);
            _ = emitted.insert(entity, ());
            _ = lowered.insert(entity, ());
        }
        for (reached, live_only) in [(&mut emitted, true), (&mut lowered, false)] {
            let mut changed = true;
            while changed {
                changed = false;
                for &(owner, binding, _, dead) in evaluated {
                    if !(dead && live_only) && self.owner_emitted(owner, &kinds, &*reached, symbols)
                    {
                        let entity = self.entity_of(binding);
                        changed |= reached.insert(entity, ()).is_none();
                    }
                }
            }
        }
        // Any reference lowering emits decides when none in emitted code
        // does, an import over a plain one.
        for &(owner, binding, import, _) in evaluated {
            if self.owner_emitted(owner, &kinds, &lowered, symbols) {
                self.dll_lowered(binding, import);
            }
        }
        for &(owner, binding, import, dead) in evaluated {
            if !dead && self.owner_emitted(owner, &kinds, &emitted, symbols) {
                self.dll_referenced(binding, import);
            }
        }
    }

    /// Whether the body or initializer `owner` is emitted: see
    /// [`Self::finish_dll_references`].
    fn owner_emitted(
        &mut self,
        owner: Option<usize>,
        kinds: &ArenaMap<'_, super::facts::EntityId, DefinitionKind>,
        emitted: &ArenaMap<'_, super::facts::EntityId, ()>,
        symbols: &super::facts::SymbolFacts<'tu>,
    ) -> bool {
        let Some(owner) = owner else { return true };
        let entity = self.entity_of(owner);
        let deferred = match kinds.get(&entity) {
            // Clang emits a weak inline definition, and an `always_inline`
            // one as `available_externally`, once referenced, so their
            // references count; it emits other inline-only bodies only
            // when optimizing, which this unit's facts do not depend on.
            | Some(DefinitionKind::Inline)
                if symbols.entity(entity).is_some_and(|attributes| {
                    attributes.weak || attributes.inlining == super::Inlining::Always
                }) =>
                true,
            | Some(DefinitionKind::Inline) => return false,
            | Some(DefinitionKind::DiscardableFunction) => true,
            | _ => self.bindings[owner].linkage == Linkage::Internal,
        };
        !deferred || emitted.contains_key(&entity) || self.retained_by_used(entity)
    }

    /// Constant sizeof operands do not require an internal definition.
    /// C99: §6.9p3, p. 140; PDF p. 152.
    pub(super) fn enter_sizeof(&mut self, expression: &'tu Expression<'tu>) {
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreSizeof(
                self.functions.sizeof,
            )));
        let index = self.functions.sizeof_contexts.len();
        self.functions.sizeof_contexts.push(SizeofContext {
            expression,
            parent: self.functions.sizeof,
        });
        self.functions.sizeof = Some(index);
    }

    /// Retains evaluation contexts for emission and internal-definition use
    /// tracking. GNU typeof executes an expression only for VM types;
    /// alignof never evaluates its operand. C99: §6.7.5.2p5, p. 117;
    /// PDF p. 129 (VM types); GCC manual, "Typeof".
    pub(super) fn enter_reference_context(
        &mut self,
        syntax: Option<&'tu super::ExtendedType<'tu>>,
    ) {
        self.enter_reference_context_kind(syntax.map_or(
            ReferenceContextKind::Unevaluated,
            ReferenceContextKind::Typeof,
        ));
    }

    /// A later initializer can overwrite this whole value. Its required
    /// closure stays emitted while optional storage follows the final plan.
    /// C99: §6.7.8p19, p. 127; PDF p. 139; emission follows Clang.
    pub(super) fn initializer_value_context(&mut self, expression: &'tu Expression<'tu>) {
        if self.functions.initializer.is_some_and(|b| {
            self.bindings[b].duration == Duration::Automatic && self.aggregate(self.bindings[b].ty)
        }) {
            self.enter_reference_context_kind(ReferenceContextKind::InitializerValue {
                expression,
            });
        }
    }

    /// Wrap the already queued child in a retention-only context when a
    /// pure constant condition needs an unmodeled fold. References, insertion
    /// state and required/used roots remain unchanged. A conditional's result
    /// type and whole initializer decide later whether its visitor could
    /// omit an arm.
    /// C99: §6.6p10, p. 96; PDF p. 108; best-effort retention follows Clang.
    pub(super) fn limit_optional_locals_for_next(
        &mut self,
        condition: &'tu Expression<'tu>,
        scalar_owner: Option<&'tu Expression<'tu>>,
    ) {
        if self.folded_condition(condition).is_none()
            && self.potential_constant_condition(condition)
        {
            let child = self
                .work
                .pop()
                .expect("retention context has a queued child");
            if let Some(owner) = scalar_owner {
                self.record_aggregate_initializer_arm(owner);
            }
            self.enter_reference_context_kind(ReferenceContextKind::RequiredLocalsOnly {
                scalar_owner,
            });
            self.work.push(child);
        }
    }

    fn enter_reference_context_kind(&mut self, kind: ReferenceContextKind<'tu>) {
        self.work
            .push(Work::FunctionWork(FunctionWork::RestoreReferenceContext(
                self.functions.reference_context,
            )));
        let index = self.functions.reference_contexts.len();
        self.functions.reference_contexts.push(ReferenceContext {
            kind,
            parent: self.functions.reference_context,
        });
        self.functions.reference_context = Some(index);
    }

    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125, unless the target's ABI
    /// emits inline functions as external definitions or the function is
    /// exported, which makes a MinGW inline body an external `weak_odr`
    /// one, as `external_function_kind` keeps it.
    pub(super) fn is_inline_definition(&mut self, binding: usize) -> bool {
        self.context.configuration.target().c99_inline_definitions()
            && self.inline_only_declarations(binding)
            && self.dll_storage(binding) != Some(super::DllStorage::Export)
    }

    /// Whether Clang's code generation emits definition `f` of `binding`
    /// where it appears rather than after the unit: a retained definition,
    /// or a non-discardable external definition by the declarations seen
    /// so far (`CodeGenModule::EmitGlobal`, `MustBeEmitted`).
    /// C99: §6.7.4 paragraph 6, pp. 112-113; PDF pp. 124-125.
    pub(super) fn emitted_where_defined(
        &mut self,
        binding: usize,
        _f: &FunctionDefinition<'tu>,
    ) -> bool {
        let entity = self.entity_of(binding);
        self.retained_by_used(entity)
            || self.attributes.init_function(entity)
            || (self.bindings[binding].linkage == Linkage::External
                && self
                    .functions
                    .entities
                    .get(&self.function_identity(binding))
                    .is_some_and(|entity| self.body_external(entity)))
    }

    /// The functions, by identity, whose code `cl` generates: each external
    /// definition that is not a discardable inline one, and each function a
    /// generated function or any static object's initializer names, even in
    /// code no path reaches, but not under `sizeof`. Its code generator
    /// says nothing about the others, as a `static` or `inline` function
    /// nothing calls. Microsoft Learn: "inline, __inline, __forceinline".
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125; §6.9p3, p. 140;
    /// PDF p. 152.
    pub(super) fn cl_generated_functions<'a>(
        &mut self,
        arena: &'a Bump,
    ) -> ArenaMap<'a, StringCacheId, ()> {
        let mut generated = ArenaMap::with_hasher_in(FxBuildHasher, arena);
        let mut pending = ArenaVec::new_in(self.scratch);
        let mut roots = ArenaVec::new_in(self.scratch);
        roots.extend(self.functions.entities.values().map(|entity| entity.latest));
        for latest in roots {
            let data = self.bindings[latest];
            if data.kind != BindingKind::Function {
                continue;
            }
            let entity = self.entity_of(latest);
            let identity = self.function_identity(latest);
            let external = data.linkage == Linkage::External
                && self
                    .functions
                    .entities
                    .get(&identity)
                    .is_some_and(|entity| self.body_external(entity));
            if (external || self.retained_by_used(entity))
                && generated.insert(identity, ()).is_none()
            {
                pending.push(identity);
            }
        }
        // Each function's references, by the identity of the function that
        // makes them.
        let mut edges = ArenaVec::new_in(self.scratch);
        for reference in &self.references {
            let target = self.bindings[reference.binding];
            if target.kind != BindingKind::Function || target.linkage == Linkage::None {
                continue;
            }
            let target = self.function_identity(reference.binding);
            if self.bindings[reference.owner].kind == BindingKind::Function {
                edges.push((self.function_identity(reference.owner), target));
            } else if generated.insert(target, ()).is_none() {
                pending.push(target);
            }
        }
        edges.sort_unstable_by_key(|&(owner, _): &(StringCacheId, _)| owner.to_u32());
        while let Some(owner) = pending.pop() {
            let start = edges.partition_point(|&(from, _)| from.to_u32() < owner.to_u32());
            for &(from, target) in &edges[start..] {
                if from != owner {
                    break;
                }
                if generated.insert(target, ()).is_none() {
                    pending.push(target);
                }
            }
        }
        generated
    }

    /// Whether every file-scope declaration selects a C99 inline-only
    /// body, independently of the target's external-inline ABI rule.
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
    fn inline_only_declarations(&self, binding: usize) -> bool {
        self.functions
            .entities
            .get(&self.function_identity(binding))
            .is_some_and(|e| {
                !e.non_inline && !e.gnu_inline && !self.context.configuration.gnu89_inline()
            })
    }

    /// Clang permits replacing a GNU extern inline declaration.
    /// GNU extension: GCC manual, "Inline".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Inline.html>
    pub(super) fn gnu_function_redefinable(&self, name: StringCacheId) -> bool {
        self.functions
            .entities
            .get(&name)
            .is_some_and(|e| e.can_redefine)
    }

    /// Reads recognized entity attribute names for GNU inline semantics and
    /// Microsoft export retention. Names in arguments and unknown namespaces
    /// do not count. GNU/MSVC extensions under C99: §4p6, p. 7; PDF p. 19.
    /// <https://clang.llvm.org/docs/AttributeReference.html#gnu-inline>
    /// <https://learn.microsoft.com/en-us/cpp/cpp/dllexport-dllimport>
    fn has_function_attribute(
        &self,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
        name: &str,
    ) -> bool {
        // The catalog's namespace-aware reader also recognizes GNU-scoped
        // standard attributes and the Microsoft declspec spelling.
        let attribute_has = |attribute: &super::AttributeSpecifier<'tu>| {
            !attribute.recovered
                && super::attributes::known_names(attribute, self.context)
                    .any(|(_, attribute_name)| attribute_name == name)
        };
        let mut chain = spec.extensions;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(attribute) = item.kind
                && attribute_has(attribute)
            {
                return true;
            }
            chain = item.next;
        }
        declarator
            .kind
            .iter()
            .any(|direct| matches!(direct, DirectDeclarator::Attributes(a) if attribute_has(a)))
    }
}

/// The active function definition, result type and adjusted parameters.
/// C99: §6.9.1 paragraphs 2-7, pp. 141-142; PDF pp. 153-154.
#[derive(Clone, Copy)]
pub(super) struct FunctionContext<'tu> {
    pub(super) id:         usize,
    pub(super) syntax:     &'tu FunctionDefinition<'tu>,
    pub(super) binding:    Option<usize>,
    pub(super) result:     TypeId,
    pub(super) parameters: &'tu [Parameter<'tu>],
    /// The function scope, which holds the predefined names.
    pub(super) scope:      usize,
    /// The `__func__` object, shared by `__FUNCTION__` as Clang shares them.
    pub(super) name:       Option<usize>,
    /// The `__PRETTY_FUNCTION__` object, made at its first use.
    pub(super) pretty:     Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) enum FunctionWork<'tu> {
    /// A cast's resolved target selects the operand's value visitor.
    CastOperand(&'tu Expression<'tu>),
    Finish(
        Option<FunctionContext<'tu>>,
        usize,
        Option<usize>,
        Option<usize>,
        usize,
    ),
    /// Enter operand contexts after resolving a builtin's callee.
    CallArguments(&'tu Expression<'tu>, ArenaList<'tu, &'tu Expression<'tu>>),
    /// One deferred operand emission decision, shared by all contexts.
    ConstantQueryEnd {
        index:       usize,
        operand:     &'tu Expression<'tu>,
        static_data: bool,
    },
    BranchOperandEnd(&'tu Expression<'tu>, super::emission::Position),
    ScalarLogicalEnd(&'tu Expression<'tu>),
    ConditionReferences(&'tu Expression<'tu>, ConditionMark),
    RestoreSizeof(Option<usize>),
    RestoreReferenceContext(Option<usize>),
    /// Sets whether code generation skips the code that follows.
    RestoreDead(bool),
    /// Sets [`State::gcc_unfolded_read`] again after a nested function.
    RestoreGccUnfoldedRead(bool),
    /// Sets whether code generation visits the code that follows
    /// ([`State::unvisited`]).
    RestoreUnvisited(bool),
    /// Restores whether the code being analyzed is emitted into a block
    /// without predecessors ([`super::emission::State::orphan`]).
    RestoreOrphan(Option<usize>),
    /// Restores whole-statement/operand omission, including declarations.
    RestoreElided(bool),
    RestoreSkippedOperand(bool),
    /// Restores the selections around the code that follows
    /// ([`State::selections`]).
    RestoreSelections(Selections),
    /// Leaves a `_Generic`'s associations, restoring
    /// [`State::skipped_operand`].
    LeaveGeneric(bool),
    /// The left operand of a `&&` (`true`) or `||` (`false`) is analyzed.
    DecidedOperand(&'tu Expression<'tu>, bool),
    /// Restores which weak names apply to the code being analyzed
    /// ([`super::emission::State::weak_horizon`]).
    RestoreWeakHorizon(usize),
    /// Restores that state after operands code generation may not emit,
    /// unless they joined paths, which leaves a block with predecessors.
    RestoreUnjoinedOrphan(Option<usize>),
    /// Restores the skipped state around the innermost switch.
    RestoreSwitchDead(bool),
    /// After a switch: code generation resumes with the code around it,
    /// unless a folded switch's selected statements ended skipped.
    SwitchEnd(bool),
    /// Saves the skipped state at the end of an `if` statement's first arm.
    ThenEnd,
    /// Skips the code after an `if` statement when both arms end skipped.
    JoinArms(bool),
    /// Enters operand `arm` of a condition, taken when it is `live`, given
    /// whether the code around the condition is skipped and elided; an
    /// operand that holds a label is not skipped. A translation-time
    /// selection (`__builtin_choose_expr`) has no `arm`.
    DeadArm {
        condition:    &'tu Expression<'tu>,
        live:         bool,
        outer:        Skipped,
        outer_elided: bool,
        arm:          Option<&'tu Expression<'tu>>,
    },
    /// Defer conditional elision until its result type is known.
    ConditionalArm {
        owner:        &'tu Expression<'tu>,
        arm:          &'tu Expression<'tu>,
        live:         bool,
        outer:        Skipped,
        outer_elided: bool,
    },
    /// Restore insertion effects after typing an omitted conditional arm.
    ConditionalArmEnd(&'tu Expression<'tu>, &'tu Expression<'tu>, Option<usize>),
    /// The reference boundaries and insertion states of a conditional's
    /// arms, before its result type settles whether either is skipped.
    ConditionalMark(&'tu Expression<'tu>, usize, Skipped, bool),
    /// Enters an `if` statement's arm, as [`Self::DeadArm`] does, unless
    /// the arm holds a label, which keeps Clang from skipping it.
    DeadStatementArm {
        owner:        &'tu Statement<'tu>,
        condition:    &'tu Expression<'tu>,
        live:         bool,
        outer:        Skipped,
        outer_elided: bool,
        statement:    Option<&'tu Statement<'tu>>,
    },
    /// Clang omits an infinite loop's exit block unless a generated break
    /// targets it. The loop's body is emitted even for a false condition.
    LoopEnd(&'tu Statement<'tu>, bool),
    /// Records where the references of a generic selection's next operand
    /// begin or end ([`State::generic_marks`]).
    GenericMark(&'tu GenericSelection<'tu>),
    /// After an expression statement: Clang's code generation erases the
    /// block without predecessors that a call that does not return left,
    /// and skips what follows. `serial` numbers the statement; `value` is
    /// the skipped state and reference count before a statement
    /// expression's value statement ([`super::emission`]).
    ExpressionStatementEnd {
        expression: &'tu Expression<'tu>,
        serial:     usize,
        value:      Option<(bool, super::emission::Position)>,
    },
    /// After a statement expression, given the skipped state around it.
    StatementExpressionEnd(bool),
}

impl<'s> Analyzer<'_, '_, 's> {
    /// The bindings the uses since `mark` reference in code Clang emits as
    /// soon as it has read it: the initializer of an external object or of
    /// one `used` retains, and the body of the function being defined when
    /// `function_emitted` ([`Self::emitted_where_defined`]). Clang defers
    /// the rest to the end of the unit (`CodeGenModule::EmitGlobal`).
    pub(super) fn eagerly_emitted_uses(
        &mut self,
        mark: usize,
        function_emitted: bool,
    ) -> ArenaVec<'s, usize> {
        let mut uses = ArenaVec::new_in(self.scratch);
        for index in mark.min(self.functions.uses.len())..self.functions.uses.len() {
            let usage = self.functions.uses[index];
            if usage.dead || usage.unlowered || usage.sizeof.is_some() {
                continue;
            }
            let emitted = match usage.owner {
                | Some(ReferenceOwner::Function(_)) => function_emitted,
                // A function's static object's initializer goes with the
                // function.
                | Some(ReferenceOwner::Object(binding)) => {
                    let entity = self.entity_of(binding);
                    self.bindings[binding].linkage == Linkage::External
                        || self.retained_by_used(entity)
                        || function_emitted && self.bindings[binding].scope != 0
                },
                | None => false,
            };
            if emitted {
                uses.push(usage.binding);
            }
        }
        uses
    }
}

/// Definition and tentative-definition state for an identifier with linkage.
/// GNU extension: GCC manual, "Inline".
/// <https://gcc.gnu.org/onlinedocs/gcc/Inline.html>
/// C99: §6.9 paragraphs 3-5, p. 140; PDF p. 152.
/// C99: §6.9.2 paragraph 2, p. 143; PDF p. 155.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent declaration fact of the entity."
)]
pub(super) struct Entity {
    /// The first declaration, Clang's canonical one, where both compilers
    /// report an undefined internal function under the settings there.
    first:               Option<usize>,
    latest:              usize,
    definition:          Option<SourceVectors>,
    tentative:           Option<usize>,
    /// A tentative definition with internal linkage and an incomplete type
    /// that `__extension__` marked.
    extension_tentative: bool,
    non_inline:          bool,
    function_body:       Option<FunctionBody>,
    msvc_inline:         MsvcInlineState,
    /// Clang's canRedefineFunction: GNU extern inline declarations permit
    /// a later static declaration and a replacement function body.
    can_redefine:        bool,
    gnu_inline:          bool,
    /// A file-scope declaration says `inline` without `extern`, which
    /// makes a GNU extern inline body an external definition.
    gnu_plain_inline:    bool,
}

/// Source facts and the current emission decision for Microsoft inline
/// definitions. Inline inherits forward; explicit extern includes linked
/// block-scope declarations; `dllexport` applies only at or before the body
/// (`attributes/dll.rs`). `inline_body` says the body itself is inline.
/// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent source fact of the inline function."
)]
struct MsvcInlineState {
    inline_declared: bool,
    inline_body:     bool,
    explicit_extern: bool,
    dllexport:       bool,
    emission:        InlineEmission,
}

/// Whether an external Microsoft inline body is an emission root or waits
/// for a reachable reference. This is independent of C99 definition state.
/// Microsoft ABI extension under C99: §4p6, p. 7; PDF p. 19.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum InlineEmission {
    #[default]
    Required,
    Discardable,
}

/// GNU extern inline bodies may be replaced; ordinary definitions may not.
/// Extension: Clang's canRedefineFunction; C99: §6.9p5, p. 140; PDF p. 152.
#[derive(Clone, Copy)]
enum FunctionBody {
    Replaceable(SourceVectors),
    Unique(SourceVectors),
}

/// Whether code generation skips the code being analyzed, and whether it
/// does not even visit it ([`State::dead`], [`State::unvisited`]).
#[derive(Clone, Copy)]
pub(super) struct Skipped {
    pub(super) dead:      bool,
    pub(super) unvisited: bool,
}

#[derive(Clone, Copy)]
struct Use {
    reference_context: Option<usize>,
    owner:             Option<ReferenceOwner>,
    binding:           usize,
    name:              Identifier,
    initializer_value: Option<usize>,
    sizeof:            Option<usize>,
    /// Named in an unevaluated operand (`_Generic`'s controlling
    /// expression, `sizeof`, `typeof`).
    unevaluated:       bool,
    inline_function:   Option<usize>,
    /// Whether the reference named an imported declaration, for an entity
    /// with linkage.
    dll_import:        Option<bool>,
    /// Code generation skips the reference ([`State::dead`]).
    dead:              bool,
    unlowered:         bool,
}

/// Deferred evaluation contexts shared by local definitions and references.
/// C99: §6.5.3.4p2, p. 80; PDF p. 92.
#[derive(Clone, Copy)]
struct DefinitionContext {
    definition:        usize,
    sizeof:            Option<usize>,
    reference_context: Option<usize>,
}

/// The first reference of an inferred object's initializer and the owner
/// it was analyzed under ([`Analyzer::reference_mark`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct ReferenceMark {
    start: usize,
    owner: Option<ReferenceOwner>,
}

/// Owner and first reference before a foldable condition is analyzed.
#[derive(Clone, Copy)]
pub(super) struct ConditionMark {
    start: usize,
    owner: Option<ReferenceOwner>,
}

#[derive(Clone, Copy)]
struct ConditionUses {
    mark: ConditionMark,
    end:  usize,
}

/// Bounds around a generic operand, whose selection is known after typing.
/// C11: §6.5.1.1p3, p. 79; PDF p. 97.
#[derive(Clone, Copy)]
struct EmissionMark {
    references:  usize,
    definitions: usize,
    orphan:      Option<usize>,
    /// The number of held warnings ([`HeldWarning`]).
    held:        usize,
}

/// A warning in a generic selection being analyzed, reported once the
/// outermost selection is typed if it is in the associations selected: one
/// outside a function that Clang gives only in the selected operand
/// ([`Analyzer::warn_if_selected`]), and Clang's integer-to-floating warning
/// anywhere ([`Analyzer::check_int_float_constant`]).
/// C11: §6.5.1.1p3, p. 79; PDF p. 97.
#[derive(Clone, Copy)]
pub(super) struct HeldWarning {
    pub(super) group:      crate::configuration::DiagnosticGroup,
    pub(super) kind:       SemanticErrorKind,
    pub(super) site:       SourceVectors,
    pub(super) name:       Option<StringCacheId>,
    pub(super) highlights: [SourceVectors; 2],
}

/// The translation-time selections around the code being analyzed that
/// Clang's walk of a full expression (`AnalyzeImplicitConversions`) steps
/// through to the operand selected, inside the innermost statement
/// expression: its statements are full expressions of their own, which
/// Clang checks wherever the statement expression is.
/// C11: §6.5.1.1p3, p. 79; PDF p. 97. GNU extension: GCC manual, "Other
/// Builtins" and "Statement Exprs".
#[derive(Clone, Copy, Default)]
pub(super) struct Selections {
    /// The `_Generic` selections open where these begin.
    generics:              u32,
    /// The number of warnings held where these begin.
    held:                  usize,
    /// The code is in an operand a `__builtin_choose_expr` does not select.
    pub(super) unselected: bool,
    /// The code is in such an operand, or in a statement expression inside
    /// one ([`Analyzer::in_selection_operand`]).
    pub(super) dropped:    bool,
}

/// A break's evaluation context settles after an enclosing sizeof/typeof
/// operand is typed, just as a generated reference's context does.
/// C99: §6.5.3.4p2, p. 80; PDF p. 92.
#[derive(Clone, Copy)]
struct GeneratedBreak {
    target:            StatementId,
    sizeof:            Option<usize>,
    reference_context: Option<usize>,
}

/// Where an operand stands among the operands around it that the program
/// may not evaluate ([`Analyzer::operands_beyond_innermost_sizeof`]).
#[derive(Clone, Copy)]
pub(super) enum EnclosingOperands {
    /// In none of them.
    Evaluated,
    /// In one never evaluated: `_Alignof`, `_Generic`'s controlling operand.
    Unevaluated,
    /// In `sizeof` or `typeof` operands, evaluated or not by their types,
    /// which are known once they are analyzed.
    Pending {
        sizeof:  Option<usize>,
        context: Option<usize>,
    },
}

/// An immediate check in [`EnclosingOperands::Pending`] operands, which
/// reports `kind` at `source` if they are evaluated.
#[derive(Clone, Copy)]
pub(super) struct PendingImmediate {
    pub(super) kind:       SemanticErrorKind,
    pub(super) source:     SourceVectors,
    pub(super) highlights: [SourceVectors; 2],
    pub(super) sizeof:     Option<usize>,
    pub(super) context:    Option<usize>,
    pub(super) clang:      bool,
}

/// A use of a GNU argument pack builtin, by function record and evaluation
/// contexts ([`Analyzer::argument_pack_use`]).
#[derive(Clone, Copy)]
struct ArgumentPackUse {
    function:          usize,
    sizeof:            Option<usize>,
    reference_context: Option<usize>,
}

/// A use of `&&label`, by label and evaluation contexts
/// ([`Analyzer::label_address_use`]).
#[derive(Clone, Copy)]
struct LabelAddressUse {
    label:             LabelId,
    sizeof:            Option<usize>,
    reference_context: Option<usize>,
}

#[derive(Clone, Copy)]
struct SizeofContext<'tu> {
    expression: &'tu Expression<'tu>,
    parent:     Option<usize>,
}

#[derive(Clone, Copy)]
struct ReferenceContext<'tu> {
    kind:   ReferenceContextKind<'tu>,
    parent: Option<usize>,
}

#[derive(Clone, Copy)]
enum ReferenceContextKind<'tu> {
    Typeof(&'tu super::ExtendedType<'tu>),
    Unevaluated,
    /// A `__builtin_constant_p` operand's deferred emission decision. All
    /// consumers share it; its references remain C99 §6.9p3 uses either way.
    ConstantQuery {
        emitted: bool,
    },
    /// An unmodeled constant fold cannot safely add optional local roots.
    RequiredLocalsOnly {
        scalar_owner: Option<&'tu Expression<'tu>>,
    },
    /// Final overwrite coverage is known only once the initializer is planned.
    InitializerValue {
        expression: &'tu Expression<'tu>,
    },
    /// A folded-away conditional operand is omitted only for scalar results.
    ConditionalArm {
        owner: &'tu Expression<'tu>,
    },
}

/// Parameter type sites execute as part of the definition, before its binding
/// is installed. Resolve their syntactic owner to that binding at completion.
/// C99: §6.9.1p10, p. 142; PDF p. 154.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ReferenceOwner {
    Function(usize),
    Object(usize),
}

/// A static object whose declaration is checked against inline restrictions.
/// C99: §6.7.4 paragraph 3, p. 112; PDF p. 124.
#[derive(Clone, Copy)]
struct InlineObject {
    function: usize,
    /// The object's binding; none for a compound literal.
    binding:  Option<usize>,
    source:   SourceVectors,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "Insertion, visitation, elision and the enclosing switch are independent emission \
              facts."
)]
pub(super) struct State<'tu, 's> {
    pub(super) reference_context: Option<usize>,
    reference_contexts: ArenaVec<'s, ReferenceContext<'tu>>,
    pub(super) reference_function: Option<usize>,
    pub(super) initializer: Option<usize>,
    /// Root expression of the initializer value currently being analyzed.
    pub(super) initializer_value: Option<usize>,
    pub(super) current: Option<FunctionContext<'tu>>,
    next_function: usize,
    /// Definitions whose signature is being analyzed, before their bodies
    /// begin: a definition met then is inside a parameter declaration.
    pub(super) open_signatures: usize,
    old_names: ArenaMap<'s, (usize, StringCacheId), SourceVectors>,
    pub(super) old_types: ArenaMap<'s, (usize, StringCacheId), TypeId>,
    entities: ArenaMap<'s, StringCacheId, Entity>,
    previous: ArenaMap<'s, usize, SourceVectors>,
    uses: ArenaVec<'s, Use>,
    /// The file-scope declarations that made an inline body seen before
    /// them an external definition, in source order.
    pub(super) external_redeclarations: ArenaVec<'s, usize>,
    /// Evaluated DLL references retained until aliases and init roots resolve.
    evaluated_imports: &'s [(Option<usize>, usize, bool, bool)],
    sizeof_contexts: ArenaVec<'s, SizeofContext<'tu>>,
    pub(super) sizeof: Option<usize>,
    /// Code generation skips the code being analyzed, as Clang's does at
    /// `-O0`: the arm a constant condition does not take, the statements a
    /// folded switch does not select, and statements after a jump, a loop
    /// without an exit or an expression statement that ends in a call that
    /// does not return, until a label (`CodeGenFunction::EmitStmt`;
    /// [`super::emission`]).
    pub(super) dead: bool,
    /// Under GCC's rules without optimization, code generation's fold
    /// ([`Analyzer::folded_integer`]) has decided a condition of this
    /// function that reads an object, such as a `const` local, which GCC's
    /// own fold at `-O0` does not read: from there on, what `dead` and a
    /// skipped `?:` arm say about the code GCC discards no longer holds.
    pub(super) gcc_unfolded_read: bool,
    /// The operand being analyzed is not evaluated, though its enclosing code
    /// may be: the right operand of a `&&` or `||` that its left operand
    /// decides, or part of a `_Generic`.
    pub(super) skipped_operand: bool,
    /// The `_Generic` selections whose associations are being analyzed.
    pub(super) generic_selections: u32,
    /// The selections inside the innermost statement expression
    /// ([`Selections`]).
    pub(super) selections: Selections,
    /// A whole statement or operand is omitted, including its declarations:
    /// an untaken arm, an unselected switch region, or a non-simple statement
    /// without labels while `dead`. Simple declarations and compounds still
    /// get visited after jumps. Deferred unevaluated contexts are applied at
    /// completion too. C99: §6.8.4.1p2, pp. 133-134; PDF pp. 145-146;
    /// omission follows Clang's code-generation policy.
    pub(super) elided: bool,
    /// Code generation does not even visit the code being analyzed: a
    /// statement it skips whole after a jump, the arm or operand a folded
    /// condition skips, and what follows a folded switch's selected
    /// statements. Where it visits skipped code, it still emits the
    /// declarations of block-scope static objects (`EmitSimpleStmt`).
    pub(super) unvisited: bool,
    /// The skipped state around the innermost switch, which its case
    /// labels resume.
    pub(super) switch_dead: bool,
    /// A function definition with an identifier list is being declared, so
    /// its parameters' types are not known yet.
    pub(super) old_style_definition: bool,
    /// The emission model's state ([`super::emission`]).
    pub(super) emission: super::emission::State<'tu, 's>,
    /// The skipped state at the end of each enclosing `if` statement's
    /// first arm.
    arm_ends: ArenaVec<'s, bool>,
    /// Target and evaluation contexts of emitted breaks. Semantic jumps
    /// and references remain independent of this code-generation fact.
    generated_breaks: ArenaVec<'s, GeneratedBreak>,
    argument_pack_uses: ArenaVec<'s, ArgumentPackUse>,
    /// Immediate checks waiting until the operands around them are typed
    /// ([`Analyzer::operand_evaluated`]).
    pub(super) pending_immediates: ArenaVec<'s, PendingImmediate>,
    label_address_uses: ArenaVec<'s, LabelAddressUse>,
    inline_objects: ArenaVec<'s, InlineObject>,
    /// The `__func__` and `__PRETTY_FUNCTION__` objects of file scope.
    pub(super) outside: [Option<usize>; 2],
    /// For each generic selection being analyzed, by address, the number
    /// of references recorded at the start and end of its controlling
    /// operand and of each association's expression, with the emission
    /// model's block state at each boundary.
    generic_marks: ArenaMap<'s, usize, ArenaVec<'s, EmissionMark>>,
    /// Under GCC's identity, whether GCC optimizes each function an
    /// `optimize` attribute or pragma gives a level of its own, by function
    /// identity; any other function takes the command line's level.
    pub(super) gcc_levels: ArenaMap<'s, StringCacheId, bool>,
    /// The warnings held while a generic selection is analyzed.
    held_warnings: ArenaVec<'s, HeldWarning>,
    definition_contexts: ArenaVec<'s, DefinitionContext>,
    pub(super) optional_local_bindings: ArenaMap<'s, usize, ()>,
    condition_uses: ArenaMap<'s, usize, ConditionUses>,
    /// Owner-specific successor links for uses already condition-elided.
    condition_elisions: ArenaMap<'s, (Option<ReferenceOwner>, usize), usize>,
    #[cfg(test)]
    pub(super) condition_reference_steps: usize,
}

impl<'s> State<'_, 's> {
    pub(super) fn new(scratch: &'s Bump) -> Self {
        Self {
            reference_context: None,
            reference_contexts: ArenaVec::new_in(scratch),
            reference_function: None,
            initializer: None,
            initializer_value: None,
            current: None,
            next_function: 0,
            open_signatures: 0,
            old_names: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            old_types: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            entities: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            previous: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            uses: ArenaVec::new_in(scratch),
            external_redeclarations: ArenaVec::new_in(scratch),
            evaluated_imports: &[],
            sizeof_contexts: ArenaVec::new_in(scratch),
            sizeof: None,
            skipped_operand: false,
            generic_selections: 0,
            selections: Selections::default(),
            dead: false,
            gcc_unfolded_read: false,
            elided: false,
            unvisited: false,
            switch_dead: false,
            old_style_definition: false,
            emission: super::emission::State::new(scratch),
            arm_ends: ArenaVec::new_in(scratch),
            generated_breaks: ArenaVec::new_in(scratch),
            argument_pack_uses: ArenaVec::new_in(scratch),
            pending_immediates: ArenaVec::new_in(scratch),
            label_address_uses: ArenaVec::new_in(scratch),
            inline_objects: ArenaVec::new_in(scratch),
            outside: [None; 2],
            generic_marks: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            gcc_levels: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            held_warnings: ArenaVec::new_in(scratch),
            definition_contexts: ArenaVec::new_in(scratch),
            optional_local_bindings: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            condition_uses: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            condition_elisions: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            #[cfg(test)]
            condition_reference_steps: 0,
        }
    }

    /// How many uses of names were recorded so far, in the order written.
    pub(super) fn use_count(&self) -> usize {
        self.uses.len()
    }
}

/// Finds the first derivation outward from the identifier, including grouping.
/// A function typedef supplies no such derivation. Identity is the immutable
/// suffix node, not the source span of its containing declarator.
/// C99: §6.7.5p4-6, p. 115; PDF p. 127; §6.9.1p2, p. 141;
/// PDF p. 153.
pub(super) fn function_derivation<'tu>(
    declarator: Declarator<'tu>,
    scratch: &Bump,
) -> Option<&'tu DirectDeclarator<'tu>> {
    #[cfg_attr(
        target_pointer_width = "32",
        expect(
            variant_size_differences,
            reason = "A declarator is two slices; with 32-bit pointers a reference is small."
        )
    )]
    enum Step<'tu> {
        Declarator(Declarator<'tu>),
        Direct(&'tu DirectDeclarator<'tu>),
        Pointer,
    }
    let mut work = ArenaVec::new_in(scratch);
    work.push(Step::Declarator(declarator));
    while let Some(step) = work.pop() {
        match step {
            | Step::Declarator(d) => {
                if !d.pointer.levels.is_empty() {
                    work.push(Step::Pointer);
                }
                for direct in d.kind.as_slice().iter().rev() {
                    work.push(Step::Direct(direct));
                }
            },
            | Step::Direct(direct) => match direct {
                | DirectDeclarator::Parenthesized(p) => work.push(Step::Declarator(p.declarator)),
                | DirectDeclarator::Function { .. }
                | DirectDeclarator::KAndRStyleFunction { .. } => return Some(direct),
                | DirectDeclarator::Array { .. } => return None,
                | _ => {},
            },
            | Step::Pointer => return None,
        }
    }
    None
}

/// Whether the specifier extensions `chain` of a declaration or a member
/// declaration include `__extension__`.
pub(super) fn extension_marked(mut chain: Option<&SpecifierExtension<'_>>) -> bool {
    while let Some(item) = chain {
        if item.kind == SpecifierExtensionKind::ExtensionMarker {
            return true;
        }
        chain = item.next;
    }
    false
}
