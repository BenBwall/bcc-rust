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
use crate::translation_phases::{
    parsing::AttributeSyntax,
    preprocessing::{
        StringTokenType,
        TokenType,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Refuses `attribute`, written in `specifier` on `subject` (`None` for
    /// a type name), when it is GCC's `strub` in a mode that changes calls.
    pub(super) fn check_strub(
        &mut self,
        subject: Option<Subject>,
        specifier: &AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) {
        // GCC knows the attribute in its GNU and `gnu::` spellings.
        if attribute.name != "strub"
            || !matches!(
                (specifier.syntax, attribute.namespace),
                (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
            )
        {
            return;
        }
        let at_calls = match attribute.arguments {
            | None => true,
            | Some(&[token]) => match token.kind {
                | TokenType::String(StringTokenType::String(id)) =>
                    self.context.literal_text_in(self.scratch, id, false) == Some("at-calls"),
                | _ => false,
            },
            | Some(_) => false,
        };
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
        if at_calls && callable {
            self.refuse(UnsupportedAttribute::StrubAtCalls, specifier.source_vectors);
        }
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
