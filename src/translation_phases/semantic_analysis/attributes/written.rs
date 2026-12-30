//! Attribute entries as written: the vendor namespace, the name and the
//! tokens of its parenthesized arguments. Only names at attribute-list
//! depth count; identifiers inside arguments never name attributes.
//! GNU extension: GCC manual, "Attribute Syntax".
//! <https://gcc.gnu.org/onlinedocs/gcc/Attribute-Syntax.html>
//! C23: §6.7.13.2p1, pp. 142-143; PDF pp. 155-156 (standard attribute
//! syntax and prefixed names).

use std::cell::RefCell;

use rustc_hash::FxBuildHasher;

use crate::{
    configuration::CompilerIdentity,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            AttributePosition,
            AttributeSpecifier,
            AttributeSyntax,
        },
        preprocessing::Token,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

/// One attribute of a specifier list.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct WrittenAttribute<'a> {
    /// `gnu` in `[[gnu::weak]]`, without surrounding underscores.
    pub(in crate::translation_phases::semantic_analysis) namespace: Option<&'a str>,
    /// The name without surrounding underscores: `weak` for `__weak__`.
    /// A `__declspec` name keeps its spelling, as Clang matches it.
    pub(in crate::translation_phases::semantic_analysis) name: &'a str,
    /// The name's position in the specifier's tokens, which keys parsed
    /// argument expressions.
    pub(in crate::translation_phases::semantic_analysis) index: usize,
    /// The tokens between the argument parentheses, if there are any.
    pub(in crate::translation_phases::semantic_analysis) arguments: Option<&'a [Token]>,
    pub(super) source: SourceVectors,
    /// Where the attribute begins: its namespace, if written, else its
    /// name, where Clang reports some of its faults.
    pub(in crate::translation_phases::semantic_analysis) scope_source: SourceVectors,
}

impl WrittenAttribute<'_> {
    /// The comma-separated arguments, split at parenthesis depth zero.
    pub(super) fn argument_count(&self, context: &Context<'_>) -> usize {
        let Some(tokens) = self.arguments else {
            return 0;
        };
        if tokens.is_empty() {
            return 0;
        }
        let mut depth = 0usize;
        let mut count = 1;
        for token in tokens {
            match context.string_cache.at(token.contents) {
                | "(" | "[" | "{" => depth += 1,
                | ")" | "]" | "}" => depth = depth.saturating_sub(1),
                | "," if depth == 0 => count += 1,
                | _ => {},
            }
        }
        count
    }
}

/// The token position and name of every attribute of `specifier` that the
/// catalog knows in its written spelling and namespace, in source order.
/// Type construction reads representation attributes through it, so an
/// unknown vendor name such as `[[clang::vector_size]]` stays unknown there
/// as it is in the name pass.
pub(in crate::translation_phases::semantic_analysis) fn known_names<'a>(
    specifier: &'a AttributeSpecifier<'_>,
    context: &'a Context<'_>,
) -> impl Iterator<Item = (usize, &'a str)> {
    let configuration = context.configuration;
    written(specifier, context)
        .filter(move |attribute| {
            super::catalog::rule(
                specifier.syntax,
                attribute.namespace,
                attribute.name,
                configuration,
            )
            .is_some()
        })
        .map(move |attribute| {
            // Microsoft's `__declspec(align(N))` is Clang's `aligned`
            // attribute in another spelling, with the same meaning.
            let name = if specifier.syntax == AttributeSyntax::Msvc && attribute.name == "align" {
                "aligned"
            } else {
                attribute.name
            };
            (attribute.index, name)
        })
}

/// How `specifier` writes the `fallthrough` attribute, if it does, in a
/// spelling the compiler knows: GNU's, C23's, or the `gnu::` form of it.
/// C23: §6.7.13.6p1, p. 146; PDF p. 159. GNU extension: GCC manual,
/// "Statement Attributes".
pub(in crate::translation_phases::semantic_analysis) fn fallthrough_form(
    specifier: &AttributeSpecifier<'_>,
    context: &Context<'_>,
) -> Option<FallthroughForm> {
    let configuration = context.configuration;
    written(specifier, context)
        .find(|attribute| {
            attribute.name == "fallthrough"
                && super::catalog::rule(
                    specifier.syntax,
                    attribute.namespace,
                    attribute.name,
                    configuration,
                )
                .is_some()
        })
        .map(|attribute| FallthroughForm {
            // A scoped name begins at its scope, three tokens back: the
            // attribute tokens spell `::` as two `:` ([`written`]).
            start:       attribute
                .namespace
                .and_then(|_| specifier.tokens.get(attribute.index.checked_sub(3)?))
                .map_or(attribute.source, |scope| scope.source_vectors),
            site:        attribute.source,
            underscored: specifier
                .tokens
                .get(attribute.index)
                .is_some_and(|token| context.string_cache.at(token.contents).starts_with("__")),
            arguments:   attribute.arguments.is_some_and(|tokens| !tokens.is_empty()),
            list:        attribute.arguments.is_some(),
            scoped:      attribute.namespace.is_some(),
            standard:    specifier.syntax == AttributeSyntax::Standard,
        })
}

/// The `fallthrough` attribute as one attribute list writes it.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is one independent fact about the attribute's spelling."
)]
pub(in crate::translation_phases::semantic_analysis) struct FallthroughForm {
    /// Where it begins: its scope, or its name.
    pub(in crate::translation_phases::semantic_analysis) start:       SourceVectors,
    /// Its name.
    pub(in crate::translation_phases::semantic_analysis) site:        SourceVectors,
    /// It is written `__fallthrough__`.
    pub(in crate::translation_phases::semantic_analysis) underscored: bool,
    /// It has arguments, which it takes none of.
    pub(in crate::translation_phases::semantic_analysis) arguments:   bool,
    /// It has an argument list, empty or not.
    pub(in crate::translation_phases::semantic_analysis) list:        bool,
    /// It is `gnu::fallthrough`.
    pub(in crate::translation_phases::semantic_analysis) scoped:      bool,
    /// It is in `[[...]]`.
    pub(in crate::translation_phases::semantic_analysis) standard:    bool,
}

/// How `specifier` writes the `musttail` attribute, if it does, in a
/// spelling the compiler knows: Clang's GNU `musttail` and
/// `[[clang::musttail]]`. GCC 14 knows no `musttail` (GCC 15 added it): it
/// ignores `[[gnu::musttail]]` with a warning and rejects the GNU spelling
/// before a `return`, so under its identity no spelling requires a tail
/// call.
/// Clang extension: Clang Attributes Reference, `musttail`.
pub(in crate::translation_phases::semantic_analysis) fn musttail_form(
    specifier: &AttributeSpecifier<'_>,
    context: &Context<'_>,
) -> Option<MustTailForm> {
    let configuration = context.configuration;
    if configuration.compiler_identity() == CompilerIdentity::Gcc {
        return None;
    }
    written(specifier, context)
        .find(|attribute| {
            attribute.name.trim_matches('_') == "musttail"
                && super::catalog::rule(
                    specifier.syntax,
                    attribute.namespace,
                    attribute.name,
                    configuration,
                )
                .is_some()
        })
        .map(|attribute| MustTailForm {
            // A scoped name begins at its scope, three tokens back.
            start:     attribute
                .namespace
                .and_then(|_| specifier.tokens.get(attribute.index.checked_sub(3)?))
                .map_or(attribute.source, |scope| scope.source_vectors),
            arguments: attribute.arguments.is_some_and(|tokens| !tokens.is_empty()),
            scoped:    attribute.namespace.is_some(),
        })
}

/// The `musttail` attribute as one attribute list writes it.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct MustTailForm {
    /// Where it begins: its scope, or its name; Clang's diagnostics about
    /// it point there.
    pub(in crate::translation_phases::semantic_analysis) start:     SourceVectors,
    /// It has arguments, which it takes none of.
    pub(in crate::translation_phases::semantic_analysis) arguments: bool,
    /// It is `clang::musttail`.
    pub(in crate::translation_phases::semantic_analysis) scoped:    bool,
}

impl MustTailForm {
    /// The attribute as Clang names it in a diagnostic: `clang::musttail`
    /// or `musttail`, underscores dropped.
    pub(in crate::translation_phases::semantic_analysis) const fn spelling(self) -> &'static str {
        if self.scoped {
            "clang::musttail"
        } else {
            "musttail"
        }
    }
}

/// The attributes of `specifier` that mean anything where it stands, in
/// source order. This is the one place that keeps Clang's verdict on a type
/// position: under Clang's rules a standard list after a declaration
/// specifier or a declarator (`AttributePosition`) holds only Clang's type
/// attributes (`catalog::clang_type_attribute`) and the names bcc does not
/// know, whose unknown-attribute warning reads them here. Every other
/// attribute there has its verdict, unknown, ignored or an error, from
/// `Analyzer::type_position_attributes`, which reads `every_written`;
/// nothing else sees it, so no argument is checked, nothing applies it and
/// no second diagnostic names it. GCC's rules keep every attribute.
/// C23: §6.7.1 paragraph 9, p. 98; PDF p. 111; §6.7.7.2 paragraph 1,
/// p. 127; PDF p. 140.
/// Clang: `processTypeAttrs` in `clang/lib/Sema/SemaType.cpp`.
pub(in crate::translation_phases::semantic_analysis) fn written<'a>(
    specifier: &'a AttributeSpecifier<'_>,
    context: &'a Context<'_>,
) -> impl Iterator<Item = WrittenAttribute<'a>> {
    let configuration = context.configuration;
    let typed = (specifier.syntax == AttributeSyntax::Standard
        && configuration.compiler_identity() != CompilerIdentity::Gcc)
        .then_some(specifier.position)
        .filter(|&position| position != AttributePosition::Entity)
        .map(|position| position == AttributePosition::AfterSpecifier);
    every_written(specifier, context).filter(move |attribute| {
        typed.is_none_or(|after_specifier| {
            super::catalog::type_position_verdict(
                attribute.namespace,
                attribute.name,
                after_specifier,
                configuration,
            )
            .is_none()
        })
    })
}

/// Every attribute of `specifier`, in source order, wherever it stands
/// (`written` keeps those that mean anything there).
pub(super) fn every_written<'a>(
    specifier: &'a AttributeSpecifier<'_>,
    context: &'a Context<'_>,
) -> impl Iterator<Item = WrittenAttribute<'a>> {
    let tokens = specifier.tokens;
    let spelling = move |index: usize| {
        tokens.get(index).map_or("", |token: &Token| {
            context
                .string_cache
                .at(token.contents)
                .trim_end_matches('\0')
        })
    };
    let level = match spelling(0).trim_matches('_') {
        | "attribute" => 2,
        | "declspec" => 1,
        | _ => 0,
    };
    let mut depth = 0usize;
    let mut index = 0;
    std::iter::from_fn(move || {
        while index < tokens.len() {
            let current = index;
            index += 1;
            match spelling(current) {
                | "(" => depth += 1,
                | ")" => depth = depth.saturating_sub(1),
                | "," | ":" | "[" | "]" | "" => {},
                | text if depth == level => {
                    let mut namespace = None;
                    let mut name_index = current;
                    let mut name = text;
                    if spelling(current + 1) == ":" && spelling(current + 2) == ":" {
                        namespace = Some(text.trim_matches('_'));
                        name_index = current + 3;
                        name = spelling(name_index);
                        index = name_index + 1;
                        if name.is_empty() {
                            continue;
                        }
                    }
                    let mut arguments = None;
                    if spelling(index) == "(" {
                        let end = context.attribute_groups.close(tokens, index, spelling);
                        arguments = Some(&tokens[index + 1..end]);
                        index = (end + 1).min(tokens.len());
                    }
                    return Some(WrittenAttribute {
                        namespace,
                        name: if specifier.syntax == AttributeSyntax::Msvc {
                            name
                        } else {
                            name.trim_matches('_')
                        },
                        index: name_index,
                        arguments,
                        source: tokens[name_index].source_vectors,
                        scope_source: tokens[current].source_vectors,
                    });
                },
                | _ => {},
            }
        }
        None
    })
}

/// Where the long parenthesized groups of attribute tokens close, so that
/// finding the end of an attribute's arguments skips the groups nested in
/// them instead of reading their tokens again.
///
/// An attribute nested in another's arguments, as in
/// `__attribute__((aligned(sizeof(int __attribute__((aligned(8)))))))`, lies
/// inside every enclosing specifier's tokens, so each pass over the
/// specifiers of `n` nested levels would otherwise read `n` squared tokens.
/// A group is recorded by the addresses of its parentheses, which hold for
/// every specifier whose tokens are a range of the same retained copy
/// (`TokenCursor::retain_since`): the parser retains the tokens of an
/// attribute for the whole translation unit and never frees them, so an
/// address names one token for as long as the context lives. Groups of
/// fewer than [`Self::LONG`] tokens are not recorded: reading them again
/// costs little, and leaving them out keeps the table empty for ordinary
/// attributes.
pub(crate) struct AttributeGroups<'tu> {
    /// The address of each recorded group's `)`, by the address of its `(`.
    closes:  RefCell<ArenaMap<'tu, usize, usize>>,
    /// The positions of the `(`s of the groups being read, reused.
    pending: RefCell<ArenaVec<'tu, usize>>,
}

impl<'tu> AttributeGroups<'tu> {
    /// The fewest tokens between the parentheses of a recorded group.
    const LONG: usize = 32;

    pub(crate) fn new(arena: &'tu Bump) -> Self {
        Self {
            closes:  RefCell::new(ArenaMap::with_hasher_in(FxBuildHasher, arena)),
            pending: RefCell::new(ArenaVec::new_in(arena)),
        }
    }

    /// The position in `tokens` of the `)` that closes the `(` at `open`, or
    /// `tokens.len()` if none does: the first position after `open` where as
    /// many `)` as `(` have been read, as `spelling` spells the tokens. A
    /// recorded group inside is skipped whole; one that closes past the end
    /// of `tokens` cannot close in them, and neither can any group around
    /// it.
    fn close<'a>(
        &self,
        tokens: &[Token],
        open: usize,
        spelling: impl Fn(usize) -> &'a str,
    ) -> usize {
        let address = |index: usize| std::ptr::from_ref(&tokens[index]).addr();
        let mut closes = self.closes.borrow_mut();
        let mut pending = self.pending.borrow_mut();
        pending.clear();
        let mut index = open;
        while index < tokens.len() {
            match spelling(index) {
                | "(" =>
                    if let Some(&close) = closes.get(&address(index)) {
                        let close = (close - address(0)) / size_of::<Token>();
                        if close >= tokens.len() {
                            return tokens.len();
                        }
                        debug_assert_eq!(spelling(close), ")", "a recorded group closes");
                        if pending.is_empty() {
                            return close;
                        }
                        index = close;
                    } else {
                        pending.push(index);
                    },
                | ")" => {
                    let start = pending.pop().expect("the group at `open` is pending");
                    if index - start > Self::LONG {
                        _ = closes.insert(address(start), address(index));
                    }
                    if pending.is_empty() {
                        return index;
                    }
                },
                | _ => {},
            }
            index += 1;
        }
        tokens.len()
    }
}
