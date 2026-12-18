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
| Preprocessing | lexical (escape, literal, stray byte), made for a whole file when it is opened | its spelling | the place |
| Preprocessing | directive (`#warning`, `#error`, redefinition, bad directive, missing header) | the directive, in the stretch read when it was queued | in the order queued, no earlier than the preprocessor's diagnostics before it |
| Preprocessing | an unclosed `#if`, found at the end of its file | the end of that file | as a directive's |
| Preprocessing | macro expansion (`##`, argument count, `defined`), token conversion (`_BitInt` suffix, keyword extensions) | its spelling, possibly in a macro's definition | as a directive's, and no earlier than the end of the last token the preprocessor had handed on when it queued it (`Context::output_position`) |
| Parsing | every error and warning | the user-source end of its token (`ordering_location`), normally the found token, as Clang's current token | the place |
| Parsing | the report of an empty unit when the error limit ended the input before any token | — | after everything |
| Semantic | at once (`ReportOrder::AtSite`) | what it names | once the last token of its ranges was read (Clang analyzes a construct after parsing it) |
| Semantic | an assignment's, initializer's, argument's or `return`'s conversion (`ReportOrder::AfterRead`) | what it names | once the last token of the value was read: a fault the preprocessor found in the value comes first |
| Semantic | Clang's reports on leaving a scope or a function (unused variables, unused and undefined labels, `-Wreturn-type`; `ReportOrder::Reached`) | what it names | once the token after the closing brace was read: a directive between the brace and that token is reported first |
| Semantic | Clang's warnings that wait for the end of their function (unused values, runtime behavior, uninitialized variables, fallthrough; `ReportOrder::FunctionEnd`) | the closing brace | as `Reached`, after the function's own reports above |
| Semantic | GCC's use of a deprecated name (`ReportOrder::ReadAt`) | the first token of its line (`input_location`) | once the name was read |
| Semantic | GCC's reports on leaving a scope (`ReportOrder::After`) | the closing brace | the place |
| Semantic | reports after the unit: a tentative definition never completed, unused and undefined internal objects and functions, GCC's middle end (`ReportOrder::UnitEnd`; Clang's `ReportOrder::SiteAtUnitEnd`, which keeps their places among its own) | — | after everything |
| Any | no place | — | with the phase's diagnostic before it |

## Merging

Each phase keeps its own order, which is the order it read the unit in:
the preprocessor's diagnostics come in the order it queued them, but the
lexer's, made for a whole file when it is opened, are ordered by place, and
so are runs of the parser's diagnostics and of semantic analysis's warnings
that have a place (the parser's lookahead can fetch a warning beyond its
current error); semantic analysis's errors and unplaced diagnostics keep
the order their phase found them in. Two diagnostics a directive queued
keep their order: the missing `>` of `#include <a.h` comes before the
failed search. The phases are then merged
(`DiagnosticReporter::merge_phases`): a diagnostic counts as reported no
earlier than its phase's diagnostics before it (a running maximum over the
merge positions), and at one position an earlier phase comes first. A
diagnostic reported later than its phase's others (`Reached`,
`FunctionEnd`, `ReadAt`, `SiteAtUnitEnd`) is
alone delayed to that point: it does not delay what follows it, so the
deprecation Clang reports inside a function still precedes a directive after
the function, before which Clang reports the function's unused variable.
Folding (an error at the place of an earlier one from the same mistake)
runs before ordering, as before; the error limit, `-Wfatal-errors`,
`#pragma clang diagnostic fatal` and a missing header then stop the merged
output, so the errors kept are the first ones of the unit as read, and what
is found at the end of a file or of the unit stops it only there. An error
`-Wfatal-errors` leaves unwritten ends nothing: GCC then names the option.

The phases learn which phase queued an extension diagnostic, which all of
them report, from where in the queue it is
(`Context::begin_diagnostic_phase`).

## Early stops

A phase stops once its own errors at distinct places reach twice the error
limit's stopping error (`Context::stop_at_error_limit`). The parser and
semantic analysis stop reading there: those errors arose behind their
reading, and the reporter folds an error only into one at the same place,
so the stopping error sorts before anything they would have read later.
The lexer's diagnostics, made for a whole file when it is opened, and
extension diagnostics, which `__extension__` may withdraw, do not count.

The preprocessor ends the parser's input only when it has handed on no
token: the parser loses nothing, and its report of an empty unit sorts
last. Otherwise cutting the tokens would leave the construct being read
open, and recovery from that would change what analysis reports before the
cut (an undeclared name in a function, then `#error` lines in it). So the
preprocessor reads on, the parser and analysis see the whole unit and
report what they would, and only the preprocessor's own later diagnostics
are left out: it queues no more, and drops what it queued by other paths
before parsing (`Context::drop_diagnostics_past_error_limit`). Its
diagnostics come in the order it queued them, merged no earlier than the
place it had reached, so each one left out comes after the kept errors at
twice the stopping error's distinct places, and so after the stopping
error; a file it opens later lies after them too. The limited output is the
unlimited output cut at the limit (`error_limit_corpus`, which generates
360 units whose stopping error falls in each phase in turn, inside open
functions and initializers). Reading on through 50,000 `#error` lines after
a declaration costs about a third of the unlimited run
(`compile_resources::error_limit_stops_the_phases`).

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
- A semantic diagnostic is merged once the last token of its ranges, or
  of the value it converts, was read. One whose ranges do not cover its
  construct otherwise comes before what the preprocessor reported later in
  the construct.
- A malformed `#include <a.h` reports the missing `>` and then searches for
  the header, as GCC does; Clang searches no further.
- Within one phase the order is what it was. Where Clang reports a
  semantic warning at a function's end (its runtime-behavior warnings), bcc
  merges it at its construct; only directives inside the function between
  the two can tell.
- Diagnostics of `-E`, `--tokens` and the preprocessor-only modes come
  from one phase and are written as the tokens are, unchanged.

## Golden snapshots

The merge moved snapshots only to the same diagnostics in another order,
with one exception of form: GCC's format prints a context heading
(`In function 'f':`, `At top level:`) where the function a diagnostic is in
changes, so in eight GCC-format snapshots the headings follow the new order,
as GCC 14 prints them for that order.
