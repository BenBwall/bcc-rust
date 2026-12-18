//! The pragmas that give functions a `target` attribute
//! (`translation_phases/pragma_target.rs`): under the GCC identity
//! `#pragma GCC target`, `push_options`, `pop_options` and `reset_options`,
//! read without macro replacement as GCC reads them, which also change the
//! feature macros from the pragma on; under Clang's rules `#pragma clang
//! attribute`, whose operands Clang replaces, and which changes no macro.
//! GCC: `handle_pragma_target` and its kin in `c-family/c-pragma.cc`,
//! `ix86_pragma_target_parse` in `config/i386/i386-c.cc`. Clang:
//! `PragmaAttributeHandler` in `clang/lib/Parse/ParsePragma.cpp`.
//! C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
//! PDF p. 171.

use std::path::Path;

use super::super::super::{
    Expander,
    errors::{
        PreprocessorError,
        PreprocessorErrorType,
        TargetPragmaProblem,
    },
    macro_expansion::MacroDefinition,
};
use crate::{
    diagnostics::format_in,
    target::target_attribute_faults,
    translation_phases::{
        Context,
        SourceVectors,
        pragma_target::{
            TargetMisuse,
            TargetOperation,
            TargetPragma,
            TargetText,
        },
        preprocessor_tokenizer::{
            PreprocessorToken,
            PreprocessorTokenType,
        },
    },
    util::bump::{
        ArenaString,
        ArenaVec,
    },
};

impl<'tu, 'pp> Expander<'_, 'tu, 'pp, '_> {
    /// Carries out GCC's `#pragma GCC name`, one of `target`,
    /// `push_options`, `pop_options` and `reset_options`, whose `name` was
    /// just read, up to and including its new-line.
    pub(in crate::translation_phases::preprocessing::directives) fn pragma_gcc_options(
        &mut self,
        name: PreprocessorToken,
    ) {
        let mut tokens = ArenaVec::new_in(self.scratch);
        let mut end = name.source_vectors;
        while let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
            if token.kind == PreprocessorTokenType::Newline {
                end = token.source_vectors;
                break;
            }
            tokens.push(token);
        }
        let operation = match self.context.string_cache.at(name.contents) {
            | "target" => match self.gcc_target_operand(&tokens, end) {
                | Some(text) => TargetOperation::Target(text),
                | None => return,
            },
            | option => {
                let (operation, spelled) = match option {
                    | "push_options" => (TargetOperation::PushOptions, "GCC push_options"),
                    | "pop_options" => (TargetOperation::PopOptions, "GCC pop_options"),
                    // GCC's own words leave out the namespace.
                    | _ => (TargetOperation::ResetOptions, "reset_options"),
                };
                if let Some(junk) = tokens.first() {
                    let source = junk.source_vectors;
                    self.target_pragma_problem(TargetPragmaProblem::Junk(spelled), source);
                }
                operation
            },
        };
        // The preprocessor's own copy, for the macros, lives in its arena.
        let arena = self.state.arena;
        let own = match operation {
            | TargetOperation::Target(text) => TargetOperation::Target(TargetText {
                text:    arena.alloc_str(text.text),
                literal: text.literal,
            }),
            | TargetOperation::PushOptions => TargetOperation::PushOptions,
            | TargetOperation::PopOptions => TargetOperation::PopOptions,
            | _ => TargetOperation::ResetOptions,
        };
        let before = self.state.target_regions.gcc().map(|text| text.text);
        if self.state.target_regions.apply(own, arena) == Err(TargetMisuse::PopWithoutPush) {
            self.target_pragma_problem(TargetPragmaProblem::PopWithoutPush, end);
            return;
        }
        self.retain_target_pragma(operation, name.source_vectors);
        let after = self.state.target_regions.gcc().map(|text| text.text);
        if before != after {
            self.redefine_feature_macros(before, after);
        }
    }

    /// The strings of `#pragma GCC target`'s `tokens`, joined by commas,
    /// when GCC takes them: `("a", "b")` or `"a"`, adjacent strings joined,
    /// a comma after the last one allowed, and the text one GCC knows.
    /// `end` is where the line ends.
    fn gcc_target_operand(
        &mut self,
        tokens: &[PreprocessorToken],
        end: SourceVectors,
    ) -> Option<TargetText<'tu>> {
        let at = |index: usize| tokens.get(index).map_or(end, |token| token.source_vectors);
        let kind = |index: usize| tokens.get(index).map(|token| token.kind);
        let mut index = 0;
        let parenthesized = kind(0) == Some(PreprocessorTokenType::OpeningParenthesis);
        index += usize::from(parenthesized);
        let mut text = ArenaString::new_in(self.context.tu_arena());
        let mut literal = None;
        loop {
            let mut part = false;
            while let Some(string) = tokens
                .get(index)
                .and_then(|token| self.narrow_string(*token))
            {
                text.push_str(string);
                literal = Some(tokens[index].source_vectors);
                part = true;
                index += 1;
            }
            if !part {
                if literal.is_none() {
                    self.target_pragma_problem(TargetPragmaProblem::NotString, at(index));
                    return None;
                }
                break;
            }
            if !parenthesized || kind(index) != Some(PreprocessorTokenType::Comma) {
                break;
            }
            text.push(',');
            index += 1;
        }
        if parenthesized {
            if kind(index) == Some(PreprocessorTokenType::ClosingParenthesis) {
                index += 1;
            } else {
                self.target_pragma_problem(TargetPragmaProblem::NoFinalParenthesis, at(index));
                return None;
            }
        }
        if index < tokens.len() {
            self.target_pragma_problem(TargetPragmaProblem::BadlyFormed, at(index));
            return None;
        }
        let text = text.into_str();
        let text = text.strip_suffix(',').unwrap_or(text);
        let literal = literal.unwrap_or(end);
        let mut faulty = false;
        for fault in target_attribute_faults(text, false) {
            faulty = true;
            let message = format_in!(self.context.tu_arena(), "{fault}");
            self.target_pragma_problem(TargetPragmaProblem::Fault(message), literal);
        }
        (!faulty && !text.is_empty()).then_some(TargetText { text, literal })
    }

    /// The characters of `token` when it is an unprefixed string literal,
    /// as GCC's pragmas take only those.
    fn narrow_string(&self, token: PreprocessorToken) -> Option<&'tu str> {
        if token.kind != PreprocessorTokenType::String {
            return None;
        }
        let spelling = self.context.string_cache.at(token.contents);
        spelling
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .map(|text| &*self.context.tu_arena().alloc_str(text))
    }

    /// Defines the feature macros of GCC's list `after` and removes those of
    /// `before` that it does not have, each over the command line's
    /// features, as GCC does where a pragma changes the target.
    fn redefine_feature_macros(&mut self, before: Option<&str>, after: Option<&str>) {
        let command_line = self.context.configuration.code_options().x86_features;
        let features = |text: Option<&str>| text.map(|text| command_line.target_attribute(text));
        let (old, new) = (features(before), features(after));
        let macros = |target: &Option<crate::target::FunctionTarget>| {
            let mut names = ArenaVec::new_in(self.scratch);
            match target {
                | Some(target) => names.extend(target.macros()),
                | None => names.extend(command_line.macros()),
            }
            names
        };
        let (old, new) = (macros(&old), macros(&new));
        for name in old.iter().filter(|name| !new.contains(name)) {
            let id = self.context.string_cache.intern(name);
            _ = self.state.macro_definitions.remove(&id);
        }
        for name in new.iter().filter(|name| !old.contains(name)) {
            let value = self.feature_macro_value();
            let id = self.context.string_cache.intern(name);
            _ = self
                .state
                .macro_definitions
                .insert(id, MacroDefinition::ObjectLike { tokenizer: value });
        }
    }

    /// The replacement list `1` of a feature macro a pragma defines, read
    /// from a built-in file of its own.
    fn feature_macro_value(
        &mut self,
    ) -> crate::translation_phases::preprocessor_tokenizer::TokenSource<'pp> {
        if let Some(value) = &self.state.feature_macro_value {
            return value.clone();
        }
        let index = self
            .context
            .add_synthetic_source_file(Path::new("<built-in>/target-pragma.h"), "1\n");
        let value = self.state.lexed_files.open(self.context, index, "1\n");
        self.state.feature_macro_value = Some(value.clone());
        value
    }

    /// Reports `problem` of a target pragma at `source`.
    fn target_pragma_problem(&mut self, problem: TargetPragmaProblem<'tu>, source: SourceVectors) {
        self.context.preprocessor_error(PreprocessorError {
            error_type:     PreprocessorErrorType::TargetPragma(problem),
            source_vectors: source,
        });
    }

    /// Carries out Clang's `#pragma clang attribute`, whose `clang` was just
    /// read, up to and including its new-line: `push`, `pop` and the
    /// attribute that joins a group, each `namespace.` before it. Only a
    /// `target` attribute that applies to functions is kept; Clang's other
    /// attributes, and the forms it refuses, change nothing here.
    pub(in crate::translation_phases::preprocessing::directives) fn pragma_clang_attribute(
        &mut self,
        clang: PreprocessorToken,
    ) {
        let mut tokens = ArenaVec::new_in(self.scratch);
        _ = self.expand_pragma_line(clang.source_vectors, |_, token| tokens.push(token));
        // `attribute`, then perhaps `namespace .`.
        let mut index = 1;
        let mut namespace = None;
        if spelling_at(self.context, &tokens, index + 1) == "."
            && tokens
                .get(index)
                .is_some_and(|token| token.kind.is_identifier())
        {
            let name = spelling_at(self.context, &tokens, index);
            namespace = Some(&*self.context.tu_arena().alloc_str(name));
            index += 2;
        }
        let operation = match spelling_at(self.context, &tokens, index) {
            | "push" => TargetOperation::ClangPush {
                namespace,
                target: self.clang_pragma_target(&tokens[index + 1..]),
            },
            | "pop" => TargetOperation::ClangPop { namespace },
            | "(" if namespace.is_none() =>
                TargetOperation::ClangAttribute(self.clang_pragma_target(&tokens[index..])),
            | _ => return,
        };
        self.retain_target_pragma(operation, clang.source_vectors);
    }

    /// Keeps `operation`, the pragma at `source`, with its output-token
    /// ordinal for semantic analysis, its places copied out of the
    /// preprocessor's provenance, which is cleared between output tokens.
    fn retain_target_pragma(&mut self, operation: TargetOperation<'tu>, source: SourceVectors) {
        let mut retain = |text: Option<TargetText<'tu>>| {
            text.map(|text| TargetText {
                literal: self.context.retain_preprocessor_range(text.literal),
                ..text
            })
        };
        let operation = match operation {
            | TargetOperation::Target(text) =>
                TargetOperation::Target(retain(Some(text)).unwrap_or(text)),
            | TargetOperation::ClangPush { namespace, target } => TargetOperation::ClangPush {
                namespace,
                target: retain(target),
            },
            | TargetOperation::ClangAttribute(target) =>
                TargetOperation::ClangAttribute(retain(target)),
            | other => other,
        };
        let source = self.context.retain_preprocessor_range(source);
        self.context.target_pragmas.push(TargetPragma {
            position: self.context.preprocessed_tokens,
            operation,
            source,
        });
    }

    /// The text of a `target` attribute in `#pragma clang attribute`'s
    /// operand `tokens`, `(attributes, apply_to = subjects)`, when the
    /// subjects name functions: `function` without a rule after it, alone
    /// or in `any(...)`.
    fn clang_pragma_target(&self, tokens: &[PreprocessorToken]) -> Option<TargetText<'tu>> {
        let spelling = |token: &PreprocessorToken| self.context.string_cache.at(token.contents);
        let apply = tokens
            .iter()
            .position(|token| spelling(token) == "apply_to")?;
        let functions = tokens[apply..].iter().enumerate().any(|(at, token)| {
            spelling(token) == "function"
                && tokens
                    .get(apply + at + 1)
                    .is_none_or(|next| spelling(next) != "(")
        });
        if !functions {
            return None;
        }
        let name = tokens[..apply].iter().position(|token| {
            matches!(spelling(token), "target" | "__target__") && token.kind.is_identifier()
        })?;
        if tokens.get(name + 1).map(spelling) != Some("(") {
            return None;
        }
        let mut text = ArenaString::new_in(self.context.tu_arena());
        let mut literal = None;
        for token in &tokens[name + 2..apply] {
            match self.narrow_string(*token) {
                | Some(part) => {
                    text.push_str(part);
                    literal = Some(token.source_vectors);
                },
                | None => break,
            }
        }
        Some(TargetText {
            text:    text.into_str(),
            literal: literal?,
        })
    }
}

/// The spelling of `tokens[index]`, or nothing past the end.
fn spelling_at<'c>(
    context: &'c Context<'_>,
    tokens: &[PreprocessorToken],
    index: usize,
) -> &'c str {
    tokens
        .get(index)
        .map_or("", |token| context.string_cache.at(token.contents))
}
