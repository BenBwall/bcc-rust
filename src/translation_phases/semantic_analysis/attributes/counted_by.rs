//! Clang's checks of the member a `counted_by` family attribute names,
//! which bcc otherwise accepts and leaves to the object-size queries: the
//! argument must be one identifier, naming an earlier member of the same
//! record whose type is an integer type other than `bool`. Clang 23 reports
//! an identifier nothing declares as undeclared, one naming an object
//! outside the record as "not inside structure", and anything but an
//! identifier as no simple declaration reference, each at the argument.
//! GCC 14 does not know the attribute (GCC 15 does); GCC's identity accepts
//! it as before.
//! Clang: `Sema::CheckCountedByAttrOnField` in
//! `clang/lib/Sema/SemaBoundsSafety.cpp`.
//! Clang extension: Clang Attributes Reference, `counted_by`.

use super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        BindingKind,
        Namespace,
        SemanticErrorKind,
        collection::Collection,
        types::{
            Member,
            Scalar,
            TypeKind,
        },
    },
    written::WrittenAttribute,
};
use crate::{
    diagnostics::format_in,
    translation_phases::{
        SourceVectors,
        preprocessing::TokenType,
    },
    util::{
        bump::ArenaVec,
        string_cache::StringCacheId,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Under Clang's rules, checks the `counted_by` family attributes of
    /// `lists`, written on a member of the record whose earlier members are
    /// `members`.
    pub(in crate::translation_phases::semantic_analysis) fn check_counted_by(
        &mut self,
        tag: usize,
        members: &'s Collection<'s, Member>,
        lists: &[&'tu AttributeSpecifier<'tu>],
        member: SourceVectors,
    ) {
        if self.gcc_identity() {
            return;
        }
        let union = self.types.tags[tag].kind == super::super::types::TagKind::Union;
        for &specifier in lists {
            if specifier.recovered {
                continue;
            }
            for attribute in self.written_attributes_named(
                specifier,
                &[
                    "counted_by",
                    "counted_by_or_null",
                    "sized_by",
                    "sized_by_or_null",
                ],
            ) {
                // Clang counts only a structure's members.
                if union {
                    let message = format_in!(
                        self.scratch,
                        "'{}' cannot be applied to a union member",
                        attribute.name.trim_matches('_')
                    );
                    let at = self.context.retain_source_start(member);
                    self.target_refusal(message, at);
                    continue;
                }
                self.check_counted_by_argument(tag, members, attribute);
            }
        }
    }

    fn check_counted_by_argument(
        &mut self,
        tag: usize,
        members: &'s Collection<'s, Member>,
        attribute: WrittenAttribute<'_>,
    ) {
        let name = attribute.name.trim_matches('_');
        let Some(arguments) = attribute.arguments else {
            return;
        };
        let Some(first) = arguments.first() else {
            return;
        };
        // A comma is Clang's parse error, which bcc's argument count gives.
        if arguments.iter().any(|token| {
            matches!(
                token.kind,
                TokenType::Operator(
                    crate::translation_phases::preprocessing::OperatorTokenType::Comma
                )
            )
        }) {
            return;
        }
        let at = self.context.retain_source_start(first.source_vectors);
        let &[token] = arguments else {
            let message = format_in!(
                self.scratch,
                "'{name}' argument must be a simple declaration reference"
            );
            self.target_refusal(message, at);
            return;
        };
        if !matches!(token.kind, TokenType::Identifier) {
            let message = format_in!(
                self.scratch,
                "'{name}' argument must be a simple declaration reference"
            );
            self.target_refusal(message, at);
            return;
        }
        let mut found = None;
        let mut next = members.head.get();
        while let Some(link) = next {
            let member = link.value;
            if member
                .name
                .is_some_and(|member| member.name == token.contents)
            {
                found = Some(member.ty);
                break;
            }
            next = link.next;
        }
        let spelled = self.context.string_cache.at(token.contents);
        match found {
            | Some(ty) => {
                let integer = match self.types.nodes[self.types.non_atomic(ty).unqualified().index]
                {
                    | TypeKind::Scalar(scalar) =>
                        self.types.target.integer(scalar).is_some() && scalar != Scalar::Bool,
                    | TypeKind::Pointer(_) | TypeKind::Array(..) | TypeKind::Function { .. } =>
                        false,
                    | _ => true,
                };
                if !integer {
                    let message = format_in!(
                        self.scratch,
                        "'{name}' requires a non-boolean integer type argument"
                    );
                    self.target_refusal(message, at);
                }
            },
            // A member of an earlier anonymous structure or union.
            | None if self.member_names.contains_key(&(tag, token.contents)) => {},
            | None => {
                let message = match self.lookup(Namespace::Ordinary, token.contents) {
                    | Some(entry) if self.bindings[entry.binding].kind == BindingKind::Object =>
                        Some(format_in!(
                            self.scratch,
                            "field '{spelled}' in '{name}' not inside structure"
                        )),
                    | Some(_) => None,
                    | None => Some(format_in!(
                        self.scratch,
                        "use of undeclared identifier '{spelled}'"
                    )),
                };
                let Some(message) = message else {
                    return;
                };
                let message = self.context.string_cache.intern(message);
                // An untagged structure or union may be an anonymous member
                // of the record being defined, whose earlier members Clang
                // searches too: the record that takes it decides.
                if self.types.tags[tag].name.is_none() {
                    self.attributes.pending_counts.push(PendingCount {
                        tag,
                        name: token.contents,
                        message,
                        at,
                    });
                } else {
                    self.error(
                        SemanticErrorKind::InvalidTargetAttribute,
                        at,
                        Some(message),
                        None,
                    );
                }
            },
        }
    }

    /// The record `parent` takes the untagged record `inner` as an anonymous
    /// member: a count that `inner` names and does not declare is found
    /// among `parent`'s earlier members, or waits on `parent` when it is
    /// untagged too, or is Clang's error.
    pub(in crate::translation_phases::semantic_analysis) fn anonymous_counts(
        &mut self,
        parent: usize,
        inner: usize,
    ) {
        let pending = core::mem::replace(
            &mut self.attributes.pending_counts,
            ArenaVec::new_in(self.scratch),
        );
        for &count in &pending {
            if count.tag != inner {
                self.attributes.pending_counts.push(count);
            } else if self.member_names.contains_key(&(parent, count.name)) {
            } else if self.types.tags[parent].name.is_none() {
                self.attributes.pending_counts.push(PendingCount {
                    tag: parent,
                    ..count
                });
            } else {
                self.error(
                    SemanticErrorKind::InvalidTargetAttribute,
                    count.at,
                    Some(count.message),
                    None,
                );
            }
        }
    }

    /// Reports each count no enclosing record declared, once the unit ends.
    pub(in crate::translation_phases::semantic_analysis) fn finish_counts(&mut self) {
        let pending = core::mem::replace(
            &mut self.attributes.pending_counts,
            ArenaVec::new_in(self.scratch),
        );
        for &count in &pending {
            self.error(
                SemanticErrorKind::InvalidTargetAttribute,
                count.at,
                Some(count.message),
                None,
            );
        }
    }
}

/// A count an untagged record names without declaring it, which the record
/// taking it as an anonymous member may declare.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct PendingCount {
    tag:     usize,
    name:    StringCacheId,
    message: StringCacheId,
    at:      SourceVectors,
}
