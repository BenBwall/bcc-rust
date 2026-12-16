//! The `nodiscard` and `warn_unused_result` attributes: a warning when a
//! call's value is discarded, in each compiler's words.
//!
//! A function's attribute is recorded on its entity, a structure's, union's
//! or enumeration's on its tag, where the declaration's attributes apply.
//! The checks of discarded values in `unused.rs` ask here about a call:
//!
//! - Clang (`Expr::isUnusedResultAWarning`, `DiagnoseNoDiscard` in
//!   `SemaStmt.cpp`) warns at once, wherever the call is, a macro's body
//!   included, about a call to a function declared `nodiscard` or
//!   `warn_unused_result` (`-Wunused-result`) or returning a tag declared
//!   `nodiscard` (`-Wunused-value`), naming a function through `*` and `&`; any
//!   other callee (a pointer, a cast, a conditional) only its type marks.
//! - GCC's front end (`maybe_warn_nodiscard` in `c-typeck.cc`) warns about a
//!   direct call to a function declared `nodiscard`, or any call returning a
//!   tag declared so, with a note at the function. A cast to `void` silences
//!   both compilers. GCC's `warn_unused_result` is reported by a pass over its
//!   intermediate form when it compiles, which a cast to `void` does not
//!   silence; that is not modeled.
//!
//! C23: §6.7.13.3 paragraphs 1-5, p. 144; PDF p. 157 (`nodiscard`;
//! paragraph 4 encourages the diagnostic unless the call is cast to `void`).
//! GNU extension: GCC manual, "Common Function Attributes"
//! (`warn_unused_result`).
//! Clang extension: Clang Attributes Reference (`nodiscard`,
//! `warn_unused_result`).

use rustc_hash::FxBuildHasher;

use super::super::{
    Analyzer,
    SemanticErrorKind,
    types::TypeKind,
};
use crate::{
    configuration::DiagnosticGroup,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributeSyntax,
            SpecifierExtension,
            declaration_syntax::Declarator,
            syntax::{
                BlockItem,
                Expression,
                ExpressionSlot,
                ExpressionType as E,
                Statement,
                StatementType,
                UnaryOperator as U,
            },
        },
        preprocessing::{
            StringTokenType,
            TokenType,
        },
    },
    util::{
        bump::{
            ArenaMap,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Records the attributes a declaration of function `binding` writes,
    /// and moves GCC's note to the declaration.
    pub(super) fn function_discard(
        &mut self,
        binding: usize,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
        defines: bool,
    ) {
        let found = self.written_discard(specifiers, declarator);
        if found.is_none() && self.attributes.discard.functions.is_empty() {
            return;
        }
        // A function that returns nothing has nothing to discard: both
        // compilers ignore the attribute with a warning.
        if found.is_some()
            && let TypeKind::Function { result, .. } =
                self.types.nodes[self.bindings[binding].ty.index]
            && self.types.nodes[result.index] == TypeKind::Scalar(super::super::types::Scalar::Void)
        {
            self.void_discard(binding, specifiers, declarator);
            return;
        }
        let declared = self.bindings[binding].name.source_vectors;
        let entity = self.entity_of(binding).0;
        // Clang's marks are each declaration's, as `availability.rs` keeps
        // them: a block's own declaration marks nothing outside it.
        if self.context.configuration.compiler_identity()
            != crate::configuration::CompilerIdentity::Gcc
        {
            let scope = self.bindings[binding].scope;
            let state = &mut self.attributes.discard;
            let inherited = match state.latest.get(&entity) {
                | Some(&(latest_scope, marks)) if latest_scope == scope => Some(marks),
                | _ => state.file_scope.get(&entity).copied(),
            };
            let mut marks = match (inherited, found) {
                | (None, None) => return,
                | (inherited, _) => inherited.unwrap_or_default(),
            };
            match found {
                | Some(found) => marks.merge(found, declared, defines),
                | None => marks.redeclare(declared, defines),
            }
            _ = state.functions.insert(entity, marks);
            _ = state.declarations.insert(binding, marks);
            _ = state.latest.insert(entity, (scope, marks));
            if scope == 0 {
                _ = state.file_scope.insert(entity, marks);
            }
            return;
        }
        match found {
            | Some(found) => {
                // GCC keeps an earlier definition's place (`merge_decls`).
                let earlier = if self.attributes.discard.functions.contains_key(&entity) {
                    None
                } else {
                    self.earlier_definition(binding)
                };
                let marks = self.attributes.discard.functions.entry(entity).or_default();
                if let Some(definition) = earlier {
                    marks.redeclare(definition, true);
                }
                marks.merge(found, declared, defines);
            },
            | None =>
                if let Some(marks) = self.attributes.discard.functions.get_mut(&entity) {
                    marks.redeclare(declared, defines);
                },
        }
    }

    /// Reports each `nodiscard` and `warn_unused_result` on function
    /// `binding`, which returns `void`: Clang's at the attribute
    /// (`-Wignored-attributes`), GCC's at the name for `nodiscard`
    /// (`handle_nodiscard_attribute`) and at its `input_location` for
    /// `warn_unused_result` (`-Wattributes`).
    fn void_discard(
        &mut self,
        binding: usize,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) {
        let gcc = self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc;
        let name = self.bindings[binding].name;
        for list in self.entity_attribute_lists(specifiers, declarator) {
            for attribute in
                self.written_attributes_named(list, &["nodiscard", "warn_unused_result"])
            {
                if !matches!(attribute.name, "nodiscard" | "warn_unused_result")
                    || list.recovered
                    || super::catalog::rule(
                        list.syntax,
                        attribute.namespace,
                        attribute.name,
                        self.context.configuration,
                    )
                    .is_none()
                {
                    continue;
                }
                let (group, site, text) = if gcc {
                    if attribute.name == "nodiscard" {
                        let spelled = self.context.string_cache.at(name.name);
                        (
                            DiagnosticGroup::GccAttributes,
                            name.source_vectors,
                            crate::diagnostics::format_in!(
                                self.scratch,
                                "'nodiscard' attribute applied to '{spelled}' with void return \
                                 type"
                            ),
                        )
                    } else {
                        (
                            DiagnosticGroup::GccAttributes,
                            self.context.first_token_on_line(attribute.source),
                            "'warn_unused_result' attribute ignored",
                        )
                    }
                } else {
                    let scoped = attribute
                        .namespace
                        .filter(|_| list.syntax == AttributeSyntax::Standard);
                    let site = scoped
                        .and_then(|_| {
                            list.tokens[..attribute.index.min(list.tokens.len())]
                                .iter()
                                .rev()
                                .find(|token| {
                                    !matches!(
                                        self.context.string_cache.at(token.contents),
                                        ":" | "::"
                                    )
                                })
                        })
                        .map_or(attribute.source, |token| token.source_vectors);
                    let spelling = match scoped {
                        | Some(namespace) => crate::diagnostics::format_in!(
                            self.scratch,
                            "{namespace}::{}",
                            attribute.name
                        ),
                        | None => attribute.name,
                    };
                    (
                        DiagnosticGroup::IgnoredAttributes,
                        site,
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "attribute '{spelling}' cannot be applied to functions without return \
                             value"
                        ),
                    )
                };
                let text = self.context.string_cache.intern(text);
                self.group_diagnostic(
                    group,
                    SemanticErrorKind::IgnoredDiscard(group),
                    site,
                    Some(text),
                    None,
                );
            }
        }
    }

    /// Records the `nodiscard` a structure, union or enumeration specifier
    /// for `tag` writes.
    pub(in crate::translation_phases::semantic_analysis) fn tag_discard(
        &mut self,
        tag: usize,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        if let Some(found) = self.tag_written(|analyzer| analyzer.written_discard(attributes, None))
        {
            let marks = self.attributes.discard.tags.entry(tag).or_default();
            marks.merge(found, SourceVectors::default(), false);
        }
    }

    /// Whether any function or tag is marked yet: until one is, no discarded
    /// value has anything to say.
    pub(in crate::translation_phases::semantic_analysis) fn discard_marks(&self) -> bool {
        !(self.attributes.discard.functions.is_empty() && self.attributes.discard.tags.is_empty())
    }

    /// Whether Clang warns about discarding the call `e`, whatever else
    /// `isUnusedResultAWarning` says of it.
    pub(in crate::translation_phases::semantic_analysis) fn clang_discards_result(
        &self,
        e: &'tu Expression<'tu>,
    ) -> bool {
        self.clang_discard(e).is_some()
    }

    /// The marked call under the cast `cast` and any casts and parentheses
    /// inside it, which Clang words for the call
    /// (`DiagnoseUnusedExprResult`).
    pub(in crate::translation_phases::semantic_analysis) fn clang_cast_call(
        &self,
        cast: &'tu Expression<'tu>,
    ) -> Option<&'tu Expression<'tu>> {
        if self.attributes.discard.functions.is_empty() && self.attributes.discard.tags.is_empty() {
            return None;
        }
        let mut e = cast;
        while let E::Cast {
            operand_expression, ..
        } = Self::without_parentheses(e).kind
        {
            e = operand_expression;
        }
        let e = Self::without_parentheses(e);
        (matches!(e.kind, E::Call { .. }) && self.clang_discards_result(e)).then_some(e)
    }

    /// Reports Clang's warning about the discarded call `call` at `site`,
    /// with the call's range.
    pub(in crate::translation_phases::semantic_analysis) fn report_clang_discard(
        &mut self,
        call: &'tu Expression<'tu>,
        site: SourceVectors,
    ) {
        let Some((mark, tag)) = self.clang_discard(call) else {
            return;
        };
        let spelling = self.context.string_cache.at(mark.spelling);
        let message = mark
            .message
            .map(|message| self.context.string_cache.at(message));
        let (group, text) = match tag {
            | None => (
                DiagnosticGroup::UnusedResult,
                match message {
                    | Some(message) => crate::diagnostics::format_in!(
                        self.scratch,
                        "ignoring return value of function declared with '{spelling}' attribute: \
                         {message}"
                    ),
                    | None => crate::diagnostics::format_in!(
                        self.scratch,
                        "ignoring return value of function declared with '{spelling}' attribute"
                    ),
                },
            ),
            | Some(tag) => {
                let name = self.types.tags[tag]
                    .name
                    .map_or("", |name| self.context.string_cache.at(name));
                (
                    DiagnosticGroup::UnusedValue,
                    match message {
                        | Some(message) => crate::diagnostics::format_in!(
                            self.scratch,
                            "ignoring return value of type '{name}' declared with '{spelling}' \
                             attribute: {message}"
                        ),
                        | None => crate::diagnostics::format_in!(
                            self.scratch,
                            "ignoring return value of type '{name}' declared with '{spelling}' \
                             attribute"
                        ),
                    },
                )
            },
        };
        let text = self.context.string_cache.intern(text);
        self.with_highlights(
            [call.source_vectors, SourceVectors::default()],
            |analyzer| {
                analyzer.group_diagnostic(
                    group,
                    SemanticErrorKind::DiscardedResult(group),
                    site,
                    Some(text),
                    None,
                );
            },
        );
    }

    /// GCC's `maybe_warn_nodiscard` for the discarded value `e`, already
    /// folded, at `locus`: of a comma, its last right operand, at that
    /// operand's place.
    pub(in crate::translation_phases::semantic_analysis) fn gcc_discard(
        &mut self,
        e: &'tu Expression<'tu>,
        locus: Option<super::super::unused::GccLocation>,
    ) {
        if (self.attributes.discard.functions.is_empty() && self.attributes.discard.tags.is_empty())
            || self.is_void_or_unknown(e)
        {
            return;
        }
        let Some((call, locus)) = self.gcc_discarded_call(e, locus) else {
            return;
        };
        let E::Call {
            function_expression,
            ..
        } = call.kind
        else {
            return;
        };
        let e = call;
        let direct = self.gcc_direct_callee(function_expression);
        let function = direct.and_then(|binding| {
            let entity = self.entity_of(binding).0;
            self.attributes
                .discard
                .functions
                .get(&entity)
                .copied()
                .filter(|marks| marks.standard.is_some())
        });
        let (text, note) = if let (Some(binding), Some(marks)) = (direct, function) {
            let name = self
                .context
                .string_cache
                .at(self.bindings[binding].name.name);
            let text = match marks.standard.and_then(|reason| reason.0) {
                | Some(message) => crate::diagnostics::format_in!(
                    self.scratch,
                    "ignoring return value of '{name}', declared with attribute 'nodiscard': {}",
                    gcc_string(self.context.string_cache.at(message), self.scratch)
                ),
                | None => crate::diagnostics::format_in!(
                    self.scratch,
                    "ignoring return value of '{name}', declared with attribute 'nodiscard'"
                ),
            };
            (text, marks.gcc_note.map(|place| (place, "declared here")))
        } else {
            let ty = self
                .types
                .non_atomic(self.expression_info(e).ty)
                .unqualified();
            let TypeKind::Tag(tag) = self.types.nodes[ty.index] else {
                return;
            };
            let Some(Reason(message)) = self
                .attributes
                .discard
                .tags
                .get(&tag)
                .and_then(|marks| marks.standard)
            else {
                return;
            };
            let Some(spelled) = self.type_spelling(ty, true) else {
                return;
            };
            let text = match message {
                | Some(message) => crate::diagnostics::format_in!(
                    self.scratch,
                    "ignoring return value of type '{spelled}', declared with attribute \
                     'nodiscard': {}",
                    gcc_string(self.context.string_cache.at(message), self.scratch)
                ),
                | None => crate::diagnostics::format_in!(
                    self.scratch,
                    "ignoring return value of type '{spelled}', declared with attribute \
                     'nodiscard'"
                ),
            };
            let note = direct.map(|binding| {
                let entity = self.entity_of(binding).0;
                let place = self
                    .attributes
                    .discard
                    .functions
                    .get(&entity)
                    .and_then(|marks| marks.gcc_note)
                    .unwrap_or(self.bindings[binding].name.source_vectors);
                let name = self
                    .context
                    .string_cache
                    .at(self.bindings[binding].name.name);
                (
                    place,
                    &*crate::diagnostics::format_in!(
                        self.scratch,
                        "in call to '{name}', declared here"
                    ),
                )
            });
            (text, note)
        };
        let text = self.context.string_cache.intern(text);
        let mut related = super::super::RelatedNotes::default();
        if let Some((place, words)) = note {
            related.notes[0] = Some((place, self.context.string_cache.intern(words)));
        }
        let group = DiagnosticGroup::UnusedResult;
        self.with_related_notes(related, |analyzer| {
            analyzer.with_gcc_extent(locus.extent, |analyzer| {
                analyzer.spelled_group_diagnostic(
                    group,
                    SemanticErrorKind::DiscardedResult(group),
                    locus.caret,
                    Some(text),
                    locus.caret,
                );
            });
        });
    }

    /// The call GCC's folded tree for the discarded `e` is, if any, and its
    /// place: through casts to the operand's own type and a unary `+` that
    /// converts nothing, at the outermost one's place; through each comma to
    /// its right operand; and through a statement expression that holds only
    /// its value, with the statement expression's range.
    /// GNU extension: GCC manual, "Statement Exprs".
    fn gcc_discarded_call(
        &self,
        mut e: &'tu Expression<'tu>,
        mut locus: Option<super::super::unused::GccLocation>,
    ) -> Option<(&'tu Expression<'tu>, super::super::unused::GccLocation)> {
        let mut extent = None;
        loop {
            // GCC's range takes in the parentheses around the call.
            let written = e.source_vectors;
            let inner = Self::without_parentheses(e);
            match inner.kind {
                | E::Cast {
                    operand_expression, ..
                } if self.gcc_same_type_cast(inner, operand_expression) => {
                    locus = locus.or(Some(super::super::unused::GccLocation {
                        caret:  crate::translation_phases::Context::first_token_vector(
                            inner.source_vectors,
                        ),
                        extent: inner.source_vectors,
                    }));
                    e = operand_expression;
                },
                | E::Unary {
                    operator: U::Plus,
                    operand_expression,
                } if self.expression_info(inner).ty.unqualified()
                    == self.expression_info(operand_expression).ty.unqualified() =>
                {
                    locus = locus.or(Some(super::super::unused::GccLocation {
                        caret:  Self::operator_site(inner),
                        extent: inner.source_vectors,
                    }));
                    e = operand_expression;
                },
                | E::Binary {
                    operator: crate::translation_phases::parsing::syntax::BinaryOperator::Comma,
                    right_expression,
                    ..
                } => {
                    locus = None;
                    extent = None;
                    e = right_expression;
                },
                // The operand a `_Generic` selects keeps its place; the one
                // `__builtin_choose_expr` chooses takes the builtin's range.
                | E::Generic(_) => {
                    e = self.expression_info(inner).selected_expression?;
                    locus = None;
                    extent = None;
                },
                | E::Builtin(builtin)
                    if builtin.keyword
                        == crate::translation_phases::preprocessing::KeywordTokenType::BuiltinChooseExpr =>
                {
                    e = self.expression_info(inner).selected_expression?;
                    locus = None;
                    extent = Some(inner.source_vectors);
                },
                // Folding keeps the arm a constant condition selects, at the
                // conditional's place (`c_fully_fold`).
                | E::Conditional(conditional) => {
                    let condition = self.expression_info(conditional.condition_expression);
                    let value = condition.integer.filter(|_| condition.ice)?;
                    locus = locus.or_else(|| self.gcc_location(inner));
                    e = if value.is_zero() {
                        conditional.else_expression
                    } else {
                        conditional.then_expression
                    };
                },
                | E::StatementExpression(block) => {
                    let StatementType::Compound { items } = block.kind else {
                        return None;
                    };
                    let [
                        BlockItem::Statement(Statement {
                            kind: StatementType::Expression(ExpressionSlot::Parsed(value)),
                            ..
                        }),
                    ] = items.as_slice()
                    else {
                        return None;
                    };
                    locus = None;
                    extent = Some(inner.source_vectors);
                    e = value;
                },
                | E::Call { .. } => {
                    let mut place = locus.or_else(|| self.gcc_call_location(inner))?;
                    if let Some(extent) = extent {
                        place.extent = extent;
                    } else if locus.is_none() {
                        place.extent = written;
                    }
                    return Some((inner, place));
                },
                | _ => return None,
            }
        }
    }

    /// Where GCC places a call it built: at its callee's own tree when that
    /// has one (a cast, an `&`), and otherwise at the first token of the
    /// postfix expression, with the call's range.
    fn gcc_call_location(
        &self,
        call: &'tu Expression<'tu>,
    ) -> Option<super::super::unused::GccLocation> {
        let E::Call {
            function_expression,
            ..
        } = call.kind
        else {
            return None;
        };
        let callee = Self::without_parentheses(function_expression);
        // `*` of a function folds away; of a pointer it keeps its place.
        let folded = |operand: &'tu Expression<'tu>| {
            matches!(
                self.types.nodes[self.expression_info(operand).ty.index],
                TypeKind::Function { .. }
            )
        };
        let first = crate::translation_phases::Context::first_token_vector(call.source_vectors);
        let caret = match callee.kind {
            | E::Unary {
                operator: U::Indirection,
                operand_expression,
            } if folded(operand_expression) => first,
            // A callee with a tree of its own (`&`, a cast, `?:`) places the
            // call there.
            | _ => self
                .gcc_location(callee)
                .map_or(first, |location| location.caret),
        };
        Some(super::super::unused::GccLocation {
            caret,
            extent: call.source_vectors,
        })
    }

    /// The function a call names directly, as GCC's tree finds it: through
    /// parentheses, `*` and `&`, and casts to the function's own pointer type,
    /// which folding removes.
    fn gcc_direct_callee(&self, mut callee: &'tu Expression<'tu>) -> Option<usize> {
        loop {
            callee = self.gcc_relocated_operand(callee);
            match callee.kind {
                | E::Unary {
                    operator: U::Indirection | U::AddressOf,
                    operand_expression,
                } => callee = operand_expression,
                | E::Cast {
                    operand_expression, ..
                } if self.gcc_function_cast(callee, operand_expression) =>
                    callee = operand_expression,
                | E::Identifier(_) => {
                    let binding = self.expression_info(callee).binding?;
                    return (self.bindings[binding].kind == super::super::BindingKind::Function)
                        .then_some(binding);
                },
                | _ => return None,
            }
        }
    }

    /// Whether the cast `cast` converts a function designator to a pointer
    /// to its own type.
    fn gcc_function_cast(&self, cast: &'tu Expression<'tu>, operand: &'tu Expression<'tu>) -> bool {
        let target = self.expression_info(cast).ty;
        let TypeKind::Pointer(pointee) = self.types.nodes[target.index] else {
            return false;
        };
        let operand = self.expression_info(operand).ty;
        pointee.unqualified() == operand.unqualified()
            && matches!(self.types.nodes[operand.index], TypeKind::Function { .. })
    }

    /// The attribute Clang finds for the call `e`, and the tag that has it
    /// when the call's type does: `CallExpr::getUnusedResultAttr`, which
    /// finds a function's through `getReferencedDeclOfCallee`.
    fn clang_discard(&self, e: &'tu Expression<'tu>) -> Option<(ClangMark, Option<usize>)> {
        if self.attributes.discard.functions.is_empty() && self.attributes.discard.tags.is_empty() {
            return None;
        }
        let E::Call {
            function_expression,
            ..
        } = e.kind
        else {
            return None;
        };
        let mut callee = Self::without_parentheses(function_expression);
        while let E::Unary {
            operator: U::Indirection | U::AddressOf,
            operand_expression,
        } = callee.kind
        {
            callee = Self::without_parentheses(operand_expression);
        }
        // Only a callee's declaration can mark it; any call's type can.
        let declared = match callee.kind {
            | E::Identifier(_) => self.expression_info(callee).binding,
            | _ => None,
        };
        if let Some(binding) = declared
            && self.bindings[binding].kind == super::super::BindingKind::Function
            && let Some(mark) = self
                .attributes
                .discard
                .declarations
                .get(&binding)
                .and_then(|marks| marks.clang)
        {
            return Some((mark, None));
        }
        let ty = self
            .types
            .non_atomic(self.expression_info(e).ty)
            .unqualified();
        let TypeKind::Tag(tag) = self.types.nodes[ty.index] else {
            return None;
        };
        let mark = self.attributes.discard.tags.get(&tag)?.clang?;
        Some((mark, Some(tag)))
    }

    /// The `nodiscard` and `warn_unused_result` attributes `specifiers` and
    /// `declarator` write, in the spellings the selected mode knows.
    fn written_discard(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> Option<Marks> {
        if (specifiers.is_none() && declarator.is_none_or(|d| !super::written_on(None, d)))
            || !self.mentions_attribute(
                specifiers,
                declarator,
                &["nodiscard", "warn_unused_result"],
            )
        {
            return None;
        }
        let mut marks = Marks::default();
        let mut any = false;
        for list in self.entity_attribute_lists(specifiers, declarator) {
            for attribute in
                self.written_attributes_named(list, &["nodiscard", "warn_unused_result"])
            {
                if !matches!(attribute.name, "nodiscard" | "warn_unused_result")
                    || list.recovered
                    || self.attribute_ignored(list, attribute.index)
                    || super::catalog::rule(
                        list.syntax,
                        attribute.namespace,
                        attribute.name,
                        self.context.configuration,
                    )
                    .is_none()
                {
                    continue;
                }
                let message = self.discard_message(attribute.arguments);
                if attribute.name == "nodiscard" && marks.standard.is_none() {
                    marks.standard = Some(Reason(message));
                }
                if marks.clang.is_none() {
                    let spelling = match attribute.namespace {
                        | Some(namespace) if list.syntax == AttributeSyntax::Standard =>
                            crate::diagnostics::format_in!(
                                self.scratch,
                                "{namespace}::{}",
                                attribute.name
                            ),
                        | _ => attribute.name,
                    };
                    marks.clang = Some(ClangMark {
                        spelling: self.context.string_cache.intern(spelling),
                        message,
                    });
                }
                any = true;
            }
        }
        any.then_some(marks)
    }

    /// The reason a string argument gives, or none.
    fn discard_message(
        &mut self,
        arguments: Option<&[crate::translation_phases::preprocessing::Token]>,
    ) -> Option<StringCacheId> {
        let arguments = arguments?;
        let mut text: Option<&str> = None;
        for token in arguments {
            let TokenType::String(StringTokenType::String(id)) = token.kind else {
                return None;
            };
            let part = self.context.literal_text_in(self.scratch, id, false)?;
            text = Some(match text {
                | None => part,
                | Some(previous) =>
                    crate::diagnostics::format_in!(self.scratch, "{previous}{part}"),
            });
        }
        text.map(|text| self.context.string_cache.intern(text))
    }
}

/// `text` as GCC prints a string constant (`%E`): in double quotes, with
/// `"` and `\` escaped and other control characters in octal.
fn gcc_string<'a>(text: &str, arena: &'a Bump) -> &'a str {
    let mut out = crate::util::bump::ArenaString::new_in(arena);
    out.push('"');
    for character in text.chars() {
        match character {
            | '"' => out.push_str("\\\""),
            | '\\' => out.push_str("\\\\"),
            | '\n' => out.push_str("\\n"),
            | '\t' => out.push_str("\\t"),
            | character if character.is_control() => out.push_str(crate::diagnostics::format_in!(
                arena,
                "\\{:03o}",
                character as u32
            )),
            | character => out.push(character),
        }
    }
    out.push('"');
    out.into_str()
}

/// The attributes of one function or tag.
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    /// The standard `nodiscard`, which GCC's front end reads.
    standard: Option<Reason>,
    /// The first attribute Clang reads (`nodiscard` or `warn_unused_result`).
    clang:    Option<ClangMark>,
    /// Where GCC notes the function: its latest declaration, or an earlier
    /// definition (`merge_decls`).
    gcc_note: Option<SourceVectors>,
    defined:  bool,
}

impl Marks {
    fn merge(&mut self, written: Self, declared: SourceVectors, defines: bool) {
        self.standard = self.standard.or(written.standard);
        self.clang = self.clang.or(written.clang);
        self.redeclare(declared, defines);
    }

    fn redeclare(&mut self, declared: SourceVectors, defines: bool) {
        if declared.length() != 0 && (defines || !self.defined) {
            self.gcc_note = Some(declared);
            self.defined |= defines;
        }
    }
}

/// The reason a `nodiscard` gives, if it gives one.
#[derive(Clone, Copy, Debug)]
struct Reason(Option<StringCacheId>);

/// The attribute Clang names: its spelling and its reason.
#[derive(Clone, Copy, Debug)]
struct ClangMark {
    spelling: StringCacheId,
    message:  Option<StringCacheId>,
}

/// The attributes recorded so far.
pub(in crate::translation_phases::semantic_analysis) struct DiscardState<'s> {
    /// By entity ([`super::super::facts::EntityId`]).
    functions:    ArenaMap<'s, usize, Marks>,
    /// Clang's, by declaration, as `availability.rs` keeps them.
    declarations: ArenaMap<'s, usize, Marks>,
    latest:       ArenaMap<'s, usize, (usize, Marks)>,
    file_scope:   ArenaMap<'s, usize, Marks>,
    tags:         ArenaMap<'s, usize, Marks>,
}

impl<'s> DiscardState<'s> {
    pub(in crate::translation_phases::semantic_analysis) fn new(scratch: &'s Bump) -> Self {
        Self {
            functions:    ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            declarations: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            latest:       ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            file_scope:   ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            tags:         ArenaMap::with_hasher_in(FxBuildHasher, scratch),
        }
    }
}
