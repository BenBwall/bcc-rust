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
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    configuration::DiagnosticGroup,
    diagnostics::format_in,
    target::{
        clone_priority,
        cpu_feature_bit,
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
            Inlining,
            UnsupportedAttribute,
        },
    },
    util::bump::ArenaVec,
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
        let inlining = self.attributes.entity(entity).inlining;
        if inlining != Inlining::Default {
            let name = if inlining == Inlining::Always {
                "always_inline"
            } else {
                "noinline"
            };
            if gcc && inlining == Inlining::Always {
                self.target_warning(
                    DiagnosticGroup::GccAttributes,
                    "ignoring attribute 'target_clones' because it conflicts with attribute \
                     'always_inline'",
                    attribute.source,
                );
                return;
            }
            if !gcc {
                let message = format_in!(
                    self.scratch,
                    "attribute 'target_clones' multiversioning cannot be combined with attribute \
                     '{name}'"
                );
                self.target_refusal(message, attribute.source);
                return;
            }
        }
        match self.attributes.entity(entity).clones {
            | Some(previous) if !same_versions(previous, versions) =>
                self.refuse(UnsupportedAttribute::Multiversioning, attribute.source),
            | Some(_) => {},
            | None => self.attributes.entity(entity).clones = Some(versions),
        }
    }

    /// What each compiler does with `always_inline` or `noinline`, named
    /// `name`, on a function `target_clones` makes versions of: Clang
    /// refuses both, and GCC ignores `always_inline`. Returns whether the
    /// attribute is to be dropped.
    pub(super) fn inlining_conflicts_with_clones(
        &mut self,
        inlining: Inlining,
        name: &str,
        source: SourceVectors,
    ) -> bool {
        if self.gcc_identity() {
            if inlining != Inlining::Always {
                return false;
            }
            let message = format_in!(
                self.scratch,
                "ignoring attribute '{name}' because it conflicts with attribute 'target_clones'"
            );
            self.target_warning(DiagnosticGroup::GccAttributes, message, source);
        } else {
            let message = format_in!(
                self.scratch,
                "attribute 'target_clones' multiversioning cannot be combined with attribute \
                 '{name}'"
            );
            self.target_refusal(message, source);
        }
        true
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
        for (index, &(entry, literal)) in entries.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            if versions.iter().any(|version| version.name == entry) {
                if gcc && entry == "default" {
                    self.target_refusal("multiple 'default' targets were set", name);
                    return None;
                }
                if gcc {
                    self.refuse(UnsupportedAttribute::TargetClonesRepeated, source);
                    return None;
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
            if entry.starts_with("arch=") {
                self.refuse(UnsupportedAttribute::TargetClonesProcessor, source);
                return None;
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
                self.refuse(UnsupportedAttribute::TargetClonesFeature, source);
                return None;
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

/// Whether two declarations list the same versions.
fn same_versions(left: &[CloneVersion<'_>], right: &[CloneVersion<'_>]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| left.name == right.name && left.index == right.index)
}
