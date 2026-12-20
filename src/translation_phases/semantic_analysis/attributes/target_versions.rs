//! Clang's `target` multiversioning on x86: several declarations of one
//! function whose `target` texts differ declare versions of it, each with a
//! body of its own, and a resolver chooses among them when the program
//! loads. Clang decides, declaration by declaration, whether a declaration
//! with a `target` attribute redeclares the function, makes it
//! multiversioned, adds a version or redeclares one, and refuses what does
//! not fit (`Sema::CheckMultiVersionFunction` in `SemaDecl.cpp`, measured
//! from Clang 23):
//!
//! - `target("default")` alone makes a function multiversioned; any other text
//!   on the first declaration, or on one redeclaring a function with no
//!   `target` or the same text, is an ordinary `target`.
//! - Another text on a redeclaration makes the function multiversioned: the
//!   earlier declarations become the version of their text, unless the new one
//!   is `default` and they had no `target`, when they declare the default ahead
//!   of it.
//! - Once multiversioned, every declaration names its version: the same text
//!   redeclares that version (two definitions of one are a redefinition), a
//!   text that reads alike in another order or spelling is refused, and a new
//!   text adds a version.
//! - The versions share their return type, calling convention, linkage and
//!   `inline`, need a prototype, take no attribute but `used`, `nonnull` and
//!   `nothrow`, and `main` has none; a function cannot become multiversioned
//!   once something used it, and each version names features and processors the
//!   resolver can test.
//!
//! A call or the address of the function needs the default version
//! declared, as Clang's overload resolution picks it. Lowering makes each
//! version a function of its own under Clang's symbol, and the function an
//! indirect function whose resolver tests the versions in Clang's priority
//! (`lowering/target_versions.rs`). Where bcc cannot make the versions, the
//! default version alone runs, which is one of the program's executions,
//! with a warning naming why.
//!
//! Clang extension: Clang Attributes Reference, "target".
//! <https://clang.llvm.org/docs/AttributeReference.html#target>
//! C99: §6.7, p. 97; PDF p. 109 (declarations, extended by GNU attributes);
//! §6.9p3, p. 140; PDF p. 152 (one external definition, which each version
//! has of its own).

use super::{
    catalog::Rule,
    written,
};
use crate::{
    configuration::{
        DiagnosticGroup,
        RuleSet,
    },
    diagnostics::format_in,
    target::{
        Target,
        clang_version_priority,
        clone_priority,
        cpu_feature_bit,
        cpu_processor,
        target_attribute_faults,
    },
    translation_phases::{
        SourceVectors,
        parsing::{
            SpecifierExtension,
            declaration_syntax::{
                Declarator,
                DirectDeclarator,
            },
            syntax::Identifier,
        },
        preprocessing::{
            StringTokenType,
            TokenType,
        },
        semantic_analysis::{
            Analyzer,
            Linkage,
            SemanticErrorKind,
            TargetVersion,
            TargetVersions,
            TypeKind,
            VersionNote,
            facts::EntityId,
        },
    },
    util::bump::{
        ArenaMap,
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

/// What a function declaration is to Clang's multiversioning, decided before
/// it is bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::translation_phases::semantic_analysis) enum VersionBinding {
    /// An ordinary declaration.
    Plain,
    /// A declaration of version `version` of the multiversioned function
    /// `entity`: it redeclares `previous`, that version's latest
    /// declaration, if there is one.
    Version {
        entity:   EntityId,
        version:  u32,
        previous: Option<usize>,
    },
    /// A declaration Clang refuses, which redeclares nothing.
    Rejected,
}

/// The multiversioned functions of the unit as analysis reads it.
pub(in crate::translation_phases::semantic_analysis) struct VersionState<'s> {
    /// Each multiversioned function's versions, in the order of their first
    /// declarations.
    sets: ArenaMap<'s, EntityId, ArenaVec<'s, VersionEntry<'s>>>,
    /// The version each declaration of a multiversioned function declares.
    of: ArenaMap<'s, usize, (EntityId, u32)>,
    /// Declarations Clang refuses.
    rejected: ArenaSet<'s, usize>,
    /// The declarations of each function since its first `target`, and
    /// whether each wrote one of its own, which Clang requires of each once
    /// the function is multiversioned.
    chains: ArenaMap<'s, EntityId, ArenaVec<'s, (usize, bool)>>,
    /// The function declarations that say `inline`.
    inline: ArenaSet<'s, usize>,
    /// The first attribute each function was given that Clang refuses
    /// beside `target` multiversioning, and where.
    pub(super) blockers: ArenaMap<'s, EntityId, (&'s str, SourceVectors)>,
    /// The first attribute of [`VERSION_ATTRIBUTES`] each function's
    /// declarations wrote, and where.
    pub(super) companions: ArenaMap<'s, EntityId, (&'s str, SourceVectors)>,
    /// The calling convention each function's declarations first wrote.
    conventions: ArenaMap<'s, EntityId, &'s str>,
    /// Whether any declaration has met Clang's multiversioning, which the
    /// hooks on every reference and definition read first.
    pub(in crate::translation_phases::semantic_analysis) active: bool,
    /// What the declaration being bound is, which `bind` reads.
    pub(in crate::translation_phases::semantic_analysis) pending: Option<VersionBinding>,
    /// The identifiers that name the function of a call, which a
    /// multiversioned function without a default refuses in other words.
    pub(in crate::translation_phases::semantic_analysis) callees: ArenaSet<'s, usize>,
    /// Each evaluated call or address of a multiversioned function, which
    /// the end of the unit refuses where its versions return a vector in
    /// registers the unit does not read.
    references: ArenaVec<'s, (EntityId, SourceVectors)>,
    /// Whether the declaration being bound has an assembler label, which
    /// Clang refuses beside multiversioning as its `asm` attribute.
    labelled: bool,
    /// The name of the declaration being classified, which Clang's errors
    /// about earlier declarations are reported after.
    trigger: Option<SourceVectors>,
}

/// One version of a multiversioned function as analysis reads it.
#[derive(Debug, Clone, Copy)]
struct VersionEntry<'s> {
    /// The `target` text as written, which a redeclaration of the version
    /// repeats.
    text:       &'s str,
    /// Its latest declaration.
    latest:     usize,
    /// Its definition, if read.
    definition: Option<SourceVectors>,
    /// Whether its definition was read before the function was
    /// multiversioned, when Clang emitted it as the plain function.
    early:      bool,
}

impl<'s> VersionState<'s> {
    pub(in crate::translation_phases::semantic_analysis) fn new(scratch: &'s Bump) -> Self {
        Self {
            sets:        ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            of:          ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            rejected:    ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            chains:      ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            inline:      ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            blockers:    ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            companions:  ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            conventions: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            active:      false,
            pending:     None,
            callees:     ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            references:  ArenaVec::new_in(scratch),
            labelled:    false,
            trigger:     None,
        }
    }
}

/// Clang's reading of a `target` text for comparing versions
/// (`ParsedTargetAttr`): its features in order of name, each with the sign
/// Clang gives it, its processor and its tuning.
#[derive(Debug, PartialEq, Eq)]
struct ParsedText<'t, 'a> {
    features: ArenaVec<'a, (bool, &'t str)>,
    arch:     Option<&'t str>,
    tune:     Option<&'t str>,
}

fn parse_text<'t, 'a>(text: &'t str, arena: &'a Bump) -> ParsedText<'t, 'a> {
    let mut parsed = ParsedText {
        features: ArenaVec::new_in(arena),
        arch:     None,
        tune:     None,
    };
    if text == "default" {
        return parsed;
    }
    for part in text.split(',').map(str::trim) {
        // Clang reads an empty `arch=` or `tune=` as none.
        if let Some(arch) = part.strip_prefix("arch=") {
            parsed.arch = parsed
                .arch
                .or(Some(arch.trim()).filter(|arch| !arch.is_empty()));
        } else if let Some(tune) = part.strip_prefix("tune=") {
            parsed.tune = parsed
                .tune
                .or(Some(tune.trim()).filter(|tune| !tune.is_empty()));
        } else if part.starts_with("fpmath=") || part.starts_with("branch-protection=") {
        } else if let Some(feature) = part.strip_prefix("no-") {
            parsed.features.push((false, feature));
        } else {
            parsed.features.push((true, part));
        }
    }
    // Clang sorts the features with their sign as a prefix, `+` before `-`.
    parsed
        .features
        .sort_by(|left, right| (!left.0, left.1).cmp(&(!right.0, right.1)));
    parsed
}

/// The attributes Clang keeps beside multiversioning that belong to the
/// declaration they are written on, which bcc refuses on a version.
const VERSION_ATTRIBUTES: &[&str] = &["nothrow", "nonnull", "used", "noreturn"];

/// The attributes Clang takes beside `target` multiversioning
/// (`AttrCompatibleWithMultiVersion` and `checkNonMultiVersionCompatAttributes`
/// in `SemaDecl.cpp`): `used`, `nonnull`, `nothrow`, the attributes that
/// belong to the function's type, and `target` itself. Measured with
/// Clang 23.
const VERSION_COMPANIONS: &[&str] = &[
    "target",
    "used",
    "nonnull",
    "nothrow",
    "noreturn",
    "regparm",
    "ms_abi",
    "sysv_abi",
    "cdecl",
    "stdcall",
    "fastcall",
    "thiscall",
    "vectorcall",
    "regcall",
    "preserve_most",
    "preserve_all",
    "preserve_none",
    "swiftcall",
    "pascal",
];

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Whether Clang's `target` multiversioning applies: under Clang's
    /// rules on x86, where `target` is no WebAssembly attribute.
    pub(in crate::translation_phases::semantic_analysis) fn versions_apply(&self) -> bool {
        self.context.configuration.compiler_identity().rules() == RuleSet::Clang
            && !self.gcc_identity()
            && !self.context.configuration.target().is_wasm()
    }

    /// Decides what the function declaration `name`, of type `ty` with
    /// `linkage`, about to be bound, is to Clang's multiversioning, and
    /// reports what Clang refuses; and whether it writes a `target` Clang
    /// keeps.
    #[expect(
        clippy::too_many_arguments,
        reason = "The declaration's parts that Clang's rules read, before it is bound."
    )]
    pub(in crate::translation_phases::semantic_analysis) fn classify_version(
        &mut self,
        name: Identifier,
        declarator: Declarator<'tu>,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        ty: crate::translation_phases::semantic_analysis::TypeId,
        linkage: Linkage,
        inline: bool,
        noreturn: bool,
        written_static: bool,
    ) -> (VersionBinding, bool) {
        let next = self.bindings.len();
        if inline {
            _ = self.attributes.versions.inline.insert(next);
        }
        self.attributes.versions.labelled = declarator
            .kind
            .iter()
            .any(|direct| matches!(direct, DirectDeclarator::AsmLabel(_)));
        let text = self.written_version_text(specifiers, declarator);
        // Clang gives a new version the linkage its own specifiers give it,
        // as it redeclares no earlier version.
        let own_linkage = if written_static || linkage == Linkage::Internal && self.scope != 0 {
            Linkage::Internal
        } else if self.scope == 0 {
            Linkage::External
        } else {
            linkage
        };
        self.attributes.versions.trigger = Some(name.source_vectors);
        let outcome = self.classify_text(
            name,
            text,
            ty,
            own_linkage,
            inline,
            noreturn,
            specifiers,
            declarator,
        );
        self.attributes.versions.trigger = None;
        (outcome, text.is_some())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The declaration's parts that Clang's rules read, before it is bound."
    )]
    fn classify_text(
        &mut self,
        name: Identifier,
        text: Option<&'s str>,
        ty: crate::translation_phases::semantic_analysis::TypeId,
        linkage: Linkage,
        inline: bool,
        noreturn: bool,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Declarator<'tu>,
    ) -> VersionBinding {
        // A name that this scope declares as an object, a typedef or an
        // enumerator: `bind` reports the redeclaration as a different kind
        // of symbol. One an enclosing block declares hides the function,
        // which a block-scope `extern` declaration still redeclares.
        if let Some(entry) = self.lookup(
            crate::translation_phases::semantic_analysis::Namespace::Ordinary,
            name.name,
        ) && entry.scope == self.scope
            && self.bindings[entry.binding].kind
                != crate::translation_phases::semantic_analysis::BindingKind::Function
        {
            return VersionBinding::Plain;
        }
        let previous = self.version_previous_declaration(name.name);
        let set = previous.map(|old| (old, self.entity_of(old)));
        let multiversioned = set.and_then(|(_, entity)| {
            self.attributes
                .versions
                .sets
                .contains_key(&entity)
                .then_some(entity)
        });
        if text.is_none() && multiversioned.is_none() {
            // `target_clones` after a declaration with a `target` of its own:
            // Clang's two kinds of multiversioning on one function.
            if let Some((old, entity)) = set
                && self.attributes.targets.contains_key(&entity)
                && self.writes_clones(specifiers, declarator)
            {
                self.version_error(
                    "multiversioning attributes cannot be combined",
                    name.source_vectors,
                    Some((
                        self.bindings[old].name.source_vectors,
                        VersionNote::Previous,
                    )),
                );
                return VersionBinding::Rejected;
            }
            return VersionBinding::Plain;
        }
        let source = name.source_vectors;
        if self.context.string_cache.at(name.name) == "main" {
            // Clang takes another `target` on `main` as an ordinary one.
            if text == Some("default") || multiversioned.is_some() {
                self.version_error("'main' cannot be a multiversioned function", source, None);
                return VersionBinding::Rejected;
            }
            return VersionBinding::Plain;
        }
        let new = NewDeclaration {
            source,
            ty,
            linkage,
            inline,
            noreturn,
            specifiers,
            declarator,
        };
        // Clang's two kinds of multiversioning on one function.
        if let Some((old, entity)) = set {
            let clones = self
                .attributes
                .entities
                .get(&entity)
                .is_some_and(|attributes| attributes.clones.is_some());
            if (clones && text.is_some())
                || (multiversioned.is_some() && self.writes_clones(specifiers, declarator))
            {
                self.version_error(
                    "multiversioning attributes cannot be combined",
                    source,
                    Some((
                        self.bindings[old].name.source_vectors,
                        VersionNote::Previous,
                    )),
                );
                return VersionBinding::Rejected;
            }
        }
        let Some((old, entity)) = set else {
            if text != Some("default") {
                return VersionBinding::Plain;
            }
            if self.check_additional_rules(None, &new, true) || self.unsupported_version(&new, None)
            {
                return VersionBinding::Rejected;
            }
            return self.open_versions(None, "default");
        };
        let Some(text) = text else {
            self.version_error(
                "function declaration is missing 'target' attribute in a multiversioned function",
                source,
                None,
            );
            return VersionBinding::Rejected;
        };
        if multiversioned.is_some() {
            if self.unsupported_version(&new, Some((old, entity))) {
                return VersionBinding::Rejected;
            }
            return self.add_version(old, entity, text, &new);
        }
        let old_text = self
            .attributes
            .targets
            .get(&entity)
            .map(|writer| -> &str { self.scratch.alloc_str(writer.text) });
        // A simple redeclaration, which leaves the function as it was.
        if text != "default" && old_text.is_none_or(|old_text| old_text == text) {
            return VersionBinding::Plain;
        }
        if self.unsupported_version(&new, Some((old, entity))) {
            return VersionBinding::Rejected;
        }
        self.cause_versions(old, entity, old_text, text, &new)
    }

    /// Clang's `CheckDeclarationCausesMultiVersioning`: the declaration of
    /// `text` makes the function of `old` multiversioned.
    fn cause_versions(
        &mut self,
        old: usize,
        entity: EntityId,
        old_text: Option<&'s str>,
        text: &'s str,
        new: &NewDeclaration<'tu>,
    ) -> VersionBinding {
        if self.check_additional_rules(Some(old), new, true)
            || self.check_version_value(text, new.source, None)
        {
            return VersionBinding::Rejected;
        }
        let Some(old_text) = old_text else {
            // The earlier declarations declare the default ahead of it.
            return self.open_versions(Some((old, entity)), text);
        };
        let old_source = self.bindings[old].name.source_vectors;
        if self.check_version_value(
            old_text,
            old_source,
            Some((new.source, VersionNote::Caused)),
        ) {
            return VersionBinding::Rejected;
        }
        if parse_text(old_text, self.scratch) == parse_text(text, self.scratch) {
            self.version_error(
                "multiversioned function redeclarations require identical target attributes",
                new.source,
                Some((old_source, VersionNote::Previous)),
            );
            return VersionBinding::Rejected;
        }
        if self.differing_parameters(old, new) {
            return VersionBinding::Rejected;
        }
        // Clang allows declarations without `target` before the first
        // one, and none after it.
        let chain = self
            .attributes
            .versions
            .chains
            .get(&entity)
            .map(|chain| -> &[(usize, bool)] { self.scratch.alloc_slice_copy(chain) });
        if let Some(&(binding, _)) = chain
            .unwrap_or_default()
            .iter()
            .skip(1)
            .find(|&&(_, own)| !own)
        {
            self.version_error(
                "function declaration is missing 'target' attribute in a multiversioned function",
                self.bindings[binding].name.source_vectors,
                Some((new.source, VersionNote::Caused)),
            );
            return VersionBinding::Rejected;
        }
        let mut versions = ArenaVec::new_in(self.scratch);
        let definition = self.function_body_site(self.function_identity(old));
        versions.push(VersionEntry {
            text: old_text,
            latest: old,
            definition,
            early: definition.is_some(),
        });
        self.adopt_declarations(entity, 0, &mut versions[0]);
        versions.push(VersionEntry {
            text,
            latest: self.bindings.len(),
            definition: None,
            early: false,
        });
        drop(self.attributes.versions.sets.insert(entity, versions));
        self.attributes.versions.active = true;
        VersionBinding::Version {
            entity,
            version: 1,
            previous: None,
        }
    }

    /// Makes the function multiversioned with the version `text` the new
    /// declaration declares, which redeclares `old`'s declarations, if any,
    /// as Clang permits declaring the default ahead of it.
    fn open_versions(&mut self, old: Option<(usize, EntityId)>, text: &'s str) -> VersionBinding {
        let next = self.bindings.len();
        let entity = match old {
            | Some((_, entity)) => entity,
            // The entity a first declaration will have once bound.
            | None => EntityId(next),
        };
        let mut versions = ArenaVec::new_in(self.scratch);
        let definition =
            old.and_then(|(old, _)| self.function_body_site(self.function_identity(old)));
        versions.push(VersionEntry {
            text,
            latest: old.map_or(next, |(old, _)| old),
            definition,
            early: definition.is_some(),
        });
        if old.is_some() {
            self.adopt_declarations(entity, 0, &mut versions[0]);
        }
        drop(self.attributes.versions.sets.insert(entity, versions));
        self.attributes.versions.active = true;
        VersionBinding::Version {
            entity,
            version: 0,
            previous: old.map(|(old, _)| old),
        }
    }

    /// Clang's `CheckMultiVersionAdditionalDecl`: a declaration with `text`
    /// of the multiversioned function `entity`.
    fn add_version(
        &mut self,
        old: usize,
        entity: EntityId,
        text: &'s str,
        new: &NewDeclaration<'tu>,
    ) -> VersionBinding {
        let versions = self.attributes.versions.sets[&entity].len();
        for index in 0..versions {
            let entry = self.attributes.versions.sets[&entity][index];
            if entry.text == text {
                return VersionBinding::Version {
                    entity,
                    version: u32::try_from(index).unwrap_or(u32::MAX),
                    previous: Some(entry.latest),
                };
            }
            if parse_text(entry.text, self.scratch) == parse_text(text, self.scratch) {
                self.version_error(
                    "multiversioned function redeclarations require identical target attributes",
                    new.source,
                    Some((
                        self.bindings[entry.latest].name.source_vectors,
                        VersionNote::Previous,
                    )),
                );
                return VersionBinding::Rejected;
            }
        }
        if self.check_version_value(text, new.source, None)
            || self.check_additional_rules(Some(old), new, false)
            || self.differing_parameters(old, new)
        {
            return VersionBinding::Rejected;
        }
        if let Some(set) = self.attributes.versions.sets.get_mut(&entity) {
            set.push(VersionEntry {
                text,
                latest: self.bindings.len(),
                definition: None,
                early: false,
            });
        }
        VersionBinding::Version {
            entity,
            version: u32::try_from(versions).unwrap_or(u32::MAX),
            previous: None,
        }
    }

    /// What bcc does not implement of a declaration Clang takes as a version
    /// of a multiversioned function, refused by name: one at block scope, a
    /// non-`static` `inline` one (whose versions Clang emits by the policy
    /// of each declaration), and the attributes Clang keeps beside
    /// multiversioning, which belong to the declaration they are written
    /// on, written on it or on an earlier declaration of the function.
    /// Returns whether it refused the declaration.
    fn unsupported_version(
        &mut self,
        new: &NewDeclaration<'tu>,
        old: Option<(usize, EntityId)>,
    ) -> bool {
        let refusal = if self.scope != 0 {
            Some("a block-scope declaration of a multiversioned function")
        } else if new.inline
            && new.linkage != Linkage::Internal
            // Clang's `different inline specification` comes first.
            && old.is_none_or(|(old, _)| self.attributes.versions.inline.contains(&old))
        {
            Some("a multiversioned function declared 'inline' without 'static'")
        } else {
            let written = self.new_companion(new).or_else(|| {
                old.and_then(|(_, entity)| {
                    self.attributes
                        .versions
                        .companions
                        .get(&entity)
                        .map(|&(name, _)| name)
                })
            });
            written.map(|name| {
                &*format_in!(
                    self.scratch,
                    "attribute '{name}' on a multiversioned function"
                )
            })
        };
        let Some(what) = refusal else {
            return false;
        };
        self.version_refusal(what, new.source);
        true
    }

    /// Refuses a new version whose parameter types differ from the earlier
    /// declaration `old`'s: Clang makes it an overload with a resolver of
    /// its own, which bcc does not. Returns whether it refused it.
    fn differing_parameters(&mut self, old: usize, new: &NewDeclaration<'tu>) -> bool {
        if self
            .types
            .composite(self.bindings[old].ty, new.ty)
            .is_some()
        {
            return false;
        }
        self.version_refusal(
            "versions of a multiversioned function with different parameter types",
            new.source,
        );
        true
    }

    /// bcc's refusal, by name, of `what` at `source`.
    /// Refuses by name each `#pragma weak` whose `NAME` or `TARGET` is the
    /// multiversioned function `name`: every one of an external function,
    /// and those of a `static` one after its first declaration, binding
    /// `after`. Clang carries a pragma out on the declaration it finds where
    /// it reads it: one before a first `default` declaration makes the
    /// default version weak, one before another version is `attribute
    /// 'target' multiversioning cannot be combined with attribute 'weak'`,
    /// and one after the second version finds an overload set and reports
    /// `weak identifier 'f' never declared`; bcc does not follow it there.
    /// A `static` function's pragma before all its declarations is never
    /// declared in both.
    fn refuse_weak_pragmas_of(
        &mut self,
        name: crate::util::string_cache::StringCacheId,
        external: bool,
        after: Option<usize>,
    ) {
        let first = after.and_then(|binding| {
            self.context
                .token_position(self.bindings[binding].name.source_vectors)
        });
        let follows = |source: SourceVectors| {
            external
                || first.is_some_and(|first| {
                    self.context
                        .token_position(source)
                        .is_none_or(|pragma| pragma > first)
                })
        };
        let mut sources = ArenaVec::new_in(self.scratch);
        sources.extend(
            self.context
                .weak_pragmas
                .iter()
                .filter(|&&(_, pragma, source)| pragma == name && follows(source))
                .map(|&(.., source)| source),
        );
        sources.extend(
            self.context
                .weak_alias_pragmas
                .iter()
                .filter(|pragma| {
                    (pragma.name == name || pragma.target == name) && follows(pragma.source)
                })
                .map(|pragma| pragma.source),
        );
        for source in sources {
            self.with_report_order(
                crate::translation_phases::semantic_analysis::ReportOrder::AtOwnPlace,
                |analyzer| {
                    analyzer
                        .version_refusal("'#pragma weak' naming a multiversioned function", source);
                },
            );
        }
    }

    fn version_refusal(&mut self, what: &str, source: SourceVectors) {
        let message = format_in!(self.scratch, "bcc does not implement {what}");
        self.version_error(message, source, None);
    }

    /// The first attribute of the new declaration that Clang keeps beside
    /// multiversioning and bcc does not implement on a version.
    fn new_companion(&self, new: &NewDeclaration<'tu>) -> Option<&'s str> {
        for list in self.declaration_attribute_lists(new.specifiers, Some(new.declarator)) {
            for attribute in written::written(list, self.context) {
                if VERSION_ATTRIBUTES.contains(&attribute.name)
                    && super::catalog::rule(
                        list.syntax,
                        attribute.namespace,
                        attribute.name,
                        self.context.configuration,
                    )
                    .is_some()
                {
                    return Some(self.scratch.alloc_str(attribute.name));
                }
            }
        }
        None
    }

    /// Makes every earlier declaration of `entity` one of version `index`.
    fn adopt_declarations(&mut self, entity: EntityId, index: u32, entry: &mut VersionEntry<'s>) {
        for binding in 0..self.bindings.len() {
            let data = self.bindings[binding];
            if data.kind == crate::translation_phases::semantic_analysis::BindingKind::Function
                && data.linkage != Linkage::None
                && !self.attributes.versions.rejected.contains(&binding)
                && self.correspondence.existing_entity(binding, data) == Some(entity)
            {
                _ = self.attributes.versions.of.insert(binding, (entity, index));
                entry.latest = binding;
            }
        }
    }

    /// Records what the declaration just bound as `binding` is to Clang's
    /// multiversioning.
    pub(in crate::translation_phases::semantic_analysis) fn record_version_binding(
        &mut self,
        binding: usize,
        outcome: VersionBinding,
        own_target: bool,
    ) {
        match outcome {
            | VersionBinding::Plain => {
                if !self.versions_apply() || self.bindings[binding].linkage == Linkage::None {
                    return;
                }
                let entity = self.entity_of(binding);
                if self.attributes.versions.labelled {
                    let source = self.bindings[binding].name.source_vectors;
                    _ = self
                        .attributes
                        .versions
                        .blockers
                        .entry(entity)
                        .or_insert(("asm", source));
                }
                let tracked = self.attributes.versions.chains.contains_key(&entity);
                if own_target || tracked {
                    self.attributes
                        .versions
                        .chains
                        .entry(entity)
                        .or_insert_with(|| ArenaVec::new_in(self.scratch))
                        .push((binding, own_target));
                }
            },
            | VersionBinding::Version {
                entity, version, ..
            } => {
                // A first declaration's entity is its own.
                let entity = if self.attributes.versions.sets.contains_key(&entity) {
                    entity
                } else {
                    let own = self.entity_of(binding);
                    if let Some(set) = self.attributes.versions.sets.remove(&entity) {
                        drop(self.attributes.versions.sets.insert(own, set));
                    }
                    own
                };
                _ = self
                    .attributes
                    .versions
                    .of
                    .insert(binding, (entity, version));
                if let Some(entry) = self
                    .attributes
                    .versions
                    .sets
                    .get_mut(&entity)
                    .and_then(|set| set.get_mut(version as usize))
                {
                    entry.latest = binding;
                }
            },
            | VersionBinding::Rejected => {
                _ = self.attributes.versions.rejected.insert(binding);
                self.attributes.versions.active = true;
            },
        }
    }

    /// Whether the symbol `name` is one of a version of a multiversioned
    /// function of the unit: the function's name, a dot and more.
    pub(super) fn names_version(&self, name: crate::util::string_cache::StringCacheId) -> bool {
        if !self.attributes.versions.active {
            return false;
        }
        let Some((base, _)) = self.context.string_cache.at(name).split_once('.') else {
            return false;
        };
        self.attributes.versions.sets.values().any(|set| {
            set.first().is_some_and(|entry| {
                self.context
                    .string_cache
                    .at(self.bindings[entry.latest].name.name)
                    == base
            })
        })
    }

    /// bcc's refusal of an alias of a version's symbol.
    pub(super) fn refuse_version_alias(&mut self, source: SourceVectors) {
        self.version_refusal("an alias of a version of a multiversioned function", source);
    }

    /// Whether `binding` is a declaration Clang refused as a version.
    pub(in crate::translation_phases::semantic_analysis) fn rejected_version(
        &self,
        binding: usize,
    ) -> bool {
        self.attributes.versions.active && self.attributes.versions.rejected.contains(&binding)
    }

    /// The version `binding` declares, if it declares one.
    pub(in crate::translation_phases::semantic_analysis) fn version_of(
        &self,
        binding: usize,
    ) -> Option<(EntityId, u32)> {
        if !self.attributes.versions.active {
            return None;
        }
        self.attributes.versions.of.get(&binding).copied()
    }

    /// Records the definition of the version `binding` declares, or reports
    /// Clang's redefinition of it. Returns whether the binding declares a
    /// version, whose definition is no redefinition of another version's.
    pub(in crate::translation_phases::semantic_analysis) fn define_version(
        &mut self,
        binding: usize,
    ) -> bool {
        let Some((entity, version)) = self.version_of(binding) else {
            return false;
        };
        let source = self.bindings[binding].name.source_vectors;
        let Some(entry) = self
            .attributes
            .versions
            .sets
            .get_mut(&entity)
            .and_then(|set| set.get_mut(version as usize))
        else {
            return false;
        };
        if let Some(previous) = entry.definition {
            self.error(
                SemanticErrorKind::DuplicateDefinition,
                source,
                Some(self.bindings[binding].name.name),
                Some(previous),
            );
        } else {
            entry.definition = Some(source);
        }
        true
    }

    /// Gives the identifier `e`, which names `binding`, its binding's type
    /// in its result `info`, and checks it: a multiversioned function
    /// without its default version, which Clang's overload resolution
    /// refuses, has no type.
    pub(in crate::translation_phases::semantic_analysis) fn version_reference(
        &mut self,
        binding: usize,
        e: &'tu crate::translation_phases::parsing::syntax::Expression<'tu>,
        info: &mut crate::translation_phases::semantic_analysis::ExpressionInfo<'tu>,
    ) {
        info.ty = self.bindings[binding].ty;
        if !self.attributes.versions.active {
            return;
        }
        let callee = self
            .attributes
            .versions
            .callees
            .remove(&std::ptr::from_ref(e).addr());
        if self.reference_version(binding, e.source_vectors, callee) {
            info.ty = self.types.unknown();
        } else if let Some((entity, _)) = self.version_of(binding)
            && !self.unevaluated_operand()
            && self.unevaluated_operands == 0
        {
            self.attributes
                .versions
                .references
                .push((entity, e.source_vectors));
        }
    }

    /// Checks a reference to the function `binding` names: a call or an
    /// address of a multiversioned function needs its default version
    /// declared, which Clang's overload resolution picks. Returns whether
    /// Clang refused the reference.
    pub(in crate::translation_phases::semantic_analysis) fn reference_version(
        &mut self,
        binding: usize,
        source: SourceVectors,
        callee: bool,
    ) -> bool {
        let Some((entity, _)) = self.version_of(binding) else {
            return false;
        };
        let (has_default, versions) = self
            .attributes
            .versions
            .sets
            .get(&entity)
            .map_or((false, 0), |set| {
                (set.iter().any(|entry| entry.text == "default"), set.len())
            });
        // Two versions or more make the name an overload set, which only a
        // call or a conversion to a function pointer resolves: an
        // unevaluated operand (`sizeof`, `typeof`, `_Generic`'s controlling
        // expression) resolves nothing.
        let unresolved = !callee
            && versions >= 2
            && (self.unevaluated_operand() || self.unevaluated_operands > 0);
        if has_default && !unresolved {
            return false;
        }
        let message = if callee {
            let name = self
                .context
                .string_cache
                .at(self.bindings[binding].name.name);
            format_in!(self.scratch, "no matching function for call to '{name}'")
        } else {
            "reference to overloaded function could not be resolved; did you mean to call it?"
        };
        self.version_error(message, source, None);
        true
    }

    /// The text of the declaration's first `target` attribute that Clang
    /// keeps, read silently: the attribute pass reports what is wrong with
    /// it.
    fn written_version_text(
        &self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Declarator<'tu>,
    ) -> Option<&'s str> {
        for list in self.declaration_attribute_lists(specifiers, Some(declarator)) {
            for attribute in written::written(list, self.context) {
                if attribute.name != "target"
                    || attribute
                        .namespace
                        .is_some_and(|namespace| namespace != "gnu")
                    || super::catalog::rule(
                        list.syntax,
                        attribute.namespace,
                        attribute.name,
                        self.context.configuration,
                    ) != Some(Rule::Target)
                {
                    continue;
                }
                // Clang drops a `target` it cannot read, with its warning or
                // error, and keeps the next.
                if let Some(text) =
                    self.version_attribute_text(list, attribute.index, attribute.arguments)
                    && (text == "default" || target_attribute_faults(text, true).next().is_none())
                {
                    return Some(text);
                }
            }
        }
        None
    }

    /// The text of the `target` attribute at `index` of `list`, whose
    /// arguments are `arguments`, if they are string literals.
    fn version_attribute_text(
        &self,
        list: &'tu crate::translation_phases::parsing::AttributeSpecifier<'tu>,
        index: usize,
        arguments: Option<&[crate::translation_phases::preprocessing::Token]>,
    ) -> Option<&'s str> {
        let tokens = &list.tokens[index + 2..][..arguments?.len()];
        let mut text = None::<&str>;
        for token in tokens {
            let TokenType::String(StringTokenType::String(id)) = token.kind else {
                return None;
            };
            let decoded = self.context.literal_text_in(self.scratch, id, false)?;
            text = Some(text.map_or(decoded, |text| format_in!(self.scratch, "{text}{decoded}")));
        }
        text
    }

    /// Whether the declaration writes `target_clones`.
    fn writes_clones(
        &self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Declarator<'tu>,
    ) -> bool {
        self.declaration_attribute_lists(specifiers, Some(declarator))
            .iter()
            .any(|list| {
                written::written(list, self.context).any(|attribute| {
                    super::catalog::rule(
                        list.syntax,
                        attribute.namespace,
                        attribute.name,
                        self.context.configuration,
                    ) == Some(Rule::TargetClones)
                })
            })
    }

    /// The declaration Clang compares a new declaration of `name` with: the
    /// visible linked function, or a hidden one of the same name.
    fn version_previous_declaration(
        &self,
        name: crate::util::string_cache::StringCacheId,
    ) -> Option<usize> {
        let linked = |binding: usize| {
            let data = self.bindings[binding];
            data.kind == crate::translation_phases::semantic_analysis::BindingKind::Function
                && data.linkage != Linkage::None
        };
        self.lookup(
            crate::translation_phases::semantic_analysis::Namespace::Ordinary,
            name,
        )
        .map(|entry| entry.binding)
        .filter(|&binding| linked(binding))
        .or_else(|| {
            self.external
                .get(&name)
                .copied()
                .filter(|&binding| linked(binding))
        })
    }

    /// Clang's `CheckMultiVersionValue`: the processor and features of a
    /// version must be ones the resolver can test.
    fn check_version_value(
        &mut self,
        text: &str,
        source: SourceVectors,
        note: Option<(SourceVectors, VersionNote)>,
    ) -> bool {
        let parsed = parse_text(text, self.scratch);
        if let Some(arch) = parsed.arch
            && cpu_processor(arch, true).is_none()
        {
            let message = format_in!(
                self.scratch,
                "function multiversioning doesn't support architecture '{arch}'"
            );
            self.version_error(message, source, note);
            return true;
        }
        // In written order, as Clang reports the first.
        if text == "default" {
            return false;
        }
        for part in text.split(',').map(str::trim) {
            if part.starts_with("arch=") || part.starts_with("tune=") {
                continue;
            }
            let bad = if let Some(feature) = part.strip_prefix("no-") {
                Some(format_in!(self.scratch, "no-{feature}"))
            } else if clone_priority(part, true).is_none() || cpu_feature_bit(part, true).is_none()
            {
                Some(&*self.scratch.alloc_str(part))
            } else {
                None
            };
            if let Some(feature) = bad {
                let message = format_in!(
                    self.scratch,
                    "function multiversioning doesn't support feature '{feature}'"
                );
                self.version_error(message, source, note);
                return true;
            }
        }
        false
    }

    /// Clang's `CheckMultiVersionAdditionalRules`, for a declaration that
    /// makes the function multiversioned (`causes`) or adds to it: neither
    /// it nor, when it causes multiversioning, the earlier declaration may
    /// carry another attribute, and the earlier must not have been used;
    /// both need prototypes; and they agree on calling convention, return
    /// type, `inline` and linkage. Returns whether Clang refused it.
    fn check_additional_rules(
        &mut self,
        old: Option<usize>,
        new: &NewDeclaration<'tu>,
        causes: bool,
    ) -> bool {
        if let Some(old) = old.filter(|_| causes) {
            let entity = self.entity_of(old);
            if let Some(&(name, _)) = self.attributes.versions.blockers.get(&entity) {
                let message = format_in!(
                    self.scratch,
                    "attribute 'target' multiversioning cannot be combined with attribute '{name}'"
                );
                self.version_error(
                    message,
                    self.bindings[old].name.source_vectors,
                    Some((new.source, VersionNote::Caused)),
                );
                return true;
            }
        }
        if let Some(name) = self.new_blocker(new) {
            let message = format_in!(
                self.scratch,
                "attribute 'target' multiversioning cannot be combined with attribute '{name}'"
            );
            self.version_error(message, new.source, None);
            return true;
        }
        if let Some(old) = old.filter(|_| causes)
            && {
                let entity = self.entity_of(old);
                self.function_used(entity)
            }
        {
            self.version_error(
                "function declaration cannot become a multiversioned function after first usage",
                new.source,
                Some((
                    self.bindings[old].name.source_vectors,
                    VersionNote::Previous,
                )),
            );
            return true;
        }
        let prototype =
            |analyzer: &Self, ty: crate::translation_phases::semantic_analysis::TypeId| {
                matches!(
                    analyzer.types.nodes[ty.index],
                    TypeKind::Function {
                        prototype: true,
                        ..
                    }
                )
            };
        if let Some(old) = old
            && !prototype(self, self.bindings[old].ty)
        {
            self.version_error(
                "multiversioned function must have a prototype",
                self.bindings[old].name.source_vectors,
                Some((new.source, VersionNote::Caused)),
            );
            return true;
        }
        if !prototype(self, new.ty) {
            self.version_error(
                "multiversioned function must have a prototype",
                new.source,
                None,
            );
            return true;
        }
        let Some(old) = old else {
            return false;
        };
        let old_data = self.bindings[old];
        let old_entity = self.entity_of(old);
        let old_convention = self
            .attributes
            .versions
            .conventions
            .get(&old_entity)
            .copied()
            .unwrap_or("");
        let new_convention = self.new_convention(new).unwrap_or("");
        let result = |analyzer: &Self, ty: crate::translation_phases::semantic_analysis::TypeId| {
            match analyzer.types.nodes[ty.index] {
                | TypeKind::Function { result, .. } => Some(result),
                | _ => None,
            }
        };
        let difference = if canonical_convention(old_convention)
            != canonical_convention(new_convention)
        {
            Some("calling convention")
        } else if result(self, old_data.ty) != result(self, new.ty) {
            Some("return type")
        } else if self.attributes.versions.inline.contains(&old) != new.inline {
            Some("inline specification")
        } else if (old_data.linkage == Linkage::Internal) != (new.linkage == Linkage::Internal) {
            Some("linkage")
        } else {
            None
        };
        if let Some(difference) = difference {
            let message = format_in!(
                self.scratch,
                "multiversioned function declaration has a different {difference}"
            );
            self.version_error(message, new.source, None);
            return true;
        }
        false
    }

    /// The first attribute of the new declaration Clang refuses beside
    /// `target` multiversioning.
    fn new_blocker(&self, new: &NewDeclaration<'tu>) -> Option<&'s str> {
        if new.noreturn {
            return Some("_Noreturn");
        }
        if self.attributes.versions.labelled {
            return Some("asm");
        }
        for list in self.declaration_attribute_lists(new.specifiers, Some(new.declarator)) {
            for attribute in written::written(list, self.context) {
                let rule = super::catalog::rule(
                    list.syntax,
                    attribute.namespace,
                    attribute.name,
                    self.context.configuration,
                );
                if clang_blocks(rule, attribute.name, new.inline, self) {
                    return Some(self.scratch.alloc_str(attribute.name));
                }
            }
        }
        None
    }

    /// The calling convention the new declaration writes, if any.
    fn new_convention(&self, new: &NewDeclaration<'tu>) -> Option<&'s str> {
        for list in self.declaration_attribute_lists(new.specifiers, Some(new.declarator)) {
            for attribute in written::written(list, self.context) {
                if matches!(
                    super::catalog::rule(
                        list.syntax,
                        attribute.namespace,
                        attribute.name,
                        self.context.configuration,
                    ),
                    Some(Rule::Convention(_))
                ) {
                    return Some(self.scratch.alloc_str(attribute.name));
                }
            }
        }
        None
    }

    /// Notes, under Clang's identity, an attribute `name` that function
    /// `binding` was given, whose rule is `rule`: the first Clang refuses
    /// beside `target` multiversioning, and the first calling convention.
    pub(super) fn note_version_attribute(
        &mut self,
        binding: usize,
        rule: Rule,
        name: &str,
        source: SourceVectors,
    ) {
        let convention = matches!(rule, Rule::Convention(_));
        let inline = self.attributes.versions.inline.contains(&binding);
        let blocks = clang_blocks(Some(rule), name, inline, self);
        let companion = VERSION_ATTRIBUTES.contains(&name);
        if !convention && !blocks && !companion {
            return;
        }
        let entity = self.entity_of(binding);
        let name: &str = self.scratch.alloc_str(name);
        if companion {
            _ = self
                .attributes
                .versions
                .companions
                .entry(entity)
                .or_insert((name, source));
        } else if convention {
            _ = self
                .attributes
                .versions
                .conventions
                .entry(entity)
                .or_insert(name);
        } else {
            _ = self
                .attributes
                .versions
                .blockers
                .entry(entity)
                .or_insert((name, source));
        }
    }

    /// Whether something used the function `entity` so far, outside an
    /// unevaluated operand and its own body, as Clang marks a declaration
    /// used (`Sema::MarkFunctionReferenced`: a recursive reference is not a
    /// use).
    fn function_used(&self, entity: EntityId) -> bool {
        let of = |binding: usize| {
            let data = self.bindings[binding];
            (data.linkage != Linkage::None)
                .then(|| self.correspondence.existing_entity(binding, data))
                .flatten()
        };
        self.evaluated_uses().any(|(binding, owner)| {
            of(binding) == Some(entity) && owner.and_then(of) != Some(entity)
        })
    }

    /// Clang's error `message` at `source`, with the note at `note`.
    fn version_error(
        &mut self,
        message: &str,
        source: SourceVectors,
        note: Option<(SourceVectors, VersionNote)>,
    ) {
        let text = self.context.string_cache.intern(message);
        let kind =
            SemanticErrorKind::Multiversion(note.map_or(VersionNote::Previous, |(_, note)| note));
        let place = note.map(|(place, _)| place);
        match self.attributes.versions.trigger {
            // Clang reports an earlier declaration's fault once it reads the
            // declaration that makes the function multiversioned.
            | Some(trigger) if trigger != source => self.with_report_order(
                crate::translation_phases::semantic_analysis::ReportOrder::ReadAt(trigger),
                |analyzer| analyzer.error(kind, source, Some(text), place),
            ),
            | _ => self.error(kind, source, Some(text), place),
        }
    }

    /// Settles each multiversioned function once the unit is analyzed:
    /// its versions, in Clang's order of first declaration, with what the
    /// resolver tests and the features each body may use, retained for
    /// lowering. Where bcc cannot make the versions the default version
    /// alone runs, with a warning naming why.
    pub(in crate::translation_phases::semantic_analysis) fn finish_versions(&mut self) {
        if !self.attributes.versions.active {
            return;
        }
        let target = self.context.configuration.target();
        let command_line = self.context.configuration.code_options().x86_features;
        let mut entities = ArenaVec::new_in(self.scratch);
        entities.extend(self.attributes.versions.sets.keys().copied());
        entities.sort_unstable_by_key(|entity| entity.0);
        for entity in entities {
            let set: &[VersionEntry<'_>] = self
                .scratch
                .alloc_slice_copy(&self.attributes.versions.sets[&entity]);
            let Some(&first) = set.first() else {
                continue;
            };
            let source = self.bindings[first.latest].name.source_vectors;
            let mut fallback = (target != Target::LinuxGnu).then_some(
                "on a target whose loader resolves no GNU indirect function, where Clang calls a \
                 resolver",
            );
            let mut versions = ArenaVec::new_in(self.types.tu);
            for entry in set {
                if entry.text == "default" {
                    versions.push(TargetVersion {
                        suffix:        None,
                        target:        None,
                        processor:     None,
                        features:      &[],
                        priority:      0,
                        plain_statics: entry.early,
                        defined:       entry.definition.is_some(),
                    });
                    continue;
                }
                // A version that only tunes Clang names `f.` and tests nothing.
                let parsed = parse_text(entry.text, self.scratch);
                let mut ordered = ArenaVec::new_in(self.scratch);
                ordered.extend(parsed.features.iter().map(|&(_, feature)| feature));
                // Clang orders the features of the symbol by priority.
                let rank = |feature: &str| clone_priority(feature, true).unwrap_or(usize::MAX);
                ordered.sort_by_key(|feature| rank(feature));
                let mut suffix = crate::util::bump::ArenaString::new_in(self.types.tu);
                if let Some(arch) = parsed.arch {
                    suffix.push_str("arch_");
                    suffix.push_str(arch);
                }
                for feature in &ordered {
                    if !suffix.is_empty() {
                        suffix.push('_');
                    }
                    suffix.push_str(feature);
                }
                let mut bits = ArenaVec::new_in(self.types.tu);
                bits.extend(
                    ordered
                        .iter()
                        .filter_map(|feature| cpu_feature_bit(feature, true)),
                );
                versions.push(TargetVersion {
                    suffix:        Some(suffix.into_str()),
                    target:        Some(
                        self.types
                            .tu
                            .alloc(command_line.target_attribute(entry.text)),
                    ),
                    processor:     parsed.arch.and_then(|arch| cpu_processor(arch, true)),
                    features:      self.types.tu.alloc_slice_copy(&bits),
                    priority:      clang_version_priority(ordered.iter().copied(), parsed.arch)
                        .unwrap_or(0),
                    plain_statics: entry.early,
                    defined:       entry.definition.is_some(),
                });
            }
            let apart = self.result_apart(set);
            if fallback.is_none() && apart.is_some_and(|size| size >= 64) {
                fallback = Some(
                    "returning a vector of 64 bytes or more in registers its versions' features \
                     change",
                );
            }
            // Another unit's resolver names the versions of an external
            // function, so only a `static` one may run its default alone.
            let external = self.bindings[first.latest].linkage != Linkage::Internal;
            let mut bindings = ArenaVec::new_in(self.types.tu);
            bindings.extend(
                self.attributes
                    .versions
                    .of
                    .iter()
                    .filter(|(_, (owner, _))| *owner == entity)
                    .map(|(&binding, &(_, version))| (binding, version)),
            );
            bindings.sort_unstable();
            // A `static` function's pragma before all its declarations is
            // never declared, in Clang as in bcc.
            let after = (!external)
                .then(|| bindings.first().map(|&(binding, _)| binding))
                .flatten();
            self.refuse_weak_pragmas_of(self.bindings[first.latest].name.name, external, after);
            if external
                && fallback.is_none()
                && let Some(size) = apart
            {
                self.refuse_references_apart(entity, set, size);
            }
            if external && let Some(reason) = fallback {
                let what = format_in!(self.scratch, "versions of an external function {reason}");
                self.with_report_order(
                    crate::translation_phases::semantic_analysis::ReportOrder::AtOwnPlace,
                    |analyzer| analyzer.version_refusal(what, source),
                );
            } else if let Some(reason) = fallback {
                let message = format_in!(
                    self.scratch,
                    "'target' multiversioning ignored: bcc makes no versions of a function \
                     {reason}; its default version runs"
                );
                self.target_warning(DiagnosticGroup::IgnoredAttributes, message, source);
            }
            let facts = self.types.tu.alloc(TargetVersions {
                versions: self.types.tu.alloc_slice_copy(&versions),
                bindings: self.types.tu.alloc_slice_copy(&bindings),
                dispatch: fallback.is_none(),
            });
            self.attributes.entity(entity).versions = Some(facts);
        }
    }

    /// The size of the vector the versions return in other registers than
    /// the unit's own calls read, if they do: a version whose features
    /// change how vectors travel (AVX from 32 bytes, AVX512F alone from 64)
    /// returns it in the widest registers they give, as Clang's versions
    /// do, while a caller reads the unit's. Arguments travel as the unit's
    /// features have them in every version, Clang's too. bcc's own versions
    /// return a 32-byte vector the unit's way; a larger one, measured on
    /// every back end, they return apart as well.
    fn result_apart(&self, set: &[VersionEntry<'_>]) -> Option<u64> {
        let first = set.first()?;
        let TypeKind::Function { result, .. } =
            self.types.nodes[self.bindings[first.latest].ty.index]
        else {
            return None;
        };
        if !matches!(self.types.nodes[result.index], TypeKind::Vector { .. }) {
            return None;
        }
        let size = self.types.layout(result)?.size;
        let command_line = self.context.configuration.code_options().x86_features;
        set.iter()
            .any(|entry| {
                entry.text != "default"
                    && command_line
                        .target_vector_threshold(&command_line.target_attribute(entry.text))
                        .is_some_and(|threshold| size >= threshold)
            })
            .then_some(size)
    }

    /// Refuses each call or address of the external function `entity` in
    /// this unit when its versions return a vector of `size` bytes apart
    /// and the unit does not define all of them: another unit's versions,
    /// Clang's among them, return it where this unit's code does not read
    /// it, and the program would compute a wrong value. A unit that
    /// defines every version calls bcc's, which return it the unit's way.
    fn refuse_references_apart(&mut self, entity: EntityId, set: &[VersionEntry<'_>], size: u64) {
        if set.iter().all(|entry| entry.definition.is_some()) {
            return;
        }
        let what = format_in!(
            self.scratch,
            "a call or address of a multiversioned function whose versions return a {size}-byte \
             vector in other registers than this unit reads (compile the unit with the versions' \
             vector features, such as -mavx or -mavx512f, or return the vector through a pointer)"
        );
        let mut sources = ArenaVec::new_in(self.scratch);
        sources.extend(
            self.attributes
                .versions
                .references
                .iter()
                .filter(|&&(owner, _)| owner == entity)
                .map(|&(_, source)| source),
        );
        for source in sources {
            self.with_report_order(
                crate::translation_phases::semantic_analysis::ReportOrder::AtOwnPlace,
                |analyzer| analyzer.version_refusal(what, source),
            );
        }
    }
}

/// The parts of a declaration about to be bound that Clang's rules read.
#[derive(Clone, Copy)]
struct NewDeclaration<'tu> {
    source:     SourceVectors,
    ty:         crate::translation_phases::semantic_analysis::TypeId,
    linkage:    Linkage,
    inline:     bool,
    noreturn:   bool,
    specifiers: Option<&'tu SpecifierExtension<'tu>>,
    declarator: Declarator<'tu>,
}

/// Whether Clang refuses an attribute written `name`, whose rule is `rule`,
/// beside `target` multiversioning: one it keeps on the declaration, other
/// than the few it takes and those of the function's type. Clang ignores an
/// attribute it does not know, and `gnu_inline` and `artificial` on a
/// function that is not `inline`, with its warning.
fn clang_blocks(
    rule: Option<Rule>,
    name: &str,
    inline: bool,
    analyzer: &Analyzer<'_, '_, '_>,
) -> bool {
    match rule {
        | None | Some(Rule::Ignored | Rule::Convention(_)) => false,
        | Some(_) =>
            !VERSION_COMPANIONS.contains(&name)
                && super::catalog::clang_knows(name, analyzer.context.configuration.target())
                && (inline || !matches!(name, "gnu_inline" | "artificial")),
    }
}

/// The calling convention a written name selects on x86-64 System V
/// targets, which Clang compares between versions.
fn canonical_convention(name: &str) -> &str {
    match name {
        | "" | "sysv_abi" | "cdecl" | "stdcall" | "fastcall" | "thiscall" | "pascal" => "",
        | other => other,
    }
}
