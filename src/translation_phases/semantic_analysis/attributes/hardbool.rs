//! GCC 14's `hardbool` type attribute, under the GCC identity only: Clang,
//! clang-cl, TCC and `cl` do not know it, so the other identities keep the
//! unknown-attribute warning. `hardbool`, `hardbool (false_value)` or
//! `hardbool (false_value, true_value)` on an integer type makes a boolean
//! type of that type's size and precision whose `false` and `true` are
//! stored as the two given patterns, by default `0` and the bitwise
//! negation of the false one. GCC builds an enumeration type for it, so
//! bcc gives it an anonymous complete enumeration [`Tag`] whose compatible
//! integer type is the attribute's operand and whose [`Tag::hardbool`]
//! holds the patterns: like GCC's, each such type is distinct, compatible
//! with that integer type, and laid out as it is.
//!
//! As GCC does, the attribute applies to the type of the entity a
//! declaration declares, wherever the declaration writes it: among the
//! specifiers, after the declarator, on a member or a parameter, or in a
//! type name. On anything but a plain integer type (`_Bool`, an
//! enumeration, a hardbool type, `_BitInt`, a floating, complex, pointer,
//! array, function or record type) it is an error, and so are more than
//! two arguments and two arguments that stand for one pattern. An argument
//! that is not an integer constant expression, on which GCC 14 crashes, is
//! refused with an error of bcc's own. An argument converted to a signed
//! operand type narrower than its own type that changes value warns, in
//! GCC's words, under `-Wattributes`; a bit-field of a hardbool type holds
//! the patterns cut to its width, with the same warning for a signed one
//! that changes and an error when the two become one
//! ([`Analyzer::hardbool_bit_field`]).
//!
//! How values of the type convert, and what bcc refuses, is in
//! `semantic-analysis.md` ("GCC hardbool types").
//! GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>

use std::cell::Cell;

use super::{
    super::{
        Analyzer,
        Declarator,
        DeclaredAlignment,
        Integer,
        SemanticErrorKind,
        SpecifierExtension,
        SpecifierExtensionKind,
        WideStore,
        compiler_wording::ConversionSite,
        errors::HardboolFault,
        expressions::ExpressionInfo,
        types::{
            Hardbool,
            Member,
            Scalar,
            Tag,
            TagKind,
            TypeId,
            TypeKind,
            extend,
        },
    },
    written::WrittenAttribute,
};
use crate::{
    configuration::DiagnosticGroup,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributeSpecifier,
            AttributeSyntax,
            syntax::{
                BinaryOperator,
                Expression,
                ExpressionType,
            },
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// The type `ty` that a declaration declares, with each `hardbool`
    /// attribute it writes applied in source order. A diagnostic names
    /// the declared identifier, as GCC's does, or else the attribute.
    pub(in crate::translation_phases::semantic_analysis) fn hardbool_declaration(
        &mut self,
        mut ty: TypeId,
        declaration: DeclaredAlignment<'tu>,
    ) -> TypeId {
        if !self.hardbool_written {
            return ty;
        }
        let mut lists =
            self.declaration_attribute_lists(declaration.extensions, declaration.declarator);
        let mut chain = declaration.attributes;
        let start = lists.len();
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                lists.push(specifier);
            }
            chain = item.next;
        }
        // Chains are linked in reverse source order.
        lists[start..].reverse();
        let site = declaration
            .declarator
            .and_then(Declarator::identifier)
            .map(|identifier| identifier.source_vectors);
        for specifier in lists {
            for attribute in self.written_attributes_named(specifier, &["hardbool"]) {
                if self.is_hardbool(specifier.syntax, attribute) {
                    ty = self.hardbool_type(
                        ty,
                        specifier,
                        attribute,
                        site.unwrap_or(attribute.source),
                    );
                }
            }
        }
        ty
    }

    /// GCC's error for a `hardbool` attribute among the specifiers or on
    /// the declarator of a function definition, whose function type is no
    /// integer type.
    pub(in crate::translation_phases::semantic_analysis) fn hardbool_function(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Declarator<'tu>,
    ) {
        if !self.hardbool_written {
            return;
        }
        let site = declarator
            .identifier()
            .map(|identifier| identifier.source_vectors);
        for specifier in self.declaration_attribute_lists(specifiers, Some(declarator)) {
            for attribute in self.written_attributes_named(specifier, &["hardbool"]) {
                if self.is_hardbool(specifier.syntax, attribute) {
                    self.hardbool_error(HardboolFault::Type, site.unwrap_or(attribute.source));
                }
            }
        }
    }

    /// GCC's error for a `hardbool` attribute on a structure, union or
    /// enumeration specifier, before its tag or after its body, which names
    /// no integer type; reported at the tag, else at the specifier.
    pub(in crate::translation_phases::semantic_analysis) fn hardbool_tag(
        &mut self,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
        site: SourceVectors,
    ) {
        if !self.hardbool_written {
            return;
        }
        let mut chain = attributes;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                for attribute in self.written_attributes_named(specifier, &["hardbool"]) {
                    if self.is_hardbool(specifier.syntax, attribute) {
                        self.hardbool_error(HardboolFault::Type, site);
                    }
                }
            }
            chain = item.next;
        }
    }

    /// Checks a bit-field member of a hardbool type at `end`, its declarator
    /// (GCC reports at the record's closing brace): the patterns are cut
    /// to the field's width, which warns for a signed type when a pattern
    /// changes, as GCC's conversion to the narrower hardbool type it gives
    /// the bit-field does, and is an error when the two become one.
    pub(in crate::translation_phases::semantic_analysis) fn hardbool_bit_field(
        &mut self,
        member: Member,
        end: SourceVectors,
    ) {
        let (Some(width), Some(patterns)) = (member.width, self.types.hardbool(member.ty)) else {
            return;
        };
        let Some((bits, signed)) = self.integer_type(member.ty) else {
            return;
        };
        if width >= bits {
            return;
        }
        // GCC 14 refuses a zero-width field of an unsigned hardbool type,
        // whose two patterns cut to no bits are one, and accepts a signed
        // one silently (verified for several widths and patterns).
        if width == 0 {
            if !signed {
                let ty = self.hardbool_spelling(member.ty);
                self.hardbool_values(ty, end);
            }
            return;
        }
        let narrow = patterns.in_width(width, signed);
        if signed {
            let to = self.hardbool_spelling(member.ty);
            for (cut, false_value) in [(narrow.false_value, true), (narrow.true_value, false)] {
                // GCC converts the written argument to the narrow type; it
                // computes a default pattern in that type itself, which
                // changes nothing, as cutting commutes with negation.
                if let Some(written) = self.hardbool_written(member.ty, false_value)
                    && self.hardbool_changes(written.0, cut, width)
                {
                    self.hardbool_overflow(written, to, cut, end);
                }
            }
        }
        if narrow.false_value == narrow.true_value {
            let ty = self.hardbool_spelling(member.ty);
            self.hardbool_values(ty, end);
        }
    }

    /// Whether `source` cannot convert as by assignment to `target`, a
    /// hardbool type, which GCC reports as incompatible types in its words
    /// for `site` at `report`: a pointer, an array, a function or an
    /// aggregate, which converts to the type by a cast only.
    pub(in crate::translation_phases::semantic_analysis) fn hardbool_incompatible(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        site: ConversionSite,
        report: SourceVectors,
    ) -> bool {
        if self.types.hardbool(target).is_none() || self.types.unanalyzed(source.ty) {
            return false;
        }
        let (from, _) = self.value_conversion(source);
        if self.arithmetic(from) || self.types.unanalyzed(from) {
            return false;
        }
        let to = self.hardbool_spelling(self.types.non_atomic(target).unqualified());
        let from = self.hardbool_spelling(from);
        let words = match site {
            | ConversionSite::Assignment => crate::diagnostics::format_in!(
                self.scratch,
                "incompatible types when assigning to type '{to}' from type '{from}'"
            ),
            | ConversionSite::Initialization => crate::diagnostics::format_in!(
                self.scratch,
                "incompatible types when initializing type '{to}' using type '{from}'"
            ),
            | ConversionSite::Return => crate::diagnostics::format_in!(
                self.scratch,
                "incompatible types when returning type '{from}' but '{to}' was expected"
            ),
            | ConversionSite::Argument {
                position,
                callee: Some(callee),
            } => {
                let callee = self.context.string_cache.at(callee);
                crate::diagnostics::format_in!(
                    self.scratch,
                    "incompatible type for argument {position} of '{callee}'"
                )
            },
            | ConversionSite::Argument { position, .. } => crate::diagnostics::format_in!(
                self.scratch,
                "incompatible type for argument {position}"
            ),
            | ConversionSite::Other => crate::diagnostics::format_in!(
                self.scratch,
                "incompatible types when converting type '{from}' to '{to}'"
            ),
        };
        let name = self.context.string_cache.intern(words);
        self.error(
            SemanticErrorKind::Hardbool(HardboolFault::Incompatible),
            report,
            Some(name),
            None,
        );
        true
    }

    /// bcc's refusal of the binary operators GCC 14 computes on a hardbool
    /// operand's stored pattern: a compound assignment of a hardbool object
    /// and a hardbool subscript; `None` for any other.
    pub(in crate::translation_phases::semantic_analysis) fn hardbool_operation(
        &mut self,
        e: &'tu Expression<'tu>,
        op: BinaryOperator,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
    ) -> Option<ExpressionInfo<'tu>> {
        use BinaryOperator as B;
        let fault = match op {
            | B::Subscript
                if self.types.hardbool(left.ty).is_some()
                    || self.types.hardbool(right.ty).is_some() =>
                HardboolFault::Subscript,
            | B::MultiplicationAssignment
            | B::DivisionAssignment
            | B::ModuloAssignment
            | B::AdditionAssignment
            | B::SubtractionAssignment
            | B::LeftShiftAssignment
            | B::RightShiftAssignment
            | B::BitwiseAndAssignment
            | B::BitwiseXorAssignment
            | B::BitwiseOrAssignment
                if self.types.hardbool(left.ty).is_some() =>
                HardboolFault::Update,
            | _ => return None,
        };
        Some(self.invalid_expression(e, SemanticErrorKind::Hardbool(fault)))
    }

    /// Whether a conversion to `ty` takes the truth of its operand: `ty` is
    /// `_Bool` or a hardbool type, atomic or not. A folded value of a
    /// hardbool type is that truth, 0 or 1; the pattern standing for it
    /// is what an object of the type holds.
    pub(in crate::translation_phases::semantic_analysis) fn truth_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(ty).index],
            TypeKind::Scalar(Scalar::Bool)
        ) || self.types.hardbool(ty).is_some()
    }

    /// Whether `attribute` is GCC's `hardbool` under the GCC identity, in
    /// the GNU or `gnu::` spelling.
    pub(super) fn is_hardbool(
        &self,
        syntax: AttributeSyntax,
        attribute: WrittenAttribute<'_>,
    ) -> bool {
        self.context.configuration.hardbool()
            && attribute.name == "hardbool"
            && matches!(
                (syntax, attribute.namespace),
                (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
            )
    }

    /// `ty` made a hardbool type by `attribute` of `specifier`, or `ty`
    /// itself after an error at `site`. Qualifiers, atomicity and a
    /// typedef's alignment carry over to the new type.
    fn hardbool_type(
        &mut self,
        ty: TypeId,
        specifier: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
        site: SourceVectors,
    ) -> TypeId {
        if self.types.unanalyzed(ty) {
            return ty;
        }
        if attribute.argument_count(self.context) > 2 {
            self.hardbool_error(HardboolFault::ArgumentCount, site);
            return ty;
        }
        let atomic = matches!(self.types.nodes[ty.index], TypeKind::Atomic(_));
        let value = self.types.non_atomic(ty);
        let base = match self.types.nodes[value.index] {
            | TypeKind::Scalar(scalar) if scalar.integer() && scalar != Scalar::Bool => scalar,
            | _ => {
                self.hardbool_error(HardboolFault::Type, site);
                return ty;
            },
        };
        let Some((bits, signed)) = self.types.target.integer(base) else {
            self.hardbool_error(HardboolFault::Type, site);
            return ty;
        };
        let Some(arguments) = self.hardbool_arguments(specifier, attribute, site) else {
            return ty;
        };
        let to = self.hardbool_spelling(value.unqualified());
        let mut converted = [0_i128; 2];
        for (slot, argument) in converted.iter_mut().zip(arguments) {
            let Some(written) = argument else {
                continue;
            };
            let value = extend(written.0.value, bits, signed);
            if signed && self.hardbool_changes(written.0, value, bits) {
                self.hardbool_overflow(written, to, value, site);
            }
            *slot = value;
        }
        let false_value = converted[0];
        let true_value = if arguments[1].is_some() {
            converted[1]
        } else {
            extend(!false_value, bits, signed)
        };
        if false_value == true_value {
            self.hardbool_values(to, site);
            return ty;
        }
        let Some(layout) = self.types.target.scalar(base) else {
            return ty;
        };
        let patterns = self.types.tu.alloc(Hardbool {
            false_value,
            true_value,
        });
        self.types.any_hardbool = true;
        let id = self.types.tags.len();
        let tag = self.types.tu.alloc(Tag {
            name:                 None,
            kind:                 TagKind::Enum,
            members:              Cell::new(&[]),
            fields:               Cell::new(&[]),
            layout:               Cell::new(Some(layout)),
            variable:             Cell::new(None),
            variable_members:     Cell::new(false),
            complete:             Cell::new(true),
            tainted:              Cell::new(false),
            unmodeled:            Cell::new(None),
            contains_flexible:    Cell::new(false),
            contains_atomic:      Cell::new(false),
            compatible:           Cell::new(base),
            packed:               Cell::new(false),
            microsoft_layout:     Cell::new(None),
            transparent:          Cell::new(false),
            reverse_storage:      Cell::new(false),
            hardbool:             Cell::new(Some(&*patterns)),
            underlying:           Cell::new(None),
            // Not an enumeration of members: never compared as one.
            enumerators:          Cell::new(None),
            max_member_alignment: Cell::new(0),
            alignment:            Cell::new(0),
            required_alignment:   Cell::new(0),
        });
        self.types.tags.push(tag);
        let made = self.types.intern(TypeKind::Tag(id));
        let made = if atomic {
            self.types.intern(TypeKind::Atomic(made))
        } else {
            made.qualified(value.qualifiers)
        };
        _ = self.hardbool_operands.insert(id, arguments);
        made.qualified(made.qualifiers | ty.qualifiers)
            .with_alignment(ty.alignment)
    }

    /// The value and type of the argument that wrote the pattern
    /// `false_value` (or the true one) of the hardbool type `ty`, as GCC
    /// names them in a warning; `None` for a default pattern.
    fn hardbool_written(&self, ty: TypeId, false_value: bool) -> Option<(Integer, TypeId)> {
        let ty = self.types.non_atomic(ty).unqualified();
        let TypeKind::Tag(id) = self.types.nodes[ty.index] else {
            return None;
        };
        let operands = self.hardbool_operands.get(&id)?;
        if false_value {
            operands[0]
        } else {
            operands[1]
        }
    }

    /// The values and types of the attribute's up to two arguments, each an
    /// integer constant expression, or `None` after an error at `site`.
    /// The parser keeps the argument list as one comma expression.
    fn hardbool_arguments(
        &mut self,
        specifier: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
        site: SourceVectors,
    ) -> Option<[Option<(Integer, TypeId)>; 2]> {
        let mut leaves: ArenaVec<'_, &'tu Expression<'tu>> = ArenaVec::new_in(self.scratch);
        let mut work: ArenaVec<'_, &'tu Expression<'tu>> = ArenaVec::new_in(self.scratch);
        work.extend(
            specifier
                .arguments
                .iter()
                .filter(|argument| argument.index == attribute.index)
                .map(|argument| argument.expression),
        );
        while let Some(expression) = work.pop() {
            if let ExpressionType::Binary {
                operator: BinaryOperator::Comma,
                left_expression,
                right_expression,
            } = expression.kind
            {
                work.push(right_expression);
                work.push(left_expression);
                continue;
            }
            leaves.push(expression);
        }
        let written = attribute.argument_count(self.context);
        if leaves.len() != written {
            // An argument the parser kept as tokens.
            self.hardbool_error(HardboolFault::Argument, site);
            return None;
        }
        if leaves.len() > 2 {
            self.hardbool_error(HardboolFault::ArgumentCount, site);
            return None;
        }
        let mut arguments = [None; 2];
        for (slot, &expression) in arguments.iter_mut().zip(leaves.iter()) {
            let info = self.expression_info(expression);
            // The exact value, of any width: a pattern takes its low bits.
            let value = info
                .integer
                .filter(|_| info.ice && self.integer_type(info.ty).is_some());
            let Some(value) = value else {
                self.hardbool_error(HardboolFault::Argument, expression.source_vectors);
                return None;
            };
            *slot = Some((value, info.ty.unqualified()));
        }
        Some(arguments)
    }

    /// `ty` in GCC's words: an anonymous enumeration, which a hardbool type
    /// is, as `enum <anonymous>`.
    fn hardbool_spelling(&self, ty: TypeId) -> &'tu str {
        if let TypeKind::Tag(id) = self.types.nodes[self.types.non_atomic(ty).index]
            && self.types.tags[id].name.is_none()
            && self.types.tags[id].kind == TagKind::Enum
        {
            return "enum <anonymous>";
        }
        self.type_spelling(ty, true).unwrap_or_default()
    }

    fn hardbool_error(&mut self, fault: HardboolFault, site: SourceVectors) {
        self.error(SemanticErrorKind::Hardbool(fault), site, None, None);
    }

    /// GCC's error for two patterns that are one in type `ty`.
    fn hardbool_values(&mut self, ty: &str, site: SourceVectors) {
        let words = crate::diagnostics::format_in!(
            self.scratch,
            "`hardbool` attribute requires different values for `false` and `true` for type `{ty}`"
        );
        let name = self.context.string_cache.intern(words);
        self.error(
            SemanticErrorKind::Hardbool(HardboolFault::Values),
            site,
            Some(name),
            None,
        );
    }

    /// Whether GCC's conversion of the argument `written` to a signed type
    /// of `bits` bits, which gives `converted`, changes it: whether
    /// `converted` converted back to the argument's type differs from it
    /// (`warnings_for_convert_and_check` as GCC's `hardbool` calls it).
    fn hardbool_changes(&self, written: Integer, converted: i128, bits: u32) -> bool {
        let converted = Integer {
            value: converted,
            bits,
            signed: true,
            wide: None,
        };
        let back = self.wide.convert(converted, written.bits, written.signed);
        self.wide.compare(back, written).is_ne()
    }

    /// GCC's `-Wattributes` warning for the argument `written` that a
    /// conversion to the narrower signed type `to` changes to `cut`.
    fn hardbool_overflow(
        &mut self,
        (written, from): (Integer, TypeId),
        to: &str,
        cut: i128,
        site: SourceVectors,
    ) {
        let from = self.hardbool_spelling(from);
        let value = self.hardbool_number(written);
        let words = crate::diagnostics::format_in!(
            self.scratch,
            "overflows in conversion from '{from}' to '{to}' changes value from '{value}' to \
             '{cut}'"
        );
        let name = self.context.string_cache.intern(words);
        self.group_diagnostic(
            DiagnosticGroup::GccAttributes,
            SemanticErrorKind::ValueWarning(DiagnosticGroup::GccAttributes),
            site,
            Some(name),
            None,
        );
    }

    /// `value` as GCC prints a constant: in decimal when a 64-bit host
    /// integer holds it, else in hexadecimal, signed.
    fn hardbool_number(&self, value: Integer) -> &'tu str {
        let small = value.wide.is_none()
            && (i64::try_from(value.value).is_ok()
                || (!(value.signed && value.value < 0)
                    && u64::try_from(value.value.cast_unsigned()).is_ok()));
        if small {
            return crate::diagnostics::format_in!(self.types.tu, "{value}");
        }
        let count = (value.bits as usize).div_ceil(64) + 1;
        let mut limbs = ArenaVec::with_capacity_in(count, self.scratch);
        limbs.resize(count, 0_u64);
        self.wide.write_limbs(value, &mut limbs);
        let negative = self.wide.negative(value);
        if negative {
            // The magnitude of a two's-complement value.
            let mut carry = true;
            for limb in &mut limbs {
                let (sum, overflow) = (!*limb).overflowing_add(u64::from(carry));
                *limb = sum;
                carry = overflow;
            }
        }
        let mut text = crate::util::bump::ArenaString::new_in(self.types.tu);
        text.push_str(if negative { "-0x" } else { "0x" });
        let mut started = false;
        for limb in limbs.iter().rev() {
            for shift in (0..16).rev() {
                let digit = (limb >> (shift * 4)) & 0xF;
                if digit != 0 || started {
                    started = true;
                    text.push(
                        char::from_digit(u32::try_from(digit).unwrap_or(0), 16).unwrap_or('0'),
                    );
                }
            }
        }
        if !started {
            text.push('0');
        }
        text.into_str()
    }
}
