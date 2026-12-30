//! Classifies pointer constraints once, before shared diagnostic policy decides
//! severity. Ordinary conversion records remain the lowering interface.
//! C99: §6.5.16.1p1, p. 92; PDF p. 104; §6.5.9p2, p. 86; PDF p. 98;
//! §6.5.8p2, p. 85; PDF p. 97; §6.5.2.2p2,p7, pp. 71-72; PDF pp. 83-84;
//! §6.8.6.4p3, p. 139; PDF p. 151; §6.7.8p11, p. 126; PDF p. 138.

use super::{
    super::{
        WideStore,
        compiler_wording::ConversionSite,
    },
    ConversionKind,
    Expression,
    ExpressionInfo,
};
use crate::{
    configuration::{
        DiagnosticGroup,
        ExtensionPolicy,
        FeatureOrigin,
    },
    translation_phases::{
        SourceVectors,
        parsing::declaration_syntax::TypeQualifiers,
        semantic_analysis::{
            Analyzer,
            types::{
                Scalar,
                TagKind,
                TypeId,
                TypeKind,
            },
        },
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// The qualifiers a cast can drop: `const`, `volatile` and `restrict`.
    const CAST_QUALIFIERS: TypeQualifiers = TypeQualifiers::CONST
        .union(TypeQualifiers::VOLATILE)
        .union(TypeQualifiers::RESTRICT);

    /// Assignment, scalar initialization, prototype arguments, return and
    /// atomic builtin value operands share this adapter. Other
    /// intrinsic-specific contracts keep `assignment_compatible`.
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104; §6.5.2.2p2,p7, pp. 71-72;
    /// PDF pp. 83-84; §6.8.6.4p3, p. 139; PDF p. 151; §6.7.8p11, p. 126;
    /// PDF p. 138.
    pub(in crate::translation_phases::semantic_analysis) fn assignment_conversion(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
    ) -> bool {
        self.assignment_conversion_for(target, source, ConversionSite::Other)
    }

    /// [`Self::assignment_conversion`] in a context GCC's and Clang's words
    /// name.
    pub(in crate::translation_phases::semantic_analysis) fn assignment_conversion_for(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        site: ConversionSite,
    ) -> bool {
        self.assignment_conversion_at(
            target,
            source,
            source.expression.source_vectors,
            site,
            false,
        )
    }

    /// [`Self::assignment_conversion`] of the right operand of the simple
    /// assignment `e`, reported at its operator, which is also Clang's
    /// context for the conversion.
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104.
    pub(in crate::translation_phases::semantic_analysis) fn assigned_value_conversion(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
    ) -> bool {
        let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
        self.with_conversion_context(operator, |analyzer| {
            analyzer.assignment_conversion_at(
                target,
                source,
                operator,
                ConversionSite::Assignment,
                false,
            )
        })
    }

    /// [`Self::assigned_value_conversion`] into the object `left` names:
    /// Clang checks no conversion of a constant a bit-field store changes
    /// (`AnalyzeAssignment`).
    pub(in crate::translation_phases::semantic_analysis) fn assigned_value_conversion_to(
        &mut self,
        left: ExpressionInfo<'tu>,
        source: ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
    ) -> bool {
        // A store in a bit-field is walked under the default groups too.
        if left.bit_field.is_some() {
            self.implicit_conversions.start.1 = true;
        }
        let truncated = self.implicit_conversions.on
            && left.bit_field.is_some_and(|width| {
                self.bit_field_truncation(left.ty, width, source.expression)
                    .is_some()
            });
        let outer = std::mem::replace(&mut self.implicit_conversions.narrowed, truncated);
        let converted = self.assigned_value_conversion(left.ty, source, e);
        self.implicit_conversions.narrowed = outer;
        converted
    }

    /// [`Self::assignment_conversion`] of an initializer, reported at
    /// `diagnostic_site`; `braced` when it is an element of a brace-enclosed
    /// list written for the subobject that holds it, not one brace elision
    /// or a designator reaches inside.
    /// C99: §6.7.8p11, p. 126; PDF p. 138; §6.7.8p20, p. 127; PDF p. 139.
    pub(in crate::translation_phases::semantic_analysis) fn initializer_conversion(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        diagnostic_site: SourceVectors,
        braced: bool,
    ) -> bool {
        self.assignment_conversion_at(
            target,
            source,
            diagnostic_site,
            ConversionSite::Initialization,
            braced,
        )
    }

    /// Uses the assignment operator as the diagnostic location while the
    /// conversion remains attached to its operand; `braced` as
    /// [`Self::initializer_conversion`] takes it.
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104.
    pub(in crate::translation_phases::semantic_analysis) fn assignment_conversion_at(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        diagnostic_site: SourceVectors,
        site: ConversionSite,
        braced: bool,
    ) -> bool {
        // The compilers check the conversion once they have read the value
        // (`errors::ReportOrder::AfterRead`).
        if self.report_order == super::super::errors::ReportOrder::AtSite
            && source.expression.source_vectors.length() != 0
        {
            let value = crate::translation_phases::Context::last_source_vector(
                source.expression.source_vectors,
            );
            return self.with_report_order(
                super::super::errors::ReportOrder::AfterRead(value),
                |analyzer| {
                    analyzer.assignment_conversion_at(target, source, diagnostic_site, site, braced)
                },
            );
        }
        let source = self.resolve_function_value(source, Some(target));
        // GCC points at an initializer, and elsewhere where it reports the
        // conversion.
        let gcc_site = if site == ConversionSite::Initialization {
            source.expression.source_vectors
        } else {
            diagnostic_site
        };
        // GNU: only an arithmetic value converts to a hardbool type here.
        if self.hardbool_incompatible(target, source, site, gcc_site) {
            return true;
        }
        // GCC checks a conversion as by assignment only at these sites
        // (`convert_for_assignment`); an atomic builtin's operands convert
        // as by a cast (`sync_resolve_params` in GCC's `c-common.cc`).
        let gcc_checked = site != ConversionSite::Other;
        if gcc_checked {
            self.storage_order_conversion(target, source, site, gcc_site);
        }
        if gcc_checked && self.gcc_pointer_rules() {
            let (from, _) = self.value_conversion(source);
            self.gcc_array_qualifier_pedwarn(self.types.non_atomic(target), from, gcc_site);
        }
        if !self.bool_negations.is_empty() {
            let to_bool = matches!(
                self.types.nodes[self.types.non_atomic(target).index],
                TypeKind::Scalar(Scalar::Bool)
            );
            self.convert_negation(source.expression, to_bool);
        }
        if self.assignment_compatible(target, source) {
            self.literal_conversion_warning(target, source);
            self.check_constant_conversion(target, source, braced, site);
            if self.pointer_target(target).is_some() && self.null_pointer_constant(source) {
                self.null_conversion_warning(source, false, diagnostic_site);
            }
            if matches!(
                self.types.nodes[target.index],
                TypeKind::Scalar(Scalar::Bool)
            ) {
                self.conversion_to_bool_warning(source);
            }
            if gcc_checked {
                self.gcc_void_array_qualifiers(target, source, site, gcc_site);
            }
            return true;
        }
        let target = self.types.non_atomic(target);
        // Compatibility has already recorded lvalue conversion or decay.
        let (from, _) = self.value_conversion(source);
        if let Some(group) = self.pointer_conversion_violation(target, from) {
            let group = self.msvc_pointer_group(group, target, from);
            let wording = self.conversion_wording(group, site, target, from, source);
            // GCC points at an initializer, Clang at the declarator.
            let diagnostic_site = if wording.is_some()
                && site == ConversionSite::Initialization
                && self.context.configuration.diagnostic_format()
                    == crate::configuration::DiagnosticFormat::Gcc
            {
                source.expression.source_vectors
            } else {
                diagnostic_site
            };
            // Clang underlines the value beside a caret placed elsewhere.
            let value = source.expression.source_vectors;
            let highlight = if diagnostic_site == value {
                SourceVectors::default()
            } else {
                value
            };
            self.with_highlights([highlight, SourceVectors::default()], |analyzer| {
                analyzer.group_diagnostic(
                    group,
                    crate::translation_phases::semantic_analysis::SemanticErrorKind::PointerConstraint(
                        group,
                    ),
                    diagnostic_site,
                    wording,
                    None,
                );
            });
            // The edit the wording named went with the diagnostic, if one
            // was reported.
            self.conversion_fix_it = None;
            // TCC converts the value as a cast converts it, warning about
            // the width too.
            if group == DiagnosticGroup::IntConversion
                && self.context.configuration.compiler_identity()
                    == crate::configuration::CompilerIdentity::Tcc
            {
                self.pointer_integer_cast_warning(target, from, source, diagnostic_site);
            }
            return true;
        }
        // Clang accepts function/void pointers silently by default and reports
        // the ISO constraint only under pedantic. This is not an incompatible
        // function-pointer signature, which remains a default error.
        if let (Some(to), Some(from)) = (self.pointer_target(target), self.pointer_target(from))
            && ((self.void_target(to) && self.function_target(from))
                || (self.function_target(to) && self.void_target(from)))
        {
            // GCC's words name the context (`convert_for_assignment` in
            // GCC's `c-typeck.cc`), at the initializer rather than the
            // declarator.
            let context = match site {
                | ConversionSite::Initialization => Some("initialization"),
                | ConversionSite::Assignment => Some("assignment"),
                | ConversionSite::Return => Some("return"),
                | ConversionSite::Argument {
                    position,
                    callee: Some(callee),
                } => Some(crate::diagnostics::format_in!(
                    self.scratch,
                    "passing argument {position} of '{}'",
                    self.context.string_cache.at(callee)
                )),
                | ConversionSite::Argument { .. } | ConversionSite::Other => None,
            };
            match context {
                | Some(context) if self.gcc_pointer_rules() => {
                    let text = crate::diagnostics::format_in!(
                        self.scratch,
                        "ISO C forbids {context} between function pointer and 'void *'"
                    );
                    let at = if site == ConversionSite::Initialization {
                        source.expression.source_vectors
                    } else {
                        diagnostic_site
                    };
                    self.gcc_pointer_pedwarn(text, at);
                },
                | _ => self.report_extension_since(
                    "conversion between function and void pointers",
                    FeatureOrigin::Gnu,
                    diagnostic_site,
                ),
            }
            return true;
        }
        false
    }

    /// Whether GCC's words and rules decide the constraints between function
    /// pointers and object pointers: the GCC identity's.
    fn gcc_pointer_rules(&self) -> bool {
        self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc
    }

    /// Reports `text` at `at` as GCC's `-pedantic` reports a conversion
    /// between function and object pointers, unless a system header spells
    /// `at`, as a system macro's body does, where GCC withholds it even
    /// under `-pedantic-errors`.
    fn gcc_pointer_pedwarn(&mut self, text: &str, at: SourceVectors) {
        if !self.context.spelled_in_system_header(at) {
            self.report_pedantic_extension(text, at);
        }
    }

    /// GCC's `-pedantic` report of the cast `e` of `operand`, of type
    /// `from`, to `target`, when one is a function pointer and the other an
    /// object pointer, at the cast's `(`; a null pointer constant may become
    /// a function pointer silently (`build_c_cast` in GCC's `c-typeck.cc`).
    /// C99 converts function pointers only to function pointers, and lists
    /// the casts as a common extension. Clang reports neither.
    /// C99: §6.3.2.3 paragraphs 1 and 8, pp. 47-48; PDF pp. 59-60; §J.5.7
    /// paragraphs 1-2, p. 514; PDF p. 526.
    pub(in crate::translation_phases::semantic_analysis) fn function_object_cast(
        &mut self,
        e: &'tu Expression<'tu>,
        target: TypeId,
        from: TypeId,
        operand: ExpressionInfo<'tu>,
    ) {
        if !self.gcc_pointer_rules() {
            return;
        }
        let (Some(to), Some(from)) = (self.pointer_target(target), self.pointer_target(from))
        else {
            return;
        };
        let text = match (self.function_target(to), self.function_target(from)) {
            | (false, true) =>
                "ISO C forbids conversion of function pointer to object pointer type",
            | (true, false) if !self.null_pointer_constant(operand) =>
                "ISO C forbids conversion of object pointer to function pointer type",
            | _ => return,
        };
        let at = crate::translation_phases::Context::first_token_vector(e.source_vectors);
        self.gcc_pointer_pedwarn(text, at);
    }

    /// Warns about a cast between a pointer and an integer of another width,
    /// whose result C leaves implementation-defined and possibly
    /// unrepresentable. GCC (`build_c_cast`) warns when a plain integer type
    /// (neither `_Bool` nor an enumeration) and the pointer differ in width
    /// either way, toward a pointer only when the operand is not constant
    /// (an address constant is one). Clang (`SemaCast.cpp`) warns only when
    /// the integer is narrower, toward a pointer only when the operand is no
    /// integer constant expression, and splits its groups by a `void *` and
    /// by an enumeration destination; neither compiler warns for `_Bool`. A
    /// `_BitInt` counts with its width. GCC also withholds a cast spelled in
    /// a system header's macro. MSVC (whose C4311 and C4312 warn for
    /// narrower integers) and clang-cl follow Clang
    /// ([`crate::configuration::CompilerConfiguration::pointer_cast_rules`]).
    ///
    /// TCC (`gen_cast` in `tccgen.c`, 0.9.27 and mob alike) warns for any
    /// other width either way, an enumeration counting as its integer type
    /// and a `_Bool` source as a byte (a `_Bool` destination tests the
    /// pointer instead), unless the operand folds to a constant that is no
    /// address (`(void *)(1 ? 2 : i)`, `(int)(char *)5`), and never in a
    /// static object's initializer, which it only folds. It converts an
    /// assignment's, initializer's, argument's or `return`'s value the same
    /// way, so [`Self::assignment_conversion_at`] calls this for those too.
    /// C99: §6.3.2.3 paragraphs 5-6, p. 47; PDF p. 59.
    pub(in crate::translation_phases::semantic_analysis) fn pointer_integer_cast_warning(
        &mut self,
        target: TypeId,
        from: TypeId,
        operand: ExpressionInfo<'tu>,
        site: SourceVectors,
    ) {
        let pointer_bits = self.types.target.pointer.size * 8;
        let tcc = self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Tcc;
        if tcc && self.tcc_static_data() {
            return;
        }
        let gcc =
            self.context.configuration.pointer_cast_rules() == crate::configuration::RuleSet::Gcc;
        // The width of an integer type, and whether it is an enumeration. A
        // `_Bool` counts only as TCC's source.
        let integer = |ty: TypeId, source: bool| -> Option<(u64, bool)> {
            // Clang's integral types exclude an atomic one, which a cast's
            // value keeps (`(char *)(_Atomic int)i`); GCC drops it.
            if !gcc && matches!(self.types.nodes[ty.index], TypeKind::Atomic(_)) {
                return None;
            }
            let ty = self.types.non_atomic(ty);
            let enumeration = match self.types.nodes[ty.index] {
                | TypeKind::Scalar(Scalar::Bool) if !(tcc && source) => return None,
                | TypeKind::Tag(id) => self.types.tags[id].kind == TagKind::Enum,
                | _ => false,
            };
            self.integer_type(ty)
                .map(|(bits, _)| (u64::from(bits), enumeration))
        };
        let group = if let Some(to) = self.pointer_target(target)
            && let Some((bits, enumeration)) = integer(from, true)
        {
            // Even an unevaluated operand that is no constant (`1 ? 2 : i`)
            // keeps the cast from being an integer constant expression.
            let ice = operand.ice && self.valid_ice_operands(operand.expression);
            if tcc {
                (bits != pointer_bits && operand.integer.is_none())
                    .then_some(DiagnosticGroup::IntToPointerCast)
            } else if gcc {
                // GCC folds `__builtin_assoc_barrier` of a constant before it
                // judges the cast.
                let constant = ice
                    || (operand.assoc_barrier && operand.integer.is_some())
                    || self.casts_address_constant(operand.expression);
                (bits != pointer_bits && !enumeration && !constant)
                    .then_some(DiagnosticGroup::IntToPointerCast)
            } else if bits < pointer_bits && !enumeration && !ice {
                Some(if self.void_target(to) {
                    DiagnosticGroup::IntToVoidPointerCast
                } else {
                    DiagnosticGroup::IntToPointerCast
                })
            } else {
                None
            }
        } else if let Some(pointee) = self.pointer_target(from)
            && let Some((bits, enumeration)) = integer(target, false)
        {
            if tcc {
                (bits != pointer_bits && operand.integer.is_none())
                    .then_some(DiagnosticGroup::PointerToIntCast)
            } else if gcc {
                (bits != pointer_bits && !enumeration).then_some(DiagnosticGroup::PointerToIntCast)
            } else if bits < pointer_bits {
                Some(match (self.void_target(pointee), enumeration) {
                    | (true, true) => DiagnosticGroup::VoidPointerToEnumCast,
                    | (true, false) => DiagnosticGroup::VoidPointerToIntCast,
                    | (false, true) => DiagnosticGroup::PointerToEnumCast,
                    | (false, false) => DiagnosticGroup::PointerToIntCast,
                })
            } else {
                None
            }
        } else {
            None
        };
        // GCC also withholds a cast written in a system header's macro
        // expanded in user code, which Clang reports at the expansion.
        if let Some(group) = group
            && !(gcc
                && site.length() != 0
                && self
                    .context
                    .in_system_header(self.context.first_source_vector(site)))
        {
            let wording = self.cast_wording(target, from);
            self.group_diagnostic(
                group,
                crate::translation_phases::semantic_analysis::SemanticErrorKind::PointerConstraint(
                    group,
                ),
                site,
                wording,
                None,
            );
        }
    }

    /// `-Wcast-qual`: a cast between pointer types that drops a qualifier
    /// the operand's pointed-to type has, at any level both types are
    /// pointers, or that adds one below a level that is not `const`
    /// (`char **` to `const char **`), which lets a `const` object be
    /// written without another diagnostic. Neither compiler enables it but
    /// by name.
    ///
    /// GCC (`handle_warn_cast_qual` in `c-typeck.cc`) compares each
    /// pointed-to type's qualifiers, `restrict` and `_Atomic` included, an
    /// array's never, while both types are pointers, and reports at the
    /// cast; only when nothing is dropped and the innermost types agree does
    /// it look for an added one. Clang (`DiagnoseCastQual` and
    /// `CastsAwayConstness` in `SemaCast.cpp`) also unwraps arrays to their
    /// element's qualifiers, counts `const`, `volatile` and `restrict`, and
    /// reports at the operand, warning only while each level unwrapped two
    /// pointers or two arrays of one bound. Each withholds the warning where
    /// its place is in a system header, unless `-Wsystem-headers` asks.
    /// C99: §6.5.4p3, p. 81; PDF p. 93 (a pointer cast needs no
    /// qualifiers in common); §6.7.3p5, p. 109; PDF p. 121 (writing a
    /// `const` object through a non-`const` lvalue is undefined).
    pub(in crate::translation_phases::semantic_analysis) fn cast_qual_warning(
        &mut self,
        target: TypeId,
        from: TypeId,
        cast: &'tu Expression<'tu>,
        operand: &'tu Expression<'tu>,
    ) {
        let group = DiagnosticGroup::CastQual;
        let site = crate::translation_phases::Context::first_token_vector(cast.source_vectors);
        if self.pointer_target(target).is_none()
            || self.pointer_target(from).is_none()
            || self.context.group_severity(group, site).is_none()
        {
            return;
        }
        let gcc = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Gcc;
        let (text, site) = if gcc {
            let Some(text) = self.gcc_cast_qual(target, from) else {
                return;
            };
            (text, site)
        } else {
            let Some(text) = self.clang_cast_qual(target, from) else {
                return;
            };
            (
                text,
                crate::translation_phases::Context::first_token_vector(operand.source_vectors),
            )
        };
        // GCC also withholds a cast a system header's macro spells, unless
        // `-Wsystem-headers` asks; Clang goes by the operand's place, which a
        // system macro's argument leaves in the user's code.
        if gcc
            && !self.context.configuration.system_header_warnings()
            && self.context.spelled_in_system_header(site)
        {
            return;
        }
        let name = self.context.string_cache.intern(text);
        self.group_diagnostic(
            group,
            crate::translation_phases::semantic_analysis::SemanticErrorKind::CastQual,
            site,
            Some(name),
            None,
        );
    }

    /// GCC's words for what the cast from `from` to `target` drops or
    /// adds, if anything (`handle_warn_cast_qual`).
    fn gcc_cast_qual(&self, target: TypeId, from: TypeId) -> Option<&'s str> {
        let qualifiers = |ty: TypeId| -> TypeQualifiers {
            let mut qualifiers = ty.qualifiers & Self::CAST_QUALIFIERS;
            if matches!(self.types.nodes[ty.index], TypeKind::Atomic(_)) {
                qualifiers |= TypeQualifiers::ATOMIC;
            }
            // GCC's array types carry no qualifiers of their own.
            if matches!(self.types.nodes[ty.index], TypeKind::Array(..)) {
                TypeQualifiers::empty()
            } else {
                qualifiers
            }
        };
        let (mut to, mut of) = (target, from);
        let mut discarded = TypeQualifiers::empty();
        let mut added = TypeQualifiers::empty();
        while let (Some(inner_to), Some(inner_of)) =
            (self.pointer_target(to), self.pointer_target(of))
        {
            (to, of) = (inner_to, inner_of);
            let functions = matches!(self.types.nodes[to.index], TypeKind::Function { .. })
                && matches!(self.types.nodes[of.index], TypeKind::Function { .. });
            if functions {
                added |= qualifiers(to) - qualifiers(of);
            } else {
                discarded |= qualifiers(of) - qualifiers(to);
            }
        }
        let arena = self.scratch;
        if !discarded.is_empty() {
            return Some(crate::diagnostics::format_in!(
                arena,
                "cast discards '{}' qualifier from pointer target type",
                self.gcc_qualifier_words(discarded)
            ));
        }
        if !added.is_empty() {
            return Some(crate::diagnostics::format_in!(
                arena,
                "cast adds '{}' qualifier to function type",
                self.gcc_qualifier_words(added)
            ));
        }
        // A cast that adds a qualifier below a level that is not `const`,
        // between types that agree once unqualified, and only to a pointer
        // to a pointer.
        // GCC's `_Atomic` is a qualifier, so `TYPE_MAIN_VARIANT` drops it.
        if self.types.non_atomic(to).unqualified() != self.types.non_atomic(of).unqualified()
            || self
                .pointer_target(target)
                .and_then(|inner| self.pointer_target(inner))
                .is_none()
        {
            return None;
        }
        let (mut to, mut of) = (target, from);
        let mut constant = self
            .pointer_target(target)
            .is_some_and(|inner| inner.qualifiers.contains(TypeQualifiers::CONST));
        while let (Some(inner_to), Some(inner_of)) =
            (self.pointer_target(to), self.pointer_target(of))
        {
            (to, of) = (inner_to, inner_of);
            if !(qualifiers(to) - qualifiers(of)).is_empty() && !constant {
                return Some(crate::diagnostics::format_in!(
                    arena,
                    "to be safe all intermediate pointers in cast from '{}' to '{}' must be \
                     'const' qualified",
                    self.type_spelling(from, true)?,
                    self.type_spelling(target, true)?
                ));
            }
            if constant {
                constant = to.qualifiers.contains(TypeQualifiers::CONST);
            }
        }
        None
    }

    /// Clang's words for what the cast from `from` to `target` casts away,
    /// if anything: `CastsAwayConstness` in `SemaCast.cpp`, which compares
    /// each level's qualifiers (an array's are its elements') and warns only
    /// while every level so far unwrapped two pointers or two arrays of one
    /// bound (`CACK_Similar`), as `DiagnoseCastQual` asks.
    fn clang_cast_qual(&self, target: TypeId, from: TypeId) -> Option<&'s str> {
        let qualifiers = |mut ty: TypeId| -> TypeQualifiers {
            let mut qualifiers = ty.qualifiers & Self::CAST_QUALIFIERS;
            while let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
                ty = element;
                qualifiers |= ty.qualifiers & Self::CAST_QUALIFIERS;
            }
            qualifiers
        };
        let arena = self.scratch;
        let (mut to, mut of) = (target, from);
        let (mut previous_to, mut previous_of) = (target, from);
        let mut offending = (target, from);
        let mut worst = CastLevel::Similar;
        let mut all_const = true;
        while let Some(kind) = self.clang_cast_level(&mut of, &mut to) {
            worst = worst.max(kind);
            let (to_qualifiers, of_qualifiers) = (qualifiers(to), qualifiers(of));
            if to_qualifiers != of_qualifiers {
                let dropped = of_qualifiers - to_qualifiers;
                if !dropped.is_empty() || !all_const {
                    if worst != CastLevel::Similar {
                        return None;
                    }
                    if !dropped.is_empty() {
                        offending = (previous_to, previous_of);
                    }
                    let what = match (
                        dropped.contains(TypeQualifiers::CONST),
                        dropped.contains(TypeQualifiers::VOLATILE),
                    ) {
                        | (true, true) => "drops const and volatile qualifiers",
                        | (true, false) => "drops const qualifier",
                        | (false, true) => "drops volatile qualifier",
                        | (false, false) => {
                            return Some(crate::diagnostics::format_in!(
                                arena,
                                "cast from '{}' to '{}' must have all intermediate pointers const \
                                 qualified to be safe",
                                self.type_spelling(from, false)?,
                                self.type_spelling(target, false)?
                            ));
                        },
                    };
                    return Some(crate::diagnostics::format_in!(
                        arena,
                        "cast from '{}' to '{}' {what}",
                        self.type_spelling(offending.1, false)?,
                        self.type_spelling(offending.0, false)?
                    ));
                }
            }
            if all_const && !to_qualifiers.contains(TypeQualifiers::CONST) {
                all_const = false;
                offending = (previous_to, previous_of);
            }
            (previous_to, previous_of) = (to, of);
        }
        None
    }

    /// One level of `unwrapCastAwayConstnessLevel`: two pointers, or two
    /// arrays of one bound, unwrap as similar; another pointer or array
    /// against a pointer or array unwraps too, and says so; then the
    /// arrays left at the source are unwrapped against what the target
    /// has, a pointer's own qualifiers going to what it points to. `None`
    /// once either is neither. `_Atomic` types are neither.
    fn clang_cast_level(&self, of: &mut TypeId, to: &mut TypeId) -> Option<CastLevel> {
        use crate::translation_phases::semantic_analysis::types::ArrayBound;
        #[derive(PartialEq)]
        enum Shape {
            Pointer,
            Array,
        }
        let shape = |ty: TypeId| match self.types.nodes[ty.index] {
            | TypeKind::Pointer(_) => Some(Shape::Pointer),
            | TypeKind::Array(_, ArrayBound::Constant(_) | ArrayBound::Incomplete) =>
                Some(Shape::Array),
            | _ => None,
        };
        // The pointed-to type, or the element with the array's own
        // qualifiers (`getAsArrayType`).
        let unwrap = |ty: TypeId| match self.types.nodes[ty.index] {
            | TypeKind::Pointer(inner) => inner,
            | TypeKind::Array(element, _) => element.qualified(ty.qualifiers),
            | _ => ty,
        };
        // `UnwrapSimilarArrayTypes`: arrays of one constant bound, or both
        // of unknown bound.
        let similar_arrays = |of: &mut TypeId, to: &mut TypeId| {
            while let (TypeKind::Array(_, left), TypeKind::Array(_, right)) =
                (self.types.nodes[of.index], self.types.nodes[to.index])
            {
                match (left, right) {
                    | (ArrayBound::Constant(a), ArrayBound::Constant(b)) if a == b => {},
                    | (ArrayBound::Incomplete, ArrayBound::Incomplete) => {},
                    | _ => return,
                }
                (*of, *to) = (unwrap(*of), unwrap(*to));
            }
        };
        similar_arrays(of, to);
        let mut kind = match (shape(*of)?, shape(*to)?) {
            | (Shape::Pointer, Shape::Pointer) => CastLevel::Similar,
            | (left, right) if left == right => CastLevel::SimilarKind,
            | _ => CastLevel::Incoherent,
        };
        (*of, *to) = (unwrap(*of), unwrap(*to));
        loop {
            similar_arrays(of, to);
            if shape(*of) != Some(Shape::Array) {
                break;
            }
            let Some(right) = shape(*to) else {
                break;
            };
            if right != Shape::Array {
                kind = CastLevel::Incoherent;
            } else if kind != CastLevel::Incoherent {
                kind = CastLevel::SimilarKind;
            }
            let pointer = *to;
            *of = unwrap(*of);
            *to = unwrap(pointer).qualified(pointer.qualifiers & Self::CAST_QUALIFIERS);
        }
        Some(kind)
    }

    /// GCC's `%v` for `qualifiers`, in the order of its words for a
    /// conversion that discards some.
    fn gcc_qualifier_words(&self, qualifiers: TypeQualifiers) -> &'s str {
        let mut words = crate::util::bump::ArenaString::new_in(self.scratch);
        for (flag, word) in [
            (TypeQualifiers::ATOMIC, "_Atomic"),
            (TypeQualifiers::CONST, "const"),
            (TypeQualifiers::VOLATILE, "volatile"),
            (TypeQualifiers::RESTRICT, "restrict"),
        ] {
            if qualifiers.contains(flag) {
                if !words.is_empty() {
                    words.push(' ');
                }
                words.push_str(word);
            }
        }
        words.into_str()
    }

    /// Clang's `-Wstring-plus-int`: a string literal, unparenthesized, plus
    /// a value of an integer or enumerated type, which a reader may take
    /// for concatenation, whatever the value (`diagnoseStringPlusInt` in
    /// `SemaExpr.cpp`), at the `+`, with a note there. GCC has no such
    /// warning.
    /// C99: §6.5.6p8, pp. 82-83; PDF pp. 94-95 (adding an integer to a
    /// pointer).
    pub(in crate::translation_phases::semantic_analysis) fn string_plus_int(
        &mut self,
        e: &'tu Expression<'tu>,
        operator: crate::translation_phases::parsing::syntax::BinaryOperator,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
    ) {
        if operator != crate::translation_phases::parsing::syntax::BinaryOperator::Addition
            || self.context.configuration.compiler_identity().rules()
                != crate::configuration::RuleSet::Clang
        {
            return;
        }
        let string = |info: ExpressionInfo<'tu>| {
            matches!(
                info.expression.kind,
                crate::translation_phases::parsing::syntax::ExpressionType::StringLiteral(_)
            )
        };
        let index = if string(left) {
            right
        } else if string(right) {
            left
        } else {
            return;
        };
        let ty = self.types.non_atomic(index.ty);
        if self.integer_type(ty).is_none() {
            return;
        }
        let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
        let group = DiagnosticGroup::StringPlusInt;
        if self.context.group_severity(group, site).is_none() {
            return;
        }
        let Some(spelling) = self.type_spelling(ty.unqualified(), false) else {
            return;
        };
        let words = crate::diagnostics::format_in!(
            self.scratch,
            "adding '{spelling}' to a string does not append to the string"
        );
        let name = self.context.string_cache.intern(words);
        self.group_diagnostic(
            group,
            crate::translation_phases::semantic_analysis::SemanticErrorKind::StringPlusInt,
            site,
            Some(name),
            Some(site),
        );
    }

    /// Whether TCC is reading a static object's initializer (or anything
    /// else outside a function), whose values it only folds, generating no
    /// code and so no cast warnings (`STATIC_DATA_WANTED` in `tccgen.c`).
    /// C99: §6.7.8 paragraph 4, p. 125; PDF p. 137.
    fn tcc_static_data(&self) -> bool {
        self.functions.current.is_none()
            || self.functions.initializer.is_some_and(|binding| {
                !matches!(
                    self.bindings[binding].duration,
                    crate::translation_phases::semantic_analysis::Duration::Automatic
                )
            })
    }

    /// Whether `expression` is an address constant, possibly inside casts,
    /// as GCC's `TREE_CONSTANT` finds `(int)(long)&x`.
    /// C99: §6.6 paragraph 9, p. 96; PDF p. 108.
    fn casts_address_constant(&self, mut expression: &'tu Expression<'tu>) -> bool {
        use crate::translation_phases::parsing::syntax::ExpressionType as E;
        loop {
            let info = self.expression_info(expression);
            if info.constant == super::ConstantClass::Address || info.folded_address() {
                return true;
            }
            match expression.kind {
                | E::Parenthesized { expression: inner }
                | E::Cast {
                    operand_expression: inner,
                    ..
                } => expression = inner,
                | _ => return false,
            }
        }
    }

    /// Clang's `-Wliteral-conversion` (`DiagnoseFloatingImpCast`): a
    /// floating literal, possibly signed and parenthesized, whose implicit
    /// conversion to an integer type is out of its range ("is undefined") or
    /// drops a fraction, or that converts to `_Bool` from a value other
    /// than 0 or 1. GCC reports only an out-of-range conversion, and only in
    /// a static initializer (`-Woverflow`, beside the static value it
    /// folds). Clang checks only a builtin integer type, not an enumeration
    /// or an atomic type. clang-cl follows Clang, TCC and MSVC GCC
    /// ([`crate::configuration::CompilerConfiguration::float_conversion_rules`]).
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55; §6.3.1.2 paragraph 1,
    /// p. 43; PDF p. 55.
    pub(in crate::translation_phases::semantic_analysis) fn literal_conversion_warning(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
    ) {
        self.checked_literal_conversion(target, source, false);
    }

    /// [`Self::literal_conversion_warning`], `anywhere` for a check Clang
    /// makes as it builds the expression (a `?:` condition,
    /// `ActOnConditionalOp`), in an operand it does not evaluate or an
    /// association a `_Generic` does not select too.
    fn checked_literal_conversion(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        anywhere: bool,
    ) {
        use crate::translation_phases::{
            parsing::syntax::{
                Constant,
                ExpressionType as E,
                UnaryOperator,
            },
            preprocessing::FloatTokenType,
        };
        // Clang checks builtin integer targets only, not an enumeration or
        // an atomic type, not where a system macro wrote the context, and
        // not in an operand it never evaluates, which no full expression's
        // walk reaches (`Sema::CheckImplicitConversions`); the walk steps
        // into the association a `_Generic` selects alone, which waits for
        // the selection ([`Self::warn_if_selected`]).
        let clang = self.implicit_conversions.clang;
        if self.context.configuration.float_conversion_rules() == crate::configuration::RuleSet::Gcc
            || !matches!(self.types.nodes[target.index], TypeKind::Scalar(_))
            || self.integer_type(target).is_none()
            || self.conversion_in_system_macro()
        {
            return;
        }
        let mut literal = source.expression;
        // Where the warning points: the converted operand, or the
        // association a generic selection selects.
        let mut place = source.expression.source_vectors;
        let mut signed = false;
        loop {
            match literal.kind {
                | E::Parenthesized { expression } => literal = expression,
                // Clang's `IgnoreParens` steps into the association a
                // generic selection selects.
                | E::Generic(generic) => match self.selected_association(generic) {
                    | Some(selected) => {
                        literal = selected;
                        place = selected.source_vectors;
                    },
                    | None => break,
                },
                | E::Unary {
                    operator: UnaryOperator::Plus | UnaryOperator::Minus,
                    operand_expression,
                } if !signed => {
                    signed = true;
                    literal = operand_expression;
                },
                | _ => break,
            }
        }
        if !matches!(literal.kind, E::Constant(Constant::Float(_))) {
            return;
        }
        let (value, integral) = match (source.floating(), source.binary128()) {
            | (Some(value), _) => (
                FloatTokenType::LongDouble(value.real),
                integral_x87(value.real),
            ),
            | (_, Some(value)) => (
                FloatTokenType::Float128(value.real),
                match value.real.class() {
                    | crate::binary128::Class::Zero => !value.real.is_negative(),
                    | crate::binary128::Class::Finite {
                        exponent,
                        significand,
                    } =>
                        exponent >= 0
                            || exponent > -128
                                && significand & ((1_u128 << exponent.unsigned_abs()) - 1) == 0,
                    | _ => false,
                },
            ),
            | _ => return,
        };
        let Some((stored, out_of_range)) = self.saturated_float_cast(target, value, None) else {
            return;
        };
        let bool_target = matches!(
            self.types.nodes[self.types.non_atomic(target).index],
            TypeKind::Scalar(Scalar::Bool)
        );
        // `_Bool` keeps a 0 or a 1 exactly.
        let exact = if bool_target {
            let int = self.types.scalar(Scalar::Int);
            integral
                && self
                    .float_cast(int, value)
                    .is_some_and(|v| v.value == stored.value)
        } else {
            integral
        };
        // Clang names the types as its diagnostics print them, and the
        // literal's value with as many digits as its type holds
        // (`DiagnoseFloatingImpCast`).
        let (Some(from), Some(to)) = (
            self.type_spelling(source.ty.unqualified(), false),
            self.type_spelling(target.unqualified(), false),
        ) else {
            return;
        };
        if exact && !out_of_range {
            return;
        }
        let mut written = crate::util::bump::ArenaString::new_in(self.scratch);
        let precision = self.clang_float_digits(source.ty);
        if let Some(value) = source.floating() {
            super::super::implicit_conversions::append_float_text(
                &mut written,
                value.real,
                precision,
                self.scratch,
            );
        } else if let Some(value) = source.binary128() {
            // A binary128 literal, as Clang prints its own value.
            super::super::implicit_conversions::append_binary128_text(
                &mut written,
                value.real.to_bits(),
                precision,
                self.scratch,
            );
        }
        let text = if out_of_range {
            crate::diagnostics::format_in!(
                self.scratch,
                "implicit conversion of out of range value from '{from}' to '{to}' is undefined"
            )
        } else if bool_target {
            crate::diagnostics::format_in!(
                self.scratch,
                "implicit conversion from '{from}' to '{to}' changes value from {written} to {}",
                if stored.is_zero() { "false" } else { "true" }
            )
        } else {
            crate::diagnostics::format_in!(
                self.scratch,
                "implicit conversion from '{from}' to '{to}' changes value from {written} to {}",
                self.wide.display(stored)
            )
        };
        if clang && !anywhere && self.in_unevaluated_operand() {
            return;
        }
        let text = self.context.string_cache.intern(text);
        let kind =
            crate::translation_phases::semantic_analysis::SemanticErrorKind::LiteralConversion(
                text,
            );
        // Clang reports it whether or not its graph reaches the code (no
        // `DiagRuntimeBehavior`), but only in the association a `_Generic`
        // selects, which waits for the selection; a statement expression's
        // statements are full expressions of their own, which the
        // selections around it do not hold.
        if clang && !anywhere && self.functions.generic_selections != 0 {
            self.hold_selected_warning(DiagnosticGroup::LiteralConversion, kind, place);
        } else {
            self.group_diagnostic(DiagnosticGroup::LiteralConversion, kind, place, None, None);
        }
    }

    /// Diagnoses suspicious but valid C null pointer constants. Parentheses
    /// do not change whether the expression was a literal.
    /// C99: §6.3.2.3p3, p. 47; PDF p. 59.
    pub(super) fn null_conversion_warning(
        &mut self,
        info: ExpressionInfo<'tu>,
        comparison: bool,
        site: SourceVectors,
    ) {
        use crate::translation_phases::parsing::syntax::{
            Constant,
            ExpressionType as E,
        };
        let mut expression = info.expression;
        while let E::Parenthesized { expression: inner } = expression.kind {
            expression = inner;
        }
        if comparison && matches!(expression.kind, E::Constant(Constant::Char(_))) {
            self.pointer_diagnostic(DiagnosticGroup::PointerCompare, site);
        } else if !comparison
            && !self.nullptr_type(info.ty)
            && !matches!(expression.kind, E::Constant(Constant::Integer(_)))
            && !matches!(self.types.nodes[info.ty.index], TypeKind::Pointer(_))
        {
            self.pointer_diagnostic(
                DiagnosticGroup::NonLiteralNullConversion,
                expression.source_vectors,
            );
        }
    }

    /// Diagnoses implicit Boolean conversion while retaining the operand's
    /// type; truth contexts need no synthetic cast. `site` is the token each
    /// compiler takes the conversion's location from: `!`, `&&`, `?` or the
    /// condition's first token.
    /// C99: §6.3.1.2p1, p. 43; PDF p. 55.
    pub(super) fn boolean_conversion_warning(
        &mut self,
        info: ExpressionInfo<'tu>,
        site: SourceVectors,
    ) {
        if self.nullptr_type(info.ty) {
            self.pointer_diagnostic(
                DiagnosticGroup::NullConversion,
                info.expression.source_vectors,
            );
        } else if self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
        {
            self.bool_conversion_nonnull(info.expression, site);
        } else {
            self.gcc_address_warning(info.expression, Some(site));
        }
    }

    /// [`Self::boolean_conversion_warning`] of an operand taken as a truth
    /// value (a condition, or an operand of `!`, `&&` or `||`), and Clang's
    /// `-Wliteral-conversion` of a floating literal there other than 0 or 1,
    /// which Clang gives whether or not the code runs; a `?:` condition's
    /// (`conditional`) also in an operand Clang does not evaluate.
    /// C99: §6.3.1.2 paragraph 1, p. 43; PDF p. 55.
    pub(in crate::translation_phases::semantic_analysis) fn truth_value_warning(
        &mut self,
        info: ExpressionInfo<'tu>,
        site: SourceVectors,
        conditional: bool,
    ) {
        self.boolean_conversion_warning(info, site);
        // Only where a constant check may warn, as not under `-w`.
        if self.implicit_conversions.constant {
            let bool_type = self.types.scalar(Scalar::Bool);
            self.checked_literal_conversion(bool_type, info, conditional);
        }
    }

    /// [`Self::boolean_conversion_warning`] for a conversion to `_Bool`, whose
    /// location GCC does not take from the expression, so a macro around it
    /// changes nothing.
    /// C99: §6.3.1.2p1, p. 43; PDF p. 55.
    fn conversion_to_bool_warning(&mut self, info: ExpressionInfo<'tu>) {
        if self.nullptr_type(info.ty) {
            self.boolean_conversion_warning(info, info.expression.source_vectors);
        } else if self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
        {
            // Clang's context location: the declarator, the assignment's
            // operator, the call or the `return`.
            let context = if self.conversion_context.length() == 0 {
                info.expression.source_vectors
            } else {
                self.conversion_context
            };
            self.boolean_conversion_warning(
                info,
                crate::translation_phases::Context::first_token_vector(context),
            );
        } else {
            self.gcc_address_warning(info.expression, None);
        }
    }

    /// GCC's `-Waddress` on a truth value, which walks a conditional's arms:
    /// `c_common_truthvalue_conversion` reports the address of a declaration
    /// wherever it is written, and `maybe_warn_for_null_address` the rest of
    /// what [`Self::gcc_known_address`] finds, unless `site`, the conversion's
    /// location where it has one of its own, comes from a macro.
    /// C99: §6.3.1.2p1, p. 43; PDF p. 55; §6.5.3.2p3, pp. 78-79; PDF pp. 90-91.
    pub(super) fn gcc_address_warning(
        &mut self,
        e: &'tu Expression<'tu>,
        site: Option<SourceVectors>,
    ) {
        use crate::translation_phases::parsing::syntax::ExpressionType as E;
        let e = Self::without_parentheses(e);
        if let E::Conditional(c) = e.kind {
            self.gcc_address_warning(c.then_expression, site);
            self.gcc_address_warning(c.else_expression, site);
            return;
        }
        let known = match self.gcc_known_address(e) {
            | GccAddress::Declaration => true,
            | GccAddress::Folded =>
                !site.is_some_and(|site| self.context.produced_by_macro_expansion(site)),
            | GccAddress::Unknown => false,
        };
        if known {
            self.pointer_diagnostic(DiagnosticGroup::PointerBoolConversion, e.source_vectors);
        }
    }

    /// What GCC's tree for the pointer value `e` shows about its address. A
    /// pointer's own value says nothing, nor does a string or a compound
    /// literal, which are no declarations; a weak entity's address can be null.
    /// C99: §6.3.2.1p3-p4, p. 46; PDF p. 58.
    fn gcc_known_address(&mut self, e: &'tu Expression<'tu>) -> GccAddress {
        use crate::translation_phases::parsing::syntax::{
            BinaryOperator as B,
            ExpressionType as E,
            UnaryOperator as U,
        };
        let e = Self::without_parentheses(e);
        let decays = {
            let info = self.expression_info(e);
            info.category == super::ValueCategory::FunctionDesignator
                || matches!(self.types.nodes[info.ty.index], TypeKind::Array(..))
        };
        match e.kind {
            | E::Identifier(_) if decays => self.gcc_declaration_address(e),
            | E::LabelAddress(_) => GccAddress::Declaration,
            | E::Unary {
                operator: U::AddressOf,
                operand_expression,
            } => self.gcc_address_of(operand_expression),
            // `*x` as a pointer is `x`, as `&*x` is.
            | E::Unary {
                operator: U::Indirection,
                operand_expression,
            } if decays => self.gcc_known_address(operand_expression),
            | E::DirectMember { .. }
            | E::IndirectMember { .. }
            | E::Binary {
                operator: B::Subscript,
                ..
            } if decays => self.gcc_address_of(e),
            | E::Binary {
                operator: B::Addition | B::Subtraction,
                left_expression,
                right_expression,
            } => self.gcc_pointer_sum(e, left_expression, right_expression),
            | E::Cast {
                operand_expression, ..
            } => self.gcc_cast_address(e, operand_expression),
            | _ => GccAddress::Unknown,
        }
    }

    /// GCC's `&x`.
    fn gcc_address_of(&mut self, x: &'tu Expression<'tu>) -> GccAddress {
        use crate::translation_phases::parsing::syntax::{
            BinaryOperator as B,
            ExpressionType as E,
            UnaryOperator as U,
        };
        let x = Self::without_parentheses(x);
        match x.kind {
            | E::Identifier(_) => self.gcc_declaration_address(x),
            | E::Unary {
                operator: U::Indirection,
                operand_expression,
            } => self.gcc_known_address(operand_expression),
            | E::Unary {
                operator: U::Real | U::Imag,
                ..
            } => GccAddress::Folded,
            | E::DirectMember { .. } | E::IndirectMember { .. } =>
                if self.gcc_constant_base(x) {
                    GccAddress::Unknown
                } else {
                    GccAddress::Folded
                },
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                right_expression,
            } => {
                let (base, index) = if self.pointer_or_array(left_expression) {
                    (left_expression, right_expression)
                } else {
                    (right_expression, left_expression)
                };
                let array = matches!(
                    self.types.nodes[self.expression_info(base).ty.index],
                    TypeKind::Array(..)
                );
                if self.gcc_constant_base(x) {
                    GccAddress::Unknown
                } else if !array && self.constant_zero(index) {
                    // GCC folds `&p[0]` to `p`.
                    self.gcc_known_address(base)
                } else {
                    GccAddress::Folded
                }
            },
            | _ => GccAddress::Unknown,
        }
    }

    /// `p + i`, `i + p` or `p - i`, which GCC keeps as a `POINTER_PLUS_EXPR`
    /// unless `i` is zero or `p` a constant, and which it lets a `void *` take
    /// out of the warning.
    fn gcc_pointer_sum(
        &mut self,
        sum: &'tu Expression<'tu>,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
    ) -> GccAddress {
        let ty = self.expression_info(sum).ty;
        let Some(target) = self.pointer_target(ty) else {
            return GccAddress::Unknown;
        };
        if self.void_target(target) {
            return GccAddress::Unknown;
        }
        let (base, offset) = if self.pointer_or_array(left) {
            (left, right)
        } else {
            (right, left)
        };
        if self.gcc_constant_pointer(base) {
            GccAddress::Unknown
        } else if self.constant_zero(offset) {
            self.gcc_known_address(base)
        } else {
            GccAddress::Folded
        }
    }

    /// A cast, which GCC strips unless it is to an integer. A sum with a known
    /// address folds into the cast's type, so `(void *)(a + 1)` is a `void *`
    /// sum and `(void *)(p + 1)` is not.
    fn gcc_cast_address(
        &mut self,
        cast: &'tu Expression<'tu>,
        operand: &'tu Expression<'tu>,
    ) -> GccAddress {
        use crate::translation_phases::parsing::syntax::{
            BinaryOperator as B,
            ExpressionType as E,
        };
        let ty = self.expression_info(cast).ty;
        let Some(target) = self.pointer_target(ty) else {
            return GccAddress::Unknown;
        };
        let inner = Self::without_parentheses(operand);
        if self.void_target(target)
            && let E::Binary {
                operator: B::Addition | B::Subtraction,
                left_expression,
                right_expression,
            } = inner.kind
        {
            let base = if self.pointer_or_array(left_expression) {
                left_expression
            } else {
                right_expression
            };
            if matches!(
                self.gcc_known_address(base),
                GccAddress::Declaration | GccAddress::Folded
            ) {
                return GccAddress::Unknown;
            }
        }
        match self.gcc_known_address(operand) {
            | GccAddress::Declaration | GccAddress::Folded => GccAddress::Folded,
            | GccAddress::Unknown => GccAddress::Unknown,
        }
    }

    fn gcc_declaration_address(&mut self, name: &'tu Expression<'tu>) -> GccAddress {
        match self.expression_info(name).binding {
            | Some(binding) if self.declared_weak(binding) => GccAddress::Unknown,
            | Some(_) => GccAddress::Declaration,
            | None => GccAddress::Unknown,
        }
    }

    /// Whether the object a member or element chain ends in is `*p` with `p`
    /// constant, as in `offsetof`'s `&((struct S *)0)->x`: GCC's
    /// `build_unary_op` folds that address to a constant (`fold_offsetof`), so
    /// nothing is left to warn about.
    /// C99: §7.17p3, p. 254; PDF p. 266.
    fn gcc_constant_base(&self, mut x: &'tu Expression<'tu>) -> bool {
        use crate::translation_phases::parsing::syntax::{
            BinaryOperator as B,
            ExpressionType as E,
            UnaryOperator as U,
        };
        loop {
            x = Self::without_parentheses(x);
            match x.kind {
                | E::DirectMember {
                    base_expression, ..
                } => x = base_expression,
                | E::IndirectMember {
                    base_expression, ..
                } => return self.gcc_constant_pointer(base_expression),
                | E::Unary {
                    operator: U::Indirection,
                    operand_expression,
                } => return self.gcc_constant_pointer(operand_expression),
                | E::Binary {
                    operator: B::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    let (base, index) = if self.pointer_or_array(left_expression) {
                        (left_expression, right_expression)
                    } else {
                        (right_expression, left_expression)
                    };
                    if matches!(
                        self.types.nodes[self.expression_info(base).ty.index],
                        TypeKind::Array(..)
                    ) {
                        x = base;
                    } else {
                        return self.gcc_constant_pointer(base)
                            && self.expression_info(index).integer.is_some();
                    }
                },
                | _ => return false,
            }
        }
    }

    /// A pointer whose value is an integer constant, through casts and sums.
    fn gcc_constant_pointer(&self, e: &'tu Expression<'tu>) -> bool {
        use crate::translation_phases::parsing::syntax::{
            BinaryOperator as B,
            ExpressionType as E,
        };
        let e = Self::without_parentheses(e);
        match e.kind {
            | E::Cast {
                operand_expression, ..
            } => self.gcc_constant_pointer(operand_expression),
            | E::Binary {
                operator: B::Addition | B::Subtraction,
                left_expression,
                right_expression,
            } if self.pointer_or_array(left_expression)
                || self.pointer_or_array(right_expression) =>
                self.gcc_constant_pointer(left_expression)
                    && self.gcc_constant_pointer(right_expression),
            | _ => self.expression_info(e).integer.is_some(),
        }
    }

    fn pointer_or_array(&self, e: &'tu Expression<'tu>) -> bool {
        matches!(
            self.types.nodes[self.expression_info(e).ty.index],
            TypeKind::Pointer(_) | TypeKind::Array(..)
        )
    }

    fn constant_zero(&self, e: &'tu Expression<'tu>) -> bool {
        self.expression_info(e)
            .integer
            .is_some_and(super::Integer::is_zero)
    }

    /// The sole conversion-constraint classifier. Callers first test standard
    /// assignment compatibility, including null pointers and pointer-to-bool.
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104.
    fn pointer_conversion_violation(
        &mut self,
        to: TypeId,
        from: TypeId,
    ) -> Option<DiagnosticGroup> {
        match (self.pointer_target(to), self.pointer_target(from)) {
            | (Some(to), Some(from)) => {
                if (self.void_target(to) && self.function_target(from))
                    || (self.function_target(to) && self.void_target(from))
                {
                    return None;
                }
                if self.function_target(to) && self.function_target(from) {
                    return Some(DiagnosticGroup::IncompatibleFunctionPointerTypes);
                }
                // Immediate qualifiers are a qualifier diagnostic only if the
                // unqualified types are compatible; unrelated types stay
                // errors. A difference in a deeper level's qualifiers is
                // Clang's nested qualifier diagnostic, and GCC's
                // incompatible pointer types (`char **` from `const char
                // **`). C99: §6.7.5.1 paragraph 2, p. 115; PDF p. 127.
                let gcc = self.context.configuration.compiler_identity()
                    == crate::configuration::CompilerIdentity::Gcc;
                let nested = !gcc && self.targets_without_qualifiers(to, from);
                if self.pointer_compatible(to, from, true) || nested {
                    // GCC files a qualifier lost from an array's elements
                    // under an option of its own. C99: §6.7.3 paragraph 8,
                    // p. 109; PDF p. 121.
                    if gcc && matches!(self.types.nodes[from.index], TypeKind::Array(..)) {
                        return Some(DiagnosticGroup::DiscardedArrayQualifiers);
                    }
                    return Some(DiagnosticGroup::PointerQualifiers);
                }
                if self.pointer_signedness(to, from) {
                    return Some(DiagnosticGroup::PointerSign);
                }
                Some(DiagnosticGroup::IncompatiblePointerTypes)
            },
            | (Some(_), None) if self.integer_type(from).is_some() =>
                Some(DiagnosticGroup::IntConversion),
            | (None, Some(_)) if self.integer_type(to).is_some() =>
                Some(DiagnosticGroup::IntConversion),
            | _ => None,
        }
    }

    /// Accepts only scalar pointer comparisons. Other invalid operands retain
    /// the existing error and recovered unknown result. Clang underlines
    /// both operands of what it reports.
    /// C99: §6.5.9p2, p. 86; PDF p. 98; §6.5.8p2, p. 85; PDF p. 97.
    pub(super) fn pointer_comparison(
        &mut self,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
        lt: TypeId,
        rt: TypeId,
        equality: bool,
        source: SourceVectors,
    ) -> bool {
        let operands = [
            left.expression.source_vectors,
            right.expression.source_vectors,
        ];
        self.with_highlights(operands, |analyzer| {
            analyzer.compare_pointers(left, right, (lt, rt), equality, source)
        })
    }

    /// [`Self::pointer_comparison`] of operands of types `lt` and `rt`.
    fn compare_pointers(
        &mut self,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
        (lt, rt): (TypeId, TypeId),
        equality: bool,
        source: SourceVectors,
    ) -> bool {
        if let (Some(lp), Some(rp)) = (self.pointer_target(lt), self.pointer_target(rt)) {
            let compatible = self.pointer_compatible(lp, rp, equality);
            let ordered_functions =
                !equality && self.function_target(lp) && self.function_target(rp);
            if ordered_functions {
                // Clang emits this independently of a distinct-type warning.
                self.pointer_diagnostic(DiagnosticGroup::OrderedCompareFunctionPointers, source);
            }
            if equality
                && ((self.void_target(lp) && self.function_target(rp))
                    || (self.function_target(lp) && self.void_target(rp)))
            {
                // GCC's words (`build_binary_op` in GCC's `c-typeck.cc`).
                if self.gcc_pointer_rules() {
                    self.gcc_pointer_pedwarn(
                        "ISO C forbids comparison of 'void *' with function pointer",
                        source,
                    );
                } else {
                    self.report_extension_since(
                        "equality comparison between function pointer and void pointer",
                        FeatureOrigin::Gnu,
                        source,
                    );
                }
            } else if !compatible {
                let group = DiagnosticGroup::CompareDistinctPointerTypes;
                // Spell the types only for a warning that will be given.
                let wording = self
                    .context
                    .group_severity(group, source)
                    .and_then(|_| self.pointer_mismatch_wording(false, lt, rt));
                self.group_diagnostic(
                    group,
                    crate::translation_phases::semantic_analysis::SemanticErrorKind::PointerConstraint(
                        group,
                    ),
                    source,
                    wording,
                    None,
                );
            } else if !ordered_functions {
                self.report_extension_since(
                    "comparison of function or void pointers",
                    FeatureOrigin::Gnu,
                    source,
                );
            }
            self.convert(right.expression, lt, ConversionKind::Assignment);
            return true;
        }
        let (integer, pointer) =
            if self.pointer_target(lt).is_some() && self.integer_type(rt).is_some() {
                (right, lt)
            } else if self.pointer_target(rt).is_some() && self.integer_type(lt).is_some() {
                (left, rt)
            } else {
                return false;
            };
        if !equality && self.null_pointer_constant(integer) {
            self.report_extension_since(
                "ordered comparison between pointer and zero",
                FeatureOrigin::Gnu,
                source,
            );
        } else {
            self.pointer_diagnostic(
                if equality {
                    DiagnosticGroup::PointerIntegerCompare
                } else {
                    DiagnosticGroup::OrderedPointerIntegerCompare
                },
                source,
            );
        }
        self.convert(integer.expression, pointer, ConversionKind::Assignment);
        true
    }

    /// The result type of conditional arms that are a pointer pair or a
    /// pointer and an integer, after null pointer constants have chosen the
    /// other arm's type; `None` for every other pairing. As in Clang, a
    /// void/object pair yields `void *`, compatible targets yield their
    /// composite, and both carry the union of the targets' qualifiers. The
    /// rest violate the constraint, which Clang reports as a warning:
    /// mismatched targets yield an unqualified `void *` and an integer arm
    /// converts to the pointer arm's type. GCC pairs `void *` with a
    /// function pointer as with an object pointer, reporting it under
    /// `-pedantic` at `colon`, the `:` its reports point at.
    /// C99: §6.5.15p3,p6, pp. 90-91; PDF pp. 102-103.
    pub(super) fn conditional_pointers(
        &mut self,
        lt: TypeId,
        rt: TypeId,
        source: SourceVectors,
        colon: SourceVectors,
    ) -> Option<TypeId> {
        let (lp, rp) = match (self.pointer_target(lt), self.pointer_target(rt)) {
            | (Some(lp), Some(rp)) => (lp, rp),
            | (Some(_), None) | (None, Some(_)) => {
                let (pointer, integer) = if self.pointer_target(lt).is_some() {
                    (lt, rt)
                } else {
                    (rt, lt)
                };
                _ = self.integer_type(integer)?;
                self.pointer_diagnostic(DiagnosticGroup::ConditionalTypeMismatch, source);
                return Some(pointer);
            },
            | (None, None) => return None,
        };
        // Array element qualifiers stay part of the target here: Clang
        // reports `int (*)[3]` against `const int (*)[3]` as a mismatch.
        let target = if self.void_target(lp) && !self.function_target(rp) {
            lp
        } else if self.void_target(rp) && !self.function_target(lp) {
            rp
        } else if self.gcc_pointer_rules() && (self.void_target(lp) || self.void_target(rp)) {
            // `build_conditional_expr` in GCC's `c-typeck.cc`.
            self.gcc_pointer_pedwarn(
                "ISO C forbids conditional expr between 'void *' and function pointer",
                colon,
            );
            if self.void_target(lp) { lp } else { rp }
        } else if self.types.unanalyzed(lp) || self.types.unanalyzed(rp) {
            lp
        } else if let Some(composite) = self.types.composite(lp.unqualified(), rp.unqualified()) {
            composite
        } else if let Some(merged) = self.gnu_qualified_arrays(lp, rp, colon) {
            merged
        } else {
            // GCC 14 reports it under `-Wincompatible-pointer-types`, an
            // error from C99.
            let group = if self.context.configuration.compiler_identity()
                == crate::configuration::CompilerIdentity::Gcc
            {
                DiagnosticGroup::GccConditionalPointerMismatch
            } else {
                DiagnosticGroup::PointerTypeMismatch
            };
            // Spell the types only for a diagnostic that will be given.
            let wording = self
                .context
                .group_severity(group, source)
                .and_then(|_| self.pointer_mismatch_wording(true, lt, rt));
            self.group_diagnostic(
                group,
                crate::translation_phases::semantic_analysis::SemanticErrorKind::PointerConstraint(
                    group,
                ),
                source,
                wording,
                None,
            );
            let void = self.types.scalar(Scalar::Void);
            return Some(self.types.intern(TypeKind::Pointer(void)));
        };
        Some(self.types.intern(TypeKind::Pointer(
            target.qualified(lp.qualifiers | rp.qualifiers),
        )))
    }

    /// GCC's `-Wpedantic` report before C23 of the pointers `left` and
    /// `right` to arrays whose elements differ only in qualifiers, which it
    /// converts, compares and subtracts as C23 does (`comp_target_types` in
    /// GCC's `c-typeck.cc`). Before C23 such arrays are not compatible,
    /// since their element types are not; Clang reports a mismatch instead.
    /// C99: §6.7.3 paragraph 8, p. 109; PDF p. 121; §6.7.5.2 paragraph 6,
    /// p. 117; PDF p. 129.
    pub(in crate::translation_phases::semantic_analysis) fn gcc_array_qualifier_pedwarn(
        &mut self,
        left: TypeId,
        right: TypeId,
        at: SourceVectors,
    ) {
        if self.gcc_pointer_rules()
            && self.context.configuration.standard() < crate::configuration::CStandard::C23
            && let (Some(lp), Some(rp)) = (self.pointer_target(left), self.pointer_target(right))
            && self.differently_qualified_arrays(lp, rp)
        {
            self.gcc_pointer_pedwarn(ARRAY_QUALIFIERS_BEFORE_C23, at);
        }
    }

    /// [`Self::pointer_compatible`] for the targets `lp` and `rp` of the
    /// operands, of types `lt` and `rt`, of the comparison or subtraction
    /// `e`, with GCC's report of arrays differing in element qualifiers at
    /// its operator ([`Self::gcc_array_qualifier_pedwarn`]).
    /// C99: §6.5.6 paragraph 3, pp. 82-83; PDF pp. 94-95; §6.5.8 paragraph 2,
    /// p. 85; PDF p. 97; §6.5.9 paragraph 2, p. 86; PDF p. 98.
    pub(in crate::translation_phases::semantic_analysis) fn operand_targets_compatible(
        &mut self,
        e: &'tu Expression<'tu>,
        (lt, rt): (TypeId, TypeId),
        (lp, rp): (TypeId, TypeId),
        void: bool,
    ) -> bool {
        let compatible = self.pointer_compatible(lp, rp, void);
        if compatible {
            let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
            self.gcc_array_qualifier_pedwarn(lt, rt, operator);
        }
        compatible
    }

    /// Whether `lp` and `rp` are array types whose elements differ in
    /// qualifiers and that are compatible without them, `_Atomic` aside.
    fn differently_qualified_arrays(&mut self, lp: TypeId, rp: TypeId) -> bool {
        if !matches!(self.types.nodes[lp.index], TypeKind::Array(..))
            || !matches!(self.types.nodes[rp.index], TypeKind::Array(..))
            || self
                .types
                .composite(lp.unqualified(), rp.unqualified())
                .is_some()
        {
            return false;
        }
        let (left, right) = (
            self.types.unqualified_array(lp),
            self.types.unqualified_array(rp),
        );
        self.types.composite(left, right).is_some()
    }

    /// GCC's `-pedantic` report before C23 of a qualified `void *` `source`
    /// converted to the pointer to an array `target` whose elements have
    /// those qualifiers: it compares the `void`'s qualifiers with the
    /// array's own, which are none, and so reports them all as discarded,
    /// as a pedantic warning (`convert_for_assignment` in GCC's
    /// `c-typeck.cc`). Before C23 the array type itself is not qualified.
    /// C99: §6.7.3 paragraph 8, p. 109; PDF p. 121; §6.5.16.1 paragraph 1,
    /// p. 92; PDF p. 104.
    fn gcc_void_array_qualifiers(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        site: ConversionSite,
        at: SourceVectors,
    ) {
        if !self.gcc_pointer_rules()
            || self.context.configuration.standard() >= crate::configuration::CStandard::C23
            || self.under_extension()
            || self.context.spelled_in_system_header(at)
            || !self.gcc_pedantic_flag()
        {
            return;
        }
        let target = self.types.non_atomic(target);
        let (from, _) = self.value_conversion(source);
        let (Some(to), Some(from_target)) =
            (self.pointer_target(target), self.pointer_target(from))
        else {
            return;
        };
        if !matches!(self.types.nodes[to.index], TypeKind::Array(..))
            || !self.void_target(from_target)
            || !self.types.object_qualifiers(from_target).intersects(
                TypeQualifiers::CONST | TypeQualifiers::VOLATILE | TypeQualifiers::RESTRICT,
            )
        {
            return;
        }
        let group = DiagnosticGroup::PointerQualifiers;
        let wording = self.conversion_wording(group, site, target, from, source);
        self.group_diagnostic(
            group,
            crate::translation_phases::semantic_analysis::SemanticErrorKind::PointerConstraint(
                group,
            ),
            at,
            wording,
            None,
        );
    }

    /// GCC's `pedantic` flag, which `-pedantic`, `-Wpedantic`,
    /// `-pedantic-errors` and `-Werror=pedantic` set and `-Wno-pedantic`
    /// clears; a diagnostic pragma naming `-Wpedantic` leaves it alone.
    fn gcc_pedantic_flag(&self) -> bool {
        let configuration = self.context.configuration;
        configuration.extension_policy() != ExtensionPolicy::Allow
            || configuration.werror_pedantic().is_some()
    }

    /// GCC's and TCC's target for arms that point to arrays whose elements
    /// differ only in qualifiers: the composite array with the union of
    /// both element qualifiers, as C23 has it, which GCC applies in every
    /// mode and reports under `-pedantic` before C23, but not in a
    /// declaration or function definition marked `__extension__` (GCC 14).
    /// Clang reports a mismatch instead.
    /// C23 (N3220): §6.5.16 paragraph 7, p. 92; PDF p. 105; §6.7.4.1
    /// paragraph 10, p. 121; PDF p. 134. GNU extension: GCC manual,
    /// "Alternate Keywords".
    fn gnu_qualified_arrays(
        &mut self,
        lp: TypeId,
        rp: TypeId,
        colon: SourceVectors,
    ) -> Option<TypeId> {
        if !matches!(
            self.context.configuration.compiler_identity(),
            crate::configuration::CompilerIdentity::Gcc
                | crate::configuration::CompilerIdentity::Tcc
        ) || !matches!(self.types.nodes[lp.index], TypeKind::Array(..))
            || !matches!(self.types.nodes[rp.index], TypeKind::Array(..))
        {
            return None;
        }
        let (left, right) = (
            self.types.unqualified_array(lp),
            self.types.unqualified_array(rp),
        );
        let composite = self.types.composite(left, right)?;
        if self.context.configuration.standard() < crate::configuration::CStandard::C23 {
            self.report_pedantic_extension(ARRAY_QUALIFIERS_BEFORE_C23, colon);
        }
        let qualifiers = self.types.object_qualifiers(lp) | self.types.object_qualifiers(rp);
        Some(self.types.qualified_object(composite, qualifiers))
    }

    /// Walk only pointer/array derivations, never recurse. Qualifiers do not
    /// turn mismatched tags, array extents or function signatures into
    /// warnings.
    fn targets_without_qualifiers(&mut self, mut to: TypeId, mut from: TypeId) -> bool {
        loop {
            match (self.types.nodes[to.index], self.types.nodes[from.index]) {
                | (TypeKind::Pointer(t), TypeKind::Pointer(f)) => {
                    to = t;
                    from = f;
                },
                | (TypeKind::Array(t, tb), TypeKind::Array(f, fb)) if tb == fb => {
                    to = t;
                    from = f;
                },
                | _ =>
                    return self
                        .types
                        .composite(to.unqualified(), from.unqualified())
                        .is_some(),
            }
        }
    }

    /// Clang's sign check for otherwise incompatible targets: they differ
    /// only in sign when they agree after a character type becomes
    /// `unsigned char` and a signed integer type, or an enumeration whose
    /// compatible type is signed, becomes the corresponding unsigned type.
    /// An unsigned enumeration stays itself, so it differs from `int`.
    fn pointer_signedness(&self, to: TypeId, from: TypeId) -> bool {
        // Identical kinds were compatible already, so equality here means
        // integer targets that differ in sign.
        self.sign_erased(to) == self.sign_erased(from)
    }

    fn sign_erased(&self, ty: TypeId) -> TypeKind<'tu> {
        let unsigned = |scalar| match scalar {
            | Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar =>
                Some(Scalar::UnsignedChar),
            | Scalar::Short => Some(Scalar::UnsignedShort),
            | Scalar::Int => Some(Scalar::UnsignedInt),
            | Scalar::Long => Some(Scalar::UnsignedLong),
            | Scalar::LongLong => Some(Scalar::UnsignedLongLong),
            | Scalar::Int128 => Some(Scalar::UnsignedInt128),
            | _ => None,
        };
        let kind = self.types.nodes[ty.index];
        let scalar = match kind {
            | TypeKind::Scalar(scalar) => scalar,
            | TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Enum => {
                let compatible = self.types.tags[id].compatible.get();
                // An enumeration is not a character type, so only a signed
                // compatible type changes it.
                if matches!(compatible, Scalar::Char | Scalar::UnsignedChar) {
                    return kind;
                }
                compatible
            },
            | _ => return kind,
        };
        unsigned(scalar).map_or(kind, TypeKind::Scalar)
    }

    fn void_target(&self, ty: TypeId) -> bool {
        matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void))
    }

    fn function_target(&self, ty: TypeId) -> bool {
        matches!(self.types.nodes[ty.index], TypeKind::Function { .. })
    }
}

/// Whether a host `long double` converts to an integer exactly: it has no
/// fraction and is not -0. C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
fn integral_x87(value: crate::float_parsing::LongDouble) -> bool {
    let Some((negative, exponent, significand)) = value.x87_parts() else {
        return false;
    };
    // Clang's `APFloat::convertToInteger` finds -0 inexact: the integer
    // loses its sign.
    if significand == 0 {
        return !negative;
    }
    let Some(shift) = (16383 + 63_u16).checked_sub(exponent) else {
        return true;
    };
    shift < 64 && significand & ((1_u64 << shift) - 1) == 0
}

/// GCC's words for pointers to arrays whose elements differ only in
/// qualifiers, before C23.
const ARRAY_QUALIFIERS_BEFORE_C23: &str =
    "invalid use of pointers to arrays with different qualifiers in ISO C before C23";

/// What GCC can tell about the address a pointer value holds.
#[derive(Clone, Copy)]
enum GccAddress {
    /// A variable, function or label's own address, without a cast.
    Declaration,
    /// Anything else known not to be null: a member, an element, a sum or a
    /// cast of an address.
    Folded,
    /// Nothing, as for a pointer's value.
    Unknown,
}

/// How alike two levels of a cast's types are (`CastAwayConstnessKind`):
/// Clang's `-Wcast-qual` warns only of a cast whose levels were all
/// `Similar`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CastLevel {
    Similar,
    SimilarKind,
    Incoherent,
}
