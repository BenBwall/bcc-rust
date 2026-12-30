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
//! declarator is pointers, the name and a parameter list (no parentheses or
//! arrays), with GNU lists among the specifiers, after a `*` and after the
//! declarator, and a leading standard list, whose attributes are the tracked
//! ones (`alloc_size` and `alloc_align` naming one integer parameter) or
//! the measured ones without arguments ([`OWN_ATTRIBUTES`],
//! [`OTHER_ATTRIBUTES`]), in the spellings the table measures. A function
//! takes GCC's rule only where every declaration of it in the unit lies in
//! the world, and the unit neither defines it (GCC learns more from a
//! body) nor declares it at block scope (GCC links block-scope
//! declarations its own way), GCC does not declare it as a builtin
//! ([`super::gcc_builtins`]), no error was reported before the declaration's
//! attributes are applied, and the unit spells no `copy` (whose order GCC
//! applies its own way: such a unit keeps bcc's rule throughout). It takes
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

use super::super::{
    super::{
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
    },
    labels::{
        Step as Walk,
        expression_children,
        statement_children,
    },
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
            ExtendedType,
            SyntaxOperand,
            declaration_syntax::{
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
                ParameterDeclaration,
                TypeName,
                TypeQualifiers,
                TypeSpecifiers,
            },
            syntax::{
                BlockItem,
                Expression,
                ExpressionType,
                ExternalDeclaration,
                ForInitializer,
                ForStatement,
                Statement,
                StatementType,
                StorageClass,
            },
        },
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
    /// last declared, at file or block scope, and which names a function
    /// definition defines. Only GCC's identity reads it, and only a unit
    /// that spells `noreturn` can differ from bcc's own rule, so any other
    /// unit costs nothing.
    pub(in crate::translation_phases::semantic_analysis) fn record_gcc_order_names(
        &mut self,
        roots: &[ExternalDeclaration<'tu>],
    ) {
        if !self.gcc_identity()
            || !["noreturn", "__noreturn__", "Noreturn", "_Noreturn"]
                .iter()
                .any(|name| self.context.string_cache.get_id_from_string(name).is_some())
            // GCC applies a `copy` in an order of its own, which the table
            // does not measure: a unit that spells one keeps bcc's rule.
            || ["copy", "__copy__"]
                .iter()
                .any(|name| self.context.string_cache.get_id_from_string(name).is_some())
        {
            return;
        }
        let mut index = GccIndex {
            last:    ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
            defined: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
            block:   ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, self.scratch),
        };
        for &root in roots {
            match root {
                | ExternalDeclaration::Declaration(declaration)
                | ExternalDeclaration::RecoveredDeclaration(declaration) =>
                    for init in declaration.init_declarators.as_slice() {
                        index.declares(init.declarator, false);
                    },
                | ExternalDeclaration::FunctionDefinition(definition)
                | ExternalDeclaration::RecoveredFunctionDefinition(definition) => {
                    index.declares(definition.declarator, false);
                    if let Some(name) = definition.declarator.identifier() {
                        _ = index.defined.insert(name.name, ());
                    }
                    index.blocks(self.scratch, definition.body);
                },
                | _ => {},
            }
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
        let defined = index.defined.contains_key(&name.name)
            || index.block.contains_key(&name.name)
            || self.semantic_errors != 0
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
            .flatten();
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
            self.report_conflicts(declarator, previous, &conflicts);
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
        // A parameter list of measured basic types and pointers to them,
        // without attributes: GCC places its warning elsewhere beside an
        // `enum` parameter, for one.
        let Some(DirectDeclarator::Function { parameter_list, .. }) = kind.next() else {
            return None;
        };
        let plain = |parameter: &ParameterDeclaration<'_>| {
            let spec = parameter.declaration_specifiers;
            spec.extensions.is_none()
                && spec.storage_class.is_none()
                && !spec.implicit_int
                && basic_type(spec.type_specifiers)
                && parameter.declarator.is_none_or(|declarator| {
                    declarator
                        .pointer
                        .levels
                        .iter()
                        .all(|level| level.attributes.is_none())
                        && declarator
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
        let kept = place != Place::Passed || !STAYING_ATTRIBUTES.contains(&attribute.name);
        Some(Step::Other { own: own && kept })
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

    /// Reports the attributes GCC ignores for `conflicts`, at the line
    /// GCC gives (the module documentation), each with a note at the name
    /// of the earlier declaration `previous` if there is one, under the
    /// `#pragma GCC diagnostic` state in force at the token after the
    /// declarator, on that line.
    fn report_conflicts(
        &mut self,
        declarator: Declarator<'tu>,
        previous: Option<usize>,
        conflicts: &[Conflict],
    ) {
        let last = Context::last_source_vector(declarator.source_vectors);
        let after = self.context.following_token_vector(last).unwrap_or(last);
        let at = self.context.first_token_on_line(after);
        let note = previous.map(|declaration| self.bindings[declaration].name.source_vectors);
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
                SemanticErrorKind::AttributeWarning(DiagnosticGroup::GccAttributes),
                at,
                Some(text),
                note,
                after,
            );
        }
    }
}

/// Where each name is last declared and which names a function definition
/// defines ([`Analyzer::record_gcc_order_names`]).
pub(in crate::translation_phases::semantic_analysis) struct GccIndex<'s> {
    /// The arena tag and start of the last declarator name token of each
    /// name.
    last:    ArenaMap<'s, StringCacheId, (u32, u32)>,
    defined: ArenaMap<'s, StringCacheId, ()>,
    /// The names some block-scope declaration or nested function
    /// definition declares.
    block:   ArenaMap<'s, StringCacheId, ()>,
}

impl GccIndex<'_> {
    /// Records the name `declarator` declares, as declared there, at block
    /// scope or not.
    fn declares(&mut self, declarator: Declarator<'_>, block: bool) {
        let Some(name) = declarator.identifier() else {
            return;
        };
        if block {
            _ = self.block.insert(name.name, ());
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

impl<'tu> GccIndex<'_> {
    /// Records the declarations in function body `body`: in its blocks,
    /// `for` initializers and statement expressions, and nested function
    /// definitions and their bodies.
    fn blocks(&mut self, scratch: &crate::util::bump::Bump, body: &'tu Statement<'tu>) {
        let mut work: ArenaVec<'_, Walk<'tu>> = ArenaVec::new_in(scratch);
        work.push(Walk::Enter(body));
        while let Some(step) = work.pop() {
            match step {
                | Walk::Enter(statement) => {
                    match statement.kind {
                        | StatementType::Compound { items } =>
                            for item in items {
                                match *item {
                                    | BlockItem::Declaration(declaration) => {
                                        for init in declaration.init_declarators.as_slice() {
                                            self.declares(init.declarator, true);
                                        }
                                        type_expressions(
                                            scratch,
                                            Typed::Specifiers(declaration.declaration_specifiers),
                                            &mut |expression| {
                                                work.push(Walk::Expression(expression))
                                            },
                                        );
                                    },
                                    | BlockItem::FunctionDefinition(definition) => {
                                        self.declares(definition.declarator, true);
                                        work.push(Walk::Enter(definition.body));
                                    },
                                    | BlockItem::Statement(_) => {},
                                }
                            },
                        | StatementType::Declaration(declaration)
                        | StatementType::For(&ForStatement {
                            initializer: Some(ForInitializer::Declaration(declaration)),
                            ..
                        }) => {
                            for init in declaration.init_declarators.as_slice() {
                                self.declares(init.declarator, true);
                            }
                            type_expressions(
                                scratch,
                                Typed::Specifiers(declaration.declaration_specifiers),
                                &mut |expression| work.push(Walk::Expression(expression)),
                            );
                        },
                        | _ => {},
                    }
                    statement_children(scratch, statement, |child| work.push(child));
                },
                | Walk::Expression(expression) => {
                    if let ExpressionType::StatementExpression(statement) = expression.kind {
                        work.push(Walk::Enter(statement));
                        continue;
                    }
                    expression_children(scratch, expression, |child| {
                        work.push(Walk::Expression(child));
                    });
                    // The type names an expression holds, whose `__typeof__`
                    // operands and array bounds may hold a declaration too.
                    let mut push = |expression| work.push(Walk::Expression(expression));
                    match expression.kind {
                        | ExpressionType::SizeofType(name)
                        | ExpressionType::AlignofType(name)
                        | ExpressionType::Cast {
                            target_type: name, ..
                        }
                        | ExpressionType::CompoundLiteral {
                            type_name: name, ..
                        } => type_expressions(scratch, Typed::Name(name), &mut push),
                        | ExpressionType::Countof(SyntaxOperand::Type(name)) =>
                            type_expressions(scratch, Typed::Name(name), &mut push),
                        | ExpressionType::Generic(generic) => {
                            if let SyntaxOperand::Type(name) = generic.controlling {
                                type_expressions(scratch, Typed::Name(name), &mut push);
                            }
                            for association in generic.associations {
                                if let Some(name) = association.type_name {
                                    type_expressions(scratch, Typed::Name(name), &mut push);
                                }
                            }
                        },
                        | ExpressionType::Builtin(builtin) =>
                            for operand in builtin.operands {
                                if let SyntaxOperand::Type(name) = *operand {
                                    type_expressions(scratch, Typed::Name(name), &mut push);
                                }
                            },
                        | _ => {},
                    }
                },
                | Walk::EnterSwitch(_) | Walk::Exit(_) => {},
            }
        }
    }
}

/// A type the walk of [`type_expressions`] reads.
#[derive(Clone, Copy)]
enum Typed<'tu> {
    Name(&'tu TypeName<'tu>),
    Specifiers(DeclarationSpecifiers<'tu>),
    Declarator(Declarator<'tu>),
}

/// Pushes the expressions a type holds: the operands of `__typeof__`, the
/// array bounds of its declarators and of its parameters' and members'
/// types, through nested type names.
fn type_expressions<'tu>(
    scratch: &crate::util::bump::Bump,
    start: Typed<'tu>,
    push: &mut dyn FnMut(&'tu Expression<'tu>),
) {
    let mut work = ArenaVec::new_in(scratch);
    work.push(start);
    while let Some(item) = work.pop() {
        match item {
            | Typed::Name(name) => {
                work.push(Typed::Specifiers(name.declaration_specifiers));
                if let Some(declarator) = name.declarator {
                    work.push(Typed::Declarator(declarator));
                }
            },
            | Typed::Specifiers(specifiers) => match specifiers.type_specifiers {
                | TypeSpecifiers::Extended(&ExtendedType::Typeof { operand, .. }) =>
                    match operand {
                        | SyntaxOperand::Expression(expression) => push(expression),
                        | SyntaxOperand::Type(name) => work.push(Typed::Name(name)),
                    },
                | TypeSpecifiers::StructOrUnion(specifier) =>
                    for member in specifier.struct_declaration_list.iter().flatten() {
                        work.push(Typed::Specifiers(DeclarationSpecifiers {
                            type_specifiers: member.type_specifiers,
                            ..DeclarationSpecifiers::default()
                        }));
                        for declarator in member.struct_declarator_list {
                            if let Some(declarator) = declarator.declarator {
                                work.push(Typed::Declarator(declarator));
                            }
                        }
                    },
                | _ => {},
            },
            | Typed::Declarator(declarator) =>
                for direct in declarator.kind {
                    match *direct {
                        | DirectDeclarator::Array {
                            assignment_expression: Some(bound),
                            ..
                        } => push(bound),
                        | DirectDeclarator::Parenthesized(inner) =>
                            work.push(Typed::Declarator(inner.declarator)),
                        | DirectDeclarator::Function { parameter_list, .. } =>
                            for parameter in parameter_list {
                                work.push(Typed::Specifiers(parameter.declaration_specifiers));
                                if let Some(declarator) = parameter.declarator {
                                    work.push(Typed::Declarator(declarator));
                                }
                            },
                        | _ => {},
                    }
                },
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
/// cases).
const OWN_ATTRIBUTES: &[&str] = &[
    "cold",
    "constructor",
    "destructor",
    "expected_throw",
    "externally_visible",
    "flatten",
    "hot",
    "leaf",
    "naked",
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
    "noipa",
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
    /// (`own`) or not.
    Other {
        own: bool,
    },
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
        let mut report = |bits: u8| {
            for kept in TRACKED {
                if bits & excluded & kept.bit() != 0 {
                    conflicts.push(Conflict {
                        ignored: tracked,
                        kept,
                    });
                }
            }
        };
        if let Some(earlier) = earlier {
            report(if earlier.any_own {
                earlier.own
            } else {
                earlier.typed
            });
            report(earlier.typed);
        }
        report(if self.any_own { self.own } else { self.typed });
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
