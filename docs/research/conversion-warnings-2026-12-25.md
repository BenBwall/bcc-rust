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

## Reproduce

```sh
python3 scripts/conversion_probes.py generate CORPUS
python3 scripts/conversion_probes.py check --bcc BCC --identity clang \
    --reference target/llvm/bin/clang --corpus CORPUS --options=-Wconversion
python3 scripts/conversion_probes.py record --bcc BCC --clang target/llvm/bin/clang --gcc GCC
python3 scripts/conversion_probes.py fixtures --bcc BCC --clang target/llvm/bin/clang --gcc GCC --corpus CORPUS
```
