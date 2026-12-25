//! Phase-7 GNU representation attributes. Attribute names are read only at
//! list depth; alignment operands use the semantic constant evaluator after
//! their expression syntax has been visited by the explicit work stack.
//! C99: §6.7, p. 97; PDF p. 109; §6.7.2.1p10, p. 102; PDF p. 114.
//! GNU extension: <https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html>.

use super::super::{
    Analyzer,
    ArenaVec,
    AttributeSpecifier,
    Declarator,
    DeclaredAlignment,
    DirectDeclarator,
    SemanticErrorKind,
    SpecifierExtension,
    SpecifierExtensionKind,
    types::{
        ArrayBound,
        Scalar,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::{
        CStandard,
        CompilerIdentity,
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        SourceVectors,
        parsing::declaration_syntax::{
            DeclarationSpecifiers,
            TypeSpecifiers,
        },
    },
};

/// The largest alignment, in bytes, that GCC and Clang honour on every
/// target. GCC rejects a larger request; Clang counts alignment in bits in
/// 32 bits, so a larger power of two wraps to zero and the request has no
/// effect. Honouring one would make the object file pad its section to that
/// alignment: hundreds of MiB to GiB of zeros.
pub(in crate::translation_phases::semantic_analysis) const MAXIMUM_ALIGNMENT: u64 = 1 << 28;

/// Representation facts independent of a declaration's underlying C type.
#[derive(Clone, Copy, Default)]
pub(in crate::translation_phases::semantic_analysis) struct LayoutAttributes {
    pub(in crate::translation_phases::semantic_analysis) packed:    bool,
    pub(in crate::translation_phases::semantic_analysis) alignment: u32,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Whether a valid power-of-two alignment request takes effect: one up
    /// to [`MAXIMUM_ALIGNMENT`] does; a larger one is an error under GCC's
    /// rules and ignored under Clang's.
    pub(in crate::translation_phases::semantic_analysis) fn honours_alignment(
        &mut self,
        value: u64,
        source: SourceVectors,
    ) -> bool {
        if value <= MAXIMUM_ALIGNMENT {
            return true;
        }
        if self.context.configuration.compiler_identity().rules() == RuleSet::Gcc {
            self.error(SemanticErrorKind::ExcessiveAlignment, source, None, None);
        }
        false
    }

    /// GCC member attributes may follow a complete declarator, including
    /// grouped declarators. Walk those attribute lists without recursion.
    pub(in crate::translation_phases::semantic_analysis) fn packed_declarator(
        &mut self,
        declarator: Declarator<'tu>,
    ) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(declarator);
        while let Some(declarator) = work.pop() {
            for direct in declarator.kind {
                match direct {
                    | DirectDeclarator::Attributes(a)
                        if super::known_names(a, self.context).any(|(index, name)| {
                            name == "packed" || name == "copy" && self.copied_layout(a, index).1
                        }) =>
                        return true,
                    | DirectDeclarator::Parenthesized(p) => work.push(p.declarator),
                    | _ => {},
                }
            }
        }
        false
    }

    /// Alignment written on this member, separate from its typedef's type
    /// alignment. Operands have already been checked during type construction;
    /// this retention step must not issue their diagnostics a second time.
    /// GCC Common Variable Attributes, packed; C11: §6.7.5p2-6,
    /// p. 127; PDF p. 145 (explicit _Alignas).
    pub(in crate::translation_phases::semantic_analysis) fn explicit_member_alignment(
        &self,
        extensions: Option<&'tu SpecifierExtension<'tu>>,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> u32 {
        let alignment = self
            .written_alignment(extensions)
            .max(self.written_alignment(attributes));
        alignment.max(self.declarator_alignment(declarator))
    }

    fn declarator_alignment(&self, declarator: Option<Declarator<'tu>>) -> u32 {
        let mut alignment = 0;
        let mut work = ArenaVec::new_in(self.scratch);
        if let Some(declarator) = declarator {
            work.push(declarator);
        }
        while let Some(declarator) = work.pop() {
            for direct in declarator.kind {
                match direct {
                    | DirectDeclarator::Attributes(a) =>
                        alignment = alignment.max(self.written_attribute_alignment(a)),
                    | DirectDeclarator::Parenthesized(p) => work.push(p.declarator),
                    | _ => {},
                }
            }
        }
        alignment
    }

    fn written_chain_alignment(&self, mut chain: Option<&'tu SpecifierExtension<'tu>>) -> u32 {
        let mut alignment = 0;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind {
                alignment = alignment.max(self.written_attribute_alignment(a));
            }
            chain = item.next;
        }
        alignment
    }

    /// The level a member's `strict_flex_array (N)` attribute gives it,
    /// written in its specifiers, after its declarator or inside it; the
    /// last valid one (0 to 3) decides. It overrides `-fstrict-flex-arrays`
    /// for the member (`Configuration::strict_flex_arrays`).
    /// GNU extension: GCC manual, "Common Variable Attributes",
    /// `strict_flex_array`.
    pub(in crate::translation_phases::semantic_analysis) fn written_flex_level(
        &self,
        extensions: Option<&'tu SpecifierExtension<'tu>>,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Option<Declarator<'tu>>,
    ) -> Option<u8> {
        let mut level = None;
        for mut chain in [extensions, attributes] {
            while let Some(item) = chain {
                if let SpecifierExtensionKind::Attributes(a) = item.kind {
                    level = self.attribute_flex_level(a).or(level);
                }
                chain = item.next;
            }
        }
        let mut work = ArenaVec::new_in(self.scratch);
        work.extend(declarator);
        while let Some(declarator) = work.pop() {
            for direct in declarator.kind {
                match direct {
                    | DirectDeclarator::Attributes(a) =>
                        level = self.attribute_flex_level(a).or(level),
                    | DirectDeclarator::Parenthesized(p) => work.push(p.declarator),
                    | _ => {},
                }
            }
        }
        level
    }

    fn attribute_flex_level(&self, a: &AttributeSpecifier<'tu>) -> Option<u8> {
        super::known_names(a, self.context)
            .filter(|(_, name)| *name == "strict_flex_array")
            .filter_map(|(index, _)| {
                let argument = a
                    .arguments
                    .iter()
                    .find(|argument| argument.index == index)?;
                let info = self.expression_info(argument.expression);
                info.integer
                    .filter(|_| info.ice)
                    .and_then(super::super::Integer::to_u64)
                    .and_then(|level| u8::try_from(level).ok())
                    .filter(|&level| level <= 3)
            })
            .last()
    }

    fn written_alignment(&self, mut chain: Option<&'tu SpecifierExtension<'tu>>) -> u32 {
        let mut alignment = 0;
        while let Some(item) = chain {
            let requested = match item.kind {
                | SpecifierExtensionKind::Attributes(a) => self.written_attribute_alignment(a),
                | SpecifierExtensionKind::Alignment(operand) => {
                    let value = match operand {
                        | super::super::SyntaxOperand::Expression(e) => self
                            .expression_info(e)
                            .integer
                            .and_then(super::super::Integer::to_u64),
                        | super::super::SyntaxOperand::Type(_) =>
                            self.types.alignment(self.operand_type(operand)),
                    };
                    value
                        .filter(|&value| value <= MAXIMUM_ALIGNMENT)
                        .and_then(|value| u32::try_from(value).ok())
                        .unwrap_or(0)
                },
                | _ => 0,
            };
            alignment = alignment.max(requested);
            chain = item.next;
        }
        alignment
    }

    pub(super) fn written_attribute_alignment(&self, a: &AttributeSpecifier<'tu>) -> u32 {
        let written = super::known_names(a, self.context)
            .filter(|(_, name)| *name == "aligned")
            .filter_map(|(index, _)| self.requested_attribute_alignment(a, index))
            .filter(|&value| value <= MAXIMUM_ALIGNMENT)
            .filter_map(|value| u32::try_from(value).ok())
            .max()
            .unwrap_or(0);
        // GCC's `copy` carries the alignment of what it names.
        super::known_names(a, self.context)
            .filter(|(_, name)| *name == "copy")
            .map(|(index, _)| self.copied_layout(a, index).0)
            .fold(written, u32::max)
    }

    fn requested_attribute_alignment(
        &self,
        a: &AttributeSpecifier<'tu>,
        index: usize,
    ) -> Option<u64> {
        if a.tokens
            .get(index + 1)
            .is_some_and(|token| self.context.string_cache.at(token.contents) == "(")
        {
            self.attribute_alignment(a, index)
        } else {
            Some(16)
        }
    }

    /// Schedule parsed alignment operands before consuming representation
    /// facts. C99: §6.6p6, p. 95; PDF p. 107 (GNU ICE operand extension).
    pub(in crate::translation_phases::semantic_analysis) fn attribute_operands(
        &mut self,
        attribute: &AttributeSpecifier<'tu>,
    ) {
        if attribute.arguments.is_empty() {
            return;
        }
        // Whether each written attribute's operand is evaluated, by the
        // position of its name, read in one pass: a list of many
        // attributes is read once, not once per operand.
        let configuration = self.context.configuration;
        let mut evaluated = ArenaVec::new_in(self.scratch);
        for written in super::written::written(attribute, self.context) {
            let known = super::catalog::rule(
                attribute.syntax,
                written.namespace,
                written.name,
                configuration,
            )
            .is_some();
            evaluated.push((
                written.index,
                (known || self.is_hardbool(attribute.syntax, written))
                    && !matches!(written.name, "diagnose_if" | "enable_if"),
            ));
        }
        for argument in attribute.arguments.iter().rev() {
            if !evaluated
                .binary_search_by_key(&argument.index, |&(index, _)| index)
                .is_ok_and(|found| evaluated[found].1)
            {
                continue;
            }
            self.note_attribute_argument(argument.expression);
            self.constant_expression(
                argument.expression,
                super::super::exceptional_constants::ConstantSite::Other,
            );
        }
    }

    /// Attribute chains share the ordinary iterative expression/type-name
    /// traversal, including sizeof, alignof, enum constants and arithmetic.
    pub(in crate::translation_phases::semantic_analysis) fn attribute_chain_operands(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(attribute) = item.kind {
                self.attribute_operands(attribute);
            }
            chain = item.next;
        }
    }

    /// GNU aligned requires an integer constant expression; the caller also
    /// checks the positive power-of-two and target-representability rules.
    /// C99: §6.6p6, p. 95; PDF p. 107.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html> (aligned).
    pub(in crate::translation_phases::semantic_analysis) fn attribute_alignment(
        &self,
        attribute: &AttributeSpecifier<'tu>,
        index: usize,
    ) -> Option<u64> {
        // The parser records the operands in the order of their names'
        // tokens, so the first operand of the name at `index` is found by
        // bisection: a list of many `aligned` attributes looked for each
        // from the start of the list, which cost the square of its length.
        let arguments = attribute.arguments.as_slice();
        let first = arguments.partition_point(|argument| argument.index < index);
        let argument = arguments
            .get(first)
            .filter(|argument| argument.index == index)?;
        self.attribute_alignment_value(argument.expression)
    }

    /// GCC packed is member/record layout; aligned is a power-of-two byte
    /// alignment, defaulting to the x86-64 ABI's maximum scalar alignment.
    pub(in crate::translation_phases::semantic_analysis) fn layout_attributes(
        &mut self,
        a: &AttributeSpecifier<'tu>,
    ) -> LayoutAttributes {
        let mut result = LayoutAttributes::default();
        let mut invalid = false;
        let mut excessive = None;
        for (index, name) in super::known_names(a, self.context) {
            if name == "packed" {
                result.packed = true;
            } else if name == "copy" {
                let (alignment, packed) = self.copied_layout(a, index);
                result.alignment = result.alignment.max(alignment);
                result.packed |= packed;
            } else if name == "aligned" {
                let value = self.requested_attribute_alignment(a, index);
                if let Some(value) =
                    value.filter(|value| value.is_power_of_two() && *value <= 1 << 31)
                {
                    if value <= MAXIMUM_ALIGNMENT {
                        result.alignment = result.alignment.max(u32::try_from(value).unwrap_or(0));
                    } else {
                        excessive = Some(value);
                    }
                } else {
                    invalid = true;
                }
            }
        }
        if let Some(value) = excessive {
            _ = self.honours_alignment(value, a.source_vectors);
        }
        if invalid {
            self.error(
                SemanticErrorKind::InvalidAlignmentAttribute,
                a.source_vectors,
                None,
                None,
            );
        }
        result
    }

    /// Combine separate attribute lists without interpreting argument names
    /// as attributes. GCC Common Attributes: packed and aligned compose.
    /// Under Clang's rules, records the alignment `aligned` or
    /// `__declspec(align(N))` asks for on a declaration of the record `tag`
    /// before its definition (`struct __declspec(align(4)) F;`): Clang
    /// merges every declaration's request into the type, the largest
    /// winning, while GCC ignores attributes on such a declaration. A value
    /// that is no valid alignment is left to the definition's diagnostics,
    /// and a request after the definition changes nothing, in both.
    /// GNU extension: GCC manual, "Common Type Attributes"; MSVC extension:
    /// Microsoft Learn, "align (C++)".
    pub(in crate::translation_phases::semantic_analysis) fn note_forward_alignment(
        &mut self,
        tag: usize,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        let mut requested = 0_u32;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind {
                for (index, name) in super::known_names(a, self.context) {
                    if name == "aligned"
                        && let Some(value) = self
                            .requested_attribute_alignment(a, index)
                            .filter(|value| value.is_power_of_two() && *value <= MAXIMUM_ALIGNMENT)
                    {
                        requested = requested.max(u32::try_from(value).unwrap_or(0));
                    }
                }
            }
            chain = item.next;
        }
        let record = &self.types.tags[tag];
        record.alignment.set(record.alignment.get().max(requested));
    }

    pub(in crate::translation_phases::semantic_analysis) fn layout_attribute_chain(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) -> LayoutAttributes {
        let mut result = LayoutAttributes::default();
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind {
                let attributes = self.layout_attributes(a);
                result.packed |= attributes.packed;
                result.alignment = result.alignment.max(attributes.alignment);
            }
            chain = item.next;
        }
        result
    }

    /// The bit-field layout a record's specifier asks for: Microsoft's for
    /// `ms_struct` (true), System V's for `gcc_struct` (false), given the
    /// `earlier` request. GCC takes the first one a declaration gives and
    /// ignores the other with a warning; Clang rejects both on one
    /// declaration, and `gcc_struct` on any declaration of the record wins.
    /// GNU extension: GCC manual, "x86 Type Attributes", `ms_struct`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Type-Attributes.html>
    pub(in crate::translation_phases::semantic_analysis) fn record_layout_request(
        &self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
        earlier: Option<bool>,
    ) -> Option<bool> {
        let rules = self.context.configuration.compiler_identity().rules();
        let mut result = earlier;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind {
                for (_, name) in super::known_names(a, self.context) {
                    let microsoft = match name {
                        | "ms_struct" => true,
                        | "gcc_struct" => false,
                        | _ => continue,
                    };
                    result = match rules {
                        | RuleSet::Gcc => result.or(Some(microsoft)),
                        | RuleSet::Clang => Some(result.unwrap_or(true) && microsoft),
                    };
                }
            }
            chain = item.next;
        }
        result
    }

    /// GCC mode selects an integer representation, preserving signedness, or
    /// a real or complex floating representation. Vector modes
    /// belong to the vector subsystem. TCC applies the modes it knows only
    /// among the declaration specifiers, where it reads them, so a type
    /// specifier after the attribute replaces the mode: `tcc_applies` says
    /// the attribute is among them with none after it (`parse_btype` in
    /// `tccgen.c`). It refuses no mode ([`Self::tcc_mode`]).
    /// C99: §6.2.5p4-11, pp. 33-34; PDF pp. 45-46 (extended scalar types).
    pub(in crate::translation_phases::semantic_analysis) fn mode_attribute(
        &mut self,
        mut ty: TypeId,
        a: &AttributeSpecifier<'tu>,
        tcc_applies: bool,
    ) -> TypeId {
        let tcc = self.context.configuration.compiler_identity() == CompilerIdentity::Tcc;
        let mut invalid = false;
        let mut modes = ArenaVec::new_in(self.scratch);
        modes.extend(
            super::known_names(a, self.context)
                .filter(|&(_, name)| name == "mode")
                .map(|(index, _)| index),
        );
        for index in modes {
            if tcc && (!self.tcc_mode(a, index) || !tcc_applies) {
                continue;
            }
            let mode = self.mode_name(a, index);
            let scalar = match self.types.nodes[ty.index] {
                | TypeKind::Scalar(scalar) => Some(scalar),
                | _ => None,
            };
            let integer = self.integer_type(ty);
            let mode_bits = match mode {
                | Some("QI" | "byte") => Some(8),
                | Some("HI") => Some(16),
                | Some("SI") => Some(32),
                // TCC's word is `int` (`TOK_MODE_word` in `tccgen.c`).
                | Some("word") if tcc => Some(32),
                | Some("DI") => Some(64),
                // `unwind_word`, the unwinder's word (`<unwind.h>`'s
                // `_Unwind_Word`), is the target's word: GCC's
                // `targetm.unwind_word_mode`, Clang's `getUnwindWordWidth`.
                // Word, pointer and unwinder word are the pointer's width
                // on every target bcc has: 64 bits on x86-64, 32 on wasm32.
                | Some("word" | "pointer" | "unwind_word") => Some(self.pointer_bits()),
                | Some("TI") => Some(128),
                | _ => None,
            };
            let selected = if let (Some(bits), Some((_, signed))) = (mode_bits, integer) {
                if scalar == Some(Scalar::Bool) && bits == 8 {
                    Some(Scalar::Bool)
                } else if scalar == Some(Scalar::Bool) {
                    None
                } else {
                    Some(match (bits, signed) {
                        | (8, true) => Scalar::SignedChar,
                        | (8, false) => Scalar::UnsignedChar,
                        | (16, true) => Scalar::Short,
                        | (16, false) => Scalar::UnsignedShort,
                        | (32, true) => Scalar::Int,
                        | (32, false) => Scalar::UnsignedInt,
                        | (64, true) => self.types.target.intmax_t,
                        | (64, false) => self.types.target.uintmax_t,
                        | (_, true) => Scalar::Int128,
                        | (_, false) => Scalar::UnsignedInt128,
                    })
                }
            } else if mode_bits.is_none() {
                scalar.and_then(|scalar| self.floating_mode(scalar, mode?))
            } else {
                None
            };
            let Some(selected) = selected else {
                invalid = !tcc;
                break;
            };
            ty = self
                .types
                .scalar(selected)
                .qualified(ty.qualifiers)
                .with_alignment(ty.alignment);
        }
        if invalid {
            self.error(
                SemanticErrorKind::InvalidModeAttribute,
                a.source_vectors,
                None,
                None,
            );
            return self.types.unknown();
        }
        ty
    }

    /// The width in bits a GNU `mode` among an enumeration definition's
    /// attributes gives the enumeration, with the attribute's place: `QI`
    /// and `byte` 8, `HI` 16, `SI` 32, `DI` 64, `TI` 128, and `word`,
    /// `pointer` and `unwind_word` the target's pointer width
    /// ([`Self::pointer_bits`]), as GCC and Clang read it on the tag. Any
    /// other mode is an error in both ("cannot use mode for enumerated
    /// types"); the last valid one applies. TCC's own `__mode__` rules
    /// leave a tag's mode alone ([`Self::mode_attribute`]).
    /// GNU extension: GCC manual, "Common Type Attributes", `mode`.
    pub(in crate::translation_phases::semantic_analysis) fn enum_mode(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) -> Option<(u32, SourceVectors)> {
        if self.context.configuration.compiler_identity() == CompilerIdentity::Tcc {
            return None;
        }
        let mut result = None;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind {
                let mut modes = ArenaVec::new_in(self.scratch);
                modes.extend(
                    super::known_names(a, self.context)
                        .filter(|&(_, name)| name == "mode")
                        .map(|(index, _)| index),
                );
                for index in modes {
                    let mode = self.mode_name(a, index);
                    let bits = match mode {
                        | Some("QI" | "byte") => 8,
                        | Some("HI") => 16,
                        | Some("SI") => 32,
                        | Some("DI") => 64,
                        | Some("word" | "pointer" | "unwind_word") => self.pointer_bits(),
                        | Some("TI") => 128,
                        | _ => {
                            self.error(
                                SemanticErrorKind::InvalidModeAttribute,
                                a.source_vectors,
                                None,
                                None,
                            );
                            continue;
                        },
                    };
                    result = Some((bits, a.source_vectors));
                }
            }
            chain = item.next;
        }
        result
    }

    /// Warns, as GCC 14 does, of each GNU `mode` among the attributes of an
    /// enumeration with a fixed underlying type, which GCC ignores whatever
    /// its argument. GNU extension: GCC manual, "Common Type Attributes".
    pub(in crate::translation_phases::semantic_analysis) fn ignored_enum_mode(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind
                && super::known_names(a, self.context).any(|(_, name)| name == "mode")
            {
                let name = self.context.string_cache.intern("mode");
                self.error(
                    SemanticErrorKind::IgnoredAttribute,
                    a.source_vectors,
                    Some(name),
                    None,
                );
            }
            chain = item.next;
        }
    }

    /// The machine mode the GNU `mode` attribute whose name is token
    /// `index` of `a` names, without the underscores around it: its one
    /// argument, which must be a single token. `None` for any other
    /// argument list (`mode(QI, HI)`, `mode(QI+42)`, `mode()`), which GCC
    /// ("wrong number of arguments") and Clang reject, as callers then do.
    /// GNU extension: GCC manual, "Common Variable Attributes", `mode`.
    fn mode_name(&self, a: &AttributeSpecifier<'tu>, index: usize) -> Option<&str> {
        let text = |offset: usize| {
            a.tokens
                .get(index + offset)
                .map(|token| self.context.string_cache.at(token.contents))
        };
        if text(1) != Some("(") || text(3) != Some(")") {
            return None;
        }
        text(2).map(|name| name.trim_matches('_'))
    }

    /// The width of GNU `mode`'s `word`, `pointer` and `unwind_word`: the
    /// target's pointer width, as GCC's `word_mode`, `ptr_mode` and Clang's
    /// `getUnwindWordWidth` are on bcc's targets (64 bits on x86-64, 32 on
    /// wasm32). GNU extension: GCC internals, "Machine Modes".
    fn pointer_bits(&self) -> u32 {
        u32::try_from(self.types.target.pointer.size * 8).unwrap_or(64)
    }

    /// Whether TCC applies the mode attribute whose name is token `index`
    /// of `a`. TCC knows the attribute only as `__mode__`, and ignores
    /// `mode` as an attribute it does not know; it applies `__QI__`,
    /// `__HI__`, `__SI__`, `__DI__` and `__word__`, and warns of any other
    /// mode, which it then ignores, in words that end in a newline
    /// (`parse_attribute` in `tccgen.c`).
    fn tcc_mode(&mut self, a: &AttributeSpecifier<'tu>, index: usize) -> bool {
        let spelling = |token: Option<&crate::translation_phases::preprocessing::Token>| {
            token.map(|token| self.context.string_cache.at(token.contents))
        };
        if spelling(a.tokens.get(index)) != Some("__mode__") {
            return false;
        }
        let Some(token) = a.tokens.get(index + 2) else {
            return false;
        };
        let mode = self.context.string_cache.at(token.contents);
        if matches!(mode, "__QI__" | "__HI__" | "__SI__" | "__DI__" | "__word__") {
            return true;
        }
        let text = crate::diagnostics::format_in!(self.scratch, "__mode__({mode}) not supported\n");
        let text = self.context.string_cache.intern(text);
        let group = DiagnosticGroup::TccWarning;
        self.group_diagnostic(
            group,
            SemanticErrorKind::ExceptionalConstant(group, text),
            token.source_vectors,
            None,
            None,
        );
        false
    }

    /// The floating scalar a GNU real (`SF`, `DF`, `XF`, `TF`, `KF`) or
    /// complex (`SC`, `DC`, `XC`, `TC`, `KC`) mode selects for `base`, as
    /// Clang resolves it for the target. A real mode applies to any floating
    /// base, real or complex, and a complex mode only to a complex base. `X`
    /// names the x87 extended format, `T` the 128-bit format (binary128 when
    /// `long double` is not one), and `K` binary128.
    /// GCC internals, "Machine Modes";
    /// <https://gcc.gnu.org/onlinedocs/gccint/Machine-Modes.html>.
    /// C99: complex types §6.2.5p11, p. 34; PDF p. 46.
    fn floating_mode(&self, base: Scalar, mode: &str) -> Option<Scalar> {
        use Scalar as S;
        let complex = match mode.as_bytes() {
            | [_, b'F'] => false,
            | [_, b'C'] => true,
            | _ => return None,
        };
        let base_complex = matches!(
            base,
            S::ComplexFloat | S::ComplexDouble | S::ComplexLongDouble | S::ComplexFloat128
        );
        let base_real = matches!(base, S::Float | S::Double | S::LongDouble | S::Float128);
        if !(base_complex || (base_real && !complex)) {
            return None;
        }
        let target = self.context.configuration.target();
        let x87 = target.layout().long_double_is_x87();
        let real = match &mode[..1] {
            | "S" => S::Float,
            | "D" => S::Double,
            | "X" if x87 => S::LongDouble,
            | "T" | "K" if target.float128_type() => S::Float128,
            | _ => return None,
        };
        Some(match (complex, real) {
            | (false, real) => real,
            | (true, S::Float) => S::ComplexFloat,
            | (true, S::Double) => S::ComplexDouble,
            | (true, S::LongDouble) => S::ComplexLongDouble,
            | (true, _) => S::ComplexFloat128,
        })
    }

    /// Apply storage/type alignment after the complete declarator. Alignment
    /// on a function declaration does not change its return type.
    pub(in crate::translation_phases::semantic_analysis) fn align_declared_type(
        &mut self,
        ty: TypeId,
        alignment: u32,
    ) -> TypeId {
        if matches!(self.types.nodes[ty.index], TypeKind::Function { .. }) {
            return ty;
        }
        ty.with_alignment(ty.alignment.max(alignment))
    }

    /// Combine a declaration's own requests without losing inherited typedef
    /// alignment. Only Microsoft object requests may replace that alignment;
    /// ordinary members retain their type's requirement. A packed member keeps
    /// that inherited fact for Microsoft placement, separately from its own
    /// explicit request and the alignment of a packed member expression.
    /// C11: §6.7.5 paragraphs 4-6, p. 127; PDF p. 145.
    /// C99: §6.7.2.1 paragraph 12, p. 103; PDF p. 115 (member alignment).
    /// GNU extension: GCC manual, "Common Variable Attributes", aligned.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Variable-Attributes.html>
    pub(in crate::translation_phases::semantic_analysis) fn declared_alignment(
        &mut self,
        ty: TypeId,
        declaration: DeclaredAlignment<'tu>,
    ) -> TypeId {
        let attributes = self.layout_attribute_chain(declaration.extensions);
        let requested = attributes
            .alignment
            .max(self.written_chain_alignment(declaration.attributes))
            .max(self.declarator_alignment(declaration.declarator));
        // A surviving base type carries inherited typedef alignment. Derived
        // declarators get their original requirement from their constructed
        // type (including an array's aligned element), before root attributes.
        let original = ty.with_alignment(if ty.index == declaration.base.index {
            declaration.base.alignment
        } else {
            0
        });
        // C23 §6.7.3.6p4: typeof yields the operand's type, while an
        // object's own alignment request is a property of its storage.
        // Preserve inherited typedef alignment before applying that request.
        if let Some(declarator) = declaration.declarator {
            _ = self.declarator_alignments.insert(
                declarator.kind.as_slice().as_ptr().addr(),
                original.alignment,
            );
        }
        let minimum = self.types.alignment(original);
        let microsoft =
            declaration.microsoft_object && self.microsoft_alignment(declaration.extensions);
        let ty = if microsoft
            && requested != 0
            && !matches!(self.types.nodes[ty.index], TypeKind::Function { .. })
        {
            ty.with_alignment(requested)
        } else {
            self.align_declared_type(ty, requested)
        };
        let ty = Self::minimum_declared_alignment(ty, minimum, declaration.can_weaken || microsoft);
        self.standard_alignment(ty, declaration.extensions, minimum, requested)
    }

    /// Whether a declaration's specifiers request Microsoft's
    /// `__declspec(align(N))`, which, as Clang's `aligned` attribute does,
    /// also lowers an object's alignment: `TraceLoggingProvider.h` packs
    /// its metadata objects with `align(1)`. GCC's `aligned` keeps the GCC
    /// rule below.
    /// MSVC extension: Microsoft Learn, "align (C++)".
    /// <https://learn.microsoft.com/en-us/cpp/cpp/align-cpp>
    pub(in crate::translation_phases::semantic_analysis) fn microsoft_alignment(
        &self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) -> bool {
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(a) = item.kind
                && a.syntax == super::super::AttributeSyntax::Msvc
                && super::known_names(a, self.context).any(|(_, name)| name == "aligned")
            {
                return true;
            }
            chain = item.next;
        }
        false
    }

    /// GCC aligned cannot weaken a variable's requirement. A typedef may
    /// lower it, and declarations using that typedef inherit its alignment.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html>
    pub(in crate::translation_phases::semantic_analysis) fn minimum_declared_alignment(
        ty: TypeId,
        minimum: Option<u64>,
        can_weaken: bool,
    ) -> TypeId {
        if can_weaken || ty.alignment == 0 {
            return ty;
        }
        if let Some(minimum) = minimum {
            u32::try_from(minimum).map_or(ty.with_alignment(0), |alignment| {
                ty.with_alignment(ty.alignment.max(alignment))
            })
        } else {
            ty
        }
    }

    /// C11 §6.7.5p2-6 (p. 127; PDF p. 145): alignas zero is
    /// ineffective; other operands specify valid alignment without weakening
    /// the natural requirement. Operands were typed by the explicit work stack.
    pub(in crate::translation_phases::semantic_analysis) fn standard_alignment(
        &mut self,
        ty: TypeId,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
        natural: Option<u64>,
        attributes: u32,
    ) -> TypeId {
        // C11 §6.7.5p4,p6: compare the combined request with the original
        // requirement, not with the alignment strengthened by an earlier
        // specifier. The effective request is independent of source order.
        // Array alignment depends on the element type even when a VLA has
        // no compile-time size; typedefs retain that same requirement.
        let mut requested = 0;
        let mut source = None;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Alignment(operand) = item.kind {
                source = Some(item.source_vectors);
                if matches!(self.types.nodes[ty.index], TypeKind::Function { .. }) {
                    self.error(
                        SemanticErrorKind::InvalidStandardAlignment,
                        item.source_vectors,
                        None,
                        None,
                    );
                    chain = item.next;
                    continue;
                }
                let value = match operand {
                    | super::super::SyntaxOperand::Expression(expression) =>
                        self.alignment_value(expression),
                    | super::super::SyntaxOperand::Type(_) =>
                        self.types.alignment(self.operand_type(operand)),
                };
                if value != Some(0) {
                    if let Some(value) =
                        value.filter(|value| value.is_power_of_two() && *value <= 1 << 31)
                    {
                        if self.honours_alignment(value, item.source_vectors) {
                            requested = requested.max(u32::try_from(value).unwrap_or(0));
                        }
                    } else {
                        self.error(
                            SemanticErrorKind::InvalidStandardAlignment,
                            item.source_vectors,
                            None,
                            None,
                        );
                    }
                }
            }
            chain = item.next;
        }
        let combined = requested.max(attributes);
        if source.is_some()
            && combined != 0
            && natural.is_some_and(|natural| u64::from(combined) < natural)
        {
            self.error(
                SemanticErrorKind::InvalidStandardAlignment,
                source.unwrap_or_default(),
                None,
                None,
            );
            ty
        } else {
            ty.with_alignment(ty.alignment.max(requested))
        }
    }

    /// An alignment specifier in a declaration that declares no object
    /// (`alignas (0) struct s;`, `alignas (8) int;`): it aligns nothing.
    /// Its operand is checked first, as each compiler checks it: an
    /// incomplete structure, union or enumeration is an error for both,
    /// and GCC also rejects an array of unknown size and an expression that
    /// is no integer constant, no power of two or zero, or larger than
    /// [`MAXIMUM_ALIGNMENT`], which Clang does not look at. Then, where the
    /// declaration declares a tag, GCC and Clang warn that the specifier is
    /// ignored, GCC once for the declaration and Clang for each valid
    /// specifier. A declaration that declares neither, which both report as
    /// such, never mentions it. C11: §6.7.5 paragraphs 2, 3 and 6, p. 127; PDF
    /// p. 145; §6.7p2, p. 108; PDF p. 126.
    pub(in crate::translation_phases::semantic_analysis) fn useless_standard_alignment(
        &mut self,
        spec: DeclarationSpecifiers<'tu>,
    ) {
        let tag = matches!(
            spec.type_specifiers,
            TypeSpecifiers::StructOrUnion(_) | TypeSpecifiers::Enum(_)
        );
        let gcc = self.gcc_identity();
        let mut chain = spec.extensions;
        let mut warned = false;
        while let Some(item) = chain {
            chain = item.next;
            let SpecifierExtensionKind::Alignment(operand) = item.kind else {
                continue;
            };
            let valid = self.ignored_alignment_operand(operand, item.source_vectors);
            if !tag || (gcc && warned) || (!gcc && !valid) {
                continue;
            }
            warned = true;
            // The keyword as Clang names it: C23's `alignas`, else
            // `_Alignas`, which `<stdalign.h>`'s `alignas` expands to.
            let c23 = self.context.configuration.standard() >= CStandard::C23;
            let spelling = match self.context.source_spelling(item.source_vectors) {
                | Some(text) if c23 && text.starts_with("alignas") => "alignas",
                | _ => "_Alignas",
            };
            let name = self.context.string_cache.intern(spelling);
            self.error(
                if gcc {
                    SemanticErrorKind::UselessGccAlignment
                } else {
                    SemanticErrorKind::UselessAlignment
                },
                item.source_vectors,
                Some(name),
                None,
            );
        }
    }

    /// Checks the operand of an alignment specifier that aligns nothing, as
    /// [`Self::useless_standard_alignment`] describes, and reports whether
    /// it is valid.
    fn ignored_alignment_operand(
        &mut self,
        operand: super::super::SyntaxOperand<'tu>,
        source: SourceVectors,
    ) -> bool {
        let valid = match operand {
            | super::super::SyntaxOperand::Type(_) => {
                let ty = self.operand_type(operand);
                // GCC also takes no alignment of an array of unknown size.
                let incomplete_array = matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Array(_, ArrayBound::Incomplete)
                );
                (!matches!(self.types.nodes[ty.index], TypeKind::Tag(_))
                    || self.types.alignment(ty).is_some())
                    && !(incomplete_array && self.gcc_identity())
            },
            | super::super::SyntaxOperand::Expression(_) if !self.gcc_identity() => true,
            | super::super::SyntaxOperand::Expression(expression) =>
                match self.alignment_value(expression) {
                    | Some(0) => true,
                    // `honours_alignment` reports one that is too large.
                    | Some(value) if value.is_power_of_two() =>
                        return self.honours_alignment(value, source),
                    | _ => false,
                },
        };
        if !valid {
            self.error(
                SemanticErrorKind::InvalidStandardAlignment,
                source,
                None,
                None,
            );
        }
        valid
    }

    /// C11 §6.7.5p2, p. 127; PDF p. 145: alignment is an object
    /// declaration specifier, forbidden on typedefs, register objects,
    /// parameters, bit-fields and functions.
    pub(in crate::translation_phases::semantic_analysis) fn reject_standard_alignment(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        while let Some(item) = chain {
            if matches!(item.kind, SpecifierExtensionKind::Alignment(_)) {
                self.error(
                    SemanticErrorKind::InvalidStandardAlignment,
                    item.source_vectors,
                    None,
                    None,
                );
            }
            chain = item.next;
        }
    }
}
