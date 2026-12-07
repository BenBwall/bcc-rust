//! Phase-7 diagnostics that only the compiler a personality stands in for
//! gives, under `--compiler-extensions`: what it refuses of syntax bcc accepts,
//! and what it warns of a declaration or a constant bcc itself says nothing of.
//! Each was measured on GCC 14.2 and Clang 23.1. C99 leaves all of them to the
//! implementation, as extensions (§4p6) or as diagnostics it need not give.
//! C99: §4 paragraph 6, p. 7; PDF p. 19; §5.1.1.3 paragraph 1, p. 11; PDF p.
//! 23.

use super::{
    Analyzer,
    SemanticErrorKind,
    TypeId,
    expressions::ExpressionInfo,
};
use crate::{
    configuration::{
        CStandard,
        CompilerIdentity,
        DiagnosticGroup,
        FeatureOrigin,
        RuleSet,
    },
    translation_phases::{
        SourceVectors,
        context::Context,
        parsing::{
            declaration_syntax::{
                Declaration,
                FunctionSpecifiers,
                TypeSpecifiers,
            },
            syntax::{
                BinaryOperator,
                Expression,
                ExpressionType,
                Identifier,
                StorageClass,
                UnaryOperator,
            },
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Reports `text`, in the compiler's words, as the error it gives.
    pub(super) fn compiler_refusal(&mut self, text: &str, source: SourceVectors) {
        let text = self.context.string_cache.intern(text);
        self.error(SemanticErrorKind::CompilerRefusal(text), source, None, None);
    }

    fn gcc_personality(&self) -> bool {
        self.context.configuration.compiler_extensions()
            && self.context.configuration.compiler_identity().rules() == RuleSet::Gcc
    }

    fn clang_personality(&self) -> bool {
        self.context.configuration.compiler_extensions()
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
    }

    /// GCC refuses a `for` loop's declaration before C99, where bcc and
    /// Clang take it as an extension.
    /// C99: §6.8.5 paragraph 3, p. 135; PDF p. 147.
    pub(super) fn report_for_declaration(&mut self, source: SourceVectors) {
        if self.gcc_personality()
            && self.context.configuration.standard() < CStandard::C99
            && !self.tainted
        {
            self.compiler_refusal(
                "'for' loop initial declarations are only allowed in C99 or C11 mode",
                source,
            );
        }
    }

    /// What GCC's `-pedantic` says of each use of `__FUNCTION__` and
    /// `__PRETTY_FUNCTION__`; Clang says nothing.
    /// GNU extension: GCC manual, "Function Names as Strings".
    pub(super) fn report_predefined_identifier(&mut self, name: Identifier) {
        if !self.gcc_personality() {
            return;
        }
        let text = match self.context.string_cache.at(name.name) {
            | "__FUNCTION__" => "ISO C does not support '__FUNCTION__' predefined identifier",
            | "__PRETTY_FUNCTION__" =>
                "ISO C does not support '__PRETTY_FUNCTION__' predefined identifier",
            | _ => return,
        };
        self.report_pedantic_extension(text, name.source_vectors);
    }

    /// What GCC's `-pedantic` says of `__func__` before C99, which a function
    /// declares ahead of any use, so that this reads the identifier. A
    /// declaration or function definition marked `__extension__` silences
    /// it, as GCC 14 does.
    /// C99: §6.4.2.2 paragraph 1, p. 52; PDF p. 64. GNU extension: GCC
    /// manual, "Alternate Keywords".
    pub(super) fn report_c90_func(&mut self, name: Identifier) {
        if self.gcc_personality()
            && self.context.configuration.standard() < CStandard::C99
            && self.context.string_cache.at(name.name) == "__func__"
        {
            self.report_pedantic_extension(
                "ISO C90 does not support '__func__' predefined identifier",
                name.source_vectors,
            );
        }
    }

    /// `-Wmultichar`, on by default in both. Clang leaves a four-character
    /// constant to `-Wfour-char-constants`, which is off. TCC 0.9.27 warns of
    /// every one (`parse_escape_string` in `tccpp.c`).
    /// C99: §6.4.4.4 paragraph 10, p. 62; PDF p. 74.
    pub(super) fn report_multicharacter_constant(&mut self, e: &'tu Expression<'tu>, packed: i32) {
        if !self.context.configuration.compiler_extensions()
            && self.context.configuration.compiler_identity() != CompilerIdentity::Tcc
        {
            return;
        }
        if self.clang_personality() && packed.cast_unsigned() > 0x00FF_FFFF {
            return;
        }
        let text = self
            .context
            .string_cache
            .intern("multi-character character constant");
        self.group_diagnostic(
            DiagnosticGroup::Multichar,
            SemanticErrorKind::ExceptionalConstant(DiagnosticGroup::Multichar, text),
            e.source_vectors,
            None,
            None,
        );
    }

    /// A variable length array before C99, which both report under
    /// `-pedantic`: Clang under `-Wpedantic`, and GCC under `-Wvla`. An
    /// `__extension__` operand or marked declaration silences what
    /// `-pedantic` alone asked for in both: GCC's clears `pedantic` and
    /// `warn_c90_c99_compat`, which `pedwarn_c90` asks. It leaves `-Wvla`
    /// itself alone, so where that option is on by its own name (`-Wvla`,
    /// `-Werror=vla`, or a `warning` or `error` pragma naming it) GCC still
    /// reports the array there, as the context decides.
    /// C99: §6.7.5.2 paragraph 4, p. 116; PDF p. 128. GNU extension: GCC
    /// manual, "Alternate Keywords".
    pub(super) fn report_variable_length_array(&mut self, expression: &'tu Expression<'tu>) {
        if self.context.configuration.compiler_extensions() && !self.tainted {
            self.context.report_extension_under_gcc_option(
                "variable length array",
                FeatureOrigin::Standard(CStandard::C99),
                expression.source_vectors,
                crate::configuration::ExtensionGroup::Vla,
                self.under_extension(),
            );
        }
    }

    /// A declaration of no declarators, tag or enumerators, which both warn
    /// of by default: `int;`, `struct { int x; };`.
    /// C99: §6.7 paragraph 2, p. 97; PDF p. 109.
    pub(super) fn report_empty_declaration(&mut self, d: &'tu Declaration<'tu>) {
        if self.context.configuration.compiler_identity() == CompilerIdentity::Tcc {
            self.report_tcc_empty_declaration(d);
            return;
        }
        if !self.context.configuration.compiler_extensions()
            || self.old_parameter_mode
            || !d.init_declarators.is_empty()
            || d.declaration_specifiers.storage_class == Some(StorageClass::Typedef)
        {
            return;
        }
        let gcc = self.gcc_personality();
        let text = match d.declaration_specifiers.type_specifiers {
            | TypeSpecifiers::Empty | TypeSpecifiers::Enum(_) => return,
            | TypeSpecifiers::StructOrUnion(record) if record.identifier.is_some() => return,
            | TypeSpecifiers::StructOrUnion(_) if gcc =>
                "unnamed struct/union that defines no instances",
            | _ if gcc => "useless type name in empty declaration",
            | _ => "declaration does not declare anything",
        };
        let group = if gcc {
            DiagnosticGroup::GccEmptyDeclaration
        } else {
            DiagnosticGroup::MissingDeclarations
        };
        let text = self.context.string_cache.intern(text);
        self.group_diagnostic(
            group,
            SemanticErrorKind::ExceptionalConstant(group, text),
            d.source_vectors,
            None,
            None,
        );
    }

    /// What TCC says of a declaration with no declarator, at the `;` that
    /// ends it (`decl0` in `tccgen.c`): it warns of a structure or union with
    /// neither a tag nor a declarator, a `typedef` among them, accepts a
    /// tagged one and an enumeration silently, and refuses any other type,
    /// `int;` and `typedef int;` alike, as its declarator parser finds no
    /// name. Specifiers that name no type at all, only attributes, declare
    /// nothing it parses.
    /// C99: §6.7 paragraph 2, p. 97; PDF p. 109.
    fn report_tcc_empty_declaration(&mut self, d: &'tu Declaration<'tu>) {
        if self.old_parameter_mode || !d.init_declarators.is_empty() {
            return;
        }
        let spec = d.declaration_specifiers;
        let semicolon = Context::last_source_vector(d.source_vectors);
        match spec.type_specifiers {
            | TypeSpecifiers::StructOrUnion(record) if record.identifier.is_none() => {},
            | TypeSpecifiers::StructOrUnion(_) | TypeSpecifiers::Enum(_) => return,
            | TypeSpecifiers::Empty
                if spec.storage_class.is_none()
                    && spec.type_qualifiers.is_empty()
                    && spec.function_specifiers == FunctionSpecifiers::default() =>
                return,
            | _ => {
                self.compiler_refusal("identifier expected", semicolon);
                return;
            },
        }
        let group = DiagnosticGroup::GccEmptyDeclaration;
        let text = self
            .context
            .string_cache
            .intern("unnamed struct/union that defines no instances");
        self.group_diagnostic(
            group,
            SemanticErrorKind::ExceptionalConstant(group, text),
            semicolon,
            None,
            None,
        );
    }

    /// Whether `e` evaluates a comma operator, which no constant expression
    /// may (C99 §6.6p3), through what a constant `?:` selects.
    pub(super) fn evaluates_comma(&self, e: &'tu Expression<'tu>) -> bool {
        use ExpressionType as E;
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    operator: BinaryOperator::Comma,
                    ..
                } => return true,
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(right_expression);
                    work.push(left_expression);
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    match Self::constant_truth(self.expression_info(c.condition_expression)) {
                        | Some(true) => work.push(c.then_expression),
                        | Some(false) => work.push(c.else_expression),
                        | None => {
                            work.push(c.then_expression);
                            work.push(c.else_expression);
                        },
                    }
                },
                | _ => {},
            }
        }
        false
    }

    /// What a constant context reads from `e` if it evaluates a comma: GCC
    /// reads nothing, Clang folds it in every mode. Whether it pushed a value.
    /// C99: §6.6 paragraph 3, p. 95; PDF p. 107.
    pub(super) fn evaluate_comma(
        &mut self,
        e: &'tu Expression<'tu>,
        info: ExpressionInfo<'tu>,
    ) -> bool {
        if !self.context.configuration.compiler_extensions() || !self.evaluates_comma(e) {
            return false;
        }
        if self.gcc_personality() {
            self.integers.push(None);
            return true;
        }
        if !self.runtime_bound && !self.tainted && info.integer.is_some() {
            self.report_folded_constant(e);
        }
        self.integers.push(info.integer);
        true
    }

    /// Whether Clang folds the array bound `e` for its comma, as it does a
    /// bound with an address in it.
    pub(super) fn clang_folds_comma(&self, e: &'tu Expression<'tu>) -> bool {
        self.clang_personality() && self.evaluates_comma(e)
    }

    /// GCC takes a static initializer that is a comma expression itself,
    /// with a report, only while its `pedantic` flag is set, and from C99
    /// on refuses one that has it deeper (`digest_init` in GCC 14's
    /// `c-typeck.cc` strips the comma only `if (require_constant &&
    /// pedantic)`). The flag is the command line's or a pragma's, whatever
    /// the pragmas made of the `-Wpedantic` reports
    /// ([`Context::gcc_pedantic_at`]): after
    /// `#pragma GCC diagnostic ignored "-Wpedantic"` GCC takes the comma
    /// silently. `__extension__` clears the flag while GCC reads its operand
    /// or the declaration it marks, so GCC refuses the comma in an
    /// initializer that either encloses: in a marked declaration, and in a
    /// statement expression that is such an operand. An `__extension__`
    /// operand that is the initializer has ended by then; it is no node of
    /// GCC's, and the report follows it.
    ///
    /// GCC strips the comma in the branch that initializes an object from
    /// an expression of its own type, before any conversion, so it also
    /// refuses an initializer whose type is not compatible with the
    /// unqualified `target`: `long x = (1, 2);`, though not
    /// `long x = (1, 2L);`. A cast or a unary `+` over the comma converts
    /// its right operand (`convert_to_integer_1` in `convert.cc`), so the
    /// comma still heads `long x = (long)(1, 2);`.
    /// Whether it refuses `e`, whose value is `info`.
    /// C99: §6.6 paragraph 3, p. 95; PDF p. 107. GNU extension: GCC manual,
    /// "Alternate Keywords".
    ///
    /// [`Context::gcc_pedantic_at`]: crate::translation_phases::Context::gcc_pedantic_at
    pub(super) fn gcc_refuses_comma_initializer(
        &mut self,
        target: TypeId,
        info: ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
    ) -> bool {
        if !self.gcc_personality() || !self.evaluates_comma(e) {
            return false;
        }
        if !self
            .context
            .gcc_pedantic_at(e.source_vectors, self.under_extension())
        {
            return true;
        }
        let mut root = e;
        loop {
            root = match root.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension | UnaryOperator::Plus,
                    operand_expression,
                }
                | ExpressionType::Cast {
                    operand_expression, ..
                } => operand_expression,
                | _ => break,
            };
        }
        let whole = matches!(
            root.kind,
            ExpressionType::Binary {
                operator: BinaryOperator::Comma,
                ..
            }
        );
        if !whole && self.context.configuration.standard() >= CStandard::C99 {
            return true;
        }
        if !self.compatible_value(target, info.ty) {
            return true;
        }
        self.report_pedantic_constant("initializer element is not constant", e.source_vectors);
        false
    }
}
