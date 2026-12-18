//! The table of `#pragma GCC diagnostic` and `#pragma clang diagnostic`
//! changes. Preprocessing finishes before parsing starts, so no mutable state
//! can serve later phases: each change records where it falls in the output
//! tokens, and a diagnostic looks up the settings at its first token, or at
//! the place the compiler it follows asks them for a warning it reports late
//! (`semantic_analysis/unused.rs`).
//!
//! Output-token order is the order GCC's and Clang's own lookups give for
//! everything but a directive inside macro arguments. It covers each inclusion
//! of a header apart, a macro expanded under other settings than its body was
//! defined under, and a `_Pragma` in a macro expansion, which governs the
//! tokens after it in that expansion: `QUIET(a = 3;)`, where `QUIET` wraps its
//! argument in `_Pragma` operators, is silent in both compilers.
//!
//! A diagnostic of phases 1-6 is reported as its token is produced, so the
//! latest change governs it. A later phase's location indexes the parser-token
//! provenance, which is in output order, directly, or a retained copy, which
//! [`DiagnosticPragmas::retained`] maps back. A unit without such a pragma has
//! an empty table and looks nothing up.
//!
//! GCC: <https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html>.
//! Clang: <https://clang.llvm.org/docs/UsersManual.html#controlling-diagnostics-via-pragmas>.
//! C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
//! PDF p. 171; §6.10.9 paragraph 1, p. 161; PDF p. 173.

use super::Context;
use crate::{
    configuration::{
        CL_CODED_WARNINGS,
        ClWarningState,
        ClWarnings,
        ClangGroups,
        CompilerConfiguration,
        DiagnosticGroup,
        ExtensionGroup,
        ExtensionPolicy,
        PragmaClass,
        PragmaExtensionReach,
    },
    translation_phases::{
        ErrorSeverity,
        ExtensionOption,
        GetSeverity,
        TranslationError,
        errors::ClassifiedError,
        preprocessing::{
            PreprocessorError,
            WarningSpecifier,
        },
        provenance::{
            SourceArena,
            SourceVectors,
        },
    },
    util::bump::{
        ArenaQueue,
        ArenaVec,
        Bump,
    },
};

/// What the diagnostic pragmas of one translation unit changed, in order.
pub(crate) struct DiagnosticPragmas<'tu> {
    changes:               ArenaVec<'tu, Change<'tu>>,
    /// The lines `cl`'s `#pragma warning(suppress: N)` withholds a warning
    /// on, which apply over the settings `changes` record.
    suppressions:          ArenaVec<'tu, Suppression>,
    /// The settings each `push` not yet popped saved.
    stack:                 ArenaVec<'tu, &'tu PragmaState>,
    /// The suppressions a `cl` `push` holds until its `pop`, by index, with
    /// the depth of [`Self::stack`] that push made.
    held:                  ArenaVec<'tu, (usize, usize)>,
    /// Each retained copy of parser-token provenance made while the table
    /// has changes: where the copy starts, and the parser-token index its
    /// first vector came from. Retained ranges only grow, so this is sorted.
    retained:              ArenaVec<'tu, (u32, u32)>,
    /// The `__extension__` operands and marked constructs the parser read
    /// in a unit where a pragma sets GCC's `pedantic` flag
    /// ([`ExtensionMark`]), in the order they start.
    marks:                 ArenaVec<'tu, ExtensionMark>,
    /// The innermost of [`Self::marks`] the parser is inside, or
    /// [`NO_MARK`].
    open_mark:             u32,
    /// The pragmas that set GCC's `pedantic` flag and are placed in the
    /// mark that holds them ([`Self::place_raises`]): how many, and the
    /// changes read so far.
    placed:                PlacedRaises,
    /// [`ExtensionMark::raise`] for the tokens outside every mark.
    file_raise:            u32,
    /// The value GCC's pragmas left `-Wimplicit-fallthrough=` for the whole
    /// unit ([`Context::gcc_fallthrough_off_in_unit`]).
    fallthrough:           GccFallthroughValue,
    /// The groups any diagnostic pragma has named, whatever it made of
    /// them ([`Context::pragmas_named`]).
    named:                 crate::configuration::GroupMask,
    /// How many Clang pragmas have named a group of [`ClangGroups`], which
    /// orders them in [`PragmaState::clang_groups`].
    clang_group_pragmas:   u32,
    /// A deterministic scaling-test count: the changes and marks the
    /// lookups of GCC's `pedantic` flag read. It is absent from production
    /// compilation.
    #[cfg(test)]
    pub(super) flag_steps: std::cell::Cell<usize>,
}

/// What GCC's pragmas made of the value of `-Wimplicit-fallthrough=`: a
/// `warning` or `error` that names the option sets it (to 3 for the
/// unnumbered form), and one that names `-Wextra` gives it 3 while nothing
/// of its own set it. `ignored`, `push` and `pop` change no value.
#[derive(Clone, Copy, Default)]
struct GccFallthroughValue {
    /// The value as GCC's `int` holds it, any but 0 turning the warning on.
    level: Option<i32>,
    extra: bool,
}

/// How far [`DiagnosticPragmas::place_raises`] has read the changes, and how
/// many of them set GCC's `pedantic` flag.
#[derive(Clone, Copy)]
struct PlacedRaises {
    changes: usize,
    raises:  u32,
}

/// The output tokens GCC reads with its `pedantic` flag saved and cleared:
/// an `__extension__` operand, or a declaration, member declaration or
/// function body the keyword marks, from the token at `start` up to the one
/// at `end`. `parent` is the mark that encloses it, or [`NO_MARK`], and
/// `depth` the number of marks open inside it, itself included. `raise` is
/// the token from which a pragma in the mark, and in none nested there, sets
/// the `pedantic` flag, or [`NO_RAISE`].
/// GCC 14, `c-parser.cc` (`disable_extension_diagnostics`,
/// `restore_extension_diagnostics`). GNU extension: GCC manual, "Alternate
/// Keywords".
#[derive(Clone, Copy)]
struct ExtensionMark {
    start:  u32,
    end:    u32,
    parent: u32,
    depth:  u32,
    raise:  u32,
}

/// No [`ExtensionMark`]: file scope, or wherever no mark is open.
const NO_MARK: u32 = u32::MAX;

/// No pragma placed there sets GCC's `pedantic` flag.
const NO_RAISE: u32 = u32::MAX;

/// `cl`'s warning `code`, which `suppress` withholds on lines `first` to
/// `last` of the source file `file`.
#[derive(Clone, Copy)]
struct Suppression {
    file:  u32,
    first: u32,
    last:  u32,
    code:  u16,
}

/// One change: the settings from `token`, an index into the parser-token
/// provenance, on.
#[derive(Clone, Copy)]
struct Change<'tu> {
    token: u32,
    state: &'tu PragmaState,
}

/// The warning settings in force at some point of a translation unit.
#[derive(Clone, Copy)]
struct PragmaState {
    configuration: CompilerConfiguration,
    /// One bit per group Clang's `fatal` made fatal.
    fatal:         crate::configuration::GroupMask,
    /// One bit per group any pragma classified, whose errors Clang's
    /// `-Wfatal-errors` then leaves errors: `makeUserMapping` sets
    /// `NoErrorAsFatal` on a pragma's mapping (and `NoWarningAsError`, which
    /// `configuration` already holds).
    mapped:        crate::configuration::GroupMask,
    /// What the latest pragma naming `-Wpedantic`, or Clang's
    /// `-Weverything`, which holds it, made of the extension diagnostics:
    /// `warning` keeps them from `-Werror`, and `error` from Clang's
    /// `-Wfatal-errors`.
    pedantic:      Option<PragmaSetting>,
    /// What Clang's `-Weverything` last set, which reaches diagnostics
    /// that belong to no other group.
    everything:    Option<PragmaSetting>,
    /// For each group of [`ClangGroups`], the latest Clang pragma naming it,
    /// by its place among those pragmas, with what it set
    /// ([`Context::clang_group_pragma_at`]).
    clang_groups:  [Option<(u32, PragmaSetting)>; ClangGroups::COUNT],
    /// Which extension diagnostics the pragmas in force reach
    /// ([`CompilerConfiguration::pragma_extension_reach`]). The command
    /// line alone classifies the others, after any other pragma or a
    /// balanced `push` and `pop`.
    extensions:    ExtensionPragmas,
    /// GCC's own option variables as the pragmas left them
    /// ([`GccOptions`]).
    gcc:           GccOptions,
}

/// What `#pragma GCC diagnostic` made of GCC's `pedantic` flag and of its
/// own options, by [`ExtensionGroup`] (`Pedantic` for the flag). A `warning`
/// or `error` naming an option also turns its variable on
/// (`control_warning_option` in GCC 14's `opts-common.cc` calls
/// `handle_generated_option`, as `-Werror=` implies the option), which no
/// `ignored` and no `pop` undoes: those change how its diagnostics are
/// classified (`diagnostic_classify_diagnostic` and
/// `diagnostic_pop_diagnostics` in `diagnostic.cc`), not the variable the
/// front end asks. So after
/// `#pragma GCC diagnostic warning "-Wpedantic"`, GCC is pedantic where it
/// decides by the flag rather than by a diagnostic: whether a comma heads a
/// static initializer, or `int a[] = {};` has a size. Only the end of an
/// `__extension__` operand or marked construct that holds the pragma undoes
/// that, as it restores the flag it saved ([`ExtensionMark`]).
/// GCC: <https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html>.
#[derive(Clone, Copy)]
struct GccOptions {
    /// One bit per variable a pragma turned on. A `pop` keeps it.
    raised:          u16,
    /// How many pragmas so far set the `pedantic` flag, which tells such a
    /// pragma from the other changes. A `pop` keeps it.
    pedantic_raises: u32,
    /// The class the latest pragma in force gave each option, two bits
    /// each: none, then [`PragmaClass`] plus one. A `pop` restores it.
    classes:         u32,
}

impl GccOptions {
    const NONE: Self = Self {
        raised:          0,
        pedantic_raises: 0,
        classes:         0,
    };

    const fn with(self, group: ExtensionGroup, class: PragmaClass) -> Self {
        let shift = group as u32 * 2;
        let sets = !matches!(class, PragmaClass::Ignored);
        let raised = if sets {
            self.raised | 1 << group as u16
        } else {
            self.raised
        };
        let pedantic = sets && matches!(group, ExtensionGroup::Pedantic);
        Self {
            raised,
            pedantic_raises: self.pedantic_raises + pedantic as u32,
            classes: (self.classes & !(3 << shift)) | (class as u32 + 1) << shift,
        }
    }

    const fn raised(self, group: ExtensionGroup) -> bool {
        self.raised & 1 << group as u16 != 0
    }

    const fn class(self, group: ExtensionGroup) -> Option<PragmaClass> {
        match self.classes >> (group as u32 * 2) & 3 {
            | 0 => None,
            | 1 => Some(PragmaClass::Ignored),
            | 2 => Some(PragmaClass::Warning),
            | _ => Some(PragmaClass::Error),
        }
    }
}

/// The extension diagnostics some pragma in force reaches: all of them, or
/// those filed under the GCC options of the groups set in `groups`, one bit
/// each.
#[derive(Clone, Copy)]
struct ExtensionPragmas {
    all:    bool,
    groups: u16,
}

impl ExtensionPragmas {
    const NONE: Self = Self {
        all:    false,
        groups: 0,
    };

    const fn with(self, reach: PragmaExtensionReach) -> Self {
        match reach {
            | PragmaExtensionReach::Nothing => self,
            | PragmaExtensionReach::Group(group) => Self {
                groups: self.groups | 1 << group as u16,
                ..self
            },
            | PragmaExtensionReach::All => Self { all: true, ..self },
        }
    }

    const fn reach(self, group: ExtensionGroup) -> bool {
        self.all || self.groups & 1 << group as u16 != 0
    }
}

/// A pragma's class for an option, with Clang's `fatal`.
#[derive(Clone, Copy)]
struct PragmaSetting {
    class: PragmaClass,
    fatal: bool,
}

/// What the settings at a diagnostic's place made of it.
#[derive(Clone, Copy)]
pub(crate) struct PragmaClassification {
    severity: ErrorSeverity,
    /// Clang's `fatal` named its group.
    fatal:    bool,
    /// A pragma named its group (see [`PragmaState::mapped`]).
    mapped:   bool,
}

impl PragmaState {
    fn classification(
        &self,
        group: DiagnosticGroup,
        severity: ErrorSeverity,
    ) -> PragmaClassification {
        PragmaClassification {
            severity,
            fatal: self.fatal.contains(group),
            mapped: self.mapped.contains(group),
        }
    }
}

impl<'tu> DiagnosticPragmas<'tu> {
    pub(super) fn new_in(tu: &'tu Bump) -> Self {
        Self {
            changes:                 ArenaVec::new_in(tu),
            suppressions:            ArenaVec::new_in(tu),
            stack:                   ArenaVec::new_in(tu),
            held:                    ArenaVec::new_in(tu),
            retained:                ArenaVec::new_in(tu),
            marks:                   ArenaVec::new_in(tu),
            open_mark:               NO_MARK,
            placed:                  PlacedRaises {
                changes: 0,
                raises:  0,
            },
            file_raise:              NO_RAISE,
            fallthrough:             GccFallthroughValue::default(),
            named:                   crate::configuration::GroupMask::EMPTY,
            clang_group_pragmas:     0,
            #[cfg(test)]
            flag_steps:              std::cell::Cell::new(0),
        }
    }

    /// Places each pragma that sets GCC's `pedantic` flag before the token
    /// `before` in the mark open now, which is the innermost that holds it:
    /// the parser calls this as a mark starts or ends, in token order, so a
    /// pragma not yet placed follows the start of every open mark and the
    /// end of every other. The first one placed in a mark, or outside
    /// every mark, is the one from which the flag is set there, so a
    /// lookup need not read the changes again
    /// ([`Context::gcc_pedantic_among_marks`]).
    fn place_raises(&mut self, before: u32) {
        while let Some(change) = self.changes.get(self.placed.changes).copied()
            && change.token < before
        {
            #[cfg(test)]
            self.flag_steps.set(self.flag_steps.get() + 1);
            let raises = change.state.gcc.pedantic_raises;
            if raises > self.placed.raises {
                let raise = match self.marks.get_mut(self.open_mark as usize) {
                    | Some(mark) => &mut mark.raise,
                    | None => &mut self.file_raise,
                };
                *raise = (*raise).min(change.token);
            }
            self.placed.raises = raises;
            self.placed.changes += 1;
        }
    }
}

impl<'tu> Context<'tu> {
    /// The warning settings that govern a diagnostic at `source`: the
    /// command line's, until a diagnostic pragma says otherwise.
    #[inline]
    pub(crate) fn configuration_at(&self, source: SourceVectors) -> CompilerConfiguration {
        match self.pragma_state_at(source) {
            | Some(state) => state.configuration,
            | None => self.configuration,
        }
    }

    /// Whether any diagnostic pragma has changed the settings, so that a
    /// warning the command line leaves off may still be on somewhere.
    #[inline]
    pub(crate) fn has_diagnostic_pragmas(&self) -> bool {
        !self.diagnostic_pragmas.changes.is_empty()
    }

    /// Whether a diagnostic pragma has named `group`, or an option that
    /// sets it, so that the pragmas may turn it on somewhere though the
    /// command line leaves it off.
    pub(crate) fn pragmas_named(&self, group: DiagnosticGroup) -> bool {
        self.diagnostic_pragmas.named.contains(group)
    }

    /// The warning settings in force at the end of the unit, as far as the
    /// output tokens go: once analysis runs, the latest change's.
    pub(crate) fn final_configuration(&self) -> CompilerConfiguration {
        self.current_pragma_state().configuration
    }

    /// Queues a diagnostic of a warning group as the settings at `source`
    /// classify it, which may be not at all.
    #[inline]
    pub(crate) fn classified_error(&mut self, source: SourceVectors, error: TranslationError<'tu>) {
        if self.diagnostic_pragmas.changes.is_empty() {
            self.pending_errors.push_back(error);
        } else {
            self.classify_with_pragmas(source, error);
        }
    }

    /// Queues a diagnostic of `group` that the caller has already asked is on,
    /// for one whose kind [`TranslationError::group`] does not name.
    #[inline]
    pub(crate) fn classified_group_error(
        &mut self,
        group: DiagnosticGroup,
        source: SourceVectors,
        error: TranslationError<'tu>,
    ) {
        if self.diagnostic_pragmas.changes.is_empty() {
            self.pending_errors.push_back(error);
        } else {
            self.classify_in_group(Some(group), source, error);
        }
    }

    /// Whether `warning "-Wpedantic"` governs `source`, which keeps a
    /// `-Wpedantic` diagnostic there from `-Werror` and `-pedantic-errors`.
    pub(crate) fn pedantic_warning_at(&self, source: SourceVectors) -> bool {
        self.pragma_state_at(source)
            .and_then(|state| state.pedantic)
            .is_some_and(|setting| setting.class == PragmaClass::Warning)
    }

    /// Whether GCC's `pedantic` flag is set where `source` is, which its
    /// front end asks where it decides what a construct means rather than
    /// whether to report it. The command line's `-Wpedantic` sets it
    /// ([`CompilerConfiguration::gcc_pedantic_flag`]), and so does a
    /// `warning` or `error` pragma naming it, whatever a later `ignored` or
    /// `pop` does ([`GccOptions`]). `__extension__` saves the flag, clears
    /// it over its operand or the construct it marks, and restores what it
    /// saved after it: a pragma before the mark sets nothing inside it, and
    /// one inside it sets the flag only up to its end
    /// ([`ExtensionMark`]).
    ///
    /// `cleared` says whether the caller is inside an `__extension__`
    /// operand or marked construct, which decides it in a unit where no
    /// pragma sets the flag; in any other the marks the parser recorded
    /// decide by the place of `source`.
    /// GCC 14, `c-parser.cc` (`disable_extension_diagnostics`,
    /// `restore_extension_diagnostics`).
    /// GCC: <https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html>.
    pub(crate) fn gcc_pedantic_at(&self, source: SourceVectors, cleared: bool) -> bool {
        if self.tracks_extension_marks() {
            self.gcc_pedantic_among_marks(source, cleared).0
        } else {
            !cleared && self.configuration.gcc_pedantic_flag()
        }
    }

    /// Whether GCC's `pedantic` flag is clear at `source`, outside every
    /// `__extension__`, though the command line or a pragma in force would
    /// have its `-Wpedantic` reports made: the pragmas that set the flag
    /// were all inside an `__extension__` operand or marked construct, whose
    /// end restored the cleared flag, and GCC makes no such report while
    /// the flag is clear (`diagnostic_context::diagnostic_enabled` asks the
    /// option's variable before any classification).
    pub(crate) fn gcc_pedantic_restored_clear(&self, source: SourceVectors) -> bool {
        self.tracks_extension_marks()
            && self.gcc_pedantic_among_marks(source, false) == (false, true)
    }

    /// Whether GCC's `pedantic` flag is set at `source` inside an
    /// `__extension__` operand or marked construct, by a pragma that is
    /// inside it too. GCC then makes there what it reports by the flag
    /// alone (`pedwarn` under `-Wpedantic`: a zero-length array, `goto *`),
    /// which is syntax of GNU `origin`, but not what it reports about an
    /// older standard, since `__extension__` also cleared
    /// `warn_c90_c99_compat` and its kin, which no pragma sets
    /// (`pedwarn_c90`, `pedwarn_c99` and `pedwarn_c11` in `c-errors.cc`).
    pub(crate) fn gcc_pedantic_set_inside_mark(
        &self,
        origin: crate::configuration::FeatureOrigin,
        source: SourceVectors,
    ) -> bool {
        matches!(origin, crate::configuration::FeatureOrigin::Gnu)
            && self.tracks_extension_marks()
            && self.gcc_pedantic_among_marks(source, true) == (true, false)
    }

    /// Whether a pragma sets GCC's `pedantic` flag somewhere in the unit,
    /// so that the parser records its `__extension__` marks
    /// ([`Self::set_extension_marks`]). Preprocessing has finished by then,
    /// and the latest change counts every such pragma.
    #[inline]
    pub(crate) fn tracks_extension_marks(&self) -> bool {
        self.diagnostic_pragmas
            .changes
            .last()
            .is_some_and(|change| change.state.gcc.pedantic_raises != 0)
    }

    /// Records that the parser, about to read `next` (`None` at the end of
    /// the input), now has `depth` `__extension__` marks open where it had
    /// `open`: each one more starts an [`ExtensionMark`] there, after the
    /// keyword when `next` is that keyword itself, and each one fewer ends
    /// the innermost.
    #[cold]
    #[inline(never)]
    pub(crate) fn set_extension_marks(
        &mut self,
        next: Option<SourceVectors>,
        after_keyword: bool,
        open: usize,
        depth: usize,
    ) {
        let end = u32::try_from(self.parser_token_vectors.len())
            .expect("parser provenance fits its 32-bit source ranges");
        let token = next
            .and_then(|next| self.pragma_token_of(next))
            .unwrap_or(end);
        let limit = |depth: usize| u32::try_from(depth).unwrap_or(u32::MAX);
        let pragmas = &mut self.diagnostic_pragmas;
        for depth in open + 1..=depth {
            let mark = ExtensionMark {
                start:  token + u32::from(after_keyword),
                end:    u32::MAX,
                parent: pragmas.open_mark,
                depth:  limit(depth),
                raise:  NO_RAISE,
            };
            pragmas.place_raises(mark.start);
            pragmas.open_mark = limit(pragmas.marks.len());
            pragmas.marks.push(mark);
        }
        while let Some(mark) = pragmas.marks.get(pragmas.open_mark as usize).copied()
            && mark.depth > limit(depth)
        {
            pragmas.place_raises(token);
            pragmas.marks[pragmas.open_mark as usize].end = token;
            pragmas.open_mark = mark.parent;
        }
    }

    /// GCC's `pedantic` flag at `source` in a unit whose marks the parser
    /// recorded ([`Self::gcc_pedantic_at`]), and whether `source` is
    /// outside every mark. A pragma sets the flag at `source` if it comes
    /// before it in the innermost mark that holds `source`, or at file
    /// scope when none does, and in no mark nested there, which has ended
    /// and restored the flag. A location no output token has is decided as
    /// in a unit without marks, by `cleared` and the latest change.
    ///
    /// The lookup reads no change twice: a pragma already placed is the
    /// first of its mark or later ([`DiagnosticPragmas::place_raises`]),
    /// and one not yet placed is in the mark open now, which the count of
    /// such pragmas before `source` tells.
    #[cold]
    #[inline(never)]
    fn gcc_pedantic_among_marks(&self, source: SourceVectors, cleared: bool) -> (bool, bool) {
        let command_line = self.configuration.gcc_pedantic_flag();
        let changes = &self.diagnostic_pragmas.changes;
        let Some(token) = self.pragma_token_of(source) else {
            let raised = self
                .current_pragma_state()
                .gcc
                .raised(ExtensionGroup::Pedantic);
            return (!cleared && (command_line || raised), !cleared);
        };
        let pragmas = &self.diagnostic_pragmas;
        let mark = self.extension_mark_at(token);
        let raise = pragmas
            .marks
            .get(mark as usize)
            .map_or(pragmas.file_raise, |mark| mark.raise);
        let count = changes
            .partition_point(|change| change.token <= token)
            .checked_sub(1)
            .map_or(0, |last| changes[last].state.gcc.pedantic_raises);
        let raised = raise <= token || (mark == pragmas.open_mark && count > pragmas.placed.raises);
        (raised || (mark == NO_MARK && command_line), mark == NO_MARK)
    }

    /// The innermost [`ExtensionMark`] that holds the output token `token`,
    /// or [`NO_MARK`]. Marks nest, so one that holds `token` is the last
    /// that starts at or before it, or encloses that one.
    fn extension_mark_at(&self, token: u32) -> u32 {
        let marks = &self.diagnostic_pragmas.marks;
        let after = marks.partition_point(|mark| mark.start <= token);
        let mut index = after
            .checked_sub(1)
            .map_or(NO_MARK, |last| u32::try_from(last).unwrap_or(NO_MARK));
        while let Some(mark) = marks.get(index as usize) {
            #[cfg(test)]
            self.diagnostic_pragmas
                .flag_steps
                .set(self.diagnostic_pragmas.flag_steps.get() + 1);
            if token < mark.end {
                break;
            }
            index = mark.parent;
        }
        index
    }

    /// What the pragmas before `source` made of GCC's own option of
    /// `group`: whether one turned its variable on, and the class the
    /// latest one in force gave its diagnostics ([`GccOptions`]).
    pub(crate) fn gcc_option_pragmas_at(
        &self,
        group: ExtensionGroup,
        source: SourceVectors,
    ) -> (bool, Option<PragmaClass>) {
        self.pragma_state_at(source).map_or((false, None), |state| {
            (state.gcc.raised(group), state.gcc.class(group))
        })
    }

    /// The class Clang's `-Weverything` set where `source` is, if a pragma set
    /// one.
    pub(crate) fn everything_class_at(&self, source: SourceVectors) -> Option<PragmaClass> {
        self.pragma_state_at(source)
            .and_then(|state| state.everything)
            .map(|setting| setting.class)
    }

    /// [`Self::everything_class_at`] for an extension diagnostic of `option`,
    /// if only Clang's `-Weverything` reaches it: a pragma naming `-Wpedantic`
    /// does not, before or after that one.
    pub(crate) fn everything_class_outside_pedantic(
        &self,
        option: ExtensionOption,
        source: SourceVectors,
    ) -> Option<PragmaClass> {
        if option == ExtensionOption::Everything {
            self.everything_class_at(source)
        } else {
            None
        }
    }

    /// The extension policy that decides an extension diagnostic of `option`
    /// at `source` where no `-Weverything` pragma set its class
    /// ([`Self::everything_class_outside_pedantic`]). GCC files what Clang
    /// warns of by default outside `-Wpedantic` under that option, so a pragma
    /// naming it maps it there. Clang's maps none of it: `-pedantic-errors`
    /// still makes it an error, and `error "-Wpedantic"` alone does not. So
    /// under Clang's rules the command line's policy decides it, but where
    /// that one leaves it unreported, which Clang's default does not, a
    /// pragma that turns `-Wpedantic` on reports it as the warning Clang
    /// gives by default.
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) fn extension_policy_at(
        &self,
        option: ExtensionOption,
        source: SourceVectors,
    ) -> ExtensionPolicy {
        let policy = self.configuration_at(source).extension_policy();
        if option != ExtensionOption::Everything
            || self.configuration.compiler_identity().rules()
                != crate::configuration::RuleSet::Clang
        {
            return policy;
        }
        match self.configuration.extension_policy() {
            | ExtensionPolicy::Allow if policy != ExtensionPolicy::Allow => ExtensionPolicy::Warn,
            | command_line => command_line,
        }
    }

    /// Whether the latest pragma naming `-Wpedantic`, or with `everything`
    /// Clang's `-Weverything`, made an extension diagnostic at `source` an
    /// error, and if so whether as Clang's `fatal`. Such an error is a
    /// pragma's mapping, which Clang's `-Wfatal-errors` leaves an error (see
    /// [`PragmaState::mapped`]).
    pub(crate) fn pedantic_error_at(
        &self,
        source: SourceVectors,
        everything: bool,
    ) -> Option<bool> {
        let state = self.pragma_state_at(source)?;
        let setting = if everything {
            state.everything
        } else {
            state.pedantic
        }?;
        (setting.class == PragmaClass::Error).then_some(setting.fatal)
    }

    /// What the Clang pragmas at `source` make of an extension diagnostic in
    /// the Clang groups `groups`
    /// ([`crate::configuration::clang_extension_groups`]). Clang classifies a
    /// diagnostic by the latest pragma naming a group that holds it, `push` and
    /// `pop` included (`DiagnosticsEngine:: setSeverityForGroup` in Clang 23's
    /// `Diagnostic.cpp`); bcc follows that only while a pragma naming
    /// `-Wc11-extensions` or `-Wc23-extensions` is in force, and otherwise
    /// leaves the diagnostic to the rules every other one follows
    /// ([`GroupPragma::Elsewhere`]).
    pub(crate) fn clang_group_pragma_at(
        &self,
        groups: ClangGroups,
        source: SourceVectors,
    ) -> GroupPragma {
        let Some(state) = self.pragma_state_at(source) else {
            return GroupPragma::Elsewhere;
        };
        // A pragma naming `-Wc2y-extensions` or `-Wpre-c2y-compat` maps only
        // the diagnostics that group holds; one naming `-Weverything` maps a
        // compatibility warning too, which no other option bcc models holds.
        let named = |index: usize| state.clang_groups[index].is_some() && groups.holds(index);
        if state.clang_groups[ClangGroups::C11_INDEX].is_none()
            && state.clang_groups[ClangGroups::C23_INDEX].is_none()
            && !named(ClangGroups::C2Y_INDEX)
            && !named(ClangGroups::PRE_C2Y_COMPAT_INDEX)
            && !(groups.holds(ClangGroups::PRE_C2Y_COMPAT_INDEX)
                && named(ClangGroups::EVERYTHING_INDEX))
        {
            return GroupPragma::Elsewhere;
        }
        let latest = (0..ClangGroups::COUNT)
            .filter(|&index| groups.holds(index))
            .filter_map(|index| {
                state.clang_groups[index].map(|(order, setting)| (order, index, setting))
            })
            .max_by_key(|&(order, ..)| order);
        match latest {
            | None => GroupPragma::Unnamed,
            | Some((_, _, setting)) => GroupPragma::Mapped(setting.class, setting.fatal),
        }
    }

    /// Queues an extension diagnostic at the `severity` and Clang `fatal`
    /// a pragma's mapping gave it, which the reporter must not change.
    pub(crate) fn push_mapped_extension(
        &mut self,
        mut error: TranslationError<'tu>,
        severity: ErrorSeverity,
        fatal: bool,
    ) {
        if let TranslationError::Parsing(parsing) = &mut error {
            parsing.severity_is_final = true;
            parsing.pragma_mapped = true;
            parsing.fatal = fatal;
            self.pending_errors.push_back(error);
            return;
        }
        let error = self.tu.alloc(error);
        self.pending_errors
            .push_back(TranslationError::Classified(ClassifiedError {
                error,
                severity,
                fatal,
                mapped: true,
            }));
    }

    /// Queues an extension diagnostic of the warning `option`, which
    /// `warning "-Wpedantic"` keeps from `-Werror`. One whose severity is the
    /// extension policy's and that no group of its own classifies is an error
    /// of that pragma's `error` or `fatal` making, which Clang's
    /// `-Wfatal-errors` leaves an error. What Clang warns of by default
    /// outside `-Wpedantic` answers to its `-Weverything` alone, which also
    /// gave it its severity. A parser diagnostic records either itself, since
    /// the parser edits it after queueing it and the reporter folds it by its
    /// variant.
    pub(crate) fn classified_extension(
        &mut self,
        source: SourceVectors,
        mut error: TranslationError<'tu>,
        option: ExtensionOption,
    ) {
        let outside_pedantic = option == ExtensionOption::Everything
            && self.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang;
        let everything = self.everything_class_outside_pedantic(option, source);
        let (severity, fatal) = match error.severity() {
            | ErrorSeverity::Warning if everything == Some(PragmaClass::Warning) =>
                (ErrorSeverity::Warning, false),
            | ErrorSeverity::Warning if !outside_pedantic && self.pedantic_warning_at(source) =>
                (ErrorSeverity::Warning, false),
            | ErrorSeverity::Error
                if error.group().is_none()
                    && (option == ExtensionOption::Pedantic || everything.is_some()) =>
            {
                let Some(fatal) = self.pedantic_error_at(source, everything.is_some()) else {
                    self.classified_error(source, error);
                    return;
                };
                (ErrorSeverity::Error, fatal)
            },
            | _ => {
                self.classified_error(source, error);
                return;
            },
        };
        if let TranslationError::Parsing(parsing) = &mut error {
            parsing.severity_is_final = true;
            parsing.pragma_mapped = true;
            parsing.fatal = fatal;
            self.pending_errors.push_back(error);
            return;
        }
        let error = self.tu.alloc(error);
        self.pending_errors
            .push_back(TranslationError::Classified(ClassifiedError {
                error,
                severity,
                fatal,
                mapped: true,
            }));
    }

    /// What the settings at `source` make of a diagnostic of `group`, for a
    /// caller that holds part of the context while it queues one with
    /// [`Self::raw_classified_preprocessor_error`]: `None` where only the
    /// command line's settings hold, or where they silence it, which the
    /// caller has already asked [`Self::group_severity`].
    pub(crate) fn pragma_classification(
        &self,
        group: DiagnosticGroup,
        source: SourceVectors,
    ) -> Option<(&'tu Bump, PragmaClassification)> {
        let state = self.pragma_state_at(source)?;
        let severity = state.configuration.diagnostic_severity(group)?;
        Some((self.tu, state.classification(group, severity)))
    }

    /// Queues `error` as [`Self::pragma_classification`] classified it.
    #[cold]
    #[inline(never)]
    pub(crate) fn raw_classified_preprocessor_error(
        pending_errors: &mut ArenaQueue<'tu, TranslationError<'tu>>,
        classified: Option<(&'tu Bump, PragmaClassification)>,
        error: PreprocessorError<'tu>,
    ) {
        let error = TranslationError::Preprocessing(error);
        pending_errors.push_back(match classified {
            | Some((tu, classification)) => TranslationError::Classified(ClassifiedError {
                severity: classification.severity,
                fatal:    classification.fatal,
                mapped:   classification.mapped,
                error:    tu.alloc(error),
            }),
            | None => error,
        });
    }

    #[cold]
    #[inline(never)]
    fn classify_with_pragmas(&mut self, source: SourceVectors, error: TranslationError<'tu>) {
        self.classify_in_group(error.group(), source, error);
    }

    fn classify_in_group(
        &mut self,
        group: Option<DiagnosticGroup>,
        source: SourceVectors,
        error: TranslationError<'tu>,
    ) {
        let Some(state) = self.pragma_state_at(source) else {
            self.pending_errors.push_back(error);
            return;
        };
        let classification = if let Some(group) = group {
            let Some(severity) = state.configuration.diagnostic_severity(group) else {
                return;
            };
            state.classification(group, severity)
        } else {
            self.pending_errors.push_back(error);
            return;
        };
        let error = self.tu.alloc(error);
        self.pending_errors
            .push_back(TranslationError::Classified(ClassifiedError {
                error,
                severity: classification.severity,
                fatal: classification.fatal,
                mapped: classification.mapped,
            }));
    }

    /// `#pragma ... diagnostic <class> "-W<name>"`, with Clang's `fatal`.
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_diagnostic_class(&mut self, name: &str, class: PragmaClass, fatal: bool) {
        if class != PragmaClass::Ignored
            && self.configuration.compiler_identity() == crate::configuration::CompilerIdentity::Gcc
        {
            self.gcc_pragma_fallthrough_value(name);
        }
        let name = self.configuration.pragma_option_name(name);
        let mut state = self.current_pragma_state();
        self.classify_in_state(&mut state, name, class, fatal);
        if self.configuration.compiler_identity().rules() == crate::configuration::RuleSet::Gcc
            && let Some(group) = gcc_option(name)
        {
            state.gcc = state.gcc.with(group, class);
        }
        self.record_pragma_state(&state);
    }

    /// Gives the warning option `name` the class `class` in `state`, with
    /// Clang's `fatal`.
    fn classify_in_state(
        &mut self,
        state: &mut PragmaState,
        name: &str,
        class: PragmaClass,
        fatal: bool,
    ) {
        state.configuration = state.configuration.with_pragma_class(name, class);
        let mask = self.configuration.pragma_group_mask(name);
        self.diagnostic_pragmas.named = self.diagnostic_pragmas.named.union(mask);
        state.fatal = if fatal {
            state.fatal.union(mask)
        } else {
            state.fatal.difference(mask)
        };
        state.mapped = state.mapped.union(mask);
        state.extensions = state
            .extensions
            .with(self.configuration.pragma_extension_reach(name));
        // Clang's `-Weverything` holds `-Wpedantic`.
        let everything = name == "everything"
            && self.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang;
        let setting = Some(PragmaSetting { class, fatal });
        if name == "pedantic" || everything {
            state.pedantic = setting;
        }
        if everything {
            state.everything = setting;
        }
        if self.configuration.compiler_identity().rules() == crate::configuration::RuleSet::Clang
            && let Some(index) = ClangGroups::index_of(name)
        {
            self.diagnostic_pragmas.clang_group_pragmas += 1;
            state.clang_groups[index] = Some((
                self.diagnostic_pragmas.clang_group_pragmas,
                PragmaSetting { class, fatal },
            ));
        }
    }

    /// The value a GCC pragma that is not `ignored` gives
    /// `-Wimplicit-fallthrough=` when it names `name`. GCC sets an option's
    /// value as the pragma is read and asks it of no place: the warning
    /// reads the value the unit ends with, so `#pragma GCC diagnostic error
    /// "-Wimplicit-fallthrough=0"` silences the functions before it too.
    /// The value is GCC's `integral_argument` without its range on the
    /// command line, stored in an `int`: `=256` turns the warning on, and
    /// so does `=99999999999999999999`, which `strtoull` reads as its
    /// largest value; the preprocessor rejected one greater than `INT_MAX`
    /// or that is no number.
    /// GCC 14, `control_warning_option` in `opts-common.cc` and
    /// `maybe_warn_implicit_fallthrough` in `gimplify.cc`.
    fn gcc_pragma_fallthrough_value(&mut self, name: &str) {
        let value = &mut self.diagnostic_pragmas.fallthrough;
        match name.strip_prefix("implicit-fallthrough") {
            | Some("") => value.level = Some(3),
            | Some(level) => {
                if let Some(level) = level
                    .strip_prefix('=')
                    .and_then(crate::configuration::gcc_integral_argument)
                {
                    // `int` keeps the low 32 bits.
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "GCC stores the value in an int"
                    )]
                    let level = level as i32;
                    value.level = Some(level);
                }
            },
            | None if name == "extra" => value.extra = true,
            | None => {},
        }
    }

    /// Whether GCC reports no `-Wimplicit-fallthrough` in the unit, since
    /// the value its command line and pragmas left the option is 0
    /// ([`Self::gcc_pragma_fallthrough_value`]).
    pub(crate) fn gcc_fallthrough_off_in_unit(&self) -> bool {
        let value = self.diagnostic_pragmas.fallthrough;
        match value.level {
            | Some(level) => level == 0,
            | None =>
                self.configuration.implicit_fallthrough_level() == 0
                    && (!value.extra || self.configuration.implicit_fallthrough_level_named()),
        }
    }

    /// One number of `#pragma warning(<specifier>: <number>)` under the `cl`
    /// identity, for the warnings bcc gives `cl`'s code: `disable` and
    /// `error` set it so, and `default` or a level shows it from that level
    /// again, undoing a `/wd` or `/we`. Microsoft Learn: "warning pragma".
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_warning_number(
        &mut self,
        number: u32,
        specifier: WarningSpecifier,
        line: (u32, u32),
    ) {
        let Some(code) = u16::try_from(number)
            .ok()
            .filter(|&code| ClWarnings::default_level(code).is_some())
        else {
            return;
        };
        let mut state = self.current_pragma_state();
        let before = state.configuration.cl_warnings();
        let (warnings, error) = match specifier {
            | WarningSpecifier::Disable =>
                (before.with_state(code, ClWarningState::Disabled), false),
            | WarningSpecifier::Error => (before.with_state(code, ClWarningState::Error), true),
            | WarningSpecifier::Default => (before.with_default(code, false), false),
            | WarningSpecifier::Once => (before.with_default(code, true), false),
            | WarningSpecifier::Level(level) =>
                (before.with_state(code, ClWarningState::Level(level)), false),
            | WarningSpecifier::Suppress => {
                self.pragma_warning_suppress(code, line);
                return;
            },
        };
        state.configuration = state.configuration.with_cl_pragma(warnings, Some(code));
        // An error the pragma made is `cl`'s `error CNNNN`, not a warning
        // `/WX` makes an error after C2220.
        for &group in CL_CODED_WARNINGS
            .iter()
            .filter(|warning| warning.code == code)
            .flat_map(|warning| warning.groups)
        {
            let mask = crate::configuration::GroupMask::of(group);
            state.mapped = if error {
                state.mapped.union(mask)
            } else {
                state.mapped.difference(mask)
            };
        }
        self.record_pragma_state(&state);
    }

    /// `#pragma warning(suppress: code)` under the `cl` identity on `line`
    /// of a source file: `cl` withholds the warning on that line and the
    /// next. A
    /// `suppress` on a line another one reaches holds that one's warnings
    /// to its own next line too. Its settings are those of the lines, where
    /// the other changes are those of the tokens after them; it gives the
    /// table a change, which a diagnostic then looks up.
    /// Microsoft Learn: "warning pragma".
    fn pragma_warning_suppress(&mut self, code: u16, (file, line): (u32, u32)) {
        let next = line.saturating_add(1);
        for suppression in self.diagnostic_pragmas.suppressions.iter_mut().rev() {
            if suppression.file != file || suppression.last < line {
                break;
            }
            suppression.last = next;
        }
        self.diagnostic_pragmas.suppressions.push(Suppression {
            file,
            first: line,
            last: next,
            code,
        });
        if self.diagnostic_pragmas.changes.is_empty() {
            let state = self.current_pragma_state();
            self.record_pragma_state(&state);
        }
    }

    /// `#pragma warning(push)` under the `cl` identity on `line`, after its
    /// push. `suppress` pushes the settings itself and pops them after its
    /// next line, so when that line is this `push`, the pop takes this
    /// `push`'s entry instead, and the suppression lasts until the `pop`
    /// that matches this `push`. Microsoft Learn: "warning pragma".
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_warning_push(&mut self, (file, line): (u32, u32)) {
        let depth = self.diagnostic_pragmas.stack.len();
        for (index, suppression) in self.diagnostic_pragmas.suppressions.iter_mut().enumerate() {
            if suppression.file == file && suppression.last == line {
                suppression.last = u32::MAX;
                self.diagnostic_pragmas.held.push((depth, index));
            }
        }
    }

    /// `#pragma warning(pop)` under the `cl` identity on `line`, before its
    /// pop: the suppressions the matching `push` held end on this line
    /// ([`Self::pragma_warning_push`]).
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_warning_pop(&mut self, line: u32) {
        let depth = self.diagnostic_pragmas.stack.len();
        while let Some(&(held, index)) = self.diagnostic_pragmas.held.last()
            && held >= depth
        {
            _ = self.diagnostic_pragmas.held.pop();
            self.diagnostic_pragmas.suppressions[index].last = line;
        }
    }

    /// `#pragma warning(push, n)` under the `cl` identity, after its push:
    /// level `n` until the matching `pop`.
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_warning_level(&mut self, level: u8) {
        let mut state = self.current_pragma_state();
        let warnings = state.configuration.cl_warnings().with_level(level);
        state.configuration = state.configuration.with_cl_pragma(warnings, None);
        self.record_pragma_state(&state);
    }

    /// `#pragma ... diagnostic push`.
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_diagnostic_push(&mut self) {
        let state = self.current_pragma_state();
        let state = &*self.tu.alloc(state);
        self.diagnostic_pragmas.stack.push(state);
    }

    /// `#pragma ... diagnostic pop`, which restores the settings the matching
    /// `push` saved. Without one, GCC goes back to the command line's, and
    /// Clang changes nothing and returns false to report it.
    #[cold]
    #[inline(never)]
    pub(crate) fn pragma_diagnostic_pop(&mut self) -> bool {
        let mut state = match self.diagnostic_pragmas.stack.pop() {
            | Some(state) => *state,
            | None if self.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang =>
                return false,
            | None => Self::initial_pragma_state(self.configuration),
        };
        // GCC restores the classifications, not the option variables a
        // pragma turned on ([`GccOptions`]).
        let current = self.current_pragma_state().gcc;
        state.gcc.raised |= current.raised;
        state.gcc.pedantic_raises = current.pedantic_raises;
        // The command line's `-pedantic-errors` or `-Werror=pedantic`
        // classified the `-Wpedantic` reports as errors, and a later
        // `-Wno-pedantic` only cleared the flag, which a popped pragma has
        // set again: with no pragma's class left in force, GCC makes the
        // reports as the errors the command line asked for
        // (`diagnostic_context::classify_diagnostic` keeps that class for
        // the `pop`).
        if state.gcc.raised(ExtensionGroup::Pedantic)
            && state.pedantic.is_none()
            && self.configuration.extension_policy() == ExtensionPolicy::Allow
            && self.configuration.gcc_pedantic_error_class()
        {
            self.classify_in_state(&mut state, "pedantic", PragmaClass::Error, false);
        }
        self.record_pragma_state(&state);
        true
    }

    /// Notes that a copy of `source` now starts at `start` in the retained
    /// provenance. `source` is in the parser-token or retained provenance.
    #[cold]
    #[inline(never)]
    pub(super) fn record_retained_pragma_copy(&mut self, start: u32, source: SourceVectors) {
        let Some(token) = self.pragma_token_of(source) else {
            return;
        };
        self.diagnostic_pragmas.retained.push((start, token));
    }

    /// Notes that `anchor`, a zero-width location just made for syntax the
    /// input left out, stands where `token` is, or at the end of the output.
    /// It copies no provenance, so nothing else says which settings hold there.
    #[inline]
    pub(crate) fn record_retained_pragma_anchor(
        &mut self,
        anchor: SourceVectors,
        token: Option<SourceVectors>,
    ) {
        if self.records_retained_pragma_copies() {
            self.record_anchor_place(anchor, token);
        }
    }

    #[cold]
    #[inline(never)]
    fn record_anchor_place(&mut self, anchor: SourceVectors, token: Option<SourceVectors>) {
        let (_, start) = SourceArena::decode(anchor);
        let place = match token {
            | Some(token) => self.pragma_token_of(token),
            | None => u32::try_from(self.parser_token_vectors.len()).ok(),
        };
        if let Some(place) = place {
            self.diagnostic_pragmas.retained.push((start, place));
        }
    }

    /// Whether retained copies of parser-token provenance need recording.
    #[inline]
    pub(super) fn records_retained_pragma_copies(&self) -> bool {
        !self.diagnostic_pragmas.changes.is_empty()
    }

    fn record_pragma_state(&mut self, state: &PragmaState) {
        let token = u32::try_from(self.parser_token_vectors.len())
            .expect("parser provenance fits its 32-bit source ranges");
        let state = &*self.tu.alloc(*state);
        self.diagnostic_pragmas
            .changes
            .push(Change { token, state });
    }

    fn current_pragma_state(&self) -> PragmaState {
        self.diagnostic_pragmas
            .changes
            .last()
            .map_or(Self::initial_pragma_state(self.configuration), |change| {
                *change.state
            })
    }

    const fn initial_pragma_state(configuration: CompilerConfiguration) -> PragmaState {
        PragmaState {
            configuration,
            fatal: crate::configuration::GroupMask::EMPTY,
            mapped: crate::configuration::GroupMask::EMPTY,
            pedantic: None,
            everything: None,
            clang_groups: [None; ClangGroups::COUNT],
            extensions: ExtensionPragmas::NONE,
            gcc: GccOptions::NONE,
        }
    }

    /// Whether a pragma in force at `source` reaches an extension diagnostic
    /// whose tag names `group` (see [`PragmaState::extensions`]), rather
    /// than the command line's classification of it.
    #[inline]
    pub(crate) fn extension_pragma_governs(
        &self,
        group: ExtensionGroup,
        source: SourceVectors,
    ) -> bool {
        self.pragma_state_at(source)
            .is_some_and(|state| state.extensions.reach(group))
    }

    /// The settings at `source`, or `None` where only the command line's
    /// hold: in a unit without diagnostic pragmas, or before the first one.
    #[inline]
    fn pragma_state_at(&self, source: SourceVectors) -> Option<PragmaState> {
        if self.diagnostic_pragmas.changes.is_empty() {
            return None;
        }
        let state = *self.pragma_state_in_table(source)?;
        if self.diagnostic_pragmas.suppressions.is_empty() || source.length() == 0 {
            return Some(state);
        }
        Some(self.suppressed_state(state, source))
    }

    /// `state` with the warnings `suppress` withholds on the line of
    /// `source`.
    #[cold]
    #[inline(never)]
    fn suppressed_state(&self, mut state: PragmaState, source: SourceVectors) -> PragmaState {
        let vector = self.file_vector(source);
        let (file, line) = (vector.source_file_index, vector.line);
        for suppression in &self.diagnostic_pragmas.suppressions {
            if suppression.file == file && (suppression.first..=suppression.last).contains(&line) {
                let code = suppression.code;
                let warnings = state
                    .configuration
                    .cl_warnings()
                    .with_state(code, ClWarningState::Disabled);
                state.configuration = state.configuration.with_cl_pragma(warnings, Some(code));
            }
        }
        state
    }

    #[cold]
    #[inline(never)]
    fn pragma_state_in_table(&self, source: SourceVectors) -> Option<&'tu PragmaState> {
        let changes = &self.diagnostic_pragmas.changes;
        // A location no output token has yet was reported while its token was
        // being produced, under the latest change.
        let Some(token) = self.pragma_token_of(source) else {
            return changes.last().map(|change| change.state);
        };
        let after = changes.partition_point(|change| change.token <= token);
        after.checked_sub(1).map(|last| changes[last].state)
    }

    /// The parser-token index of the first token of `source`, if it has one.
    fn pragma_token_of(&self, source: SourceVectors) -> Option<u32> {
        let (arena, start) = SourceArena::decode(source);
        match arena {
            | SourceArena::Preprocessor => None,
            | SourceArena::ParserTokens => Some(start),
            | SourceArena::Retained => {
                let retained = &self.diagnostic_pragmas.retained;
                let after = retained.partition_point(|&(copy, _)| copy <= start);
                after.checked_sub(1).map(|last| retained[last].1)
            },
        }
    }
}

/// The variable of GCC's a pragma naming the warning option `name` (without
/// its `-W`) sets, of those [`GccOptions`] follows: the `pedantic` flag, and
/// the options GCC files its `pedwarn_c90` reports under and leaves alone
/// inside `__extension__`.
/// What the Clang pragmas make of an extension diagnostic of
/// [`crate::configuration::clang_extension_groups`]
/// ([`Context::clang_group_pragma_at`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GroupPragma {
    /// No pragma naming `-Wc11-extensions` or `-Wc23-extensions` is in
    /// force: the rules every other diagnostic follows decide it.
    Elsewhere,
    /// Such a pragma is in force but none names a group that holds the
    /// diagnostic: the command line classifies it.
    Unnamed,
    /// The latest pragma naming one of its groups (`-Wc23-extensions`, its
    /// subgroup `-Wvariadic-macro-arguments-omitted`, `-Wpedantic`,
    /// `-Weverything`): its class (and Clang `fatal`) is final.
    Mapped(PragmaClass, bool),
}

fn gcc_option(name: &str) -> Option<ExtensionGroup> {
    Some(match name {
        | "pedantic" => ExtensionGroup::Pedantic,
        | "vla" => ExtensionGroup::Vla,
        | "declaration-after-statement" => ExtensionGroup::DeclarationAfterStatement,
        | _ => return None,
    })
}
