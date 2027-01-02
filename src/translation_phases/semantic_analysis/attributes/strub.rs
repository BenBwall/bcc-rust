//! GCC's `strub` (stack scrubbing), which bcc does not implement. Its
//! "at-calls" mode, which `strub` without an argument means on a function
//! or a function type, changes the function's interface: GCC 14 passes it a
//! hidden watermark pointer and brackets its body with `__strub_enter` and
//! `__strub_leave`, and calls through a pointer to such a type the same way.
//! Such a function, function type or call is refused by name, under both
//! identities (Clang does not know the attribute, and its own build of a
//! call to a GCC-compiled function would pass no watermark). The other
//! modes keep every call as it is, measured from GCC 14's code: "callable"
//! and "disabled" change nothing, and "internal", or `strub` on a variable,
//! scrubs the stack inside a wrapper whose interface is the function's
//! own. bcc accepts those and does not scrub.
//! GNU extension: GCC manual, "Common Function Attributes", `strub`, and
//! "Common Variable Attributes", `strub`.

use super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        TypeId,
        facts::UnsupportedAttribute,
        types::TypeKind,
    },
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    configuration::DiagnosticGroup,
    diagnostics::format_in,
    translation_phases::{
        parsing::AttributeSyntax,
        preprocessing::{
            StringTokenType,
            TokenType,
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Under GCC's rules, `attribute`, written in `specifier` on `subject`
    /// (`None` for a type name), when it is GCC's `strub`: GCC 14's warning
    /// for a mode it does not know and for an argument on what is no
    /// function, its error for two arguments, and the refusal by name of a
    /// mode that changes calls. Clang does not know the attribute: under its
    /// identity it is Clang's unknown attribute and nothing more, as Clang
    /// gives a call no watermark.
    pub(super) fn check_strub(
        &mut self,
        subject: Option<Subject>,
        specifier: &AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) {
        // GCC knows the attribute in its GNU and `gnu::` spellings.
        if attribute.name != "strub"
            || !self.gcc_identity()
            || !matches!(
                (specifier.syntax, attribute.namespace),
                (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
            )
        {
            return;
        }
        let callable = match subject {
            | Some(Subject::Function { .. }) | None => true,
            | Some(
                Subject::Object { binding, .. }
                | Subject::Typedef(Some(binding))
                | Subject::Parameter(Some(binding)),
            ) => self.function_or_function_pointer(self.bindings[binding].ty),
            | Some(Subject::Member(Some((_, _, ty)))) => self.function_or_function_pointer(ty),
            | Some(Subject::Typedef(None) | Subject::Parameter(None) | Subject::Member(None)) =>
                false,
        };
        let arguments = attribute.arguments.unwrap_or_default();
        if attribute.argument_count(self.context) > 1 {
            let at = self.strub_location(attribute);
            self.attribute_refusal(
                "wrong number of arguments specified for 'strub' attribute",
                at,
            );
            return;
        }
        let at_calls = match arguments {
            | [] => true,
            | &[token] => match token.kind {
                | TokenType::String(StringTokenType::String(id)) => {
                    let mode = self.context.literal_text_in(self.scratch, id, false);
                    if !callable {
                        self.strub_warning(
                            "ignoring attribute 'strub' because of excess arguments starting at",
                            arguments,
                            attribute,
                        );
                        return;
                    }
                    if !matches!(
                        mode,
                        Some("at-calls" | "internal" | "callable" | "disabled")
                    ) {
                        self.strub_warning(
                            "'strub' attribute ignored because of argument",
                            arguments,
                            attribute,
                        );
                        return;
                    }
                    mode == Some("at-calls")
                },
                | _ => {
                    self.strub_warning(
                        if callable {
                            "'strub' attribute ignored because of argument"
                        } else {
                            "ignoring attribute 'strub' because of excess arguments starting at"
                        },
                        arguments,
                        attribute,
                    );
                    return;
                },
            },
            | _ => {
                self.strub_warning(
                    if callable {
                        "'strub' attribute ignored because of argument"
                    } else {
                        "ignoring attribute 'strub' because of excess arguments starting at"
                    },
                    arguments,
                    attribute,
                );
                return;
            },
        };
        if at_calls && callable {
            self.refuse(UnsupportedAttribute::StrubAtCalls, specifier.source_vectors);
        }
    }

    /// GCC's warning `words` about `strub`'s argument, quoted as written.
    fn strub_warning(
        &mut self,
        words: &str,
        arguments: &[crate::translation_phases::preprocessing::Token],
        attribute: WrittenAttribute<'_>,
    ) {
        let mut argument = ArenaVec::new_in(self.scratch);
        for token in arguments {
            argument.extend_from_slice(
                self.context
                    .string_cache
                    .at(token.contents)
                    .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                    .as_bytes(),
            );
        }
        let argument = core::str::from_utf8(&argument)
            .unwrap_or("")
            .trim_matches(|c: char| c == '\0' || c.is_whitespace());
        let text = format_in!(self.scratch, "{words} '{argument}'");
        let at = self.strub_location(attribute);
        self.attribute_warning(DiagnosticGroup::GccAttributes, text, at);
    }

    /// Where GCC reports `strub`'s argument: at the first token of the
    /// declaration it is written on.
    fn strub_location(
        &self,
        attribute: WrittenAttribute<'_>,
    ) -> crate::translation_phases::SourceVectors {
        self.attributes
            .declaration_start
            .map_or(attribute.source, |_| {
                crate::translation_phases::Context::first_token_vector(
                    self.declaration_site(attribute.source),
                )
            })
    }

    /// Whether `ty` is a function type or a pointer to one.
    fn function_or_function_pointer(&self, ty: TypeId) -> bool {
        let ty = self.types.non_atomic(ty).unqualified();
        match self.types.nodes[ty.index] {
            | TypeKind::Function { .. } => true,
            | TypeKind::Pointer(target) => matches!(
                self.types.nodes[self.types.non_atomic(target).unqualified().index],
                TypeKind::Function { .. }
            ),
            | _ => false,
        }
    }
}
