Research date: 2026-12-16.

The three differential sweeps before this one
([13 December](gcc-identity-optimizer-sweep-2026-12-13.md),
[14 December](differential-sweep-2026-12-14.md),
[15 December](differential-sweep-2026-12-15.md)) fed bcc about 75,000
*valid* programs. This sweep feeds it *invalid* and borderline input, against
the contract that malformed input yields diagnostics and a non-zero exit,
never a panic, an internal error, an abort, a hang or unbounded memory.

**Result.** 200,000 mutated inputs (1,594,707 compiler runs over eleven
modes and both identities) and the 17,982 `gcc.dg` sources as they are
found **26 distinct defects**, every one present on `main`: 21 panics,
internal errors, endless loops or wrong output (among them a valid GNU
paste rejected and an invalid WebAssembly module emitted), and 5 quadratic
or unbounded costs; the diagnostic-quality sample found one more, a
message split by a raw new-line, and the pull request's review a 27th, a
quadratic cost of the same kind as the 24th. All are fixed or refused by name, each with a regression test; the
pull request's checks are listed at the end. What remains (no error limit,
quadratic costs GCC and Clang share, the interpreter's memory per byte) is
recorded under "Not bcc's, or left".

## The generator

`scripts/malformed_input_sweep.py` (unit tests in
`scripts/test_malformed_input_sweep.py`) makes one input per seed,
deterministically from the seed and the corpus:

| Family | Share | What it does |
| --- | --- | --- |
| token | 34% | one to three of: delete one to eight tokens, duplicate a run, swap two tokens, replace a token with one of another class (keywords, punctuators, malformed numbers, strings and characters with bad escapes or prefixes, UCN and non-ASCII identifiers, stray bytes), insert a keyword (every C, C23, GNU and MSVC keyword and `__has_*` query), a punctuator (digraphs, `::`, `[[`), an attribute (98 GNU spellings with wrong argument kinds and counts: `hardbool`, `alloc_size`, `access`, `cleanup`, `musttail`, `nothrow`, `deprecated`, `vector_size`, `mode`, `format`, `counted_by`, `target`, ...; 23 standard ones) or a pragma (79: every `STDC` pragma with good and bad switches and directions, `FENV_ROUND` with bad directions, `pack`, `GCC diagnostic`/`poison`/`push_options`, `clang attribute`, MSVC pragmas; as a directive or `_Pragma` anywhere), unbalance a bracket |
| pp | 16% | malformed directives with garbage operands (every directive, `#if` expressions that divide by zero or overflow, `__has_*` with garbage, `#embed` parameters), ill-formed and recursive macros (bad parameter lists, `#`/`##` misuse, `__VA_OPT__` nesting, self-referential chains, a 4,096-fold expansion), `#include`/`#include_next`/`#embed` of the file itself or of nothing, `__has_*` queries with garbage, `_Pragma` with malformed strings, pragmas inside expressions and declarations, stray conditional directives, bad `#line` numbers |
| targeted | 22% | a program per recent feature with the wrong shape: attribute arguments on every kind of entity; `enum E : T` with 31 wrong `T` and placements; conflicting tag redefinitions; `break`/`continue` naming non-loops, C2y `if`/`switch` declarations; a call of a random registered builtin (1,317 names read from `src/builtins/index.rs`) with 25 argument shapes; `_BitInt` widths 0, negative, huge, non-constant; variably modified types in 28 forbidden positions; `FENV_ROUND`/`FENV_ACCESS` with bad directions and places; cleanup functions of the wrong type; malformed `__asm__` templates, constraints, clobbers and labels; initializers of the wrong shape for 20 kinds of object; `_Generic` with duplicate and incompatible associations; static assertions on non-constants; `musttail`, `__builtin_call_with_static_chain` and `__builtin_has_attribute` misuse. A third get a token mutation on top |
| byte | 8% | invalid UTF-8 (alone or in a string, comment or identifier), NULs, a 10,000- to 200,000-unit line, a lone backslash, trigraphs, UCNs (incomplete, surrogate, out of range, `\N{...}`), carriage returns, a byte-order mark |
| splice | 6% | the head of one corpus file joined at a random token to the tail of another |
| truncate | 6% | a file cut inside a string, character, comment, number, identifier or directive |
| nesting | 4% | 27 constructs (parentheses, braces, initializer braces, pointers, declarators, arrays, function and pointer-to-function declarators, unary and cast chains, conditionals, assignments, binary chains, comma, `if`, `while`, structures, `_Generic`, statement expressions, `#if`, `#if` parentheses, macro calls, attributes, `typeof`, compound literals) nested to just below, at and above a `--max-nesting-depth` of 8, 64 or 200, or to 2^18 ± 1 under the default, sometimes unbalanced |
| driver | 4% | a corpus file under `--gcc-mode`, `--clang-mode`, `--clang-cl-mode` or `--tcc-mode` with one to four malformed or conflicting options (129 GCC/Clang spellings, 49 `cl` ones), sometimes through a response file that is malformed, missing or names itself |

The corpus (20,109 files) is the repository's `.c` and `.h` fixtures and
benchmark programs (1,027), the generated programs of
`gcc_identity_differential.py` (300 of each of its shape sets r1, r2 and
r3), `tail_call_differential.py` and `unwind_differential.py` (100 each),
and GCC 15.2's `gcc.dg` testsuite sources (17,982), drawn half, a third and
a sixth of the time whatever their numbers.

Each input runs under both identities in a language mode the seed picks
(`-std=c89` to `c2y`, `gnu89` to `gnu2y`): `-E`, `--tokens` and the default
semantic run always, `-fsyntax-only` for every fourth seed, and when the
semantic run accepts the input, `--emit=ir` with and without `--opt=bcc`,
`--emit=llvm`, the native back end's assembly and direct object, WebAssembly
text, and `--interpret` with a 200,000-step limit. A personality case runs
its semantic run and `-E` once. A run is a finding when it ends by a signal,
prints a panic, "internal error", a verifier failure or an LLVM error, takes
more than 10 s, or holds more than the cap resident (600 MB for the first
15,000 seeds, 1 GB after). bcc reserves its arenas and stack as address
space, so no rlimit bounds it (an address-space limit stops it at start-up):
a watchdog thread polls `/proc/PID/statm` every 25 ms and kills a run past
the cap, and the whole sweep runs in a `systemd-run` scope capped at 1.5 or
2.5 GB without swap. Findings are deduplicated by panic location (for a
panic in the standard library, by bcc's first frame in the backtrace), the
internal error's text without numbers, or the kind and mode; the `reduce`
subcommand minimises an input by delta debugging over lines, tokens and
bytes while it keeps its key.

## Runs

**200,000 mutated inputs**, seeds 1 to 200,000, by the family of
their last mutation: token 81,084, pp 32,022, targeted 30,818, byte 15,956, splice 12,246, truncate 11,984, nesting 7,969, driver 7,921. The semantic run accepted 22,084
under the Clang identity and 25,795 under GCC's, which then ran
through every lowering mode and back end. A personality case runs under
the Clang column only, which is why the columns differ in `-E`.

| Mode | Clang identity | GCC identity |
| --- | --- | --- |
| `-E` | 199,808 | 191,890 |
| `--tokens` | 191,887 | 191,890 |
| semantic run | 200,000 | 192,079 |
| `-fsyntax-only` | 48,032 | 48,028 |
| `--emit=ir` | 21,504 | 25,795 |
| `--emit=ir --opt=bcc` | 21,504 | 25,795 |
| `--emit=llvm` | 21,504 | 25,795 |
| native assembly | 21,504 | 25,795 |
| native direct object | 21,504 | 25,795 |
| WebAssembly text | 21,504 | 25,795 |
| `--interpret` | 21,504 | 25,795 |
| **all modes** | | **1,594,707** |

The binary: `main`'s development profile (`382cfe9c9`) for seeds 1 to
15,000, then opt-level-1 builds of this branch (`c11f12de5` for 15,001 to
35,000, `5e39d3699` after), so the later runs no longer met the bugs fixed
by then. Raw counts: 151 panicking runs,
144 with an internal error, 403 timeouts and
251 over the cap, deduplicated below. Every input whose run panicked or
reported an internal error (283 runs) was rerun on the final binary
(`27fb69e30`): all end with diagnostics or compile. Seeds 1 to 1,197 also
ran once before the memory watchdog existed; that run is not counted.

**GCC's `gcc.dg` testsuite as it is** (17,982 sources, both identities,
`-std=gnu17`: `-E`, the semantic run, and `--emit=ir --opt=bcc`, native
assembly and `--interpret` for the accepted), first on `main`'s binary:
17,982 runs of a file (in two parts whose orders differed, so
721 files ran twice and 721 not at all, all covered by the rerun below); accepted 12,611 (Clang) and
13,097 (GCC); 149,052 runs. Findings 1, 5 to 9, 19 and 25 came
from it. Rerun on this branch (`ad69eb2ff`):
17,982 files, 149,154 runs; what remained was `debug/debug-4.c` (fixed after, finding 25) and the interpreter's memory on five
`graphite/scop-*` and `torture/pr54894.c` programs (left, below).

## Findings

Each finding below is one root cause, with its minimised input, the input
the sweep met it on, what went wrong, the commit that introduced the code it
was in (and the pull request that merged it, where `git log -S` finds it),
and what this branch does. "Pre-existing" means `main` at `382cfe9c9`
fails the same way; every finding was. "Later error" says whether an
independent error after the minimised input in the same file
(`void later_fn(void) { later_undeclared = 1; }`) is still reported on this
branch, under both identities and in the finding's mode.

### Panics, internal errors and invalid output

| # | Minimised input | Found in | Cause | Introduced | Status | Later error |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `char g(char *p) { return p[-__PTRDIFF_MAX__ - 1]; }` (native back end) | `gcc.dg/Warray-bounds-22.c`, `pr82596.c`, `pr94121.c` as they are | the selector's displacement bound took `i64::abs` of `i64::MIN` | `f2bc3e9fc` (#78) | fixed (`25dce0984`): unsigned magnitudes | yes |
| 2 | `size_t f(char *p) { return __builtin_object_size (p, 0); }` on `wasm32` | the first round's generated programs, WebAssembly arm | object sizes were computed and returned in 64 bits where `size_t` is 32: a verifier failure | `57d05f041` (#72) | fixed (`4cf5c7c37`) | yes |
| 3 | `#include "x.h" -` at the end of a file without a new-line | `#include __FILE__-` (pp mutation) | reading the directive's tail popped the includer's frame, and pushing the header's unwrapped an empty stack; the first repair let a self-including file recurse forever, since the stack never deepened | `b432cc438` (#8) | fixed (`ec3b77438`, `7b54d5de6`): the tail is discarded in place and the nesting limit still counts | n/a: the directive must end the file; an error in the header it includes is reported |
| 4 | `#embed "f"` at the end of a file without a new-line | `#embed __FILE__` (pp mutation) | the same frame pop through `#embed` | `2ee16058e` (#33) | fixed (`23de76c89`) | n/a: the directive must end the file; errors before it and its own are reported |
| 5 | `void fun(int a[({ void h(void) {} 10; })]) {}` | `gcc.dg/noncompile/pr30552-4.c` as it is | a nested definition in a definition's parameter took the function number its enclosing definition had reserved; analysis asserted | `dd390429d` (#72) | refused by name (`fd7746ae8`); GCC accepts it, so analysing it is left | yes |
| 6 | `int foo(_BitInt(236) n, struct { char a[n]; } o)`, `char a[n]` with a wide `n` | `gcc.dg/debug/dwarf2/pr114015.c` | a VLA bound held in memory (a `_BitInt` over 128 bits) was read as a register value: internal error | `033f98084` (#72) | fixed (`758df8db2`): the low limb | yes |
| 7 | `_BitInt(129) *x; _Decimal64 *y; x[0] = y[0];` | `gcc.dg/bitint-10.c`, `dfp/bitint-4.c` | no lowering for wide `_BitInt` ↔ decimal: internal error | `06bbbd123` (#493) | refused by name (`2735f205d`); calling libgcc's `__bid_*bitint*` routines is left | yes |
| 8 | `struct foo { int k; int p[][n]; }; sizeof (struct foo)` | `gcc.dg/ubsan/flex-array-counted-by-bounds-2.c` | a flexible member of variably modified element type had no size formula, so the record had none: internal error | `b0e2e9067` (#254) | fixed (`6b31839c0`): it occupies no bytes; GCC prints 4 and 424 for the test's shapes, as bcc now does | yes |
| 9 | `void *alloca (); ... alloca ()` | `gcc.dg/Walloca-16.c` | a call of an unprototyped `alloca` with other than one argument was expanded in place without its operand: internal error | `58b3d278c` (#355) | fixed (`bd5bfb5fa`): the function is called, as GCC does; GCC's warning and Clang's error for the count are left | yes |
| 10 | `int main(void) { char a[] = {}; f(a); }` on `wasm32` | targeted initializer program, WebAssembly arm | a frame of only empty slots declared no frame pointer, which the slot's address reads: an invalid module and a panic in the text writer | `4e64d40da` (#168) | fixed (`b207ea5a4`) | yes |
| 11 | `int f(_Static_assert);` | token mutation of a generated program | after a parameter, a token that starts declarations restarted the parameter loop without reading anything: an unbounded loop keeping an empty parameter per turn, until memory ran out | `64afafcaf` (#119) | fixed (`60cf618c6`, `34dec7788`) | yes |
| 12 | `int f(a [[x]] b);`, `f(f()[[` | attribute and token mutations | parameter-list recovery stopped on the token it was called for, and the list reported it again forever | `61d1556d3` (#119) | fixed (`34dec7788`): recovery consumes the stray token; an attribute specifier there is read whole and reported once (`9c9bb89c6`) | yes |
| 13 | `__auto_type(a,p` (GCC's rules) | keyword insertion | a declarator past GCC's first fault was analysed as a valid inference and its missing initializer unwrapped | `8038f046b` (#203) | fixed (`3a390de4f`) | yes |
| 14 | `main;` | token duplication in a diagnostics fixture | Clang's rules for `main` asked the severity of a diagnostic at the empty source of absent specifiers | `31ae69a76` (#281) | fixed (`512403103`): the name, as Clang reports | yes |
| 15 | `__attribute__((deprecated)) int s; ... <80> return s;` (GCC's rules) | invalid UTF-8 mutation | GCC's line-start location subtracted bytes from a column that counts characters (the byte is held as three) | `2988ec6fc` (#362) | fixed (`c47084963`) | yes |
| 16 | `_BitInt((_BitInt(1000))1) a;` | token duplication in `stdbit.c` | Clang's width reading masked by `128 - bits` of the width's type, negative for a type wider than 128 | `b85a2eb02` (#174) | fixed (`beb58c225`) | yes |
| 17 | `__attribute__((vector_size(1LL << 40))) int g;` | targeted attribute program | a 1 TiB vector was accepted and lowering had no layout: internal error | `d8ea5f4cc` (#33) | fixed (`69e475516`): refused past Clang's and GCC's lane limits; an 8 GiB vector Clang accepts, aligned past the IR's 2^31, is refused by name (`a5adc8494`) | yes |
| 18 | `#line 4294967295` then `#include "h.h"`, under `-E` | `#line` mutation | the line after the include overflowed computing the return marker | `59763ffa4` (#292) | fixed (`04198adc4`) | yes |
| 19 | `#define A(x,...) x##,##__VA_ARGS__` / `A(1)` | `gcc.dg/cpp/pr30805.c` (a `dg-do preprocess` test GCC passes) | the elided GNU comma left no placemarker, so `x ##` pasted with the next token of the file: a valid input rejected, `x` printed instead of `1` | `2ee16058e` (#33) | fixed (`ad69eb2ff`, `c6dae89e8`): a placemarker only where `##` stands before the comma, so every other comma paste keeps `main`'s spacing (exact `-E` tests against GCC and Clang); `x ## , ## __VA_ARGS__ ## y`, where GCC and Clang both report pastes, still differs | yes |
| 25 | `static int bar (int); void foo (void) { int e; { int baz (void) { return bar (e); } } }` (GCC's rules) | `gcc.dg/debug/debug-4.c` | a nested function is lowered with the body around it, called or not, but reachability counted its references only when it was referenced: the static function it named was omitted, and lowering stopped with an internal error | `4cb220d3b` (#486) | fixed (`40e5274e0`): each nested function is reached from the function around it | yes |
| 26 | `void f(void) { 1 ? a(b : c); }` | a splice of two programs (seed 145,066; minimised `n{?a(b:`) | an identifier before `:` in a call's argument is taken for a label and left unread, while the call saw an operand starter after a missing comma and parsed another argument at the same token: an endless loop keeping an argument per turn until memory ran out | `8f688cc85` (#4) | fixed (`27fb69e30`) | yes |

### Resource blow-ups

| # | Minimised input | Measured before | Cause | Introduced | Status | Later error |
| --- | --- | --- | --- | --- | --- | --- |
| 20 | `int a[] = { 1 1 1 ... };` and `f(1 1 1 ...)`, from one bad macro argument expanding to a million elements | 1,048,576 errors, 1.7 GB, 29 s | a list without separators reported each element again | the list productions | fixed (`122ad0745`): one error per run, later elements kept | yes |
| 21 | a 250 KB line with an error on every token | 1,906 errors, 485 MB of error output, over 60 s | every diagnostic quoted the whole line | `1b8c6f3bf` (#72) | fixed (`68dc95a02`, `c60d6c2cb`): lines over 4,096 bytes are not quoted, and a diagnostic with nothing else to quote prints its place alone, as in Clang | yes |
| 22 | `int p(void)(void)...` (and with `[1]` alternating) | 4,096 levels: 1 GiB, 10.6 s; 2^18 levels past any cap | each level reported a function returning a function again, quoting the line | `f08b0342c` (#33) | fixed (`415eb54c7`, `f5ab7debe`): one error per declarator, as Clang; resource test | yes |
| 23 | `{ ... { #pragma STDC FENV_ACCESS ON ... } }`, or `#pragma pack` in nested parentheses | 8,000 levels: 1.3 GB; a self-including program: 2.5 GB | a pragma's place was kept between the output tokens' provenance, which split every enclosing construct's source range, so each copied its pieces: quadratic | `9d019dc80` (#72, `pack`), `f6e4e6212` (#523, `FENV_*`) | fixed (`5e39d3699`): kept in the retained arena; resource test | yes |
| 24 | `y = ((((...(x) 1);` (also `a[` and `({` nests) | 8,000 levels: 660 MB | a stray operand skipped in recovery was left out of the enclosing group's source, which then had to be copied, and each level copied it again | `61d1556d3` (#119) | fixed (`b23080f1b`): a recovered construct's source is every token it read; resource test | yes |
| 27 | `x = (1 ? (b : (1 ? (b : ... c))));`, and with a call around each level (`g(1 ? a(b : ...`) | the pull request's review, from finding 26's shape | 1,000 levels: 114 MB; 2,000: 336 MB; 4,000: 1.2 GB (2.6 GB with the calls) | recovery ended the second operand at `(b`, so the conditional's operands were no longer one range; merging them copied the third operand, which held the copy each conditional nested in it had made | `96e2b9c9b` (#119) | fixed (`e6f9e03ab`): a recovered conditional's source is its condition's and every token read since the `?`; 16,000 levels take 320 MiB; resource test | yes |

### Not bcc's, or left

| Input | Behaviour | Assessment |
| --- | --- | --- |
| `#define F(x) (x)` nested 2^18 deep (`nesting:macro-default`) | quadratic time and memory in argument pre-expansion: 4,000 levels 2.5 s and 1.1 GB | GCC (1.6 s, 0.9 GB) and Clang (8.1 s, 0.5 GB) are quadratic too: C's argument pre-expansion copies each level's expansion; left |
| `int p[1][1]...` 2^18 deep (`nesting:array-default`) | quadratic in analysis: 32,768 dimensions 2.1 s | GCC (4.9 s) and Clang (14.2 s) are slower and quadratic too; left |
| A file that includes itself twice (`#include __FILE__` and `#include_next __FILE__`), and include chains whose every error carries the chain | exponential or quadratic in the errors | GCC stops at its first fatal missing include and Clang at 20 errors (`-ferror-limit`); bcc has no error limit and treats a missing include as an error that continues. The statement-level cascade (`x = 1 2 3 4;`, one error per token, as in Clang) is linear but unbounded for the same reason. An error limit is left |
| `--interpret` of a program with 384 MB of globals (`gcc.dg/torture/pr54894.c`, no `main`) | 4.7 GB | the interpreter keeps an 8-byte cell per byte and loads the globals before it looks for `main`; a memory budget for the interpreter is left |
| `char a[] = { [0 ... 1000000000] = 1 };` | over the 1 GB cap in lowering | 10^8 elements take bcc 2.7 s and 312 MB; GCC and Clang each take more than 60 s; input amplification |
| A 400 KB line in a macro body invoked 21 times, under `--tokens` | over the cap | 4 million output tokens, each printed with its place; amplification |
| `gcc.dg/binary-constants-1.c`, `pr59992.c` as they are, and some 10 s timeouts in the first chunks | over 10 s | linear (checked at 1, 2, 4 and 8 times the size); the development profile on a loaded machine |
| `#define E(fmt, ...) f(fmt , ## __VA_ARGS__)` with the variable arguments absent: `E(a)` | `f(a )`, and `"f(a )"` stringified, as on `main`; GCC and Clang print `f(a)` | a spacing difference `main` already had, pinned by a test so that changing it is deliberate; left |
| `void fun(int a[({10;})]) {}` at file scope | accepted | GCC and Clang reject a statement expression outside a function; an accept-invalid, left |

## Diagnostic quality

A sample of 2,000 inputs (every 50th seed to 100,000), run through the
semantic run under both identities with the final binary
(`scripts/malformed_input_sweep.py`'s `diagnostic_quality`, column-aware):

| Check | Clang identity | GCC identity |
| --- | --- | --- |
| rejected inputs checked | 1,737 | 1,701 |
| an error without a location | 1 | 2 |
| an error placed past the input's end | 9 | 9 |
| the same message twice at the same place | 48 | 42 |
| more than 50 errors | 52 | 43 |

The errors without a location were a paste message split over two lines by
a raw new-line operand, now escaped (`d74bf14a2`), and the misbehaviour
behind it (finding 19). Those "past the end" are inputs whose carriage
returns the checker does not count as line ends; their lines are right.
The "same place" pairs are distinct tokens of one macro body, all reported
at the invocation, where the parser reports one error per stray token and
Clang reports the first and skips: a recovery difference left as an
observation, as are the cascades, which an error limit would bound (above).
Earlier in the sweep, `#if` with no condition was seen reported at the
following `#endif`, which COVERAGE.md's review criteria ask to avoid; left.

## Checks

On the merged head (`fd8ec8784`, with `main` at `5e5fbaf39`):
`cargo +nightly fmt --check`; `cargo clippy --all-targets -- -D warnings`
and with `--features benchmarking-internals`; `cargo test --features
benchmarking-internals --test allocation_count` (34 passed); `cargo test
--all-targets --no-fail-fast`: 4,679 passed and the four host-toolchain
failures expected on this machine
(`coff_direct_objects_link_with_both_bundled_windows_linkers`,
`default_windows_native_fallback_reports_shared_failures_plainly`,
`every_target_definition_equals_live_clang_minus_documented_exclusions`,
`every_mode_and_target_claims_the_gnu_and_clang_identity_clang_claims`);
the Python script tests CI runs (`scripts/agentbus/tests` and
`test_codegraph_mcp.py`) and this sweep's own (21), which CI does not run;
the WebAssembly explorer's build and both clippy runs and
`web/pipeline/generate.sh --check`; the site crate's tests (one build job:
197 passed). The explorer smoke crate's `--release` build was not run
(this machine's rules forbid release builds).

`-E` of every `gcc.dg/cpp` source, every `gcc.dg` source that pastes or
takes variable arguments, and every test `.c` (2,486 files, 4,348 runs
`main` accepts, both identities) is byte-identical to `main`'s after the
placemarker repair.

CI's workflows run only those two sets of Python tests. The other
`scripts/test_*.py` are run by hand: `test_compare_coff_objects.py`,
`test_compare_optimizers.py`, `test_conformance_common.py`,
`test_crash_dialogs.py`, `test_gcc_identity_differential.py`,
`test_libc_header_survey.py`, `test_malformed_input_sweep.py`,
`test_mini_m4.py`, `test_random_program_conformance.py`,
`test_reduce_conformance.py`, `test_rounding_differential.py`,
`test_run_gcc_dg_execute.py`, `test_run_gcc_torture_execute.py`,
`test_run_gcc_torture.py`, `test_run_program_corpus.py` and
`test_unwind_differential.py`. This branch adds no workflow step for them.

Byte identity with `main`'s binary (`382cfe9c9`): the diagnostics goldens
under each fixture's own options and again with `--compiler-identity=gcc`
(1,464 runs): 1,450 identical, and the 14 that differ are the runs of the
eight new fixtures, which crash or report otherwise on `main`; the program
fixtures' `--emit=ir`, with and without `--opt=bcc`, under both identities
(708 runs): all identical. `scripts/gcc_identity_differential.py` on round
one's seeds 1 to 1,000 with this branch's binary: no finding (1,000
programs under the GCC identity and 543 under Clang's on bcc's eight arms,
529 against GCC 13.3).

## What the generator does not cover

- No `-ferror-limit`: inputs that cascade, or recurse through a file that
  includes itself twice, are bounded by GCC and Clang only through their
  limits and fatal errors. The sweep's timeouts and memory findings are
  dominated by such inputs and by deep nesting of constructs all three
  compilers handle quadratically.
- Mutations are lexical: few inputs are valid programs with unusual shapes,
  so lowering and the back ends saw 11 to 13% of inputs (those accepted),
  mostly the generated programs with small edits. The generator does not
  construct valid programs that stress lowering (the differential sweeps
  do).
- Byte mutations are applied to the bytes of a whole file, not to encodings
  in strings; UTF-16/32 source, `#embed` of binary data in odd places and
  `-finput-charset` are not exercised.
- The driver family covers four personalities and their option spellings
  with one input each time; option combinations with the back ends
  (`-o`, linking, `-shared`) are not run, nor `cl` or `zig cc`.
- No multi-file inputs: headers other than the file itself, include paths,
  system headers with errors, PCH, response files beyond the driver family.
- The semantic run alone decides whether the back ends run, so a back-end
  crash on an input the front end rejects is not reachable by design.
- Timeouts are 10 s on the development profile (first 15,000 seeds) and
  the opt-level-1 build after; a super-linear cost that stays under 10 s
  at the sizes the generator makes is missed.
