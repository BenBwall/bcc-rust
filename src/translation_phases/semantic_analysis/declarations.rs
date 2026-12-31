//! Phase-7 declaration typing, nominal tags, bindings and aggregate completion.
//! C99: §6.2.1-§6.2.4, pp. 29-32; PDF pp. 41-44; §6.7-§6.7.7,
//! pp. 97-124; PDF pp. 109-136. Initializer constraints use initializers.rs;
//! function-definition constraints use functions.rs.

use std::cell::Cell;

use super::{
    Analyzer,
    Binding,
    BindingKind,
    Duration,
    Linkage,
    ScopeKind,
    SemanticErrorKind,
    Work,
    attributes::AvailabilityWork,
    collection::Collection,
    integer::Integer,
    scopes::Namespace,
    types::{
        ArrayBound,
        Field,
        FieldPath,
        Layout,
        Member,
        Parameter,
        Scalar,
        Segment,
        SegmentBase,
        Tag,
        TagKind,
        TypeId,
        TypeKind,
        UnmodeledType,
        VariableRecord,
        align_up,
    },
};
use crate::{
    configuration::{
        CStandard,
        CompilerIdentity,
        DiagnosticGroup,
        RuleSet,
    },
    decimal_float::DecimalFormat,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributePosition,
            SpecifierExtensionKind,
            declaration_syntax::{
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
                StructOrUnion,
                TypeQualifiers,
                TypeSpecifiers,
            },
            syntax::{
                Identifier,
                StorageClass,
            },
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Resolves the parser's validated specifier multiset into a canonical
    /// type. C99: §6.7.2p2-5, pp. 99-100; PDF pp. 111-112.
    pub(super) fn resolve_spec(
        &mut self,
        spec: TypeSpecifiers<'tu>,
        q: TypeQualifiers,
        source: SourceVectors,
        force: bool,
    ) {
        use TypeSpecifiers as S;
        let scalar = match spec {
            | S::Void => Some(Scalar::Void),
            | S::Bool => Some(Scalar::Bool),
            | S::Char => Some(Scalar::Char),
            | S::SignedChar => Some(Scalar::SignedChar),
            | S::UnsignedChar => Some(Scalar::UnsignedChar),
            | S::Short | S::SignedShort | S::ShortInt | S::SignedShortInt => Some(Scalar::Short),
            | S::UnsignedShort | S::UnsignedShortInt => Some(Scalar::UnsignedShort),
            | S::Empty | S::Int | S::Signed | S::SignedInt => Some(Scalar::Int),
            | S::Unsigned | S::UnsignedInt => Some(Scalar::UnsignedInt),
            | S::Long | S::SignedLong | S::LongInt | S::SignedLongInt => Some(Scalar::Long),
            | S::UnsignedLong | S::UnsignedLongInt => Some(Scalar::UnsignedLong),
            | S::LongLong | S::SignedLongLong | S::LongLongInt | S::SignedLongLongInt =>
                Some(Scalar::LongLong),
            | S::UnsignedLongLong | S::UnsignedLongLongInt => Some(Scalar::UnsignedLongLong),
            | S::Extended(super::ExtendedType::Int128 { signedness }) =>
                Some(if signedness == &Some(false) {
                    Scalar::UnsignedInt128
                } else {
                    Scalar::Int128
                }),
            | S::Extended(super::ExtendedType::Float128 { complex }) => {
                if self.context.configuration.target().float128_type() {
                    Some(if *complex {
                        Scalar::ComplexFloat128
                    } else {
                        Scalar::Float128
                    })
                } else {
                    self.error(SemanticErrorKind::UnsupportedFloat128, source, None, None);
                    None
                }
            },
            | S::Extended(super::ExtendedType::InterchangeFloat {
                format: format @ (super::InterchangeFloat::BFloat16 | super::InterchangeFloat::Fp16),
                complex: true,
            }) => {
                let kind = if *format == super::InterchangeFloat::BFloat16 {
                    SemanticErrorKind::ComplexBFloat16
                } else {
                    SemanticErrorKind::ComplexFp16
                };
                self.error(kind, source, None, None);
                None
            },
            | S::Extended(super::ExtendedType::InterchangeFloat { format, complex }) => {
                use super::InterchangeFloat as F;
                let target = self.context.configuration.target();
                let real = match format {
                    | F::Float16 => target.float16_type().then_some(Scalar::Float16),
                    | F::BFloat16 => target.bfloat16_type().then_some(Scalar::BFloat16),
                    | F::Fp16 => Some(Scalar::Fp16),
                    | F::Float32 => Some(Scalar::Float32),
                    | F::Float64 => Some(Scalar::Float64),
                    | F::Float32x => Some(Scalar::Float32x),
                    // GCC's `_Float128` and `__float128` are one type.
                    | F::Float128 => target.float128_type().then_some(Scalar::Float128),
                    | F::Float64x => target
                        .layout()
                        .long_double_is_x87()
                        .then_some(Scalar::Float64x),
                };
                if real.is_none() {
                    let kind = match format {
                        | F::Float16 => SemanticErrorKind::UnsupportedFloat16,
                        | F::BFloat16 => SemanticErrorKind::UnsupportedBFloat16,
                        | _ => SemanticErrorKind::UnsupportedInterchangeFloat,
                    };
                    self.error(kind, source, None, None);
                }
                real.map(|real| if *complex { real.complex_type() } else { real })
            },
            | S::Float => Some(Scalar::Float),
            | S::Double => Some(Scalar::Double),
            | S::LongDouble => Some(Scalar::LongDouble),
            | S::ComplexFloat => Some(Scalar::ComplexFloat),
            | S::ComplexDouble => Some(Scalar::ComplexDouble),
            | S::ComplexLongDouble => Some(Scalar::ComplexLongDouble),
            | S::Extended(super::ExtendedType::MsInteger { width, signedness }) =>
                Some(ms_integer(*width, *signedness)),
            // GNU extension: GCC manual, "Complex Numbers".
            | S::Extended(super::ExtendedType::ComplexInteger(real)) =>
                standard_integer(*real).map(Scalar::complex_type),
            | _ => None,
        };
        self.work.push(Work::Qualify(q, source));
        if let S::Extended(syntax @ super::ExtendedType::Typeof { operand, .. }) = spec {
            self.note_operand_start(std::ptr::from_ref(syntax).addr());
            self.enter_reference_context(Some(syntax));
            self.work.push(Work::TypeofDone(syntax));
            self.work.push(Work::Unevaluated(false));
            self.syntax_operand(*operand);
            self.work.push(Work::Unevaluated(true));
            return;
        }
        if let Some(s) = scalar {
            let ty = self.types.scalar(s);
            self.values.push(ty);
            return;
        }
        match spec {
            | S::TypedefName(name) => {
                if self.context.string_cache.at(name.name) == "__builtin_va_list" {
                    let ty = self.builtin_va_list();
                    self.values.push(ty);
                    return;
                }
                // A program's own typedef of the name hides the built-in one.
                let typedef = self
                    .lookup(Namespace::Ordinary, name.name)
                    .filter(|entry| self.bindings[entry.binding].kind == BindingKind::Typedef);
                if let Some(entry) = typedef {
                    self.note_typedef_use(entry.binding);
                    self.note_typedef_availability(entry.binding, name);
                }
                let declared = typedef.map(|entry| self.bindings[entry.binding].ty);
                let builtin = self
                    .builtin_typedef(name.name)
                    .filter(|_| declared.is_none());
                if let Some(scalar) = builtin {
                    let ty = self.types.scalar(scalar);
                    self.values.push(ty);
                    return;
                }
                let ty = declared;
                if ty.is_none() {
                    self.error(
                        SemanticErrorKind::UnknownTypedef,
                        name.source_vectors,
                        Some(name.name),
                        None,
                    );
                }
                self.values.push(ty.unwrap_or_else(|| self.types.unknown()));
            },
            | S::StructOrUnion(s) => {
                let kind = if s.struct_or_union == StructOrUnion::Struct {
                    TagKind::Struct
                } else {
                    TagKind::Union
                };
                let (tag, define) = self.tag(
                    kind,
                    s.identifier,
                    s.struct_declaration_list.is_some(),
                    force,
                    false,
                    s.source_vectors,
                );
                self.note_tag_attributes(tag, s.attributes, define);
                self.note_copy_tag_lists(s.attributes, true);
                self.record_copy_tag(std::ptr::from_ref(s).addr(), tag, s.attributes);
                self.tag_availability(tag, s.identifier, s.attributes, define);
                self.tag_discard(tag, s.attributes);
                let ty = self.types.intern(TypeKind::Tag(tag));
                self.values.push(ty);
                let clang =
                    self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
                if !define && clang && !self.types.tags[tag].complete.get() {
                    self.note_forward_alignment(tag, s.attributes);
                }
                if define {
                    let attributes = self.layout_attribute_chain(s.attributes);
                    // GCC's `-fpack-struct` packs every structure and union
                    // as the `packed` attribute does.
                    self.types.tags[tag]
                        .packed
                        .set(attributes.packed || self.context.configuration.pack_structures());
                    // Under Clang's rules an alignment an earlier declaration
                    // of the tag asked for stays (`note_forward_alignment`).
                    let earlier = if clang {
                        self.types.tags[tag].alignment.get()
                    } else {
                        0
                    };
                    self.types.tags[tag]
                        .alignment
                        .set(attributes.alignment.max(earlier));
                    self.record_layout(tag, s.attributes, true);
                    // A record that names no layout takes the one
                    // `-m[no-]ms-bitfields` gives, TCC's option pragma in
                    // effect where its definition ends, or Clang's
                    // `#pragma ms_struct` in effect where it begins.
                    let record = self.types.tags[tag];
                    if record.microsoft_layout.get().is_none() {
                        let position = if self.context.configuration.compiler_identity()
                            == CompilerIdentity::Tcc
                        {
                            s.body_end_position.max(s.pack_position)
                        } else {
                            s.pack_position
                        };
                        record.microsoft_layout.set(
                            crate::translation_phases::pragma_comment::ms_bitfields_at(
                                &self.context.layout_pragmas,
                                position,
                                self.context.configuration.ms_bitfields(),
                            ),
                        );
                    }
                    if self.types.tags[tag].microsoft_layout.get() == Some(false)
                        && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
                        && self.context.configuration.target() == crate::target::Target::WindowsMsvc
                    {
                        self.error(
                            SemanticErrorKind::ItaniumLayoutOnMicrosoftAbi,
                            s.identifier.map_or(s.source_vectors, |n| n.source_vectors),
                            None,
                            None,
                        );
                    }
                    let before = self
                        .pack_alignments
                        .partition_point(|&(position, _)| position <= s.pack_position);
                    let pack = before
                        .checked_sub(1)
                        .map_or(0, |index| self.pack_alignments[index].1);
                    self.types.tags[tag].max_member_alignment.set(pack);
                    self.record_storage_order(
                        tag,
                        s.attributes,
                        s.body_end_position.max(s.pack_position),
                    );
                    // The union qualifies only once its members are known.
                    if let Some(source) = self.transparent_union_request(s.attributes)
                        && kind == TagKind::Union
                    {
                        _ = self.transparent_unions.insert(tag, source);
                    }
                }
                if !define {
                    self.record_layout(tag, s.attributes, false);
                }
                if !define || kind != TagKind::Union {
                    self.inapplicable_transparent_union(kind, s.attributes);
                }
                if define && self.unmodeled_extension(s.attributes) {
                    self.types.tags[tag].tainted.set(true);
                }
                if define && let Some(list) = s.struct_declaration_list {
                    _ = self.defining.insert(tag, ());
                    let members = self.scratch.alloc(Collection::new());
                    // Clang reports no use in a marked record's members.
                    let level = self.tag_availability_level(tag);
                    let marked = level != super::attributes::AvailabilityLevel::None;
                    if marked {
                        self.work.push(Work::Availability(AvailabilityWork::Leave));
                    }
                    self.work.push(Work::RecordMembers(tag, list, 0, members));
                    if marked {
                        self.work
                            .push(Work::Availability(AvailabilityWork::Enter(level)));
                    }
                }
            },
            | S::Enum(s) => self.enum_specifier(s, force),
            | S::Extended(extended) => {
                if let super::ExtendedType::Atomic(name) = *extended {
                    self.work.push(Work::Atomic(source));
                    self.work.push(Work::TypeName(name, false));
                    return;
                }
                let decimal = match *extended {
                    | super::ExtendedType::Decimal32 => Some(DecimalFormat::Decimal32),
                    | super::ExtendedType::Decimal64 => Some(DecimalFormat::Decimal64),
                    | super::ExtendedType::Decimal128 => Some(DecimalFormat::Decimal128),
                    | _ => None,
                };
                if let Some(format) = decimal {
                    // C23 §6.2.5p13: the types are conditional. Clang parses
                    // them only to refuse them, in its own words under its
                    // personality.
                    let ty = if self.decimal_types() {
                        self.types.intern(TypeKind::Decimal(format))
                    } else {
                        if self.context.configuration.compiler_extensions()
                            && self.context.configuration.compiler_identity().rules()
                                == RuleSet::Clang
                        {
                            self.compiler_refusal(
                                "GNU decimal type extension not supported",
                                source,
                            );
                        } else {
                            self.error(SemanticErrorKind::UnsupportedDecimal, source, None, None);
                        }
                        self.types.unknown()
                    };
                    self.values.push(ty);
                    return;
                }
                let reason = match *extended {
                    | super::ExtendedType::BitInt { .. } => Some(UnmodeledType::BitInt),
                    | super::ExtendedType::Inferred | super::ExtendedType::AutoType =>
                        Some(UnmodeledType::Inferred),
                    | _ => None,
                };
                let ty = match reason {
                    | Some(reason) => self.types.unmodeled(reason),
                    | None => self.types.unknown(),
                };
                // A `_BitInt`'s type, with its width, follows the width's
                // check (`Analyzer::bit_int_width`).
                if !matches!(*extended, super::ExtendedType::BitInt { .. }) {
                    self.values.push(ty);
                }
                match *extended {
                    | super::ExtendedType::Atomic(name) =>
                        self.syntax_operand(super::SyntaxOperand::Type(name)),
                    | super::ExtendedType::Typeof { operand, .. } => self.syntax_operand(operand),
                    | super::ExtendedType::BitInt { width, signedness } => {
                        self.work.push(Work::BitIntWidth(
                            width,
                            signedness != Some(false),
                            source,
                            self.semantic_errors,
                        ));
                        self.work.push(Work::TranslationNans(false));
                        self.work.push(Work::Expression(width));
                        self.work.push(Work::TranslationNans(true));
                    },
                    | _ => {},
                }
            },
            | _ => self.values.push(self.types.unknown()),
        }
    }

    /// Unmodeled specifier extensions make only this declaration's type
    /// unanalyzed; a tag named here keeps its own completion and layout.
    /// C99: §6.7.2p2-5, pp. 99-100; PDF pp. 111-112.
    pub(super) fn spec(&mut self, spec: DeclarationSpecifiers<'tu>, force_tag: bool) {
        // C23 (N3220) §6.7.2p4: `auto` joins another storage class only to
        // infer the type, as GCC and Clang require.
        if spec.auto_with_storage_class && !super::inference::inferred(spec) {
            self.error(
                SemanticErrorKind::InvalidInference(
                    super::inference::InferenceFault::StorageWithoutInference,
                ),
                spec.source_vectors,
                None,
                None,
            );
        }
        if let Some(reason) = self.unmodeled_extension_reason(spec.extensions) {
            self.taint(true);
            self.work.push(Work::UnknownType(reason));
        }
        self.work.push(Work::VectorAttributes(
            spec.extensions,
            super::vectors::AttributeSite::Specifiers {
                type_after: spec.type_after_attributes,
            },
        ));
        self.work.push(Work::Spec(
            spec.type_specifiers,
            spec.type_qualifiers,
            spec.source_vectors,
            force_tag,
        ));
        self.attributes.in_specifiers = true;
        self.attributes.specifier_function = self.specifier_type_reaches_function(spec);
        self.attributes.specifier_sugar = match spec.type_specifiers {
            | TypeSpecifiers::TypedefName(name) => self
                .lookup(Namespace::Ordinary, name.name)
                .map(|entry| (self.bindings[entry.binding].ty, name.name)),
            | _ => None,
        };
        self.attributes.gcc_tag_site = match spec.type_specifiers {
            | TypeSpecifiers::StructOrUnion(record) =>
                record.identifier.map(|name| name.source_vectors),
            | TypeSpecifiers::Enum(enumeration) => enumeration.name.map(|name| name.source_vectors),
            | _ => None,
        };
        self.check_extension_chain(spec.extensions);
        self.attributes.in_specifiers = false;
        let mut extension = spec.extensions;
        while let Some(item) = extension {
            if let SpecifierExtensionKind::Alignment(operand) = item.kind {
                self.work.push(Work::ConstantContextEnd(
                    super::exceptional_constants::ConstantSite::default(),
                ));
                self.syntax_operand(operand);
                self.work.push(Work::ConstantContext);
            }
            extension = item.next;
        }
    }

    /// Checks the width of `_BitInt(N)` once its expression is typed: an
    /// integer constant expression, at least 2 for a signed type and 1 for
    /// an unsigned one, and at most `BITINT_MAXWIDTH`. GCC compares the
    /// value itself with its 65535 bits, so a width of 0 or less is not
    /// positive, and folds nothing else. Clang reads the value's bits
    /// zero-extended from its type and truncated to 64 bits
    /// (`BuildBitIntType`), so it takes `(signed char)-1` as 255 bits and
    /// `-1` as too large, against its 2^23 bits, and folds any arithmetic
    /// constant. TCC and MSVC follow GCC, clang-cl Clang
    /// ([`crate::configuration::CompilerConfiguration::bit_int_rules`]). A
    /// width already diagnosed is not reported again. The specifier's type,
    /// which records a valid width (0 for an invalid one), is pushed here.
    /// C23: §6.7.3.1 paragraph 4, p. 104; PDF p. 117.
    pub(super) fn bit_int_width(
        &mut self,
        width: &'tu super::Expression<'tu>,
        signed: bool,
        source: SourceVectors,
        errors_before: usize,
    ) {
        let width = self.checked_bit_int_width(width, signed, source, errors_before);
        let ty = if width == 0 {
            self.types.unmodeled(UnmodeledType::BitInt)
        } else {
            self.types.intern(TypeKind::BitInt { width, signed })
        };
        self.values.push(ty);
    }

    /// The width [`Self::bit_int_width`] checks, or 0 if it is invalid.
    fn checked_bit_int_width(
        &mut self,
        width: &'tu super::Expression<'tu>,
        signed: bool,
        source: SourceVectors,
        errors_before: usize,
    ) -> u32 {
        let maximum = self.context.configuration.bit_int_max_width();
        if self.semantic_errors != errors_before || self.unanalyzed_constant(width) {
            return 0;
        }
        let gcc = self.context.configuration.bit_int_rules() == RuleSet::Gcc;
        let info = self.expression_info(width);
        // Typing folds the width; it is an integer constant expression
        // when no operand reads an object, even an unevaluated one.
        let wrapped = gcc && info.folding == super::expressions::ConstantFolding::Wrapped;
        let value = if wrapped || (info.ice && self.valid_ice_operands(width)) {
            info.integer
        } else if !gcc
            && info.constant == super::ConstantClass::Arithmetic
            && !matches!(
                info.folding,
                super::expressions::ConstantFolding::Overflow
                    | super::expressions::ConstantFolding::OverflowOperand
                    | super::expressions::ConstantFolding::AtomicCast
            )
            && info.integer.is_some()
            && self.integer_type(info.ty).is_some()
        {
            // Clang folds any other integer constant here, in every mode, as
            // a GNU extension (`1 ? 8 : n`, `(int){8}`); GCC folds none.
            if !self.tainted
                && (self
                    .context
                    .configuration_at(width.source_vectors)
                    .extension_policy()
                    != crate::configuration::ExtensionPolicy::Allow
                    || self
                        .context
                        .configuration_at(width.source_vectors)
                        .diagnostic_requested(DiagnosticGroup::GnuFoldingConstant))
            {
                self.error(
                    SemanticErrorKind::FoldedIntegerConstant,
                    width.source_vectors,
                    None,
                    None,
                );
            }
            info.integer
        } else {
            None
        };
        let Some(value) = value else {
            self.error(
                SemanticErrorKind::InvalidConstant,
                width.source_vectors,
                None,
                None,
            );
            return 0;
        };
        // The width as the identity's compiler reads it, if it is valid.
        let width = if gcc {
            match value.to_i128() {
                | Some(..=0) => Err(SemanticErrorKind::NonPositiveBitIntWidth),
                | Some(1) if signed => Err(SemanticErrorKind::SignedBitIntWidth),
                | Some(width @ 1..) if width <= i128::from(maximum) =>
                    u64::try_from(width).map_err(|_| SemanticErrorKind::BitIntWidthTooLarge),
                | _ => Err(SemanticErrorKind::BitIntWidthTooLarge),
            }
        } else {
            // The width's own type may be wider than 128 bits
            // (`_BitInt((_BitInt(1000))1)`), whose value fits in 128 then.
            let mask = u128::MAX
                .checked_shr(128_u32.saturating_sub(value.bits))
                .unwrap_or(0);
            let pattern = value.value.cast_unsigned() & mask;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "Clang reads the low 64 bits of a wider width."
            )]
            let bits = pattern as u64;
            if bits < 1 + u64::from(signed) {
                Err(if signed {
                    SemanticErrorKind::SignedBitIntWidth
                } else {
                    SemanticErrorKind::NonPositiveBitIntWidth
                })
            } else if bits > maximum {
                Err(SemanticErrorKind::BitIntWidthTooLarge)
            } else {
                Ok(bits)
            }
        };
        let width = match width {
            | Ok(width) => width,
            | Err(kind) => {
                self.error(kind, source, None, None);
                return 0;
            },
        };
        if gcc {
            // GCC reports the type before C23 once its width is valid, as
            // `'_BitInt(8)'`; the keyword reports it for Clang.
            self.report_extension(crate::configuration::Feature::BitInt, "_BitInt", source);
        }
        u32::try_from(width).unwrap_or(0)
    }

    /// Whether the array suffixes of declarator `d` are the declared object's
    /// own, no pointer or function derivation of a grouped declarator inside
    /// it standing between them and the name.
    /// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
    pub(super) fn object_arrays_outermost(d: Declarator<'tu>) -> bool {
        let mut level = d;
        loop {
            let Some(inner) = level.kind.iter().find_map(|direct| match *direct {
                | DirectDeclarator::Parenthesized(p) => Some(p.declarator),
                | _ => None,
            }) else {
                return true;
            };
            if !inner.pointer.levels.is_empty()
                || inner.kind.iter().any(|direct| {
                    matches!(
                        direct,
                        DirectDeclarator::Function { .. }
                            | DirectDeclarator::KAndRStyleFunction { .. }
                    )
                })
            {
                return false;
            }
            level = inner;
        }
    }

    /// Declarator suffixes derive from the base inward, then grouped children.
    /// C99: §6.7.5p4-6, p. 115; PDF p. 127.
    pub(super) fn direct(
        &mut self,
        direct: &'tu DirectDeclarator<'tu>,
        source: SourceVectors,
        parameter: bool,
        fold_bounds: super::FoldBounds,
        name: SourceVectors,
    ) {
        let mut base = self.take_type();
        match *direct {
            | DirectDeclarator::Parenthesized(p) => {
                self.suffix_conventions(p.declarator);
                self.work
                    .push(Work::Declarator(p.declarator, base, parameter, fold_bounds));
            },
            | DirectDeclarator::Array {
                type_qualifiers,
                is_static,
                is_pointer,
                assignment_expression,
            } => {
                if !parameter && (!type_qualifiers.is_empty() || is_static) {
                    self.error(SemanticErrorKind::InvalidParameter, source, None, None);
                } else if !parameter && is_pointer {
                    self.error(SemanticErrorKind::InvalidStarBound, source, None, None);
                }
                // As for a function's result below, an element that is a
                // function whose result already failed reports nothing more.
                if matches!(
                    self.types.nodes[base.index],
                    TypeKind::Function { result, .. } if self.types.unanalyzed(result)
                ) {
                    base = self.types.unknown();
                } else if matches!(
                    self.types.nodes[base.index],
                    TypeKind::Scalar(Scalar::Void) | TypeKind::Function { .. }
                ) || matches!(self.types.nodes[base.index],TypeKind::Tag(id) if !self.types.tags[id].complete.get() && !self.types.tags[id].tainted.get())
                    || matches!(
                        self.types.nodes[base.index],
                        TypeKind::Array(_, ArrayBound::Incomplete)
                    )
                {
                    self.error(SemanticErrorKind::InvalidDerivedType, source, None, None);
                    if matches!(self.types.nodes[base.index], TypeKind::Function { .. }) {
                        base = self.types.unknown();
                    }
                }
                // §6.7.2.1p2 forbids such elements; GCC accepts them.
                if let TypeKind::Tag(id) = self.types.nodes[base.index]
                    && self.types.tags[id].contains_flexible.get()
                    && !self.types.tags[id].tainted.get()
                {
                    self.flexible_extension(
                        "array of structures with a flexible array member",
                        source,
                        None,
                    );
                }
                if let Some(expression) = assignment_expression {
                    _ = self
                        .bound_expression_starts
                        .entry(std::ptr::from_ref(expression).addr())
                        .or_insert(self.expressions.len());
                    self.work.push(Work::ArrayDone(
                        base,
                        type_qualifiers,
                        expression,
                        source,
                        self.semantic_errors,
                        fold_bounds == super::FoldBounds::All,
                        name,
                    ));
                    // A bound whose evaluation is exceptional is not an
                    // integer constant expression, so it is a variable length
                    // (§6.7.5.2p4); scopes that forbid one report it then.
                    self.work.push(Work::RuntimeBound(self.runtime_bound));
                    self.work.push(Work::Eval(expression));
                    self.work.push(Work::RuntimeBound(true));
                    self.work
                        .push(Work::ArrayBoundTyping(self.array_bound_typing));
                    self.constant_expression(
                        expression,
                        super::exceptional_constants::ConstantSite::Other,
                    );
                    self.work.push(Work::ArrayBoundTyping(true));
                } else if is_pointer && !parameter {
                    // Already diagnosed; no dependent variably modified error.
                    self.values.push(self.types.unknown());
                } else {
                    let bound = if is_pointer {
                        ArrayBound::Star
                    } else {
                        ArrayBound::Incomplete
                    };
                    self.values.push(
                        self.types
                            .intern(TypeKind::Array(base, bound))
                            .qualified(type_qualifiers),
                    );
                }
            },
            | DirectDeclarator::Function {
                parameter_list,
                is_variadic,
            } => {
                // A function whose result already failed this check
                // (`int f(void)(void)(void)`, its result unknown) reports
                // nothing more: one error per declarator, as Clang gives,
                // rather than one per level of a deep nest.
                let base = match self.types.nodes[base.index] {
                    | TypeKind::Function { result, .. } if self.types.unanalyzed(result) => result,
                    | TypeKind::Array(..) if self.types.unanalyzed(base) => self.types.unknown(),
                    | TypeKind::Array(..) | TypeKind::Function { .. } => {
                        self.error(SemanticErrorKind::InvalidDerivedType, source, None, None);
                        self.types.unknown()
                    },
                    | _ => base,
                };
                // Clang refuses a storage-only `__fp16` result.
                if self.storage_half(base) {
                    self.error(SemanticErrorKind::Fp16Return, source, None, None);
                }
                let base = self.function_result(base);
                // An abstract declarator's `()` has no identifier list.
                if parameter_list.is_empty() && !is_variadic {
                    self.non_prototype_declarator(direct, source);
                }
                self.enter(ScopeKind::Prototype);
                let parameters = self.scratch.alloc(Collection::new());
                self.work.push(Work::FunctionParameters(
                    parameter_list,
                    0,
                    parameters,
                    base,
                    is_variadic,
                    source,
                    std::ptr::from_ref(direct).addr(),
                ));
            },
            | DirectDeclarator::KAndRStyleFunction { parameters } => {
                if parameters.is_empty() {
                    self.non_prototype_declarator(direct, source);
                }
                if self.storage_half(base) {
                    self.error(SemanticErrorKind::Fp16Return, source, None, None);
                }
                let ty = self.types.intern(TypeKind::Function {
                    result:     self.function_result(base),
                    parameters: &[],
                    prototype:  false,
                    variadic:   false,
                    abi:
                        crate::translation_phases::semantic_analysis::types::FunctionAbi::DEFAULT,
                });
                let ty = self.with_inward_conventions(std::ptr::from_ref(direct).addr(), ty);
                self.values.push(ty);
                let int = self.types.scalar(Scalar::Int);
                let mut list = ArenaVec::new_in(self.types.tu);
                for &name in parameters {
                    list.push(Parameter {
                        written_functions: crate::util::arena_list::ArenaList::empty(),
                        site:              None,
                        binding:           None,
                        name:              Some(name),
                        ty:                int,
                        array_minimum:     None,
                        original:          int,
                        nonnull:           None,
                    });
                }
                _ = self
                    .parameters
                    .insert(std::ptr::from_ref(direct).addr(), (list.leak(), 0));
            },
            | DirectDeclarator::Attributes(attribute) => {
                let mut ty = if self.layout_attribute(attribute) {
                    self.types.unmodeled(UnmodeledType::ExtendedVector)
                } else {
                    let base = self.mode_attribute(base, attribute, false);
                    self.vector_attribute(base, attribute, true, false)
                };
                // A convention inside the declarator applies to the function
                // nearest it; one after the whole declarator applies to the
                // declared entity, with the specifiers'
                // (`Self::declared_convention`).
                // GCC applies one after the name as the declaration's own
                // (`Self::declared_convention`).
                if attribute.position != AttributePosition::AfterDeclarator
                    && self.context.configuration.compiler_identity() != CompilerIdentity::Gcc
                    && !self
                        .pointee_conventions
                        .contains(&std::ptr::from_ref(direct).addr())
                {
                    let written = self.declarator_convention(attribute);
                    ty = self.with_written_convention(ty, written);
                }
                self.values.push(ty);
            },
            | DirectDeclarator::MsModifier(keyword, keyword_source) =>
                if calling_convention(keyword)
                    && self
                        .pointee_conventions
                        .contains(&std::ptr::from_ref(direct).addr())
                {
                    self.values.push(base);
                } else if calling_convention(keyword) {
                    let written = self.keyword_convention(keyword, keyword_source);
                    let ty = self.with_written_convention(base, written);
                    self.values.push(ty);
                } else {
                    self.values
                        .push(self.types.unmodeled(UnmodeledType::PointerModifier));
                },
            | _ => self.values.push(base),
        }
    }

    /// The result type of a function declared to return `base`. C99 keeps
    /// the qualifiers, as Clang does in every revision; C17 (DR 423) drops
    /// them, which GCC applies from C11 on and TCC always, so `const int
    /// f(void);` and `int f(void) {}` declare one type there.
    /// C99: §6.7.5.3 paragraph 5, pp. 118-119; PDF pp. 130-131.
    /// C17: §6.7.6.3 paragraph 5, pp. 96-97; PDF pp. 109-110.
    fn function_result(&self, base: TypeId) -> TypeId {
        let configuration = &self.context.configuration;
        let drops = match configuration.compiler_identity() {
            | CompilerIdentity::Tcc => true,
            | CompilerIdentity::Gcc => configuration.standard() >= CStandard::C11,
            | _ => false,
        };
        if drops { base.unqualified() } else { base }
    }

    /// Resolves storage class, linkage inheritance and duration independently.
    /// C99: §6.2.2p2-7, pp. 30-31; PDF pp. 42-43; §6.2.4, p. 32; PDF p. 44;
    /// §6.7.1, p. 98; PDF p. 110; §6.7.4p2-4, p. 112; PDF p. 124.
    /// Whether the function `declarator` declares with `spec` writes its
    /// result or a parameter with a typedef name or a type specifier of an
    /// extension, which `cl` keeps in its words for the function.
    fn spelled_by_name(
        &self,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
    ) -> bool {
        let named = |spec: DeclarationSpecifiers<'tu>| {
            matches!(
                spec.type_specifiers,
                TypeSpecifiers::TypedefName(_) | TypeSpecifiers::Extended(_)
            )
        };
        named(spec)
            || matches!(
                super::functions::function_derivation(declarator, self.scratch),
                Some(DirectDeclarator::Function { parameter_list, .. })
                    if parameter_list.iter().any(|parameter| named(parameter.declaration_specifiers))
            )
    }

    pub(super) fn bind_declaration(
        &mut self,
        declarator: Declarator<'tu>,
        spec: DeclarationSpecifiers<'tu>,
        ty: TypeId,
        initialized: bool,
    ) {
        let Some(name) = declarator.identifier() else {
            return;
        };
        let written_functions = self.written_function_types(spec, Some(declarator));
        if self.old_parameter_mode {
            // GNU: bcc refuses a hardbool parameter here, whose promoted
            // argument GCC 14 reads as its pattern (`HardboolFault`).
            if self.types.hardbool(ty).is_some() {
                self.error(
                    SemanticErrorKind::Hardbool(super::errors::HardboolFault::OldStyleParameter),
                    name.source_vectors,
                    None,
                    None,
                );
            }
            let ty = if self.validate_old_parameter(name, spec, ty, initialized) {
                ty
            } else {
                self.types.unknown()
            };
            // Adjustment must not discard a definition's evaluated outer
            // array bound. C99: §6.9.1p10, p. 142; PDF p. 154.
            if let Some(current) = self.functions.current.as_ref() {
                _ = self.functions.old_types.insert((current.id, name.name), ty);
            }
            let original = ty;
            let ty = match self.types.nodes[ty.index] {
                | TypeKind::Array(element, _) => self.types.intern(TypeKind::Pointer(element)),
                | TypeKind::Function { .. } => self.types.intern(TypeKind::Pointer(ty)),
                | _ => ty,
            };
            if spec
                .storage_class
                .is_some_and(|s| s != StorageClass::Register)
                || self.thread_storage(spec.extensions)
            {
                self.error(
                    SemanticErrorKind::InvalidParameter,
                    name.source_vectors,
                    Some(name.name),
                    None,
                );
            }
            self.bind(
                name,
                ty,
                BindingKind::Parameter,
                Linkage::None,
                Duration::Automatic,
                None,
            );
            self.record_written_binding(&spec, Some(declarator));
            self.retain_written_parameter(self.bindings.len() - 1, original, written_functions);
            self.record_vm(self.bindings.len() - 1);
            // K&R parameters take their storage from the declaration list.
            // C99 §6.5.3.2p1, p. 78; PDF p. 90.
            if spec.storage_class == Some(StorageClass::Register) {
                _ = self.register_bindings.insert(self.bindings.len() - 1, true);
            }
            return;
        }
        let file = self.scopes[self.scope].kind == ScopeKind::File;
        let typedef = spec.storage_class == Some(StorageClass::Typedef);
        if !written_functions.is_empty() {
            _ = self
                .function_extensions
                .written_types
                .insert(self.bindings.len(), written_functions);
        }
        if self.context.configuration.msvc_wording()
            && matches!(self.types.nodes[ty.index], TypeKind::Function { .. })
            && self.spelled_by_name(spec, declarator)
        {
            _ = self.cl_spelled_by_name.insert(self.bindings.len(), ());
        }
        if typedef
            && let TypeKind::Tag(tag) = self.types.nodes[ty.index]
            && match spec.type_specifiers {
                | TypeSpecifiers::StructOrUnion(specifier) =>
                    specifier.identifier.is_none() && specifier.struct_declaration_list.is_some(),
                | TypeSpecifiers::Enum(specifier) =>
                    specifier.name.is_none() && specifier.enumeration_list.is_some(),
                | _ => false,
            }
        {
            _ = self
                .function_extensions
                .typedef_names
                .entry(tag)
                .or_insert(name.name);
        }
        let prior_index = self
            .lookup(Namespace::Ordinary, name.name)
            .map(|e| e.binding);
        let prior = prior_index.map(|index| self.bindings[index]);
        // An unanalyzed type, such as GNU `__typeof__` of a function, cannot
        // show whether it declares an object or a function, so it redeclares
        // the visible function rather than conflicting with its kind.
        let function = matches!(self.types.nodes[ty.index], TypeKind::Function { .. })
            || (!typedef
                && self.types.nodes[ty.index] == TypeKind::Unknown
                && prior.is_some_and(|p| p.kind == BindingKind::Function));
        // C23 §6.7.2p16: a `constexpr` object is implicitly `const`.
        let constexpr = !typedef && Self::constexpr_storage(spec.extensions);
        if constexpr && function {
            self.error(
                SemanticErrorKind::InvalidConstexpr(super::errors::ConstexprFault::NotObject),
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
        let ty = if constexpr && !function && !self.types.unanalyzed(ty) {
            self.types.const_object(ty)
        } else {
            ty
        };
        // GNU: a file-scope `register` object with a register for its
        // assembler label is a global register variable.
        let global_register = file
            && spec.storage_class == Some(StorageClass::Register)
            && !function
            && !typedef
            && self.global_register_variable(declarator, name, ty, initialized);
        if file
            && matches!(
                spec.storage_class,
                Some(StorageClass::Auto | StorageClass::Register)
            )
            && !(spec.storage_class == Some(StorageClass::Auto)
                && self.context.configuration.standard() >= CStandard::C23
                && self.types.unanalyzed(ty))
            && !global_register
        {
            self.error(
                SemanticErrorKind::InvalidStorage,
                name.source_vectors,
                Some(name.name),
                None,
            );
        } else if !file
            && function
            && !typedef
            && matches!(
                spec.storage_class,
                Some(StorageClass::Auto | StorageClass::Register | StorageClass::Static)
            )
            // GNU: under GCC's identity `auto` declares a nested function
            // ahead of its definition (GCC manual, "Nested Functions").
            && !(spec.storage_class == Some(StorageClass::Auto)
                && self.context.configuration.nested_function_refusal().is_none())
        {
            self.error(
                SemanticErrorKind::InvalidFunctionStorage,
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
        if spec.function_specifiers.is_inline
            && ((!function && !self.types.unanalyzed(ty))
                || typedef
                || (self.context.configuration.hosted()
                    && self.context.configuration.compiler_identity() == CompilerIdentity::Msvc
                    && self.context.string_cache.at(name.name) == "main"))
        {
            self.error(
                SemanticErrorKind::InvalidInline,
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
        if typedef && let Some(source) = self.typedef_transparent_union(spec, declarator) {
            self.make_transparent_union(ty, source);
        }
        if typedef {
            self.typedef_storage_order(spec.extensions, declarator, ty);
        }
        let kind = if typedef {
            BindingKind::Typedef
        } else if function {
            BindingKind::Function
        } else {
            BindingKind::Object
        };
        // C23 §6.7.2p17: a file-scope `constexpr` object has internal
        // linkage.
        let linkage = if typedef {
            Linkage::None
        } else if file && (spec.storage_class == Some(StorageClass::Static) || constexpr) {
            Linkage::Internal
        } else if spec.storage_class == Some(StorageClass::Extern)
            || (function && spec.storage_class.is_none())
        {
            prior
                .filter(|p| p.linkage != Linkage::None)
                .map_or(Linkage::External, |p| p.linkage)
        } else if file {
            Linkage::External
        } else {
            Linkage::None
        };
        let tcc = self.context.configuration.compiler_identity() == CompilerIdentity::Tcc;
        let definition = kind == BindingKind::Function
            && self.functions.current.is_none()
            && self
                .functions
                .reference_function
                .is_some_and(|function| self.function_controls.contains_key(&function));
        let linkage = if linkage != Linkage::None && tcc {
            self.tcc_redeclared_linkage(name, spec, ty, (kind, linkage), prior_index, definition)
        } else {
            linkage
        };
        if kind == BindingKind::Function
            && tcc
            && self.note_tcc_inline(
                name.name,
                spec.function_specifiers.is_inline,
                spec.storage_class,
                definition,
            )
        {
            self.unused.tcc_deferred.push((self.bindings.len(), None));
        }
        self.check_main_declaration(name, declarator, spec, ty, kind, linkage);
        if self.unused.tracking {
            self.note_declared_type(self.bindings.len(), spec, declarator, (kind, linkage), name);
        }
        let thread = self.thread_storage(spec.extensions);
        if thread && function && !typedef {
            self.error(
                SemanticErrorKind::ThreadLocalFunction,
                name.source_vectors,
                Some(name.name),
                None,
            );
        } else if thread
            && !file
            && (spec.storage_class.is_none()
                || (spec.storage_class == Some(StorageClass::Auto)
                    && self.context.configuration.standard() >= CStandard::C23))
        {
            // The parser reports `register`, `typedef` and, before C23,
            // `auto` beside the thread specifier.
            self.error(
                SemanticErrorKind::ThreadLocalBlockScope,
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
        let duration = if typedef || function {
            Duration::None
        } else if file
            || linkage != Linkage::None
            || spec.storage_class == Some(StorageClass::Static)
        {
            // C11 §6.2.4p3-4: `_Thread_local` selects thread storage
            // duration instead of static.
            if thread {
                Duration::Thread
            } else {
                Duration::Static
            }
        } else {
            Duration::Automatic
        };
        if kind == BindingKind::Object
            && !self.types.unanalyzed(ty)
            && ((matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void))
                && spec.storage_class != Some(StorageClass::Extern))
                || (linkage == Linkage::None
                    && !initialized
                    && (matches!(
                        self.types.nodes[ty.index],
                        TypeKind::Array(_, ArrayBound::Incomplete)
                    ) || matches!(self.types.nodes[ty.index],TypeKind::Tag(id) if !self.types.tags[id].complete.get()))))
        {
            self.error(
                SemanticErrorKind::IncompleteObject,
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
        if self.variably_modified(ty)
            && (file
                || linkage != Linkage::None
                || (duration == Duration::Static && self.variable_size(ty)))
        {
            self.error(
                SemanticErrorKind::FileScopeVariableType,
                declarator.source_vectors,
                Some(name.name),
                None,
            );
        }
        if kind == BindingKind::Function {
            let definition = self.functions.current.is_none()
                && self
                    .functions
                    .reference_function
                    .is_some_and(|function| self.function_controls.contains_key(&function));
            if let Some(contract) = self.function_contract(
                declarator,
                spec.extensions,
                ty,
                definition,
                linkage == Linkage::Internal,
                written_functions,
            ) {
                self.correspondence
                    .identify(self.bindings.len(), contract.identity);
                _ = self
                    .function_extensions
                    .functions
                    .insert(self.bindings.len(), contract);
            }
        }
        if kind == BindingKind::Function {
            self.inherit_call_contract(self.bindings.len(), name.name);
        }
        // Object alignment written on a declaration is inherited, while a
        // later declaration's typedef-derived alignment replaces the earlier
        // type's alignment. C99 §6.2.7p4, p. 40; PDF p. 52, extended by GNU/MS.
        let storage_alignment = (kind == BindingKind::Object).then(|| {
            let requested = self.explicit_member_alignment(spec.extensions, None, Some(declarator));
            let inherited = self
                .lookup(Namespace::Ordinary, name.name)
                .and_then(|entry| self.object_alignments.get(&entry.binding).copied())
                .unwrap_or((0, false));
            (
                requested.max(inherited.0),
                inherited.1 || self.microsoft_alignment(spec.extensions),
            )
        });
        let ty = if let Some((requested, microsoft)) =
            storage_alignment.filter(|&(requested, _)| requested != 0)
        {
            if microsoft {
                ty.with_alignment(requested)
            } else {
                let minimum = self
                    .types
                    .alignment(ty)
                    .and_then(|a| u32::try_from(a).ok())
                    .unwrap_or(0);
                ty.with_alignment(ty.alignment.max(requested).max(minimum))
            }
        } else {
            ty
        };
        let errors_before = self.semantic_errors;
        // Clang's `target` multiversioning decides what a function
        // declaration redeclares (`attributes/target_versions.rs`).
        let (version, own_target) =
            if kind == BindingKind::Function && linkage != Linkage::None && self.versions_apply() {
                self.classify_version(
                    name,
                    declarator,
                    spec.extensions,
                    ty,
                    linkage,
                    spec.function_specifiers.is_inline,
                    spec.function_specifiers.is_noreturn,
                    spec.storage_class == Some(StorageClass::Static),
                )
            } else {
                (super::attributes::VersionBinding::Plain, false)
            };
        // The declaration Clang compares a function declaration with: the
        // visible one, or a hidden one of the same linkage.
        let previous_function = (kind == BindingKind::Function)
            .then(|| {
                prior_index
                    .filter(|&index| {
                        self.bindings[index].kind == BindingKind::Function
                            && self.bindings[index].linkage != Linkage::None
                    })
                    .or_else(|| {
                        (linkage != Linkage::None)
                            .then(|| self.external.get(&name.name).copied())
                            .flatten()
                    })
            })
            .flatten();
        let previous_function = match version {
            | super::attributes::VersionBinding::Plain => previous_function,
            | super::attributes::VersionBinding::Version { previous, .. } => previous,
            | super::attributes::VersionBinding::Rejected => None,
        };
        self.attributes.versions.pending = Some(version);
        self.bind(name, ty, kind, linkage, duration, None);
        self.attributes.versions.pending = None;
        if kind == BindingKind::Function && linkage != Linkage::None {
            self.record_version_binding(self.bindings.len() - 1, version, own_target);
        }
        self.record_written_binding(&spec, Some(declarator));
        if kind == BindingKind::Typedef
            && self.explicitly_signed(spec.type_specifiers)
            && let Some(index) = self.bindings.len().checked_sub(1)
            && self.bindings[index].name.name == name.name
        {
            _ = self.signed_typedefs.insert(index, ());
        }
        if kind == BindingKind::Function {
            let index = self.bindings.len() - 1;
            self.record_parameter_sites(index, declarator);
            let bound = self
                .lookup(Namespace::Ordinary, name.name)
                .is_some_and(|entry| entry.binding == index);
            let specified = self.specifies_prototype(spec);
            if bound {
                self.function_declared(index, ty, self.prototypes.definition.is_some());
            }
            self.compare_prototypes(index, ty, specified, previous_function, bound);
        }
        self.constexpr_binding(
            name,
            constexpr && kind == BindingKind::Object,
            initialized,
            prior_index,
            errors_before,
        );
        if let Some(request) = storage_alignment.filter(|&(requested, _)| requested != 0) {
            _ = self
                .object_alignments
                .insert(self.bindings.len() - 1, request);
        }
        self.record_declaration(self.bindings.len() - 1, spec, declarator, initialized);
        if initialized && !file {
            self.note_initialized(self.bindings.len() - 1);
        }
        if spec.storage_class == Some(StorageClass::Register) {
            _ = self.register_bindings.insert(self.bindings.len() - 1, true);
            if kind == BindingKind::Object && !file {
                self.check_register_variable(declarator, name);
            }
        }
    }

    /// Merges visible compatible linked declarations, checks hidden ones for
    /// compatibility, and rejects same-scope no-linkage repeats. Incompatible
    /// occurrences do not replace accepted lookup bindings.
    /// C99: §6.7p3-4, p. 97; PDF p. 109; §6.2.7p2-4, p. 40; PDF p. 52. Repeated
    /// typedef exception: C11 §6.7p3, p. 108;
    /// PDF p. 126.
    /// The scalar a built-in typedef name denotes: GNU's `__int128_t` and
    /// `__uint128_t`, and GCC's `__float80` where `long double` is x87.
    /// GNU extension: GCC manual, "128-bit Integers", "Additional Floating
    /// Types".
    pub(super) fn builtin_typedef(
        &self,
        name: crate::util::string_cache::StringCacheId,
    ) -> Option<Scalar> {
        match self.context.string_cache.at(name) {
            | "__int128_t" => Some(Scalar::Int128),
            | "__uint128_t" => Some(Scalar::UnsignedInt128),
            | "__float80"
                if crate::translation_phases::parsing::float80_names_long_double(
                    self.context.configuration,
                ) =>
                Some(Scalar::LongDouble),
            | _ => None,
        }
    }

    /// Whether an identifier-list definition of type `defined` matches the
    /// prototype `prior` once each parameter whose promoted type is the
    /// prototype's promoted type is taken at the prototype's type, as GCC,
    /// Clang and TCC take `void f(float); void f(a) float a;`.
    /// C99: §6.7.5.3p15, p. 118; PDF p. 130.
    fn knr_keeps_prototype(&mut self, prior: TypeId, defined: TypeId) -> bool {
        let (
            TypeKind::Function {
                result: prior_result,
                parameters: prior_parameters,
                prototype: true,
                variadic: false,
                abi: prior_abi,
            },
            TypeKind::Function {
                result,
                parameters,
                prototype: false,
                abi,
                ..
            },
        ) = (
            self.types.nodes[prior.index],
            self.types.nodes[defined.index],
        )
        else {
            return false;
        };
        // The calling conventions must agree, after a definition that writes
        // none took the prototype's (`Self::merge_redeclared_convention`).
        if prior_abi.identity() != abi.identity() {
            return false;
        }
        if self.types.composite(prior_result, result).is_none() {
            return false;
        }
        // An identifier-list definition is declared before its parameters'
        // types are known; `old_signature` compares them once they are.
        if parameters.is_empty() {
            return self.functions.old_style_definition && !prior_parameters.is_empty();
        }
        if prior_parameters.len() != parameters.len() {
            return false;
        }
        prior_parameters
            .iter()
            .zip(parameters.iter())
            .all(|(&expected, &given)| {
                self.types.composite(expected, given).is_some()
                    || self.default_promoted(expected) == self.default_promoted(given)
            })
    }

    /// `ty` after the default argument promotions.
    /// C99: §6.5.2.2p6, p. 71; PDF p. 83.
    fn default_promoted(&mut self, ty: TypeId) -> TypeId {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(
                Scalar::Bool
                | Scalar::Char
                | Scalar::SignedChar
                | Scalar::UnsignedChar
                | Scalar::Short
                | Scalar::UnsignedShort,
            ) => self.types.scalar(Scalar::Int),
            | TypeKind::Scalar(Scalar::Float) => self.types.scalar(Scalar::Double),
            | _ => ty.unqualified(),
        }
    }

    /// The linkage TCC gives a redeclaration of an object or function with
    /// linkage, which keeps the first declaration's (`patch_type` in
    /// `tccgen.c`). Where C's rules would give the identifier both
    /// linkages, which C99 §6.2.2p7 leaves undefined, TCC warns: of a
    /// `static` function declaration after a declaration with external
    /// linkage, unless it or TCC's `inline` flag of the function so far is
    /// `inline`, and of any object declaration whose `static` differs from
    /// its first declaration's, `extern` after `static` among them. It
    /// warns of compatible declarations only, and refuses the others, as
    /// bcc does.
    ///
    /// TCC gives a function's symbol internal linkage if its first
    /// declaration is `static` or its `inline` flag is set when the unit
    /// ends (`update_storage`). A `static` declaration after an external
    /// one keeps that flag ([`Self::tcc_inline_after`]), so it can make the
    /// function internal after all: then every declaration of it has
    /// internal linkage, which the calls before it bind to too. A later
    /// declaration that clears the flag again would make the function
    /// external once more, which bcc refuses, as C does
    /// ([`Self::tcc_function_linkage`]).
    /// C99: §6.2.2 paragraphs 4-7, pp. 30-31; PDF pp. 42-43.
    fn tcc_redeclared_linkage(
        &mut self,
        name: Identifier,
        spec: DeclarationSpecifiers<'tu>,
        ty: TypeId,
        (kind, linkage): (BindingKind, Linkage),
        prior: Option<usize>,
        definition: bool,
    ) -> Linkage {
        let Some(index) = prior
            .filter(|&index| self.bindings[index].linkage != Linkage::None)
            .or_else(|| self.external.get(&name.name).copied())
            .filter(|&index| {
                self.bindings[index].kind == kind && self.bindings[index].linkage != Linkage::None
            })
        else {
            return linkage;
        };
        let old = self.bindings[index];
        let written_static = spec.storage_class == Some(StorageClass::Static);
        let old_internal = old.linkage == Linkage::Internal;
        let (warned, text) = match kind {
            | BindingKind::Function => {
                return self.tcc_function_linkage(name, spec, ty, index, definition);
            },
            | BindingKind::Object => (
                written_static != old_internal && self.types.object_composite(old.ty, ty).is_some(),
                "storage mismatch for redefinition of",
            ),
            | _ => return linkage,
        };
        if warned {
            self.tcc_redeclaration_warning(name, text);
        }
        old.linkage
    }

    /// The linkage of a redeclaration of the function whose earlier
    /// declaration is binding `index` under TCC
    /// ([`Self::tcc_redeclared_linkage`]).
    /// C99: §6.2.2 paragraphs 4-7, pp. 30-31; PDF pp. 42-43; §6.7.4p6,
    /// pp. 112-113; PDF pp. 124-125.
    fn tcc_function_linkage(
        &mut self,
        name: Identifier,
        spec: DeclarationSpecifiers<'tu>,
        ty: TypeId,
        index: usize,
        definition: bool,
    ) -> Linkage {
        let old = self.bindings[index];
        let (old_inline, first_static) = self
            .unused
            .tcc_inline
            .get(&name.name)
            .copied()
            .unwrap_or_default();
        let (inline, _) = self.tcc_inline_after(
            name.name,
            spec.function_specifiers.is_inline,
            spec.storage_class,
            definition,
        );
        if old.linkage == Linkage::Internal {
            // A function TCC made internal by its `inline` flag alone, which
            // this declaration clears, becomes external again: `bind`
            // refuses the conflict.
            return if !first_static && !inline {
                Linkage::External
            } else {
                old.linkage
            };
        }
        if spec.storage_class != Some(StorageClass::Static) {
            return old.linkage;
        }
        if !spec.function_specifiers.is_inline
            && !old_inline
            && self.types.composite(old.ty, ty).is_some()
        {
            self.tcc_redeclaration_warning(name, "static storage ignored for redefinition of");
        }
        if !inline {
            return old.linkage;
        }
        let identity = self.function_identity(index);
        if self.function_body_seen(identity) {
            // The definition before it was an external one: `bind` refuses
            // the conflict.
            return Linkage::Internal;
        }
        for binding in 0..self.bindings.len() {
            let data = self.bindings[binding];
            if data.kind == BindingKind::Function
                && data.linkage == Linkage::External
                && self.function_identity(binding) == identity
            {
                self.bindings[binding].linkage = Linkage::Internal;
            }
        }
        Linkage::Internal
    }

    /// TCC's warning of a redeclaration, `text` followed by the name.
    fn tcc_redeclaration_warning(&mut self, name: Identifier, text: &str) {
        let text = crate::diagnostics::format_in!(
            self.scratch,
            "{text} '{}'",
            self.context.string_cache.at(name.name)
        );
        let text = self.context.string_cache.intern(text);
        let group = DiagnosticGroup::TccWarning;
        self.group_diagnostic(
            group,
            SemanticErrorKind::ExceptionalConstant(group, text),
            name.source_vectors,
            None,
            None,
        );
    }

    pub(super) fn bind(
        &mut self,
        name: Identifier,
        mut ty: TypeId,
        kind: BindingKind,
        linkage: Linkage,
        duration: Duration,
        value: Option<Integer>,
    ) {
        let convention_written = std::mem::take(&mut self.convention_written);
        let visible = self.lookup(Namespace::Ordinary, name.name);
        self.check_shadow(name, ty, kind, linkage, visible);
        if kind == BindingKind::Typedef && self.declares_stdio_file(name.name) {
            self.stdio_file = Some(ty);
        }
        // The built-in typedef names are declared at file scope: an object
        // or function there by the same name redeclares one as a different
        // kind of symbol, as GCC and Clang report it. Clang also refuses an
        // enumeration constant of the name and a typedef of another type,
        // which GCC accepts.
        if self.scope == 0
            && visible.is_none()
            && let Some(scalar) = self.builtin_typedef(name.name)
        {
            let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
            let conflict = match kind {
                | BindingKind::Object | BindingKind::Function => true,
                | BindingKind::Enumerator => clang,
                | BindingKind::Typedef => clang && ty != self.types.scalar(scalar),
                | BindingKind::Parameter => false,
            };
            if conflict {
                self.error(
                    if kind == BindingKind::Typedef {
                        SemanticErrorKind::TypedefRedeclaration
                    } else {
                        SemanticErrorKind::IncompatibleDeclaration
                    },
                    name.source_vectors,
                    Some(name.name),
                    None,
                );
            }
        }
        if self.bind_overload(
            name,
            ty,
            kind,
            linkage,
            duration,
            visible.map(|entry| entry.binding),
        ) {
            return;
        }
        let identity = self
            .function_extensions
            .function(self.bindings.len())
            .filter(|_| kind == BindingKind::Function)
            .map_or(name.name, |extension| extension.identity);
        let previous = visible
            .filter(|p| p.scope == self.scope)
            .map(|p| p.binding)
            .or_else(|| {
                (linkage != Linkage::None)
                    .then(|| self.external.get(&identity).copied())
                    .flatten()
            });
        // C99 §6.2.7p4: only a visible linked declaration supplies a
        // composite type; hidden linked declarations still check compatibility.
        let composite_prior = visible
            .filter(|p| {
                linkage != Linkage::None && self.bindings[p.binding].linkage != Linkage::None
            })
            .map(|p| p.binding);
        // A version of a multiversioned function redeclares only its own
        // version's declarations, and one Clang refuses redeclares nothing.
        let version = self.attributes.versions.pending.take();
        let linked = previous;
        let (previous, composite_prior) = match version {
            | Some(super::attributes::VersionBinding::Version { previous, .. }) =>
                (previous, previous),
            | Some(super::attributes::VersionBinding::Rejected) => (None, None),
            | _ => (previous, composite_prior),
        };
        let mut compatible = true;
        for index in [
            previous,
            composite_prior.filter(|&index| Some(index) != previous),
        ]
        .into_iter()
        .flatten()
        {
            let old = self.bindings[index];
            // Clang's redeclaration takes the earlier calling convention, or
            // refuses another one (`Self::merge_redeclared_convention`).
            if kind == BindingKind::Function && old.kind == kind {
                if let Some(merged) =
                    self.merge_redeclared_convention(old.ty, ty, convention_written, index, name)
                {
                    ty = merged;
                } else {
                    compatible = false;
                    break;
                }
            }
            let gnu_redeclaration = kind == BindingKind::Function
                && old.kind == kind
                && old.linkage == Linkage::External
                && linkage == Linkage::Internal
                && self.gnu_function_redefinable(name.name);
            if old.linkage != linkage
                && old.linkage != Linkage::None
                && linkage != Linkage::None
                && !gnu_redeclaration
            {
                self.error(
                    SemanticErrorKind::ConflictingLinkage,
                    name.source_vectors,
                    Some(name.name),
                    Some(old.name.source_vectors),
                );
            } else if linkage == Linkage::None || old.linkage == Linkage::None {
                // C11 §6.7p3 lets a typedef name be redefined to denote the
                // same type, unless it is variably modified; GCC and Clang
                // accept it earlier as a C11 extension, GNU modes included.
                let same_typedef = kind == BindingKind::Typedef
                    && old.kind == kind
                    && old.ty == ty
                    && !self.variably_modified(ty);
                // GNU: a nested function defined after its `auto`
                // declaration, under GCC's identity.
                let declared_nested = kind == BindingKind::Function
                    && old.kind == kind
                    && linkage == Linkage::None
                    && old.linkage == Linkage::None
                    && self
                        .context
                        .configuration
                        .nested_function_refusal()
                        .is_none();
                if same_typedef {
                    // Clang warns of it by default, in its own group; GCC
                    // under `-Wpedantic`.
                    // which its `__extension__` silences in a marked
                    // declaration, where Clang's leaves its default
                    // warning reported.
                    if !self.tainted && !self.gcc_under_extension() {
                        self.context.report_extension_outside_pedantic(
                            crate::configuration::Feature::TypedefRedefinition,
                            "typedef redefinition",
                            name.source_vectors,
                        );
                    }
                } else if !declared_nested {
                    // A typedef that redeclares a name, of a typedef or an
                    // object, is a typedef redeclaration: TCC calls it an
                    // incompatible redefinition either way.
                    let typedef = kind == BindingKind::Typedef;
                    self.error(
                        if typedef {
                            SemanticErrorKind::TypedefRedeclaration
                        } else {
                            SemanticErrorKind::DuplicateDeclaration
                        },
                        name.source_vectors,
                        Some(name.name),
                        Some(old.name.source_vectors),
                    );
                }
            } else if old.kind != kind {
                self.error(
                    SemanticErrorKind::IncompatibleDeclaration,
                    name.source_vectors,
                    Some(name.name),
                    Some(old.name.source_vectors),
                );
                compatible = false;
                break;
            } else if kind == BindingKind::Object
                && (old.duration == Duration::Thread) != (duration == Duration::Thread)
            {
                // C11 §6.7.1p3: every declaration of a thread-local object
                // says so.
                self.error(
                    if duration == Duration::Thread {
                        SemanticErrorKind::ThreadLocalAfterNonThreadLocal
                    } else {
                        SemanticErrorKind::NonThreadLocalAfterThreadLocal
                    },
                    name.source_vectors,
                    Some(name.name),
                    Some(old.name.source_vectors),
                );
                compatible = false;
                break;
            } else if let Some(composite) = if kind == BindingKind::Object {
                self.types.object_composite(old.ty, ty)
            } else {
                self.types.composite(old.ty, ty)
            } {
                if Some(index) == composite_prior {
                    ty = composite;
                }
            } else if kind == BindingKind::Function && self.knr_keeps_prototype(old.ty, ty) {
                // The definition takes the prototype's types; see
                // `keep_prototype_parameters`.
                if Some(index) == composite_prior {
                    ty = old.ty;
                }
            } else if kind == BindingKind::Function && self.implicit_builtin(index, name, ty) {
                // The declaration's own type stands: it replaces the
                // builtin an earlier call declared implicitly.
            } else {
                if !self.worded_redeclaration(name, kind, ty, index) {
                    self.error(
                        SemanticErrorKind::IncompatibleDeclaration,
                        name.source_vectors,
                        Some(name.name),
                        Some(old.name.source_vectors),
                    );
                }
                compatible = false;
                break;
            }
        }
        let index = self.bindings.len();
        if convention_written && kind == BindingKind::Function {
            _ = self.written_conventions.insert(index);
        }
        let origin = if kind == BindingKind::Function && linkage == Linkage::External {
            self.redeclared_intrinsic(name, ty)
        } else {
            super::BindingOrigin::User
        };
        self.bindings.push(Binding {
            origin,
            name,
            ty,
            scope: self.scope,
            kind,
            linkage,
            duration,
            value,
        });
        // Retain the rejected occurrence without changing ordinary or linkage
        // lookup, except that a rejected block-scope declaration of a
        // multiversioned function still makes the function visible in its
        // block, over an object of an enclosing block that hid it, so its
        // uses report nothing more, as in Clang.
        if !compatible || version == Some(super::attributes::VersionBinding::Rejected) {
            if compatible
                && let Some(linked) = linked
                && self
                    .lookup(Namespace::Ordinary, name.name)
                    .is_some_and(|entry| entry.binding != linked && entry.scope != self.scope)
            {
                self.install(name, Namespace::Ordinary, linked);
            }
            return;
        }
        self.install(name, Namespace::Ordinary, index);
        if linkage != Linkage::None {
            _ = self.external.insert(identity, index);
        }
    }

    /// Whether a declaration of `name` with the incompatible type `ty`
    /// replaces binding `index`, the implicit declaration of a library
    /// builtin. Where that gave an undeclared call the builtin's type
    /// ([`Self::implicit_library_type`]), the type is the call's alone: a
    /// later declaration of another type replaces the builtin rather than
    /// conflicting with it, in GCC with `-Wbuiltin-declaration-mismatch`
    /// (`diagnose_mismatched_decls` discards a builtin that was never
    /// declared) and in Clang with `-Wincompatible-library-redeclaration`
    /// (`MergeFunctionDecl`), so `fputs ("x", p)` before `<stdio.h>`
    /// leaves the header's `FILE *` declaration valid where GCC's builtin
    /// takes a `void *`. Where Clang lacked `FILE` for the builtin's type
    /// and declared `int ()`, only a declaration of the builtin replaces
    /// it, as `<stdio.h>`'s `fprintf` does; any other conflicts. GCC's
    /// implicit declaration is always the builtin's, whether it took the
    /// builtin's type or `int ()`.
    /// C99: §7.1.4p2, p. 167; PDF p. 179; §6.7p4, p. 97; PDF p. 109.
    fn implicit_builtin(&mut self, index: usize, name: Identifier, ty: TypeId) -> bool {
        let old = self.bindings[index];
        if old.origin != super::BindingOrigin::ImplicitLibrary {
            return false;
        }
        self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
            || matches!(
                self.types.nodes[old.ty.index],
                TypeKind::Function {
                    prototype: true,
                    ..
                }
            )
            || self
                .declared_builtin_type(name)
                .is_some_and(|builtin| self.types.composite(builtin, ty).is_some())
    }

    /// The origin of a function declaration named `name` with type `ty`:
    /// a Microsoft compiler intrinsic stays one when the declaration's type
    /// is compatible with the intrinsic's, as in `cl` and Clang, whose
    /// headers declare the intrinsics they call (`<vadefs.h>` declares
    /// `__va_start`, `<intrin.h>` `__debugbreak`), and a declaration of
    /// another type is an error, as Clang's `conflicting types`; any other
    /// declaration names an ordinary function. `function_body` refuses a
    /// definition of an intrinsic.
    /// C99: §6.2.7 paragraph 2, p. 40; PDF p. 52 (compatible types).
    /// MSVC extension: Microsoft Learn, "Compiler intrinsics".
    fn redeclared_intrinsic(&mut self, name: Identifier, ty: TypeId) -> super::BindingOrigin {
        let descriptor =
            crate::builtins::lookup(self.context.string_cache.at(name.name)).filter(|descriptor| {
                descriptor.availability.naming == crate::builtins::NamingPolicy::Microsoft
                    && descriptor.syntax == crate::builtins::SyntaxForm::OrdinaryCall
                    && self.context.configuration.msvc_compatibility()
                    && descriptor.accepted(self.context.configuration)
            });
        let Some(descriptor) = descriptor else {
            return super::BindingOrigin::User;
        };
        let intrinsic = self.descriptor_type(descriptor);
        if self.types.composite(intrinsic, ty).is_some() {
            return super::BindingOrigin::Intrinsic(descriptor.id);
        }
        self.error(
            SemanticErrorKind::IncompatibleIntrinsicDeclaration,
            name.source_vectors,
            Some(name.name),
            None,
        );
        super::BindingOrigin::User
    }

    /// System V packs non-straddling fields at the bit cursor. Microsoft
    /// reserves entire units, sharing only consecutive fields of equal size;
    /// a zero-width field affects layout only after a nonzero bit-field.
    /// C99: implementation-defined bit-field
    /// allocation §6.7.2.1p10-16, pp. 102-103; PDF pp. 114-115.
    /// Whether a member of type `ty` has an atomic type, or is an array of
    /// one or a record that holds one ([`Tag::contains_atomic`]).
    /// C11: atomic types, §6.2.5 paragraph 27, p. 41; PDF p. 59.
    fn member_holds_atomic(&self, mut ty: TypeId) -> bool {
        while let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
            ty = element;
        }
        match self.types.nodes[ty.index] {
            | TypeKind::Atomic(_) => true,
            | TypeKind::Tag(nested) => self.types.tags[nested].contains_atomic.get(),
            | _ => false,
        }
    }

    pub(super) fn complete_record(&mut self, id: usize, members: &'tu [Member]) {
        let tag = self.types.tags[id];
        let mut output = ArenaVec::new_in(self.types.tu);
        let (mut bytes, mut alignment, mut bit_end) = (0_u64, 1_u64, 0_u64);
        let ms = tag
            .microsoft_layout
            .get()
            .unwrap_or(self.types.target.ms_bitfields);
        // GCC's Microsoft layout (`ms_struct`, MinGW) gives a union the
        // alignment of its nonzero bit-fields, and packing shrinks one to its
        // bits; Clang's ignores their alignment in a union. MSVC targets
        // follow `cl`, as Clang's Microsoft layout does.
        let gcc_rules = self.context.configuration.compiler_identity().rules() == RuleSet::Gcc;
        let gcc_ms = ms
            && gcc_rules
            && self.context.configuration.target() != crate::target::Target::WindowsMsvc;
        // TCC's own Microsoft layout (`struct_layout` in `tccgen.c`), which
        // `#pragma pack` treats differently from GCC's.
        let tcc_ms = ms && self.context.configuration.compiler_identity() == CompilerIdentity::Tcc;
        let mut ms_unit: Option<(u64, u64, u64)> = None; // size, byte start, used bits
        // The end of the furthest unit when a zero-width bit-field has taken
        // the data size back below it (Clang's `ms_struct` layout).
        let mut high_water = 0_u64;
        let mut tcc_run = TccRun::default();
        let mut required = u64::from(tag.alignment.get());
        let named = members.iter().filter(|m| m.initializable()).count();
        let mut too_large = false;
        // Microsoft record layout, on a Windows target or by `ms_struct`,
        // has no run-time form here, so such a record stays unmodeled and
        // is refused by name.
        if tag.variable_members.get() && (ms || self.types.target.ms_bitfields) {
            tag.unmodeled
                .set(tag.unmodeled.get().or(Some(UnmodeledType::VariableMembers)));
            tag.tainted.set(true);
        }
        let mut variable = (tag.variable_members.get() && !tag.tainted.get())
            .then(|| VariableLayout::new(self.types.tu, members.len()));
        for (index, &member) in members.iter().enumerate() {
            if let Some(variable) = &mut variable {
                variable.member_segments.push(variable.current);
            }
            let source = member
                .name
                .map_or(member.source_vectors, |n| n.source_vectors);
            // C99 §6.7.2.1p2-4: a rejected declarator has already been
            // diagnosed; completion preserves it without dependent errors.
            if member.invalid {
                tag.tainted.set(true);
                tag.unmodeled
                    .set(tag.unmodeled.get().or(self.types.unmodeled_type(member.ty)));
                output.push(member);
                continue;
            }
            // C99 permits a flexible array only as the last member of a
            // structure with another named member (§6.7.2.1p16). GCC also
            // accepts one in a union or as a structure's only member.
            let flexible = matches!(
                self.types.nodes[member.ty.index],
                TypeKind::Array(_, ArrayBound::Incomplete)
            ) && member.name.is_some()
                && (tag.kind == TagKind::Union || index + 1 == members.len());
            if flexible {
                tag.contains_flexible.set(true);
                let extension = if tag.kind == TagKind::Union {
                    Some("flexible array member in a union")
                } else if named < 2 {
                    Some("flexible array member in an otherwise empty structure")
                } else {
                    None
                };
                if let Some(spelling) = extension {
                    // GCC 14 refuses both forms, marked or not; Clang 23
                    // reports them only under `-pedantic`.
                    self.flexible_extension(spelling, source, Some(RuleSet::Clang));
                }
            }
            if self.member_holds_atomic(member.ty) {
                tag.contains_atomic.set(true);
            }
            // Nor may such a structure, or a union containing one, be a
            // structure member (§6.7.2.1p2); GCC accepts that too.
            if let TypeKind::Tag(nested) = self.types.nodes[member.ty.index]
                && self.types.tags[nested].contains_flexible.get()
            {
                if tag.kind == TagKind::Struct {
                    // Clang warns of it by default
                    // (`-Wgnu-variable-sized-type-not-at-end`), which its
                    // `__extension__` leaves reported; GCC's is a
                    // `-Wpedantic` report.
                    self.flexible_extension(
                        "structure with a flexible array member nested in a structure",
                        source,
                        Some(RuleSet::Gcc),
                    );
                } else {
                    tag.contains_flexible.set(true);
                }
            }
            let layout = if flexible {
                if let TypeKind::Array(element, _) = self.types.nodes[member.ty.index] {
                    self.types.layout(element).map(|l| Layout { size: 0, ..l })
                } else {
                    None
                }
            } else {
                self.types.layout(member.ty)
            };
            // GNU: from the first member of variable size on, a structure's
            // members are placed at run-time offsets.
            if let Some(variable) = &mut variable
                && (variable.current != 0 || layout.is_none())
                && (layout.is_some() || self.variable_size(member.ty))
            {
                let resolved = self.place_variable_member(
                    tag,
                    member,
                    layout,
                    variable,
                    &mut bytes,
                    &mut bit_end,
                    &mut alignment,
                );
                output.push(resolved);
                continue;
            }
            let Some(mut layout) = layout else {
                if !self.types.unanalyzed(member.ty) && !self.variably_modified(member.ty) {
                    self.error(
                        SemanticErrorKind::InvalidMember,
                        source,
                        member.name.map(|n| n.name),
                        None,
                    );
                }
                tag.tainted.set(true);
                tag.unmodeled
                    .set(tag.unmodeled.get().or(self.types.unmodeled_type(member.ty)));
                output.push(member);
                continue;
            };
            // GCC Common Attributes, packed/aligned: packing permits bit
            // allocation, but explicit member alignment still places the
            // field on that byte boundary. Clang's MSVC packed bit-fields
            // ignore member alignment; MinGW retains it.
            // <https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html>
            let packed = tag.packed.get() || member.packed;
            let declared_align = layout.align;
            // MinGW's Microsoft bit-field layout ignores typedef alignment,
            // but retains alignment written on the member. GCC Common Type
            // Attributes (aligned); C99 §6.7.2.1p10, p. 102; PDF p. 114.
            if member.width.is_some()
                && self.context.configuration.target() == crate::target::Target::WindowsGnu
            {
                layout.align = self
                    .types
                    .natural_alignment(member.ty)
                    .unwrap_or(1)
                    .max(u64::from(member.explicit_alignment));
            }
            let ignore_alignment = packed
                && member.width.is_some()
                && self.context.configuration.target() == crate::target::Target::WindowsMsvc;
            if packed {
                layout.align = if ignore_alignment {
                    1
                } else {
                    u64::from(
                        if self.context.configuration.target() == crate::target::Target::WindowsMsvc
                        {
                            member.ty.alignment.max(1)
                        } else {
                            member.explicit_alignment.max(1)
                        },
                    )
                };
            }
            // Microsoft x64 record placement retains the canonical boundary
            // when a typedef reduces alignment; explicit packing may lower it.
            // C99 §6.7.2.1p12: member alignment is implementation-defined.
            if ms && !packed {
                layout.align = layout
                    .align
                    .max(self.types.natural_alignment(member.ty).unwrap_or(1));
            }
            // GCC/Clang pack caps placement after attribute alignment. System V
            // zero-width fields keep their natural boundary. MSVC ordinary
            // members may explicitly raise it; value bit-fields may not.
            // C99: §6.7.2.1p10-12, pp. 102-103; PDF pp. 114-115.
            // <https://gcc.gnu.org/onlinedocs/gcc/Structure-Layout-Pragmas.html>
            let pack = tag.max_member_alignment.get();
            if pack != 0 && (ms || member.width != Some(0)) {
                layout.align = layout.align.min(u64::from(pack));
                if packed
                    && member.width.is_some_and(|width| width != 0)
                    && let Some(align) = self.pack_over_packed(member, ms, declared_align, pack)
                {
                    layout.align = align;
                }
            }
            // MSVC: the alignment a member's `_Alignas`, typedef or nested
            // record requires survives `#pragma pack`, and raises the
            // alignment of every record containing it.
            if self.context.configuration.target() == crate::target::Target::WindowsMsvc
                && member.width.is_none()
            {
                let member_required = self.ms_required_alignment(member);
                required = required.max(member_required);
                if pack != 0 {
                    layout.align = layout.align.max(member_required);
                }
            }
            // An `aligned` bit-field's alignment survives `#pragma pack` too,
            // though not in a packed record, when it starts a unit, without
            // becoming the record's required alignment (Clang's
            // `MicrosoftRecordLayoutBuilder::getAdjustedElementInfo`; one that
            // continues the unit leaves before it; `cl` has no such
            // attribute).
            let msvc_bit_field_required = (self.context.configuration.target()
                == crate::target::Target::WindowsMsvc
                && member.width.is_some_and(|width| width != 0)
                && member.explicit_alignment != 0
                && !packed)
                .then(|| u64::from(member.explicit_alignment));
            // TCC's Microsoft layout ignores `packed`: the pack caps the
            // declared alignment, and under it an `aligned` request replaces
            // it, as TCC lets one lower it (without a pack bcc keeps the
            // declared alignment as the floor).
            let explicit = u64::from(member.explicit_alignment);
            let tcc_class = TccClass {
                boolean: matches!(
                    self.types.nodes[member.ty.index],
                    TypeKind::Scalar(Scalar::Bool)
                ),
                size:    layout.size,
            };
            if tcc_ms {
                layout.align = if pack == 0 {
                    declared_align.max(explicit)
                } else if explicit != 0 {
                    explicit
                } else {
                    declared_align.min(u64::from(pack))
                };
            }
            // The System V ABI ignores unnamed bit-fields when aligning a
            // structure or union; in a union one still occupies its bytes.
            // TCC's Microsoft layout aligns the record by every member but a
            // zero-width bit-field whose class differs from the last's.
            let unnamed_bit_field = member.name.is_none() && member.width.is_some();
            let aligns = match member.width {
                | None => true,
                | Some(width) if tcc_ms =>
                    tag.kind == TagKind::Union || width != 0 || tcc_run.class == Some(tcc_class),
                | Some(width) if ms && tag.kind == TagKind::Union => gcc_ms && width != 0,
                | Some(_) => !unnamed_bit_field,
            };
            if aligns {
                alignment = alignment.max(layout.align);
            }
            // TCC lays a bit-field as wide as its type out as an ordinary
            // member, unless a pack or `packed` applies (`struct_decl` in
            // `tccgen.c`).
            let tcc_ordinary = tcc_ms
                && pack == 0
                && !packed
                && member
                    .width
                    .is_some_and(|width| u64::from(width) == layout.size.saturating_mul(8));
            let mut resolved = member;
            resolved.placed_alignment = u32::try_from(layout.align).unwrap_or(u32::MAX);
            if pack != 0 {
                resolved.ty = resolved
                    .ty
                    .with_alignment(u32::try_from(layout.align).unwrap_or(0));
            }
            if ignore_alignment {
                resolved.ty = resolved.ty.with_alignment(1);
            }
            if tag.kind == TagKind::Union {
                let follows_bit_field = ms_unit.is_some();
                ms_unit = match member.width {
                    | Some(width) if ms && width != 0 => Some((layout.size, 0, u64::from(width))),
                    | _ => None,
                };
                bytes = bytes.max(match member.width {
                    // TCC's Microsoft layout: every member, a zero-width
                    // bit-field too, reserves its type's bytes.
                    | _ if tcc_ms => layout.size,
                    // MSVC: a zero-width bit-field after a nonzero one still
                    // reserves its declared type's bytes (`cl.exe`, Clang's
                    // Microsoft layout); C99 §6.7.2.1p11 is about structures.
                    | Some(0)
                        if ms
                            && follows_bit_field
                            && self.context.configuration.target()
                                == crate::target::Target::WindowsMsvc =>
                        layout.size,
                    | Some(0) if ms => 0,
                    | Some(width) if gcc_ms && (packed || pack != 0) =>
                        u64::from(width).div_ceil(8),
                    | Some(_) if ms => layout.size,
                    // GCC and Clang union bit-fields occupy their bits in
                    // whole bytes (GCC's `place_union_field`); the union's
                    // alignment rounds the size up, which a typedef that
                    // lowers the declared type's alignment shows. Microsoft
                    // allocation still reserves the declared unit (above).
                    | Some(width) => u64::from(width).div_ceil(8),
                    | None => layout.size,
                });
            } else if let Some(width) = member.width.filter(|_| !tcc_ordinary) {
                if tcc_ms {
                    let width = u64::from(width);
                    let (start, used) =
                        Self::tcc_ms_bit_field(tcc_run, tcc_class, width, layout, &mut bytes);
                    resolved.offset = start + used / 8;
                    resolved.bit_offset = u32::try_from(used % 8).unwrap_or(0);
                    tcc_run = TccRun {
                        class: Some(tcc_class),
                        width,
                        start,
                        used: used + width,
                    };
                } else if ms {
                    // Microsoft ABI: a bit-field shares its predecessor's
                    // allocation unit only when the declared types have the
                    // same size and the unit has room.
                    let bits = layout.size * 8;
                    if width == 0 {
                        let (record, offset) = self.ms_zero_width_place(
                            member,
                            layout,
                            ms_unit.take(),
                            (packed, pack),
                            bytes,
                        );
                        alignment = alignment.max(record);
                        high_water = high_water.max(bytes);
                        bytes = offset;
                        resolved.offset = offset;
                    } else {
                        let shares = ms_unit.is_some_and(|(size, _, used)| {
                            size == layout.size && used + u64::from(width) <= bits
                        });
                        if !shares && let Some(member_required) = msvc_bit_field_required {
                            layout.align = layout.align.max(member_required);
                        }
                        alignment = alignment.max(layout.align);
                        let unit = match ms_unit {
                            | Some((size, start, used))
                                if size == layout.size && used + u64::from(width) <= bits =>
                                (size, start, used),
                            | _ => {
                                let start = align_up(bytes, layout.align).unwrap_or(bytes);
                                bytes = start.saturating_add(layout.size);
                                (layout.size, start, 0)
                            },
                        };
                        resolved.offset = unit.1 + unit.2 / 8;
                        resolved.bit_offset = u32::try_from(unit.2 % 8).unwrap_or(0);
                        ms_unit = Some((unit.0, unit.1, unit.2 + u64::from(width)));
                    }
                } else {
                    // C99 §6.7.2.1p10: checked non-straddling allocation;
                    // §5.2.4.1: reject layouts beyond our representable cursor.
                    let placed = (|| {
                        let bits = layout.size.checked_mul(8)?;
                        let width = u64::from(width);
                        // Clang's System V layout: without `#pragma pack`,
                        // a field that would straddle a unit of its
                        // alignment starts the next one; otherwise an
                        // `aligned` request the pack does not cap aligns it.
                        // GCC's, which TCC follows, aligns a larger request
                        // to the pack instead, so such a field still starts
                        // a new byte under `pack(1)`.
                        // A packed field's own alignment is one bit.
                        let explicit = u64::from(member.explicit_alignment);
                        let requested = if pack != 0 && gcc_rules {
                            explicit.min(u64::from(pack))
                        } else {
                            explicit
                        };
                        let field_align = if packed && pack == 0 {
                            explicit.checked_mul(8)?.max(1)
                        } else {
                            layout.align.checked_mul(8)?
                        };
                        let start = if width == 0 {
                            align_up(bit_end, bits.max(explicit.checked_mul(8)?))?
                        } else if pack == 0 && bit_end.checked_rem(field_align)? + width > bits {
                            align_up(bit_end, field_align)?
                        } else if requested != 0 && (pack == 0 || requested <= u64::from(pack)) {
                            align_up(bit_end, requested.checked_mul(8)?)?
                        } else {
                            bit_end
                        };
                        Some((start, start.checked_add(width)?))
                    })();
                    let Some((start, end)) = placed else {
                        if !too_large {
                            self.error(
                                SemanticErrorKind::ObjectTooLarge,
                                source,
                                member.name.map(|n| n.name),
                                None,
                            );
                        }
                        too_large = true;
                        tag.tainted.set(true);
                        output.push(member);
                        continue;
                    };
                    resolved.offset = start / 8;
                    resolved.bit_offset = u32::try_from(start % 8).unwrap_or(0);
                    bit_end = end;
                    bytes = bytes.max(bit_end.div_ceil(8));
                }
            } else {
                ms_unit = None;
                let placed = align_up(bytes, layout.align).and_then(|offset| {
                    offset
                        .checked_add(layout.size)
                        .filter(|&end| end <= i64::MAX.unsigned_abs())
                        .map(|end| (offset, end))
                });
                let Some((offset, end)) = placed else {
                    // The record keeps the member but has no layout.
                    if !too_large {
                        self.error(
                            SemanticErrorKind::ObjectTooLarge,
                            source,
                            member.name.map(|n| n.name),
                            None,
                        );
                    }
                    too_large = true;
                    tag.tainted.set(true);
                    output.push(member);
                    continue;
                };
                resolved.offset = offset;
                bytes = end;
                bit_end = bytes.saturating_mul(8);
                tcc_run = TccRun {
                    start: offset,
                    ..TccRun::default()
                };
            }
            output.push(resolved);
        }
        _ = self.defining.remove(&id);
        tag.members.set(output.leak());
        let mut fields = ArenaVec::new_in(self.types.tu);
        for (index, member) in tag.members.get().iter().enumerate() {
            if let Some(name) = member.name {
                fields.push(Field {
                    name,
                    path: self.types.tu.alloc(FieldPath::new(index, None)),
                    ty: member
                        .ty
                        .with_alignment(if tag.max_member_alignment.get() != 0 {
                            member.ty.alignment
                        } else if tag.packed.get() || member.packed {
                            // Packing lowers expression alignment even when
                            // Microsoft placement preserves typedef alignment.
                            // C99 §6.7.2.1p12: implementation-defined
                            // alignment.
                            member.explicit_alignment.max(1)
                        } else {
                            member.ty.alignment
                        }),
                    qualifiers: TypeQualifiers::empty(),
                    offset: member.offset,
                    bit_offset: member.bit_offset,
                    width: member.width,
                });
            } else if member.anonymous
                && let TypeKind::Tag(inner) = self.types.nodes[member.ty.index]
            {
                for field in self.types.tags[inner].fields.get() {
                    self.inherit_field_noreturn(inner, id, field.name.name);
                    if let Some(&written) = self
                        .function_extensions
                        .written_fields
                        .get(&(inner, field.name.name))
                    {
                        _ = self
                            .function_extensions
                            .written_fields
                            .insert((id, field.name.name), written);
                    }
                    fields.push(Field {
                        path: self.types.tu.alloc(FieldPath::new(index, Some(field.path))),
                        qualifiers: field.qualifiers | member.ty.qualifiers,
                        offset: member.offset.saturating_add(field.offset),
                        ..*field
                    });
                }
            }
        }
        tag.fields.set(fields.leak());
        for (index, field) in tag.fields.get().iter().enumerate() {
            _ = self.member_indices.insert((id, field.name.name), index);
        }
        tag.complete.set(true);
        self.storage_order_punning(id, members);
        if self.context.configuration.hardbool() {
            for &member in members {
                self.hardbool_bit_field(member, member.source_vectors);
            }
        }
        // A record whose definition asks for an alignment (`aligned`,
        // `__declspec(align)`) requires its whole alignment of a record that
        // contains it, even a request below what its members need: Clang's
        // `MicrosoftRecordLayoutBuilder::getAdjustedElementInfo` takes the
        // type's alignment when `ASTContext::isAlignmentRequired` says it
        // carries one, as `cl` does.
        // C11: §6.7.5 paragraph 6, p. 127; PDF p. 145; MSVC extension.
        if tag.alignment.get() != 0 {
            required = required.max(alignment.max(u64::from(tag.alignment.get())));
        }
        tag.required_alignment
            .set(u32::try_from(required).unwrap_or(u32::MAX));
        // TCC's Microsoft layout rounds the size of a record whose members
        // an `aligned` request raises past `#pragma pack` only to the pack,
        // or to the record's own `aligned`, though the record keeps their
        // alignment. An array of it then has elements its alignment does
        // not hold, as in TCC.
        let pack = u64::from(tag.max_member_alignment.get());
        let size_alignment = if tcc_ms && pack != 0 && pack < alignment {
            pack.max(u64::from(tag.alignment.get()))
        } else {
            alignment.max(u64::from(tag.alignment.get()))
        };
        alignment = alignment.max(u64::from(tag.alignment.get()));
        if let Some(variable) = variable
            && !tag.tainted.get()
            && (variable.current != 0 || !variable.segments.is_empty())
        {
            tag.variable.set(Some(self.types.tu.alloc(VariableRecord {
                align:           alignment,
                segments:        variable.segments.leak(),
                member_segments: variable.member_segments.leak(),
                end:             bytes,
            })));
        } else if !tag.tainted.get() {
            tag.layout.set(
                align_up(bytes.max(high_water), size_alignment).map(|size| Layout {
                    size,
                    align: alignment,
                }),
            );
        }
        if let Some(source) = self.transparent_unions.remove(&id) {
            let ty = self.types.intern(TypeKind::Tag(id));
            self.make_transparent_union(ty, source);
        }
        // A C23 redefinition is compared once laid out.
        if let Some((previous, source, earlier)) = self.tag_redefinitions.remove(&id) {
            if self.types.same_definition(previous, id) {
                // The specifier that defined it again names the first type,
                // so its declarators declare that type.
                let (again, first) = (
                    self.types.intern(TypeKind::Tag(id)),
                    self.types.intern(TypeKind::Tag(previous)),
                );
                if let Some(value) = self
                    .values
                    .iter_mut()
                    .rev()
                    .find(|value| value.index == again.index)
                {
                    value.index = first.index;
                }
            } else {
                // A member whose own definition was refused has said so.
                let refused = |mut ty: TypeId| loop {
                    match self.types.nodes[ty.index] {
                        | TypeKind::Pointer(next)
                        | TypeKind::Array(next, _)
                        | TypeKind::Atomic(next) => ty = next,
                        | TypeKind::Tag(inner) => break self.types.tags[inner].tainted.get(),
                        | _ => break false,
                    }
                };
                if !tag.members.get().iter().any(|member| refused(member.ty)) {
                    self.error(
                        SemanticErrorKind::TagRedefinition,
                        source,
                        tag.name,
                        Some(earlier),
                    );
                }
                tag.tainted.set(true);
            }
        }
    }

    /// Places `member` of the record `tag` at a run-time offset, GCC's
    /// `place_field` with a variable offset: `bytes` and `bit_end` are the
    /// cursor within the current segment, whose base is known to be aligned
    /// to `variable.known`. A member of variable size starts a segment of
    /// its own, rounded up to its alignment, and the next segment starts at
    /// its end. A member of constant size that needs more alignment than
    /// the base is known to have starts a segment rounded up at run time;
    /// any other is placed after the cursor as at a constant offset, except
    /// that a bit-field takes the next bits, whatever unit they straddle, as
    /// GCC checks the straddle only at a constant offset; one with explicit
    /// alignment is still rounded up to it, at run time if need be. In a
    /// union every member starts at 0, and those of variable size join the
    /// size.
    /// GNU extension: GCC manual, "Variable Length"; GCC's `stor-layout.cc`.
    /// C99: §6.7.2.1 paragraphs 10-15, pp. 102-103; PDF pp. 114-115.
    #[expect(
        clippy::too_many_arguments,
        reason = "The completion loop's cursor, shared with constant placement."
    )]
    fn place_variable_member(
        &self,
        tag: &Tag<'tu>,
        member: Member,
        layout: Option<Layout>,
        variable: &mut VariableLayout<'tu>,
        bytes: &mut u64,
        bit_end: &mut u64,
        alignment: &mut u64,
    ) -> Member {
        let mut resolved = member;
        let natural = layout
            .map(|layout| layout.align)
            .or_else(|| self.types.alignment(member.ty))
            .unwrap_or(1);
        let packed = tag.packed.get() || member.packed;
        let pack = u64::from(tag.max_member_alignment.get());
        let explicit = u64::from(member.explicit_alignment);
        // Neither packing nor `#pragma pack` moves a zero-width bit-field
        // off its declared type's alignment (a typedef's included) or its
        // own `aligned` (GCC's `layout_decl`). A nonzero bit-field aligns
        // the record to its declared type and its `aligned`, capped by
        // `#pragma pack`, which takes precedence over packing, or else by
        // packing to its `aligned` alone (`update_alignment_for_field`).
        let mut align = match (member.width, layout) {
            | (Some(0), Some(layout)) => layout.align.max(explicit),
            | (Some(_), Some(_)) if pack != 0 => natural.max(explicit),
            | _ if packed => explicit.max(1),
            | _ => natural,
        };
        if pack != 0 && member.width != Some(0) {
            align = align.min(pack);
        }
        resolved.placed_alignment = u32::try_from(align).unwrap_or(u32::MAX);
        if pack != 0 {
            resolved.ty = resolved
                .ty
                .with_alignment(u32::try_from(align).unwrap_or(0));
        }
        let unnamed_bit_field = member.name.is_none() && member.width.is_some();
        if !unnamed_bit_field {
            *alignment = (*alignment).max(align);
        }
        resolved.offset = 0;
        resolved.bit_offset = 0;
        if tag.kind == TagKind::Union {
            match layout {
                | Some(layout) =>
                    *bytes = (*bytes).max(match member.width {
                        | Some(width) if unnamed_bit_field || packed || pack != 0 =>
                            u64::from(width).div_ceil(8),
                        | _ => layout.size,
                    }),
                | None => variable.segments.push(Segment {
                    base:  SegmentBase::After {
                        previous: 0,
                        ty:       member.ty,
                    },
                    known: align,
                }),
            }
            return resolved;
        }
        let Some(layout) = layout else {
            let before = if align <= variable.known {
                SegmentBase::Aligned {
                    previous: variable.current,
                    before:   align_up(*bytes, align).unwrap_or(*bytes),
                    align:    1,
                }
            } else {
                SegmentBase::Aligned {
                    previous: variable.current,
                    before: *bytes,
                    align,
                }
            };
            let start = variable.push(before, align);
            if let Some(segment) = variable.member_segments.last_mut() {
                *segment = start;
            }
            // Its end is aligned only as far as both its start and its size
            // are: an `aligned` member's size is not rounded to its alignment,
            // so the next member is aligned at run time by its own (GCC's
            // `place_field` rounds a variable offset up to `desired_align`).
            let known = align.min(self.types.size_multiple(member.ty));
            _ = variable.push(
                SegmentBase::After {
                    previous: start,
                    ty:       member.ty,
                },
                known,
            );
            *bytes = 0;
            *bit_end = 0;
            return resolved;
        };
        if let Some(width) = member.width
            && width != 0
        {
            // Its own `aligned`, capped by `#pragma pack` but not by
            // packing, rounds its start up: within the segment when the
            // base is known to be so aligned, and otherwise at run time
            // (`place_field`).
            let desired = if pack == 0 {
                explicit
            } else {
                explicit.min(pack)
            };
            if desired > variable.known {
                let base = SegmentBase::Aligned {
                    previous: variable.current,
                    before:   (*bit_end).div_ceil(8),
                    align:    desired,
                };
                _ = variable.push(base, desired);
                if let Some(segment) = variable.member_segments.last_mut() {
                    *segment = variable.current;
                }
                *bytes = 0;
                *bit_end = 0;
            } else if desired != 0 {
                *bit_end = align_up(*bit_end, desired.saturating_mul(8)).unwrap_or(*bit_end);
            }
            resolved.offset = *bit_end / 8;
            resolved.bit_offset = u32::try_from(*bit_end % 8).unwrap_or(0);
            *bit_end += u64::from(width);
            *bytes = (*bytes).max((*bit_end).div_ceil(8));
            return resolved;
        }
        if align > variable.known {
            let base = SegmentBase::Aligned {
                previous: variable.current,
                before: *bytes,
                align,
            };
            _ = variable.push(base, align);
            if let Some(segment) = variable.member_segments.last_mut() {
                *segment = variable.current;
            }
            *bytes = 0;
        }
        let offset = align_up(*bytes, align).unwrap_or(*bytes);
        resolved.offset = offset;
        *bytes = if member.width.is_some() {
            offset
        } else {
            offset.saturating_add(layout.size)
        };
        *bit_end = (*bytes).saturating_mul(8);
        resolved
    }

    /// Places a bit-field of `width` bits and class `class` in TCC's
    /// Microsoft layout after `run`, and returns its run's byte start and
    /// the bits used before it there. A bit-field starts a run when it would
    /// overflow its type's bits, or when it is nonzero exactly when its
    /// class differs from the last bit-field's: a nonzero one of another
    /// class, or a zero-width one of the same. A run starts at the cursor
    /// `bytes` aligned to the field's, and reserves the field type's bytes
    /// unless both it and the last bit-field are zero-width, so that a
    /// zero-width field after a nonzero one of its class reserves a unit of
    /// its own. A bit-field that starts no run stays at the last member's
    /// offset: after an ordinary member, a zero-width bit-field and then a
    /// nonzero one of its class overlap that member, as in TCC.
    /// TCC: `struct_layout` in `tccgen.c`.
    /// C99: implementation-defined allocation, §6.7.2.1 paragraphs 10-11,
    /// p. 102; PDF p. 114.
    fn tcc_ms_bit_field(
        run: TccRun,
        class: TccClass,
        width: u64,
        layout: Layout,
        bytes: &mut u64,
    ) -> (u64, u64) {
        let changed = run.class != Some(class);
        if run.used + width <= layout.size.saturating_mul(8) && (width > 0) != changed {
            return (run.start, run.used);
        }
        let start = align_up(*bytes, layout.align).unwrap_or(*bytes);
        *bytes = if width != 0 || run.width != 0 {
            start.saturating_add(layout.size)
        } else {
            start
        };
        (start, 0)
    }

    /// Records the bit-field layout `ms_struct` or `gcc_struct` asks of a
    /// record not yet complete, at its definition or at another occurrence
    /// of its tag. GCC reads the attribute only on the definition; Clang's
    /// record inherits one from every earlier declaration, even a reference
    /// such as `struct __attribute__((ms_struct)) S *p`.
    /// GNU extension: GCC manual, "x86 Type Attributes", `ms_struct`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Type-Attributes.html>
    fn record_layout(
        &mut self,
        tag: usize,
        attributes: Option<&'tu super::SpecifierExtension<'tu>>,
        definition: bool,
    ) {
        let record = self.types.tags[tag];
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        if record.complete.get() || !(definition || clang) {
            return;
        }
        let earlier = if clang {
            record.microsoft_layout.get()
        } else {
            None
        };
        record
            .microsoft_layout
            .set(self.record_layout_request(attributes, earlier));
    }

    /// The alignment a non-bit-field member requires in Microsoft layout:
    /// its own `_Alignas` or `aligned`, a typedef's alignment, and what a
    /// record (or array of records) of its type requires.
    /// C11: §6.7.5 paragraph 6, p. 127; PDF p. 145; MSVC extension.
    fn ms_required_alignment(&self, member: Member) -> u64 {
        let mut ty = member.ty;
        while let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
            ty = element;
        }
        let nested = match self.types.nodes[ty.index] {
            | TypeKind::Tag(id) => self.types.tags[id].required_alignment.get(),
            | _ => 0,
        };
        u64::from(
            member
                .explicit_alignment
                .max(member.ty.alignment)
                .max(nested),
        )
    }

    /// The alignment of a packed bit-field under `#pragma pack(pack)`,
    /// already capped there, in Clang's System V layout and its `ms_struct`
    /// layout outside MSVC targets (both `ItaniumRecordLayoutBuilder`):
    /// `#pragma pack` overrides `packed` on a bit-field, which keeps its
    /// pack-capped declared alignment, `aligned` included; the member's own
    /// `aligned` has replaced its type's alignment by then, and Clang starts
    /// from the type's (`UnpackedFieldAlign`). GCC 14 keeps `packed` under
    /// `ms_struct`, and so does Clang's Microsoft layout (`None`).
    /// C99: implementation-defined allocation, §6.7.2.1 paragraph 10, p. 102;
    /// PDF p. 114. <https://gcc.gnu.org/onlinedocs/gcc/Structure-Layout-Pragmas.html>
    fn pack_over_packed(
        &self,
        member: Member,
        ms: bool,
        declared_align: u64,
        pack: u32,
    ) -> Option<u64> {
        let itanium_ms = self.context.configuration.compiler_identity().rules() != RuleSet::Gcc
            && self.context.configuration.target() != crate::target::Target::WindowsMsvc;
        if ms && !itanium_ms {
            return None;
        }
        let unpacked = if member.explicit_alignment == 0 {
            declared_align
        } else {
            self.types.natural_alignment(member.ty).unwrap_or(1)
        };
        Some(
            unpacked
                .max(u64::from(member.explicit_alignment))
                .min(u64::from(pack)),
        )
    }

    /// The record alignment a Microsoft-layout zero-width bit-field gives
    /// and its offset, which is the data size after it, given the unit
    /// `open` before it (size, byte start, used bits), the packing
    /// (`packed`, the `#pragma pack` cap) and the data size `bytes`.
    /// Clang's `ms_struct` layout outside Windows
    /// (`ItaniumRecordLayoutBuilder::LayoutBitField`) keeps a unit of the same
    /// size open for the field, aligns it from the bit the unit reached,
    /// which packing may have misaligned, and makes that the data size, so a
    /// later member may take the unit's unused bytes; otherwise the unit is
    /// closed, `bytes` is already its end, and the next field starts a new
    /// unit at or past it.
    /// C99: §6.7.2.1 paragraph 11, p. 102; PDF p. 114 (the unit ends);
    /// implementation-defined allocation, §6.7.2.1p10.
    fn ms_zero_width_place(
        &self,
        member: Member,
        layout: Layout,
        open: Option<(u64, u64, u64)>,
        (packed, pack): (bool, u32),
        bytes: u64,
    ) -> (u64, u64) {
        let (record, placement) =
            self.ms_zero_width_boundary(member, layout.align, open.is_some(), packed, pack);
        let clang_rules = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        if let Some((size, start, used)) = open
            && size == layout.size
            && clang_rules
            && !self.types.target.ms_bitfields
        {
            let placement = placement.max(1);
            let at = start
                .saturating_mul(8)
                .saturating_add(used)
                .div_ceil(placement.saturating_mul(8))
                .saturating_mul(placement);
            return (record, at);
        }
        (record, align_up(bytes, placement).unwrap_or(bytes))
    }

    /// The record alignment and placement boundary of a Microsoft-layout
    /// zero-width bit-field in a structure. One that follows a nonzero
    /// bit-field ends that bit-field's unit; the caller's cursor is already
    /// at the unit's end, and the next member starts at or past this boundary.
    /// Otherwise it affects layout only when it carries an explicit
    /// alignment, and not on MSVC targets.
    ///
    /// MSVC (Clang's Microsoft layout, which `cl.exe` agrees with): the
    /// declared type's adjusted alignment, already capped by `#pragma pack`.
    /// MinGW GCC: the declared type's natural alignment, capped by `#pragma
    /// pack`, aligns the record even when it is packed; packing removes only
    /// the padding before the next unit. Clang's MinGW layout ignores the
    /// pack cap here and lays such packed records out with overlapping
    /// fields, so GCC, the platform's compiler, is followed.
    /// `ms_struct` on other targets: under Clang's rules the declared
    /// type's size, or the explicit alignment of a field that ends no unit,
    /// aligns both even in a packed record and past `#pragma pack`, which
    /// caps only nonzero widths. GCC 14 places the next field at the
    /// explicit alignment of a field that ends no unit, capped by `#pragma
    /// pack`, without aligning the record.
    /// C99: §6.7.2.1 paragraph 11, p. 102; PDF p. 114 (the unit ends);
    /// implementation-defined allocation, §6.7.2.1p10.
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Variable-Attributes.html>
    fn ms_zero_width_boundary(
        &self,
        member: Member,
        align: u64,
        closes_unit: bool,
        packed: bool,
        pack: u32,
    ) -> (u64, u64) {
        let explicit = u64::from(member.explicit_alignment);
        let msvc = self.context.configuration.target() == crate::target::Target::WindowsMsvc;
        if !closes_unit && (msvc || explicit == 0) {
            return (1, 1);
        }
        if msvc {
            let boundary = if pack == 0 {
                align.max(explicit)
            } else {
                align
            };
            return (boundary, boundary);
        }
        let natural = self
            .types
            .natural_alignment(member.ty)
            .unwrap_or(1)
            .max(explicit);
        if !self.types.target.ms_bitfields {
            match self.context.configuration.compiler_identity().rules() {
                | RuleSet::Clang => {
                    let boundary = if closes_unit { natural } else { explicit };
                    return (boundary, boundary);
                },
                | RuleSet::Gcc if !closes_unit => {
                    let placement = if pack == 0 {
                        explicit
                    } else {
                        explicit.min(u64::from(pack))
                    };
                    return (1, placement);
                },
                | RuleSet::Gcc => {},
            }
        }
        if !closes_unit {
            let boundary = align.max(explicit);
            return (boundary, boundary);
        }
        let record = if pack == 0 {
            natural
        } else {
            natural.min(u64::from(pack))
        };
        let placement = if packed {
            explicit.clamp(1, record)
        } else {
            record
        };
        (record, placement)
    }

    /// Specifier extensions whose meaning this phase does not model: MSVC
    /// pointer modifiers and unmodeled layout attributes. Other attributes,
    /// `__extension__`, thread storage (a duration, not a type), `constexpr`
    /// (see [`Self::constexpr_storage`]), x86-64 calling conventions and
    /// `__forceinline` leave the declared type unchanged.
    /// C99: §4 paragraph 6, p. 7; PDF p. 19.
    pub(super) fn unmodeled_extension(
        &self,
        chain: Option<&'tu super::SpecifierExtension<'tu>>,
    ) -> bool {
        self.unmodeled_extension_reason(chain).is_some()
    }

    pub(super) fn unmodeled_extension_reason(
        &self,
        mut chain: Option<&'tu super::SpecifierExtension<'tu>>,
    ) -> Option<UnmodeledType> {
        use super::SpecifierExtensionKind as K;
        while let Some(item) = chain {
            match item.kind {
                // `__forceinline` is `inline` plus `always_inline`, which
                // the function's entity attributes model.
                | K::MsModifier(keyword)
                    if !calling_convention(keyword)
                        && keyword
                            != super::super::preprocessing::KeywordTokenType::Forceinline =>
                    return Some(UnmodeledType::PointerModifier),
                | K::Attributes(attribute)
                    if !attribute.recovered && self.layout_attribute(attribute) =>
                    return Some(UnmodeledType::ExtendedVector),
                | _ => {},
            }
            chain = item.next;
        }
        None
    }

    /// Records the object just bound as `constexpr`, which requires an
    /// initializer, or as a redeclaration of a named constant, which keeps
    /// its value.
    /// C23 (N3220): §6.7.2 paragraphs 5 and 16, pp. 99-100; PDF
    /// pp. 112-113.
    fn constexpr_binding(
        &mut self,
        name: Identifier,
        constexpr: bool,
        initialized: bool,
        prior: Option<usize>,
        errors_before: usize,
    ) {
        let index = self.bindings.len() - 1;
        // C23 §6.7.1p12 leaves an underspecified redeclaration in the same
        // scope implementation-defined; GCC rejects it.
        if constexpr
            && let Some(prior) = prior
            && self.bindings[prior].scope == self.scope
            && self.context.configuration.compiler_identity().rules() == RuleSet::Gcc
        {
            self.error(
                SemanticErrorKind::InvalidConstexpr(super::errors::ConstexprFault::Redeclared),
                name.source_vectors,
                Some(name.name),
                Some(self.bindings[prior].name.source_vectors),
            );
        }
        if constexpr {
            if initialized {
                _ = self.constexpr_objects.insert(index, errors_before);
            } else {
                self.error(
                    SemanticErrorKind::InvalidConstexpr(
                        super::errors::ConstexprFault::MissingInitializer,
                    ),
                    name.source_vectors,
                    Some(name.name),
                    None,
                );
            }
        } else if let Some(prior) = prior
            && let Some(&initializer) = self.named_objects.get(&prior)
            && self.bindings[index].linkage != Linkage::None
            && self
                .lookup(Namespace::Ordinary, name.name)
                .is_some_and(|entry| entry.binding == index)
        {
            _ = self.named_objects.insert(index, initializer);
        }
    }

    /// Whether the specifiers include `constexpr`, which makes the object a
    /// named constant: implicitly `const`, with internal linkage at file
    /// scope, its value fixed by its constant initializer.
    /// C23 (N3220): §6.7.2 paragraphs 16-17, p. 100; PDF p. 113.
    pub(super) fn constexpr_storage(mut chain: Option<&super::SpecifierExtension<'tu>>) -> bool {
        while let Some(item) = chain {
            if item.kind == SpecifierExtensionKind::Constexpr {
                return true;
            }
            chain = item.next;
        }
        false
    }

    /// Whether the specifiers give thread storage duration: the thread
    /// storage-class specifier, or the `thread` attribute that MSVC
    /// `__declspec(thread)` is. On MinGW `__declspec(a)` is a macro for
    /// `__attribute__((a))`, so the attribute has GNU syntax there; no GNU
    /// attribute is called `thread`, so either syntax counts. The attribute
    /// is not subject to the parser's storage-class combination checks; the
    /// constraints on functions, parameters and block scope apply to it here.
    /// C11: §6.7.1 paragraph 1, p. 109; PDF p. 127.
    /// MSVC extension: Microsoft Learn, "thread".
    /// <https://learn.microsoft.com/en-us/cpp/cpp/thread>
    pub(super) fn thread_storage(
        &self,
        mut chain: Option<&super::SpecifierExtension<'tu>>,
    ) -> bool {
        while let Some(item) = chain {
            match item.kind {
                | SpecifierExtensionKind::ThreadLocal(_) => return true,
                | SpecifierExtensionKind::Attributes(attribute)
                    if attribute.syntax != super::AttributeSyntax::Standard
                        && super::attributes::known_names(attribute, self.context)
                            .any(|(_, name)| name == "thread") =>
                    return true,
                | _ => {},
            }
            chain = item.next;
        }
        false
    }

    /// GNU, standard-syntax vendor and MSVC attributes that change size,
    /// alignment or representation that this analyzer still cannot model.
    /// Names inside arguments never determine attribute semantics.
    /// GNU extension: GCC manual, "Attribute Syntax".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Attribute-Syntax.html>
    /// MSVC extension: Microsoft Learn, "declspec".
    /// <https://learn.microsoft.com/en-us/cpp/cpp/declspec>
    pub(super) fn layout_attribute(&self, attribute: &super::AttributeSpecifier<'tu>) -> bool {
        attribute.recovered
            || super::attributes::known_names(attribute, self.context)
                .any(|(_, name)| name == "ext_vector_type")
    }

    /// Discover core type names inside opaque later-standard operands.
    /// C99: §6.7.6, p. 122; PDF p. 134; extensions remain unanalyzed.
    pub(super) fn syntax_operand(&mut self, operand: super::SyntaxOperand<'tu>) {
        match operand {
            | super::SyntaxOperand::Expression(expression) =>
                self.work.push(Work::Expression(expression)),
            | super::SyntaxOperand::Type(name) => {
                self.work.push(Work::DiscardType);
                self.work.push(Work::TypeName(name, false));
            },
        }
    }

    /// A tag-only declaration shadows outer tags; a reference reuses visible
    /// tags. C99: §6.7.2.3p1-9, pp. 106-107; PDF pp. 118-119.
    pub(super) fn tag(
        &mut self,
        kind: TagKind,
        name: Option<Identifier>,
        body: bool,
        force: bool,
        allow_incomplete: bool,
        source: SourceVectors,
    ) -> (usize, bool) {
        let visible = name.and_then(|n| self.lookup(Namespace::Tag, n.name));
        if let Some(entry) = visible
            && ((!body && !force) || entry.scope == self.scope)
        {
            let tag = self.types.tags[entry.binding];
            if body || force {
                self.tag_declarations.push((entry.binding, self.scope));
                self.declare_file_tag(entry.binding, name);
            }
            if tag.kind != kind {
                self.error(
                    SemanticErrorKind::TagKindMismatch,
                    source,
                    name.map(|n| n.name),
                    Some(entry.name.source_vectors),
                );
                return if body {
                    (self.rejected_tag(kind, name), true)
                } else {
                    (entry.binding, false)
                };
            }
            // A nested list redefines a tag whose own list is still open: its
            // type is incomplete until the closing brace (§6.7.2.3p1 and p4).
            // C23: a tag may be defined again in its scope with the same
            // content, checked once the new definition is complete; the tag
            // keeps naming the first. An enumeration with a fixed underlying
            // type is complete before it is defined.
            let defined = if kind == TagKind::Enum {
                tag.enumerators.get().is_some()
            } else {
                tag.complete.get()
            };
            if body
                && defined
                && self.types.tag_compatibility
                && let Some(name) = name
                && !self
                    .defining
                    .keys()
                    .any(|&open| self.types.tags[open].name == Some(name.name))
            {
                let index = self.new_tag(kind, Some(name));
                _ = self
                    .tag_redefinitions
                    .insert(index, (entry.binding, source, entry.name.source_vectors));
                return (index, true);
            }
            if body && (defined || self.defining.contains_key(&entry.binding)) {
                self.error(
                    SemanticErrorKind::TagRedefinition,
                    source,
                    name.map(|n| n.name),
                    Some(entry.name.source_vectors),
                );
                return (self.rejected_tag(kind, name), true);
            }
            if body {
                self.underspecified_tag(name, source);
            }
            return (entry.binding, body);
        }
        self.underspecified_tag(name, source);
        if kind == TagKind::Enum && !body && !allow_incomplete {
            self.report_extension(
                crate::configuration::Feature::ForwardEnumReference,
                "forward reference to an enum type",
                source,
            );
        }
        let index = self.new_tag(kind, name);
        self.tag_declarations.push((index, self.scope));
        self.declare_file_tag(index, name);
        if let Some(name) = name {
            self.install(name, Namespace::Tag, index);
        }
        (index, body)
    }

    /// Records a declaration of the tag `tag` that Clang takes for its
    /// builtins' `FILE` ([`Self::declares_stdio_file`]).
    fn declare_file_tag(&mut self, tag: usize, name: Option<Identifier>) {
        if name.is_some_and(|name| self.declares_stdio_file(name.name)) {
            self.stdio_file = Some(self.types.intern(TypeKind::Tag(tag)));
        }
    }

    /// Creates a distinct incomplete structure, union or enumeration type.
    /// C99: §6.7.2.3 paragraphs 4-5, p. 106; PDF p. 118.
    fn new_tag(&mut self, kind: TagKind, name: Option<Identifier>) -> usize {
        let index = self.types.tags.len();
        let tag = self.types.tu.alloc(Tag {
            name: name.map(|n| n.name),
            kind,
            members: Cell::new(&[]),
            fields: Cell::new(&[]),
            layout: Cell::new(None),
            variable: Cell::new(None),
            variable_members: Cell::new(false),
            complete: Cell::new(false),
            tainted: Cell::new(false),
            unmodeled: Cell::new(None),
            contains_flexible: Cell::new(false),
            contains_atomic: Cell::new(false),
            compatible: Cell::new(Scalar::Int),
            packed: Cell::new(false),
            microsoft_layout: Cell::new(None),
            transparent: Cell::new(false),
            reverse_storage: Cell::new(false),
            hardbool: Cell::new(None),
            max_member_alignment: Cell::new(0),
            alignment: Cell::new(0),
            required_alignment: Cell::new(0),
            underlying: Cell::new(None),
            enumerators: Cell::new(None),
        });
        self.types.tags.push(tag);
        index
    }

    /// A rejected definition still declares the tags, enumerators and
    /// members inside its list, so later uses of them do not cascade. Its
    /// uninstalled tag is unanalyzed: neither the rejected nor the original
    /// contents is a trustworthy type for the declaration.
    #[cold]
    #[inline(never)]
    fn rejected_tag(&mut self, kind: TagKind, name: Option<Identifier>) -> usize {
        let index = self.new_tag(kind, name);
        self.types.tags[index].tainted.set(true);
        index
    }

    /// Enforces the object-size limit of the compiler stood in for, for
    /// declared bounds and initializer-completed arrays.
    /// C99: §5.2.4.1p1, pp. 20-21; PDF pp. 32-33 (implementation limit);
    /// §6.5.6p9, pp. 83-84; PDF pp. 95-96 (representable pointer differences).
    pub(super) fn validate_array_size(
        &mut self,
        element: TypeId,
        count: i128,
        source: SourceVectors,
    ) -> bool {
        // Clang refuses an object whose size in bytes needs more bits than
        // `size_t` has, at most 61 (`ConstantArrayType::getMaxSizeBits`);
        // GCC one past `ptrdiff_t`'s maximum.
        let bits = u32::try_from(self.types.target.pointer.size * 8).unwrap_or(64);
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let limit = if clang {
            (1_i128 << bits.min(61)) - 1
        } else {
            (1_i128 << (bits - 1)) - 1
        };
        if self.types.layout(element).is_some_and(|layout| {
            i128::from(layout.size)
                .checked_mul(count)
                .is_none_or(|size| size > limit)
        }) {
            let kind = if clang {
                SemanticErrorKind::ObjectTooLargeForClang
            } else {
                SemanticErrorKind::ObjectTooLarge
            };
            self.error(kind, source, None, None);
            false
        } else {
            true
        }
    }

    /// Checks `restrict` after typedef expansion as well as after pointer
    /// derivation. C99: §6.7.3p2, p. 108; PDF p. 120.
    pub(super) fn validate_qualifiers(&mut self, ty: TypeId, source: SourceVectors) {
        if !ty.qualifiers.contains(TypeQualifiers::RESTRICT) {
            return;
        }
        let valid = match self.types.nodes[ty.index] {
            | TypeKind::Unknown | TypeKind::Unmodeled(_) => true,
            | TypeKind::Pointer(target) =>
                !matches!(self.types.nodes[target.index], TypeKind::Function { .. }),
            | _ => false,
        };
        if !valid {
            self.error(SemanticErrorKind::InvalidRestrict, source, None, None);
        }
    }

    /// Whether the object `declarator` declares is a pointer: the
    /// derivation nearest its identifier is a `*` rather than an array or
    /// function suffix (`(*p)[n]`, not `*a[n]`). Clang folds a non-constant
    /// bound only in a block-scope static object's own array type, so a
    /// static pointer to an array keeps its variable bound there.
    /// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
    pub(super) fn declares_pointer(&self, declarator: Declarator<'tu>) -> bool {
        let mut levels = ArenaVec::new_in(self.scratch);
        let mut level = declarator;
        loop {
            levels.push(level);
            let inner = level.kind.iter().find_map(|direct| match *direct {
                | DirectDeclarator::Parenthesized(p) => Some(p.declarator),
                | _ => None,
            });
            match inner {
                | Some(inner) => level = inner,
                | None => break,
            }
        }
        for level in levels.iter().rev() {
            if level.kind.iter().any(|direct| {
                matches!(
                    direct,
                    DirectDeclarator::Array { .. }
                        | DirectDeclarator::Function { .. }
                        | DirectDeclarator::KAndRStyleFunction { .. }
                )
            }) {
                return false;
            }
            if !level.pointer.levels.is_empty() {
                return true;
            }
        }
        false
    }

    /// Parameter array qualifiers/static belong only to the outermost array
    /// derivation. Walk constructors in type-construction order, including
    /// parenthesized pointer derivations, without native recursion.
    /// C99: §6.7.5.2p1, p. 116; PDF p. 128.
    pub(super) fn validate_parameter_arrays(&mut self, declarator: Declarator<'tu>) {
        enum Step<'tu> {
            Declarator(Declarator<'tu>),
            Direct(DirectDeclarator<'tu>, SourceVectors),
        }
        let mut work = ArenaVec::new_in(self.scratch);
        let mut constrained = None;
        work.push(Step::Declarator(declarator));
        while let Some(step) = work.pop() {
            let (derives, next) = match step {
                | Step::Declarator(d) => {
                    for &direct in d.kind {
                        work.push(Step::Direct(direct, d.source_vectors));
                    }
                    (!d.pointer.levels.is_empty(), None)
                },
                | Step::Direct(DirectDeclarator::Parenthesized(p), _) => {
                    work.push(Step::Declarator(p.declarator));
                    (false, None)
                },
                | Step::Direct(
                    DirectDeclarator::Array {
                        type_qualifiers,
                        is_static,
                        ..
                    },
                    source,
                ) => (
                    true,
                    (!type_qualifiers.is_empty() || is_static).then_some(source),
                ),
                | Step::Direct(
                    DirectDeclarator::Function { .. } | DirectDeclarator::KAndRStyleFunction { .. },
                    _,
                ) => (true, None),
                | _ => (false, None),
            };
            if derives {
                if let Some(source) = constrained.take() {
                    self.error(SemanticErrorKind::InvalidParameter, source, None, None);
                }
                constrained = next;
            }
        }
    }

    /// C99: §6.7.5p3, pp. 114-115; PDF pp. 126-127; §6.7.5.2p2, p. 116; PDF p.
    /// 128.
    pub(super) fn variably_modified(&self, ty: TypeId) -> bool {
        self.types.variably_modified(ty)
    }

    /// Rejects non-integer bounds using the already-analyzed expression type,
    /// suppressing dependent constraints on unanalyzed types.
    /// C99: §6.7.5.2p1, p. 116; PDF p. 128.
    pub(super) fn non_integer_bound(&self, expression: &'tu super::Expression<'tu>) -> bool {
        let ty = self.expression_info(expression).ty;
        !self.types.unanalyzed(ty) && self.integer_type(ty).is_none()
    }

    /// An untagged structure or union specifier with no declarator, or with
    /// MSVC anonymous structures a tagged or typedef one, declares an
    /// anonymous member whose names join this record's namespace.
    /// C11: §6.7.2.1p13, p. 115; PDF p. 133; C99: §6.7p3, p. 97; PDF p. 109.
    pub(super) fn anonymous_member(
        &mut self,
        tag: usize,
        member: super::StructDeclaration<'tu>,
        base: TypeId,
    ) -> Option<Member> {
        let anonymous = match member.type_specifiers {
            | TypeSpecifiers::StructOrUnion(s) if s.identifier.is_none() =>
                s.struct_declaration_list.is_some(),
            | TypeSpecifiers::StructOrUnion(_) | TypeSpecifiers::TypedefName(_) => self
                .context
                .configuration
                .accepts(crate::configuration::Feature::MsAnonymousStructs),
            | _ => false,
        };
        let TypeKind::Tag(inner) = self.types.nodes[base.index] else {
            return None;
        };
        if !anonymous || self.types.tags[inner].kind == TagKind::Enum {
            return None;
        }
        for field in self.types.tags[inner].fields.get() {
            if let Some(previous) = self
                .member_names
                .insert((tag, field.name.name), field.name.source_vectors)
            {
                self.error(
                    SemanticErrorKind::DuplicateMember,
                    field.name.source_vectors,
                    Some(field.name.name),
                    Some(previous),
                );
            }
        }
        self.anonymous_counts(tag, inner);
        Some(Member {
            name:               None,
            source_vectors:     member.source_vectors,
            invalid:            false,
            ty:                 base,
            width:              None,
            offset:             0,
            bit_offset:         0,
            anonymous:          true,
            packed:             self.layout_attribute_chain(member.extensions).packed,
            explicit_alignment: self.explicit_member_alignment(member.extensions, None, None),
            placed_alignment:   0,
        })
    }

    /// The type of a bit-field declared with `specifiers` and type `ty`: under
    /// GCC's `-funsigned-bitfields`, a plain integer type, one written
    /// without `signed` (or `unsigned`), becomes its unsigned version, with
    /// its qualifiers and alignment. As in GCC (`grokdeclarator` in
    /// `c-decl.cc`), a typedef name is plain unless its own specifiers wrote
    /// `signed`, and `__typeof__` always is; plain `char` and `__int128`
    /// are included, and enumerations, `_Bool` and `_BitInt` are not. The
    /// size and alignment of the type do not change, so neither does the
    /// record's layout.
    /// Implementation-defined: C99 §6.7.2 paragraph 5, p. 100; PDF p. 112.
    pub(super) fn plain_bit_field_type(
        &mut self,
        specifiers: TypeSpecifiers<'tu>,
        ty: TypeId,
    ) -> TypeId {
        if !self.context.configuration.unsigned_bit_fields() || self.explicitly_signed(specifiers) {
            return ty;
        }
        let TypeKind::Scalar(scalar) = self.types.nodes[ty.index] else {
            return ty;
        };
        let unsigned = match scalar {
            | Scalar::Char | Scalar::SignedChar => Scalar::UnsignedChar,
            | Scalar::Short => Scalar::UnsignedShort,
            | Scalar::Int => Scalar::UnsignedInt,
            | Scalar::Long => Scalar::UnsignedLong,
            | Scalar::LongLong => Scalar::UnsignedLongLong,
            | Scalar::Int128 => Scalar::UnsignedInt128,
            | _ => return ty,
        };
        TypeId {
            index: self.types.scalar(unsigned).index,
            ..ty
        }
    }

    /// Whether `specifiers` write `signed`, directly or through a typedef
    /// whose own specifiers did (GCC's `C_TYPEDEF_EXPLICITLY_SIGNED`).
    fn explicitly_signed(&self, specifiers: TypeSpecifiers<'tu>) -> bool {
        use TypeSpecifiers as S;
        match specifiers {
            | S::SignedChar
            | S::SignedShort
            | S::SignedShortInt
            | S::SignedInt
            | S::Signed
            | S::SignedLong
            | S::SignedLongInt
            | S::SignedLongLong
            | S::SignedLongLongInt => true,
            | S::Extended(
                super::ExtendedType::Int128 { signedness, .. }
                | super::ExtendedType::MsInteger { signedness, .. },
            ) => *signedness == Some(true),
            | S::TypedefName(name) => self
                .lookup(Namespace::Ordinary, name.name)
                .is_some_and(|entry| self.signed_typedefs.contains_key(&entry.binding)),
            | _ => false,
        }
    }

    /// Reports a GNU flexible-array form through the extension policy, unless
    /// `__extension__` silences it under the claimed compiler's rules, which
    /// `silenced_under` names when only one compiler's does (`None` for
    /// both). Each compiler reports a structure's forms when the structure
    /// ends, so a marked member does not silence them, as it does not here:
    /// the member's mark has ended by then ([`Work::LeaveExtension`]).
    /// GNU extension: GCC manual, "Zero Length" and "Alternate Keywords";
    /// C99 §6.7.2.1p2, p. 101; PDF p. 113; §4p6, p. 7; PDF p. 19.
    ///
    /// [`Work::LeaveExtension`]: super::Work::LeaveExtension
    pub(super) fn flexible_extension(
        &mut self,
        spelling: &str,
        source: SourceVectors,
        silenced_under: Option<RuleSet>,
    ) {
        // A pragma inside the mark that set GCC's `pedantic` flag again
        // brings its report back.
        let silenced = self.under_extension()
            && silenced_under.is_none_or(|rules| {
                rules == self.context.configuration.compiler_identity().rules()
            })
            && !self
                .context
                .gcc_pedantic_set_inside_mark(crate::configuration::FeatureOrigin::Gnu, source);
        if !self.tainted && !silenced {
            self.context.report_extension(
                crate::configuration::Feature::FlexibleArrayExtensions,
                spelling,
                source,
            );
        }
    }
}

/// The x86-64 System V target ignores MSVC calling conventions.
/// MSVC extension: Microsoft Learn, "Argument Passing and Naming Conventions".
/// <https://learn.microsoft.com/en-us/cpp/cpp/argument-passing-and-naming-conventions>
fn calling_convention(keyword: super::super::preprocessing::KeywordTokenType) -> bool {
    use super::super::preprocessing::KeywordTokenType as K;
    matches!(
        keyword,
        K::Cdecl | K::Stdcall | K::Fastcall | K::Vectorcall | K::Thiscall | K::Pascal | K::Regcall
    )
}

/// The standard integer type an MSVC sized-integer keyword names, as in Clang
/// and MSVC: `__int8` is plain `char`, and `__int16`, `__int32` and `__int64`
/// are `short`, `int` and `long long`, so `__int32` is never `long`. An
/// explicit sign selects the signed or unsigned type.
///
/// MSVC extension; the integer types are C99: §6.7.2p2, pp. 99-100;
/// PDF pp. 111-112.
/// MSVC extension: Microsoft Learn, "__int8, __int16, __int32, __int64".
/// <https://learn.microsoft.com/en-us/cpp/cpp/int8-int16-int32-int64>
fn ms_integer(width: u8, signedness: Option<bool>) -> Scalar {
    match (width, signedness) {
        | (8, None) => Scalar::Char,
        | (8, Some(true)) => Scalar::SignedChar,
        | (8, Some(false)) => Scalar::UnsignedChar,
        | (16, Some(false)) => Scalar::UnsignedShort,
        | (16, _) => Scalar::Short,
        | (32, Some(false)) => Scalar::UnsignedInt,
        | (32, _) => Scalar::Int,
        | (64, Some(false)) => Scalar::UnsignedLongLong,
        | (64, _) => Scalar::LongLong,
        | _ => unreachable!("MSVC sized integers are 8, 16, 32 or 64 bits wide"),
    }
}

/// GCC and Clang choose an enumeration's compatible integer type from
/// its range; the target may instead select a fixed type. Nonnegative
/// ranges use unsigned int and widen to the target unsigned maximum type;
/// negative ranges use int and widen to the signed maximum type. A packed
/// enumeration, and every one under `-fshort-enums`, takes the smallest
/// type instead. This choice is implementation-defined.
/// C99: §6.7.2.2 paragraph 4, p. 105; PDF p. 117.
pub(super) fn compatible_enum_type(
    (low, high): (i128, i128),
    target: &crate::target::TargetLayout,
    packed: bool,
) -> Scalar {
    if let Some(scalar) = target.fixed_enum_type {
        return scalar;
    }
    // GNU packed selects the smallest integer representation that contains
    // every enumerator, retaining signedness for negative ranges.
    // <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    if packed || target.short_enums {
        for scalar in if low >= 0 {
            [
                Scalar::UnsignedChar,
                Scalar::UnsignedShort,
                Scalar::UnsignedInt,
                target.uintmax_t,
            ]
        } else {
            [
                Scalar::SignedChar,
                Scalar::Short,
                Scalar::Int,
                target.intmax_t,
            ]
        } {
            if let Some((bits, signed)) = target.integer(scalar) {
                let (minimum, maximum) = if signed {
                    (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1)
                } else {
                    (0, (1_i128 << bits) - 1)
                };
                if low >= minimum && high <= maximum {
                    return scalar;
                }
            }
        }
    }
    if low >= 0 {
        if high <= i128::from(u32::MAX) {
            Scalar::UnsignedInt
        } else {
            target.uintmax_t
        }
    } else if low >= i128::from(i32::MIN) && high <= i128::from(i32::MAX) {
        Scalar::Int
    } else {
        target.intmax_t
    }
}

/// The standard integer type that integer type specifiers name.
/// C99: §6.7.2 paragraph 2, pp. 99-100; PDF pp. 111-112.
fn standard_integer(spec: TypeSpecifiers<'_>) -> Option<Scalar> {
    use TypeSpecifiers as S;
    Some(match spec {
        | S::Char => Scalar::Char,
        | S::SignedChar => Scalar::SignedChar,
        | S::UnsignedChar => Scalar::UnsignedChar,
        | S::Short | S::SignedShort | S::ShortInt | S::SignedShortInt => Scalar::Short,
        | S::UnsignedShort | S::UnsignedShortInt => Scalar::UnsignedShort,
        | S::Int | S::Signed | S::SignedInt => Scalar::Int,
        | S::Unsigned | S::UnsignedInt => Scalar::UnsignedInt,
        | S::Long | S::SignedLong | S::LongInt | S::SignedLongInt => Scalar::Long,
        | S::UnsignedLong | S::UnsignedLongInt => Scalar::UnsignedLong,
        | S::LongLong | S::SignedLongLong | S::LongLongInt | S::SignedLongLongInt =>
            Scalar::LongLong,
        | S::UnsignedLongLong | S::UnsignedLongLongInt => Scalar::UnsignedLongLong,
        | _ => return None,
    })
}

/// The segments of a [`VariableRecord`] as completion places its members.
struct VariableLayout<'tu> {
    segments:        ArenaVec<'tu, Segment>,
    member_segments: ArenaVec<'tu, u32>,
    /// The segment members are placed in now; 0 until a member of variable
    /// size is reached.
    current:         u32,
    /// The alignment its base is known to have.
    known:           u64,
}

impl<'tu> VariableLayout<'tu> {
    fn new(arena: &'tu crate::util::bump::Bump, members: usize) -> Self {
        Self {
            segments:        ArenaVec::new_in(arena),
            member_segments: ArenaVec::with_capacity_in(members, arena),
            current:         0,
            known:           u64::MAX,
        }
    }

    /// Starts the segment whose base is `base`, known to be aligned to
    /// `known`, and returns its index.
    fn push(&mut self, base: SegmentBase, known: u64) -> u32 {
        self.segments.push(Segment { base, known });
        self.current = u32::try_from(self.segments.len()).unwrap_or(u32::MAX);
        self.known = known;
        self.current
    }
}

/// What TCC's Microsoft layout compares to let two bit-fields share a run,
/// its basic type: `_Bool`, or else an integer type's size, as an
/// enumeration has its integer type's. TCC: `VT_BTYPE` in `tcc.h`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct TccClass {
    boolean: bool,
    size:    u64,
}

/// TCC's Microsoft bit-field state between members (`struct_layout` in
/// `tccgen.c`): the last bit-field's class (`prevbt`, `None` after an
/// ordinary member) and width (`prev_bit_size`), the last member's byte
/// offset (`offset`), and the bits used from it (`bit_pos`).
#[derive(Clone, Copy, Default, Debug)]
struct TccRun {
    class: Option<TccClass>,
    width: u64,
    start: u64,
    used:  u64,
}
