# The `-Wconversion` family against Clang 23 and GCC 14 (2026-12-25)

What bcc's identities warn about implicit conversions that may change a
value, compared with the compiler each imitates, before and after the
branch `agent/wconversion` (from `main` at `64e7b2bf3`). The bar for each
group: bcc's warnings equal the reference's by line, column, group and
text, no warning the reference does not give, on the probe corpus and on
real code, and every missed one counted here.

## Method

`scripts/conversion_probes.py generate` writes a corpus that crosses the
arithmetic types (`_Bool`, the `char` kinds, each integer width and sign,
`__int128`, two enumerations, `float`, `double`, `long double`, `_Float16`,
and in C23 a fixed-type enumeration and two `_BitInt`s) in each conversion
context (assignment, initialization, prototyped and unprototyped calls,
`return`, compound assignment, the conditional operator, comparison, the
usual arithmetic conversions, subscripts, shift counts, `case` values,
initializer lists, bit-field stores) with operands of each shape (a
variable, constants in and out of range, masks, shifts, truth values,
narrow arithmetic, casts), one probe a line, in GNU17 and C23: eight files,
49,860 lines. `check` compiles it with bcc (`--clang-mode
--target=x86_64-unknown-linux-gnu -fsyntax-only`, `--gcc-mode -S`) and the
reference (Clang 23.1.5 at `target/llvm`, GCC 14.2 `-S`, `LC_ALL=C`) under
one option set, and compares the family's warnings (groups matching
`conversion|sign-compare|shorten|overflow|int-in-bool|enum|literal-range|bitfield|bool`)
by (file, line, column, group): "agree" both give it, "missed" only the
reference, "extra" only bcc, "text" both with different words. 21 Clang and
11 GCC option sets ran: each family flag alone, `-Wall -Wextra`,
`-Wconversion`, `-Weverything`, `-Wconversion -Wno-sign-conversion`, and
for GCC `-Wconversion -Warith-conversion`.

## Probe corpus

Extra is 0 for every group, option set and identity after the change
(before: 20 GCC `-Woverflow` columns). Texts all agree after the change.

### Clang identity, `-Wconversion` (the default set's groups are the same rows)

| group | Clang | before: agree / missed / extra / text | after: agree / missed / extra / text |
| --- | ---: | --- | --- |
| `-Wbitfield-constant-conversion` (default) | 294 | 0 / 294 / 0 / 0 | 294 / 0 / 0 / 0 |
| `-Wconstant-conversion` (default) | 696 | 568 / 128 / 0 / 0 | 696 / 0 / 0 / 0 |
| `-Wenum-compare` (default) | 22 | 0 / 22 / 0 / 0 | 22 / 0 / 0 / 0 |
| `-Wimplicit-enum-enum-cast` (default) | 74 | 0 / 74 / 0 / 0 | 74 / 0 / 0 / 0 |
| `-Wimplicit-const-int-float-conversion` (default) | 192 | 192 / 0 / 0 / 0 | 192 / 0 / 0 / 0 |
| `-Wliteral-conversion` (default) | 463 | 463 / 0 / 0 / 463 | 463 / 0 / 0 / 0 |
| `-Wliteral-range` (default) | 2 | 0 / 2 / 0 / 0 | 0 / 2 / 0 / 0 |
| `-Wshift-count-overflow` (default) | 46 | 46 / 0 / 0 / 0 | 46 / 0 / 0 / 0 |
| `-Wsign-conversion` | 2972 | 0 / 2972 / 0 / 0 | 2972 / 0 / 0 / 0 |
| `-Wimplicit-int-conversion` | 2413 | 0 / 2413 / 0 / 0 | 2413 / 0 / 0 / 0 |
| `-Wimplicit-int-conversion-on-negation` | 254 | 0 / 254 / 0 / 0 | 254 / 0 / 0 / 0 |
| `-Wshorten-64-to-32` | 440 | 0 / 440 / 0 / 0 | 440 / 0 / 0 / 0 |
| `-Wfloat-conversion` | 2506 | 0 / 2506 / 0 / 0 | 2506 / 0 / 0 / 0 |
| `-Wimplicit-float-conversion` | 146 | 0 / 146 / 0 / 0 | 146 / 0 / 0 / 0 |
| `-Wimplicit-int-float-conversion` | 1425 | 0 / 1425 / 0 / 0 | 1425 / 0 / 0 / 0 |
| `-Wenum-float-conversion` | 337 | 0 / 337 / 0 / 0 | 337 / 0 / 0 / 0 |
| `-Wenum-enum-conversion` | 24 | 0 / 24 / 0 / 0 | 24 / 0 / 0 / 0 |
| `-Wenum-compare-conditional` | 8 | 0 / 8 / 0 / 0 | 8 / 0 / 0 / 0 |
| `-Wstring-conversion` | 6 | 0 / 6 / 0 / 0 | 6 / 0 / 0 / 0 |
| `-Wbitfield-enum-conversion` | 6 | 0 / 6 / 0 / 0 | 0 / 6 / 0 / 0 |

`-Wsign-compare` (under `-Wextra`) agreed before and after: 361 of 361.
Under `-Weverything` the family's groups are the rows above; the other
misses there are outside the family (`-Wimplicit-int-enum-cast` 1,889,
`-Wassign-enum` 465, `-Wshift-sign-overflow` 260, `-Wshift-bool` 86,
`-Wms-bitfield-padding` 16, `-Wint-in-bool-context` 2, `-Wpadded-bitfield` 2).

Missed and recorded: `-Wbitfield-enum-conversion` (6, an enumeration stored
in a bit-field too narrow for its values, not modeled) and `-Wliteral-range`
(2, a floating literal out of `_Float16`'s range).

### GCC identity

| option set: group | GCC | before: agree / missed / extra / text | after: agree / missed / extra / text |
| --- | ---: | --- | --- |
| default: `-Woverflow` | 1022 | 516 / 506 / 20 / 0 | 536 / 486 / 0 / 0 |
| default: `-Wshift-count-overflow` | 46 | 46 / 0 / 0 / 0 | 46 / 0 / 0 / 0 |
| `-Wall -Wextra`: `-Wsign-compare` | 521 | 511 / 10 / 0 / 22 | 511 / 10 / 0 / 0 |
| `-Wall -Wextra`: `-Wint-in-bool-context` | 221 | 0 / 221 / 0 / 0 | 0 / 221 / 0 / 0 |
| `-Wall -Wextra`: `-Wenum-conversion` | 84 | 0 / 84 / 0 / 0 | 0 / 84 / 0 / 0 |
| `-Wall -Wextra`: `-Wbool-compare` | 38 | 0 / 38 / 0 / 0 | 0 / 38 / 0 / 0 |
| `-Wall -Wextra`: `-Wenum-compare` | 22 | 0 / 22 / 0 / 0 | 0 / 22 / 0 / 0 |
| `-Wconversion`: `-Wconversion` | 5958 | 0 / 5958 / 0 / 0 | 0 / 5958 / 0 / 0 |
| `-Wconversion`: `-Wsign-conversion` | 2961 | 0 / 2961 / 0 / 0 | 0 / 2961 / 0 / 0 |
| `-Wconversion`: `-Wfloat-conversion` | 2541 | 0 / 2541 / 0 / 0 | 0 / 2541 / 0 / 0 |
| `-Warith-conversion` (with `-Wconversion`) | 1298 | 0 / 1298 / 0 / 0 | 0 / 1298 / 0 / 0 |

The 20 extra `-Woverflow` warnings before were columns: GCC reports a
constant `(1 << 31)` passed or returned at its operator, not its start.
The 22 `-Wsign-compare` texts were the conditional operator's: GCC names the
unsigned operand's own type (`enum E`), not its promoted one.

GCC's own `-Wconversion` family (`-Wconversion`, `-Wsign-conversion`,
`-Wfloat-conversion`, `-Warith-conversion`) is not implemented: GCC decides
on its folded, shortened trees (`unsafe_conversion_p`, `conversion_warning`
per operand), which a partial port would make fire where GCC is silent.
The flags are accepted and warn nothing. Still missed under GCC's default
and `-Wall -Wextra` sets: `-Woverflow` for floating constants, bit-fields,
enumerations and `_BitInt` (486), `-Wint-in-bool-context`, `-Wenum-conversion`,
`-Wbool-compare` and `-Wenum-compare`.

## Real code

The eight projects of the 24 December sweep (zlib 1.3.1, Lua 5.4.7, cJSON
1.7.18, LZ4 1.10.0, bzip2 1.0.8, libyaml 0.2.5, BearSSL 0.6, SQLite 3.47.2;
355 units) with `-Wconversion -Wsign-conversion` (Clang also
`-Wshorten-64-to-32`), through `scripts/diagnostic_parity.py run`, which
keys a diagnostic by file, line, severity and group. Then with `-Werror`
added, the units whose exit status differs.

| project | Clang: common / bcc-only / Clang-only | `-Werror` verdicts differing, main → branch | GCC: common / bcc-only / GCC-only | `-Werror` verdicts differing |
| --- | --- | --- | --- | --- |
| zlib | 28 / 0 / 0 | 2 → 0 | 0 / 0 / 34 | 4 |
| Lua | 234 / 0 / 2 | 26 → 0 | 0 / 0 / 262 | 26 |
| cJSON | 0 / 0 / 0 | 0 → 0 | 0 / 0 / 0 | 0 |
| LZ4 | 0 / 0 / 0 | 0 → 0 | 0 / 0 / 2 | 1 |
| bzip2 | 285 / 0 / 0 | 8 → 0 | 0 / 0 / 278 | 9 |
| libyaml | 94 / 0 / 0 | 7 → 0 | 0 / 0 / 95 | 7 |
| BearSSL | 1382 / 0 / 0 | 276 → 0 | 0 / 0 / 1686 | 276 |
| SQLite | 1400 / 0 / 0 | 1 → 0 | 0 / 0 / 1589 | 1 |

bcc-only is 0 for both identities; under the GCC identity every differing
verdict is a unit GCC fails and bcc passes. On `main` the Clang identity
gave none of these warnings. Of the 3,423 common Clang warnings, 3,200 have
different words, all from typedef sugar: Clang writes `'uint16_t' (aka
'unsigned short')`, and bcc's types keep no typedef, so it writes `'unsigned
short'` (as its `-Wsign-compare` already did). The 2 Lua misses convert from
an enumeration without a tag that only a typedef names (`typedef enum {...}
TMS`): Clang spells it by the typedef, bcc has no spelling for it and stays
silent.

Two Clang-identity false positives found on this corpus were fixed before
the numbers above: `clang_range` treated an operand already of the
operation's type as converted (Clang's tree has no cast there), losing the
non-negativity of `1 << n` (bzip2, Lua), and ranged a constant before its
conversion where Clang evaluates the converted constant (`ftab[i] &
~(1 << 21)`); and a returned value's or an initializer's conversion took its
own place as the context, where Clang takes the `return` keyword or the
declarator, so a system macro inside the value hid the warning.

## Default flags and generated code

- Default-flag diagnostics, both identities, on the first 500 GCC torture
  execute programs and every repository fixture: the GCC identity is
  unchanged; the Clang identity changes in 33 files, all toward Clang (767
  lines checked against Clang 23): its default-on `-Wbitfield-constant-conversion`
  and `-Wsingle-bit-bitfield-constant-conversion`, and `-Wliteral-conversion`
  in Clang's words (`changes value from 1.5 to 1`), which bcc's own format
  now writes too (`sema-float-integer-clang`).
- Generated code: the first 300 torture execute programs under both
  identities as LLVM IR at `-O0` and `-O2` and as native assembly at `-O0`
  and `-O2`: 2,400 outputs byte for byte equal to `main`'s.

## Cost

SQLite's amalgamation (`sqlite3.c`, 260,493 lines) under `--clang-mode
-fsyntax-only`, seven interleaved runs of each configuration, the `dev`
build (unoptimized; the guidance forbids `--release` here), on a shared
host (load 4-5): user plus system time, minimum and mean, and peak resident
memory.

| configuration | main | branch |
| --- | --- | --- |
| every warning off (`-w`): the walk is off | 6.39 s / 7.15 s, 357-370 MB | 5.58 s / 6.99 s, 358-361 MB |
| default flags | 5.47 s / 6.88 s, 358-361 MB | 6.68 s / 7.71 s, 371-376 MB |
| `-Wconversion -Wsign-conversion -Wshorten-64-to-32` | (warns nothing) | 7.26 s / 8.05 s, 372-375 MB |

With the family off the branch costs nothing measurable: the walk queues no
expression. Clang's `-Wconstant-conversion`, `-Wbitfield-constant-conversion`,
`-Wimplicit-enum-enum-cast` and `-Wenum-compare` are on by default, so the
Clang identity walks by default: about 1.2 s (18%) more processor time and
13 MB on this unit, 1.8 s with the family on. The GCC identity never walks.
An earlier version kept each walk's work list in the scratch arena, which
the analysis does not reset (17 MB here); the list is now reused.

## Tests

- `tests/fixtures/conversion`: the corpus's small profile (12,600 lines)
  with `expected.clang` and `expected.gcc` (each compiler's warnings under
  each recorded option set; `missed` marks the 2 Clang and 669 GCC warnings
  bcc does not give), checked by `tests/integration/conversion_matrix.rs`;
  CI's `conversion_probes.py record --check --require-clang` keeps the
  corpus equal to the generator and the Clang record equal to the pinned
  Clang.
- `tests/fixtures/diagnostics/sema-conversion-*`: one golden file per group
  and identity under its flag alone, picked from the corpus by
  `conversion_probes.py fixtures`, which keeps only probes whose warnings
  equal the reference's; and `sema-conversion-controls-*` (`-Wno-`,
  `-Werror=`, `#pragma ... diagnostic` regions, a system header's macro in
  a `return`, an initializer and an assignment) and
  `sema-conversion-string-clang`.

## Found on the way

`case (1 << 31):` and `case INT_MAX + 1:` under an ISO `-std` reached
lowering without a dispatch block (`internal error: lowering is missing a
semantic fact`, on `main` too): `RequireConstant` took the folded value, and
`case_value` kept it only in GNU modes. GCC and Clang take it in every mode,
with at most a pedantic or overflow warning; bcc does too since the review
round (`tests/integration/case_labels.rs`).

## Review round (2026-12-25)

An independent review generated a second corpus (random expression trees
aimed at range reasoning, 81,314 lines: x86-64 Linux, x86-64 Windows (MSVC)
and wasm32, GNU17 and C23, nine option sets) and compiled 2,757 real units
(musl, zlib-ng, libsodium, mbedtls, redis, zstd, libuv, libdeflate, BLAKE3,
xxHash, the GCC torture suite). It found a panic (a 128-bit float-to-integer
bound), false positives in default-on groups (the all-bits bit-field idiom,
a file-scope initializer's dead `?:` arm, constants whose value does not
change), `_Atomic` targets, `long double` read as x87 on every target, and
super-quadratic time in nested assignments (115 s for 4,000 levels at
default flags). The generator is now `scripts/conversion_random.py`
(`conversion_probes.py generate --random FILES`). After the fixes, by the
review's measure (a warning bcc gives that neither Clang 23 nor `main`
gives, keyed by line, column and group, the family's groups only):

| option set | review's head | now | of which the same line and group at another column |
| --- | ---: | ---: | ---: |
| default flags | 25 | 5 | 5 |
| `-Wall -Wextra` | 25 | 5 | 5 |
| `-Wsign-compare` | 25 | 5 | 5 |
| `-Wshorten-64-to-32` | 58 | 11 | 5 |
| `-Wimplicit-int-conversion` | 215 | 30 | 7 |
| `-Wfloat-conversion` | 236 | 28 | 11 |
| `-Wsign-conversion` | 103 | 66 | 50 |
| `-Wconversion`, `-Weverything` | 558 | 129 | 63 |

The column cases are one limitation bcc's provenance documents
(`source_vectors.rs`, `file_vector`): a macro expanded inside another
macro's argument, as `SYS_ID(LLONG_MAX)`, is placed at the outer
invocation, where Clang follows the argument to the inner macro's name.
Arguments are prescanned and replayed from copied provenance, so the fix
belongs to the preprocessor and moves every diagnostic's place; it is not
made here. The other cases under `-Wconversion` (66) are evaluator
differences of single expressions: floating arithmetic bcc's evaluator does
not fold (`(g, 0.1) + 1.0` it now folds; a `long double` operation on a
binary128 target it does not), a `__builtin_ffs` operand's conversion
(missed), and conditional operands of mixed signedness under casts. The
crossed corpus of this record still gives no warning Clang does not, in any
of its 21 option sets, with the same misses as above.

Real code (2,706 units compiled by all three, 64 with errors left out):
under default flags and `-Wall -Wextra` no warning bcc gives is new against
`main` and Clang (9 pre-existing `-Wall -Wextra` ones: `-Wimplicit-int` and
one `-Wmissing-braces` in the torture suite); under `-Wconversion
-Wsign-conversion` none is new but the 18 macro-argument columns above (9 in
the family), and no unit fails under `-Werror` where Clang passes. 10,704
generated statements with 128-bit and `_BitInt` operands up to 200 bits,
under three option sets, never panic.

Generated code stays byte for byte `main`'s (`6cd8d7b36`, with #571): the
300 torture programs, both identities, LLVM IR at `-O0` and `-O2` and native
assembly at `-O0` and `-O2`, 2,400 outputs.

Cost, the same dev build, the Clang identity, `-fsyntax-only`, the least
user plus system time of nine interleaved runs against `main` (the host was
shared; `-w`, where the walk does nothing, shows the noise):

| unit | `-w` main / branch | default main / branch | `-Wconversion` main / branch |
| --- | --- | --- | --- |
| `sqlite3.c` | 4.21 / 4.66 s | 4.41 / 4.82 s, +10 MB | 4.32 / 4.43 s |
| redis `module.c` | 0.72 / 0.70 s | 0.70 / 0.73 s | 0.69 / 0.74 s |
| zstd `zstd_compress.c` | 0.70 / 0.68 s | 0.66 / 0.71 s | 0.68 / 0.71 s |

With only the default groups on, a conversion is examined only when its
operand is an integer constant or it joins two enumerations, and each
expression's range and value are computed once per full expression
(`tests/integration/compile_resources.rs`,
`implicit_conversion_walks_stay_linear`). The noise on this host (the
`-w` row moves by 10%) does not let these runs show whether the default
cost is within 3%; no instruction counter is available here.

## Second review round (2026-12-26)

The second review asked for no warning bcc gives where Clang gives none,
by construction: a warning only where bcc has established what Clang
establishes. The walk now treats an operand whose value Clang's evaluator
may find and bcc's does not as unknown (`value_unknown`: `may_fold`, the
evaluator's reach, without a value), and a range computed from one as
unknown (`ConversionState::unknown`, memoized with the range); every check
takes unknown for silence. On the way, the rule reached the checks made as
an expression is analyzed, which `main` had too, and four Clang rules were
modeled where they were small:

- Clang ranges a conditional by the arm a folded condition takes, folding
  a binary128 condition too, and a compound `&=` by its operands in the
  operation's type (`TryGetExprRange`); an `_Atomic` target takes no check
  of a conditional's arms; a constant comparison operand that a macro's
  argument wrote is in range quietly (`IsEnumConstOrFromMacro`, which bcc
  had for a replacement list alone).
- Nothing is reported converted to an atomic type, in an operand Clang
  never evaluates (`sizeof`, `typeof`, a `_Generic` controlling operand), in
  a `_Generic` association (Clang walks the selected one, which bcc does not
  know as it analyzes), or for a constant a bit-field store truncates
  (`AnalyzeAssignment` skips the stored value's conversion).
- `-Wimplicit-const-int-float-conversion` takes an enumeration source no
  more, nor a value folded through an undefined operation (a floating value
  out of an integer's range, a shift past the width), which Clang's
  `getIntegerConstantExpr` refuses; a floating constant's fit is evaluated
  ignoring side effects.
- On wasm32 `sizeof` folded as a 64-bit value (`-(sizeof(int))` was
  18446744073709551612); it is `size_t`'s 32 bits now.

Found on the way, not fixed here: on wasm32 a `_Static_assert` still folds
`sizeof` at 64 bits (`_Static_assert(-(sizeof(int)) == 4294967292ul, "")`
fails, on `main` too), through a path other than the expression's value.

Binary128 arithmetic stays unknown where semantic analysis did not fold it:
the evaluator has no binary128 operations, and the walk stays silent there.

The review's generator (81,314 lines, three targets, GNU17 and C23, nine
option sets), keyed by line, column and group, the family's groups only,
lines either compiler refuses left out. bcc-only is a warning on a line, or
of a group, Clang does not give; column-only is Clang's line and group at
another column; missed is one Clang gives on a line and group bcc does not:

| option set | target | agree | bcc-only | column-only | missed |
| --- | --- | ---: | ---: | ---: | ---: |
| default | x86 | 2715 | 0 | 187 | 853 |
| default | win | 1046 | 0 | 68 | 350 |
| default | wasm | 1048 | 0 | 81 | 313 |
| wallextra | x86 | 2907 | 0 | 187 | 1065 |
| wallextra | win | 1110 | 0 | 68 | 427 |
| wallextra | wasm | 1124 | 0 | 81 | 394 |
| signcmp | x86 | 2907 | 0 | 187 | 875 |
| signcmp | win | 1110 | 0 | 68 | 354 |
| signcmp | wasm | 1124 | 0 | 81 | 323 |
| shorten | x86 | 3831 | 0 | 187 | 870 |
| shorten | win | 1364 | 0 | 68 | 360 |
| shorten | wasm | 1311 | 0 | 81 | 319 |
| implint | x86 | 7133 | 0 | 187 | 961 |
| implint | win | 2813 | 0 | 69 | 393 |
| implint | wasm | 2623 | 0 | 81 | 359 |
| floatconv | x86 | 9271 | 0 | 189 | 937 |
| floatconv | win | 3574 | 0 | 68 | 383 |
| floatconv | wasm | 3668 | 0 | 82 | 339 |
| signconv | x86 | 8247 | 0 | 213 | 990 |
| signconv | win | 3234 | 0 | 74 | 397 |
| signconv | wasm | 3476 | 0 | 88 | 374 |
| conv | x86 | 22324 | 0 | 217 | 1271 |
| conv | win | 8468 | 0 | 76 | 487 |
| conv | wasm | 8474 | 0 | 90 | 471 |
| every | x86 | 22515 | 0 | 217 | 1484 |
| every | win | 8532 | 0 | 76 | 564 |
| every | wasm | 8550 | 0 | 90 | 552 |

bcc-only is 0 in every cell, for warnings new against `main` and for those
`main` already gave (197 under each option set before: constant and literal
conversions in `sizeof` and `_Generic` operands and into `_Atomic`
objects, bit-field stores). Of the column-only, 331 per option set are
`main`'s (literal conversions placed at the operator, a macro's argument);
the branch adds 5 under default flags, `-Wall -Wextra`, `-Wsign-compare`
and `-Wshorten-64-to-32`, 6 under `-Wimplicit-int-conversion`, 8 under
`-Wfloat-conversion`, 44 under `-Wsign-conversion` and 52 under
`-Wconversion` and `-Weverything`. The five under default flags are all
the macro-argument limitation: a `<limits.h>` constant in a system macro's
argument (`SYS_ID(INT_MIN)`, `SYS_ID(LLONG_MAX)`, `({ ... = LONG_MIN; })`
in `SYS_ID`), which Clang places at the inner macro's name. The crossed
corpus gives no `extra` warning in any of its 32 option sets (Clang
`-Wconversion`: 12,272 agree, 8 missed). 10,704 generated statements under
three option sets never panic.

Real code (the same 2,706 units, 64 with errors left out): default flags: no warning of the family
bcc gives that Clang does not (9 column-only, none of the family);
`-Wall -Wextra`: none of the family (9 pre-existing on `main`, 8
`-Wimplicit-int` and one `-Wmissing-braces`, whose unit is the one
`-Werror` verdict that differs); `-Wconversion -Wsign-conversion`: none
(17 column-only, 8 of the family), and no unit fails under `-Werror` where
Clang passes. Generated code stays byte for byte that of the merge base
`eed2b0eba`: 300 torture programs, both identities, LLVM IR at `-O0` and
`-O2` and native assembly at `-O0` and `-O2`, 2,400 outputs.

The committed record now holds a slice of the generator's corpus: one file
of 2,300 lines per language mode and target (13,800 lines), compared by
line and group (the compilers spell `typeof` and typedef types differently,
and some warnings sit at another column of the line), with the lines the
reference refuses recorded as errors. `record --check` keeps it equal to
the pinned Clang, and `conversion_matrix.rs` holds bcc to it: no `extra`
line. The `__builtin_ffs` operand of the review's `s8` probe
(`take_ull(__builtin_ffs((g_i, -9223372036854775807L - 1)))`) is now a
missed warning: the operand's value is unknown to bcc's evaluator.

Cost. `-w` and `-Wno-everything` leave the walk off before any range or
value is computed:
`src/translation_phases/semantic_analysis/tests/conversion_walk.rs` counts, in test builds only,
the roots walked, the conversions examined and the ranges computed
(`review_steps`, as #569 counts its select test), and asserts all three
zero under `-w`, `-Wno-everything`, `-w -Wconversion` and the GCC identity,
and linear in the statements under default flags and `-Wconversion`. No
instruction counter is available on this host (no `valgrind`;
`perf_event_paranoid` is 4), so the times are the least user CPU time of 15
interleaved runs of the merge base `eed2b0eba` (with #569, #570 and #571)
and the head, both the same `dev` build, `--clang-mode -fsyntax-only`. The
host is shared and was not idle: the load average was 1.85 at the start
and rose to 18 during the runs (5.4 at the end).

| unit | flags | base min / median user s | head min / median user s | head vs base (min) | peak RSS base / head |
| --- | --- | --- | --- | ---: | --- |
| sqlite3.c | -w | 4.28 / 7.43 | 4.12 / 7.73 | -3.7% | 355 / 357 MB |
| sqlite3.c | default | 4.39 / 7.01 | 4.82 / 7.76 | +9.8% | 357 / 366 MB |
| sqlite3.c | -Wconversion | 4.41 / 7.07 | 4.63 / 8.16 | +5.0% | 358 / 369 MB |
| zstd_compress.c | -w | 0.98 / 1.29 | 1.00 / 1.32 | +2.0% | 94 / 95 MB |
| zstd_compress.c | default | 0.96 / 1.31 | 1.10 / 1.34 | +14.6% | 94 / 97 MB |
| zstd_compress.c | -Wconversion | 0.89 / 1.31 | 0.85 / 1.41 | -4.5% | 94 / 97 MB |
| redis-module.c | -w | 0.77 / 1.31 | 0.78 / 1.30 | +1.3% | 95 / 97 MB |
| redis-module.c | default | 0.98 / 1.34 | 0.91 / 1.35 | -7.1% | 95 / 97 MB |
| redis-module.c | -Wconversion | 1.04 / 1.23 | 1.09 / 1.44 | +4.8% | 95 / 97 MB |

The `-w` rows, where the head does no extra work, move by up to 4%, and the
default rows move from -7% to +15% across units, so these runs cannot show
whether default flags cost less than 3%; earlier, default flags cost more
than `-Wconversion` because each operand went to the evaluator, which they
no longer do. What the walk still does under default flags, per full
expression: one step per node (parentheses stripped, the operand's type
compared with its converted type) and, per implicit conversion between
types that differ, the string-to-bool and two-enumeration tests and a
memoized `may_fold` (one lookup per subexpression per full expression);
only an operand that may fold is evaluated (memoized), since every
default-on check needs a constant integer operand or two enumerations.

## Third review round (2026-12-26)

The third review found a panic, three warnings lost against `main`, one
warning only bcc gave, and a default-flags cost above 1%. Each is fixed:

- A `_BitInt` or `__int128` bit-field wider than 64 bits overflowed the
  width arithmetic of a constant's change (`sign_extended`, `low_bits`,
  now total over every width); the generators and the committed corpus
  store in such bit-fields too.
- Clang's `CheckICE` is structural: arithmetic that overflows and a shift
  by an oversized count stay integer constant expressions with the value
  its evaluator folds. bcc folds the value but clears the mark, so
  `clang_ice` takes such a fold for one: `-Wimplicit-const-int-float-conversion`
  after a signed overflow is back, and `u <= (-1 >> 64)` is quiet, as
  Clang's tautology check finds it.
- A floating literal in the association a `_Generic` selects reports its
  `-Wliteral-conversion` once the selection is known, and an assignment of
  the generic selection looks through it to that association, as Clang's
  `IgnoreParens` does.
- A `_BitInt` constant converted to a floating type is no
  `-Wimplicit-const-int-float-conversion` (Clang's check takes builtin
  integer types only).
- A shift whose count is a builtin query bcc folds and Clang's evaluator
  does not (`__builtin_ctz`, `__builtin_constant_p`) is ranged as unknown,
  and a compound assignment to a bit-field likewise.
- `may_fold` follows Clang's C evaluator: a parameter never folds, a
  `const` object only with a constant initializer; `-Wsign-compare` with a
  `const` operand is back.
- The evaluator negates a floating value it computed (`-(NAN / 2.0)` made
  a `size_t` is `-Wfloat-overflow-conversion`), as it already added,
  subtracted, multiplied and divided one.

The review's findings n7, n3b, n11c, n10b, n2 and n15 now give what Clang
gives. n12 (`-Wsign-compare` against `-(__builtin_ffs(~0))`, which `main`
gives too), n13 and n13b (`-Winteger-overflow` in a `sizeof` product on
wasm32 and an `8LL * LLONG_MAX` condition) remain: Clang takes a builtin
call it can evaluate for an integer constant expression (`CheckEvalInICE`),
which `clang_ice` does not model yet.

Under default flags the walk queues a full expression only when a
conversion semantic analysis recorded in it may draw a default group's
warning (`has_candidate_conversion`: an enumeration, a constant that does
not fit an integer target, a bit-field store), and reads the converted
operand's facts from the expressions recorded last before asking the
lookup by address. Each function's end looks through its own queued roots
only (file-scope roots wait apart for the unit's end; before, every
function's end filtered all of them). A macro's name is read from its
definition's line found by scanning back, not from the file's line table,
which the `true`/`false` test of `IsEnumConstOrFromMacro` built for the
whole of `sqlite3.c`; the table itself is built with the byte scan now.
`conversion_walk.rs` counts a nested chain of narrowing stores, whose
ranges only the memo keeps linear: 55 ranges per statement with it, 159
without, against a bound of 64.

Reports keep reading order under `-ferror-limit`: each root's warnings are
ordered as read at its last token (`ReportOrder::ReadAt`), and the review's
order probe prints Clang's first 20 errors, under default flags and under
`-Wconversion`, and all of them without a limit. One order differs from
Clang's: Clang prints a literal conversion inside a statement expression in
a `_Generic` association after the function's later warnings.

### Fresh seeds

The review's generator with five new seeds (`gen.py` 1301, 2402, 3503,
4604, 5705) and its new-shape generator (`gen2.py` 6806, 7907), 106,531
lines, each under ten option sets (default, `-Wconversion`,
`-Wsign-conversion`, `-Wshorten-64-to-32`, `-Wfloat-conversion`,
`-Wimplicit-int-conversion`, `-Wsign-compare`, `-Wall -Wextra`,
`-Weverything`, `-funsigned-char -Wconversion`), GNU17 and C23, x86-64
Linux, x86-64 Windows and wasm32, by line and group, the family's groups:

| corpus | Clang's warnings | agree | bcc-only | column-only | missed |
| --- | ---: | ---: | ---: | ---: | ---: |
| s1301 | 40,392 | 38,800 | 0 | 781 | 3,499 |
| s2402 | 40,753 | 38,949 | 0 | 718 | 3,722 |
| s3503 | 40,239 | 38,747 | 0 | 791 | 3,529 |
| s4604 | 39,888 | 37,935 | 0 | 767 | 3,684 |
| s5705 | 40,587 | 38,832 | 0 | 772 | 3,714 |
| n6806 | 44,293 | 48,398 | 0 | 300 | 988 |
| n7907 | 43,554 | 47,464 | 0 | 233 | 842 |

(agree counts each option set's line; Clang's column counts distinct
lines.) Against `main` under default flags and `-Wall -Wextra`, one
warning is lost: s4604 on wasm32, GNU17, line 239, where `main`'s
`-Wliteral-conversion` was itself a false positive at another column (a
system macro's literal in a `sizeof`) and Clang's own, on a `?:`
condition, neither gives. Outside the family, bcc-only warnings appear only
under option sets `main` was not run with, in equal numbers under each, and
under default flags and `-Wall -Wextra` all are `main`'s. The committed
gate now holds a second file of each language mode and target from the
generator (`p01`) and one of the new-shape generator per language mode on
Windows and wasm32 (`s00`, `scripts/conversion_shapes.py`), 52,059 Clang
lines: no `extra` line, 3,169 missed.

### Real code, fuzzing, generated code

The 2,706 units (64 with errors left out): under default flags and
`-Wall -Wextra`, nothing `main` and Clang both give is lost, and no warning
of the family is bcc's alone; under `-Wconversion -Wsign-conversion`, 94 of
the family's warnings are missed (85 `-Wsign-conversion`, 60 of them
one line of a Redis header, a `ConnectionState` value made `int`, in 60 units, 7
`-Wshorten-64-to-32`, 2 `-Wfloat-conversion` of complex values), none is
bcc's alone, and 18 sit at another column. The review's fuzzer (seed 4242,
400 files, 20,000 statements, 3,305 of them bit-field stores including
`_BitInt` and `__int128` ones) under four option sets, two language modes
and two targets, 6,400 compilations: no panic. The crossed corpus's 32
option sets give no `extra` line, and generated code stays byte for byte
that of the merge base: 300 torture programs, both identities, LLVM IR and
native assembly at `-O0` and `-O2`, 2,400 outputs.

### Instructions

Instructions counted by Cachegrind (`--cache-sim=no`) on the review's
build of each (the `dev` profile with fat LTO, `target-cpu=x86-64-v3`,
`--features parser-study-small-regions`, a 1 GiB compilation stack),
`--clang-mode -fsyntax-only`, against the merge base `eed2b0eba`:

| unit | flags | merge base | branch | change |
| --- | --- | ---: | ---: | ---: |
| sqlite3.c | `-w` | 36,550,848,894 | 36,589,682,799 | +0.11% |
| sqlite3.c | default | 36,739,612,374 | 36,935,767,383 | +0.53% |
| sqlite3.c | `-Wconversion` | 36,740,338,301 | 39,478,573,990 | +7.45% |
| zstd_compress.c | `-w` | 6,786,244,703 | 6,793,761,657 | +0.11% |
| zstd_compress.c | default | 6,816,882,511 | 6,866,362,147 | +0.73% |
| zstd_compress.c | `-Wconversion` | 6,817,684,887 | 7,102,518,421 | +4.18% |
| Redis module.c | `-w` | 7,059,457,085 | 7,066,074,696 | +0.09% |
| Redis module.c | default | 7,075,410,829 | 7,093,107,694 | +0.25% |
| Redis module.c | `-Wconversion` | 7,076,147,483 | 7,300,358,208 | +3.17% |
| mbedtls ecp_curves.c | `-w` | 16,080,135,022 | 16,093,792,039 | +0.08% |
| mbedtls ecp_curves.c | default | 16,088,573,442 | 16,192,459,151 | +0.65% |
| mbedtls ecp_curves.c | `-Wconversion` | 16,089,308,457 | 16,653,272,939 | +3.51% |
| mbedtls ssl_tls.c | `-w` | 5,823,319,150 | 5,827,294,704 | +0.07% |
| mbedtls ssl_tls.c | default | 5,834,894,014 | 5,852,239,899 | +0.30% |
| mbedtls ssl_tls.c | `-Wconversion` | 5,835,629,028 | 5,981,258,125 | +2.50% |

Default flags stay within 1% on every unit and `-w` within 0.11%.
`-Wconversion` on `sqlite3.c` costs most: of its 2.7 billion more
instructions, the walk is 2.0 billion (5.4% of the merge base's count) and
the rest prints the 1,400 warnings Clang gives there too, which the
merge base does not give (0.8 billion, a quarter of it the file's line
table).

## Fourth review round (2026-12-27)

The fourth review found three blockers, each a rule bcc applied more
broadly than Clang does:

- `-Winteger-overflow` under an assignment. Clang's `CheckForIntOverflow`
  evaluates a finished full expression with the evaluator of its type, and
  every evaluator but the integer one gives up on an assignment before it
  evaluates either operand: no overflow is reported under `d = X`,
  `d += X`, `p = arr + X`, a complex or structure assignment, or an
  assignment to an `_Atomic` integer (its type is no integer type to the
  evaluator), at any depth, where an integer assignment (`i = X`, `b = X`,
  `en = X`) reports it. `sizeof(double) * LLONG_MAX` met the rule on wasm32
  once `sizeof` folded at `size_t`'s width; `8LL * LLONG_MAX` met it on
  every target, on `main` too, and both now follow it.
- A comma's right operand is checked as a whole (`CheckCommaOperand` calls
  `CheckImplicitConversion`, which does not split a `?:` into its arms), so
  `f = (g_s, g_i ? 1 : 16777217)` gives no
  `-Wimplicit-const-int-float-conversion`.
- `-Wsign-compare` against a constant whose evaluation is undefined
  (`__builtin_abs(INT_MIN) != g_ul`, `__builtin_clz(0) != cup`,
  `(INT_MIN >> 32) >= g_sz`). A check that needs a value to warn and one
  that needs a value to stay quiet now ask different questions:
  `value_unknown` (unknown is silence) and `known_value` (only an
  established value proves anything; unknown leaves the decision to the
  ranges, as a failed evaluation leaves it to Clang's `TryGetExprRange`).
  `-Wsign-compare` asks the second, and the rule that took two operands
  bcc might fold for quiet is gone. Auditing the other callers, every one
  asks whether a value or range lets it warn. Clang's
  `IsEnumConstOrFromMacro` looks past parentheses and exempts enumerators,
  not every named constant.

The should-fix items and what the new generators turned up:

- A member or element of a `const` aggregate may fold (`kst.m`,
  `karr[1]`), as Clang's evaluator reads them; a subscript through a
  pointer, `const` or not, reaches another object and does not.
- A shift count or divisor narrows a range only as an integer constant
  expression: one that reads an object, a `const` one included, or a
  quotient of a minimum over -1, does not.
- `clang_ice` takes a call of a builtin bcc folds (`CheckEvalInICE`) and
  looks into the association a `_Generic` selects; the tautology check
  reads the call's fold, and orders a constant against an operand narrower
  than 128 bits at any width (`unsigned _BitInt(200) f : 177` against -2).
- A non-negative bit-precise constant wider than 128 bits ranges by its
  active bits, not its signed type.
- `-Wimplicit-const-int-float-conversion` takes only an integer constant
  expression: not one reading a `const` object (a C23 `constexpr` one is
  one), a quotient of a minimum over -1, or a builtin call whose argument
  overflows.
- A `case` value's conversion has its context where the written value
  begins, so `case INT_MAX + 1` on an `unsigned` switch is quiet as a
  system macro's; bcc takes the predefined macros for a system header's, as
  Clang takes its `<built-in>` buffer.
- An integer constant expression reads a `u`, `U` or `u8` constant at its
  own type; it read `int`, so `U'a' * 65536 * 1024` overflowed in ISO
  modes and stopped the reachability walk for the rest of the unit
  (`main` too). `nullptr == nullptr` folds as a loop condition.
- `_Generic`, `const` aggregates, wide constants, `case` values and system
  macros now give what Clang gives on the review's reproducers r1, r1b,
  r8, r8b, r12, r13, r14, r15, r15b, r16, r17c; r2, r6, r19 and r20 are
  misses (r19 is `main`'s too), r9 the class below.

### Gate

The review's three generators with its nine seeds and two new seeds of
each (`gen.py` 8128 and 9973, `gen2.py` 2024 and 3141, `gen3.py` 404 and
505), ten option sets, GNU17 and C23, x86-64 Linux, x86-64 Windows and
wasm32, and the `gen3.py` corpora under `-std=c99`, `c11` and `c17`
(default, `-Wconversion`, `-Wall -Wextra`), the family's groups by line and
group:

| option set | Clang | agree | bcc-only | bcc-only, `main` too | column-only | missed | lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| default | 26,952 | 19,157 | 0 | 0 | 504 | 8,289 | 1 |
| `-Wall -Wextra` | 29,869 | 25,204 | 0 | 3 | 507 | 5,251 | 1 |
| `-Wsign-compare` | 25,045 | 21,199 | 0 | 3 | 489 | 4,321 | 1 |
| `-Wconversion` | 123,366 | 123,662 | 31 | 0 | 556 | 8,544 | 1 |
| `-Wsign-conversion` | 51,157 | 50,786 | 24 | 0 | 527 | 4,992 | 1 |
| `-Wimplicit-int-conversion` | 46,757 | 43,938 | 3 | 0 | 496 | 5,294 | 1 |
| `-Wfloat-conversion` | 45,575 | 42,802 | 3 | 0 | 491 | 4,483 | 1 |
| `-Wshorten-64-to-32` | 26,882 | 23,052 | 0 | 0 | 491 | 4,364 | 1 |
| `-Wconversion -Wsign-conversion -funsigned-char` | 107,100 | 108,102 | 29 | 0 | 543 | 6,782 | 1 |
| `-Weverything` | 110,737 | 112,427 | 31 | 3 | 538 | 6,667 | 1 |

Under default flags no family warning is bcc's alone. Under `-Wall -Wextra`
and `-Wsign-compare` three lines are bcc's alone, each `main`'s too:
`bf8.f == -9223372036854775808LL` on Windows (MSVC types the literal
differently, r9), `bf14.f < -401734...wb` (a negative constant wider than
128 bits, which no range here holds), and `_Generic(..., default:
((char)1e309L)) < g_ul` (an out-of-range floating cast in a selected
association). Against the merge base one line is lost:
t303 wasm32 GNU17 line 1186, where `main`'s `-Winteger-overflow` was its own
false positive at another column (an overflow in the selected `_Generic`
association) and Clang's, on the declaration in a statement expression in
the arm a constant condition does not take, neither gives. Under the
`-Wconversion` sets the bcc-only lines are those classes and declarations
Clang refuses on wasm32 (`_BitInt(200)`), whose uses the reviewer's
`artifact.py` marks:

| class | lines | option sets |
| --- | ---: | --- |
| declarations Clang refuses on wasm32 (`_BitInt(200)` objects and bit-fields) | 21 | `-Wconversion` family |
| a shift by a `const` aggregate member: Clang reports `-Wimplicit-int-conversion`, bcc `-Wsign-conversion` (r12) | 2 | `-Wsign-conversion`, `-Wconversion` |
| `-9223372036854775808LL` on Windows (r9) | 3 | `-Wimplicit-int-conversion`, `-Wconversion` |
| a negative constant wider than 128 bits stored in a bit-field | 1 | `-Wsign-conversion`, `-Wconversion` |

The committed gate adds a slice of `gen3.py` (`scripts/conversion_constants.py`,
seed 707) for each language mode on x86-64 Linux and Windows, compared as
the other generated files are, and every Clang record is now made without an
error limit (a file with many errors stopped each compiler at its own
twentieth): 57,886 Clang lines, 4,105 missed, and four `extra` lines, all
under `-Wconversion` and of the classes above (two negative 129-bit
literals stored in a bit-field, `-9223372036854775808LL` on Windows).

### Real code, fuzzing, instructions

The 2,706 real units (64 with errors left out): under default flags and
`-Wall -Wextra` nothing `main` and Clang both give is lost and no warning of
the family is bcc's alone; under `-Wconversion -Wsign-conversion` 94 of the
family's warnings are missed (85 `-Wsign-conversion`, 7
`-Wshorten-64-to-32`, 2 `-Wfloat-conversion`), none is bcc's alone, and 18
sit at another column. On the way a subscript through a `const` pointer
(`uint32_t *const x; ... x[0]`) briefly counted as a `const` object's
element and silenced 56 of libsodium's warnings; the gate's real code found
it. The fuzzer (seed 4242, 400 files, 20,000 statements) under four option
sets, two modes and two targets, 6,400 compilations: no panic and no
compilation over two minutes (a cast to `unsigned _BitInt(1048576)` had
made the width search of a wide constant quadratic). The crossed corpus's
32 option sets give no `extra` line, and generated code stays byte for byte
that of the merge base `e0aaa2c`: 300 torture programs, both identities,
LLVM IR and native assembly at `-O0` and `-O2`, 2,400 outputs.

Instructions (Cachegrind, the review's build setup, `--clang-mode -fsyntax-only`) against the merge base `e0aaa2c`:

| unit | flags | merge base | branch | change |
| --- | --- | ---: | ---: | ---: |
| sqlite3.c | `-w` | 36,551,180,900 | 36,590,197,075 | +0.11% |
| sqlite3.c | default | 36,739,944,829 | 36,936,337,319 | +0.53% |
| sqlite3.c | `-Wconversion` | 36,740,671,098 | 39,513,979,193 | +7.55% |
| zstd_compress.c | `-w` | 6,786,416,148 | 6,793,357,054 | +0.10% |
| zstd_compress.c | default | 6,817,055,586 | 6,866,645,891 | +0.73% |
| zstd_compress.c | `-Wconversion` | 6,817,858,145 | 7,106,992,706 | +4.24% |
| Redis module.c | `-w` | 7,059,856,299 | 7,065,814,655 | +0.08% |
| Redis module.c | default | 7,075,816,262 | 7,092,880,690 | +0.24% |
| Redis module.c | `-Wconversion` | 7,076,553,376 | 7,302,270,256 | +3.19% |
| mbedtls ecp_curves.c | `-w` | 16,079,798,896 | 16,093,615,100 | +0.09% |
| mbedtls ecp_curves.c | default | 16,088,237,794 | 16,192,282,268 | +0.65% |
| mbedtls ecp_curves.c | `-Wconversion` | 16,088,973,099 | 16,653,606,643 | +3.51% |
| mbedtls ssl_tls.c | `-w` | 5,823,372,802 | 5,827,196,158 | +0.07% |
| mbedtls ssl_tls.c | default | 5,834,948,330 | 5,852,342,638 | +0.30% |
| mbedtls ssl_tls.c | `-Wconversion` | 5,835,683,637 | 5,983,218,551 | +2.53% |

A guard this round added first asked every constant conversion whether a `__builtin_constant_p` reached it, `-w` included (+3% on `ecp_curves.c`); it now asks only of a value that would warn. CI's linearity test then found a deep chain of `+ * - / &` under `-Wconversion` growing 7 times for 4 times the input, on the previous head too: the range of each divisor and shift count asked `refused_constant` and, since this round, `reads_object` of its whole operand; both now come after the test for a value, and the chain grows 3.95 times in instructions (`main` 3.93).

## Fifth review round (2026-12-27)

The fourth review found four lines that broke the default and `-Wall -Wextra`
bar, all from one cause: bcc kept its own approximations of what Clang can
evaluate, scattered across the checks. They are replaced by one module,
`semantic_analysis/clang_constants.rs`, with an answer for each of the two ways
Clang asks: `clang_integer_constant` (`getIntegerConstantExpr`: `CheckICE`, and
`CheckEvalInICE` for builtin calls, `offsetof`, `__builtin_object_size` and a
`?:` on `__builtin_constant_p`) and `clang_folded` (`EvaluateAsRValue` outside a
constant context). Each answer is a value bcc established, a value Clang finds
that bcc cannot, or none. In a constant context Clang's evaluation fails on any
undefined operation (a signed overflow, an oversized shift); outside one it goes
on past those and fails only on a division by zero or a builtin that gives no
value (`__builtin_abs(INT_MIN)`, `__builtin_clz(0)`). A `?:` on
`__builtin_constant_p` is folded (`FoldConstant`) and so also goes on past
them. bcc now computes the value Clang's evaluator gives such an operation: a
wrapped overflow, the minimum for `INT_MIN / -1`, and a count clamped to the
width minus one for an oversized shift (`1 << 40` is `INT_MIN`).

`semantic_analysis/tests/clang_constants.rs` checks `clang_integer_constant`
against the pinned Clang on 253 rows. These are 19 builtin or operator forms
with each of ten kinds of argument (a literal, an enumerator, `const` local,
`static` and file-scope objects, a C23 `constexpr`, a parameter, a `volatile`
object and one with a side effect), plus 63 others: the undefined zero cases, the
object sizes, the floating classifiers, and operator forms. Clang's answers
(163 integer constant expressions, 27 that Clang folds only as an extension, 63
neither) are recorded by `scripts/clang_constant_table.py`, whose `--check`
re-records them. bcc gives every value and answers no row unknown.

The fourth review's reproducers now equal Clang 23.1.5:

| finding | shape | change |
| --- | --- | --- |
| s1 | `(__builtin_constant_p(g) ? g : -1) >= u` under `-Wall` | `CheckEvalInICE` of the `?:`; the tautology check takes `-1` |
| s2 | `u >> (__builtin_constant_p(g) ? g : 1)`, `case __builtin_constant_p(g):`, `u >> __builtin_object_size(&g, 0)` | constant-context value; a `case` value's range in a constant context; the object's size |
| s3 | `do {} while ((long double)1e20);` on wasm32 | the binary128 condition decides reachability |
| s4 | `v_f = __builtin_abs(k)`, `__builtin_bswap16(kc)` with `const` `k` | builtin calls read `const` objects in `CheckEvalInICE` |
| s5 | `_Generic(..., default: ({ char t = 1e40; t; }))` in a dead arm | `-Wliteral-conversion` waits for the selection, not reachability |
| s6 | `bf.u31 = 1.25L` on wasm32 | a binary128 constant's converted value ranges exactly |
| s7 | `static int f = (double)1e300;` | a static initializer's floating operand keeps its own value |

The same work closed other misses main has too:

- `-Wsign-compare` in a selected `_Generic` association;
- `-Wliteral-conversion` of a floating literal taken as a truth value (`while (1.5)`, `!1.5`, `256.0 ? a : b`; a `?:` condition even where it is not evaluated, as Clang checks it while building the conditional);
- the int-to-floating constant check in a dead arm inside a function, which Clang reports when an earlier error keeps it from asking its graph;
- the tautology check's macro test through a selection (`_Generic(x, default: (INT_MIN >> 32)) >= sz`).

The committed gate's record marks 1,574 Clang warnings bcc now gives as no longer
missed (4,105 down to 2,531, still 4 bcc-only) and one as missed: a dead arm's
warning in a wasm32 file where Clang stops asking its graph after an error bcc
does not give (`typeof` of a bit-field).

Gate (final code): the reviewers' seeds so far (gen.py 31337, 4711, 2718, 8128,
9973, 6151, 7369; gen2.py 1618, 5772, 1414, 2024, 3141, 1729, 8191; gen3.py 101,
202, 303, 404, 505, 606, 1234) plus three new ones each (gen.py 4242, 5353, 6464;
gen2.py 7575, 8686, 9797; gen3.py 1313, 2424, 3535). It ran ten option sets ×
gnu17/c23 × three targets, plus c99/c11/c17 slices of the gen3 corpora.

| option sets | bcc-only (not main's) | bcc-only, main's too | lost |
| --- | ---: | ---: | ---: |
| default, `-Wall -Wextra`, `-Wsign-compare` | 0 | 6 | 1 |
| `-Wconversion` sets | 11 real, all the previous head's too; 44 artifact | – | – |

The lost line (t303 wasm32 1186) is the one recorded before: main's false
positive at another column, where Clang's real warning (a statement expression's
overflow in an untaken arm) is missed by both. The six bcc-only lines main gives
too are the MSVC `-9223372036854775808LL`, the wide negative `wb` literals,
`(char)1e309L` in `_Generic`, and `(-k) << (...)` with a dead-arm overflow. The
eleven real `-Wconversion` lines are the recorded classes (the MSVC literal, wide
negative literals, a `const`-member shift, `(enum E)(-1u) - __builtin_constant_p(...)`).
The 44 artifacts name a declaration Clang rejects (mostly wasm32's
`_BitInt(200)`).

Soak: 20 new seeds per generator (gen.py 10001-10020, gen2.py 20001-20020,
gen3.py 30001-30020) at default and `-Wall -Wextra`, x86-64 gnu17 (gen3 also
wasm32). Bcc-only lines not main's: 0. Lost: 1 (t30015 825). There Clang warns
about the argument `0xffffffff` converted to `__builtin_bswap16`'s parameter,
which bcc does not check for a builtin (main misses it too); the line counts as
lost only because main gives a false positive at another column on it, which
bcc no longer does.

Real code (2,706 units): nothing lost and no family warning bcc-only, as before;
`-Wconversion -Wsign-conversion` misses 94 (85 sign, 7 shorten, 2 float). The
crossed corpus gives 0 extra in all 32 option sets. Generated code equals
main's for 2,400 of 2,400 outputs. Fuzz: the 400-file set (21,600 statements,
6,400 compilations) and the fourth review's 400-file set (seeds 5150 and 6260,
20,000 statements, 14,400 compilations) gave no panic and no timeout.

Instructions (Cachegrind, the fourth review's setup), merge base `fc63e36`
against this round's final code:

| unit | `-w` | default | `-Wconversion` |
| --- | ---: | ---: | ---: |
| sqlite3.c | +0.04% | +0.63% | +7.97% |
| zstd_compress.c | +0.06% | +0.83% | +4.35% |
| Redis module.c | +0.06% | +0.30% | +3.35% |
| mbedtls ecp_curves.c | +0.07% | +0.65% | +3.51% |
| mbedtls ssl_tls.c | +0.04% | +0.33% | +2.64% |

A first version ran the new constant checks under `-w` as well (+0.22% on
sqlite); they now return when no constant group may warn. The linearity test
(`implicit_conversion_walks_stay_linear`) caught a walk of each operand for `__builtin_constant_p` that the new
evaluation asked even of operands without a value; it now asks only of a value
bcc folded.

## Sixth review round (2026-12-28)

The fifth review found seven shapes where bcc's answer for
`__builtin_constant_p` or a builtin's value differed from Clang's evaluator.
`clang_constants.rs` now measures Clang's whole rule for the query and keeps
its three answers apart: in a constant context (an array bound, a `case`, a
`?:` that `CheckEvalInICE` folds) the query is 1 exactly when its operand
folds; outside one, Clang's folding answers 1 when the operand folds (a nested
query only once the inner one is answered), 0 at once when the operand has a
side effect (an assignment, `++`, a `volatile` read, a call of a function not
declared `const`), and otherwise leaves the query unanswered, so the check
falls back to the operand's type range. A read through a `const` pointer to an
initialized object folds only in the warnings' evaluation, as in Clang; bcc's
own semantic value stays 0 there so that no static initializer changes meaning.
`scripts/clang_constant_table.py` records the answers for 32 operands in 3
forms (96 rows) beside the 349 constant-context rows, and CI's
`--check` step prints both counts.

| finding | shape | now |
| --- | --- | --- |
| f1 | `bf.b3 = __builtin_constant_p(__builtin_abs(INT_MIN)) ? ... : 40` | equals Clang (Clang's `-Winteger-overflow` on line 8 is missed by main too) |
| f2 | `-Wsign-compare` for a query of `g = 1`, `g++`, a `volatile` | equals Clang |
| f3 | a lost `-Wsign-compare` through `__builtin_constant_p(*kp)` | given; one `-Winteger-overflow` main misses too |
| f4 | `-Wconversion` on `static char c = __builtin_isnan(...)`, `__builtin_object_size(&a[k], 0)`, a query of `*fcp` | equals Clang but for the `__size_t` sugar |
| f5 | `__typeof__` of a bit-field | an error in every mode (C23 §6.7.3.6p3); Clang's column is the parenthesis |
| f6 | a binary128 truth value in `\|\|`, `&&`, `!`, `?:`, `_Bool` on wasm32 | equals Clang |
| f7 | lost `-Wconstant-conversion` for `__builtin_constant_p(vo) + 400` | equals Clang |

A `_Generic` with an association that fails to parse (a nested selection with
no match, a statement expression at file scope) now reports nothing of its
other associations, as Clang's invalid selection does. After the `typeof`
error, three more differences showed in the gate and are fixed: a comma's
left operand that begins in a macro expansion gives no `-Wunused-value` (Clang
locates a conditional where it begins); an oversized shift count or a
negative shift of a value from an out-of-range floating conversion is not
reported (Clang's evaluation of it fails); and a zero divisor from an overflow
or an oversized shift gives no `-Wdivision-by-zero` (main reported
`x / (256 >> 64)` too).

Gate (final code merged with main `2b26d03`, after #575 and #574, against
that main): the fifth review's 146-row A list is exact on 130 rows, the same
rows as the reviewer's. Its B table (`genB.py`, five configurations of x86-64
gnu17/c23 and wasm32 c23) gives no line bcc adds that Clang and main lack and
none lost; 184 bcc-only `-Wconversion` lines remain on lines where Clang
reports an error (a `case` label Clang does not take as constant), against the
reviewer's 224. Error verdicts: none new or gone; 50,639 differ from Clang as
main's do (see below). The C corpora and soak, every earlier reviewer and own
seed and the 60-seed soak give no line bcc adds at default and `-Wall
-Wextra`. They count 136 lines as lost, and on every one main's warning was at
another column than Clang's, so main never gave Clang's warning either: 12 are
the two recorded lines (t303 1186 and t30015 825), and 124 are
`-Wdivision-by-zero` lines where main's false positive (a divisor from an
oversized shift or an overflow) is gone and Clang's own warning, a division by
zero in the operand a constant `&&`, `||` or `?:` skips, is reported by Clang
only because an error in the file turned its graph off; bcc misses it there,
as main does. Real code (2,706 units, four option sets): nothing lost, exit
codes equal main's; the GCC identity's output is byte-identical to main's for
all units; the crossed corpus gives 0 extra; generated code equals main's for
2,400 of 2,400 outputs. Fuzz under a 2 GB memory limit: the reviewer's 400
files (20,000 statements, 9,600 compilations, slowest 1.5 s, largest 81 MB)
and the fourth review's 400 files (14,400 compilations) gave no panic and no
timeout.

Instructions (Cachegrind, as before), main `2b26d03` against this round's
merged code:

| unit | `-w` | default | `-Wconversion` |
| --- | ---: | ---: | ---: |
| sqlite3.c | +0.09% | +0.67% | +8.22% |
| zstd_compress.c | +0.09% | +0.87% | +4.50% |
| Redis module.c | +0.08% | +0.31% | +3.38% |
| mbedtls ecp_curves.c | +0.10% | +0.67% | +3.74% |
| mbedtls ssl_tls.c | +0.06% | +0.36% | +2.73% |

Open, not fixed here:

- Nested `__builtin_expect` is quadratic on main and here alike: 0.4 s at
  2,000 levels, 28 s at 16,000.
- Clang folds a read of a `const` object in an array size or a static
  initializer as an extension where bcc reports an error; these are the 50,639
  error verdicts both main and this branch give differently from Clang.
- Clang's `-Winteger-overflow` inside a `__builtin_constant_p` operand (f1, f3
  residues), missed by main too.
- After an error, Clang reports a division by zero (and the other warnings it
  holds for its graph) in the operand a constant `&&`, `||` or `?:` skips;
  bcc's walk never reaches that operand and drops them, as main does.

## Confirmation round (2026-12-29)

The confirmation check of `2de1a40` found one verdict change: the selection
rule of this round (a `_Generic` whose association fails to parse reports
nothing more) took a statement expression outside a function as such a
failure, but bcc reported no error for it, so `int fs = _Generic(1, int: ({
1; }), default: 0);` was accepted where Clang and main reject it. bcc now
gives each compiler's error for a statement expression outside a function
body, at the statement expression, without reading its body, as both parsers
do: Clang's "statement expression not allowed at file scope" and GCC 14's
"braced-group within expression allowed only inside a function" in their
formats. It applies at file scope and in a function definition's parameters,
old-style declarations included, under the Clang, clang-cl and GCC identities
(TCC and `cl` are unmeasured and keep bcc's reading). A statement expression
that a macro of bcc's own resource headers writes is taken: those headers
write some intrinsics (`_mm512_shuffle_epi32`) as statement expressions where
the pinned Clang's use a builtin, and `sizeof` of one at file scope is valid
there. The selection's silent
path now asserts, in debug builds, that an error was reported. The `typeof`
bit-field error takes Clang's and GCC's words in their formats.

A sweep of 42 positions (initializers, array bounds, enumerators, bit-field
widths, `_Static_assert`, `sizeof`, `_Alignof`, `typeof`, `_Generic`
controlling operand and associations, `aligned`, `vector_size`, `_Alignas`,
prototype and definition parameters, old-style declarations, compound
literals, designators, nested and repeated statement expressions, and
in-function controls), plus the reviewer's B1 and B2 files, both identities ×
gnu17/c23 (200 cells): head's exit status equals the reference's wherever it
differs from main's (46 cells, all now rejected as the reference rejects),
and nothing main rejected is accepted. The ten cells where head and the
reference differ are main's too: Clang and GCC fold a constant statement
expression in a `static` local's initializer or an enumerator inside a
function, where bcc reports an error. In Clang's format the diagnostics equal
Clang 23.1.5's but in five positions: after the error, bcc still reports an
invalid `aligned`, `vector_size` or `_Alignas` argument (as main does), gives
no `-Wgnu-alignof-expression` for `_Alignof`, and reports both a nested
no-match selection and a later statement expression where Clang stops at the
first. GCC 14 adds a second error for a bit-field width, a `_Static_assert`,
a designator index and a comma initializer, which bcc does not.

Gate (head against main `2b26d03`): error verdicts new or gone against Clang
0 in every corpus; 582 cells where head now agrees with Clang's error and main
did not, every one a Clang error main missed: 324 statement expressions at
file scope and 258 `typeof` of a bit-field, on 139 corpus lines. Everything
else equals the previous gate: A 130/146, B table no new and no lost line,
the generated matrix and soak nothing bcc-only at default and `-Wall
-Wextra`, real code exit codes equal main's, the GCC identity byte-identical
on 2,706 units, codegen 2,400/2,400, crossed corpus 0 extra. Fuzz on a
debug build (so with the new assertion): 9,600 and 14,400 compilations, no
panic and no timeout, slowest 1.25 s, largest 82 MB.
The change adds a guard on statement expressions only; the instruction counts
above stand.

Open, not fixed here, besides those above:

- A nested `_Generic` that matches nothing in an earlier association, and a
  `?:` on a literal condition in a later selected one: Clang's parse stops at
  the first, so it never warns of the second; bcc gives that
  `-Wliteral-conversion` before the selection is known to fail (main does
  not; a `default:` written first warns in both).
- `uc = 300 - (k || 1);`, `uc = (k || 1) + 299;`: Clang's default
  `-Wconstant-conversion`, missed by main and head at default flags.
- The `typeof` bit-field error's column is the operand's; Clang's is the
  parenthesis before it.
- `double d = 1.0 / 0;`: Clang's `-Wdivision-by-zero`, missed by main too.

The seventh check found that the selection's debug check failed after parse
recovery (`int c = (signed _Generic(1, int: ({ 1; }), default: 0));`): the
refusal fell in a region the parser recovered, which withholds semantic
errors, so none was counted. Errors such a region withholds are now counted,
and the check accepts them (`sema-generic-statement-expression-recovery-clang`
pins the reproducers). The resource-header exemption is now decided by the
predicate that reads an embedded header (`headers::embedded_path`), not by a
path prefix, so a user directory literally named `<built-in>` is no longer
exempt; a user file there with an embedded header's name is still read as
that header, as on main. `sema-resource-statement-expression-clang` and
`-gcc` pin the exemption.

Open, recorded from that check:

- A user statement expression passed as an argument of an intrinsic that
  bcc's header writes as a statement expression is reported twice (the macro
  expands its argument twice); Clang reports it once.
- `aligned(({ 8; }))` reports "invalid alignment attribute" after the new
  error; Clang stops at the first.
- Shared with main: an old-style parameter declaration holding `sizeof` of
  such an intrinsic; 17 intrinsics Clang 23 folds in file-scope initializers
  where bcc's header writes a statement expression; a constant statement
  expression in a `static` local's array bound inside a function
  (`static int a[({ 2; })];`), which Clang folds and bcc refuses as a
  variably modified type.

## Reproduce

```sh
python3 scripts/conversion_probes.py generate CORPUS
python3 scripts/conversion_probes.py check --bcc BCC --identity clang \
    --reference target/llvm/bin/clang --corpus CORPUS --options=-Wconversion
python3 scripts/conversion_probes.py record --bcc BCC --clang target/llvm/bin/clang --gcc GCC
python3 scripts/conversion_probes.py fixtures --bcc BCC --clang target/llvm/bin/clang --gcc GCC --corpus CORPUS
```
