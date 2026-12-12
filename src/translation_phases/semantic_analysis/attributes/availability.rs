//! The `deprecated` and `unavailable` attributes: a warning
//! (`-Wdeprecated-declarations`) or an error at each use of a declaration
//! that carries one, with a note at the declaration, in each compiler's words
//! and at each compiler's place.
//!
//! An attribute is recorded where its declaration's attributes apply: on an
//! entity (a function, an object, a parameter, a typedef, an enumerator), a
//! tag or a member. Each use asks one map, and only while some declaration
//! of the unit has been marked, so a unit with no such attribute pays one
//! comparison per name.
//!
//! The two compilers part on where and how often:
//!
//! - Clang reports at the name used. A use inside a declaration that is itself
//!   deprecated or unavailable is silent: its specifiers (decided by the first
//!   declarator of a declaration), its declarator and its initializer, the body
//!   of such a function, the members of such a record
//!   (`ShouldDiagnoseAvailabilityInContext` in `SemaAvailability.cpp`, delayed
//!   through `DelayedDiagnosticPool`). A deprecated use is silent in an
//!   unavailable declaration as well, an unavailable use only there.
//! - GCC reports at its `input_location`, which the first token of each line
//!   moves as the parser's lexer reads it (one token past a name it is looking
//!   up, `build_external_ref`, and none past a member's name,
//!   `build_component_ref`), and the name after a structure's, union's or
//!   enumeration's keyword (`c_parser_struct_or_union_specifier`,
//!   `c_parser_enum_specifier`). A typedef or tag in a declaration's specifiers
//!   is reported once per declarator (`grokdeclarator`), unless the specifiers
//!   or that declarator's trailing attributes say `deprecated` or `unavailable`
//!   (`start_decl`); parameters, members and type names never are. Uses in a
//!   deprecated function are reported. The note is at the latest declaration,
//!   or an earlier definition (`merge_decls`), and a typedef's type has none.
//!
//! Both compilers report a use in `sizeof`, `typeof` and other operands that
//! are not evaluated, and in code that never runs.
//!
//! C23: §6.7.13.5 paragraphs 1-6, pp. 145-146; PDF pp. 158-159
//! (`deprecated`; paragraph 6 recommends the diagnostic, outside the context
//! of a related deprecated entity).
//! GNU extension: GCC manual, "Common Function Attributes", "Common Variable
//! Attributes" and "Common Type Attributes" (`deprecated`, `unavailable`).
//! Clang extension: Clang Attributes Reference (`deprecated`,
//! `unavailable`).

use rustc_hash::FxBuildHasher;

use super::super::{
    Analyzer,
    Namespace,
    SemanticErrorKind,
};
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            AttributeSyntax,
            SpecifierExtension,
            declaration_syntax::{
                Declarator,
                DirectDeclarator,
                TypeSpecifiers,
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
            ArenaSet,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Reports the use of the ordinary identifier `binding`, at `name`, the
    /// identifier as an expression names it.
    /// C99: §6.5.1p2, p. 69; PDF p. 81.
    pub(in crate::translation_phases::semantic_analysis) fn check_identifier_availability(
        &mut self,
        binding: usize,
        name: crate::translation_phases::parsing::syntax::Identifier,
    ) {
        // A name no declaration marked costs one lookup of the name.
        if !self.attributes.availability.names.contains(&name.name) {
            return;
        }
        // Clang's overloads report an unavailable candidate once chosen.
        if self
            .function_extensions
            .function(binding)
            .is_some_and(|contract| contract.overloadable)
        {
            return;
        }
        let entity = self.entity_of(binding).0;
        let Some(&marks) = self.attributes.availability.entities.get(&entity) else {
            return;
        };
        let site = if self.gcc_rules() {
            // The lexer has read the token after the name, which the parser
            // looks at to tell a call (`c_parser_postfix_expression`).
            let next = self
                .context
                .following_token_vector(name.source_vectors)
                .unwrap_or(name.source_vectors);
            self.gcc_use_location(next)
        } else {
            name.source_vectors
        };
        let declared = self.bindings[binding].name.source_vectors;
        self.report_availability(
            marks,
            name.name,
            site,
            Some(declared),
            name.source_vectors,
            name.source_vectors,
        );
    }

    /// Reports the use of member `name` of `tag`, at `member`, the name the
    /// member access writes.
    /// C99: §6.5.2.3p1-2, p. 72; PDF p. 84.
    pub(in crate::translation_phases::semantic_analysis) fn check_member_availability(
        &mut self,
        tag: usize,
        member: crate::translation_phases::parsing::syntax::Identifier,
    ) {
        let Some(&marks) = self
            .attributes
            .availability
            .members
            .get(&(tag, member.name))
        else {
            return;
        };
        let site = if self.gcc_rules() {
            self.gcc_use_location(member.source_vectors)
        } else {
            member.source_vectors
        };
        self.report_availability(
            marks,
            member.name,
            site,
            None,
            member.source_vectors,
            member.source_vectors,
        );
    }

    /// Notes that type specifiers name the typedef `binding` at `name`, which
    /// is reported for each declarator they declare.
    /// C99: §6.7.7p3, p. 123; PDF p. 135.
    pub(in crate::translation_phases::semantic_analysis) fn note_typedef_availability(
        &mut self,
        binding: usize,
        name: crate::translation_phases::parsing::syntax::Identifier,
    ) {
        if !self.attributes.availability.names.contains(&name.name) {
            return;
        }
        let entity = self.entity_of(binding).0;
        if let Some(&marks) = self.attributes.availability.entities.get(&entity) {
            _ = self.attributes.availability.specifiers.insert(
                name.source_vectors,
                SpecifierUse {
                    marks,
                    name: name.name,
                    site: name.source_vectors,
                    reported: false,
                },
            );
        }
    }

    /// A structure, union or enumeration specifier that names `tag` at
    /// `name`: records the attributes it writes, moves GCC's
    /// `input_location`, and notes the tag's use for its declarators.
    /// C99: §6.7.2.3p1-3, pp. 106-107; PDF pp. 118-119.
    pub(in crate::translation_phases::semantic_analysis) fn tag_availability(
        &mut self,
        tag: usize,
        name: Option<crate::translation_phases::parsing::syntax::Identifier>,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
        define: bool,
    ) {
        let Some(name) = name else {
            return;
        };
        self.attributes.availability.gcc_tag = Some(name.source_vectors);
        if let Some(found) =
            self.tag_written(|analyzer| analyzer.written_availability(attributes, None))
        {
            let marks = self.attributes.availability.tags.entry(tag).or_default();
            marks.merge(found, name.source_vectors, define);
            marks.tag = true;
        } else if define && let Some(marks) = self.attributes.availability.tags.get_mut(&tag) {
            marks.redeclare(name.source_vectors, true);
        }
        if let Some(&marks) = self.attributes.availability.tags.get(&tag) {
            _ = self.attributes.availability.specifiers.insert(
                name.source_vectors,
                SpecifierUse {
                    marks,
                    name: name.name,
                    site: name.source_vectors,
                    reported: false,
                },
            );
        }
    }

    /// Records the attributes a declaration writes on `subject`, whose
    /// written name is `declared`, and moves GCC's note to it.
    pub(super) fn subject_availability(
        &mut self,
        subject: super::Subject,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
        defines: bool,
    ) {
        let found = self.written_availability(specifiers, declarator);
        match subject {
            | super::Subject::Function { binding, .. }
            | super::Subject::Object { binding, .. }
            | super::Subject::Typedef(Some(binding))
            | super::Subject::Parameter(Some(binding)) => {
                let name = self.bindings[binding].name;
                if found.is_none() && !self.attributes.availability.names.contains(&name.name) {
                    return;
                }
                let entity = self.entity_of(binding).0;
                match found {
                    | Some(found) => {
                        _ = self.attributes.availability.names.insert(name.name);
                        self.attributes
                            .availability
                            .entities
                            .entry(entity)
                            .or_default()
                            .merge(found, name.source_vectors, defines);
                    },
                    | None =>
                        if let Some(marks) = self.attributes.availability.entities.get_mut(&entity)
                        {
                            marks.redeclare(name.source_vectors, defines);
                        },
                }
            },
            | super::Subject::Member(Some((tag, name, _))) =>
                if let Some(found) = found {
                    self.attributes
                        .availability
                        .members
                        .entry((tag, name.name))
                        .or_default()
                        .merge(found, name.source_vectors, true);
                },
            | _ => {},
        }
    }

    /// A parameter's definition binding continues its prototype binding,
    /// whose attributes it keeps.
    /// C99: §6.9.1p9, p. 142; PDF p. 154.
    pub(in crate::translation_phases::semantic_analysis) fn inherit_availability(
        &mut self,
        prototype: usize,
        parameter: usize,
    ) {
        if let Some(&marks) = self.attributes.availability.entities.get(&prototype) {
            _ = self
                .attributes
                .availability
                .entities
                .insert(parameter, marks);
        }
    }

    /// The name of an enumerator moves GCC's `input_location` too
    /// (`c_parser_enum_specifier`).
    pub(in crate::translation_phases::semantic_analysis) fn note_gcc_enumerator(
        &mut self,
        name: crate::translation_phases::parsing::syntax::Identifier,
    ) {
        self.attributes.availability.gcc_tag = Some(name.source_vectors);
    }

    /// Records the attributes a member's specifiers write, which apply to
    /// each of its declarators.
    /// C99: §6.7.2.1p1, p. 101; PDF p. 113.
    pub(in crate::translation_phases::semantic_analysis) fn member_specifier_availability(
        &mut self,
        member: Option<(
            usize,
            crate::translation_phases::parsing::syntax::Identifier,
            super::super::TypeId,
        )>,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        if specifiers.is_none() {
            return;
        }
        self.subject_availability(super::Subject::Member(member), specifiers, None, true);
    }

    /// Records the attributes enumerator `binding`, written at `name`, has.
    /// C99: §6.7.2.2p3, p. 105; PDF p. 117.
    pub(in crate::translation_phases::semantic_analysis) fn enumerator_availability(
        &mut self,
        binding: usize,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        if let Some(found) =
            self.tag_written(|analyzer| analyzer.written_availability(attributes, None))
        {
            let name = self.bindings[binding].name;
            _ = self.attributes.availability.names.insert(name.name);
            self.attributes
                .availability
                .entities
                .entry(binding)
                .or_default()
                .merge(found, name.source_vectors, true);
        }
    }

    /// Reports the typedef or tag that `specifiers` name, if marked, for a
    /// declarator they declare, which ends at `end`: GCC for each one unless
    /// `gcc_exempt` (its declaration says `deprecated` or `unavailable`), and
    /// Clang for the first alone, unless `clang_own`, the attributes of the
    /// declaration that first declarator makes, or a declaration around it
    /// says so.
    pub(in crate::translation_phases::semantic_analysis) fn report_specifier_availability(
        &mut self,
        specifiers: TypeSpecifiers<'tu>,
        end: SourceVectors,
        clang_own: Level,
        gcc_exempt: Level,
    ) {
        if self.attributes.availability.specifiers.is_empty() {
            return;
        }
        let key = match specifiers {
            | TypeSpecifiers::TypedefName(name) => name.source_vectors,
            | TypeSpecifiers::StructOrUnion(record) => match record.identifier {
                | Some(name) => name.source_vectors,
                | None => return,
            },
            | TypeSpecifiers::Enum(enumeration) => match enumeration.name {
                | Some(name) => name.source_vectors,
                | None => return,
            },
            | _ => return,
        };
        let Some(&found) = self.attributes.availability.specifiers.get(&key) else {
            return;
        };
        if self.gcc_rules() {
            if gcc_exempt >= found.marks.level()
                || (gcc_exempt == Level::Deprecated && found.marks.unavailable.is_none())
            {
                return;
            }
            // The lexer has read the token after the declarator, which ends
            // it, when `grokdeclarator` runs.
            let last = Context::last_source_vector(end);
            let next = self.context.following_token_vector(last).unwrap_or(last);
            let site = self.gcc_use_location(next);
            // A definition's own specifiers and parameters come before GCC
            // starts compiling it (`start_function`).
            let anchor = if self.functions.current.is_some() {
                last
            } else {
                SourceVectors::default()
            };
            self.report_specifier_marks(found, site, anchor, last);
            return;
        }
        if found.reported {
            return;
        }
        if let Some(entry) = self.attributes.availability.specifiers.get_mut(&key) {
            entry.reported = true;
        }
        let outer = self.attributes.availability.context();
        // Clang reports the specifiers once the declarator is complete,
        // after what it reported in the declarator.
        let order = super::super::errors::ReportOrder::After(Context::last_source_vector(end));
        self.with_availability_level(clang_own.max(outer), |analyzer| {
            analyzer.with_report_order(order, |analyzer| {
                analyzer.report_specifier_marks(found, found.site, found.site, found.site);
            });
        });
    }

    /// [`Self::report_specifier_availability`] for declarator `declarator`
    /// of a declaration or function definition with specifiers
    /// `specifiers`.
    /// C99: §6.7p2, p. 97; PDF p. 109.
    pub(in crate::translation_phases::semantic_analysis) fn declarator_specifier_availability(
        &mut self,
        specifiers: crate::translation_phases::parsing::declaration_syntax::DeclarationSpecifiers<
            'tu,
        >,
        declarator: Declarator<'tu>,
    ) {
        if self.attributes.availability.specifiers.is_empty() {
            return;
        }
        let gcc = self.gcc_rules();
        let own = self.written_level(specifiers.extensions, Some(declarator), gcc);
        let (clang_own, gcc_exempt) = if gcc {
            (Level::None, own)
        } else {
            (own, Level::None)
        };
        self.report_specifier_availability(
            specifiers.type_specifiers,
            declarator.source_vectors,
            clang_own,
            gcc_exempt,
        );
    }

    fn report_specifier_marks(
        &mut self,
        found: SpecifierUse,
        site: SourceVectors,
        anchor: SourceVectors,
        settings_at: SourceVectors,
    ) {
        let mut marks = found.marks;
        if self.gcc_rules() {
            // GCC notes a tag's declaration and not a typedef's.
            marks.gcc_note = marks.gcc_note.filter(|_| marks.tag);
        }
        self.report_availability(marks, found.name, site, None, anchor, settings_at);
    }

    /// Runs `report` with Clang's context at least `level`.
    fn with_availability_level(&mut self, level: Level, report: impl FnOnce(&mut Self)) {
        self.attributes.availability.contexts.push(level);
        report(self);
        _ = self.attributes.availability.contexts.pop();
    }

    /// The level of a declaration's own attributes: under GCC's rules, its
    /// specifiers' and the GNU attributes after its declarator
    /// (`start_decl`), and under Clang's, every one it writes.
    pub(in crate::translation_phases::semantic_analysis) fn written_level(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
        gcc: bool,
    ) -> Level {
        if specifiers.is_none() && declarator.is_none_or(|d| !super::written_on(None, d)) {
            return Level::None;
        }
        let lists = if gcc {
            let mut lists = self.declaration_attribute_lists(specifiers, None);
            if let Some(declarator) = declarator {
                for direct in declarator.kind {
                    if let DirectDeclarator::Attributes(list) = *direct
                        && list.syntax != AttributeSyntax::Standard
                    {
                        lists.push(list);
                    }
                }
            }
            lists
        } else {
            self.entity_attribute_lists(specifiers, declarator)
        };
        let mut level = Level::None;
        for list in lists {
            for attribute in self.written_attributes(list) {
                let written = match attribute.name {
                    | "deprecated" => Level::Deprecated,
                    | "unavailable" => Level::Unavailable,
                    | _ => continue,
                };
                if super::catalog::rule(
                    list.syntax,
                    attribute.namespace,
                    attribute.name,
                    self.context.configuration,
                )
                .is_some()
                {
                    level = level.max(written);
                }
            }
        }
        level
    }

    /// Runs `read` on attributes written in a tag's or an enumerator's own
    /// place, where every list marks it.
    pub(super) fn tag_written<R>(&mut self, read: impl FnOnce(&mut Self) -> R) -> R {
        let start = std::mem::take(&mut self.attributes.availability.specifiers_start);
        let result = read(self);
        self.attributes.availability.specifiers_start = start;
        result
    }

    /// The attribute lists of a declaration that appertain to what it
    /// declares: its specifiers', a GNU list after a declarator, and a
    /// standard one right after the identifier. A standard list after a
    /// function's parameters or an array's bound, or among a pointer's
    /// qualifiers, appertains to that type.
    /// C23: §6.7.7.1 paragraph 5, p. 127; PDF p. 140 (the sequence after the
    /// identifier appertains to the entity declared); §6.7.7.4 paragraph 4,
    /// p. 130; PDF p. 143 (the one after a parameter list, to the function
    /// type).
    pub(super) fn entity_attribute_lists(
        &self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> ArenaVec<'s, &'tu crate::translation_phases::parsing::AttributeSpecifier<'tu>> {
        let mut lists = self.declaration_attribute_lists(specifiers, None);
        // A standard list after a type specifier appertains to the type
        // (C23 §6.7.2p6); only those before every specifier mark the entity.
        let start = self.attributes.availability.specifiers_start;
        if start.length() != 0 {
            lists.retain(|list| {
                list.syntax != AttributeSyntax::Standard
                    || Context::token_before(start, list.source_vectors).is_none_or(|before| {
                        let vector = self.context.file_vector(before);
                        self.context
                            .source_text(vector.source_file_index)
                            .and_then(|text| text.get(vector.index as usize..vector.end()))
                            == Some("]")
                    })
            });
        }
        let mut pending = ArenaVec::new_in(self.scratch);
        pending.extend(declarator);
        while let Some(declarator) = pending.pop() {
            let mut after_identifier = false;
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Attributes(list) => {
                        if list.syntax != AttributeSyntax::Standard || after_identifier {
                            lists.push(list);
                        }
                    },
                    | DirectDeclarator::Parenthesized(group) => pending.push(group.declarator),
                    | _ => {},
                }
                after_identifier = matches!(direct, DirectDeclarator::Identifier(_))
                    || (after_identifier && matches!(direct, DirectDeclarator::Attributes(_)));
            }
        }
        lists
    }

    /// The `deprecated` and `unavailable` attributes `specifiers` and
    /// `declarator` write, in the spellings the selected mode knows.
    fn written_availability(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> Option<Marks> {
        if specifiers.is_none() && declarator.is_none_or(|d| !super::written_on(None, d)) {
            return None;
        }
        let mut marks = Marks::default();
        let mut any = false;
        for list in self.entity_attribute_lists(specifiers, declarator) {
            for attribute in self.written_attributes(list) {
                let unavailable = match attribute.name {
                    | "deprecated" => false,
                    | "unavailable" => true,
                    | _ => continue,
                };
                if list.recovered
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
                // Clang's attribute begins at its scope (`gnu::`).
                let attribute_site = attribute
                    .namespace
                    .and_then(|_| {
                        list.tokens[..attribute.index.min(list.tokens.len())]
                            .iter()
                            .rev()
                            .find(|token| {
                                !matches!(self.context.string_cache.at(token.contents), ":" | "::")
                            })
                    })
                    .map_or(attribute.source, |token| token.source_vectors);
                let mark = Mark {
                    message:   self.availability_message(attribute.arguments),
                    attribute: attribute_site,
                };
                if unavailable {
                    marks.unavailable = Some(mark);
                } else {
                    marks.deprecated = Some(mark);
                }
                any = true;
            }
        }
        any.then_some(marks)
    }

    /// The message an attribute's string argument gives, or none for an
    /// argument that is not one ordinary string literal or a concatenation
    /// of them, whose fault the attribute pass reports.
    fn availability_message(
        &mut self,
        arguments: Option<&[crate::translation_phases::preprocessing::Token]>,
    ) -> Option<StringCacheId> {
        let arguments = arguments?;
        if arguments.is_empty() {
            return None;
        }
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
        // Neither compiler writes an empty message.
        text.filter(|text| !text.is_empty())
            .map(|text| self.context.string_cache.intern(text))
    }

    /// Reports a use of what `marks` mark, named `name`, at `site`, inside
    /// the function `anchor` is in (none when empty), under the settings at
    /// `settings_at`, the token that uses it. Clang notes an unavailable
    /// entity at `declared`, the declaration the use found.
    fn report_availability(
        &mut self,
        marks: Marks,
        name: StringCacheId,
        site: SourceVectors,
        declared: Option<SourceVectors>,
        anchor: SourceVectors,
        settings_at: SourceVectors,
    ) {
        let gcc = self.gcc_rules();
        let context = if gcc {
            Level::None
        } else {
            self.attributes.availability.context()
        };
        let (mark, unavailable) = match (marks.unavailable, marks.deprecated) {
            | (Some(mark), _) if context < Level::Unavailable => (mark, true),
            | (None, Some(mark)) if context == Level::None => (mark, false),
            | _ => return,
        };
        let spelled = self.context.string_cache.at(name);
        let state = if unavailable {
            "unavailable"
        } else {
            "deprecated"
        };
        let text = match mark.message {
            // GCC escapes the message (`escaped_string`); Clang writes it.
            | Some(message) if gcc => crate::diagnostics::format_in!(
                self.scratch,
                "'{spelled}' is {state}: {}",
                gcc_escaped(self.context.string_cache.at(message), self.scratch)
            ),
            | Some(message) => crate::diagnostics::format_in!(
                self.scratch,
                "'{spelled}' is {state}: {}",
                self.context.string_cache.at(message)
            ),
            | None => crate::diagnostics::format_in!(self.scratch, "'{spelled}' is {state}"),
        };
        let note = if gcc {
            marks.gcc_note.map(|place| {
                (
                    place,
                    crate::diagnostics::format_in!(self.scratch, "declared here"),
                )
            })
        } else {
            // Clang notes a deprecated declaration at its attribute and an
            // unavailable one at its name (`DoEmitAvailabilityWarning`).
            let place = if unavailable {
                declared.unwrap_or(marks.declared)
            } else {
                mark.attribute
            };
            Some((
                place,
                crate::diagnostics::format_in!(
                    self.scratch,
                    "'{spelled}' has been explicitly marked {state} here"
                ),
            ))
        };
        let text = self.context.string_cache.intern(text);
        let mut related = super::super::RelatedNotes::default();
        if let Some((place, words)) = note {
            related.notes[0] = Some((place, self.context.string_cache.intern(words)));
        }
        // GCC names the function it is compiling, though the first token of
        // a line may come before the function's name.
        let function = if gcc && anchor.length() != 0 {
            self.context.file_location(anchor)
        } else {
            SourceVectors::default()
        };
        let outer = std::mem::replace(&mut self.function_anchor, function);
        self.with_related_notes(related, |analyzer| {
            if unavailable {
                analyzer.error_with_notes(SemanticErrorKind::Unavailable, site, Some(text));
            } else {
                // The settings are those where the name is used: GCC's place
                // is a token the line began with, which is not read as a
                // place in the pragma regions.
                analyzer.group_diagnostic_read_at(
                    DiagnosticGroup::DeprecatedDeclarations,
                    SemanticErrorKind::Deprecated,
                    site,
                    Some(text),
                    None,
                    settings_at,
                );
            }
        });
        self.function_anchor = outer;
    }

    /// GCC's `input_location` once its lexer has read `last`: the first
    /// token of that line, unless a tag's name on the line came later.
    fn gcc_use_location(&mut self, last: SourceVectors) -> SourceVectors {
        let line = self.context.first_token_on_line(last);
        if let Some(tag) = self.attributes.availability.gcc_tag
            && tag.length() != 0
            && line.length() != 0
        {
            let tag_vector = self.context.file_vector(tag).clone();
            let line_vector = self.context.first_source_vector(line).clone();
            let last_vector = self.context.file_vector(last).clone();
            if tag_vector.source_file_index == line_vector.source_file_index
                && tag_vector.source_file_index == last_vector.source_file_index
                && tag_vector.index > line_vector.index
                && tag_vector.index <= last_vector.index
            {
                return self.context.file_location(tag);
            }
        }
        line
    }

    fn gcc_rules(&self) -> bool {
        self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
    }

    /// Clang's context for the declaration whose specifiers are analyzed
    /// next, decided by its first declarator, or for a function definition;
    /// GCC has none.
    pub(in crate::translation_phases::semantic_analysis) fn declaration_availability_level(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> Level {
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang {
            return Level::None;
        }
        let mut level = self.written_level(specifiers, declarator, false);
        // A redeclaration takes the attributes of the one it redeclares.
        if let Some(name) = declarator.and_then(Declarator::identifier)
            && self.attributes.availability.names.contains(&name.name)
            && let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
            && entry.scope == self.scope
        {
            let entity = self.entity_of(entry.binding).0;
            if let Some(marks) = self.attributes.availability.entities.get(&entity) {
                level = level.max(marks.level());
            }
        }
        level
    }

    /// Enters, replaces or leaves a context of Clang's.
    pub(in crate::translation_phases::semantic_analysis) fn availability_work(
        &mut self,
        work: AvailabilityWork,
    ) {
        let state = &mut self.attributes.availability;
        match work {
            | AvailabilityWork::Enter(level) => {
                let level = level.max(state.context());
                state.contexts.push(level);
            },
            | AvailabilityWork::Replace(level) => {
                let outer = state
                    .contexts
                    .len()
                    .checked_sub(2)
                    .map_or(Level::None, |index| state.contexts[index]);
                if let Some(top) = state.contexts.last_mut() {
                    *top = level.max(outer);
                }
            },
            | AvailabilityWork::Leave => _ = state.contexts.pop(),
        }
    }

    /// The level a tag's attributes give the record or enumeration being
    /// defined, for Clang's context.
    pub(in crate::translation_phases::semantic_analysis) fn tag_availability_level(
        &self,
        tag: usize,
    ) -> Level {
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang {
            return Level::None;
        }
        self.attributes
            .availability
            .tags
            .get(&tag)
            .map_or(Level::None, Marks::level)
    }
}

/// `text` as GCC's `escaped_string::escape` writes it: each byte that is not
/// printable ASCII as `\a`, `\b`, `\f`, `\n`, `\r`, `\t`, `\v` or `\?`.
fn gcc_escaped<'a>(text: &'a str, arena: &'a Bump) -> &'a str {
    if text
        .bytes()
        .all(|byte| byte.is_ascii_graphic() || byte == b' ')
    {
        return text;
    }
    let mut out = crate::util::bump::ArenaString::new_in(arena);
    for byte in text.bytes() {
        match byte {
            | b' ' | b'!'..=b'~' => out.push(char::from(byte)),
            | 0x07 => out.push_str("\\a"),
            | 0x08 => out.push_str("\\b"),
            | 0x0C => out.push_str("\\f"),
            | b'\n' => out.push_str("\\n"),
            | b'\r' => out.push_str("\\r"),
            | b'\t' => out.push_str("\\t"),
            | 0x0B => out.push_str("\\v"),
            | _ => out.push_str("\\?"),
        }
    }
    out.into_str()
}

/// What enters or leaves one of Clang's contexts.
#[derive(Clone, Copy, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum AvailabilityWork {
    Enter(Level),
    /// Replaces the innermost context, as each declarator of a declaration
    /// is its own.
    Replace(Level),
    Leave,
}

/// How strongly a declaration is marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::translation_phases::semantic_analysis) enum Level {
    #[default]
    None,
    Deprecated,
    Unavailable,
}

/// The marks one entity, tag or member has.
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    deprecated:  Option<Mark>,
    unavailable: Option<Mark>,
    /// The name of the declaration that wrote the latest attribute.
    declared:    SourceVectors,
    /// Where GCC notes the declaration: the latest one, or an earlier
    /// definition (`merge_decls`).
    gcc_note:    Option<SourceVectors>,
    /// Whether `gcc_note` is a definition, which later declarations leave.
    defined:     bool,
    /// Whether these are a tag's, whose declaration GCC notes.
    tag:         bool,
}

impl Marks {
    fn level(&self) -> Level {
        if self.unavailable.is_some() {
            Level::Unavailable
        } else if self.deprecated.is_some() {
            Level::Deprecated
        } else {
            Level::None
        }
    }

    /// Takes the attributes a declaration at `declared` writes; a later one
    /// replaces an earlier one's message.
    fn merge(&mut self, written: Self, declared: SourceVectors, defines: bool) {
        self.deprecated = written.deprecated.or(self.deprecated);
        self.unavailable = written.unavailable.or(self.unavailable);
        self.declared = declared;
        self.redeclare(declared, defines);
    }

    fn redeclare(&mut self, declared: SourceVectors, defines: bool) {
        if defines || !self.defined {
            self.gcc_note = Some(declared);
            self.defined |= defines;
        }
    }
}

/// One `deprecated` or `unavailable` attribute.
#[derive(Clone, Copy, Debug)]
struct Mark {
    message:   Option<StringCacheId>,
    /// The attribute's name, where Clang notes a deprecated declaration.
    attribute: SourceVectors,
}

/// A marked typedef or tag a type specifier names, until its declarators
/// are known.
#[derive(Clone, Copy, Debug)]
struct SpecifierUse {
    marks:    Marks,
    name:     StringCacheId,
    site:     SourceVectors,
    /// Whether Clang, which reports it once, has.
    reported: bool,
}

/// The attributes recorded so far, and the contexts uses are in.
pub(in crate::translation_phases::semantic_analysis) struct AvailabilityState<'s> {
    /// By entity ([`super::super::facts::EntityId`]), or by binding for an
    /// enumerator.
    entities: ArenaMap<'s, usize, Marks>,
    /// The names of the marked entities, which a use asks first.
    names: ArenaSet<'s, StringCacheId>,
    tags: ArenaMap<'s, usize, Marks>,
    members: ArenaMap<'s, (usize, StringCacheId), Marks>,
    /// Marked typedefs and tags named by type specifiers, by the name.
    specifiers: ArenaMap<'s, SourceVectors, SpecifierUse>,
    /// Clang's contexts, innermost last, each at least as strong as the
    /// one around it.
    contexts: ArenaVec<'s, Level>,
    /// The latest name after a structure's, union's or enumeration's
    /// keyword, which moved GCC's `input_location`.
    gcc_tag: Option<SourceVectors>,
    /// Where the specifiers of the declaration whose attributes apply begin.
    pub(in crate::translation_phases::semantic_analysis) specifiers_start: SourceVectors,
}

impl<'s> AvailabilityState<'s> {
    pub(in crate::translation_phases::semantic_analysis) fn new(scratch: &'s Bump) -> Self {
        Self {
            entities:         ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            names:            ArenaSet::with_hasher_in(FxBuildHasher, scratch),
            tags:             ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            members:          ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            specifiers:       ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            contexts:         ArenaVec::new_in(scratch),
            gcc_tag:          None,
            specifiers_start: SourceVectors::default(),
        }
    }

    fn context(&self) -> Level {
        self.contexts.last().copied().unwrap_or_default()
    }
}
