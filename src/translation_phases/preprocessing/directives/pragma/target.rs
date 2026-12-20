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
    language_features::gcc_pragma_floating_macros,
    macro_expansion::MacroDefinition,
    token::{
        StringTokenType,
        TokenType,
    },
};
use crate::{
    configuration::{
        CompilerConfiguration,
        OptimizeLevel,
        read_optimize_list,
    },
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
        // A pragma that leaves every option as the command line has it
        // changes nothing where a list is in force, as GCC keeps the
        // options it had (`ix86_pragma_target_parse` with no new options).
        if let (TargetOperation::Target(text), Some(current)) = (operation, before) {
            let command_line = self.context.configuration.code_options().x86_features;
            let joined = format_in!(self.scratch, "{current}\n{}", text.text);
            if command_line
                .target_attribute(joined)
                .is_command_line(command_line)
            {
                return;
            }
        }
        if self.state.target_regions.apply(own, arena) == Err(TargetMisuse::PopWithoutPush) {
            self.target_pragma_problem(TargetPragmaProblem::PopWithoutPush, end);
            return;
        }
        self.retain_target_pragma(operation, name.source_vectors);
        // The options GCC saves and restores hold its optimization level and
        // those of `#pragma GCC optimize`.
        match operation {
            | TargetOperation::PushOptions => {
                let level = self.state.optimize_level;
                self.state.optimize_levels.push(level);
                let options = self.state.optimize_options;
                self.state.saved_options.push(options);
            },
            | TargetOperation::PopOptions => {
                let level = self.state.optimize_levels.pop().flatten();
                self.set_optimize_level(level);
                let options = self.state.saved_options.pop().flatten();
                self.set_optimize_options(options);
            },
            | TargetOperation::ResetOptions => {
                self.set_optimize_level(None);
                self.set_optimize_options(None);
            },
            | _ => {},
        }
        let after = self.state.target_regions.gcc().map(|text| text.text);
        if before != after {
            self.redefine_feature_macros(before, after, name.source_vectors);
        }
        // GCC declares the builtins of what the pragma enables, for good.
        if let Some(text) = after {
            let command_line = self.context.configuration.code_options().x86_features;
            let target = command_line.target_attribute(text);
            self.context
                .declare_gcc_isa(crate::target::DeclaredIsa::of_target(&target));
        }
    }

    /// Reads `#pragma GCC optimize`, whose `optimize` was just read, up to
    /// and including its new-line, under GCC's identity. GCC compiles the
    /// functions after it with its options; bcc compiles every function
    /// with the command line's (`configuration/optimize.rs`), so an option
    /// the functions may rely on that asks for more is refused by name, one
    /// that only permits more is ignored with a warning (`-Wpragmas`, once
    /// per unit), and the others, levels included, change only how fast the
    /// code is. A level is the list's last, and GCC 14 then defines
    /// `__OPTIMIZE__` and `__OPTIMIZE_SIZE__` as it says, and redefines the
    /// floating-point macros as the options say, until `pop_options` or
    /// `reset_options`, as bcc does (GCC's `-E` alone leaves them). Defining
    /// `__FAST_MATH__` where bcc evaluates strictly keeps every use of it
    /// correct: glibc's `<math.h>` then claims no `errno` and no exceptions
    /// in `math_errhandling`, which a program may only rely on less.
    /// GNU extension: GCC manual, "Function Specific Option Pragmas".
    pub(in crate::translation_phases::preprocessing::directives) fn pragma_gcc_optimize(&mut self) {
        let mut strings = ArenaVec::new_in(self.scratch);
        let mut first = None;
        while let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
            if token.kind == PreprocessorTokenType::Newline {
                break;
            }
            if let Some(string) = self.gcc_string(token) {
                strings.push((string, token.source_vectors));
                first = first.or(Some(token.source_vectors));
            }
        }
        let command_line = self.context.configuration;
        let before = self.state.optimize_options.unwrap_or(command_line);
        let list = read_optimize_list(strings.iter().map(|&(text, _)| text), before, command_line);
        let at = |option: &str| {
            strings
                .iter()
                .find(|(text, _)| text.split(',').any(|part| part.trim() == option))
                .map(|&(_, source)| source)
        };
        if let Some(option) = list.refused {
            let message = format_in!(
                self.context.tu_arena(),
                "bcc does not implement '#pragma GCC optimize' with '{option}': the functions \
                 after it may rely on it"
            );
            self.context.preprocessor_error(PreprocessorError {
                error_type:     PreprocessorErrorType::LanguageConstraint(message),
                source_vectors: at(option).or(first).unwrap_or_default(),
            });
            return;
        }
        if let Some(option) = list.ignored
            && !self.state.optimize_ignored
        {
            self.state.optimize_ignored = true;
            let option = &*self.context.tu_arena().alloc_str(option);
            let source = at(option).or(first).unwrap_or_default();
            self.target_pragma_problem(TargetPragmaProblem::OptimizeIgnored(option), source);
        }
        if list.level.is_some() {
            self.set_optimize_level(list.level);
        }
        self.set_optimize_options(Some(list.options));
    }

    /// Makes `options` (`None` for the command line's) the options GCC
    /// would compile the functions after it with, redefining the
    /// floating-point macros that differ as GCC 14's
    /// `c_cpp_builtins_optimize_pragma` does.
    fn set_optimize_options(&mut self, options: Option<CompilerConfiguration>) {
        let command_line = self.context.configuration;
        let before = self.state.optimize_options.unwrap_or(command_line);
        let after = options.unwrap_or(command_line);
        self.state.optimize_options = options;
        let old = gcc_pragma_floating_macros(before);
        let new = gcc_pragma_floating_macros(after);
        for ((name, was), (_, is)) in old.into_iter().zip(new) {
            if was == is {
                continue;
            }
            let id = self.context.string_cache.intern(name);
            match is {
                | Some(value) => {
                    let tokenizer = self.number_macro_value(value);
                    _ = self
                        .state
                        .macro_definitions
                        .insert(id, MacroDefinition::ObjectLike { tokenizer });
                },
                | None => _ = self.state.macro_definitions.remove(&id),
            }
        }
    }

    /// The replacement list `value`, a digit, of a macro a pragma defines.
    fn number_macro_value(
        &mut self,
        value: u8,
    ) -> crate::translation_phases::preprocessor_tokenizer::TokenSource<'pp> {
        if value == 1 {
            return self.feature_macro_value();
        }
        let text = format_in!(self.context.tu_arena(), "{value}\n");
        let index = self
            .context
            .add_synthetic_source_file(Path::new("<built-in>/optimize-pragma.h"), text);
        self.state.lexed_files.open(self.context, index, text)
    }

    /// Makes `level` (`None` for the command line's) the optimization level
    /// in force, defining `__OPTIMIZE__` and `__OPTIMIZE_SIZE__` as it says,
    /// as GCC 14's `c_cpp_builtins_optimize_pragma` does.
    fn set_optimize_level(&mut self, level: Option<OptimizeLevel>) {
        let (optimize, size) = self.context.configuration.optimization();
        let command_line = OptimizeLevel { optimize, size };
        let before = self.state.optimize_level.unwrap_or(command_line);
        let after = level.unwrap_or(command_line);
        self.state.optimize_level = level;
        for (name, was, is) in [
            ("__OPTIMIZE__", before.optimize, after.optimize),
            ("__OPTIMIZE_SIZE__", before.size, after.size),
        ] {
            if was == is {
                continue;
            }
            let id = self.context.string_cache.intern(name);
            if is {
                let value = self.feature_macro_value();
                _ = self
                    .state
                    .macro_definitions
                    .insert(id, MacroDefinition::ObjectLike { tokenizer: value });
            } else {
                _ = self.state.macro_definitions.remove(&id);
            }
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
            while let Some(string) = tokens.get(index).and_then(|&token| self.gcc_string(token)) {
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

    /// The characters `token` stands for when it is an unprefixed string
    /// literal, its escape sequences decoded, as GCC reads its pragmas'
    /// strings (`pragma_lex` gives the literal's value).
    /// C99: §6.4.4.4 and §6.4.5, pp. 59-62; PDF pp. 71-74.
    fn gcc_string(&mut self, token: PreprocessorToken) -> Option<&'tu str> {
        _ = self.narrow_string(token)?;
        let token = self.map_preprocessor_token(token)?;
        let TokenType::String(StringTokenType::String(contents)) = token.kind else {
            return None;
        };
        let decoded = self
            .context
            .literal_text_in(self.scratch, contents, false)?;
        Some(&*self.context.tu_arena().alloc_str(decoded))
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
    /// features, as GCC does where a pragma changes the target. A macro the
    /// program defined otherwise than `1` is redefined with GCC's warning,
    /// reported at the pragma (`source`) where GCC names `<built-in>`.
    fn redefine_feature_macros(
        &mut self,
        before: Option<&str>,
        after: Option<&str>,
        source: SourceVectors,
    ) {
        let command_line = self.context.configuration.code_options().x86_features;
        let features = |text: Option<&str>| text.map(|text| command_line.target_attribute(text));
        let (old, new) = (features(before), features(after));
        let macros = |target: &Option<crate::target::FunctionTarget>| {
            let mut names = ArenaVec::new_in(self.scratch);
            match target {
                | Some(target) => names.extend(target.pragma_macros()),
                | None => names.extend(command_line.pragma_macros()),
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
            if let Some(previous) = self.state.macro_definitions.get(&id)
                && !self.is_feature_macro_value(previous)
            {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::MacroRedefinedWithDifferentDefinition(
                        self.context.diagnostic_text(name),
                        self.context.configuration.extension_policy(),
                    ),
                    source_vectors: source,
                });
            }
            _ = self
                .state
                .macro_definitions
                .insert(id, MacroDefinition::ObjectLike { tokenizer: value });
        }
    }

    /// Whether `definition` is an object-like macro whose replacement list
    /// is `1`, as a pragma defines a feature macro: redefining it so is no
    /// change (C99 §6.10.3p2, p. 151; PDF p. 163).
    fn is_feature_macro_value(&self, definition: &MacroDefinition<'_>) -> bool {
        let MacroDefinition::ObjectLike { tokenizer } = definition else {
            return false;
        };
        let mut tokens = tokenizer.spellings().filter(|(kind, _)| {
            !matches!(
                kind,
                PreprocessorTokenType::Newline | PreprocessorTokenType::Whitespace
            )
        });
        tokens
            .next()
            .is_some_and(|(_, spelling)| self.context.string_cache.at(spelling) == "1")
            && tokens.next().is_none()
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
        let push = tokens
            .get(index)
            .map_or(clang.source_vectors, |token| token.source_vectors);
        let operation = match spelling_at(self.context, &tokens, index) {
            | "push" if index + 1 == tokens.len() => TargetOperation::ClangPush {
                namespace,
                target: None,
            },
            | "push" => match self.clang_attribute_operand(&tokens[index + 1..], push) {
                | Ok((target, refusal)) => {
                    if let Some(refusal) = refusal {
                        self.retain_target_pragma(refusal, clang.source_vectors);
                    }
                    TargetOperation::ClangPush { namespace, target }
                },
                | Err(refusal) => refusal,
            },
            | "pop" => TargetOperation::ClangPop { namespace },
            | "(" if namespace.is_none() =>
                match self.clang_attribute_operand(&tokens[index..], push) {
                    | Ok((target, refusal)) => {
                        if let Some(refusal) = refusal {
                            self.retain_target_pragma(refusal, clang.source_vectors);
                        }
                        TargetOperation::ClangAttribute(target)
                    },
                    | Err(refusal) => refusal,
                },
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
            | TargetOperation::ClangRefusal { message, source } => TargetOperation::ClangRefusal {
                message,
                source: self.context.retain_preprocessor_range(source),
            },
            | other => other,
        };
        let source = self.context.retain_preprocessor_range(source);
        self.context.target_pragmas.push(TargetPragma {
            position: self.context.preprocessed_tokens,
            operation,
            source,
        });
    }

    /// Reads `#pragma clang attribute`'s operand `tokens`, `(attributes,
    /// apply_to = subjects)`, after `push` at `push`, as Clang's
    /// `PragmaAttributeHandler` and `Parser::HandlePragmaAttribute` do: the
    /// text of a `target` that applies to functions, and the refusal of what
    /// Clang refuses there or bcc does not implement, kept for semantic
    /// analysis to report as Clang reports it, while parsing. `Err` when the
    /// pragma pushes nothing, as Clang's pushes nothing for a malformed one.
    fn clang_attribute_operand(
        &self,
        tokens: &[PreprocessorToken],
        push: SourceVectors,
    ) -> Result<PragmaOperand<'tu>, TargetOperation<'tu>> {
        let spelling = |token: &PreprocessorToken| self.context.string_cache.at(token.contents);
        let at = |index: usize| tokens.get(index).map_or(push, |token| token.source_vectors);
        let refusal = |text: &str, source: SourceVectors| TargetOperation::ClangRefusal {
            message: self.context.tu_arena().alloc_str(text),
            source,
        };
        if tokens.first().map(spelling) != Some("(") {
            return Err(refusal("expected '('", at(0)));
        }
        let close = matching(tokens, 0, spelling)
            .ok_or_else(|| refusal("expected ')'", at(tokens.len())))?;
        if close + 1 < tokens.len() {
            return Err(refusal(
                "extra tokens after attribute in a '#pragma clang attribute push'",
                at(close + 1),
            ));
        }
        let comma = top_level(tokens, 1, close, ",", spelling)
            .ok_or_else(|| refusal("expected ','", at(close)))?;
        if tokens.get(comma + 1).map(spelling) != Some("apply_to")
            || tokens.get(comma + 2).map(spelling) != Some("=")
        {
            return Err(refusal(
                "expected attribute subject set specifier 'apply_to'",
                at(comma + 1),
            ));
        }
        // The subjects: one rule, or `any(` rules `)`; a rule is a name and
        // perhaps a parenthesized refinement.
        let mut rules = ArenaVec::new_in(self.scratch);
        let mut index = comma + 3;
        let any = tokens.get(index).map(spelling) == Some("any")
            && tokens.get(index + 1).map(spelling) == Some("(");
        let end = if any {
            let end = matching(tokens, index + 1, spelling)
                .filter(|&end| end < close)
                .ok_or_else(|| refusal("expected ')'", at(close)))?;
            index += 2;
            end
        } else {
            close
        };
        while index < end {
            let token = tokens[index];
            let name = spelling(&token);
            if !token.kind.is_identifier() || !SUBJECT_RULES.contains(&name) {
                let text = format_in!(self.scratch, "unknown attribute subject rule '{name}'");
                return Err(refusal(text, token.source_vectors));
            }
            index += 1;
            let refined = tokens.get(index).map(spelling) == Some("(");
            if refined {
                index = matching(tokens, index, spelling)
                    .filter(|&close| close < end)
                    .ok_or_else(|| refusal("expected ')'", at(end)))?
                    + 1;
            }
            rules.push((name, refined));
            match tokens.get(index).map(spelling) {
                | Some(",") if any && index + 1 < end => index += 1,
                | _ if index == end => {},
                | _ => {
                    return Err(refusal(
                        "extra tokens after attribute in a '#pragma clang attribute push'",
                        at(index),
                    ));
                },
            }
        }
        if any && end + 1 != close {
            return Err(refusal(
                "extra tokens after attribute in a '#pragma clang attribute push'",
                at(end + 1),
            ));
        }
        if rules.is_empty() {
            return Err(refusal(
                "expected an identifier that corresponds to an attribute subject rule",
                at(index),
            ));
        }
        let (target, other) = self.clang_pragma_attributes(&tokens[1..comma], push)?;
        if let Some((name, source)) = other {
            let text = format_in!(
                self.scratch,
                "bcc does not implement attribute '{name}' in '#pragma clang attribute'"
            );
            return Ok((None, Some(refusal(text, source))));
        }
        // `target` applies to functions alone; a refinement such as
        // `function(is_member)` matches nothing in C.
        if let Some(&(name, _)) = rules.iter().find(|&&(name, _)| name != "function") {
            let text = format_in!(
                self.scratch,
                "attribute 'target' cannot be applied to '{name}'"
            );
            return Ok((None, Some(refusal(text, push))));
        }
        let functions = rules.iter().any(|&(_, refined)| !refined);
        Ok((target.filter(|_| functions), None))
    }

    /// The attributes of `#pragma clang attribute`'s operand `tokens`,
    /// written `__attribute__((...))`, `[[...]]` or `__declspec(...)`: the
    /// text of a `target` among them, and the first other attribute, with
    /// where its name stands, which bcc does not apply from the pragma.
    fn clang_pragma_attributes(
        &self,
        tokens: &[PreprocessorToken],
        push: SourceVectors,
    ) -> Result<PragmaAttributes<'tu>, TargetOperation<'tu>> {
        let spelling = |token: &PreprocessorToken| self.context.string_cache.at(token.contents);
        let words: [Option<&str>; 2] = [tokens.first().map(spelling), tokens.get(1).map(spelling)];
        let (begin, end) = match words {
            | [Some("__attribute__" | "__attribute"), Some("(")] if tokens.len() >= 5 =>
                (3, tokens.len() - 2),
            | [Some("["), Some("[")] if tokens.len() >= 4 => (2, tokens.len() - 2),
            | [Some("__declspec"), Some("(")] if tokens.len() >= 3 => (2, tokens.len() - 1),
            | _ => {
                return Err(TargetOperation::ClangRefusal {
                    message: "expected an attribute that is specified using the GNU, C++11 or \
                              '__declspec' syntax",
                    source:  tokens.first().map_or(push, |token| token.source_vectors),
                });
            },
        };
        let mut target = None;
        let mut other = None;
        let mut index = begin;
        while index < end {
            let mut name = index;
            if tokens.get(index + 1).map(spelling) == Some(":")
                && tokens.get(index + 2).map(spelling) == Some(":")
            {
                name = index + 3;
            }
            let Some(&token) = tokens.get(name).filter(|_| name < end) else {
                break;
            };
            let after = if tokens.get(name + 1).map(spelling) == Some("(") {
                matching(tokens, name + 1, spelling).map_or(end, |close| close + 1)
            } else {
                name + 1
            };
            let written = spelling(&token);
            let bare = written.trim_start_matches("__").trim_end_matches("__");
            if token.kind.is_identifier() && bare == "target" && after > name + 2 {
                target = target.or_else(|| self.attribute_strings(&tokens[name + 2..after - 1]));
            } else if token.kind.is_identifier() {
                other = other.or_else(|| {
                    Some((
                        &*self.context.tu_arena().alloc_str(written),
                        token.source_vectors,
                    ))
                });
            }
            index = after;
            if tokens.get(index).map(spelling) == Some(",") {
                index += 1;
            }
        }
        Ok((target, other))
    }

    /// The text of adjacent unprefixed string literals `tokens`, and where
    /// the last stands.
    fn attribute_strings(&self, tokens: &[PreprocessorToken]) -> Option<TargetText<'tu>> {
        let mut text = ArenaString::new_in(self.context.tu_arena());
        let mut literal = None;
        for token in tokens {
            text.push_str(self.narrow_string(*token)?);
            literal = Some(token.source_vectors);
        }
        Some(TargetText {
            text:    text.into_str(),
            literal: literal?,
        })
    }
}

/// A `#pragma clang attribute` operand's `target` text, if it gives
/// functions one, and what bcc refuses of the pragma, kept to report.
type PragmaOperand<'tu> = (Option<TargetText<'tu>>, Option<TargetOperation<'tu>>);

/// The text of a `target` among a pragma's attributes, and the name of the
/// first other attribute, with where it stands.
type PragmaAttributes<'tu> = (Option<TargetText<'tu>>, Option<(&'tu str, SourceVectors)>);

/// The attribute subject rules Clang knows (`SubjectMatchRule` in its
/// `Attr.td`); another name is its error.
const SUBJECT_RULES: [&str; 17] = [
    "block",
    "enum",
    "enum_constant",
    "field",
    "function",
    "hasType",
    "namespace",
    "objc_category",
    "objc_class",
    "objc_implementation",
    "objc_interface",
    "objc_method",
    "objc_property",
    "objc_protocol",
    "record",
    "type_alias",
    "variable",
];

/// The index of the token that closes the parenthesis or bracket at
/// `open` in `tokens`.
fn matching<'s>(
    tokens: &[PreprocessorToken],
    open: usize,
    spelling: impl Fn(&PreprocessorToken) -> &'s str,
) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match spelling(token) {
            | "(" | "[" => depth += 1,
            | ")" | "]" => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            },
            | _ => {},
        }
    }
    None
}

/// The first `text` token between `begin` and `end` outside every nested
/// parenthesis or bracket.
fn top_level<'s>(
    tokens: &[PreprocessorToken],
    begin: usize,
    end: usize,
    text: &str,
    spelling: impl Fn(&PreprocessorToken) -> &'s str,
) -> Option<usize> {
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().take(end).skip(begin) {
        match spelling(token) {
            | "(" | "[" => depth += 1,
            | ")" | "]" => depth = depth.saturating_sub(1),
            | found if found == text && depth == 0 => return Some(index),
            | _ => {},
        }
    }
    None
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
