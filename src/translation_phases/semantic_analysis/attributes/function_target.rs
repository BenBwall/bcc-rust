//! GCC's and Clang's x86 `target` attribute on a function: the features its
//! code may use, read over the command line's (`target/x86_features.rs`).
//! Each compiler checks the arguments and the text in its own words: Clang
//! takes one string literal and ignores, with a warning, an attribute whose
//! text names a feature or processor it does not know; GCC takes one or
//! more strings, lists parted by commas, and refuses such a text. Each merges
//! the attribute over an entity's declarations its own way too: Clang keeps a
//! declaration's first `target`, which every later declaration inherits, and
//! takes another text on a redeclaration for multiversioning, which bcc
//! refuses (Clang's `target("default")` alone it ignores with a warning,
//! as the default version is the plain function); GCC, which knows no such
//! multiversioning in C, reads `default` as no options at all. GCC
//! reads every `target` of a declaration in order, and a later declaration's
//! replace an earlier one's, even after the definition. Lowering carries the
//! result to the IR function, the back ends to the code, and calls of
//! `always_inline` functions are checked against it there, where only emitted
//! code is (`lowering/target_features.rs`). GNU extension: GCC manual, "x86
//! Function Attributes", `target`. <https://gcc.gnu.org/onlinedocs/gcc/x86-Function-Attributes.html>
//! Clang extension: Clang Attributes Reference, "target".
//! <https://clang.llvm.org/docs/AttributeReference.html#target>
//! C99: §6.7, p. 97; PDF p. 109 (declarations, extended by GNU attributes);
//! §6.2.2p2, p. 30; PDF p. 42 (linked declarations share one entity).

use super::{
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    configuration::DiagnosticGroup,
    diagnostics::format_in,
    target::target_attribute_faults,
    translation_phases::{
        SourceVectors,
        parsing::syntax::ExternalDeclaration,
        pragma_target::{
            TargetMisuse,
            TargetOperation,
            TargetRegions,
            TargetText,
        },
        preprocessing::{
            LiteralEncoding,
            StringTokenType,
            Token,
            TokenType,
        },
        semantic_analysis::{
            Analyzer,
            SemanticErrorKind,
            UnsupportedAttribute,
        },
    },
    util::bump::Bump,
};

/// The target pragmas replayed root by root (`pragma_target.rs`): those in
/// force, the next one to replay, and the first and last token ordinals of
/// the last root when it is a function definition, which GCC's pragmas may
/// not stand in.
pub(in crate::translation_phases::semantic_analysis) struct TargetReplay<'s, 'tu> {
    regions:  TargetRegions<'s, 'tu>,
    next:     usize,
    function: Option<(usize, usize)>,
}

impl<'s> TargetReplay<'s, '_> {
    pub(in crate::translation_phases::semantic_analysis) fn new_in(scratch: &'s Bump) -> Self {
        Self {
            regions:  TargetRegions::new_in(scratch),
            next:     0,
            function: None,
        }
    }

    /// Notes the root about to be analyzed, which spans the output tokens
    /// from `start` to `end`.
    pub(in crate::translation_phases::semantic_analysis) fn enter(
        &mut self,
        root: ExternalDeclaration<'_>,
        start: usize,
        end: Option<usize>,
    ) {
        self.function = matches!(
            root,
            ExternalDeclaration::FunctionDefinition(_)
                | ExternalDeclaration::RecoveredFunctionDefinition(_)
        )
        .then(|| (start, end.unwrap_or(usize::MAX)));
    }
}

/// The declaration that last wrote an entity's `target`, and its text, as
/// Clang compares a redeclaration's.
#[derive(Debug, Clone, Copy)]
pub(super) struct TargetWriter<'s> {
    pub(super) binding: usize,
    pub(super) text:    &'s str,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Applies `target` to `subject`.
    pub(super) fn target_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let gcc = self.gcc_identity();
        // GCC checks only the number of arguments of an attribute it ignores
        // on what is not a function.
        if gcc && !matches!(subject, Subject::Function { .. }) {
            if attribute
                .arguments
                .is_some_and(|arguments| !arguments.is_empty())
            {
                self.ignored(attribute);
            } else {
                self.target_refusal(
                    "wrong number of arguments specified for 'target' attribute",
                    attribute.source,
                );
            }
            return;
        }
        let Some((text, literal)) = self.target_text(attribute, gcc) else {
            return;
        };
        let Subject::Function { binding, .. } = subject else {
            self.target_refusal(
                "'target' attribute only applies to functions",
                attribute.source,
            );
            return;
        };
        // The default version of a multiversioned function. GCC knows
        // such versions in C++ only, and in C reads the text as no options
        // at all.
        if text == "default" {
            // Clang's default version of a multiversioned function
            // (`target_versions.rs`); where its multiversioning does not
            // apply, the plain function.
            if !gcc && self.version_of(binding).is_none() && !self.rejected_version(binding) {
                self.ignored(attribute);
            }
            return;
        }
        if gcc && text.is_empty() {
            self.target_warning(
                DiagnosticGroup::GccAttributes,
                "empty string in attribute 'target'",
                attribute.source,
            );
            return;
        }
        self.apply_target(binding, text, attribute.source, literal);
    }

    /// Gives the function `binding` declares the `target` of the pragmas in
    /// force, if any, which GCC reads before the declaration's own `target`
    /// attributes (`before`) and Clang after them (`pragma_target.rs`).
    pub(super) fn pragma_target_attribute(&mut self, subject: Subject, before: bool) {
        if before {
            self.pragma_optimize_attribute(subject);
        }
        let (Subject::Function { binding, .. }, Some(pragma)) = (subject, self.pragma_target)
        else {
            return;
        };
        if before != self.gcc_identity() {
            return;
        }
        // Clang ignores, with its warning, an attribute a redeclaration
        // after the definition adds, a pragma's too: the body was compiled
        // with what its own declarations said (`checkNewAttributesAfterDef`).
        if !self.gcc_identity() {
            let linked = self.attribute_entity(subject);
            if self.ignored_after_definition(linked, "target", pragma.literal) {
                return;
            }
        }
        self.apply_target(binding, pragma.text, pragma.literal, pragma.literal);
    }

    /// The `target` the function `binding` has so far, from its attribute
    /// or a pragma region.
    pub(in crate::translation_phases::semantic_analysis) fn own_target(
        &self,
        binding: usize,
    ) -> Option<&'tu crate::target::FunctionTarget> {
        let entity = self
            .correspondence
            .existing_entity(binding, self.bindings[binding])?;
        self.attributes
            .entities
            .get(&entity)
            .and_then(|attributes| attributes.target)
    }

    /// Carries out the target pragmas up to output token `until` and returns
    /// the `target` text they give the functions declared there. A GCC
    /// pragma within a function definition is refused, as GCC refuses it,
    /// and changes nothing; a Clang one takes effect after the root, as the
    /// declarations after it see it. Clang's pops without a push, and its
    /// attribute without one, are refused as in Clang.
    pub(in crate::translation_phases::semantic_analysis) fn replay_target_pragmas(
        &mut self,
        replay: &mut TargetReplay<'_, 'tu>,
        until: usize,
    ) -> Option<TargetText<'tu>> {
        while let Some(&pragma) = self.context.target_pragmas.get(replay.next) {
            if pragma.position > until {
                break;
            }
            replay.next += 1;
            let inside = replay
                .function
                .is_some_and(|(start, end)| start < pragma.position && pragma.position < end);
            let gcc = matches!(
                pragma.operation,
                TargetOperation::Target(_)
                    | TargetOperation::Optimize(_)
                    | TargetOperation::PushOptions
                    | TargetOperation::PopOptions
                    | TargetOperation::ResetOptions
            );
            if inside {
                // Clang applies a region opened in a body to the
                // block-scope declarations after it, which bcc, reading the
                // regions root by root, does not: refused rather than
                // skipped.
                self.target_refusal(
                    match pragma.operation {
                        | TargetOperation::Optimize(_) =>
                            "'#pragma GCC optimize' is not allowed inside functions",
                        | _ if gcc => "'#pragma GCC option' is not allowed inside functions",
                        | _ => "bcc does not implement '#pragma clang attribute' inside a function",
                    },
                    pragma.source,
                );
                continue;
            }
            if let TargetOperation::ClangRefusal { message, source } = pragma.operation {
                self.target_refusal(message, source);
                continue;
            }
            let misuse = match replay.regions.apply(pragma.operation, self.types.tu) {
                | Err(TargetMisuse::PopWithoutPush) if !gcc =>
                    "'#pragma clang attribute pop' with no matching '#pragma clang attribute push'",
                | Err(TargetMisuse::AttributeWithoutPush) =>
                    "'#pragma clang attribute' attribute with no matching '#pragma clang attribute \
                     push'",
                | _ => continue,
            };
            self.target_refusal(misuse, pragma.source);
        }
        self.pragma_optimize = replay.regions.gcc_optimize();
        if self.gcc_identity() {
            replay.regions.gcc()
        } else {
            replay.regions.clang()
        }
    }

    /// Carries out the target pragmas after the last root, and refuses a
    /// `#pragma clang attribute push` left open, as Clang does.
    pub(in crate::translation_phases::semantic_analysis) fn finish_target_pragmas(
        &mut self,
        replay: &mut TargetReplay<'_, 'tu>,
    ) {
        _ = self.replay_target_pragmas(replay, usize::MAX);
        if replay.regions.clang_open() {
            let source = self
                .context
                .target_pragmas
                .iter()
                .rev()
                .find(|pragma| matches!(pragma.operation, TargetOperation::ClangPush { .. }))
                .map_or_else(SourceVectors::default, |pragma| pragma.source);
            self.target_refusal(
                "unterminated '#pragma clang attribute push' at end of file",
                source,
            );
        }
    }

    /// Applies the `target` text `text` to the function `binding` declares:
    /// `source` is where the attribute stands, `literal` its string.
    fn apply_target(
        &mut self,
        binding: usize,
        text: &'tu str,
        source: SourceVectors,
        literal: SourceVectors,
    ) {
        let gcc = self.gcc_identity();
        let mut valid = true;
        for fault in target_attribute_faults(text, !gcc) {
            valid = false;
            let message = format_in!(self.scratch, "{fault}");
            if fault.is_error() {
                self.target_refusal(message, source);
            } else {
                self.target_warning(DiagnosticGroup::IgnoredAttributes, message, literal);
            }
        }
        if !valid {
            return;
        }
        // A version of a multiversioned function has the features of its own
        // text (`target_versions.rs`).
        if !gcc && (self.version_of(binding).is_some() || self.rejected_version(binding)) {
            return;
        }
        let entity = self.entity_of(binding);
        // A `target` on a function `target_clones` makes versions of.
        if self.attributes.entity(entity).clones.is_some() {
            if gcc {
                self.target_warning(
                    DiagnosticGroup::GccAttributes,
                    "ignoring attribute 'target' because it conflicts with attribute \
                     'target_clones'",
                    source,
                );
            } else {
                self.target_refusal(
                    "'target' and 'target_clones' attributes are not compatible",
                    source,
                );
            }
            return;
        }
        let command_line = self.context.configuration.code_options().x86_features;
        let written = self.attributes.targets.get(&entity).copied();
        let target = match written {
            // GCC reads a declaration's every `target` in turn; Clang keeps
            // the first.
            | Some(written) if written.binding == binding => {
                if !gcc {
                    return;
                }
                let previous = self.attributes.entity(entity).target;
                previous.map_or_else(
                    || command_line.target_attribute(text),
                    |previous| previous.extended(text),
                )
            },
            // Clang's multiversioning: another text declares another version.
            | Some(written) if !gcc && written.text != text => {
                self.refuse(UnsupportedAttribute::Multiversioning, source);
                return;
            },
            | Some(_) if !gcc => return,
            // GCC builds no options of a declaration's own when its
            // `target` leaves every option as the command line has it
            // (`ix86_valid_target_attribute_tree` returns none), and the
            // declaration then keeps the earlier one's
            // (`merge_decls` in `c/c-decl.cc`): `no-rdrnd` on a
            // redeclaration of an `rdrnd` function changes nothing.
            | Some(_)
                if command_line
                    .target_attribute(text)
                    .is_command_line(command_line) =>
                return,
            | _ => command_line.target_attribute(text),
        };
        let text = self.scratch.alloc_str(text);
        _ = self
            .attributes
            .targets
            .insert(entity, TargetWriter { binding, text });
        self.attributes.entity(entity).target = Some(self.types.tu.alloc(target));
    }

    /// The text of a `target` attribute's arguments and where its first
    /// string stands, or the compiler's refusal: Clang takes one string
    /// literal, GCC one or more, read as one list.
    fn target_text(
        &mut self,
        attribute: WrittenAttribute<'_>,
        gcc: bool,
    ) -> Option<(&'tu str, SourceVectors)> {
        let tokens = attribute.arguments.unwrap_or_default();
        let count = attribute.argument_count(self.context);
        if count == 0 || (!gcc && count > 1) {
            self.target_refusal(
                if gcc {
                    "wrong number of arguments specified for 'target' attribute"
                } else {
                    "'target' attribute takes one argument"
                },
                attribute.source,
            );
            return None;
        }
        let mut text = None::<&str>;
        let mut prefixed = None;
        for argument in tokens.split(|token| self.is_comma(token)) {
            let mut part = None::<&str>;
            for token in argument {
                // Both compilers read an encoding-prefixed string as its
                // characters; Clang warns that the prefix has no effect.
                let decoded = match token.kind {
                    | TokenType::String(StringTokenType::String(id)) =>
                        self.context.literal_text_in(self.scratch, id, false),
                    | TokenType::String(kind) => {
                        let (id, wide) = match kind {
                            | StringTokenType::WideString(id) => (id, true),
                            | StringTokenType::EncodedString(id, encoding) =>
                                (id, encoding != LiteralEncoding::Utf8),
                            | StringTokenType::String(id) => (id, false),
                        };
                        _ = prefixed.get_or_insert(token.source_vectors);
                        self.context.literal_text_in(self.scratch, id, wide)
                    },
                    | _ => None,
                };
                let Some(decoded) = decoded else {
                    self.target_refusal(
                        if gcc {
                            "attribute 'target' argument is not a string"
                        } else {
                            "expected string literal as argument of 'target' attribute"
                        },
                        if gcc {
                            attribute.source
                        } else {
                            token.source_vectors
                        },
                    );
                    return None;
                };
                part =
                    Some(part.map_or(decoded, |part| format_in!(self.scratch, "{part}{decoded}")));
            }
            let part = part.unwrap_or_default();
            text = Some(text.map_or(part, |text| format_in!(self.scratch, "{text},{part}")));
        }
        if let Some(source) = prefixed {
            self.error(
                SemanticErrorKind::UnevaluatedStringPrefix,
                source,
                None,
                None,
            );
        }
        let literal = tokens
            .first()
            .map_or(attribute.source, |token| token.source_vectors);
        Some((self.types.tu.alloc_str(text.unwrap_or_default()), literal))
    }

    /// Whether `token` is a comma that parts attribute arguments. A string
    /// argument holds no parenthesis, so any comma between strings does.
    fn is_comma(&self, token: &Token) -> bool {
        self.context.string_cache.at(token.contents) == ","
    }

    /// What one compiler refuses of a `target` attribute, in its words.
    /// An attribute's argument or combination its compiler refuses, in its
    /// words.
    pub(super) fn attribute_refusal(&mut self, text: &str, source: SourceVectors) {
        let text = self.context.string_cache.intern(text);
        self.error(SemanticErrorKind::AttributeError, source, Some(text), None);
    }

    /// What one compiler warns of an attribute's argument or combination,
    /// in its words, under its `group`.
    pub(super) fn attribute_warning(
        &mut self,
        group: DiagnosticGroup,
        text: &str,
        source: SourceVectors,
    ) {
        let text = self.context.string_cache.intern(text);
        self.group_diagnostic(
            group,
            SemanticErrorKind::AttributeWarning(group),
            source,
            Some(text),
            None,
        );
    }

    pub(in crate::translation_phases::semantic_analysis) fn target_refusal(
        &mut self,
        text: &str,
        source: SourceVectors,
    ) {
        let text = self.context.string_cache.intern(text);
        self.error(
            SemanticErrorKind::InvalidTargetAttribute,
            source,
            Some(text),
            None,
        );
    }

    /// What one compiler warns of a `target` attribute, in its words, under
    /// its `group`.
    pub(super) fn target_warning(
        &mut self,
        group: DiagnosticGroup,
        text: &str,
        source: SourceVectors,
    ) {
        let text = self.context.string_cache.intern(text);
        self.group_diagnostic(
            group,
            SemanticErrorKind::TargetAttribute(group),
            source,
            Some(text),
            None,
        );
    }
}
