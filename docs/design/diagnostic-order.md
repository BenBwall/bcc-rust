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
| Semantic | Clang's reports on leaving a scope or a function (unused variables, unused and undefined labels, `-Wreturn-type`, then unused parameters, `-Wmissing-prototypes` and a definition's identifier list; `ReportOrder::Reached`) | what it names | once the token after the closing brace was read: a directive between the brace and that token is reported first |
| Semantic | Clang's warnings that wait for the end of their function (unused values, runtime behavior, uninitialized variables, fallthrough; `ReportOrder::FunctionEnd`) | the closing brace | as `Reached`, after the function's own reports above |
| Semantic | Clang's implicit conversion warnings, which the conversion walk gives at the end of the function (`ReportOrder::ReadAt`) | what it names | once the last token of the full expression was read, where Clang checks it, whatever the walk reported before |
| Semantic | GCC's use of a deprecated name, and a declarator without a prototype (`ReportOrder::ReadAt`) | the first token of its line (`input_location`), or a tag's name read after it | once the name, or the declarator's `()`, was read |
| Semantic | GCC's reports on leaving a scope (`ReportOrder::After`) | the closing brace | the place |
| Semantic | found before or after analysis reads its place (`ReportOrder::AtOwnPlace`: a `#pragma pack`'s warning, what is checked once the unit is analyzed) | what it names | the place |
| Semantic | a `#pragma pack(push)` never popped (`ReportOrder::AtMainFileEnd`) | the `push` | the end of the main file |
| Semantic | labels and jumps checked once the unit is analyzed: Clang's unused and undefined labels and jumps into a protected scope (`Reached`), GCC's undefined label and jump into a variable length array's scope (`ReadAt` its closing brace, or the later of the `goto` and its label) | what it names | as the report point says |
| Semantic | Clang's failed `_Static_assert` (`Reached`) | the condition | once the token after its `;` was read |
| Semantic | reports after the unit: a tentative definition never completed, unused and undefined internal objects and functions, GCC's middle end (`ReportOrder::UnitEnd`; Clang's `ReportOrder::SiteAtUnitEnd`, which keeps their places among its own) | — | after everything |
| Any | no place | — | with the phase's diagnostic before it |

## Merging

Each diagnostic is either *independent* or *ordered*. It is independent
when it has a report point of its own: the lexer's, made for a whole file
when it is opened, at its place; one with a later report point (`Reached`,
`FunctionEnd`, `ReadAt`, `SiteAtUnitEnd`, `UnitEnd`, `AtMainFileEnd`);
and one reported at its own place though its phase found it before or after
reading that place (`AtOwnPlace`: a `#pragma pack` read before analysis
starts, what analysis checks once the unit is analyzed). Every other
diagnostic is ordered: its phase queued it in the order it read the unit.

The rule (`DiagnosticReporter::merge_phases`):

1. An independent diagnostic is merged at its report point, no earlier
   than its own place, and nowhere else.
2. Walking each phase's ordered diagnostics in the order it queued them
   (independent ones are skipped), runs of those that have a place are
   ordered by place, and each ordered diagnostic is merged no earlier than
   the ordered ones walked before it: a running maximum over their places,
   and over the ends of what they are about (a preprocessing diagnostic's
   output position, a semantic one's construct).
3. The merged list is sorted by merge position; at one position an earlier
   phase comes first, then the phase's order (Clang's reports after the
   unit by their places).

So where a diagnostic is merged depends only on itself and on the ordered
diagnostics its phase queued before it. An early stop leaves out only what
a phase would have queued after the stop, in reading order; what analysis
queues once the unit is analyzed is independent. Nothing a kept diagnostic
depends on is left out, so each kept diagnostic is merged where it is in
the unlimited run. What is left out lies after the stop in the unit, and
the ordered diagnostics walked before the stop are merged no later than the
stop (their running maximum is over places before it), so the errors that
reached the stop sort before everything left out. The limited output is
then the unlimited output cut at the limit.

Two diagnostics a directive queued keep their order: the missing `>` of
`#include <a.h` comes before the failed search. A diagnostic reported later
than its phase's others does not delay what follows it, so the deprecation
Clang reports inside a function still precedes a directive after the
function, before which Clang reports the function's unused variable.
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

Before the preprocessor has handed any token on, nothing the parser or
analysis reports can come before its errors, so it stops at the stopping
error itself, and ends the parser's input there: the parser loses nothing,
and its report of an empty unit sorts last. Thirty `#error` lines before a
large valid unit then cost what lexing it costs. Once a token is handed
on, cutting the tokens would leave the construct being read open, and
recovery from that would change what analysis reports before the cut (an
undeclared name in a function, then `#error` lines in it). So the
preprocessor reads on, the parser and analysis see the whole unit and
report what they would, and only the preprocessor's own later diagnostics
are left out: it queues no more, and drops what it queued by other paths
before parsing (`Context::drop_diagnostics_past_error_limit`). By the rule
above each one left out comes after the kept errors at twice the stopping
error's distinct places, and so after the stopping error; a file it opens
later lies after them too. `error_limit_corpus` checks that the limited
output is the unlimited output cut at the limit, for 360 units whose
stopping error falls in each phase in turn inside open functions and
initializers, and for 240 units of the review's generator (labels, jumps
into a variable length array's scope, `#pragma pack`, `_Pragma`, headers
with lexer batches, `#line`, directives in macro arguments, open functions
and initializers, fatal tails, declarators without prototypes and
definitions without earlier ones) under both identities, at limits of 1 and
5 errors and `-Wfatal-errors`.

## Provenance

A preprocessing diagnostic's output position is recorded with the stretch
it was read in (`ErrorReading` in `context/diagnostics.rs`), keyed by its
range in the preprocessor's arena and moved with the range to the retained
arena when the arena is compacted, as the stretch always was. It is
recorded before each phase-6 token is retained, so it names the token
before the diagnostic. Clean compilations record nothing.

## Known differences

Which diagnostics bcc gives at all, rather than in which order, is
measured by `scripts/diagnostic_parity.py`;
`docs/research/diagnostic-parity-2026-12-18.md` lists what differs.

- Clang leaves out a scope's unused-variable warnings when an error was
  reported before it left the scope, including a preprocessor error it read
  after the closing brace; bcc counts only semantic errors in the scope
  (`tests/fixtures/diagnostics/phase_order.known`).
- The place bcc prints is unchanged: a `##` paste error is still printed at
  the `##` in the macro's definition, though it is ordered at its use.
- GCC reports a computed `goto *` a macro writes under `-pedantic` at the
  macro's definition; bcc reports it at the use (Lua's `vmdispatch`).
- GCC 14 says nothing of a `#pragma pack(push)` never popped, of which
  bcc's GCC identity warns; Clang's warning names `[-Wpragma-pack]`, which
  bcc's does not.
- A semantic diagnostic is merged once the last token of its ranges, or
  of the value it converts, was read. One whose ranges do not cover its
  construct otherwise comes before what the preprocessor reported later in
  the construct.
- A malformed `#include <a.h` reports the missing `>` and then searches for
  the header, as GCC does; Clang searches no further.
- Clang keeps `-Wuninitialized` in a function when a later function has an
  error (`hasUncompilableErrorOccurred` asks what was read by the function's
  end); bcc left it out after any error in the unit until 18 December 2026,
  and now asks the same question.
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
