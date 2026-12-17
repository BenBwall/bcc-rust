# Diagnostic order across phases

Clang and GCC read a translation unit once: the parser pulls tokens from
the preprocessor, which lexes lazily, and semantic analysis runs as each
construct is parsed. They report every diagnostic when they reach the place
it arose at. bcc runs its phases one after the other (the whole unit is
preprocessed, then parsed, then analyzed), so its phases queue their
diagnostics phase by phase. The reporter (`src/diagnostics/reporter.rs`)
puts them back in the order the imitated compiler reports them before the
error limit and fatal errors stop the output. This note records the model
and its limits.

## Positions

A place in the unit as read is a `ReadingPosition` (`context/source_map.rs`):
the stretch of a file opening read without entering another file, and a
byte offset in it. Stretches are numbered in reading order, so the pair
orders places across `#include`s, and a header read twice has one stretch
per reading.

Each pending diagnostic gets a position when the reporter orders them
(`DiagnosticReporter::place_in_unit`):

| Phase | Kind | Place | Reported (merge position) |
| --- | --- | --- | --- |
| Preprocessing | directive (`#warning`, `#error`, redefinition, bad directive, missing header) | the directive, in the stretch read when it was queued | the place |
| Preprocessing | lexical (escape, literal, stray byte), made when a file is opened | its spelling | the place |
| Preprocessing | macro expansion (`##`, argument count, `defined`), token conversion (`_BitInt` suffix, keyword extensions) | its spelling, possibly in a macro's definition | no earlier than the end of the last token the preprocessor had handed on when it queued it (`Context::output_position`) |
| Parsing | every error and warning | the user-source end of its token (`ordering_location`), normally the found token, as Clang's current token | the place |
| Parsing | a report of the end of an input the error limit cut short | — | after everything |
| Semantic | at once (`ReportOrder::AtSite`) | what it names | once the last token of its ranges was read (Clang analyzes a construct after parsing it) |
| Semantic | Clang's reports on leaving a scope or a function (unused variables, unused labels, `-Wreturn-type`; `ReportOrder::Reached`) | what it names | once the token after the closing brace was read: a directive between the brace and that token is reported first |
| Semantic | GCC's use of a deprecated name (`ReportOrder::ReadAt`) | the first token of its line (`input_location`) | once the name was read |
| Semantic | GCC's reports on leaving a scope (`ReportOrder::After`) | the closing brace | the place |
| Semantic | reports after the unit (`ReportOrder::UnitEnd`: undefined internal functions, GCC's middle end) | — | after everything |
| Any | no place | — | with the phase's diagnostic before it |

## Merging

Each phase keeps its own order: runs of a phase's diagnostics that have a
place are ordered by place (the parser's lookahead can fetch a warning
beyond its current error, and the preprocessor lexes a file whole when it
opens it), while unplaced diagnostics and the errors of semantic analysis
keep the order their phase found them in, as they did before. The phases
are then merged (`DiagnosticReporter::merge_phases`): a diagnostic counts as
reported no earlier than its phase's diagnostics before it (a running
maximum over the merge positions), so the merge keeps each phase's order,
and at one position an earlier phase comes first. Folding (an error at the
place of an earlier one from the same mistake) runs before ordering, as
before; the error limit, `-Wfatal-errors`, `#pragma clang diagnostic fatal`
and a missing header then stop the merged output, so the errors kept are the
first ones of the unit as read.

The phases learn which phase queued an extension diagnostic, which all of
them report, from where in the queue it is
(`Context::begin_diagnostic_phase`).

## Early stops

A phase stops reading once its own errors at distinct places reach twice
the error limit's stopping error (`Context::stop_at_error_limit`). Those
errors arose behind its reading, and the reporter folds an error only into
one at the same place, so the stopping error sorts before anything the phase
would have read later, and before what a later phase would have reported
there. The lexer's diagnostics, made for a whole file when it is opened,
and extension diagnostics, which `__extension__` may withdraw, do not count.
The preprocessor's stop ends the parser's input but not the parser: it
parses the tokens it was given, whose errors interleave with the
preprocessor's, and its reports of the cut input's end sort last. Semantic
analysis stops after its own stopping error, at a block item or external
declaration, past which its diagnostics come later in the unit.

## Provenance

A preprocessing diagnostic's output position is recorded with the stretch
it was read in (`ErrorReading` in `context/diagnostics.rs`), keyed by its
range in the preprocessor's arena and moved with the range to the retained
arena when the arena is compacted, as the stretch always was. It is
recorded before each phase-6 token is retained, so it names the token
before the diagnostic. Clean compilations record nothing.

## Known differences

- Clang leaves out a scope's unused-variable warnings when an error was
  reported before it left the scope, including a preprocessor error it read
  after the closing brace; bcc counts only semantic errors in the scope
  (`tests/fixtures/diagnostics/phase_order.known`).
- The place bcc prints is unchanged: a `##` paste error is still printed at
  the `##` in the macro's definition, though it is ordered at its use.
- A semantic diagnostic is merged once the last token of its ranges was
  read. One whose ranges do not cover its construct comes before what the
  preprocessor reported later in the construct: in `lexpp-c23-constraints`
  the conversion error at the declarator (which Clang does not give) comes
  before the concatenation error of its initializer.
- Within one phase the order is what it was. Where Clang reports a
  semantic warning at a function's end (its runtime-behavior warnings), bcc
  merges it at its construct; only directives inside the function between
  the two can tell.
- Diagnostics of `-E`, `--tokens` and the preprocessor-only modes come
  from one phase and are written as the tokens are, unchanged.
