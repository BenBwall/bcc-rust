//! Whether GCC applies a function declaration's `noreturn`, which depends on
//! the order GCC applies the declaration's attributes in and on the
//! attributes `noreturn` excludes, for the declarations whose every part
//! GCC 14's behaviour was measured for (the closed world below); every other
//! declaration keeps bcc's own rule (`noreturn.rs`) and gets no warning.
//!
//! GCC (`decl_attributes`, through `c_decl_attributes` in `c-decl.cc`)
//! applies a declaration's attributes one at a time and ignores one that
//! conflicts with one already applied to the declaration, or to the
//! declarations of the same function before it, with "ignoring attribute
//! 'X' because it conflicts with attribute 'Y'" (`-Wattributes`).
//! `noreturn` and `const`, `pure`, `returns_twice`, `malloc`, `alloc_size`,
//! `alloc_align` and `warn_unused_result` exclude each other, as `const`
//! and `pure` do, and each of those two and the allocation attributes (GCC
//! manual, "Common Function Attributes"). The order is not the source's:
//!
//! 1. the GNU list after the `*` nearest the function declarator, which GCC
//!    passes on to the declaration (`ATTR_FLAG_FUNCTION_NEXT`) but for the
//!    attributes that stay on the pointer type; a list after another `*`
//!    applies to that pointer type and to nothing here;
//! 2. GNU lists after the declarator;
//! 3. the lists among the declaration specifiers, a run of lists that no other
//!    token separates forming one group, later groups first and each in order
//!    (`declspecs_add_attrs` prepends a group), a leading standard list being a
//!    group of its own.
//!
//! An attribute GCC's handler rejects is not applied and excludes nothing:
//! `malloc`, `alloc_size` and `alloc_align` on a function that does not
//! return a pointer, `warn_unused_result` on one that returns `void`. A
//! leading standard `[[noreturn]]` is applied whatever came before, and
//! excludes what comes after; `_Noreturn` is no attribute.
//!
//! GCC checks a new attribute against the declaration's own attributes
//! (`DECL_ATTRIBUTES`), and against its type's only while it has none of its
//! own, then against the earlier declarations' own attributes, or their
//! type's while they have none, and their type's again
//! (`diag_attr_exclusions`). So `cold` before `warn_unused_result,
//! noreturn` lets `noreturn` apply, and a conflict with an earlier
//! declaration's type attribute is reported twice when that declaration
//! has no attribute of its own. Each warning names the conflicting
//! attributes in GCC's table order (alphabetical) and, after an earlier
//! declaration, points to its name ("previous declaration here"); it stands
//! at the first token of the line of the token after the declarator, under
//! the `#pragma GCC diagnostic` state in force there.
//!
//! The closed world: a function declaration whose storage class is none or
//! `extern`, not `inline`, whose type specifier is a basic type, whose
//! declarator is pointers, the name and a parameter list of the measured
//! parameter types (no parentheses or arrays), with GNU lists among the
//! specifiers, after a `*` and after the
//! declarator, and a leading standard list, whose attributes are the tracked
//! ones (`alloc_size` and `alloc_align` naming one integer parameter) or
//! the measured ones without arguments ([`OWN_ATTRIBUTES`],
//! [`OTHER_ATTRIBUTES`]), in the spellings the table measures. A function
//! takes GCC's rule only where every declaration of it in the unit lies in
//! the world, and the unit neither defines it (GCC learns more from a
//! body) nor binds its name outside file scope, in a block, a statement
//! expression, a nested function or a parameter list (GCC links block-scope
//! declarations its own way; the parser records every such binding,
//! [`DeclarationFacts`]), GCC does not declare it as a builtin
//! ([`super::gcc_builtins`]), no macro expansion produced its name or the
//! token after its declarator (GCC places its warning and note through the
//! expansion), no error was reported before the declaration's attributes
//! are applied (but for the conflicts this order made errors), no attribute
//! named `copy` was parsed in the unit (GCC applies a copy in an order of its
//! own: such a unit keeps bcc's rule throughout), and the unit has no
//! `#pragma GCC optimize`, `target` or their `push_options`, `pop_options`
//! and `reset_options` (GCC gives a function declared under one that
//! pragma's attribute before the written ones, after which its type's
//! attributes no longer conflict; `noipa` and `naked`, which imply further
//! attributes, are left out for the same reason). It takes
//! GCC's rule at its last declaration in the unit: GCC gives every call the
//! function's final attributes, a later declaration included, while bcc
//! decides a call where it reads it, so a declaration that another follows
//! keeps bcc's rule.
//!
//! `scripts/gcc_noreturn_order.py` measures all of this against GCC 14
//! (`tests/fixtures/semantic/gcc-noreturn-order.list`); its `outside.` cases
//! are shapes outside the world, where bcc must stay silent.
//! GNU extension: GCC manual, "Common Function Attributes", `noreturn`,
//! `const`, `pure`; "Attribute Syntax".

use super::super::super::{
    Analyzer,
    AttributeSpecifier,
    Scalar,
    ScopeKind,
    SpecifierExtension,
    SpecifierExtensionKind,
    TypeId,
    TypeKind,
    attributes::{
        WrittenAttribute,
        written_attributes,
    },
    errors::SemanticErrorKind,
};
use crate::{
    configuration::DiagnosticGroup,
    diagnostics::format_in,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            AttributePosition,
            AttributeSyntax,
            DeclarationFacts,
            ParsedTranslationUnit,
            declaration_syntax::{
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
                ParameterDeclaration,
                TypeQualifiers,
                TypeSpecifiers,
            },
            syntax::{
                ExternalDeclaration,
                StorageClass,
            },
        },
        pragma_target::TargetOperation,
        preprocessing::TokenType,
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
        },
        string_cache::StringCacheId,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Indexes the unit's declarations for GCC's order: where each name is
    /// last declared at file scope, which names a function definition
    /// defines, and which of them some declaration also binds outside file
    /// scope, as the parser recorded ([`DeclarationFacts`]). Only GCC's
    /// identity reads it, and only a unit that spells `noreturn` can differ
    /// from bcc's own rule, so any other unit costs nothing.
    ///
    /// A unit with an attribute named `copy` (GCC applies a copy in an order
    /// of its own, which the table does not measure), with braces in
    /// attribute arguments the parser kept unparsed (a declaration there
    /// passes no scope), or with an error before analysis keeps bcc's rule
    /// throughout.
    pub(in crate::translation_phases::semantic_analysis) fn record_gcc_order_names(
        &mut self,
        unit: &ParsedTranslationUnit<'tu>,
    ) {
        let facts = unit.declaration_facts();
        if !self.gcc_identity()
            || !["noreturn", "__noreturn__", "Noreturn", "_Noreturn"]
                .iter()
                .any(|name| self.context.string_cache.get_id_from_string(name).is_some())
            || facts.has_copy_attribute()
            || facts.has_unparsed_braces()

            // GCC gives every function declared while a `#pragma GCC
            // optimize` or `target` is in force that pragma's attribute
            // before the written ones, which changes the type attributes'
            // conflicts: a unit with such a pragma, or one that saves or
            // restores their state, keeps bcc's rule throughout.
            || self.context.target_pragmas.iter().any(|pragma| {
                matches!(
                    pragma.operation,
                    TargetOperation::Target(_)
                        | TargetOperation::Optimize(_)
                        | TargetOperation::PushOptions
                        | TargetOperation::PopOptions
                        | TargetOperation::ResetOptions
                )
            })
            || self.context.error_count() != 0
        {
            return;
        }
        let mut index = GccIndex {
            last:            ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
            defined:         ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
            conflict_errors: 0,
            system_names:    ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
            lines:           ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
        };
        for &root in unit.external_declarations() {
            match root {
                | ExternalDeclaration::Declaration(declaration)
                | ExternalDeclaration::RecoveredDeclaration(declaration) =>
                    for init in declaration.init_declarators.as_slice() {
                        index.declares(init.declarator, facts);
                    },
                | ExternalDeclaration::FunctionDefinition(definition)
                | ExternalDeclaration::RecoveredFunctionDefinition(definition) => {
                    index.declares(definition.declarator, facts);
                    if let Some(name) = definition.declarator.identifier() {
                        _ = index.defined.insert(name.name, ());
                    }
                },
                | _ => {},
            }
        }
        // A function `#pragma weak` names takes an attribute `weak` of its
        // own, which changes which type attributes GCC checks (the
        // `outside.weak_pragma` cases): it keeps bcc's rule.
        for &(_, name, _) in &self.context.weak_pragmas {
            _ = index.defined.insert(name, ());
        }
        for pragma in &self.context.weak_alias_pragmas {
            _ = index.defined.insert(pragma.name, ());
            _ = index.defined.insert(pragma.target, ());
        }
        self.functions.emission.gcc_index = Some(index);
    }

    /// Applies the attributes of a declaration of the function `binding`
    /// (specifiers `spec`, `declarator`) as GCC does after its earlier
    /// declaration `previous`, records what it applied, and reports the
    /// attributes it ignores for a conflict. Returns what the function's
    /// declarations so far give it and whether this is its last
    /// declaration, or `None` when the closed world does not hold the
    /// function.
    pub(super) fn gcc_function_attributes(
        &mut self,
        binding: usize,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
        previous: Option<usize>,
    ) -> Option<(Applied, bool)> {
        let index = self.functions.emission.gcc_index.as_ref()?;
        let name = declarator.identifier()?;
        let last = index.last.get(&name.name).copied()
            == Some((
                name.source_vectors.arena_tag(),
                name.source_vectors.start_index(),
            ));
        // A function the unit defines (GCC learns from its body), declares
        // at block scope (GCC links block-scope declarations its own way),
        // or GCC declares itself as a builtin (with attributes no
        // declaration shows), and any declaration in a unit with an error.
        // A name or a warning place that a macro expansion produced: GCC
        // places its warning and its note through the expansion, which the
        // table does not measure.
        let expanded = self
            .context
            .produced_by_macro_expansion(name.source_vectors)
            || self
                .context
                .produced_by_macro_expansion(self.warning_anchor(declarator))
            // A line a `#line` or line marker renames, with a tab or a
            // character outside ASCII before the name or the warning: GCC
            // counts its columns from the file the presumed name finds.
            || self.context.presumed_columns_unknown(name.source_vectors)
            // Where GCC ignored a line marker for its nesting, staying in a
            // file (a system header, say) bcc has left.
            || self.context.after_misnested_marker(name.source_vectors)
            || self
                .context
                .after_misnested_marker(self.warning_anchor(declarator))
            || self
                .context
                .presumed_columns_unknown(self.warning_anchor(declarator));
        // An error before, not counting the conflicts this order reported as
        // errors itself (`-Werror=attributes`): GCC goes on after those.
        let defined = index.defined.contains_key(&name.name)
            || expanded
            || self.semantic_errors != index.conflict_errors
            || super::gcc_builtins::GCC_BUILTINS
                .binary_search(&self.context.string_cache.at(name.name))
                .is_ok();
        let earlier = match previous {
            | None => None,
            | Some(previous) => match self.functions.emission.gcc_applied.get(&previous) {
                | Some(&GccEntity::Inside(applied)) => Some(applied),
                | _ => {
                    _ = self
                        .functions
                        .emission
                        .gcc_applied
                        .insert(binding, GccEntity::Outside);
                    return None;
                },
            },
        };
        let steps = (!defined)
            .then(|| self.gcc_steps(binding, spec, declarator))
            .flatten()
            .filter(|steps| {
                (previous.is_none() && last)
                    || !steps
                        .iter()
                        .any(|step| matches!(step, Step::Staying | Step::Other { own: false }))
            });
        let Some(steps) = steps else {
            _ = self
                .functions
                .emission
                .gcc_applied
                .insert(binding, GccEntity::Outside);
            return None;
        };
        let result = self.result_class(self.bindings[binding].ty);
        let mut current = Applied {
            volatile: spec.function_specifiers.is_noreturn,
            ..Applied::default()
        };
        let mut conflicts: ArenaVec<'_, Conflict> = ArenaVec::new_in(self.scratch);
        for &step in &steps {
            current.apply(step, earlier, result, &mut conflicts);
        }
        if !conflicts.is_empty() {
            let before = self.semantic_errors;
            let note = index_note(self, name.name).or_else(|| {
                previous.map(|declaration| self.bindings[declaration].name.source_vectors)
            });
            self.report_conflicts(declarator, note, &conflicts);
            if let Some(index) = self.functions.emission.gcc_index.as_mut() {
                index.conflict_errors += self.semantic_errors - before;
            }
        }
        if self.context.spelled_in_system_header(name.source_vectors)
            && let Some(index) = self.functions.emission.gcc_index.as_mut()
        {
            _ = index.system_names.insert(name.name, name.source_vectors);
        }
        let merged = earlier.map_or(current, |earlier| earlier.merge(current));
        _ = self
            .functions
            .emission
            .gcc_applied
            .insert(binding, GccEntity::Inside(merged));
        Some((merged, last))
    }

    /// What a function of type `ty` returns, as GCC's handlers ask.
    fn result_class(&self, ty: TypeId) -> Result {
        let TypeKind::Function { result, .. } = self.types.nodes[self.types.non_atomic(ty).index]
        else {
            return Result::Other;
        };
        match self.types.nodes[self.types.non_atomic(result).index] {
            | TypeKind::Scalar(Scalar::Void) => Result::Void,
            | TypeKind::Pointer(_) => Result::Pointer,
            | _ => Result::Other,
        }
    }

    /// The attributes of a declaration of the function `binding` in the
    /// order GCC applies them (see the module documentation), or `None`
    /// when the closed world does not hold the declaration.
    fn gcc_steps(
        &self,
        binding: usize,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
    ) -> Option<ArenaVec<'s, Step>> {
        let block = self.scopes[self.bindings[binding].scope].kind != ScopeKind::File;
        // Measured: no storage class or `extern`, a `const` qualifier at
        // most, `_Noreturn` but not `inline`.
        if !matches!(spec.storage_class, None | Some(StorageClass::Extern))
            || spec.auto_with_storage_class
            || spec.implicit_int
            || spec.function_specifiers.is_inline
            || !(spec.type_qualifiers.is_empty() || spec.type_qualifiers == TypeQualifiers::CONST)
            || !basic_type(spec.type_specifiers)
        {
            return None;
        }
        // Pointers, the name, a parameter list and GNU lists after it.
        let mut kind = declarator.kind.iter();
        if !matches!(kind.next(), Some(DirectDeclarator::Identifier(_))) {
            return None;
        }
        // A parameter list the `param.` cases measured: basic types, with
        // `const`, `volatile` or `_Atomic`, and pointers to them, `const` or
        // `restrict`, without attributes, and `...`, `()` and `(void)`. GCC
        // places its warning elsewhere beside an `enum` parameter, for one.
        let Some(DirectDeclarator::Function { parameter_list, .. }) = kind.next() else {
            return None;
        };
        let plain = |parameter: &ParameterDeclaration<'_>| {
            let spec = parameter.declaration_specifiers;
            spec.extensions.is_none()
                && spec.storage_class.is_none()
                && !spec.implicit_int
                && (TypeQualifiers::CONST | TypeQualifiers::VOLATILE | TypeQualifiers::ATOMIC)
                    .contains(spec.type_qualifiers)
                && basic_type(spec.type_specifiers)
                && parameter.declarator.is_none_or(|declarator| {
                    declarator.pointer.levels.iter().all(|level| {
                        level.attributes.is_none()
                            && (TypeQualifiers::CONST | TypeQualifiers::RESTRICT)
                                .contains(level.qualifiers)
                    }) && declarator
                        .kind
                        .iter()
                        .all(|direct| matches!(direct, DirectDeclarator::Identifier(_)))
                })
        };
        if !parameter_list.iter().all(plain) {
            return None;
        }
        let mut postfix = ArenaVec::new_in(self.scratch);
        for direct in kind {
            let DirectDeclarator::Attributes(list) = *direct else {
                return None;
            };
            if list.syntax != AttributeSyntax::Gnu {
                return None;
            }
            postfix.push(list);
        }
        let TypeKind::Function { parameters, .. } =
            self.types.nodes[self.types.non_atomic(self.bindings[binding].ty).index]
        else {
            return None;
        };
        let levels = declarator.pointer.levels.as_slice();
        let mut passed: ArenaVec<'s, Step> = ArenaVec::new_in(self.scratch);
        for (number, level) in levels.iter().enumerate() {
            // Measured: a `const` qualifier at most after a `*`.
            if !(level.qualifiers.is_empty() || level.qualifiers == TypeQualifiers::CONST) {
                return None;
            }
            let lists = only_attributes(self.scratch, level.attributes)?;
            let place = if number + 1 == levels.len() {
                Place::Passed
            } else {
                Place::Inner
            };
            for list in lists {
                if block || list.syntax != AttributeSyntax::Gnu {
                    return None;
                }
                self.push_steps(&mut passed, list, place, parameters)?;
            }
        }
        let specifiers = only_attributes(self.scratch, spec.extensions)?;
        if block && !specifiers.is_empty() {
            return None;
        }
        let mut steps = passed;
        for &list in &postfix {
            let place = if block { Place::Block } else { Place::Own };
            self.push_steps(&mut steps, list, place, parameters)?;
        }
        let mut groups: ArenaVec<'_, (usize, usize)> = ArenaVec::new_in(self.scratch);
        for (index, list) in specifiers.iter().enumerate() {
            // A standard list leads the declaration.
            if list.syntax == AttributeSyntax::Standard
                && specifiers[..index]
                    .iter()
                    .any(|before| before.syntax != AttributeSyntax::Standard)
            {
                return None;
            }
            let joins = index > 0 && {
                let before = specifiers[index - 1];
                before.syntax == list.syntax && adjacent(before.source_vectors, list.source_vectors)
            };
            match groups.last_mut() {
                | Some(group) if joins => group.1 = index + 1,
                | _ => groups.push((index, index + 1)),
            }
        }
        for &(start, end) in groups.iter().rev() {
            for &list in &specifiers[start..end] {
                let place = if list.syntax == AttributeSyntax::Standard {
                    if list.position != AttributePosition::Entity {
                        return None;
                    }
                    Place::Leading
                } else {
                    Place::Specifier
                };
                self.push_steps(&mut steps, list, place, parameters)?;
            }
        }
        Some(steps)
    }

    /// Appends the steps of the attributes of `list`, written at `place`
    /// in a declaration of a function with `parameters`, or returns `None`
    /// when one of them lies outside the closed world.
    fn push_steps(
        &self,
        steps: &mut ArenaVec<'_, Step>,
        list: &'tu AttributeSpecifier<'tu>,
        place: Place,
        parameters: &[TypeId],
    ) -> Option<()> {
        if list.recovered || list.syntax == AttributeSyntax::Msvc {
            return None;
        }
        for attribute in written_attributes(list, self.context) {
            let step = self.attribute_step(list, attribute, place, parameters)?;
            // A list after a `*` before another `*` applies to that
            // pointer type, and so to nothing here.
            if place != Place::Inner {
                steps.push(step);
            }
        }
        Some(())
    }

    /// The step of `attribute`, written in `list` at `place` in a
    /// declaration of a function with `parameters`, or `None` when it lies
    /// outside the closed world. After the `*` nearest the declarator, GCC
    /// passes the tracked attributes on, and the declaration attributes
    /// but those that stay on the pointer type ([`STAYING_ATTRIBUTES`]).
    fn attribute_step(
        &self,
        list: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
        place: Place,
        parameters: &[TypeId],
    ) -> Option<Step> {
        let bare = attribute.arguments.is_none();
        // Only the spellings the table measures: `[[noreturn]]`, `[[gnu::x]]`
        // and GNU `x` or `__x__`.
        let spelled = |index: usize| {
            list.tokens
                .get(index)
                .map(|token| self.context.string_cache.at(token.contents))
        };
        let raw = spelled(attribute.index)?;
        match (list.syntax, attribute.namespace) {
            | (AttributeSyntax::Standard, None) =>
                return (raw == "noreturn" && bare).then_some(Step::StandardNoreturn),
            | (AttributeSyntax::Standard, Some("gnu")) => {
                // `gnu` before `::`, which may stand as two `:` tokens.
                let scope = match attribute.index.checked_sub(1).and_then(spelled) {
                    | Some("::") => attribute.index.checked_sub(2),
                    | Some(":") if attribute.index.checked_sub(2).and_then(spelled) == Some(":") =>
                        attribute.index.checked_sub(3),
                    | _ => None,
                };
                let namespace = scope.and_then(spelled);
                if namespace != Some("gnu") || raw != attribute.name {
                    return None;
                }
            },
            | (AttributeSyntax::Gnu, None) => {
                let reserved = raw
                    .strip_prefix("__")
                    .and_then(|raw| raw.strip_suffix("__"));
                if raw != attribute.name && reserved != Some(attribute.name) {
                    return None;
                }
            },
            | _ => return None,
        }
        if let Some(tracked) = Tracked::named(attribute.name) {
            let valid = match tracked {
                | Tracked::AllocSize | Tracked::AllocAlign =>
                    self.parameter_index(attribute, parameters),
                | _ => bare,
            };
            return valid.then_some(Step::Tracked(tracked));
        }
        // The other attributes were measured after the declarator and
        // after the `*` nearest it.
        match place {
            | Place::Own | Place::Passed => {},
            | Place::Specifier | Place::Leading | Place::Inner | Place::Block => return None,
        }
        if !bare {
            return None;
        }
        let own = OWN_ATTRIBUTES.contains(&attribute.name);
        if !own && !OTHER_ATTRIBUTES.contains(&attribute.name) {
            return None;
        }
        if place == Place::Passed && STAYING_ATTRIBUTES.contains(&attribute.name) {
            return Some(Step::Staying);
        }
        Some(Step::Other { own })
    }

    /// Whether `attribute` (`alloc_size` or `alloc_align`) names one
    /// integer parameter of `parameters`, from one, as GCC requires.
    fn parameter_index(&self, attribute: WrittenAttribute<'_>, parameters: &[TypeId]) -> bool {
        let Some(&[token]) = attribute.arguments else {
            return false;
        };
        if !matches!(token.kind, TokenType::Integer(_)) {
            return false;
        }
        let Some(number) = self
            .index_expression(&[token], &mut 0, 0)
            .and_then(|value| usize::try_from(value).ok())
        else {
            return false;
        };
        number
            .checked_sub(1)
            .and_then(|index| parameters.get(index))
            .is_some_and(|&parameter| {
                self.integer_type(parameter).is_some()
                    && !self.converts_as_bool(self.types.non_atomic(parameter))
            })
    }

    /// The token after `declarator`, on whose line GCC reports a conflict
    /// and whose `#pragma GCC diagnostic` state applies.
    fn warning_anchor(&self, declarator: Declarator<'tu>) -> SourceVectors {
        let last = Context::last_source_vector(declarator.source_vectors);
        self.context.following_token_vector(last).unwrap_or(last)
    }

    /// Reports the attributes GCC ignores for `conflicts`, at the line
    /// GCC gives (the module documentation), each with a note at `note`
    /// (the earlier declaration's name GCC names) if there is one, under the
    /// `#pragma GCC diagnostic` state in force at the token after the
    /// declarator, on that line.
    fn report_conflicts(
        &mut self,
        declarator: Declarator<'tu>,
        note: Option<SourceVectors>,
        conflicts: &[Conflict],
    ) {
        let after = self.warning_anchor(declarator);
        // The index keeps each line's first token; it is present wherever
        // this order reports.
        let mut lines = self.functions.emission.gcc_index.as_mut().map(|index| {
            std::mem::replace(
                &mut index.lines,
                ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
            )
        });
        let at = match lines.as_mut() {
            | Some(lines) => self.context.first_token_on_physical_line(after, lines),
            | None => self.context.first_token_on_line(after),
        };
        if let (Some(lines), Some(index)) = (lines, self.functions.emission.gcc_index.as_mut()) {
            index.lines = lines;
        }
        for &Conflict { ignored, kept } in conflicts {
            let text = format_in!(
                self.scratch,
                "ignoring attribute '{}' because it conflicts with attribute '{}'",
                ignored.name(),
                kept.name(),
            );
            let text = self.context.string_cache.intern(text);
            self.group_diagnostic_read_at(
                DiagnosticGroup::GccAttributes,
                SemanticErrorKind::GccAttributeConflict,
                at,
                Some(text),
                note,
                after,
            );
        }
    }
}

/// Where each name is last declared at file scope and which names a
/// function definition defines or a declaration outside file scope binds
/// ([`Analyzer::record_gcc_order_names`]).
pub(in crate::translation_phases::semantic_analysis) struct GccIndex<'s> {
    /// The arena tag and start of the last declarator name token of each
    /// name, or `(u32::MAX, u32::MAX)` for a name no declaration may count
    /// as the last of.
    last:            ArenaMap<'s, StringCacheId, (u32, u32)>,
    /// The names a file-scope function definition defines, or a declaration
    /// outside file scope binds: GCC learns more from a body, and links a
    /// block-scope declaration its own way.
    defined:         ArenaMap<'s, StringCacheId, ()>,
    /// The errors this order reported itself, a conflict under
    /// `-Werror=attributes`.
    conflict_errors: usize,
    /// The name of each function's latest declaration in a system header:
    /// GCC keeps that declaration's place for the merged one, so a later
    /// conflict's note points there rather than at the latest declaration.
    system_names:    ArenaMap<'s, StringCacheId, SourceVectors>,
    /// Each physical line's first token, where conflicts are reported
    /// (`Context::first_token_on_physical_line`).
    lines:           ArenaMap<'s, (u32, usize), (usize, usize, u32)>,
}

impl GccIndex<'_> {
    /// Records the name the file-scope `declarator` declares, and whether
    /// `facts` saw it bound outside file scope too.
    fn declares(&mut self, declarator: Declarator<'_>, facts: &DeclarationFacts) {
        let Some(name) = declarator.identifier() else {
            return;
        };
        if facts.declared_outside_file_scope(name.name) {
            _ = self.defined.insert(name.name, ());
        }
        let at = (
            name.source_vectors.arena_tag(),
            name.source_vectors.start_index(),
        );
        let entry = self.last.entry(name.name).or_insert(at);
        if at.0 != entry.0 {
            // Positions in different arenas do not compare: no declaration
            // of the name counts as its last.
            *entry = (u32::MAX, u32::MAX);
        } else if at.1 > entry.1 {
            *entry = at;
        }
    }
}

/// What GCC's order knows of a function's declarations so far: nothing, as
/// one lies outside the closed world, or what GCC applied.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum GccEntity {
    Outside,
    Inside(Applied),
}

/// Whether `specifiers` names a basic type the `result.` cases measured.
const fn basic_type(specifiers: TypeSpecifiers<'_>) -> bool {
    matches!(
        specifiers,
        TypeSpecifiers::Void
            | TypeSpecifiers::Char
            | TypeSpecifiers::SignedChar
            | TypeSpecifiers::UnsignedChar
            | TypeSpecifiers::Short
            | TypeSpecifiers::SignedShort
            | TypeSpecifiers::UnsignedShort
            | TypeSpecifiers::ShortInt
            | TypeSpecifiers::SignedShortInt
            | TypeSpecifiers::UnsignedShortInt
            | TypeSpecifiers::Int
            | TypeSpecifiers::SignedInt
            | TypeSpecifiers::UnsignedInt
            | TypeSpecifiers::Signed
            | TypeSpecifiers::Unsigned
            | TypeSpecifiers::Long
            | TypeSpecifiers::SignedLong
            | TypeSpecifiers::UnsignedLong
            | TypeSpecifiers::LongInt
            | TypeSpecifiers::SignedLongInt
            | TypeSpecifiers::UnsignedLongInt
            | TypeSpecifiers::LongLong
            | TypeSpecifiers::SignedLongLong
            | TypeSpecifiers::UnsignedLongLong
            | TypeSpecifiers::LongLongInt
            | TypeSpecifiers::SignedLongLongInt
            | TypeSpecifiers::UnsignedLongLongInt
            | TypeSpecifiers::Float
            | TypeSpecifiers::Double
            | TypeSpecifiers::LongDouble
            | TypeSpecifiers::Bool
    )
}

/// The attribute specifiers of the chain `chain`, in source order, or
/// `None` when it holds anything else.
fn only_attributes<'a, 'tu>(
    scratch: &'a crate::util::bump::Bump,
    chain: Option<&'tu SpecifierExtension<'tu>>,
) -> Option<ArenaVec<'a, &'tu AttributeSpecifier<'tu>>> {
    let mut lists = ArenaVec::new_in(scratch);
    let mut chain = chain;
    while let Some(item) = chain {
        let SpecifierExtensionKind::Attributes(list) = item.kind else {
            return None;
        };
        lists.push(list);
        chain = item.next;
    }
    lists.reverse();
    Some(lists)
}

/// Whether the parser tokens of `second` follow those of `first` with no
/// token between them.
fn adjacent(first: SourceVectors, second: SourceVectors) -> bool {
    first.length() > 0
        && second.length() > 0
        && first.arena_tag() == second.arena_tag()
        && first.start_index() + first.length() == second.start_index()
}

/// The declaration attributes GCC keeps on the pointer type after a `*`
/// (`pass.` cases).
const STAYING_ATTRIBUTES: &[&str] = &["cold", "hot", "unused"];

/// The attributes without arguments, other than the tracked ones, that GCC
/// 14 keeps among a function declaration's own attributes (`class.`
/// cases), each measured beside the type-kept attributes and `noreturn`
/// (`imply.` cases). `noipa` and `naked`, which GCC makes imply further
/// attributes before it applies the written ones, are not among them.
const OWN_ATTRIBUTES: &[&str] = &[
    "cold",
    "constructor",
    "destructor",
    "expected_throw",
    "externally_visible",
    "flatten",
    "hot",
    "leaf",
    "no_icf",
    "no_instrument_function",
    "no_profile_instrument_function",
    "no_reorder",
    "no_sanitize_address",
    "no_sanitize_undefined",
    "no_split_stack",
    "no_stack_limit",
    "no_stack_protector",
    "noclone",
    "noinline",
    "noplt",
    "nothrow",
    "retain",
    "simd",
    "stack_protect",
    "tainted_args",
    "unused",
    "used",
    "weak",
];

/// The attributes without arguments the `class.` cases measure GCC 14 to
/// keep on the function type or drop.
const OTHER_ATTRIBUTES: &[&str] = &[
    "artificial",
    "deprecated",
    "gnu_inline",
    "indirect_return",
    "may_alias",
    "nocf_check",
    "noinit",
    "nonnull",
    "nonstring",
    "packed",
    "returns_nonnull",
    "sentinel",
    "sysv_abi",
    "transparent_union",
];

/// An attribute GCC ignored for a conflict with one it had applied.
#[derive(Clone, Copy)]
struct Conflict {
    ignored: Tracked,
    kept:    Tracked,
}

/// Where an attribute list stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// After the declarator.
    Own,
    /// Among the specifiers.
    Specifier,
    /// A leading standard list.
    Leading,
    /// After the `*` nearest the declarator.
    Passed,
    /// After another `*`.
    Inner,
    /// After the declarator of a block-scope declaration.
    Block,
}

/// One attribute, as GCC applies it.
#[derive(Clone, Copy)]
enum Step {
    Tracked(Tracked),
    StandardNoreturn,
    /// Another attribute, which GCC keeps among the declaration's own
    /// (`own`) or on the function's type. One on the type was measured on
    /// a function's only declaration: beside another declaration GCC
    /// counts a type attribute's conflicts its own way.
    Other {
        own: bool,
    },
    /// An attribute after the result's `*` that stays on the pointer type
    /// ([`STAYING_ATTRIBUTES`]), measured on a function's only declaration
    /// as well.
    Staying,
}

/// What a function returns, as the handlers of `malloc`, the allocation
/// attributes and `warn_unused_result` ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Result {
    Void,
    Pointer,
    Other,
}

/// The attributes the exclusions relate, in the order of GCC's exclusion
/// tables (`c-attribs.cc`), which is alphabetical.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tracked {
    AllocAlign,
    AllocSize,
    Const,
    Malloc,
    Noreturn,
    Pure,
    ReturnsTwice,
    WarnUnusedResult,
}

const TRACKED: [Tracked; 8] = [
    Tracked::AllocAlign,
    Tracked::AllocSize,
    Tracked::Const,
    Tracked::Malloc,
    Tracked::Noreturn,
    Tracked::Pure,
    Tracked::ReturnsTwice,
    Tracked::WarnUnusedResult,
];

impl Tracked {
    fn named(name: &str) -> Option<Self> {
        TRACKED.into_iter().find(|tracked| tracked.name() == name)
    }

    const fn name(self) -> &'static str {
        match self {
            | Self::AllocAlign => "alloc_align",
            | Self::AllocSize => "alloc_size",
            | Self::Const => "const",
            | Self::Malloc => "malloc",
            | Self::Noreturn => "noreturn",
            | Self::Pure => "pure",
            | Self::ReturnsTwice => "returns_twice",
            | Self::WarnUnusedResult => "warn_unused_result",
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The attributes this one excludes, and that exclude it.
    const fn excludes(self) -> u8 {
        const fn bits(list: &[Tracked]) -> u8 {
            let mut bits = 0;
            let mut index = 0;
            while index < list.len() {
                bits |= list[index].bit();
                index += 1;
            }
            bits
        }
        match self {
            | Self::Noreturn => bits(&[
                Self::AllocAlign,
                Self::AllocSize,
                Self::Const,
                Self::Malloc,
                Self::Pure,
                Self::ReturnsTwice,
                Self::WarnUnusedResult,
            ]),
            | Self::Const => bits(&[
                Self::AllocAlign,
                Self::AllocSize,
                Self::Malloc,
                Self::Noreturn,
                Self::Pure,
            ]),
            | Self::Pure => bits(&[
                Self::AllocAlign,
                Self::AllocSize,
                Self::Const,
                Self::Malloc,
                Self::Noreturn,
            ]),
            | Self::Malloc | Self::AllocSize | Self::AllocAlign =>
                bits(&[Self::Const, Self::Noreturn, Self::Pure]),
            | Self::ReturnsTwice | Self::WarnUnusedResult => bits(&[Self::Noreturn]),
        }
    }

    /// Whether GCC keeps the attribute on the function type rather than
    /// among the declaration's own attributes.
    const fn on_type(self) -> bool {
        matches!(
            self,
            Self::AllocAlign | Self::AllocSize | Self::WarnUnusedResult
        )
    }

    /// Whether GCC's handler applies the attribute, with valid arguments,
    /// to a function returning `result` (measured over `void`, `int` and
    /// pointer results).
    fn applies(self, result: Result) -> bool {
        match self {
            | Self::Malloc | Self::AllocSize | Self::AllocAlign => result == Result::Pointer,
            | Self::WarnUnusedResult => result != Result::Void,
            | _ => true,
        }
    }
}

/// The tracked attributes GCC has applied to a function's declarations: its
/// own and its type's, and whether it has any attribute of its own.
#[derive(Clone, Copy, Default)]
pub(in crate::translation_phases::semantic_analysis) struct Applied {
    own:      u8,
    typed:    u8,
    any_own:  bool,
    /// Whether a declaration writes `_Noreturn`, which is no attribute.
    volatile: bool,
}

impl Applied {
    /// Whether GCC's function does not return.
    pub(super) const fn noreturn(self) -> bool {
        self.own & Tracked::Noreturn.bit() != 0 || self.volatile
    }

    /// Whether `tracked` was applied.
    pub(super) const fn has(self, tracked: Tracked) -> bool {
        (self.own | self.typed) & tracked.bit() != 0
    }

    /// Both declarations' attributes, `later`'s after these.
    const fn merge(self, later: Self) -> Self {
        Self {
            own:      self.own | later.own,
            typed:    self.typed | later.typed,
            any_own:  self.any_own || later.any_own,
            volatile: self.volatile || later.volatile,
        }
    }

    /// Applies `step` to a function returning `result` after the earlier
    /// declarations' attributes `earlier`, appending to `conflicts` each
    /// attribute GCC ignores.
    fn apply(
        &mut self,
        step: Step,
        earlier: Option<Self>,
        result: Result,
        conflicts: &mut ArenaVec<'_, Conflict>,
    ) {
        match step {
            | Step::Other { own } => self.any_own |= own,
            | Step::Staying => {},
            | Step::StandardNoreturn => {
                self.own |= Tracked::Noreturn.bit();
                self.any_own = true;
            },
            | Step::Tracked(tracked) => self.apply_tracked(tracked, earlier, result, conflicts),
        }
    }

    /// Applies the tracked attribute `tracked` ([`Self::apply`]).
    fn apply_tracked(
        &mut self,
        tracked: Tracked,
        earlier: Option<Self>,
        result: Result,
        conflicts: &mut ArenaVec<'_, Conflict>,
    ) {
        let excluded = tracked.excludes();
        let start = conflicts.len();
        // Records the conflicts with `bits`, and whether there was one.
        let mut report = |bits: u8| {
            let mut found = false;
            for kept in TRACKED {
                if bits & excluded & kept.bit() != 0 {
                    conflicts.push(Conflict {
                        ignored: tracked,
                        kept,
                    });
                    found = true;
                }
            }
            found
        };
        let mut with_earlier = false;
        if let Some(earlier) = earlier {
            with_earlier |= report(if earlier.any_own {
                earlier.own
            } else {
                earlier.typed
            });
            with_earlier |= report(earlier.typed);
        }
        // An incoming type attribute that conflicts with an earlier
        // declaration meets this one's attributes too only while the two
        // types carry the same attributes (the `matrix.` cases): otherwise
        // GCC stops at the earlier declaration's conflict.
        let stopped = tracked.on_type()
            && with_earlier
            && earlier.is_some_and(|earlier| earlier.typed != self.typed);
        if !stopped {
            _ = report(if self.any_own { self.own } else { self.typed });
        }
        if conflicts.len() > start || !tracked.applies(result) {
            return;
        }
        if tracked.on_type() {
            self.typed |= tracked.bit();
        } else {
            self.own |= tracked.bit();
            self.any_own = true;
        }
    }
}

/// Where a conflict's note about the function `name` points when a system
/// header declared it ([`GccIndex::system_names`]).
fn index_note(analyzer: &Analyzer<'_, '_, '_>, name: StringCacheId) -> Option<SourceVectors> {
    analyzer
        .functions
        .emission
        .gcc_index
        .as_ref()?
        .system_names
        .get(&name)
        .copied()
}
