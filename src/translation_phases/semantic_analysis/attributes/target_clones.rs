//! GNU `target_clones` on an x86 function: one version of its definition for
//! each feature the attribute lists, and one for the processors without
//! them, the default, which a resolver chooses among when the program loads.
//! Each compiler reads the list its own way: both take several strings and
//! split each at its commas, which Clang warns of when the two forms mix;
//! Clang ignores, with a warning, an attribute naming a feature it makes no
//! version for and drops a repeated entry with another, while GCC refuses
//! such a feature and ignores, with a warning, a list of one version. Both
//! refuse a list without `default`, and an attribute on anything but a
//! function, or with `target` on the same function, each in its words.
//! Lowering makes the versions and the resolver (`lowering/multiversion.rs`).
//!
//! bcc makes the versions on x86-64 Linux with glibc, the one target where
//! both compilers dispatch through a GNU indirect function that bcc's back
//! ends carry, and refuses the attribute by name elsewhere (`catalog.rs`). It
//! refuses a version that names a processor (`arch=`), and under GCC's identity
//! a repeated entry, which GCC compiles into two definitions of one symbol.
//! GNU extension: GCC manual, "Common Function Attributes", `target_clones`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>
//! Clang extension: Clang Attributes Reference, "`target_clones`".
//! <https://clang.llvm.org/docs/AttributeReference.html#target-clones>
//! C99: §6.7, p. 97; PDF p. 109 (declarations, extended by GNU attributes).

use super::{
    catalog::Rule,
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    configuration::DiagnosticGroup,
    diagnostics::format_in,
    target::{
        clone_priority,
        cpu_feature_bit,
        cpu_processor,
        target_attribute_faults,
    },
    translation_phases::{
        SourceVectors,
        preprocessing::{
            StringTokenType,
            TokenType,
        },
        semantic_analysis::{
            Analyzer,
            CloneVersion,
            DefinitionKind,
            Inlining,
            Linkage,
            TypeKind,
            UnsupportedAttribute,
        },
    },
    util::{
        bump::ArenaVec,
        string_cache::StringCacheId,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Applies `target_clones` to `subject`.
    pub(super) fn target_clones_attribute(
        &mut self,
        subject: Subject,
        attribute: WrittenAttribute<'_>,
    ) {
        let gcc = self.gcc_identity();
        let Subject::Function { binding, .. } = subject else {
            if gcc {
                self.target_warning(
                    DiagnosticGroup::GccAttributes,
                    "'target_clones' attribute ignored",
                    attribute.source,
                );
            } else {
                self.target_refusal(
                    "'target_clones' attribute only applies to functions",
                    attribute.source,
                );
            }
            return;
        };
        let Some(entries) = self.clone_entries(attribute, gcc) else {
            return;
        };
        let name = self.bindings[binding].name.source_vectors;
        let Some(versions) = self.clone_versions(&entries, gcc, attribute.source, name) else {
            return;
        };
        let entity = self.entity_of(binding);
        if self.attributes.entity(entity).target.is_some() {
            self.clone_conflict(attribute.source);
            return;
        }
        // GCC ignores `target_clones` on a function some declaration made
        // `always_inline`, with its warning; Clang refuses it beside
        // `noinline` or `always_inline` on the same declaration only.
        if gcc && self.attributes.entity(entity).inlining == Inlining::Always {
            self.target_warning(
                DiagnosticGroup::GccAttributes,
                "ignoring attribute 'target_clones' because it conflicts with attribute \
                 'always_inline'",
                attribute.source,
            );
            return;
        }
        if !gcc {
            if let Some(name) = self.attributes.declaration.inlining {
                self.clone_inlining_conflict(name, binding);
                return;
            }
            self.attributes.declaration.clones = true;
        }
        if !gcc && let Some(&(blocker, source)) = self.attributes.clone_blockers.get(&entity) {
            self.clone_blocked(blocker, source);
            return;
        }
        match self.attributes.entity(entity).clones {
            | Some(previous) if !same_versions(previous, versions) =>
                self.refuse(UnsupportedAttribute::Multiversioning, attribute.source),
            | Some(_) => {},
            | None => self.attributes.entity(entity).clones = Some(versions),
        }
    }

    /// Notes, under Clang's identity, that function `binding` was given
    /// `attribute`, whose rule is `rule`: Clang refuses `target_clones`
    /// beside any attribute but a few that change nothing about the
    /// versions (measured from Clang 23), whichever comes first. `target`,
    /// `always_inline` and `noinline` have their own words.
    pub(super) fn note_clone_blocker(
        &mut self,
        binding: usize,
        rule: Rule,
        attribute: WrittenAttribute<'_>,
    ) {
        let name = attribute.name.trim_matches('_');
        if matches!(
            rule,
            Rule::TargetClones
                | Rule::Target
                | Rule::NoInline
                | Rule::AlwaysInline
                | Rule::Convention(_)
                | Rule::Ignored
        ) || CLANG_CLONE_COMPANIONS.contains(&name)
        {
            return;
        }
        let entity = self.entity_of(binding);
        if self.attributes.entity(entity).clones.is_some() {
            self.clone_blocked(name, attribute.source);
            return;
        }
        let name = self.scratch.alloc_str(name);
        _ = self
            .attributes
            .clone_blockers
            .entry(entity)
            .or_insert((name, attribute.source));
    }

    /// Clang's refusal of `target_clones` beside the attribute `name`.
    fn clone_blocked(&mut self, name: &str, source: SourceVectors) {
        let message = format_in!(
            self.scratch,
            "attribute 'target_clones' multiversioning cannot be combined with attribute '{name}'"
        );
        self.target_refusal(message, source);
    }

    /// Whether the function `binding` declares has `target_clones` versions.
    pub(in crate::translation_phases::semantic_analysis) fn has_clones(
        &mut self,
        binding: usize,
    ) -> bool {
        let entity = self.entity_of(binding);
        self.attributes
            .entities
            .get(&entity)
            .is_some_and(|attributes| attributes.clones.is_some())
    }

    /// Settles the versions of each function defined in the unit, once its
    /// body and types are known: one whose body saves a label's address in
    /// a static object cannot be copied, which GCC refuses and for which bcc
    /// runs Clang's default version alone (Clang shares the table, whose
    /// addresses are the default version's); one passing or returning a
    /// vector of 32 bytes or more (whose registers would differ between
    /// versions) and an external inline definition (whose versions GCC
    /// never emits) run their default version alone, with the warning.
    pub(in crate::translation_phases::semantic_analysis) fn finish_clones(&mut self) {
        let gcc = self.gcc_identity();
        for index in 0..self.function_records.len() {
            let record = &self.function_records[index];
            let (Some(binding), static_label) = (record.binding, record.static_label) else {
                continue;
            };
            let entity = self.entity_of(binding);
            if self
                .attributes
                .entities
                .get(&entity)
                .is_none_or(|attributes| attributes.clones.is_none())
            {
                continue;
            }
            let name = self.bindings[binding].name.source_vectors;
            let reason = if static_label {
                if gcc {
                    self.target_refusal(
                        "clones for 'target_clones' attribute cannot be created",
                        name,
                    );
                }
                "that saves a label's address in a static object"
            } else if self.passes_wide_vector(binding) {
                "passing or returning a vector of 32 bytes or more"
            } else if self.bindings[binding].linkage == Linkage::External
                && !self.attributes.entity(entity).weak
                && self.definitions.iter().any(|definition| {
                    definition.binding == binding && definition.kind == DefinitionKind::Inline
                })
            {
                "whose definition is an inline definition"
            } else {
                continue;
            };
            if !(gcc && static_label) {
                self.clone_fallback(reason, name);
            }
            self.attributes.entity(entity).clones = None;
        }
    }

    /// Whether function `binding` passes or returns a vector of 32 bytes or
    /// more, alone or in an array.
    fn passes_wide_vector(&self, binding: usize) -> bool {
        let TypeKind::Function {
            result, parameters, ..
        } = self.types.nodes[self.bindings[binding].ty.index]
        else {
            return false;
        };
        parameters.iter().copied().chain([result]).any(|mut ty| {
            while let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
                ty = element;
            }
            matches!(self.types.nodes[ty.index], TypeKind::Vector { .. })
                && self
                    .types
                    .layout(ty)
                    .is_some_and(|layout| layout.size >= 32)
        })
    }

    /// Warns that bcc makes no versions of a function, for `reason`, and
    /// compiles its default version alone: every version computes the same
    /// function, so that is a correct translation of the program.
    pub(in crate::translation_phases::semantic_analysis) fn clone_fallback(
        &mut self,
        reason: &str,
        source: SourceVectors,
    ) {
        let message = format_in!(
            self.scratch,
            "'target_clones' attribute ignored: bcc makes no versions of a function {reason}; its \
             default version runs"
        );
        self.target_warning(DiagnosticGroup::IgnoredAttributes, message, source);
    }

    /// Under GCC's rules, `always_inline` or `noinline`, named `name`, on a
    /// function `target_clones` makes versions of: GCC ignores
    /// `always_inline` with its warning, whatever declaration wrote the
    /// versions. Returns whether the attribute is to be dropped.
    pub(super) fn inlining_conflicts_with_clones(
        &mut self,
        inlining: Inlining,
        name: &str,
        source: SourceVectors,
    ) -> bool {
        if inlining != Inlining::Always {
            return false;
        }
        let message = format_in!(
            self.scratch,
            "ignoring attribute '{name}' because it conflicts with attribute 'target_clones'"
        );
        self.target_warning(DiagnosticGroup::GccAttributes, message, source);
        true
    }

    /// Clang's refusal of `target_clones` beside the inlining attribute
    /// `name` on one declaration of the function `binding`, at its name.
    /// Clang: `CheckMultiVersionAdditionalRules` in
    /// `clang/lib/Sema/SemaDecl.cpp`.
    pub(super) fn clone_inlining_conflict(&mut self, name: StringCacheId, binding: usize) {
        if core::mem::replace(&mut self.attributes.declaration.reported, true) {
            return;
        }
        let name = self.context.string_cache.at(name);
        let message = format_in!(
            self.scratch,
            "attribute 'target_clones' multiversioning cannot be combined with attribute '{name}'"
        );
        let at = self
            .context
            .retain_source_start(self.bindings[binding].name.source_vectors);
        self.attribute_refusal(message, at);
    }

    /// What each compiler does with `target_clones` and `target` on one
    /// function: Clang refuses them, and GCC ignores `target_clones`.
    pub(super) fn clone_conflict(&mut self, source: SourceVectors) {
        if self.gcc_identity() {
            self.target_warning(
                DiagnosticGroup::GccAttributes,
                "ignoring attribute 'target_clones' because it conflicts with attribute 'target'",
                source,
            );
        } else {
            self.target_refusal(
                "'target_clones' and 'target' attributes are not compatible",
                source,
            );
        }
    }

    /// Each version the attribute lists, with the string that lists it,
    /// once each string is split at its commas; or `None` after the
    /// compiler's refusal of an argument that is no string. Clang warns
    /// where several strings mix with commas.
    fn clone_entries(
        &mut self,
        attribute: WrittenAttribute<'_>,
        gcc: bool,
    ) -> Option<ArenaVec<'tu, (&'tu str, SourceVectors)>> {
        let tokens = attribute.arguments.unwrap_or_default();
        let mut strings = ArenaVec::new_in(self.types.tu);
        let mut current: Option<(&'tu str, SourceVectors)> = None;
        for token in tokens {
            if self.context.string_cache.at(token.contents) == "," {
                strings.extend(current.take());
                continue;
            }
            let decoded = match token.kind {
                | TokenType::String(StringTokenType::String(id)) =>
                    self.context.literal_text_in(self.types.tu, id, false),
                | _ => None,
            };
            let Some(decoded) = decoded else {
                self.target_refusal(
                    if gcc {
                        "'target_clones' attribute argument not a string constant"
                    } else {
                        "expected string literal as argument of 'target_clones' attribute"
                    },
                    if gcc {
                        attribute.source
                    } else {
                        token.source_vectors
                    },
                );
                return None;
            };
            current = Some(match current {
                | Some((text, source)) => (format_in!(self.types.tu, "{text}{decoded}"), source),
                | None => (decoded, token.source_vectors),
            });
        }
        strings.extend(current);
        if strings.len() > 1
            && strings.iter().any(|(text, _)| text.contains(','))
            && !gcc
            && let Some(&(_, first)) = strings.first()
        {
            self.target_warning(
                DiagnosticGroup::TargetClonesMixedSpecifiers,
                "mixing 'target_clones' specifier mechanisms is permitted for GCC compatibility; \
                 use a comma separated sequence of string literals, or a string literal \
                 containing a comma-separated list of versions",
                first,
            );
        }
        let mut entries = ArenaVec::new_in(self.types.tu);
        for &(text, source) in &strings {
            entries.extend(text.split(',').map(|entry| (entry, source)));
        }
        Some(entries)
    }

    /// The versions `entries` make, or `None` when the compiler refuses or
    /// ignores the attribute, which it has then said: `source` is where the
    /// attribute stands and `name` the function's name, where GCC reports.
    fn clone_versions(
        &mut self,
        entries: &[(&'tu str, SourceVectors)],
        gcc: bool,
        source: SourceVectors,
        name: SourceVectors,
    ) -> Option<&'tu [CloneVersion<'tu>]> {
        if gcc && entries.len() == 1 {
            self.target_warning(
                DiagnosticGroup::GccAttributes,
                "single 'target_clones' attribute is ignored",
                source,
            );
            return None;
        }
        let command_line = self.context.configuration.code_options().x86_features;
        let mut versions: ArenaVec<'tu, CloneVersion<'tu>> = ArenaVec::new_in(self.types.tu);
        let mut defaults = 0;
        let mut fallback = None::<&str>;
        for (index, &(entry, literal)) in entries.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            if versions.iter().any(|version| version.name == entry) {
                if gcc && entry == "default" {
                    self.target_refusal("multiple 'default' targets were set", name);
                    return None;
                }
                if gcc {
                    // GCC compiles both into one symbol; bcc runs the default.
                    _ = fallback.get_or_insert("whose list repeats a feature");
                    continue;
                }
                self.target_warning(
                    DiagnosticGroup::FunctionMultiversion,
                    "version list contains duplicate entries",
                    literal,
                );
                continue;
            }
            if entry == "default" {
                defaults += 1;
                versions.push(CloneVersion {
                    name: entry,
                    index,
                    target: None,
                    test: None,
                });
                continue;
            }
            if let Some(processor) = entry.strip_prefix("arch=")
                && cpu_processor(processor, !gcc).is_some()
            {
                _ = fallback.get_or_insert("for a processor (`arch=`)");
                continue;
            }
            let test = clone_priority(entry, !gcc)
                .and_then(|priority| Some((cpu_feature_bit(entry, !gcc)?, priority)));
            let target = test.map(|_| command_line.target_attribute(entry));
            let (Some(test), Some(target)) = (test, target) else {
                self.unknown_clone(entry, gcc, literal, name);
                return None;
            };
            // A feature bcc's `target` does not implement, which it refuses
            // with that attribute's words.
            if target_attribute_faults(entry, !gcc).next().is_some() {
                _ = fallback.get_or_insert("for a feature bcc's `target` does not implement");
                continue;
            }
            versions.push(CloneVersion {
                name: entry,
                index,
                target: Some(self.types.tu.alloc(target)),
                test: Some(test),
            });
        }
        // Clang numbers the versions in order, counting a repeated entry,
        // and gives the default the last number wherever it stands.
        let features = u32::try_from(
            entries
                .iter()
                .filter(|(entry, _)| *entry != "default")
                .count(),
        )
        .unwrap_or(u32::MAX);
        for version in &mut versions {
            version.index = if version.name == "default" {
                features
            } else {
                let before = entries[..version.index as usize]
                    .iter()
                    .filter(|(entry, _)| *entry != "default")
                    .count();
                u32::try_from(before).unwrap_or(u32::MAX)
            };
        }
        if defaults == 0 {
            if gcc {
                self.target_refusal("'default' target was not set", name);
            } else {
                self.target_refusal(
                    "'target_clones' multiversioning requires a default target",
                    source,
                );
            }
            return None;
        }
        if let Some(reason) = fallback {
            self.clone_fallback(reason, source);
            return None;
        }
        Some(self.types.tu.alloc_slice_copy(&versions))
    }

    /// Each compiler's word on a version it makes no clone for: Clang
    /// ignores the attribute, and GCC refuses it, in other words for a
    /// feature its `target` takes.
    fn unknown_clone(
        &mut self,
        entry: &str,
        gcc: bool,
        literal: SourceVectors,
        name: SourceVectors,
    ) {
        if !gcc {
            let message = format_in!(
                self.scratch,
                "unsupported '{entry}' in the 'target_clones' attribute string; 'target_clones' \
                 attribute ignored"
            );
            self.target_warning(DiagnosticGroup::IgnoredAttributes, message, literal);
        } else if entry.is_empty() {
            self.target_refusal(
                "an empty string cannot be in 'target_clones' attribute",
                name,
            );
        } else if target_attribute_faults(entry, false).next().is_none() {
            let message = format_in!(
                self.scratch,
                "ISA '{entry}' is not supported in 'target' attribute, use 'arch=' syntax"
            );
            self.target_refusal(message, name);
        } else {
            let message = format_in!(
                self.scratch,
                "attribute 'target_clone' argument '{entry}' is unknown"
            );
            self.target_refusal(message, name);
        }
    }
}

/// The attributes Clang 23 takes beside `target_clones` (measured: each
/// other declaration attribute it refuses).
const CLANG_CLONE_COMPANIONS: &[&str] =
    &["nothrow", "nonnull", "noreturn", "artificial", "gnu_inline"];

/// Whether two declarations list the same versions.
fn same_versions(left: &[CloneVersion<'_>], right: &[CloneVersion<'_>]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.name == right.name && left.index == right.index)
}
