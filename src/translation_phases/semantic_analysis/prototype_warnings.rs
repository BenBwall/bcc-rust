//! `-Wstrict-prototypes`, `-Wmissing-prototypes` and GCC's
//! `-Wmissing-declarations`: function declarators without a prototype, and
//! external function definitions no earlier file-scope declaration gives a
//! prototype. GCC enables them only by name; Clang's `-pedantic` enables
//! `-Wstrict-prototypes`, which holds `-Wdeprecated-non-prototype`. Neither
//! reports a declarator without a prototype in C23, which has none, and only
//! Clang reports a missing prototype there. A redeclaration keeps the
//! prototype of the composite type (C99 §6.2.7p4).
//!
//! [`Analyzer::non_prototype_declarator`] runs for each function declarator
//! as its type is derived, [`Analyzer::function_declared`] as each function
//! declaration is bound, [`Analyzer::definition_prototype_warnings`] once a
//! definition's declarator is, and [`Analyzer::finish_missing_prototype`]
//! when Clang finishes the body.
//!
//! GCC reports a declarator without a prototype in `grokparms`
//! (`c-decl.cc`) at `input_location`, unless it is a definition's own, and a
//! definition in `start_function`, at its name, before the body: first a
//! definition without a prototype that no earlier prototype covers
//! (`-Wstrict-prototypes`), else an external one, neither `main` nor
//! `inline`, without an earlier prototype (`-Wmissing-prototypes`), else
//! one without an earlier declaration (`-Wmissing-declarations`). Clang
//! reports every `()` declarator at its `(` (`GetFullTypeForDeclarator`)
//! and the missing prototype at the name once the body is finished
//! (`ActOnFinishFunctionBody`, after the unused parameters), with a note at
//! the earlier declaration without a prototype or one suggesting `static`.
//! Both report a declarator once its `)` was read, GCC once the token after
//! it was, so a directive inside the declarator comes first.
//!
//! C99: §6.7.5.3p14, p. 119; PDF p. 131 (an empty list declares no
//! prototype); §6.11.6, p. 163; PDF p. 175 (obsolescent).

use super::{
    Analyzer,
    FunctionDefinition,
    Linkage,
    ReportOrder,
    SemanticErrorKind,
    types::{
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::{
        CStandard,
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        Context,
        SourceVectors,
        parsing::declaration_syntax::DirectDeclarator,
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
    /// The function declarator `direct`, of the declarator spelled at
    /// `source`, derived without a prototype: `()` before C23. GCC words it
    /// unless it is the declarator of the definition being declared, which
    /// [`Self::definition_prototype_warnings`] reports instead.
    pub(super) fn non_prototype_declarator(
        &mut self,
        direct: &'tu DirectDeclarator<'tu>,
        source: SourceVectors,
    ) {
        let group = DiagnosticGroup::StrictPrototypes;
        if self.context.configuration.standard() >= CStandard::C23
            || self.tainted
            || self.context.group_severity(group, source).is_none()
        {
            return;
        }
        let (parentheses, closing) = self.empty_parentheses(source);
        // Both compilers report once the declarator is complete: Clang at
        // its `(` (`GetFullTypeForDeclarator`), GCC at `input_location`
        // after the `)` (`grokparms`).
        if self.context.configuration.compiler_identity().rules() != RuleSet::Gcc {
            let words =
                "a function declaration without a prototype is deprecated in all versions of C";
            self.with_report_order(ReportOrder::ReadAt(closing), |analyzer| {
                analyzer.prototype_warning(group, parentheses, words, PrototypeNote::None, None);
            });
            return;
        }
        if self.prototype_warnings.definition_declarator == Some(std::ptr::from_ref(direct).addr())
        {
            return;
        }
        // GCC's place is earlier on the line than what it has read, the
        // token after the `)`, which its parser peeks at before it builds
        // the declarator.
        let read = self
            .context
            .following_token_vector(closing)
            .unwrap_or(closing);
        let site = self.gcc_line_location(read);
        self.with_report_order(ReportOrder::ReadAt(read), |analyzer| {
            analyzer.prototype_warning(
                group,
                site,
                "function declaration isn't a prototype",
                PrototypeNote::None,
                None,
            );
        });
    }

    /// Records the function declaration `index`, of type `ty`, just bound:
    /// the latest declaration of its name at file scope is what decides
    /// whether a definition has an earlier prototype, in both compilers
    /// (GCC's `lookup_name_in_scope` of the file scope, Clang's previous
    /// declarations outside any function).
    pub(super) fn function_declared(&mut self, index: usize, ty: TypeId, definition: bool) {
        let name = self.bindings[index].name.name;
        let earlier = self.prototype_warnings.file_scope.get(&name).copied();
        if definition {
            self.prototype_warnings.earlier = earlier;
        }
        if self.scope == 0 {
            // A redeclaration takes the composite type, so a prototype once
            // declared stays visible (C99 §6.2.7p4): `int f(void); int f();`
            // leaves `f` a prototype in both compilers.
            let prototype = earlier.is_some_and(|earlier| earlier.prototype)
                || matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Function {
                        prototype: true,
                        ..
                    }
                );
            _ = self.prototype_warnings.file_scope.insert(
                name,
                Earlier {
                    prototype,
                    name: self.bindings[index].name.source_vectors,
                },
            );
        }
    }

    /// The definition `f` of the function `index`, its declarator bound:
    /// GCC's reports from `start_function`, and what Clang reports of it
    /// once its body is finished ([`Self::finish_missing_prototype`]).
    pub(super) fn definition_prototype_warnings(
        &mut self,
        f: &'tu FunctionDefinition<'tu>,
        index: usize,
    ) {
        let earlier = self.prototype_warnings.earlier.take();
        self.prototype_warnings.definition_declarator = None;
        let configuration = self.context.configuration;
        let binding = self.bindings[index];
        let spelling = self.context.string_cache.at(binding.name.name);
        let candidate = binding.linkage == Linkage::External
            && spelling != "main"
            && !f.declaration_specifiers.function_specifiers.is_inline
            && !self.tainted;
        let missing = earlier.is_none_or(|earlier| !earlier.prototype);
        let prototype = matches!(
            self.types.nodes[binding.ty.index],
            TypeKind::Function {
                prototype: true,
                ..
            }
        );
        let site = binding.name.source_vectors;
        if configuration.compiler_identity().rules() == RuleSet::Gcc {
            let (group, words) = if !prototype
                && missing
                && configuration.standard() < CStandard::C23
                && self.enabled(DiagnosticGroup::StrictPrototypes, site)
            {
                (
                    DiagnosticGroup::StrictPrototypes,
                    "function declaration isn't a prototype",
                )
            } else if candidate && missing && self.enabled(DiagnosticGroup::MissingPrototypes, site)
            {
                (
                    DiagnosticGroup::MissingPrototypes,
                    "no previous prototype for",
                )
            } else if candidate
                && earlier.is_none()
                && self.enabled(DiagnosticGroup::MissingDeclarations, site)
            {
                (
                    DiagnosticGroup::MissingDeclarations,
                    "no previous declaration for",
                )
            } else {
                return;
            };
            let words = if group == DiagnosticGroup::StrictPrototypes {
                words
            } else {
                crate::diagnostics::format_in!(self.scratch, "{words} '{spelling}'")
            };
            self.prototype_warning(group, site, words, PrototypeNote::None, None);
            return;
        }
        if !candidate || !missing || !self.enabled(DiagnosticGroup::MissingPrototypes, site) {
            return;
        }
        let (note, place) = match earlier {
            | Some(earlier) => {
                let parameters = matches!(
                    self.types.nodes[binding.ty.index],
                    TypeKind::Function { parameters, .. } if !parameters.is_empty()
                ) || self.prototypes_identifiers(f);
                (
                    if parameters {
                        PrototypeNote::AddParameters
                    } else {
                        PrototypeNote::AddVoid
                    },
                    Some(earlier.name),
                )
            },
            | None if f.declaration_specifiers.storage_class.is_none() => (
                PrototypeNote::DeclareStatic,
                Some(Context::first_token_vector(
                    f.declaration_specifiers.source_vectors,
                )),
            ),
            | None => (PrototypeNote::None, None),
        };
        self.prototype_warnings.finishing = Some(Finishing {
            definition: std::ptr::from_ref(f).addr(),
            site,
            note,
            place,
            words: self
                .context
                .string_cache
                .intern(crate::diagnostics::format_in!(
                    self.scratch,
                    "no previous prototype for function '{spelling}'"
                )),
        });
    }

    /// GCC's report of a nested function's definition without a prototype
    /// (`start_function`, which finds no earlier declaration in the block's
    /// own scope). GNU extension: GCC manual, "Nested Functions".
    pub(super) fn nested_definition_prototype(
        &mut self,
        f: &'tu FunctionDefinition<'tu>,
        ty: TypeId,
    ) {
        self.prototype_warnings.definition_declarator = None;
        let group = DiagnosticGroup::StrictPrototypes;
        let Some(name) = f.declarator.identifier() else {
            return;
        };
        if self.context.configuration.compiler_identity().rules() != RuleSet::Gcc
            || self.context.configuration.standard() >= CStandard::C23
            || self.tainted
            || !self.enabled(group, name.source_vectors)
            || matches!(
                self.types.nodes[ty.index],
                TypeKind::Function {
                    prototype: true,
                    ..
                }
            )
        {
            return;
        }
        self.prototype_warning(
            group,
            name.source_vectors,
            "function declaration isn't a prototype",
            PrototypeNote::None,
            None,
        );
    }

    /// Clang's missing prototype for the definition `f` whose body ends at
    /// `end`, after the unused parameters `ActOnFinishFunctionBody` reports
    /// first.
    pub(super) fn finish_missing_prototype(&mut self, f: &'tu FunctionDefinition<'tu>) {
        let Some(finishing) = self
            .prototype_warnings
            .finishing
            .take_if(|finishing| finishing.definition == std::ptr::from_ref(f).addr())
        else {
            return;
        };
        let words = self.context.string_cache.at(finishing.words);
        let words = self.scratch.alloc_str(words);
        let end = Context::last_source_vector(f.body.source_vectors);
        self.with_report_order(ReportOrder::Reached(end), |analyzer| {
            analyzer.prototype_warning(
                DiagnosticGroup::MissingPrototypes,
                finishing.site,
                words,
                finishing.note,
                finishing.place,
            );
        });
    }

    /// Whether the definition `f` has an identifier list of names, which
    /// Clang counts as its parameters.
    fn prototypes_identifiers(&self, f: &'tu FunctionDefinition<'tu>) -> bool {
        matches!(
            super::functions::function_derivation(f.declarator, self.scratch),
            Some(DirectDeclarator::KAndRStyleFunction { parameters }) if !parameters.is_empty()
        )
    }

    fn enabled(&self, group: DiagnosticGroup, site: SourceVectors) -> bool {
        self.context.group_severity(group, site).is_some()
    }

    fn prototype_warning(
        &mut self,
        group: DiagnosticGroup,
        site: SourceVectors,
        words: &str,
        note: PrototypeNote,
        place: Option<SourceVectors>,
    ) {
        let name = self.context.string_cache.intern(words);
        self.group_diagnostic(
            group,
            SemanticErrorKind::Prototype(group, note),
            site,
            Some(name),
            place,
        );
    }

    /// The `(` and `)` of the last `()` the declarator spelled at `source`
    /// ends in: the parser's tokens of a declarator are adjacent. The
    /// declarator's last token for both where none is found, as after
    /// attributes.
    fn empty_parentheses(&self, source: SourceVectors) -> (SourceVectors, SourceVectors) {
        let length = source.length();
        let spelled = |index: u32| {
            self.context
                .source_spelling(Context::source_vector_at(source, index))
                .unwrap_or_default()
        };
        for index in (0..length.saturating_sub(1)).rev().take(64) {
            if spelled(index) == "(" && spelled(index + 1) == ")" {
                return (
                    Context::source_vector_at(source, index),
                    Context::source_vector_at(source, index + 1),
                );
            }
        }
        let last = Context::last_source_vector(source);
        (last, last)
    }

    /// GCC's `input_location` once it has read `place`: the first token of
    /// the line `place` ends, as the lexer moves it, or the name of a tag
    /// read on that line after it (`c_parser_struct_or_union_specifier`).
    fn gcc_line_location(&mut self, place: SourceVectors) -> SourceVectors {
        let line_start = self.gcc_line_start(place, place).unwrap_or(place);
        match self.unused.last_tag {
            | Some(tag)
                if place.length() != 0
                    && tag.length() != 0
                    && self.context.expansion_location(tag).line
                        == self.context.expansion_location(place).line
                    && self.context.expansion_location(tag).source_file_index
                        == self.context.expansion_location(place).source_file_index =>
                tag,
            | _ => line_start,
        }
    }
}

/// The note Clang gives a missing prototype.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PrototypeNote {
    None,
    /// No earlier declaration: at the definition's specifiers.
    DeclareStatic,
    /// An earlier declaration without a prototype, of a definition without
    /// parameters.
    AddVoid,
    /// The same, of a definition with parameters.
    AddParameters,
}

impl PrototypeNote {
    pub(crate) const fn words(self) -> &'static str {
        match self {
            | Self::None => "previous declaration is here",
            | Self::DeclareStatic =>
                "declare 'static' if the function is not intended to be used outside of this \
                 translation unit",
            | Self::AddVoid =>
                "this declaration is not a prototype; add 'void' to make it a prototype for a \
                 zero-parameter function",
            | Self::AddParameters =>
                "this declaration is not a prototype; add parameter declarations to make it one",
        }
    }
}

/// The declarations the prototype warnings compare.
pub(super) struct State<'s> {
    /// The latest file-scope declaration of each function name.
    file_scope: ArenaMap<'s, StringCacheId, Earlier>,
    /// The function declarator of the definition being declared, by
    /// address, which GCC words in `start_function` rather than
    /// `grokparms`.
    pub(super) definition_declarator: Option<usize>,
    /// What [`Analyzer::function_declared`] found before the definition
    /// being declared.
    earlier: Option<Earlier>,
    /// Clang's missing prototype, reported once the body is finished.
    finishing: Option<Finishing>,
}

impl<'s> State<'s> {
    pub(super) fn new(scratch: &'s Bump) -> Self {
        Self {
            file_scope:            ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            definition_declarator: None,
            earlier:               None,
            finishing:             None,
        }
    }
}

/// A file-scope function declaration: whether it has a prototype, and its
/// name.
#[derive(Clone, Copy)]
struct Earlier {
    prototype: bool,
    name:      SourceVectors,
}

#[derive(Clone, Copy)]
struct Finishing {
    definition: usize,
    site:       SourceVectors,
    note:       PrototypeNote,
    place:      Option<SourceVectors>,
    words:      StringCacheId,
}
