//! The C89 defaults C99 removed, which GCC 14 and Clang 16 report as
//! errors in C99 and later and TCC and `cl` accept: declaration specifiers
//! without a type specifier (implicit int) and an identifier list in a
//! function declarator that is no definition. Implicit function
//! declarations are bound where a call names an undeclared identifier
//! (`Analyzer::implicit_function`), and an undeclared identifier-list
//! parameter where its definition's signature is built.
//! C99: Foreword paragraph 5, pp. xii-xiii; PDF pp. 10-11; §6.7.2p2, p. 99;
//! PDF p. 111; §6.7.5.3p3, p. 118; PDF p. 130.

use super::{
    Analyzer,
    SemanticErrorKind,
};
use crate::{
    configuration::{
        CStandard,
        DiagnosticFormat,
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::{
                Declaration,
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
                StructDeclaration,
            },
            syntax::{
                FunctionDefinition,
                Identifier,
            },
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Reports a declaration whose specifiers name no type, and each
    /// declarator in it with a nonempty identifier list.
    /// C99: §6.7.2p2, p. 99; PDF p. 111; §6.7.5.3p3, p. 118; PDF p. 130.
    pub(super) fn implicit_declaration_defaults(&mut self, d: &'tu Declaration<'tu>) {
        if d.recovered {
            return;
        }
        if d.declaration_specifiers.implicit_int {
            // GCC reports each declarator, Clang the declaration once.
            let each = self.context.configuration.diagnostic_format() == DiagnosticFormat::Gcc;
            for init in d.init_declarators.as_slice() {
                if let Some(name) = init.declarator.identifier() {
                    self.implicit_int(SemanticErrorKind::ImplicitInt, name);
                    if !each {
                        break;
                    }
                }
            }
        }
        for init in d.init_declarators.as_slice() {
            self.identifier_list_declaration(init.declarator, d.source_vectors);
        }
    }

    /// Reports a function definition whose specifiers name no type.
    /// C99: §6.7.2p2, p. 99; PDF p. 111.
    pub(super) fn implicit_return_type(&mut self, f: &'tu FunctionDefinition<'tu>) {
        if f.declaration_specifiers.implicit_int
            && let Some(name) = f.declarator.identifier()
            && !self.gcc_implicit_return_type(name)
        {
            self.implicit_int(SemanticErrorKind::ImplicitIntReturn, name);
        }
    }

    /// C89 lets a definition name no return type, which GCC's `-Wreturn-type`
    /// reports in place of its `-Wimplicit-int`, if it is on.
    /// C90: §6.5.2 as C99's Foreword records it, p. xii; PDF p. 12.
    fn gcc_implicit_return_type(&mut self, name: Identifier) -> bool {
        let configuration = self.context.configuration;
        let reports = configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc
            && (configuration.standard() as u8) < CStandard::C99 as u8
            && self
                .context
                .group_severity(DiagnosticGroup::ReturnType, name.source_vectors)
                .is_some();
        if reports {
            self.return_flow_warning(
                DiagnosticGroup::ReturnType,
                name.source_vectors,
                "return type defaults to 'int'",
            );
        }
        reports
    }

    /// Reports a prototype parameter whose specifiers name no type, named
    /// (`int f(register x)`) or not (`int f(const);`, which GCC words as a
    /// type name), at its declarator, or where the specifiers end.
    /// C99: §6.7.2p2, p. 99; PDF p. 111.
    pub(super) fn implicit_parameter_type(
        &mut self,
        specifiers: DeclarationSpecifiers<'tu>,
        declarator: Option<Declarator<'tu>>,
    ) {
        if !specifiers.implicit_int {
            return;
        }
        match declarator.and_then(Declarator::identifier) {
            | Some(name) => self.implicit_int(SemanticErrorKind::ImplicitInt, name),
            | None => {
                let site = declarator.map_or(specifiers.source_vectors, |declarator| {
                    declarator.source_vectors
                });
                self.implicit_int_at(SemanticErrorKind::ImplicitIntTypeName, site, None);
            },
        }
    }

    /// Reports a member declaration whose qualifiers or attributes name no
    /// type, as a declaration's: GCC at each named member, Clang once, and
    /// an unnamed bit-field as a type name. A member declaring nothing is
    /// reported as such instead.
    /// C89: §3.5.2, p. 60; PDF p. 74; C99: §6.7.2p2, p. 99; PDF p. 111.
    pub(super) fn implicit_member_type(&mut self, member: StructDeclaration<'tu>) {
        if !member.implicit_int {
            return;
        }
        let each = self.context.configuration.diagnostic_format() == DiagnosticFormat::Gcc;
        for d in member.struct_declarator_list.as_slice() {
            match d.declarator.and_then(Declarator::identifier) {
                | Some(name) => self.implicit_int(SemanticErrorKind::ImplicitInt, name),
                // GCC words an unnamed bit-field as a type name; the others
                // as an unnamed declaration.
                | None => self.implicit_int_at(
                    if each {
                        SemanticErrorKind::ImplicitIntTypeName
                    } else {
                        SemanticErrorKind::ImplicitInt
                    },
                    d.source_vectors,
                    None,
                ),
            }
            if !each {
                break;
            }
        }
    }

    /// Reports implicit int under `-Wimplicit-int`; Clang refuses it in
    /// C23, where no option controls it.
    /// C99: §6.7.2p2, p. 99; PDF p. 111.
    pub(super) fn implicit_int(&mut self, kind: SemanticErrorKind, name: Identifier) {
        self.implicit_int_at(kind, name.source_vectors, Some(name.name));
    }

    /// [`Self::implicit_int`] at `site`, naming `name` if there is one.
    fn implicit_int_at(
        &mut self,
        kind: SemanticErrorKind,
        site: SourceVectors,
        name: Option<crate::util::string_cache::StringCacheId>,
    ) {
        if self.context.configuration.standard() >= CStandard::C23
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            self.error(SemanticErrorKind::TypeSpecifierRequired, site, name, None);
        } else {
            self.group_diagnostic(DiagnosticGroup::ImplicitInt, kind, site, name, None);
        }
    }

    /// Reports a nonempty identifier list in a declarator that declares a
    /// function without defining it: GCC's
    /// `-Wdeclaration-missing-parameter-type`, which it reports at the
    /// declaration; Clang and `cl`, as clang-cl models it, refuse it at
    /// the first parameter. C23 has no identifier lists; the parser
    /// reports them.
    /// C99: §6.7.5.3p3, p. 118; PDF p. 130.
    fn identifier_list_declaration(&mut self, declarator: Declarator<'tu>, site: SourceVectors) {
        let mut declarator = Some(declarator);
        while let Some(current) = declarator.take() {
            for direct in current.kind {
                match *direct {
                    | DirectDeclarator::KAndRStyleFunction { parameters } => {
                        let Some(first) = parameters.as_slice().first() else {
                            continue;
                        };
                        if self
                            .context
                            .configuration
                            .compiler_identity()
                            .ms_compatible_rules()
                            == RuleSet::Clang
                        {
                            self.error(
                                SemanticErrorKind::IdentifierListDeclaration,
                                first.source_vectors,
                                None,
                                None,
                            );
                        } else {
                            let site = if self.context.configuration.diagnostic_format()
                                == DiagnosticFormat::Gcc
                            {
                                site
                            } else {
                                first.source_vectors
                            };
                            self.group_diagnostic(
                                DiagnosticGroup::DeclarationMissingParameterType,
                                SemanticErrorKind::DeclarationMissingParameterType,
                                site,
                                None,
                                None,
                            );
                        }
                        return;
                    },
                    | DirectDeclarator::Parenthesized(parenthesized) =>
                        declarator = Some(parenthesized.declarator),
                    | _ => {},
                }
            }
        }
    }
}
