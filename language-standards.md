# Language standards

bcc-rust parses C89 through C23, a listed subset of the C2y draft, GNU
dialects, and independently enabled MSVC extensions. One configuration value,
CLI selection, predefined macros and a shared extension-diagnostic emitter
connect the lexer, preprocessor and recursive descent parser. Selecting a
mode is not a conformance claim. [semantic-analysis.md](semantic-analysis.md)
records semantic analysis and its conservative extension boundaries, and
[middle-end.md](middle-end.md) records code generation.

## Status and known gaps

Every mode, alias, policy flag and MSVC group below, and every row of the
feature matrix, is implemented through the batch pipeline. These limits remain:

- Type checking, constant evaluation outside preprocessing and attribute
  meaning belong to semantic analysis
  ([semantic-analysis.md](semantic-analysis.md), and
  [the attribute status](#gnu-entity-attributes-and-attribute-status-2026-10-14)
  below); inline assembly, ABI and calling-convention effects and code
  generation belong to the middle end ([middle-end.md](middle-end.md)). Each
  refuses or ignores, usually with a diagnostic, the extensions it does not
  model; a few attributes without an effect on the program, such as MSVC's
  `__declspec(spectre)`, are accepted silently.
  Syntax alone cannot settle every GNU zero-length array: the parser's policy
  diagnostic covers literal zero bounds (parenthesized too), and semantic
  analysis reports any other bound that folds to zero under the same
  extension policy.
- Under the GCC identity, GCC's `-Wconversion`, `-Wsign-conversion`,
  `-Wfloat-conversion` and `-Warith-conversion` are accepted (with their
  `-Wno-` and `-Werror=` forms and in `#pragma GCC diagnostic`) and warn
  nothing; GCC's `-Woverflow` and `-Wsign-compare` are modeled. The Clang
  identity models Clang's `-Wconversion` family
  ([semantic-analysis.md](semantic-analysis.md), "Implicit conversions";
  [the record](docs/research/conversion-warnings-2026-12-25.md)).
- The decimal floating types `_Decimal32`, `_Decimal64` and `_Decimal128`
  exist only under the GCC identity on the x86-64 Linux targets, as GCC's BID
  types; the Clang identity refuses them as Clang does, and the Windows and
  WebAssembly targets refuse them by name. Decimal debug information and
  `printf`'s decimal conversions are missing (see
  [Decimal floating types](#decimal-floating-types-2026-12-11)).
- `-fsplit-stack` and GNU `no_split_stack` work on `x86_64-unknown-linux-gnu`
  alone, and refuse by name a handler, a `no_caller_saved_registers`
  function and `__builtin_apply` on both back ends, and on the LLVM back end
  a variadic function, a frame of 1 GiB or more of stack objects, an
  allocation aligned above 16 bytes and `-fcf-protection` beside the option (see
  [middle-end.md](middle-end.md), "Split stacks"); the interpreter takes the
  option on any target.
- `-finstrument-functions` makes each function call `__cyg_profile_func_enter`
  on entry and `__cyg_profile_func_exit` before each return (not while an
  exception unwinds it, as in Clang), on both back ends and in the
  interpreter; GNU `no_instrument_function` and `naked` functions, and inline
  definitions that supply no external definition (C99 inline-only, GNU
  `extern inline`), are left alone, as in GCC and Clang, as is, under GCC's
  rules, a weak one that is GNU `extern inline` or `always_inline`, as GCC
  leaves it (Clang instruments it), and an interrupt
  handler and WebAssembly targets are refused by name (see
  [middle-end.md](middle-end.md), "Function instrumentation"). GCC's
  `-finstrument-functions-exclude-*` lists and `-finstrument-functions-once`
  and Clang's `-finstrument-functions-after-inlining` and
  `-finstrument-function-entry-bare` are refused by name.
- Integer constants are limited to 64-bit magnitudes, except `wb` and `uwb`
  constants, which reach `BITINT_MAXWIDTH`; larger magnitudes are diagnosed.
  Preprocessing expressions use a 64-bit intmax/uintmax model.
- C2y is the subset listed under [Decisions](#decisions), not every current or
  future draft change.
- The unified extension policy reports some reserved MSVC constructs that
  Clang exempts from pedantic diagnostics; the reserved GNU spellings follow
  the claimed compiler (below). Only `-pedantic`,
  `-Wpedantic` and `-pedantic-errors` select a policy. Pointer diagnostic group
  controls and global `-Werror` are supported as described below. Where no
  diagnostic pragma governs an extension diagnostic, the Clang and GCC
  identities classify it from the warning options as their compilers do
  (below); of the groups Clang files extensions under, bcc models
  `-Wpedantic`, `-Wc11-extensions`, `-Wc23-extensions`, `-Wc2y-extensions`
  (in part), `-Wpre-c2y-compat` (in part),
  `-Wtypedef-redefinition`, `-Wvariadic-macros` and
  `-Wvariadic-macro-arguments-omitted` there, and `-Wgnu` and the other groups
  that hold the last only in part; of GCC's, `-Wpedantic`, `-Wpointer-arith`,
  `-Wvariadic-macros`, and `-Wlong-long`, `-Wdeclaration-after-statement` and
  `-Wvla` before C99. An option naming another group, such as
  `-Wno-zero-length-array`, does not reach them.
- `__extension__` suppresses keyword, grammar and numeric-constant extension
  diagnostics within its owning declaration or expression. Lexical diagnostics
  (dollar identifiers, `//` comments, digraphs), directives and macro
  definitions stay outside its scope. Under Clang's rules it leaves reported the
  extensions Clang warns of by default (a label at the end of a block or
  before a declaration, `_Static_assert` without a message, an unnamed
  parameter in a definition, a typedef redefinition before C11, plain
  `_Complex`, a qualified function type, an ordered comparison of function
  pointers and a structure with a flexible array member nested in a
  structure), since Clang's silences only the extension diagnostics it does
  not report by default; GCC's silences them too. In semantic analysis an
  `__extension__` operand, and a declaration, member declaration,
  `_Static_assert` or function definition whose specifiers `__extension__`
  marks, silence what only `-pedantic` reports, as both compilers do; the
  matrix under [`__extension__`](#__extension__) records each report. What
  remains:
  - GCC's report of a folded array bound stays as it is unmarked. GCC makes
    such an array variable length and then accepts or refuses it by its
    storage and uses (file scope, static storage, a compound literal, an
    initializer, a jump into its scope, a typedef or structure a static
    object takes), none of which `__extension__` silences; matching GCC there
    needs that variable length array modelled, which is follow-up work. An
    `__extension__` operand around the bound silences bcc's report, where
    GCC's stays.
  - bcc reads `__extension__` before a parameter declaration, which both
    compilers refuse, and semantic analysis does not treat that mark.
  - The matrix cells bcc misses for another reason than `__extension__` are
    not checked (`-` in `tests/fixtures/extension_marks/matrix.tsv`): GCC
    refuses a flexible array member in a union or as a structure's only
    member, where bcc warns; bcc refuses a
    `static` object in a `for` declaration and an array initialized from a
    compound literal inside an `__extension__` operand; and it lacks GCC's
    "struct has no named members", "dereferencing 'void *' pointer",
    overlength-string, non-lvalue-array and non-constant aggregate
    initializer reports. bcc warns of a qualified function type without
    `-pedantic` under GCC's rules too, and keeps it a warning under
    `-pedantic-errors`. In strict ISO modes bcc's GCC identity still refuses
    the folded constants (`(int)(1.0 + 1)`) that both compilers take with a
    `-pedantic` report; its Clang identities fold them as Clang does
    ([Constant folding](#constant-folding-where-c-asks-for-a-constant-2026-12-30)).
  - Of the option and pragma rows, the unchecked cells are these. Under
    GCC's rules: a pragma naming `-Wpointer-arith`, which bcc does not
    classify by, and a pragma naming `-Wformat`, which GCC's `-Wformat`
    pedantry follows and bcc's does not. Under Clang's rules: Clang's own
    `-Wvla`, `-Wdeclaration-after-statement`, `-Wpointer-arith` and
    `-Wlong-long` options and pragmas, which bcc models under GCC's rules
    only, and its refusal of a pointer behind a comma as a static
    initializer.
  - Where a pragma inside an `__extension__` sets GCC's `pedantic` flag,
    bcc brings back the reports that go through its two extension reporters
    and the parser's, plain `_Complex`, `_Alignof` applied to an
    expression, a qualified function type (which
    stays bcc's warning where the pragma says `error`) and a structure with
    a flexible array member nested in a structure; GCC's folded constants
    stay silent there, and so do the preprocessor's reports (a binary
    constant), which GCC makes. The parser asks
    the flag only for those reports: mixed declarations in a marked function
    whose option is on by name are the plain warning there even after such
    a pragma, where GCC makes them a pedantic one before C99.
  - A comma in a static initializer follows GCC's folder
    ([`__extension__`](#__extension__)) but for these, found by a generated
    differential probe of 15,824 initializers against GCC 14.2: GCC takes
    `char x = !(1, 2) + 0;` and `_Bool x = (1, 2) ? 3 : 4;`, where a
    narrowing conversion folds an operator over the comma, and
    `int x = (_Bool)!(1, 2);`, and bcc refuses all three; GCC replaces a
    comma whose value is a compound literal by the literal
    (`int x = (1, (int){2});`), which bcc refuses; and GCC refuses
    `_Bool x = (_Complex double)!(1, 2);`, which bcc takes. The other
    differences the probe leaves are not about the comma: GCC adds
    "initializer element is not constant" after a refused conversion
    (`int x = (1, &y);` gives two errors and bcc one), warns of braces
    around a scalar initializer, reports "initializer element is not
    computable at load time" for the elements of an automatic aggregate
    before C99, and repeats its report of a compound literal used as a
    static initializer for the literal and for its list, none of which bcc
    has; and bcc refuses a pointer cast to an integer in a static
    initializer (`int x[2] = {[1] = (void *)2};`), which GCC takes with its
    conversion warning.
  - GCC's `-Wvla` also warns of an array whose bound is a `const` object
    with static storage or a constant that is no integer constant
    expression ("array whose size cannot be evaluated"), which bcc folds
    and does not call variable length; and its wording names the array
    (`ISO C90 forbids variable length array 'a'`), which bcc's does not.
- A preprocessing extension diagnostic raised in a macro expansion may
  underline the replacement in the macro definition. Parser and semantic
  extension diagnostics and warning-group diagnostics point at the outermost
  invocation instead, as Clang does; no expansion backtrace is rendered.
  Preprocessing diagnostics precede parser diagnostics by pipeline design.
- GCC features GCC's own run tests still find missing or different under
  the GCC identity (the
  [2026-12-18 survey](docs/research/gcc-torture-execute-linux-2026-12-18.md)
  and the [`gcc.dg` failure record](docs/research/gcc-dg-failures-2026-12-12.md)
  have the tests and the rest of the triage):
  - `-fexceptions` runs cleanups
    while an exception or forced unwind passes a call on the LLVM and
    native back ends and in the interpreter on Linux, but is refused where a
    function needs a landing pad on Windows (both back ends for
    `x86_64-pc-windows-msvc`, the native back end for MinGW) and on
    WebAssembly; `-fnon-call-exceptions` is refused for an operation that
    may trap in the scope of a cleanup (an access through a pointer, an
    integer division, floating arithmetic: "not yet supported by
    lowering"), and under GCC's identity for WebAssembly targets, which
    ignore it under Clang's. [The design](docs/design/c-exceptions.md) has
    what remains. `__GCC_HAVE_DWARF2_CFI_ASM` is defined under the GCC and
    Clang identities on the Linux targets when functions have unwind tables
    (the default, `-funwind-tables`, or exceptions) or `-g` describes their
    frames, as GCC 14 and Clang 23 define it: both back ends then write each
    frame's `.cfi_*` directives and take inline ones within them, and refuse
    inline ones otherwise, as the assemblers do. `-fno-dwarf2-cfi-asm`
    removes it, `-g` or not, as in both compilers (bcc's frames are still
    described with `.cfi_*` directives, which give the same tables), and so
    does `--native-object`, whose in-process writer encodes no inline
    assembly, so code the macro guards compiles there as before.
  - GCC 15's `counted_by` (accepted and ignored by object-size queries) and
    `__builtin_counted_by_ref`, and `__builtin_has_attribute`, which is
    refused by name.
  - `no_callee_saved_registers` written `__attribute__` or `[[gnu::]]`,
    refused by lowering ("calling conventions") under every identity, after
    Clang's unknown-attribute warning under Clang's (`[[clang::]]`, which
    GCC ignores too, is only unknown); the `mode` attribute's `HF`, `HC`, `BF` and `BC` modes,
    and so complex `__bf16`; and C2y's `__builtin_uabs` family, accepted by
    semantic analysis and refused by lowering.
  - Stack protectors only on Linux targets (middle-end.md, "Stack
    protector"); pointer parameters are not sized from `access` or array
    bounds in object size queries, deliberately (below, the attribute
    table), nor are the answers GCC gives only when it optimizes copied.
  - `_Float128x`, which GCC 14 does not support on x86-64 either.

## CLI reference

The CLI defaults to `gnu17`; `CompilerConfiguration::default()` remains strict
C99 with `ExtensionPolicy::Allow` for library and test callers. `-std=VALUE`,
`-std VALUE`, `--std=VALUE`, and `--std VALUE` are accepted. Repeated `-std`
selections use the last value.

| Standard | Accepted strict spellings | Accepted GNU spellings | `__STDC_VERSION__` |
| --- | --- | --- | --- |
| C89/C90 | `c89`, `c90`, `iso9899:1990` | `gnu89`, `gnu90` | undefined |
| C95 amendment | `iso9899:199409` | no separate GNU95 mode | `199409L` |
| C99 | `c99`, `c9x`, `iso9899:1999`, `iso9899:199x` | `gnu99`, `gnu9x` | `199901L` |
| C11 | `c11`, `c1x`, `iso9899:2011` | `gnu11`, `gnu1x` | `201112L` |
| C17/C18 | `c17`, `c18`, `iso9899:2017`, `iso9899:2018` | `gnu17`, `gnu18` | `201710L` |
| C23 | `c23`, `c2x`, `iso9899:2024` | `gnu23`, `gnu2x` | `202311L` |
| C2y draft | `c2y` | `gnu2y` | `202400L` |

Strict modes define `__STRICT_ANSI__` as `1`; GNU modes leave it undefined.
MSVC flags affect neither version nor strictness. `__STDC__`,
`__STDC_HOSTED__`, `__DATE__`/`__TIME__`, and `__STDC_MB_MIGHT_NEQ_WC__` are
predefined in every mode. `__STDC_HOSTED__` is `1` in the default hosted
execution environment and `0` with `-ffreestanding`; `-fhosted` restores
hosted and the later flag wins. `CompilerConfiguration::default()` is hosted
as well. GCC's and Clang's `__FILE_NAME__` (the last component of `__FILE__`),
`__INCLUDE_LEVEL__` and `__TIMESTAMP__` are predefined too. `--msvc-mode` has
only `__TIMESTAMP__` of the three and `--tcc-mode` none. `__TIMESTAMP__` is the
current source file's modification time, in local time, and `#line` does not
change it. Under the Clang and clang-cl identities a pinned
`SOURCE_DATE_EPOCH` (or `--source-date-epoch`) replaces it with that time in
UTC, as Clang does; GCC 14 and `cl` ignore the variable here. Unlike the C99 names, these and
`__BASE_FILE__` may be redefined and undefined, with a warning.

Compiler identity follows Clang's approach. Every language mode, including
strict ISO modes, defines `__GNUC__` `4`, `__GNUC_MINOR__` `2` and
`__GNUC_PATCHLEVEL__` `1`, the GCC version Clang claims, and the
inline-semantics macro Clang defines: `__GNUC_GNU_INLINE__` in GNU89 inline
mode and `__GNUC_STDC_INLINE__` in C99 inline mode, each with value `1` and
the other absent. Before C99 (including C95), GNU89 inline is the default;
from C99 on, C99 inline is the default. `-fgnu89-inline` and
`-fno-gnu89-inline` override this choice independently of `-std`, with the
last inline flag winning. bcc permits explicitly selecting C99 inline even
in a pre-C99 mode; GCC diagnoses that combination. Under the GCC identity,
`-funsigned-bitfields` (or `-fno-signed-bitfields`) makes a bit-field of a
plain integer type unsigned, and `-fsigned-bitfields` (or
`-fno-unsigned-bitfields`), the default, keeps it signed, the last flag
winning (C99 §6.7.2p5 leaves a plain `int` bit-field's signedness to the
implementation). As in GCC's `grokdeclarator`, a type is plain unless the
specifiers wrote `signed` or `unsigned`, directly or through a typedef whose
own specifiers wrote `signed`: `int`, `char`, `short`, `long`, `long long`,
`__int128`, a typedef of one and `__typeof__` of one (which forgets the
keyword) become unsigned, with their qualifiers; enumerations, `_Bool` and
`_BitInt` do not. Semantic analysis gives the member the unsigned type
(`Analyzer::plain_bit_field_type`), which has the same size and alignment,
so the layout is unchanged. Clang has no such option: under its identity
`-funsigned-bitfields` warns as Clang's driver does ("the clang compiler
does not support '-funsigned-bitfields'") and changes nothing,
`-fsigned-bitfields` is silent, and the `-fno-` forms are unknown arguments.
`-funsigned-char` (or
`-fno-signed-char`) makes plain `char` unsigned on every target, and
`-fsigned-char` (or `-fno-unsigned-char`) signed, the last flag winning, as in
GCC and Clang (C99 §6.2.5p15 leaves the choice to the implementation; every
bcc target defaults to signed). Plain `char` stays a distinct type; semantic
analysis, constant folding and lowering take its signedness from
`CompilerConfiguration::layout`, character constants such as `'\xff'` take its
value range, and `__CHAR_UNSIGNED__` is defined, with `_CHAR_UNSIGNED` on the
MSVC target as Clang defines it there. `#if` reads a one-byte narrow
character constant the same way (§6.10.1p4 lets it), so `#if '\xff' < 0` is
true exactly where plain `char` is signed, as in GCC and Clang; wide constants
keep their `wchar_t` value. `-fshort-wchar` (2026-12-13) makes `wchar_t`
`unsigned short` on every target through the same layout, with UTF-16 wide
literals and wide constants of that range, and the `__WCHAR_*__` macros
GCC 14 and Clang 23 give under the option (§7.17p2 leaves `wchar_t` to the
implementation); `-fno-short-wchar` keeps the target's. `-fshort-enums`
(2026-12-17) gives every enumeration without a fixed underlying type the
smallest integer type its range fits, as GNU `packed` does for one
(`unsigned char`, `unsigned short`, `unsigned int` or the unsigned maximum
type for a nonnegative range, the signed ones otherwise), on every target
whose enumerations are not fixed at `int` (§6.7.2.2p4 leaves the type to
the implementation); `-fno-short-enums` keeps `int`'s. GNU `mode` on an
enumeration's definition (`enum __attribute__((mode(HI))) E {...}`, or after
the closing brace) gives it that width over `packed`, `-fshort-enums` and an
MSVC target's `int`, whose enumerators then keep their values: `QI` and
`byte` 8 bits, `HI` 16, `SI` 32, `DI` 64, `TI` 128, and `word`, `pointer`
and `unwind_word` the target's pointer width (64 bits on x86-64, 32 on
wasm32, also for `mode` on other declarations), unsigned under GCC's rules
unless a value is negative and signed under Clang's, as each compiler makes
it. A mode its values do not fit, a mode that is no integer mode, and an
argument that is not one mode name (`mode(QI, HI)`) are errors, and a mode
on a declaration that does not define the enumeration changes nothing, as
in both. A `mode(TI)` enumerator above the signed 128-bit range, which
GCC's unsigned `TI` enumeration holds, is refused by name. On an
enumeration with a C23 fixed underlying type GCC ignores the mode,
whatever it names, with a warning, and Clang applies it; bcc warns and
ignores it under GCC's rules and refuses it by name under Clang's. `-ffloatn-types` adds GCC 7's `_FloatN` keywords,
constants, macros and builtins (see
[Interchange floating types](#interchange-floating-types-2026-10-26)); it is
on by default only under the `gcc` compiler identity, below, and off
otherwise, as for Clang. Only `__STRICT_ANSI__` distinguishes
strict modes from GNU modes in these macros. On the MSVC target,
explicitly enabling `-fms-extensions` defines
`_MSC_VER` `1933`, `_MSC_FULL_VER` `193300000`, `_MSC_BUILD` `1` and
`_MSC_EXTENSIONS` `1`: MSVC 19.33, Clang's default
`-fms-compatibility-version`. As in Clang, Linux and MinGW-w64 targets never
claim MSVC, even with `-fms-extensions`, so MinGW-w64 headers keep their GNU
paths (`__CRT_INLINE` stays `extern inline` with `gnu_inline`). Only the umbrella flag claims MSVC; the
individual `-fms-NAME` groups do not, and a later `-fno-ms-extensions`
withdraws it. bcc's own command line keeps the extensions opt-in on the MSVC
target too, where the pinned Clang's driver turns on `-fms-extensions
-fms-compatibility -fms-compatibility-version=19.33` by default (`clang
-cc1` for the triple defines none of the four macros without them): pass
`-fms-extensions`, or use the Clang personality (`--clang-mode`, and zig cc's
and Intel's `icx`), which follows the driver and passes it before the command line's own
options, so that `-fno-ms-extensions` still withdraws it. Without the claim
on that target, bcc's `<float.h>` gives its own characteristics without
reading the MSVC runtime's `<float.h>`, `<stdatomic.h>` defers to a following
`<stdatomic.h>` as Clang's resource header does, and `<intrin.h>` and
`<intrin0.h>` stop with an error naming `-fms-extensions` rather than look for
a following header. They ask the target queries below, not `_WIN32`, which the
command line may define or remove: on every other target, and under the
identities without the queries, they take the next header as Clang's do. Both GNU and MSVC identity can therefore be claimed at once,
whereas Clang drops the GNU identity under `-fms-compatibility`. Every mode
defines `__bcc__` `1`, `__bcc_major__`, `__bcc_minor__`, `__bcc_patchlevel__`
and the string `__bcc_version__` from the package version. Every mode also
claims the pinned Clang exactly as it identifies itself for the selected
target: `__clang__` `1`, `__clang_major__` `23`, `__clang_minor__` `1`,
`__clang_patchlevel__` `1`, `__clang_version__`, `__VERSION__`, `__llvm__`
and the narrow and wide literal encodings (`__clang_wide_literal_encoding__`
is `"UTF-16"` on the Windows targets). These are frozen with the target
definitions below, so the macro oracle checks them against the pinned Clang.
Headers therefore take their Clang paths, such as MinGW-w64's
`extern inline __attribute__((__gnu_inline__))` `__CRT_INLINE` and glibc's
`__glibc_clang_prereq` decisions; code that must tell bcc from Clang tests
`__bcc__`. `__GXX_ABI_VERSION` is never defined. Like Clang's, these are
ordinary macros that `#undef` may remove. OS identity
macros such as `__linux__` and `_WIN32` follow the selected target, below. The identity and target definitions are read from the synthetic
`<built-in>/predefined.h` before user input.

`--compiler-identity` claims another compiler than Clang, as the driver
personalities ([docs/design/driver-modes.md](docs/design/driver-modes.md)) do.
`gcc` defines `__GNUC__` `14`, `__GNUC_MINOR__` `2`, `__GNUC_PATCHLEVEL__`
`0`, `__VERSION__` `"14.2.0"` and GCC's execution character set names, and no
Clang macro (`__clang__` and its versions, `__llvm__`, the literal
encodings). It also defines GCC's `__FLT_IS_IEC_60559__`,
`__DBL_IS_IEC_60559__` and `__LDBL_IS_IEC_60559__` (`1`, as GCC 13 and
later), and `__GCC_IEC_559` and `__GCC_IEC_559_COMPLEX` as GCC computes them
from the options: `2`, or `0` under `-fno-signed-zeros`, `-freciprocal-math`,
an effective `-fassociative-math` (one with `-fno-signed-zeros` and
`-fno-trapping-math`), `-ffinite-math-only` or `-funsafe-math-optimizations`,
and the complex one also under limited or Fortran
complex arithmetic: `-f[no-]cx-fortran-rules` decides that alone when given,
so `-fcx-fortran-rules -fno-cx-limited-range` still gives `0` and
`-fno-cx-fortran-rules -fcx-limited-range` `2`, as in GCC 15, and
`-f[no-]cx-limited-range` decides only otherwise. Those options, `-f[no-]trapping-math` and
`-f[no-]math-errno` also define `__NO_SIGNED_ZEROS__`,
`__RECIPROCAL_MATH__`, `__ASSOCIATIVE_MATH__`, `__NO_TRAPPING_MATH__` and
`__NO_MATH_ERRNO__` there, and `-fsignaling-nans` defines `__SUPPORT_SNAN__`
(`CompilerConfiguration::with_signaling_nans`).

`-ffast-math`, `-funsafe-math-optimizations` and `-ffinite-math-only` give
up the options they imply and their `-fno-` forms restore them, the last
option deciding, as in GCC 13 and Clang 23; `-ffast-math` and
`-fno-fast-math` also set the complex arithmetic unless a
`-f[no-]cx-limited-range` was given, as GCC's `set_fast_math_flags` does
(Clang's `-fno-fast-math` would reset it even then, a difference only its
macros-free complex lowering would show); GCC's `-ffast-math` also turns
`-fsignaling-nans` off and makes excess precision fast, unless a later
`-fno-fast-math` cancels it (GCC's driver drops the cancelled option). bcc's own command line also takes Clang's
`-f[no-]honor-nans`, `-f[no-]honor-infinities` and `-f[no-]approx-func`,
which only the Clang personality passes on, and `-fexcess-precision=standard`
or `=fast`, which only GCC's `__FAST_MATH__` reads. The GCC and Clang
personalities read `-Ofast`, when it is the last `-O` option, as `-O3` with
`-ffast-math`: GCC's before every other option, so any floating-point option
overrides it, and Clang's where the `-Ofast` stands, as each compiler does;
both then link `crtfastmath.o` whatever followed, as their drivers do. The
Clang personality reports `-Ofast` as deprecated (`-Wdeprecated-ofast`,
under `-Wdeprecated`), as Clang 23 does, reads `-ffp-model=precise` as
`-fno-fast-math`, `=fast` as `-ffast-math -fno-finite-math-only` and
`=aggressive` as `-ffast-math` and `=strict` as `-fno-fast-math
-frounding-math -ftrapping-math` (Clang's rounding math and strict
exception behavior; a later `=precise` leaves rounding math on, as Clang
18 does); a model after a final `-Ofast` loses to it (`fast` then keeps the
default semantics, as Clang 23 does), and Clang's `-Woverriding-option` and
`-Woverriding-complex-range` warnings report a model that overrides another
model, `-Ofast` or `-ffast-math`. It refuses `-ffp-eval-method=` beside reassociation, reciprocals
or approximate functions in Clang's words. Both identities define
`__FINITE_MATH_ONLY__` as `1` when NaNs and infinities are given up, and
`__FAST_MATH__` when their compiler's own set is given up: GCC's
`-funsafe-math-optimizations` itself, finite math, no signed zeros, no traps
and no `errno`, unless `-fexcess-precision=standard` is given; Clang's every
option `-ffast-math` implies but the complex arithmetic and contraction. The
Clang identity defines `__NO_MATH_ERRNO__` under `-fno-math-errno`, which,
as in Clang, is the default on musl and WebAssembly unless
`-f[no-]math-errno` is given. bcc contracts no floating expression itself
(C99 §6.5p8 permits but does not require it). `-ffp-contract=off` gives the
LLVM back end no permission to either, even under `-ffast-math`; `=on`
permits contraction within an expression, which bcc leaves undone, as Clang's
`llvm.fmuladd` would allow but not require; `=fast` gives every floating
operation LLVM's `contract` flag, which LLVM may use where the processor
fuses (`-march=x86-64-v3`, `-mfma`), with or without `-ffast-math`; and
Clang's `=fast-honor-pragmas` does too unless the unit has a `#pragma STDC
FP_CONTRACT ON` or `OFF`, which then takes the flag from the whole unit: it
may fuse less than asked, never where the pragma forbids it. Under Clang's
rules `#pragma clang fp contract(off)` or `contract(on)` anywhere in the
unit takes the flag from the whole unit under `fast` too, and
`reassociate(off)` and `reciprocal(off)` take LLVM's reassociation and
reciprocal flags, the conservative reading of pragmas Clang applies by
scope; `contract(fast)`, `reassociate(on)` and `reciprocal(on)` grant
nothing the command line did not. `exceptions(maytrap|strict)` and
`eval_method(double|extended)`, which bcc does not apply, are named with a
`-Wignored-pragmas` warning (`'#pragma clang fp exceptions(strict)' is not
applied`) rather than dropped. Without the
option, bcc permits contraction only under `-ffast-math` or
`-funsafe-math-optimizations`, where Clang's default is `on` and GCC's
`fast` in its GNU modes; bcc's code is the same either way unless LLVM
fuses. As in Clang, a later `-ffast-math` or `-funsafe-math-optimizations`
implies `-ffp-contract=fast` again and their `-fno-` forms `on`; GCC's leave
the contraction mode alone. Only the LLVM back end can fuse: the native back
end, the interpreter and WebAssembly never do, so a program whose result
depends on fusing may differ between them under `fast`, which C permits.
Another value is refused in the identity compiler's words. Clang's
`overriding '-ffast-math' option with '-ffp-contract=off'` warning is not
given.

`-frounding-math` and `-fno-rounding-math` are taken under every identity,
the last deciding, as in GCC and Clang: `-ffast-math` turns rounding math
off, and GCC's `-fno-fast-math` gives it back where it cancels that
`-ffast-math` (GCC's driver drops the cancelled option), where Clang's
leaves it off. `/fp:strict` under the MSVC and clang-cl personalities is
`-frounding-math -ftrapping-math`, `/fp:except` `-ftrapping-math`, and a
later `/fp:precise` or `/fp:fast` gives `cl`'s rounding math up; under
clang-cl, as clang-cl 23 does, `/fp:fast` gives it up and `/fp:precise`
keeps it, and `/fp:except-` ignores exceptions again under both. Under
`-frounding-math` the whole unit is as under `#pragma STDC FENV_ACCESS ON`
at its start, whatever pragmas say: a floating constant expression in a
function that is inexact or raises an exception is evaluated at run time
in the current mode (`middle-end.md`, "Dynamic rounding modes"). The
pragma itself holds at file scope until the next one and in a compound
statement until its end; `OFF` and `DEFAULT` turn it off. Clang refuses
one after a block's first item or inside a declaration ("can only appear
at file scope or at the start of a compound statement"), and so does bcc
under the Clang identities; GCC ignores the pragma wherever it stands, and
bcc still applies it there, to the whole enclosing block or declaration.
C23's `#pragma STDC FENV_ROUND` is ignored under the GCC identity, with
GCC 14's warning, as GCC does. Under the Clang identities bcc reads it as
Clang 23 does (the direction macro-replaced, so glibc's `<fenv.h>` makes
it one Clang ignores; Clang's diagnostics, its "pragma STDC FENV_ROUND is
not supported" warning included; the same placement rules as
`FENV_ACCESS`) and computes in the mode it names: the operators,
conversions and floating constants in its scope, and the calls Clang marks
(`fma`, `rint`, `nearbyint`, and the math functions LLVM has intrinsics
for under `-fno-math-errno`), where Clang's code computes them in the
dynamic mode; `FE_TONEARESTFROMZERO` is refused by name
(`middle-end.md`, "Constant rounding modes").

These options have their real meaning. The LLVM back end gives every
floating operation, comparison, `phi`, `select` and floating call the LLVM
fast-math flags Clang gives it (`nnan`, `ninf`, `nsz`, `arcp`, `reassoc`
with `nsz` and no traps, `contract` under `-ffast-math` and
`-funsafe-math-optimizations`, `afn`), marks defined functions
`no-signed-zeros-fp-math` and `no-trapping-math` as Clang does, and under
`-fno-math-errno` declares the real math functions whose parameters are
numbers (not `lgamma`, which sets `signgam`, nor `nan`) `memory(none)`,
unless `-fno-builtin` or `-fno-builtin-NAME` takes the name, so LLVM may
compute `sqrt` with an instruction or vectorize a loop of calls. An
executable links `crtfastmath.o`, which sets the processor to flush
subnormals to zero, when the last `-f[no-]fast-math` or the last
`-f[no-]unsafe-math-optimizations` gives the semantics up under the GCC
identity, or the last of all four under the Clang one, as their drivers do.
`-fsignaling-nans` keeps the operations exact. bcc's own optimizer and
constant folding, and the code of the native, interpreter and WebAssembly
back ends, keep IEC 60559 semantics, which the options permit (a native
executable the personalities link still gets `crtfastmath.o`); so does an unoptimized
LLVM build where GCC already folds (GCC folds `isnan` to 0 under
`-ffinite-math-only -O0`, Clang and bcc only from `-O1`). The MSVC and TCC
identities accept the options with no macro; TCC's personality ignores
them as TCC does, and the MSVC personality still accepts `/fp:fast` with
IEC 60559 semantics, which it permits (clang-cl's gives up the math
functions' `errno`, as Clang's `-ffast-math` does). Because GCC 7 and later
name the TS 18661-3 types as keywords, glibc's headers then stop declaring
them, so this identity turns on `-ffloatn-types` unless `-fno-floatn-types`
is given; with that, it defines `_Float32`, `_Float64`, `_Float32x`,
`_Float64x` and `_Float128` as macros for the standard types of the same
representation (`float`, `double`, `double`, `long double`, `__float128`)
instead, which are not distinct types. glibc's GCC fortify
wrappers for the `printf` family, `open` and `syslog` forward their arguments
with `__builtin_va_arg_pack`, which lowering expands at each call, so under
this identity they reach the checked functions. Its `math.h` also defines
`isgreater`, `isless`, `isunordered` and their siblings (C99 §7.12.14) as
`__builtin_isgreater` and the like, and `issignaling` and C23's `roundeven`
as `__builtin_issignaling` and `__builtin_roundeven`; bcc provides those
builtins under every identity, and GCC's `__builtin_iseqsig` under the GCC
identity only (`Feature::GccOnlyBuiltins`), a signaling equality that raises
"invalid" for any NaN operand. The relational operators `<`, `<=`, `>` and
`>=` are signaling comparisons under the GCC identity, which raise "invalid"
for a quiet NaN too, as GCC's `comisd`, `fcomip` and `__lttf2` do even
without `FENV_ACCESS` and under `-fno-trapping-math`; under the Clang
identities, MSVC and TCC they are quiet, as Clang's are, unless the
floating environment is observable (`#pragma STDC FENV_ACCESS ON`,
`-ftrapping-math` given, `-fsignaling-nans`), where Clang's strict exception
behavior makes them signaling too (C99 §7.12.14p1, §F.3p1; `middle-end.md`,
"Signaling floating comparisons"). The comparisons take two real operands, at
least one floating, in their common real type, as GCC and Clang check them,
fold constant operands, and raise no "invalid" for a quiet NaN, binary128
included, as GCC compares it (Clang 23 calls libgcc's signaling
`__lttf2` there). `__builtin_issignaling` folds a constant from its value
before any rounding, so `__builtin_nans("")` and its negation are
signaling. For an x87 `long double`, the encodings the format leaves
unsupported (pseudo-NaN, pseudo-infinity, unnormal) are signaling except
under the Clang identities, as GCC and Clang classify them. The Clang
identities also have Clang's `__builtin_isfpclass(x, mask)`, with its
`__FPCLASS_*` mask macros, which GCC 14 lacks: `x` is a real floating value
and `mask` an integer constant expression from 0 to 1023, and the call is 1
when `x` is in a class `mask` names. It folds a constant `x`, a signaling NaN
included, and reads any other from its representation, so no comparison
raises "invalid" and denormal modes do not matter. An x87 encoding the format
leaves unsupported, or a pseudo-denormal, is in no class alone; as in
Clang, a test holds for one depending on the whole mask (a test for every
NaN holds for an unsupported encoding), as Clang tests them at `-O0` (its
`-O2` answers otherwise for a pseudo-denormal and a few masks). Vector
operands, which Clang also takes, are refused. `msvc`
(`cl.exe`) removes the GNU and Clang macros and the inline-semantics macro,
and defines `_MT` and
`_MSVC_TRADITIONAL` `0` (bcc's preprocessor is conforming, like `cl
/Zc:preprocessor`); `_MSC_VER` still needs `-fms-extensions` on the MSVC
target, which the `cl` personality selects. `clang-cl` removes the GNU macros
and keeps Clang's. `tcc` removes the GNU and Clang macros, the `__int128`
and `__float128` size macros, `linux` and `__NO_INLINE__`, and defines
`__TINYC__` `927` (TCC 0.9.27) and glibc's `__REDIRECT` family, as TCC does. Every identity keeps `__bcc__`, the ISO
macros and the target's definitions, as clang-cl keeps `__x86_64__`.

Several options change rules the mode otherwise fixes. `-ftrigraphs` and
`-fno-trigraphs` (also GCC's `-trigraphs`) turn phase 1 trigraph replacement
on or off whatever the mode; the `cl` personality turns it off, as `cl`
replaces trigraphs only under `/Zc:trigraphs`. `-fwrapv` makes signed integer
`+`, `-`, `*`, negation and `++`/`--` wrap in two's complement, so lowering
marks none of them `nsw`; pointer arithmetic is unaffected, as in GCC.
`-ftrapv` instead traps when one of them overflows in `int` or a wider
type, or when the library's `abs`, `labs` or `llabs` (a builtin) gets the
most negative value, and the last of the two options given decides under
the GCC identity, `-ftrapv` under Clang's
(`CompilerConfiguration::with_trapv`). A
signed `<<` wraps in every mode: GCC documents that it does not treat its
overflow as undefined, and Clang emits a plain shift. Constant expressions
fold it to the same two's-complement value (`static int s = -1 << 4;` is
-16, `3 << 31` is `INT_MIN`), reported as a GNU extension only under the
pedantic policy, as GCC accepts them; plain bcc reproduces neither of Clang's
default `-Wshift-negative-value` and `-Wshift-overflow` warnings, and such a
shift stays an integer constant expression there. Under `--gcc-mode` and
`--clang-mode` the shift follows its compiler instead
([exceptional constants](#exceptional-integer-constants-2026-11-07)).
`-fpack-struct=N` (1, 2, 4, 8 or 16) sets the packing in effect
before any `#pragma pack`, which `#pragma pack()` restores, as GCC documents
and `cl /ZpN` does. `-fpack-struct` without a value instead packs every
structure and union as the `packed` attribute does (an `aligned` member keeps
its alignment) and ignores `#pragma pack` with GCC's warning, as GCC 15.2
does. `-fno-pack-struct` undoes both. `-fno-builtin` keeps LLVM from
treating any library function as a builtin (no `sqrt` instruction, no
`memset` formed from a loop, no `printf` turned into `puts`);
`-fno-builtin-NAME` does so for NAME, `-fbuiltin` undoes `-fno-builtin` but
keeps the named exclusions, as in GCC, and
`-ffreestanding` implies `-fno-builtin`, as in Clang. `-fvisibility=hidden`
(or `protected`, `internal` as hidden, `default`) gives that visibility to
the definitions with linkage that name none; declarations keep the default,
as in GCC.

Claiming Clang changes the paths the C libraries take. In glibc,
`sys/cdefs.h` drops its pre-C11 `_Noreturn` and `_Static_assert` fallbacks
(bcc accepts both keywords in every mode, as Clang does), marks socket
address structures `may_alias` (bcc's optimizer makes no type-based alias
assumptions) and turns `__glibc_macro_warning` into `#pragma GCC warning`;
`math.h` uses the type-generic classification builtins, `complex.h` defines
`CMPLX` with `__builtin_complex`, and `bits/floatn.h` enables binary128, as
described below. With `_FORTIFY_SOURCE` and `__OPTIMIZE__` (defined when
optimization is enabled), glibc selects Clang's fortify wrappers, which need the
`overloadable`, `pass_object_size`, `pass_dynamic_object_size`, `diagnose_if`,
`enable_if` and `unavailable` attributes. `__has_attribute` reports them as
Clang does. Semantic analysis retains overload identities and call selection,
hidden object-size parameters, and deferred call diagnostics; lowering expands
the hidden arguments and evaluates each written argument once. Object-size
inference handles fixed objects, interior pointers and modeled dynamic bounds.
Unmodeled allocation/conditional/compound-literal origins remain unknown, as do
runtime member and nested-array offsets in subobject modes 1 and 3. Unsupported
predicate shapes diagnose rather than being discarded. These contracts cover
the exercised glibc level-2/3 fortify wrappers and Clang C arithmetic,
real/complex, pointer-qualification and variadic-fallback overload selection.
Code that presents as GCC (GCC's version macros without Clang's) gets glibc's
GCC wrappers instead, which forward their anonymous arguments with
`__builtin_va_arg_pack ()` and count them with `__builtin_va_arg_pack_len ()`.
Lowering gives each direct call of a function using them a copy specialized for
the call's promoted anonymous argument types, folds the copy's branches on the
length at every optimization level, and refuses any use no call resolves
(`lowering/argument_pack.rs`).
Overload symbols use Clang's Itanium ABI on ELF and MinGW and its Microsoft ABI
on MSVC, including written nested-function qualifiers and shared argument/name
backreferences. Anonymous and repeated local tags receive ABI ordinals as
definition signatures and emitted references are processed, independently of
semantic overload identity. Bidirectional BCC/Clang
multi-translation-unit tests compile and link all four targets, executing on the
native host. A unique unmarked `enable_if` function keeps its C symbol; a marked
one keeps the target's Clang symbol. Clang's Microsoft ABI omits `enable_if`
predicates, and unmarked C predicates also omit overload distinctions. When
distinct entities actually collide, bcc preserves their bodies under distinct
private spellings; those colliding APIs cannot interoperate with Clang's symbol
scheme. Pinned Clang crashes for an anonymous record introduced only in a
Microsoft prototype, so bcc gives that unshareable type a deterministic private
name.
In MinGW-w64, `__CRT_INLINE` becomes
`extern inline` with `gnu_inline`, `setjmp` passes `__builtin_frame_address (0)`,
`intrin.h` always includes the x86 intrinsic headers, the printf and strftime
format archetypes become Clang's, and `intsafe.h` defines its functions as
`FORCEINLINE` bodies over the overflow builtins. bcc keeps each such
`always_inline` GNU inline body as a private definition that direct calls
reach and the inliner expands, so `intsafe.h` needs no external definition; a
body with inline assembly, as in `intrin-impl.h`, still calls the external
function. The UCRT's `corecrt.h` uses
`_Static_assert` for `_STATIC_ASSERT` and wraps itself in `#pragma clang
diagnostic`, which bcc ignores.

Reserved target-description macros follow the pinned LLVM 23.1.5 Clang for the
selected `--target` triple. The default remains `x86_64-unknown-linux-gnu`;
`x86_64-unknown-linux-musl`, `x86_64-w64-windows-gnu` (aliases
`x86_64-w64-mingw32` and `x86_64-pc-windows-gnu`) and
`x86_64-pc-windows-msvc` are supported. Unknown triples are CLI errors.
`CompilerConfiguration::with_target` selects the same contract for the library
pipeline. Target selection does not implicitly enable GNU or MSVC syntax groups.

For MinGW only, `__cdecl`, `__fastcall`, `__pascal`, `__stdcall`, `__thiscall`
and their single-underscore aliases expand to Clang's GNU calling-convention
attributes; `__declspec(a)` expands to `__attribute__((a))`. Both ISO and GNU
target tables retain these eleven definitions exactly. Linux does not define
them, and the MSVC keyword contract is unchanged. Function declarators,
function pointers, parameters, members and typedefs use the existing balanced
attribute parser. Each macro-expanded attribute follows the
[attribute status](#gnu-entity-attributes-and-attribute-status-2026-10-14)
table: `dllimport`, `dllexport`, `noreturn`, `nothrow`, `selectany` and
`noinline` are accepted, `__ms_abi__` is the target's own convention, `naked`
is refused, and `restrict`, `allocate(...)` and `uuid(...)` warn as unknown, as
bundled Clang's MinGW mode does, as does `align(...)`, which Clang ignores
there; with `-fms-extensions`, `__declspec` is the Microsoft keyword instead
(Clang defines it as itself) and `align(N)` is GNU `aligned(N)`. GNU
`aligned(...)` retains the requested declaration/type alignment; GNU `packed`
and scalar `mode` retain their layouts and representation types. GNU
`transparent_union` on a union definition or a typedef naming a union lets a
prototyped call pass an argument of a member's type as the union, selecting
the member as Clang does; a union with no member, a floating or vector first
member, or a member of another size or a stricter alignment ignores the
attribute with Clang's warning, as do the positions where it names no union
definition. On System V such an argument takes its first member's registers
and extension, and the whole union's stack slot once they are taken; Win64
passes the whole union.

Where function types meet (a conversion, a redeclaration, `?:`,
`__builtin_types_compatible_p`), a transparent union's parameter matches any of
its members' types and the composite keeps the union, as in GCC and Clang.
glibc declares `getsockname` this way under `_GNU_SOURCE`.

Startup preprocessing uses `PreprocessingOption::{Define,Undefine,Include}`
in `src/configuration.rs`, borrowed by `Context.preprocessing_options`; the
scalar `CompilerConfiguration` remains lifetime-free and `Copy`. CLI spellings
are documented in README. The ordinary directive parser reads an arena-backed
`<command line>` source after predefined macros and before the main input,
reusing structured diagnostics, macro validation and builtin protections.
Definition values split at the first `=`. Both `-D` and `-U` truncate at the
first CR or LF; definition truncation follows GCC. Command-line definitions
enter the ordinary lexer at phase 3;
backslashes cannot splice the next option and trigraph spellings stay literal.
The measured library CLI adapter applies these options before its intervals,
so golden diagnostics exercise the same arena-backed path. All `-D`/`-U`
operations precede all forced includes, even if an
include appeared earlier on argv, matching GCC/Clang startup ordering. Forced
includes use working-directory quoted lookup; the synthetic frame does not
consume the include-nesting limit. `-imacros` is deferred because discarding
its expanded output requires a separate, explicit preprocessor output scope.

`src/target.rs` is the single target seam: scalar/pointer layout, ABI aliases,
wide encoding, va-list representation, record rules and, for MSVC, the
Microsoft ABI's external emission of inline functions. Its `target/` module
contains frozen, ordinary macro definitions. GNU modes receive Clang's unreserved
OS spellings (`linux`, `unix`, `WIN32`, etc.) where Clang emits them; ISO modes
receive only the corresponding reserved forms. GNU Linux and musl share the
data model and the retained target macros; libc-specific distinctions come
from the selected headers, without inventing a musl identity macro. Windows triples supply Clang's MinGW or MSVC OS/ABI
names. This replaces the earlier policy of leaving OS identity undefined.
C99 §7.1.3p1 (printed p. 166; PDF p. 178) reserves implementation names without
changing language grammar. These definitions can be undefined or redefined;
required ISO builtins retain their existing protection.

Char8 atomic lock-free definitions are selected by `Feature::C23Keywords`,
whose acceptance is native C23/C2y only. Clang 23.1.1 defines
`__CLANG_ATOMIC_CHAR8_T_LOCK_FREE` as `2` on all four targets and
`__GCC_ATOMIC_CHAR8_T_LOCK_FREE` as `2` on the Linux and MinGW targets in C23
and GNU23, with neither in C17/GNU17. No other atomic lock-free macro is added
by C23. The GCC 13.2.0 `gcc` and `x86_64-w64-mingw32-gcc` on PATH reject the
`c23`/`gnu23` option names; their supported `c2x`/`gnu2x` modes define the GCC
char8 macro as `2`, while C17/GNU17 omit it. Thus they agree on availability
for the shared GCC spelling. GCC has no Clang spelling and cannot probe the
other Clang target triples. Frozen macro data is retained; no GNU17 char8
capability is advertised. C23 §7.17.1p4 (printed p. 293; PDF p. 306) specifies
the corresponding `ATOMIC_CHAR8_T_LOCK_FREE` header macro.

Run `python scripts/update_target_macros.py --check` to compare all frozen
spellings against the repository's Clang (`-dM -E -x c`, ISO C11 and GNU C17).
The MSVC triple also passes `-fms-compatibility-version=19.33`, the version
bcc's `_MSC_VER` claims: Clang otherwise takes the host's installed Visual C++
version, and macros such as `__STDC_NO_THREADS__` would differ between hosts.
Omit `--check` only when deliberately refreshing the oracle. The canonical Rust
tests independently invoke Clang and compare sets of exact definitions, then
check that every exclusion is documented below. Existing language-mode
builtins are checked separately and are excluded from the target set; this
work does not change their registration or compiler-identity/hosted ownership.
The original 163-definition Linux fixture is retained and every one of its
spellings must still be present. Unsupported semantic/backend capabilities
must not be advertised merely because Clang advertises them.

### Embedded freestanding headers

All twelve public headers are discoverable in all language modes, and each behaves like
Clang's resource header of the same name, whose logic, not text, they follow.
In a hosted translation a header that Clang chains to the C library tests
`__has_include_next` and reads the library's header with `#include_next`
before supplying what remains; `-ffreestanding` skips the C library entirely.
The headers are searched after the `-I`,
`-isystem` and environment directories and before the C library's directories
(the host's when compiling for the host, or `--sysroot`) and `-idirafter`; quoted lookup additionally gives local and
`-iquote` headers priority. `-nostdinc` and `-nobuiltininc` remove the resource
directory. `__has_include` uses the same search.
This follows Clang resource-header availability; use of newer language syntax
still follows the configured extension policy.

| Header | Contents and mode policy |
| --- | --- |
| `float.h` | C99 floating limits; C11 adds true minima, subnormal and decimal-digit macros. `FLT_ROUNDS` is the default round-to-nearest value `1`; `FLT_EVAL_METHOD` is `0` from C99 on (C23 included), as is `__FLT_EVAL_METHOD__` on every target under every GCC and Clang identity: an ordinary macro under GCC's, with GCC's `__FLT_EVAL_METHOD_TS_18661_3__`, and a built-in under the Clang identities, as in Clang 23, which `-dM` does not list, `#undef` removes with a warning, and which has no TS 18661-3 companion. bcc refuses the options that would change it (`-ffp-eval-method=double`, `-mno-sse`). `FLT_ROUNDS` is Clang's `(__builtin_flt_rounds())` under the Clang identities, which reads the rounding mode the program set (the dynamic one, inside a `#pragma STDC FENV_ROUND` scope too, as in Clang 23), and GCC's constant `1` otherwise, which does not follow it (`middle-end.md`, "Dynamic rounding modes" and "Constant rounding modes"). Hosted with `__MINGW32__` or `_MSC_VER` defined, it first reads the C library's `<float.h>` and then replaces its characteristics, as Clang does; it defines GCC's guard `_FLOAT_H___` first, so MinGW-w64's header does not look for GCC's. |
| `iso646.h` | The eleven C alternative operator macros. |
| `limits.h` | Target-derived signed/unsigned limits; long-long limits from C99 onward. `CHAR_MIN` and `CHAR_MAX` are `0` and `UCHAR_MAX` when `__CHAR_UNSIGNED__` is defined (`-funsigned-char`), as in Clang's header. Hosted, it first reads the C library's `<limits.h>` for its POSIX and other additions, defining `_GCC_LIMITS_H_` in GNU modes so glibc does not look for GCC's header, then replaces the integer limits with the target's, as Clang does. `MB_LEN_MAX` is defined only if the C library did not (glibc 16, musl 4, MSVC 5); the fallback is `4`, since bcc's literals are UTF-8 and 4 bytes cover every stateless encoding. Clang's fallback is `1`. |
| `stdarg.h` | `va_list` and the four `va_*` macros in every mode, plus GNU `__gnuc_va_list` and `__va_copy`. After C17 `va_start` takes only the list and leaves any further arguments unevaluated (C23 §7.16.1.4), as GCC 15's and Clang's headers define it; under the Clang identities a third argument is an error, as Clang's builtin takes at most two. Like Clang's, it may be included repeatedly; `__need___va_list`, `__need_va_list`, `__need_va_arg`, `__need___va_copy` and `__need_va_copy` request one part, and each part keeps its conventional guard (`__GNUC_VA_LIST`, `_VA_LIST`). The intrinsic type is an array of one opaque 24-byte, 8-aligned SysV record on Linux, and `char *` on Windows. |
| `stdbool.h` | `__bool_true_false_are_defined`; `bool`, `true`, `false` macros before C23. C23 uses language keywords. |
| `stddef.h` | `size_t`, `ptrdiff_t`, `wchar_t`, `NULL`, `offsetof`; C11 adds `max_align_t`, `__STDC_WANT_LIB_EXT1__` adds `rsize_t`, and after C17 C23's `unreachable()` (§7.21.1) is `__builtin_unreachable()` under the Clang identities and GCC's `(__builtin_unreachable ())` otherwise, unless already defined; C23's `nullptr_t` (§7.21p3) is `__typeof__(nullptr)` from the same modes. Like Clang's, it may be included repeatedly: `__need_size_t`, `__need_ptrdiff_t`, `__need_wchar_t`, `__need_NULL`, `__need_wint_t`, `__need_rsize_t`, `__need_max_align_t` and `__need_offsetof` request one part, as glibc's headers do, and under the Clang identities `__need_unreachable` and `__need_nullptr_t` too (GCC's header knows no such request: it gives the whole header and leaves the macro defined; Clang's takes a `__need_nullptr_t` request in any mode and defines the type only from C23). GCC 13 and 14 also predeclare `nullptr_t` in every mode, without the header (a later `typedef` replaces it, but `int nullptr_t;` at file scope is an error); bcc does not, so before C23 the name is the program's under both identities. Each type keeps its conventional guard (`_SIZE_T`, `_PTRDIFF_T`, `_WCHAR_T`, `_WINT_T`, `_RSIZE_T`, and for `nullptr_t` each header's own: Clang's `_NULLPTR_T`, GCC's `_GCC_NULLPTR_T`), so a definition the C library made first is kept; a requested `NULL` is always restored to `((void *)0)`. As in Clang, `_MSC_EXTENSIONS` also defines vcruntime.h's `_WCHAR_T_DEFINED` guard with `wchar_t`, and `max_align_t` is `double` on the MSVC target (`_M_X64` without `__MINGW32__`), otherwise the GCC-style record, independently of MSVC extension flags. |
| `stdint.h` | All 8/16/32/64 exact, least and fast types, pointer and maximum types, corresponding limits and constant macros; `SIG_ATOMIC`, `SIZE`, `PTRDIFF`, `WCHAR`, `WINT` limits. Hosted, a C library `<stdint.h>` replaces all of these, as with Clang. |
| `stdalign.h` | Like Clang: `alignas`, `alignof`, and the two indicator macros when `__STDC_VERSION__` exists and precedes C23; empty in C89 and C23/C2y. |
| `stdatomic.h` | C11 atomic typedefs, `memory_order`, `atomic_flag`, initialization, fences, lock-free queries and all generic operation macros. Hosted, it defers to a following system header except with `_MSC_VER` in C mode, matching the pinned Clang resource header. C17 marks `ATOMIC_VAR_INIT` deprecated through `#pragma clang deprecated`; `_CLANG_DISABLE_CRT_DEPRECATION_WARNINGS` suppresses that marker. C23 removes `ATOMIC_VAR_INIT` and adds `atomic_char8_t` and `ATOMIC_CHAR8_T_LOCK_FREE`. No `__STDC_NO_ATOMICS__` is defined or interpreted, as in Clang. |
| `stdbit.h` | C23's `<stdbit.h>` (§7.18): `__STDC_VERSION_STDBIT_H__` (`202311L`), `__STDC_ENDIAN_LITTLE__` (1234), `__STDC_ENDIAN_BIG__` (4321), `__STDC_ENDIAN_NATIVE__` (little), the 70 `stdc_*_u{c,s,i,l,ll}` functions and the 14 type-generic macros. Wherever the C library has the header (glibc 2.39 and later, whose macros use the `__builtin_stdc_*` builtins when the compiler has them) it defers to it, freestanding too, as GCC and Clang find it there. Otherwise it declares the functions with external linkage and defines each as a macro over its builtin, converting the argument as the prototype does; the same text is the `<stdbit.h>` of bcc's WASI C library, which defines the functions (`backend/wasm/runtime/stdbit.c`). Elsewhere a call that suppresses a macro needs a C library that defines them. Neither GCC nor Clang ships the header, so for the Clang and clang-cl identities the resource directory has none (`headers::provides`): without a C library's (`-nostdlibinc`), `#include <stdbit.h>` finds no header, as in Clang. |
| `stdckdint.h` | C23's `<stdckdint.h>` (§7.20): `__STDC_VERSION_STDCKDINT_H__` (`202311L`) and `ckd_add`, `ckd_sub` and `ckd_mul`, each `__builtin_{add,sub,mul}_overflow((A), (B), (R))` as in Clang's header; GCC 14's casts the builtin's `bool` result to `_Bool`, which changes neither value nor type. Available in every language mode, as both compilers ship it, and deferring to a hosted C library's header as Clang's does. The MSVC and TCC identities find none (`headers::provides`): TCC 0.9.27 ships none, and MSVC's is unverified, so it stays as it was. Under Clang's rules, a call these macros write refuses an operand or result of plain `char`, `bool`, bit-precise or enumerated type (§7.20.1p3), as Clang does by the macro's name. GCC's rules check it as any call of the builtin (`builtins/overflow.rs`). Pinned by `tests/integration/stdckdint.rs` and the `sema-stdckdint-{clang,gcc}` goldens. |
| `stdnoreturn.h` | Like Clang: `noreturn` and `__noreturn_is_defined` in every mode, retained in C23 despite deprecation. |
| `mm_malloc.h` | Not ISO C; GCC and Clang ship it, and MinGW-w64's `<malloc.h>` includes it. Like Clang's, it includes `<stdlib.h>` and defines `static __inline__` `_mm_malloc` and `_mm_free`: through `__mingw_aligned_malloc` for MinGW-w64, `_aligned_malloc` for the MSVC runtime (from its `<malloc.h>`, unless that defines `_mm_malloc` as a macro), and `posix_memalign`, which it declares (and the interpreter provides), elsewhere. An alignment of 1 uses `malloc`, and a smaller power of two is raised to a pointer's alignment. The x86 intrinsic headers (`x86intrin.h`, `x86gprintrin.h`, `emmintrin.h`, `immintrin.h`, `cpuid.h` and their family) are provided; MMX through AVX2, FMA, F16C, SHA, AES, PCLMUL, BMI, RDRAND, RDSEED and the other general-register families compile and run (see [x86 intrinsic headers](#x86-intrinsic-headers-2026-10-30) and [x86 intrinsic families](#x86-intrinsic-families-2026-12-17)). |

Reserved `__builtin_va_arg`, `__builtin_va_start`, `__builtin_va_end`,
`__builtin_va_copy`, `__builtin_va_list` and `__builtin_offsetof` support the
standard headers even with `-pedantic-errors`. The parser uses `parse_gnu` for
intrinsic expression operands; semantic analysis checks va-list operands,
va-arg result types and variadic-function context. Runtime pairing, argument
availability and promoted argument/type agreement remain backend/runtime work.
An `offsetof` member/index path yields a `size_t` integer constant; bit-fields
and invalid paths diagnose.

`#pragma clang deprecated(NAME)` also applies to user-defined macros. Its
optional message is a sequence of adjacent narrow string literals, decoded
like Clang's. Warnings point at the outermost replacement invocation (or the
argument being prescanned), with related expansion and pragma locations;
system-header suppression follows that use location. The mark survives
redefinitions, including identical ones, and is cleared by `#undef`.
Evaluated `#ifdef`, `#ifndef`, `defined`, `#elifdef` and `#elifndef` tests also
warn. Skipped conditional groups do not. This is implementation-defined
pragma behavior under C99 §6.10.6p1, rather than a GNU language-mode feature.

`-pedantic` and `-Wpedantic` select Warn; `-pedantic-errors` selects Deny;
the default is Allow. Later policy flags win. Deny emits an error but keeps
classified tokens available for structured parser recovery. Preprocessor
extensions with their own diagnostics keep their established recovery.

Where no diagnostic pragma governs it, an extension diagnostic's severity is
the command line's as its compiler computes it
(`CompilerConfiguration::clang_extension_severity` and `gcc_pedantic_severity`
in `src/configuration/extension_mapping.rs`). Under Clang's rules, which bcc's
own command line follows, each of `-Wpedantic`, `-Wc11-extensions`,
`-Wc23-extensions`, `-Wc2y-extensions` and `-Wpre-c2y-compat` with its `-Wno-`,
`-Werror=` and `-Wno-error=` forms, and
`-Wno-everything`, sets the mapping of the diagnostics it holds in argv order:
`-Wpedantic` holds the extensions Clang reports only on request, a revision's
group its syntax, and Clang files `#warning` under `-Wpedantic` alone. An
omitted variadic argument is in `-Wvariadic-macro-arguments-omitted`, which
`-Wpedantic`, `-Wc23-extensions`, `-Wgnu`, `-Wgnu-zero-variadic-macro-arguments`,
`-Wpre-c23-compat` and `-Wc++20-extensions` hold, and a typedef redefinition
before C11 is a warning by default in `-Wtypedef-redefinition` alone.
`-Wvariadic-macros` holds variadic macros before C99 and named ones, which
`-Wpedantic` holds too, and `__VA_OPT__` outside a variadic macro, a warning by
default. bcc reads the forms of `-Wgnu` and the other groups that hold an
omitted variadic argument for that diagnostic only, and its own command line
warns that each is only partly implemented (`-Wunknown-warning-option`), as it
does for GCC's `-Wlong-long`, `-Wdeclaration-after-statement` and `-Wvla`
under GCC's identity; an option it does not apply under its identity's rules,
such as GCC's `-Wvla` under Clang's, is unknown. A command-line `-WX`
keeps an earlier `-Werror=X`, and `-Wno-error=X` keeps `-Werror` from X for
good. `-pedantic` and `-pedantic-errors`, wherever they appear, raise what no
option turned off to a warning or an error, `-Wno-error=X` capping X at a
warning; then `-w` silences it and `-Werror` makes a warning an error
(`DiagnosticIDs::getDiagnosticSeverity`). The four C23 extensions Clang warns
of by default (below) are warnings by default, which only `-Wc23-extensions`'s
forms reach. Under GCC's rules `-w` silences a pedantic warning first,
`-Werror=pedantic` enables the pedantic warnings, and the last of
`-pedantic-errors`, `-Werror=pedantic` and `-Wno-error=pedantic` classifies
what GCC files under `-Wpedantic`, which its format then names
`[-Werror=pedantic]`. GCC files arithmetic on `void *` or a function pointer
and `sizeof` of either under `-Wpointer-arith`, and variadic macros, named or
before C99, under `-Wvariadic-macros`, which `-Wno-error=pedantic` leaves
errors; and `long long` (`-Wlong-long`), mixed declarations and code
(`-Wdeclaration-after-statement`) and variable length arrays (`-Wvla`) before
C99, binary constants, `__VA_OPT__`, hexadecimal floating constants, `#warning`
and an omitted variadic argument where neither pedantic classification reaches
them; the rest of what its preprocessor reports keeps the extension policy.
Each of GCC's options above keeps its own state (`control_warning_option`):
the last of its `-W`, `-Wno-` and `-Werror=` forms enables it or turns it off,
and without one `-Wpedantic` enables `-Wpointer-arith` and `-Wvariadic-macros`
and `-pedantic` reports the other three before C99; the variadic macro
warnings need `-pedantic` even then. `-pedantic-errors` makes a pedantic
warning an error and `-Werror` a warning, and then the last of the option's
`-Werror=` and `-Wno-error=` forms classifies it, an earlier
`-Werror=pedantic` or `-pedantic-errors` classifying `-Wpointer-arith` and
`-Wvariadic-macros` as errors unless one of their `-W`, `-Wno-` and
`-Werror=` forms came before it. So `-Werror=vla` reports a variable length
array before C99 as an error without `-pedantic`, and
`-Wvariadic-macros -Werror=pedantic` leaves a variadic macro a warning. GCC's
`-Wlong-long`, `-Wdeclaration-after-statement` and `-Wvla` also warn of their
C99 syntax in C99 and later, which bcc does not.
An extension diagnostic's tag names the group its compiler files it under
where bcc models that group (`-Wc11-extensions`, `-Wc23-extensions`,
`-Wc2y-extensions`, `-Wpre-c2y-compat`, `-Wtypedef-redefinition` and
`-Wvariadic-macros` under Clang's rules, the GCC
options above under GCC's), and `-Wpedantic` otherwise; Clang's format writes
`-Werror,` before it on an error, and GCC's names `-Werror=` and the option, or
`-Werror` alone for one GCC files under no option. In the GCC and Clang
formats an omitted variadic argument takes the compiler's words.

`-w` (also `--suppress-warnings`) suppresses warning rendering and warning
counts in every CLI view. Errors remain visible, and so do the
extension-policy errors of syntax a mode does not accept; under the Clang and
GCC identities `-w` also silences the errors `-pedantic-errors` made of
extensions, as both compilers do.

Inline emission follows [GCC's Inline manual](https://gcc.gnu.org/onlinedocs/gcc/Inline.html)
and [its dialect options](https://gcc.gnu.org/onlinedocs/gcc/C-Dialect-Options.html#index-fgnu89-inline).
GNU89 plain `inline` definitions emit an external body, while GNU89 `extern
inline` bodies provide no external definition even if another declaration
omits `inline`. `static inline` retains internal linkage in both modes.
In C99 mode, any file-scope declaration with `extern` or without `inline`
makes the inline body external (C99 §6.7.4p6-7, pp. 112-113; PDF pp. 124-125;
§6.9p5, p. 140; PDF p. 152). Block-scope declarations do not decide this.
The already parsed `gnu_inline`/`__gnu_inline__` attribute selects GNU89
semantics per function even with `-fno-gnu89-inline`; it does not change the
translation-unit predefined macro. `__has_attribute(gnu_inline)` is `1`.
On the Microsoft target, ordinary external inline bodies remain callable
definitions, but unused bodies can be omitted. Inline declarations propagate
forward. An explicit `extern` before the body, including a linked block-scope
declaration, requires its emission. The first explicit file-scope `extern`
after the body also requires emission with `-fms-extensions`. In C99 inline
mode, a later file-scope declaration without `inline`, or with `extern`, can
require emission if all preceding file-scope declarations specified `inline`
without `extern`. Calls, address references, `used`, constructors and destructors
keep the body and its dependencies. An applicable `dllexport` at or before the
body keeps an ordinary MSVC inline definition; an attribute introduced only
after the body remains ignored. Reached MSVC inline bodies use Clang's COMDAT
linkage: `linkonce_odr`, or `weak_odr` once an explicit `extern` or
`dllexport` requests the body, so units that each emit one link to a single
copy. On MinGW only `dllexport` makes an inline body an external `weak_odr`
definition, which may then reference internal functions and define
modifiable static objects. An imported inline body defines nothing, so an
alias may not target it. Explicit `gnu_inline` retains its separate GNU
rules.

MSVC `__forceinline` (Windows SDK `FORCEINLINE`) is `inline` plus
`always_inline` on every target, as in Clang: the definition takes the
inline linkage above (`linkonce_odr`, or `weak_odr` with `extern`, on MSVC;
a C99 inline definition elsewhere, whose `always_inline` body reaches LLVM
as Clang's `available_externally` definition, so a recursive one calls the
external definition at `-O0` as Clang's does), `static __forceinline` stays
internal, and `extern __forceinline` defines the external symbol. `noinline`
still prevails, and `__forceinline` on a redeclaration after the body is
ignored with Clang's warning.

BCC's target selection leaves Microsoft compatibility opt-in; Clang enables
it by default for the MSVC target. Compare inline emission with matching
compatibility flags on both compilers.

MSVC groups are independently opt-in. `-fms-extensions` enables all ten groups;
`-fno-ms-extensions` disables them. Each group has `-fms-NAME` and
`-fno-ms-NAME`; later flags win, including umbrellas.

| NAME | Spellings / behavior | Phase |
| --- | --- | --- |
| `declspec` | `__declspec(...)` | parser |
| `int-types` | `__int8`, `__int16`, `__int32`, `__int64`; the integer constant suffixes `i8`, `i16`, `i32` and `i64` (or `I`), after an optional `u` or `U`, which give `i64` and `ui64` the types of `ll` and `ull`, and the narrower ones `int`'s or `unsigned int`'s (Clang gives `i8` and `i16` `char`'s and `short`'s) | parser; preprocessor (suffixes) |
| `calling-conventions` | `__cdecl`, `__stdcall`, `__fastcall`, `__vectorcall`, `__thiscall` | parser |
| `type-qualifiers` | `__ptr32`, `__ptr64`, `__unaligned`, `__w64`, `__sptr`, `__uptr` | parser |
| `inline` | `__forceinline`; GNU `__inline` also available independently | parser |
| `seh` | `__try`, `__except`, `__finally`, `__leave` | parser |
| `asm` | `__asm`, `_asm` blocks | parser |
| `pragma` | `__pragma(...)` preprocessing operator | preprocessor |
| `anonymous-structs` | anonymous tagged struct/union members | parser |
| `va-args` | empty `__VA_ARGS__` comma elision | preprocessor |

Example: `bcc-rust -std=c89 -pedantic -fms-extensions -fno-ms-seh input.c`.
Invalid standard values produce the exact clang-style error and thirteen
notes (deprecated aliases are accepted but omitted from the notes).

## Configuration model

`src/configuration.rs` owns the value object. `CStandard` is ordered
chronologically (C89 and C90 are the same value; C95 distinguishes amendment 1).
`LanguageMode` pairs a standard with a GNU bit. `MsvcFeature` uses an
independent ten-bit set. All phases read the single configuration through
`Context.configuration`.

`Feature::ALL` and `Feature::origin()` are the canonical feature vocabulary.
`configuration.accepts(feature)` is a precomputed bit test describing whether
the spelling or construct may be consumed, including as an extension;
`is_native(feature)` is a second bit test describing native availability. Both
describe the target contract, **not implementation completion**. Constructors
and builders recompute the bitsets once; there is no per-token string matching
or global configuration. `ImplicitInt` has a `FeatureOrigin::Removed` origin:
native before C99 and reported afterward as a C89 feature removed in C99.
`Trigraphs` ceases to be native in C23 through a dedicated derivation case.

`Context::report_extension(feature, spelling, source_vectors)` in
`translation_phases/extension.rs` is the shared emitter;
`report_extension_since(spelling, FeatureOrigin, source_vectors)` is its
explicit-origin form. Native standard features emit nothing; otherwise Allow
emits nothing, Warn emits a warning, and Deny emits an error. Messages are
`'SPELLING' is a C11 extension`, `'SPELLING' is a C89 feature removed in C99`,
`'SPELLING' is a GNU extension`, or `'SPELLING' is an MSVC extension`.
GNU/MSVC constructs remain non-ISO under pedantic flags even when enabled. The
diagnostic retains provenance through preprocessor compaction and the ordinary
FIFO renderer.

`KeywordTokenType::classify(id, configuration)` is the **only** keyword
classifier. `ALL` lists the canonical parser kinds; an explicit alias table
gives each alternate spelling its keyword, mode gate and diagnostic origin, and
its spellings (`ALIASES`) follow `ALL` in the reserved interner prefix.
`KeywordClassification` returns the canonical kind, original static spelling,
and optional origin. C99 keyword IDs are stable. New grammar consumes these
kinds rather than adding a second spelling classifier, and parser consumers keep
the original tokens for spelling and provenance.

The typed adapter, `Context::report_extension_diagnostic`, retains the phase's
specific message, labels, notes and help. It shares native-feature suppression
and system-header handling with the generic emitter; non-accepted features
remain hard errors. `DiagnosticPolicy` and `policy_severity` also govern constraint
and quality diagnostics: variadic marker misuse, macro redefinition and empty
member declarations warn by default and become errors under Deny. Object-like
macro-generated defined remains a warning under Deny, matching Clang's
-Wexpansion-to-defined; function-like expansion uses the normal extension policy.
Strict C99+ implicit old-style parameters retain their hard-error baseline.
Unnamed definition parameters are native in C23; the earlier semantic fallback
now warns by default and is promoted under Deny, matching Clang and avoiding
duplicate reports from the parser.

`KeywordClassification` also records whether the written assembly introducer is
the ambiguous reserved __asm alias. Grammar owners use that metadata to choose
GNU parentheses or MSVC instructions/blocks. __has_builtin queries the builtin
registry (`src/builtins.rs`): a keyword form is advertised where `classify`
makes its spelling a keyword, an ordinary-call spelling by its naming policy.

## Feature matrix

ISO columns give revision availability: `Y` means native and `-` means not
native. GNU modes use the same ISO revision and additionally make GNU-origin rows
native; MSVC-origin rows become native when their flag is enabled. The
acceptance column describes the gate: `extension` accepts reserved or
unambiguous syntax in older modes with a policy diagnostic, `native` accepts the
spelling only where it is native, `GNU earlier` also accepts it in older GNU
modes, `+ Clang` and `+ GCC/Clang` also under those compilers' personalities in
every mode, and `MS flag` requires its independent flag. `Trigraphs` is special: it
is accepted only in strict C89 through C17. Every row is implemented with its
mode gate and policy diagnostics (`Imaginary` reports an unsupported type); a
`Y` promises no semantic checks, target support, or code generation.

| Feature (`Feature` variant) | C89 | C95 | C99 | C11 | C17 | C23 | C2y | Acceptance | Phase |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Digraphs | - | Y | Y | Y | Y | Y | Y | C95+ / GNU earlier | lexer/preprocessor |
| LineComments | - | - | Y | Y | Y | Y | Y | GNU earlier | lexer/preprocessor |
| Trigraphs | Y | Y | Y | Y | Y | - | - | strict through C17 | lexer/preprocessor |
| UnicodeLiteralPrefixes | - | - | - | Y | Y | Y | Y | native; GNU C99 under the GCC identity | lexer/preprocessor |
| Utf8CharacterConstants | - | - | - | - | - | Y | Y | native | lexer/preprocessor |
| DigitSeparators | - | - | - | - | - | Y | Y | native | lexer/preprocessor |
| BitIntSuffixes | - | - | - | - | - | Y | Y | native | lexer/preprocessor |
| BinaryConstants | - | - | - | - | - | Y | Y | GNU earlier | lexer/preprocessor |
| Elifdef | - | - | - | - | - | Y | Y | GNU earlier + Clang | lexer/preprocessor |
| WarningDirective | - | - | - | - | - | Y | Y | GNU earlier + GCC/Clang | lexer/preprocessor |
| Embed | - | - | - | - | - | Y | Y | GNU earlier + Clang | lexer/preprocessor |
| HasInclude | - | - | - | - | - | Y | Y | GNU earlier | lexer/preprocessor |
| HasEmbed | - | - | - | - | - | Y | Y | GNU earlier | lexer/preprocessor |
| HasCAttribute | - | - | - | - | - | Y | Y | GNU earlier | lexer/preprocessor |
| VaOpt | - | - | - | - | - | Y | Y | GNU earlier | lexer/preprocessor |
| OctalPrefix | - | - | - | - | - | - | Y | native | lexer/preprocessor |
| DelimitedEscapes | - | - | - | - | - | - | Y | native | lexer/preprocessor |
| HexFloats | - | - | Y | Y | Y | Y | Y | extension | lexer/preprocessor |
| VariadicMacros | - | - | Y | Y | Y | Y | Y | extension | lexer/preprocessor |
| OmittedVariadicArguments | - | - | - | - | - | Y | Y | extension (MS exception) | preprocessor |
| PreprocessorComma | - | - | - | - | - | - | - | extension | preprocessor |
| MacroExpandedDefined | - | - | - | - | - | - | - | extension (object-like warning baseline) | preprocessor |
| QuotedHeaderBackslash | - | - | - | - | - | - | - | extension | preprocessor |
| UnnamedDefinitionParameters | - | - | - | - | - | Y | Y | extension (warning fallback) | parser/semantic analysis |
| InterchangeFloatTypes | - | - | - | - | - | Y | Y | `gcc` identity or `-ffloatn-types` | lexer/parser/semantic analysis |
| Float16 | - | - | - | - | - | Y | Y | `gcc` and `clang` identities | lexer/parser/semantic analysis |
| BFloat16 | - | - | - | - | - | - | - | `gcc` and `clang` identities (GNU native) | lexer/parser/semantic analysis |
| Fp16 | - | - | - | - | - | - | - | `clang` identities (GNU native) | parser/semantic analysis |
| EmptyMacroArguments | - | - | Y | Y | Y | Y | Y | extension | lexer/preprocessor |
| Inline | - | - | Y | Y | Y | Y | Y | GNU earlier | parser |
| Restrict | - | - | Y | Y | Y | Y | Y | native | parser |
| Bool | - | - | Y | Y | Y | Y | Y | extension | parser |
| Complex | - | - | Y | Y | Y | Y | Y | extension | parser |
| Imaginary | - | - | Y | Y | Y | Y | Y | extension | parser (unsupported-type diagnostic) |
| ImplicitInt | Y | Y | - | - | - | - | - | extension | parser |
| MixedDeclarations | - | - | Y | Y | Y | Y | Y | extension | parser |
| ForDeclarations | - | - | Y | Y | Y | Y | Y | extension | parser |
| ForNonVariableDeclarations | - | - | - | - | - | Y | Y | extension | semantic analysis |
| ArrayParameterSyntax | - | - | Y | Y | Y | Y | Y | extension | parser |
| DesignatedInitializers | - | - | Y | Y | Y | Y | Y | extension | parser |
| CompoundLiterals | - | - | Y | Y | Y | Y | Y | extension | parser |
| FlexibleArrayMembers | - | - | Y | Y | Y | Y | Y | extension | parser |
| LongLong | - | - | Y | Y | Y | Y | Y | extension | parser |
| TrailingEnumComma | - | - | Y | Y | Y | Y | Y | extension | parser |
| OldStyleFunctionDeclarators | Y | Y | Y | Y | Y | - | - | native through C17 | parser |
| StaticAssert | - | - | - | Y | Y | Y | Y | extension | parser |
| Generic | - | - | - | Y | Y | Y | Y | extension | parser and sema |
| Alignas | - | - | - | Y | Y | Y | Y | extension | parser, sema, lowering |
| Alignof | - | - | - | Y | Y | Y | Y | extension | parser |
| Noreturn | - | - | - | Y | Y | Y | Y | extension | parser |
| ThreadLocal | - | - | - | Y | Y | Y | Y | extension | parser, sema, lowering |
| Atomic | - | - | - | Y | Y | Y | Y | extension | parser, sema, lowering, interpreter, LLVM |
| AnonymousAggregates | - | - | - | Y | Y | Y | Y | extension | parser |
| TypedefRedefinition | - | - | - | Y | Y | Y | Y | extension | semantic analysis |
| C23Keywords | - | - | - | - | - | Y | Y | native | preprocessor/parser |
| Attributes | - | - | - | - | - | Y | Y | extension | parser |
| BitInt | - | - | - | - | - | Y | Y | extension | parser |
| DecimalTypes | - | - | - | - | - | Y | Y | extension | parser, sema, lowering, interpreter, LLVM, native |
| EmptyInitializers | - | - | - | - | - | Y | Y | extension | parser |
| EnumUnderlyingType | - | - | - | - | - | Y | Y | extension | parser, sema, lowering, interpreter, LLVM, native |
| AutoTypeInference | - | - | - | - | - | Y | Y | extension | parser |
| Constexpr | - | - | - | - | - | Y | Y | extension | parser, sema, lowering |
| Nullptr | - | - | - | - | - | Y | Y | extension | parser |
| WideEnumerators | - | - | - | - | - | Y | Y | extension | semantic analysis (C23 enumerator types in every revision) |
| Countof | - | - | - | - | - | - | Y | extension | parser |
| IfSwitchDeclarations | - | - | - | - | - | - | Y | extension | parser |
| NamedLoops | - | - | - | - | - | - | Y | extension under GCC's rules; refused before C2y under Clang's | parser, sema, lowering |
| GenericTypeOperand | - | - | - | - | - | - | Y | extension | parser |
| CaseRanges | - | - | - | - | - | - | Y | GNU earlier | parser |
| GnuAttribute | - | - | - | - | - | - | - | extension (GNU native) | parser; sema attribute pass; packed/aligned/scalar mode, transparent_union, cleanup, constructor/destructor, alias, weak, section, used, visibility lowering; vector_size sema |
| GnuAsm | - | - | - | - | - | - | - | extension (GNU native) | parser; sema statement checks; LLVM and native lowering |
| GnuTypeof | - | - | - | - | - | - | - | extension (GNU native) | parser/sema |
| ExtensionMarker | - | - | - | - | - | - | - | extension (GNU native) | parser |
| StatementExpressions | - | - | - | - | - | - | - | extension (GNU native) | parser |
| BuiltinVaArg | - | - | - | - | - | - | - | reserved intrinsic in all modes | parser/sema |
| BuiltinOffsetof | - | - | - | - | - | - | - | reserved intrinsic in all modes | parser/sema |
| BuiltinTypesCompatible | - | - | - | - | - | - | - | extension (GNU native) | parser/sema |
| VectorBuiltins | - | - | - | - | - | - | - | extension (GNU native) | shuffle/convert/bitcast and x86 signatures; the shuffles, `__builtin_convertvector` and `__builtin_bit_cast` lower |
| BuiltinChooseExpr | - | - | - | - | - | - | - | extension (GNU native) | parser/sema |
| LabelsAsValues | - | - | - | - | - | - | - | extension (GNU native) | parser, sema, lowering |
| LocalLabels | - | - | - | - | - | - | - | extension (GNU native) | parser, sema, lowering |
| OmittedConditionalOperand | - | - | - | - | - | - | - | extension (GNU native) | parser |
| OneVoidConditional | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis |
| ConstantCompoundLiteral | - | - | - | - | - | - | - | extension (GNU native) | sema, lowering |
| ArrayCompoundLiteral | - | - | - | - | - | - | - | extension (GNU native) | sema, lowering |
| ZeroLengthArrays | - | - | - | - | - | - | - | extension (GNU native) | parser |
| Float128 | - | - | - | - | - | - | - | extension (GNU native) | parser/sema |
| Int128 | - | - | - | - | - | - | - | extension (GNU native) | parser/sema |
| AutoType | - | - | - | - | - | - | - | extension (GNU native) | parser |
| GnuAlternateKeywords | - | - | - | - | - | - | - | extension (GNU native) | parser |
| AlignofExpression | - | - | - | - | - | - | - | extension (GNU native) | parser |
| VoidExpressionReturn | - | - | - | - | - | - | - | GNU only | semantic analysis |
| RealImag | - | - | - | - | - | - | - | extension (GNU native) | parser/sema |
| GnuDesignators | - | - | - | - | - | - | - | extension (GNU native) | parser, sema, lowering |
| UnionCasts | - | - | - | - | - | - | - | extension (GNU native) | sema, lowering |
| EmptyStructs | - | - | - | - | - | - | - | extension (GNU native) | parser |
| ExtraSemicolons | - | - | - | - | - | - | - | extension (GNU native) | parser |
| NestedFunctions | - | - | - | - | - | - | - | extension (GNU native) | parser |
| ImaginaryConstants | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| EscapeCharacter | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| DollarIdentifiers | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| NamedVariadicMacros | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| GnuVaArgs | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| IncludeNext | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| IdentDirective | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| Counter | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| HasAttribute | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| HasBuiltin | - | - | - | - | - | - | - | extension (GNU native) | lexer/preprocessor |
| SignBitShifts | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis |
| FlexibleArrayExtensions | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis |
| FlexibleArrayInitializers | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis, lowering |
| ConstantFolding | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis |
| VoidPointerArithmetic | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis, lowering |
| SameTypeCasts | - | - | - | - | - | - | - | extension (GNU native) | semantic analysis |
| MsDeclspec | - | - | - | - | - | - | - | MS flag | parser |
| MsIntTypes | - | - | - | - | - | - | - | MS flag | parser |
| MsCallingConventions | - | - | - | - | - | - | - | MS flag | parser |
| MsTypeQualifiers | - | - | - | - | - | - | - | MS flag | parser |
| MsInline | - | - | - | - | - | - | - | MS flag | parser |
| MsSeh | - | - | - | - | - | - | - | MS flag | parser |
| MsAsm | - | - | - | - | - | - | - | MS flag | parser |
| MsPragma | - | - | - | - | - | - | - | MS flag | lexer/preprocessor |
| MsAnonymousStructs | - | - | - | - | - | - | - | MS flag | parser |
| MsVaArgs | - | - | - | - | - | - | - | MS flag | lexer/preprocessor |

The following vocabulary entries retain the established diagnostic contracts:

- `OldStyleFunctionDeclarators` has origin `Removed { since: C89, removed: C23 }`.
  Identifier-list (K&R) declarators are accepted without an extension diagnostic
  through C17, in ISO and GNU modes. C23/C2y reject them under every policy,
  including GNU dialects, with the existing hard prototype-list error. Parsing
  retains the identifier-list shape for recovery. C99 §6.7.5p1 (printed p. 114;
  PDF p. 126) contains this grammar; C23 §6.7.7.1p1 (printed pp. 126-127;
  PDF pp. 139-140) removes it. The specialized error is retained pending the
  later diagnostic-helper follow-up.
- `OmittedVariadicArguments` has C23 origin and is accepted in every mode.
  Before C23, Allow is silent, Warn emits the existing `MissingVariadicArgument`
  warning, and Deny emits that specialized error, for ISO and GNU dialects.
  `MsVaArgs` exempts omitted arguments from that diagnostic independently of
  the revision. C23/C2y are silent. This covers direct calls, nested replacement
  rescanning and preprocessing-expression expansion. C99 §6.10.3p4 (printed
  p. 151; PDF p. 163) requires more arguments than named parameters;
  C23 §6.10.5p4 (printed p. 178; PDF p. 191) requires at least as many.
- `__func__` has its predefined declaration in C99
  (§6.4.2.2p1, printed p. 52; PDF p. 64). Like Clang 23.1.1, bcc also
  accepts this reserved identifier silently in C89, including `-pedantic-errors`.
  `__FUNCTION__` and
  `__PRETTY_FUNCTION__` are the GNU spellings: they are not a feature row,
  because Clang 23.1.1 reserves both in every `-std` and says nothing about them
  even under `-pedantic`, so bcc accepts them silently in every mode, ISO,
  GNU and every extension policy. Each names a `static const char` array. In C,
  `__FUNCTION__` is the same object as `__func__` (the function's name), and
  `__PRETTY_FUNCTION__` holds the signature as Clang prints it (`void f(int)`,
  `int (*g(void))(char)`; GCC prints only the name in C). A definition
  without a prototype prints `()`, and a typedef name appears as written for
  a parameter or result (`size_t`), but not for an adjusted array
  parameter. Known differences from Clang are an unnamed `struct` parameter
  (`struct (unnamed)`, where Clang adds a source position) and a variable
  length array behind a pointer (`[*]`, where Clang prints the bound
  expression). Outside a function all three are an empty string
  (`top level` for the pretty form) behind the default warning
  `predefined identifier is only valid inside function`, Clang's
  `-Wpredefined-identifier-outside-function`. Clang makes `__FUNCTION__` and
  `__PRETTY_FUNCTION__` keywords, so declaring them is a syntax error there;
  bcc uses a visible declaration of the same spelling in preference.
  The objects are static, so address equality holds as in Clang: all uses of
  `__func__` and `__FUNCTION__` in one function are one object, and so are all
  uses of `__PRETTY_FUNCTION__`; the two objects never compare equal, and no
  object equals a string literal (Clang may merge equal constants, which C
  leaves unspecified). Source: [GCC function names](https://gcc.gnu.org/onlinedocs/gcc/Function-Names.html).
- `ArrayParameterSyntax` has C99 origin and accepts array qualifiers, `static`
  bounds and `[*]` in every mode. C89/C95 report the existing C99-origin
  spellings under Warn/Deny, including GNU modes; C99 and later are silent.
  Parser `__extension__` suppression applies. C99 §6.7.5p1 (printed p. 114;
  PDF p. 126) specifies all three forms.
- A tentative definition with internal linkage and an incomplete type
  (`static const char doc[];`, `static struct S s;`), which C99 §6.9.2p3
  forbids and CPython's `PyDoc_VAR` relies on, follows each compiler. GCC, TCC,
  Clang and clang-cl complete it at the end of the unit: an array that nothing
  completes gets one element and the warning `int a[];` gets, and a tag that
  nothing completes is an error. Clang reports it under `-pedantic`, and
  `-pedantic` makes GCC refuse an array ("array size missing"). `--msvc-mode`
  refuses both, without evidence from a real `cl`.
- `SameTypeCasts` has GNU origin. A cast of a structure or union to its own
  type, qualifiers aside (`(struct S)s`, through typedefs too), gives the
  operand's value as an rvalue, as GCC accepts it ("ISO C forbids casting
  nonscalar to the same type" under -Wpedantic; C99 §6.5.4p2 requires a scalar
  or void type). Warn/Deny report it, `(union U)u` included, as GCC and Clang
  do. A cast to another aggregate type stays invalid, the result is not an
  lvalue, and it is no constant initializer of a static object, as in GCC.
- `UnionCasts` has GNU origin. Semantic analysis reports a cast whose type is
  a union type, through a typedef or qualified too, once the operand's type
  matches a member's, at the cast's `(` as GCC 14 and Clang 23 do. A cast to a
  pointer to a union (`(union U *)p`) is an ordinary pointer conversion, and an
  operand no member matches is refused without the extension report. GCC files
  it under `-Wpedantic` ("ISO C forbids casts to union type") and Clang under
  `-Wgnu-union-cast` ("cast to union type is a GNU extension"); bcc names
  `-Wpedantic` under both identities, since it does not model Clang's group.
  An `__extension__` operand, or a declaration or function definition marked
  `__extension__`, silences it and the same-type cast, as in both compilers.
  As a static initializer, whole or inside braces, the cast stores its
  operand in the member and zero in the rest of the union, as if the member
  were initialized in braces, when the operand is a constant that member
  accepts; nested casts to unions and `__extension__` around the cast are
  read through. GCC folds the operand as an expression, not as an
  initializer, so under GCC's rules a compound literal, a comma, a floating
  operation that traps under `-ftrapping-math` and arithmetic between a real
  and a complex operand there are "initializer element is not constant", and
  an undefined or overflowed value has no `-pedantic` report; Clang's rules
  accept all of them. GCC also takes the cast as constant only when the
  operand it parsed was (`TREE_CONSTANT` in `build_c_cast`). So it refuses a
  `?:` whose operands are not all integer constant expressions, which GCC
  folds as it builds them, a comparison of floating or complex operands, and a
  `&&` or `||` with an operand that is no integer constant, unless a
  conversion to another type folds the `?:` (`(int)(1 ? 1.0 : 2.0)`). Those
  three refusals belong to GCC's identity alone: TCC's and MSVC's, which
  take GCC's rules here, judge only the folded operand. GCC
  also matches no bit-field narrower than its
  declared type; Clang matches it and stores the operand whole. A cast
  selected by a constant `?:` and a C23 `constexpr` object a cast
  initializes are still refused, though both compilers accept them.
- `ArrayCompoundLiteral` has GNU origin: an array initialized by a compound
  literal of its type, as "Arrays initialized by array compound literals"
  below describes. Only the Clang identity reports it under `-pedantic`;
  GCC reports the static object's `ConstantCompoundLiteral` instead.
- `ConstantCompoundLiteral` has GNU origin. A compound literal of a static
  object's own type as its whole initializer is accepted as if its braced
  list were written in its place, when every value the literal stores is a
  constant its destination accepts: a structure or union, or a scalar of a
  compatible type, qualifiers aside (`static int x = (int){3};`). As GCC's
  folder removes them, the literal may sit inside parentheses,
  `__extension__`, `*&` and the operand `_Generic` or
  `__builtin_choose_expr` selects and, outside braces, inside an outermost
  cast to the object's own type, casts within it through types that keep
  every value of that type (`(double)((double){0x1p20})`,
  `(int)(long)(unsigned)(int){3}`), and the operand a `?:` of the object's
  type with a constant condition selects. GCC never folds away the
  implicit conversion to the object's type, so `static int x =
  (unsigned)(int){3};` and `static float f = (double)(float){1};` stay
  non-constant. A cast takes its type's main variant (GCC's
  `build_c_cast`), and a pair of conversions folds away only to an operand
  of exactly that type, so inside a cast or `?:` the literal must have
  exactly the outermost one's type: written without a typedef name,
  qualifiers or `_Atomic`, and not an enumeration where the cast is its
  integer type (`(int)(I){3}`, `(int)(const int){3}` and `(int)(enum
  E){A}` stay non-constant). Without a cast the literal's type need only
  be compatible with the object's. Lowering copies the bytes of the
  literal's own initializer. Inside braces GCC takes the value of a bare
  arithmetic literal of any type and converts it to the element's type
  (`static double a[1] = { (int){1} };`), so bcc stores that value. Under the GCC identity Warn/Deny report "'compound literal
  as a constant initializer' is a GNU extension" where GCC says
  "initializer element is not constant [-Wpedantic]"; Clang reports
  nothing, even with `-pedantic-errors`, so the Clang identity does not
  either. Source: [GCC compound
  literals](https://gcc.gnu.org/onlinedocs/gcc/Compound-Literals.html); see
  [Compound literals in constant expressions](#compound-literals-in-constant-expressions-2026-10-28).
- `AlignofExpression` has GNU origin and accepts an expression operand in
  every mode, parenthesized or, as GCC accepts it, not (`_Alignof x`,
  `_Alignof (a)[1]`): every spelling takes `__alignof__`'s operand, a
  parenthesized type name or a unary expression, like `sizeof`. ISO
  `_Alignof` and C23 `alignof` spellings report GNU origin under
  Warn/Deny, including GNU dialects; Allow is silent. Reserved GNU aliases
  retain their exemption, and parser suppression still applies. The source is
  [GCC's alignment extension](https://gcc.gnu.org/onlinedocs/gcc/Alignment.html).
  Keyword availability and spelling checks are independent and unchanged.
  Of a function type it is 1 under GCC's rules and 4 under Clang's, on every
  target; of a function designator, the function's `aligned` attribute
  replaces that (gcc.c-torture/execute/align-3.c).
- `TypedefRedefinition` has C11 origin. Redefining a typedef to the identical,
  non-variably-modified type is accepted in every mode, reported as
  `typedef redefinition` with C11 origin under Warn/Deny before C11 (GNU
  included), and silent under Allow or from C11 onward. Different types and
  variably modified typedefs retain their constraint errors. C11 §6.7p3
  (printed p. 108; PDF p. 126) specifies this exception.
- `ForNonVariableDeclarations` has C23 origin. A for-initializer declaration
  without declarators is accepted in every mode and reported with the existing
  `non-variable declaration in 'for' loop` spelling under Warn/Deny before
  C23, including GNU modes. Allow and C23/C2y are silent. Existing storage-class
  and other semantic constraints remain in force. C99 §6.8.5p3 (printed p. 135;
  PDF p. 147) restricts this position to automatic objects; C23 §6.8.6.1p1-2
  (printed p. 155; PDF p. 168) has declaration syntax without that restriction.
- `VoidExpressionReturn` has GNU origin and requires a GNU dialect. Returning
  a void expression from a void function reports the existing GNU-origin
  `return with a void expression` diagnostic under Warn/Deny and is silent
  under Allow. Every ISO revision retains `VoidReturnValue` as a hard error.
  Returning a non-void value is still an error in GNU modes. C99 §6.8.6.4p1
  (printed p. 139; PDF p. 151) forbids return expressions in void functions;
  [GCC's `c_finish_return`](https://gnu.googlesource.com/gcc/+/refs/tags/basepoints/gcc-13/gcc/c/c-typeck.cc)
  implements the void-expression exception.

`CaseRanges` retains C2y origin ([WG14 N3370](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n3370.htm)),
extending C99 §6.8.1p1 (printed p. 131; PDF p. 143). Like `BinaryConstants`
and `VaOpt`, acceptance is native or GNU: strict pre-C2y modes emit a hard
syntax diagnostic regardless of extension policy or `__extension__` suppression.
They still parse and retain the range and following input. GNU pre-C2y modes
are silent under Allow and report **C2y** origin under Warn/Deny; parser
suppression applies to that policy diagnostic. C2y is silent. There is no
individual GNU feature CLI switch; `-std=gnu*` enables earlier case ranges.
Pinned Clang 23.1.1 accepts them with a C2y warning in both `-std=c17 -pedantic`
and `-std=gnu17 -pedantic`, and silently under `-std=c2y`. bcc's strict rejection
is the maintainer-selected availability gate.

Lexer and preprocessor rows also cover exact prefix and suffix recognition,
`//` in GNU89 pedantic mode, `#elifndef`, `#sccs`, `, ## __VA_ARGS__`, and the
query predicates for builtins grouped under one row; `IncludeNext` also covers
`__has_include_next`. GNU parser rows cover every
GNU attribute position, basic, extended and goto assembly with declarator
assembly labels, GNU range and old-style designators, and syntax-only nested
functions.

## ISO syntax

| Revision | Phase-7 syntax | Left to later analysis |
| --- | --- | --- |
| C89/C90/C95 | Native implicit int; C99-origin mixed blocks, for declarations, designated initializers, compound literals, flexible array members, long long, trailing enum comma, `__func__`, and unambiguous qualified/static/`[*]` array syntax follow Allow/Warn/Deny | Variable bounds need constant evaluation to distinguish VLAs from constant arrays; flexible-member position and object layout |
| C99 | Full C99 grammar; implicit int is retained under `-Wimplicit-int` ([C type-safety permerrors](#c-type-safety-permerrors-2026-11-02)) | Type/name/control-flow constraints listed in the C99 checklist |
| C11/C17 | `_Alignas` expression/type operands, `_Alignof` types (expression operands as a GNU extension), `_Atomic` type/qualifier, `_Generic` associations, `_Noreturn`, `_Static_assert`, `_Thread_local`, anonymous untagged aggregates; `_Alignas` in a plain type name is a constraint error | Alignment validity, storage-class combinations and aggregate layout; atomic eligibility and generic selection are analyzed |
| C23 | All `[[...]]` attribute positions with standard/vendor names and balanced arguments; `bool`/`true`/`false`, `nullptr`, `constexpr`, `typeof`/`typeof_unqual`, message-optional `static_assert`, `alignas`/`alignof`/`thread_local` aliases; labels before declarations and at block end; `{}`; `_BitInt` with signedness; fixed enum underlying specifier-qualifier lists; `auto` type inference, alone or beside another storage class except `typedef`; unnamed definition parameters; ellipsis-only prototypes; empty parameter lists as prototypes; rejected identifier-list declarators; decimal type keywords; compound-literal storage classes | Attribute applicability/meaning, width values and decimal literal support; fixed enumerations are analyzed (see "C23 enumerations"); inferred types and compound-literal storage are analyzed (see "Type inference" and "Compound-literal storage classes") |
| C2y subset | `_Countof` unary expression or parenthesized type; type-controlling `_Generic`; `if`/`switch` declaration headers with an optional following expression; case ranges; `break`/`continue` label | Array/type/count evaluation, selection conversion, range overlap, and named control-target resolution (all analyzed) |

The keyword classifier reports reserved keywords, so parser consumers do not
duplicate keyword-origin diagnostics. Unambiguous grammar-only features report
through the shared emitter and keep their AST under Deny. Non-reserved C23
aliases remain identifiers in earlier strict modes.

New operands, assertions, generic selections, specifier additions and
attributes are immutable arena nodes. `parse_modern` owns their delimiters and
delegates expression and type children to their productions. `parsing/tests/node_sizes.rs` pins node sizes. Inspection
visits every new child, including compound-literal storage, generic default
arms, and fixed enum underlying types.

`AttributeSpecifier` is shared by `[[...]]`, GNU `__attribute__((...))` and
MSVC `__declspec(...)`; `AttributeSyntax` distinguishes them. Each keeps its
balanced original tokens, provenance and recovery state, and attaches at the
same points. An attribute after `*` belongs to that pointer level.

C2y grammar follows WG14 [N3388 selection declarations](https://open-std.org/jtc1/sc22/wg14/www/docs/n3388.htm),
[N3355 named loops](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3355.htm),
[N3260 generic type operands](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3260.pdf),
[N3370 case ranges](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n3370.htm), and the draft `_Countof` grammar implemented in the
[GCC primary implementation patch](https://gcc.gnu.org/pipermail/gcc-patches/2025-May/683845.html).
The C2y octal prefixes and delimited escapes are lexical; see
[Lexical and preprocessing behavior](#lexical-and-preprocessing-behavior).
`if` and `switch` declaration headers compile on every back end: the
declaration runs first, and a header without an expression tests its single
object's value (an array's address), promoted for `switch`; an object whose
value cannot be the condition is the ordinary condition error.

`++` and `--` on a complex operand
([N3259](https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3259.pdf), which
GCC 15 implements) add or subtract one in the real part and keep the
imaginary part, the sign of a zero included, on every back end and under
every identity. Before C2y it is a GNU extension both compilers take, which
`-pedantic` reports in each one's words (GCC 14: "ISO C does not support
'++' and '--' on complex types" under `-Wpedantic`; Clang 23: "'++' on an
object of complex type is a C2y extension" under `-Wc2y-extensions`); in C2y
it is silent, as GCC 15 and
Clang 23 are, under the GCC identity too, as for the other C2y features bcc
takes there. On an `_Atomic` complex operand it is a compare-exchange loop on
the whole object, as compound assignment is (below).

Named `break` and `continue` (N3355) compile on every back end. Semantic
analysis resolves the name to the enclosing iteration or `switch` statement a
label names and records an ordinary `break` or `continue` jump to it, so the
jump releases each variable length array it leaves, a C2y header's included.
The rules follow each compiler:

- Under GCC's rules (GCC 15's tests `c2y-named-loops-*` and
  `gnu*-named-loops-*`) every label in a chain names the statement, `case` and
  `default` labels and attributes included (`l: case 0: m: for`); before C2y
  the syntax is an extension in every dialect. A name in a loop's
  clauses or condition, or in a `switch` condition, is GCC's "refers to a loop
  outside of its body" with its "loop name defined here" note; in a do-while
  condition, after the body, the name is out of force. `continue` naming a
  `switch` is an error with GCC's note, and a name that names nothing gets
  GCC's suggestion of the closest name in force (`best_match`). A nested
  function sees only its own names, and a jump that fails does not count as a
  use for `-Wunused-label`.
- GCC files the diagnostic under GCC 15's `-Wc23-c2y-compat`
  (`pedwarn_c23`), in its words: "ISO C does not support 'break' statement
  with an identifier operand before C2Y". In C2y it warns only when that
  option is given; before C2y it is a pedantic diagnostic named
  `-Wpedantic`, which `-Wno-c23-c2y-compat` turns off even under
  `-pedantic-errors`. bcc has none of GCC's other `-Wcxx-cyy-compat`
  groups, and files no other C2y syntax under this one, so the option warns
  that it is only partly implemented.
- Under Clang's rules (Clang 23) only the label right before the statement,
  attributes aside, names it; the syntax before C2y is the error "named
  'break' is only supported in C2y" in every dialect (Clang ignores
  `-fnamed-loops`), and the messages are Clang's. Clang marks the label used
  even when the jump fails.
- GCC's `-Wimplicit-fallthrough` and its `-Wreturn-type` follow the jump to the
  named statement. Clang 23's control-flow graph takes a named jump for a plain
  one of the innermost loop or `switch` (`CFGBuilder::VisitBreakStmt` reads no
  label) though its code generation jumps to the named statement, so under
  Clang's rules `-Wreturn-type`, `-Wimplicit-fallthrough` and the
  uninitialized-variable warnings read it as Clang's graph does.
- Clang's emission model folds no constant `switch` around a named jump.
- OpenMP's rules for named loops are not modelled.

### C2y diagnostics under Clang's rules

Clang 23 reports the C2y syntax it takes before C2y under `-Wpedantic` and
`-Wc2y-extensions`, an extension group that `-pedantic` raises and that
`-Wc2y-extensions` turns on alone, and in C2y under `-Wpre-c2y-compat`, a
compatibility warning off by default that only that option or
`-Weverything` turns on and `-pedantic` does not reach. bcc does so under
Clang's rules, in Clang 23's words (measured with `-std=c23`,
`-std=c23 -pedantic`, `-std=c2y` and `-std=c2y -Wpre-c2y-compat`):

| Syntax | Before C2y, under `-pedantic` | In C2y, under `-Wpre-c2y-compat` |
| --- | --- | --- |
| `_Countof` | `'_Countof' is a C2y extension` | `'_Countof' is incompatible with C standards before C2y` |
| `_Generic` with a type operand | `passing a type argument as the first operand to '_Generic' is a C2y extension` | `... is incompatible with C standards before C2y` |
| case ranges (GNU modes; strict modes refuse them, above) | `case ranges are a C2y extension` | `case ranges are incompatible with C standards before C2y` |
| imaginary constants | `imaginary constants are a C2y extension` | `imaginary constants are incompatible with C standards before C2y` |
| `__COUNTER__` | `'__COUNTER__' is a C2y extension` | `'__COUNTER__' is incompatible with standards before C2y` |
| `++`/`--` on a complex operand | `'++' on an object of complex type is a C2y extension` | none (Clang 23 has one; bcc does not report it) |
| `0o17` | refused (above) | `octal integer literals are incompatible with standards before C2y` |
| `\x{41}`, `\o{101}` | refused | `delimited escape sequences are incompatible with C standards before C2y` |
| `if`/`switch` declarations | `'selection declaration' is a C2y extension` (Clang 23 has no such syntax) | none |
| named `break`/`continue` | the error above | none, as in Clang 23 |

A pragma naming `-Wc2y-extensions` reaches the extension diagnostics above as
it reaches C23's, and the latest pragma naming `-Wpre-c2y-compat` or
`-Weverything` classifies the compatibility warnings, which a system header
withholds as it withholds every warning (both pinned by Clang 23 matrices,
`clang_c2y_pragmas.matrix` and `clang_pre_c2y_pragmas.matrix`). Clang's own
other C2y diagnostics are not modelled: an
incomplete type in a `_Generic` association (bcc refuses it), `alignof` of an
array of unknown size, octal and delimited escapes before C2y (Clang takes
both, the latter under `-Wdelimited-escape-sequence-extension`), and the
compatibility warning of an octal constant in `#if`. Under GCC's rules every
one keeps GCC's `-Wpedantic` and its words: GCC 14 has no C2y mode, and
bcc's GCC identity is silent in C2y.

## GNU syntax

Reserved GNU spellings parse in every mode; the extension policy chooses
Allow/Warn/Deny without discarding the AST. Non-reserved `asm` and `typeof` are
keywords only in GNU modes, except that `typeof` is native from C23; before C23
it reports a GNU origin. C2y case ranges keep their ISO origin.

A translation unit with no external declaration, which C99 §6.9p1 does not
allow, compiles in every mode, as in GCC, Clang and TCC (a source whose text
is all conditioned out is common). `-pedantic` reports it as a warning and
`-pedantic-errors` as an error, in GCC's words ("ISO C forbids an empty
translation unit [-Wpedantic]") or, under Clang's rules, Clang's ("ISO C
requires a translation unit to contain at least one declaration
[-Wempty-translation-unit]").

`__int128` and `unsigned __int128` now have real semantic integer types on
all four x86-64 targets: 16-byte size/alignment and rank above `long long`.
Reserved builtin typedef names `__int128_t` and `__uint128_t` are present
without a header and are not macros. `__SIZEOF_INT128__` is 16 in every
frozen target snapshot, regenerated by `scripts/update_target_macros.py`.
The existing GNU extension policy diagnoses the keyword under `-pedantic`;
`__extension__` suppresses it. Typedef spellings do not add keyword diagnostics.
Literals still select standard types through `long long`; there is no 128-bit
suffix, matching [GCC's integer extension](https://gcc.gnu.org/onlinedocs/gcc/_005f_005fint128.html).
Preprocessor arithmetic remains the target's 64-bit intmax/uintmax model
(C99 §6.10.1p4, printed p. 148; PDF p. 160).

`__thread` is a reserved GNU alternate spelling of `_Thread_local`, a keyword
in every mode, as in GCC and Clang ([GCC Thread-Local
Storage](https://gcc.gnu.org/onlinedocs/gcc/Thread-Local.html)). No
pedantic policy reports it, in any revision, as GCC and Clang report none;
Clang's separate pedantic warning for `__thread` written before `static`
or `extern` is not reproduced. The three spellings mean the same storage
class, but `__thread` beside `_Thread_local` or `thread_local` is an error and
the same one repeated is a repeated-specifier warning, as in Clang. With
`static` or `extern` only (and `auto` from C23), thread storage obeys C11
§6.7.1p2-4 (C23 (N3220) §6.7.2p2-3): parameters and functions reject it, a
block-scope object needs `static` or `extern`, and every declaration of the
object agrees. A thread-local object's address is no address constant (C11
§6.6p9), and the objects become thread-local globals. C23 storage-class
specifiers in a compound literal parse, but lowering refuses a `static` one in
a function and any `thread_local` one by name, rather than giving it automatic
or shared storage.
MSVC `__declspec(thread)` (on MinGW, where `__declspec(a)` expands to
`__attribute__((a))`, the attribute `thread`) is the same storage duration
under an attribute's spelling: analysis gives the object thread storage and
applies the function, parameter, block-scope and agreement constraints to it,
so it is never shared silently. The parser's combination checks do not see it.

GNU attributes accept declaration, aggregate, enumerator, pointer, parameter,
nested declarator, array, bit-field, function and label positions from
[GCC Attribute Syntax](https://gcc.gnu.org/onlinedocs/gcc/Attribute-Syntax.html).

[GNU C Extensions](https://gcc.gnu.org/onlinedocs/gcc/C-Extensions.html) and
[GCC Extended Asm](https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html) specify
the vendor grammar. `parse_gnu` owns assembly, builtins and `__label__`
declarations. Assembly nodes keep typed qualifiers, the template literal,
constraint and clobber literals, parsed operand expressions, symbolic names and
goto labels; file assembly and declarator assembly labels have explicit AST
variants. Semantic analysis checks statement-level assembly (constraints,
operand lvalues and constants, clobbers, template references and goto
labels) and retains it for lowering; see
[middle-end.md](middle-end.md#gnu-inline-assembly-2026-10-26). The x86
`x` and `v` constraints ([GCC Machine Constraints](https://gcc.gnu.org/onlinedocs/gcc/Machine-Constraints.html))
take scalars, 16-byte values and vectors of 32 and 64 bytes in `%ymm` and
`%zmm` registers on both back ends, with the `%x`, `%t` and `%g`
modifiers ([x86 Operand Modifiers](https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html#x86-Operand-Modifiers)),
when the function has AVX (32 bytes) or AVX-512F (64 bytes); without it the
operand is GCC's "impossible constraint in 'asm'" or Clang's "invalid
input size for constraint 'x'" (GCC 13.3 drops a dead, non-volatile
statement at `-O2` before checking it; bcc reports it at every level). A
local register variable in `%xmm`, `%ymm` or `%zmm` places its `x` or `v`
operand in that register on both back ends, as an input, an output, a `+`
operand or an input tied to an output, with each identity's refusals of a
register that does not fit the value. For an input tied to an output, the
output's operand (`%0`) is the variable's register too, so after the
statement the register holds the output; Clang at every level and GCC 13.3
at `-O0` leave the input there and put `%0` elsewhere, GCC at `-O1` and
`-O2` does as bcc does in some statements and not in others, and Clang at
`-O1` and `-O2` computes a wrong output in this shape. Only a template that
reads the hard register after writing `%0` sees the difference
(`register float x asm ("xmm3") = in; asm ("…%%xmm3…" : "=x" (out) :
"0" (x));`). The GCC manual guarantees the register only for an operand
whose constraint letter allows it ("Local Register Variables"), so a tie is
at the edge of that guarantee; bcc places the operand there, as for every
other role. When the output is a register variable of the same register as
the tied input (`register float x asm ("xmm3") = 1.5f; register float o asm
("xmm3"); asm ("vaddss %0, %0, %0" : "=v" (o) : "0" (x));`), the two are
still two variables to bcc under either identity: `x` reads 1.5 after the
statement, as with Clang, where GCC 13.3 at every level reads 3, since the
two variables share the register's value. Under GCC's identity bcc also
gives GCC's errors for local register variables a statement puts in one
register twice: two outputs ("invalid hard register usage between output
operands"), an early-clobber output and an input ("... between earlyclobber
operand and input operand") and an output and the input matched to it in
two registers ("... between output operand and matching constraint
operand"), as in GCC's `gcc.dg/pr87600-2.c`; under Clang's they reach
LLVM, as in Clang. The native back end keeps `v` to the
low sixteen registers, refuses `-masm=intel` with inline assembly by name,
and writes Intel file-scope assembly between `.intel_syntax noprefix` and
`.att_syntax`; see
[middle-end.md](middle-end.md#vector-operands-in-ymm-and-zmm-registers-2026-12-24).
A known
difference: GCC accepts an empty input constraint (`"" (x)`), and GCC and
Clang an empty alternative in one (`",r"`, `"=r,"`); bcc refuses both under
either identity. A declarator
assembly label on a `register` automatic object makes a GNU local register
variable under both identities, as in GCC and Clang: an ordinary object that a
general-register `asm` operand places in the named register. The same label on
a file-scope `register` object makes a GNU global register variable (GCC
manual, "Global Register Variables"), which is that register in every function
of the unit and has no storage, address or initializer. Each identity checks
it as its compiler does: GCC takes any register a variable can live in,
refuses an initializer and an x87 register, and warns for a register a call
may change or two variables name; the bundled Clang 23 takes only `rsp`,
`esp`, `rbp` and `ebp`, of an integer or pointer type of the register's size,
and reports any other register as unsuitable. What is compiled is narrower
(integers and pointers in `%rbx` and `%r12` to `%r15`, and reads of `%rsp`;
a local register variable in a register a global one fixes is refused);
see [middle-end.md](middle-end.md#gnu-global-register-variables-2026-12-10).
Builtins keep their type/expression operands and `__builtin_offsetof`
member paths. Statement expressions, local labels, label addresses, computed
goto, omitted conditional operands, GNU initializers and nested definitions
also have inspectable syntax nodes.

`__extension__` suppresses extension diagnostics for keyword, grammar and
numeric-constant tokens within its expression or declaration, including a
function body or a parameter, except, under Clang's rules, a label at the end of
a block or before a declaration, `_Static_assert` without a message, an
unnamed parameter in a definition, a typedef redefinition before C11 and plain
`_Complex`, which Clang warns of by default
(`DiagnosticIDs::getDiagnosticSeverity` silences only an extension diagnostic
that is off by default). In semantic analysis an `__extension__` operand, and
a declaration, member declaration, `_Static_assert` or function definition
whose specifiers it marks, silence what only `-pedantic` reports; see
[`__extension__`](#__extension__) for the reports and the matrix. Suppression ends at the
owning production's boundary; later unsuppressed occurrences, including ones
from macro expansions, keep their diagnostics. Nested functions isolate
typedef, label and switch state; under
the Clang identity a function definition in a block is the error "function
definition is not allowed here", as in Clang (TCC's and MSVC's identities give
"cannot use local functions" and C2601 "local function definitions are
illegal"), and under GCC's identity it is a GNU nested function that code
generation supports (`middle-end.md`, "GNU nested functions"), which `auto`
may declare ahead of its definition. GNU empty
structures and unions remain complete syntax under every policy.
An extra `;` between external declarations or between members, such as the
one an empty macro like the Windows SDK's `DEFINE_ENUM_FLAG_OPERATORS(T);`
leaves behind in C, declares nothing; GCC and Clang accept it in every mode and
report it only when pedantic. A translation unit holding only such a `;` is not
empty, as in Clang.

### `__extension__`

GCC reads the operand of `__extension__`, and the declaration, member
declaration or function definition it leads, with `pedantic`,
`warn_pointer_arith`, `warn_long_long`, `warn_overlength_strings` and the
`-Wc90-c99-compat` family cleared (`disable_extension_diagnostics` in
`c-parser.cc`), so whatever asks those flags there is silent: the
`-Wpedantic` and `-Wpointer-arith` reports, and the errors GCC gives only
while it is pedantic. Clang ignores, inside the same syntax, every extension
diagnostic that is off by default, whatever option enabled it
(`DiagnosticIDs::getDiagnosticSeverity`), and keeps the ones it warns of by
default. Neither compiler silences an ordinary warning (`-Wpointer-sign`,
`-Wcompare-distinct-pointer-types`, excess initializers, GCC's `-Wmain`).

GCC clears the flags themselves, so an option it clears is silent there
however it was turned on before: `-Werror=pointer-arith`,
`-Werror=long-long`, `-Werror=pedantic` and `#pragma GCC diagnostic error`
naming any of them ahead of the `__extension__` change nothing inside it,
and `-Wformat`'s pedantry asks `pedantic` too. GCC saves the flags as it
clears them and restores what it saved where the operand or the marked
construct ends (`restore_extension_diagnostics`). A pragma inside it that
sets a flag therefore sets it up to that end and no further:

```c
__extension__ void f(void) {
#pragma GCC diagnostic warning "-Wpedantic"
    int inside[] = {};      /* refused: the pragma set the flag */
}
int outside[] = {};         /* accepted: the flag is restored clear */
```

Between such a pragma and the end of its `__extension__`, GCC reports again
what it reports by the flag alone (a zero-length array, `goto *`, arithmetic
on `void *`), but not what it reports about an older standard (a trailing
comma in an enumeration before C99, `long long`), since `__extension__` also
cleared `-Wc90-c99-compat` and its kin, which no pragma sets. After the end
it reports nothing under `-Wpedantic`, though the pragma's class is still in
force, because the flag is clear. A nested `__extension__` saves and
restores in the same way. bcc records the marks the parser reads in a unit
where a pragma sets the flag, and decides by the place of each construct
(`Context::gcc_pedantic_at`).

GCC does not clear `-Wvla` or `-Wdeclaration-after-statement`, which
`pedwarn_c90` reports in every mode whenever the option itself is on, and
otherwise only while GCC is pedantic about C90. So a variable length array
and mixed declarations and code are reported under `-Wvla` or
`-Wdeclaration-after-statement`, under their `-Werror=` forms, and after a
`warning` or `error` pragma naming them, from C99 on as before it and inside
`__extension__` as outside, in GCC's words (`ISO C90 forbids variable length
array`, `ISO C90 forbids mixed declarations and code`). The report is a
pedantic warning, which `-pedantic-errors` makes an error, only before C99
with `pedantic` set; from C99 on and inside `__extension__` it is the plain
warning `-Werror` alone promotes. Under `-pedantic` alone both are reported
before C99 and outside `__extension__` only. `-Wno-vla` and an `ignored`
pragma silence the report everywhere. GCC reports each declaration that
follows a statement directly, and Clang the first one in each block.

Semantic analysis keeps one scope for both forms (`Analyzer::under_extension`):
an operand lasts while its expression is analyzed, and a mark until its
declaration's work is done, a function's body and a member's declarators and
bit-field width included. A report made once that syntax has ended is not
silenced, as in both compilers: the conversion of an operand's value by an
initialization or a `return`, an enumerator's or case label's value, an array
bound, and a structure's flexible array forms, which a marked member does not
silence and a mark on the structure's declaration does.

The matrix was probed on 6 December 2026 with GCC 14.2.0 (Ubuntu
14.2.0-4ubuntu2~24.04.1, `cc1`) and the bundled Clang 23.1.5, under
`-pedantic` and `-pedantic-errors`; GCC 13.3 and Clang 18 agree but for
`_BitInt` (not in GCC 13) and the constructs Clang 18 still refuses. "silent"
is silenced, "kept" is reported as it is unmarked, and "none" means the
compiler does not report the construct at all. An operand cell is "kept"
where the compiler reports after the operand has ended, and empty where the
construct is no expression.
`tests/fixtures/extension_marks/matrix.tsv` holds the sources and counts, and
`scripts/probe_extension_marks.py` reprobes them.

| Report under `-pedantic` | GCC operand | GCC marked | Clang operand | Clang marked |
| --- | --- | --- | --- | --- |
| Arithmetic on `void *` or a function pointer, `sizeof` of `void` or a function, `~` on a complex value, a conditional with one `void` arm, an ordered comparison of a pointer with zero | silent | silent | silent | silent |
| A cast to a union or to the operand's own structure type | silent | silent | silent | silent |
| A function pointer converted to or compared with `void *`: assignment, argument, `==` | silent | silent | silent | silent |
| The same conversion by an initialization or a `return` (the conversion follows the operand) | kept | silent | kept | silent |
| A cast between a function pointer and an object pointer; `__FUNCTION__`, `__func__` before C99, `__builtin_complex` before C99 | silent | silent | none | none |
| A conditional between `void *` and a function pointer | silent | silent | kept (`-Wpointer-type-mismatch`) | kept |
| An ordered comparison of function pointers | silent | silent | kept (`-Wordered-compare-function-pointers`) | kept |
| A variable length array, in any mode | silent; reported where `-Wvla` is on by name | silent; reported where `-Wvla` is on by name | silent | silent |
| Mixed declarations and code, in any mode, in a marked function or an operand's statement expression (a marked declaration after a statement is reported: the mark follows the report) | silent; reported where `-Wdeclaration-after-statement` is on by name | silent; reported where `-Wdeclaration-after-statement` is on by name | silent | silent |
| `-Wformat` pedantry: `%p` with another pointer type, and GCC's `%m` | silent | silent | silent (`%m`: none) | silent |
| Clang's arithmetic on a null pointer | none | none | silent | silent |
| A zero-length array, an enumerator outside `int`, `return` of a `void` expression | kept | silent | kept | silent |
| An enumerator, case label, bit-field width or static assertion folded from arithmetic or from an address | kept | silent | kept | silent |
| GCC's "overflow in constant expression" and its report of a static initializer folded from an undefined shift or an out-of-range conversion; pointers to arrays whose elements differ in qualifiers before C23; a compound literal as a static initializer | kept | silent | none | none |
| A marked member's bit-field width; a marked `_Static_assert` (file scope, block, and under GCC's rules a member, which Clang refuses) | | silent | | silent |
| A forward reference to an enumeration, `_BitInt` before C23 (GCC's report), a flexible array initializer, an array of structures with a flexible array member, a non-variable declaration in `for`, an internal tentative definition of incomplete type | | silent | | silent |
| An array initialized from a compound literal | error | error | kept | silent |
| A typedef redefinition before C11, an unnamed parameter in a definition, plain `_Complex`, a qualified function type, `_Static_assert` without a message | | silent | | kept |
| A structure with a flexible array member nested in a structure | | silent, kept under a marked member | | kept |
| A flexible array member in a union or alone in a structure | | error | | silent, kept under a marked member |
| An empty initializer for an array of unknown size | accepted where the operand encloses the declaration | accepted (an error only while pedantic) | | silent |
| A comma in a static initializer | kept where the operand is the initializer; error where it encloses the declaration (a statement expression) | error (accepted only while pedantic) | `-Wunused-value` | `-Wunused-value` |
| A folded array bound at file scope | kept (see the gaps) | kept | kept | kept |

GCC's two "only while pedantic" rows hold without `__extension__` too: it
refuses `int x = (1, 2);` unless `-pedantic` is given, and accepts
`int a[] = {};` silently unless it is. Both ask the `pedantic` flag, the
variable of `-Wpedantic`, not whether its reports are shown:

- The command line sets the flag with `-pedantic`, `-Wpedantic`,
  `-pedantic-errors` and `-Werror=pedantic` and clears it with
  `-Wno-pedantic`, the last one winning.
- `#pragma GCC diagnostic warning` or `error` naming `-Wpedantic` sets it;
  `ignored` and `pop` change only how the reports are classified. So after
  `ignored "-Wpedantic"` under `-pedantic` GCC takes the comma silently and
  still refuses the empty array, and after `push`, `warning "-Wpedantic"`,
  `pop` without `-pedantic` it does the same. The same holds for `-Wvla` and
  `-Wdeclaration-after-statement`: a popped `error "-Wvla"` leaves the
  option on and its report a warning.
- The command line's `-pedantic-errors` and `-Werror=pedantic` also class
  the reports as errors, which a later `-Wno-pedantic` does not undo. Once a
  popped pragma has set the flag again, GCC makes the `-Wpedantic` reports
  as those errors.
- `__extension__` saves the flag, clears it while GCC reads its operand or
  the declaration it marks, and restores it after. The two decisions follow
  whatever encloses the initializer: a marked declaration, a marked function
  around it, or an operand that is a statement expression holding the
  declaration. An operand that is the initializer itself has ended when GCC
  checks the initializer. A pragma inside the `__extension__` sets the flag
  up to its end.

Which initializers GCC takes for their comma follows the tree its folder
leaves (`digest_init` in `c-typeck.cc`). It takes the initializer, with the
report, where that tree is a comma expression itself, has the object's own
type (qualifiers aside), holds only constants, and is not an element of a
braced list:

- A conversion moves into the comma, so a cast over it keeps it at the
  head: `long x = (long)(1, 2);` is taken like `long x = (1, 2L);`, and
  `long x = (1, 2);` and `int x = (1, 2L);` are refused, since GCC looks for
  the comma before it converts. This holds for casts to integer, enumerated,
  floating, complex and pointer types, for casts that change nothing, and
  for unary `+`.
- From C99 on GCC marks a comma of integer constants and then leaves every
  operator over it unfolded: `int x = (1, 2) + 0;` and
  `int x = 1 ? (1, 2) : 3;` are refused. Any other comma moves out of the
  operator, so `double x = (1, 2.0) + 0;`, and before C99
  `int x = (1, 2) + 0;`, are taken.
- `!`, a comparison with zero and a cast to `_Bool` ask whether the comma is
  nonzero, which is no comma: `_Bool x = (_Bool)(1, 2);` and
  `int x = !(1, 2);` are refused, while `_Bool x = (1, (_Bool)2);` is taken.
  GCC answers the question once a conversion to another arithmetic type
  builds the comparison again, so `long x = !(1, 2);`,
  `int x = (_Bool)(1, 2);` and `double x = (double)!(1, 2);` are taken
  without `-pedantic` too, with "initializer element is not a constant
  expression" under it. Over a comma it did not mark, GCC answers at once
  where the value is a nonzero constant: `int x = !(y, 2);` is taken.
- A pointer behind the comma is taken like any other constant:
  `int *p = (1, (int *)0);`, `int *p = (1, &y);`.
- An element of a braced list is refused whenever a comma is left in it,
  after the report where GCC would take it unbraced: `int x = {(1, 2)};`
  gives the warning and then the error, and under `-pedantic-errors` only
  the error the warning became. GCC folds an element twice and finds the
  comma unmarked the second time, so `int x = {3 + (1, 2)};` gets the report
  too.
- The value of a scalar compound literal in a block was folded when the
  literal was read, as no constant, so `static int x = (int){(1, 2)};` in a
  function is taken while pedantic, as `static long x = (long){(1, 2)};` is.

bcc's `semantic_analysis/comma_initializers.rs` follows these rules. A
generated probe compared it with GCC 14.2 on 15,824 static initializers
(initializer shapes, destination types, casts, braces, compound literals,
`__extension__` placements, five `-std` modes, pedantic options and
pragmas): the two agreed on whether to accept all but 52 of them (916
before the model), and the gaps above list what the rest are.

The rows for the options and pragmas above were probed on 7 December 2026
with the same compilers. In the fixture a row's extra options follow
`-pedantic` or `-pedantic-errors`, so `-Wno-pedantic` there makes a row
without either, and a pragma is written as `_Pragma` to stay on one line.
The counts are those of the target `x86_64-unknown-linux-gnu`, which the
test names to bcc and Clang on every host (`%m` is a conversion of glibc's
`printf` alone, and Clang's MSVC targets take a typedef redefinition
silently).

## MSVC syntax

The eight parser-owned groups are independently opt-in in every ISO and GNU
mode. Disabled keyword spellings remain identifiers. Enabled reserved keywords
use the classifier's MSVC Allow/Warn/Deny diagnostics and keep their syntax
under Deny. Anonymous tagged members are a grammar-only extension reported
through the same emitter. The preprocessor implements `pragma` and `va-args`
before the parser sees the resulting tokens.

- `__declspec(...)` uses the shared `AttributeSpecifier` with
  `AttributeSyntax::Msvc` and a single outer parenthesis. Space- and
  comma-separated modifiers, nested argument delimiters, spelling and provenance
  are retained.
- `__int8/16/32/64` keep their explicit width and optional signedness, including
  `signed`/`unsigned` on either side. Declaration and pointer qualifiers keep
  `__ptr32`, `__ptr64`, `__unaligned`, `__w64`, `__sptr` and `__uptr`; each
  pointer level owns its qualifier set. Calling conventions keep their
  declaration or declarator position, including nested function pointers,
  parameters and abstract declarators. `__forceinline` keeps its modifier and
  inline property; semantic analysis adds `always_inline`.
- `parse_msvc` owns SEH: `__try` guarded compounds, `__except` expression
  filters, `__finally` compounds and `__leave;`. Children use the ordinary
  compound and expression productions and scope restoration. Missing
  handlers, bodies, filters and delimiters produce recovered syntax and preserve
  following input. Semantic analysis analyzes each block in a control region
  that a `goto`, `case` label or computed goto may leave but not enter (Clang's
  error and notes, or `cl`'s C2705; `cl` rejects a jump only to a label
  deeper in SEH blocks, a handler one level inside its `__try` block, or to
  one as deep in another innermost block),
  rejects a `__leave` outside every `__try` block (C2703 under `cl`), and warns
  of a `goto`, `break`, `continue` or `return` that leaves a `__finally` block
  (`-Wjump-seh-finally`; `cl`'s C4532 for all but `return`, and for a `goto`
  only from the `__finally` block itself). Under every identity but `cl`'s,
  Clang's reachability holds: no edge enters an `__except` handler, its filter
  is outside the graph and draws no full-expression check, and a function with
  `__finally` has no graph at all. Lowering does not translate SEH.
- `parse_msvc` also owns `__asm`/`_asm` brace blocks and single-line instructions
  as opaque arena token lists with balanced parentheses, brackets and braces. A
  repeated asm keyword separates single-line instructions, and the enclosing C
  brace stays unconsumed. Line boundaries come from macro-invocation provenance
  and the original source text, ignoring phase-2 splices. Phase 7 converts every
  pp-number before parsing, so the assembly withdraws the C constant-conversion
  errors and numeric extension diagnostics of its own tokens (MASM `0FFh`).
  Assembly semicolons stay opaque tokens. EOF and mismatched delimiters mark
  the node recovered.
- Anonymous tagged struct/union definitions and references, and members naming
  only a typedef, are accepted only with `-fms-anonymous-structs`. ISO untagged
  anonymous members keep their independent C11 status; whether a typedef names
  an aggregate, and member promotion, are analysis.

Microsoft grammar references: [declspec](https://learn.microsoft.com/en-us/cpp/cpp/declspec),
[inline assembly](https://learn.microsoft.com/en-us/cpp/assembler/inline/asm),
[try-except](https://learn.microsoft.com/en-us/cpp/cpp/try-except-statement),
[try-finally](https://learn.microsoft.com/en-us/cpp/cpp/try-finally-statement), and
[anonymous class types](https://learn.microsoft.com/en-us/cpp/cpp/anonymous-class-types).

## Lexical and preprocessing behavior

Phase 1 trigraph replacement and phase 2 splicing use the same mode gate in the
main lexer, included files, terminal-splice diagnostics, and written header-name
reconstruction. Strict C89-C17 translate trigraphs; GNU modes and C23/C2y
preserve them. Strict C89 does not combine digraphs; C95 adds them. Strict
C89/C95 lex `//` as two `/` tokens, except in a system header (one found
through a system directory, beside a system header or included from one),
where `//` starts a comment in every mode, as GCC and Clang read their own
headers; before `*` it stays a division under Clang's rules and is a comment
under GCC's (`12 //**/ +3` is 4 for Clang and 12 for GCC there). A header made a system
header later, by `#pragma GCC system_header` or a line marker with flag 3,
keeps the mode's rule after it, where GCC and Clang take `//` for a comment:
its file was lexed whole when it was opened. Matching them would take
re-lexing the rest of the file where the pragma or marker takes effect and
moving the reading cursor onto the new entries; the limitation is pinned by
`preprocessing::tests::language_modes::line_comments_in_system_headers_survive_c89`. Other gaps: GCC's strict C89 takes `//` in user code
for a comment too (not before `*`, in a directive or a skipped group), with
the error `C++ style comments are not allowed in ISO C90` once per file, where
bcc's GCC personality lexes two `/`; GCC's `gnu89 -pedantic` warns once per
file in those words, where bcc warns at each comment in Clang's; Clang reports
its `//` once per file as `// comments are not allowed in this language
[-Wcomment]`; and Clang's `-E` in C89 keeps `//` as tokens, where bcc removes
the comment. GNU89 accepts
both features and reports their origins under pedantic policy. Diagnostics are deferred with the batch
token entries, so skipped conditional groups do not report extension spellings.

Phase 3 recognizes `u`, `U`, and `u8` string prefixes and `u`/`U` character
prefixes from C11, and under the GCC identity from gnu99 too, as GCC does
(where it also defines `__STDC_UTF_16__` and `__STDC_UTF_32__`), and `u8`
character prefixes from C23. Earlier modes keep the identifier followed by a
literal. C23 digit separators are part of pp-numbers
and must lie between digits of the constant's radix. As C23 §6.4.8's grammar
reads, an `e`, `E`, `p` or `P` right after a separator takes no sign, so
`0x0'e-0xe` is `0x0'e`, `-`, `0xe`, as GCC and Clang lex it, while `0xe-0xe`
and `1'2e+1` are one pp-number each. `##` takes a sign onto a number by the
same rule, so `0x0'e ## -` is an invalid paste, as GCC and Clang report it.
A universal character name whose spelling ends in `E`, `e` or `P` continues a
pp-number with a sign under GCC's rules, which read the spelling's last byte
(`1\u00cE+1` is one pp-number and `1\u00cE ## +` a valid paste), and not
under Clang's, which read the character. C23 binary constants,
`wb`/`uwb` suffixes and C2y `0o`/`0O` octal prefixes convert to typed values.
Before C23, `wb` and `uwb` are a reported C23 extension, as `_BitInt` is: under
Clang's rules a warning by default (`'_BitInt' suffix for literals is a C23
extension [-Wc23-extensions]`), under GCC's one `-pedantic` reports (`ISO C
does not support literal 'wb' suffixes before C23 [-Wpedantic]`).
Suffix recognition follows the mode gates for pasted tokens too. GNU binary
constants before C23 report the C23 origin. GNU imaginary `i`/`j` suffixes keep
the real component's precision and signedness, in either order with ordinary
floating suffixes; an integer takes no `f` suffix, and its `i` or `j` may stand
anywhere among its `u` and `l` suffix letters (`1ill`, `1uil`, `2LLj`), but not
between the two letters of `ll` (`1lil`), as GCC and Clang read them. Dollar identifiers, including
continuations, report GNU policy diagnostics, except inside a written
`#include <...>` name; `-fno-dollars-in-identifiers` makes `$` an ordinary
character outside identifiers, as GCC, Clang and TCC do, and
`-fdollars-in-identifiers` restores the default. C89 long-long suffixes and hexadecimal floating constants
report C99 policy diagnostics while keeping their values.

A sign after `e` or `E` always continues a pp-number; after `p` or `P` it does
from C99, which added that form for hexadecimal floating constants. Before C99
the identity decides: GCC's rules (`--gcc-mode`, TCC and MSVC identities) take
it only in a GNU mode (GCC's "extended numbers"), so strict C90 reads
`0x1p+f` as `0x1p` `+` `f` as GCC's `gcc.dg/c90-hexfloat-2.c` expects, and
Clang's take it only in a number that starts with `0x` or `0X` and has no `_`.

Characters beyond ASCII in identifiers, raw or as universal character names,
follow each compiler's sets: Clang takes C99's Annex D in C99, C11's in C11 and
C17, and `XID_Start`/`XID_Continue` in C23; GCC 14 takes any of them unless a
pedantic option asks for the standard's own. bcc approximates the Unicode
classes by Rust's alphabetic and alphanumeric classes plus the nonspacing
combining marks and middle dots, so it still admits Other_Alphabetic marks such
as U+0345 at an identifier's start and other numbers such as U+00B2 (which GCC
refuses under `-pedantic`), and misses U+2118. No universal character name in an
identifier spells a character below U+00A0, as both compilers require (C99 and
C23 §6.4.3p2); GCC alone reads `\u0024` as `$`. Under the GCC identity,
`-Wnormalized` warns of an identifier outside Normalization Form C, which C23
requires, so there `-pedantic-errors` makes it an error; `-w`, `-Wno-normalized`
and `-Wnormalized=none` silence it. bcc finds a character the form never
holds, combining marks out of canonical order, and composition with the last
starter, including Hangul and across a lower mark; the tables come from
`scripts/generate_normalization_tables.py`. Without decomposing it misses a
mark that would reorder into a precomposed character, and GCC also warns of a
few identifiers already in the form. It does not report `-Wnormalized=nfkc`'s
compatibility characters, where GCC treats `-Wnormalized=nfkc` and `=id` as
stricter levels.

A C23 `'` continues a pp-number only before a digit or an ASCII nondigit, even
when conversion must reject the resulting constant; a universal character name,
another character or `$` after it starts a character constant instead. C23
permits universal names for basic and control characters inside literals while
keeping invalid-scalar checks; earlier modes keep the C99/C11 low-code-point
restriction.

Phase 5 preserves Unicode encoding in literal tokens and distinguishes numeric
escapes from source characters. UTF-8/UTF-16/UTF-32 character constants must fit
one code unit; numeric escapes have the selected code-unit range. C2y delimited
escapes are `\x{...}` and `\o{...}`, with empty, unterminated, invalid-radix,
and out-of-range forms diagnosed. An unknown escape such as `\j` or `\%`
stands for its character after the warning "unknown escape sequence `\j`
[-Wunknown-escape-sequence]", in every mode, strict ISO included, as GCC and
Clang do: C99 requires only a diagnostic (§6.4.4.4 footnote 65) and §6.11.4
leaves non-lowercase escapes to extensions. `-pedantic-errors` makes it an
error, as Clang's extension warning is; `-Wno-unknown-escape-sequence`
silences it and `-Werror=unknown-escape-sequence` promotes it, and a system
header withholds it. Phase 6 concatenates ordinary strings with
encoded strings while keeping the encoding, and diagnoses incompatible
nonordinary prefixes. Phase 7 adds encoding-bearing literal, bit-precise
integer, and imaginary constant token variants. Semantic analysis types the
encoded literals (see `semantic-analysis.md`, "Type graph and target data
model") and lowering emits their UTF-8, UTF-16 and UTF-32 units.

Source text that is not UTF-8 keeps its bytes (`util/raw_bytes.rs`): phase 1
reads each byte of malformed UTF-8 as a private-use stand-in, U+10FF00 plus
the byte, and phase 5 turns a stand-in in a literal back into that byte, so
`"\0\377"` and `"\0ÿ"` written in Latin-1 are the same three bytes
(gcc.c-torture/execute/20000227-1.c). The stand-ins mean bytes only in a
translation unit that read malformed UTF-8. As each compiler does:

| Literal | GCC identity | Clang identity |
|---|---|---|
| unprefixed string or character | bytes kept, silent | bytes kept, one "illegal character encoding in string literal [-Winvalid-source-encoding]" (or "character literal") per literal, an error under `-pedantic-errors` |
| `u8` | bytes kept, silent; a `u8` character constant of more than one byte is an error | error "illegal character encoding in string literal" |
| `u`, `U`, `L` | error "converting to execution character set: Invalid or incomplete multibyte or wide character" | error "illegal character encoding in string literal" |

An unprefixed literal joined to a prefixed one takes its prefix (C11
§6.4.5p5), and so its row: Clang's warning becomes the prefixed literal's
error, and GCC rejects bytes in a `u`, `U` or `L` result.

A stray byte outside a literal is the error "stray byte <FF> in source", and
source excerpts show each byte as `<FF>`, as Clang does. `-E` copies the
bytes of a string literal that is not UTF-8, as GCC does. `-E` prints each
token as it was spelled and leaves phases 5 to 7 to the compilation that
reads its text: an escape C does not define, a number that is no constant
or a character no C token starts with (`@`, `` ` ``) passes through
unreported, as in GCC's and Clang's `-E`.

C23 `#elifdef`/`#elifndef`, `#warning`, `#embed`, `__has_include`,
`__has_embed`, `__has_c_attribute`, and `__VA_OPT__` also work as earlier GNU
extensions. `#warning` always emits its message, plus a policy diagnostic when
its spelling is an extension. The GCC and Clang personalities read `#warning` in
strict modes before C23 too, and the Clang personality `#elifdef`, `#elifndef`
and `#embed`, as GCC 14 and Clang 23 do (GCC 14 has no `#embed`, and its strict
modes leave `#elifdef` an invalid directive, unread in a skipped group). Under
`-pedantic` GCC reports "`#warning` before C23 is a GCC extension", and in a
`gnu` mode `#elifdef` only after a group it took, as an arm of an open
conditional and after any error there, or where it takes the group, at the end
of the line; `-Werror` adds `[-Werror]` to these, and `-pedantic-errors` makes
them errors without it. The other identities with GCC's rules (`cl` and TCC)
say nothing of an `#elifdef` after a group they took, and report one they take
at its name. Clang reports "`#warning` is a C23 extension
[-Wpedantic]", and its `-Wc23-extensions`, on by default, reports every
`#elifdef` and `#elifndef` it meets, in nested skipped groups too, and `#embed`;
`-pedantic-errors` makes these errors even after `-Wno-pedantic`, and
`-Wno-c23-extensions` silences them. Neither reports `__has_include` or
`__has_c_attribute` in any mode. In the GCC and Clang diagnostic formats these
reports take the compilers' words, as does `#warning`'s message (`#warning text
[-Wcpp]`, Clang's `text [-W#warnings]`); bcc's own format keeps `'#warning' is a
C23 extension [-Wpedantic]`. Clang's message keeps the text as written, where
bcc writes each run of white space as one space, as GCC does. `#embed` reads real files as 8-bit resource
elements through the include search paths, and implements `limit`, `prefix`,
`suffix`, `if_empty`, and their double-underscore aliases. Limits use the
integer preprocessor evaluator in their own expansion frame, allow conditional
queries, and reject negative values and `defined`. Written quoted/angle names
are read before macro replacement, including digraph-looking punctuation and
dollar signs as header characters; macro-produced names and builtin strings such as `__FILE__`
expand normally. Missing operands and missing closing quotes are diagnosed.
Resource queries return 0 for missing resources, 1 for found resources, and
`__has_embed` returns 2 for an empty effective resource, including `limit(0)`.
The three `__STDC_EMBED_*__` constants are predefined when resource inclusion is
enabled. An unsupported qualified embed parameter returns 0 in `__has_embed`; a
direct `#embed` diagnoses it. Malformed parameters, including mismatched
parentheses, brackets and braces, are diagnosed in both forms.
Query nesting is bounded at 64, so adversarial recursive operands produce a
diagnostic instead of exhausting the native stack. Resource and C attribute
queries are restricted to preprocessing conditional expressions and embed
limits (C23 §6.10.2p11, §6.10.4.2p3); their names remain defined for `defined`,
`#ifdef` and related tests. Invalid operator openings preserve the following
token or directive boundary.

`__has_c_attribute` returns 202311 for the seven standard C23 attributes and
`_Noreturn`, including double-underscore forms. GNU `__has_attribute(name)`
and `__has_c_attribute(gnu::name)` or `(clang::name)` answer from the
attribute catalog exactly as bundled Clang does for the selected target
(`external_source_symbol` is 20230206), including attributes that bcc
refuses or only accepts, and 0 for other names and vendors; see
[the attribute status](#gnu-entity-attributes-and-attribute-status-2026-10-14).
The answers come from a table generated from the pinned Clang for every bcc
target (`scripts/clang_attribute_spellings.py`, checked in CI). Since PR
#562 (2026-12-23) the WebAssembly targets answer as Clang does there, 22
answers for 11 names that changed from the x86-64 table they used before:
`__has_attribute` and `__has_c_attribute(gnu::...)` of `interrupt`,
`nocf_check`, `model`, `no_caller_saved_registers`,
`patchable_function_entry`, `force_align_arg_pointer` and `function_return`
are now 0, as is `__has_attribute` and `__has_c_attribute(clang::...)` of
`preserve_none`, while `__has_attribute` and `__has_c_attribute(clang::...)`
of `import_module`, `import_name` and `export_name` are now 1. The x86-64
targets answer as before.

Under the GCC identity the queries answer as GCC 14.2 does
(`catalog/gcc.rs`, read from GCC 14.2's `cc1` for x86-64 Linux, plus the
Windows names the GCC manual lists), but only for attributes bcc implements
or has nothing to honor: `__has_attribute(hardbool)` and
`(scalar_storage_order)` are 1, a standard attribute answers 202311 in
`__has_attribute` too, `__has_attribute(gnu::name)` takes GCC's scoped
names, `__has_c_attribute(unsequenced)` and `(reproducible)` are 0 (GCC 14
lacks them), and Clang-only names such as `overloadable` are 0. GCC also
defines `__has_cpp_attribute` in C, with `__has_attribute`'s answers, which
only the GCC identity does. A program must not be told an attribute exists
when bcc refuses, drops or ignores it, so these names GCC 14.2 knows answer
0: `callee_pop_aggregate_return`, `expected_throw`, `fd_arg`,
`fd_arg_read`, `fd_arg_write`, `fentry_section`, `ms_abi` (outside Windows;
`sysv_abi` on Windows), `no_callee_saved_registers`,
`nodirect_extern_access`, `noinit`, `objc_nullability`, `persistent`,
`signed_bool_precision`, `sseregparm`, `strub`, `symver`, `tainted_args`,
`target_version` (which bcc, like GCC on x86-64, ignores with GCC's
warning), the seven `transaction_*` attributes,
`vector_mask`, `volatile`, and `ifunc` and `target_clones` off Linux with
glibc, which bcc refuses or does not know; and these, which bcc accepts without GCC's effect: `retain` (no
`SHF_GNU_RETAIN` section), `simd`, `patchable_function_entry`,
`zero_call_used_regs`, `function_return`, `indirect_branch`,
`indirect_return`, `cf_check`, `nocf_check`, `stack_protect`,
`force_align_arg_pointer`, `ms_hook_prologue`, `fentry_name`,
`no_address_safety_analysis`, Windows
`shared`, the Objective-C `NSObject` and `objc_root_class`, and the
diagnostic attributes whose warnings bcc does not give (`access`,
`designated_init`, `nonstring`, `null_terminated_string_arg`, `sentinel`,
`warn_if_not_aligned`, `warn_unused_result`, whose warning GCC's middle
end gives). The standard `deprecated` and `nodiscard` keep GCC's 202311:
bcc gives their warnings, as `unavailable`'s error, at each use.
`tests/fixtures/semantic/gcc-attribute-status.snap` is the generated table
of every name GCC answers nonzero for, with bcc's answer and what bcc does
with it (its rule, or the reason it has no effect bcc must honor, from
`catalog/gcc.rs`); the unit tests in that file pin the answers in every
spelling. Under the GCC identity a `gnu::` spelling GCC has takes the GNU
spelling's meaning, so `[[gnu::unavailable("x")]]` makes each use an error
as `__attribute__((unavailable("x")))` does (Clang has no `gnu::` spelling
of it, and before this neither did bcc). bcc still answers `__has_c_attribute`
only in a conditional expression, where GCC also answers in text.
`__has_builtin` returns 1 for `__builtin_va_arg`, x86 `__rdtsc` (and
Microsoft's `__debugbreak` and `__assume` with Microsoft extensions, and
Clang's `__builtin_assume` and `__builtin_unpredictable` under the Clang
identities, for which GCC 14 says 0),
`__builtin_va_start`, `__builtin_va_end`, `__builtin_va_copy`,
`__builtin_offsetof`, `__builtin_types_compatible_p`, and
`__builtin_choose_expr`, `__builtin_classify_type`, the modeled `__c11_atomic_*`,
`__atomic_*` and `__sync_*` names, the [common GCC scalar intrinsic families](#common-gcc-scalar-intrinsics-2026-10-12),
the generated x86 builtins, the vector shuffle, conversion, bit-cast,
elementwise and non-temporal builtins, and the binary128 primitives
(`__builtin_inff128` and its family), whatever their lowering status.
Unmodeled names return 0. Clang's `__has_feature` and `__has_extension` share
`__has_attribute`'s gate: `c_alignas`, `c_alignof`, `c_atomic`,
`c_generic_selections`, `c_static_assert` and `c_thread_local` are features
where the C11 feature is native and extensions wherever bcc accepts it, as in
Clang; `attribute_deprecated_with_message` and `attribute_overloadable` are features
in every mode. `overloadable_unmarked` is an extension but not a feature, as
in Clang. Every other name returns 0. Under the Clang identities, Clang's
target queries `__is_target_arch`, `__is_target_vendor`, `__is_target_os` and
`__is_target_environment` name the selected target's components as the
pinned Clang does, in any case and with its aliases (`amd64`, `win32`;
`wasip1` is the OS of `wasm32-wasip1`), reading the component as written:
unexpanded (`linux` is a macro in GNU modes) and without stripping underscores;
GCC 14 has none of them, so its identity leaves them undefined. These tables describe the
syntax-front-end subset, not backend effects or a GCC/Clang version. Both GNU
queries are available through their reserved spellings in strict modes and
report GNU policy diagnostics.

`__VA_OPT__` selects its inner replacement after variadic argument expansion;
inner substitution and pasting precede outer stringification or pasting. The
result is rescanned with the rest of the replacement but never substituted
again (C23 §6.10.5.1p7). Placemarkers survive until
the outer paste is complete. Definition-time checks reject use outside a
variadic replacement, nested optional replacements, missing parentheses, and
`##` at either inner boundary. C23 permits omitted variadic
arguments; pre-C23 pedantic modes keep the omission diagnostic. C89 fixed and
variadic empty arguments and variadic definitions report C99 origin. Named
`args...` definitions keep the original parameter name, report GNU origin, and
must be last. Their captures use the same machinery, but `__VA_ARGS__` does not
denote the named argument. Identical redefinitions compare original token
spellings and parameter names, even when the variadic parameter is unused.

GNU `, ## __VA_ARGS__` elides a comma for an omitted variadic argument, keeps
it for an explicitly empty argument, and substitutes supplied arguments without
pasting a comma. For a macro with only `...`, an empty invocation elides in GNU
modes and keeps the comma in strict modes, following the documented
[GCC distinction](https://gcc.gnu.org/onlinedocs/cpp/Variadic-Macros.html).
MSVC `-fms-va-args` independently elides a preceding comma when the variadic
argument expands to nothing, following the traditional
[MSVC behavior](https://learn.microsoft.com/en-us/cpp/preprocessor/variadic-macros?view=msvc-170).

GNU `#include_next` continues after the configured search entry that provided
the current header, even when the next directive changes quote/angle form, as
[GCC's search-order description](https://gcc.gnu.org/onlinedocs/cpp/Wrapper-Headers.html)
explains. Each opening of a header carries its own entry, so a header reached
through two entries continues after each. The rest follows Clang. A header
found beside its includer takes the includer's entry. The primary source file
has none, nor do a header found by an absolute path and a header found beside
either: there the directive warns (Clang's `-Winclude-next-outside-header` and
`-Winclude-next-absolute-path`) and searches exactly as `#include` would. GCC
instead starts a relative header's search at the first `-iquote` directory
without a warning. Both warnings are ordinary warnings, so they are withheld in
system headers. GNU `__has_include_next(header)` reports whether that
`#include_next` would find the header, with the same start and warnings. Like
`__has_include` it is restricted to conditional expressions, and it reports
the `IncludeNext` GNU origin under pedantic policy; in a system header, such
as the resource headers, that diagnostic is withheld (see
[System headers](#system-headers)).
`#ident`/`#sccs` require a string and are consumed as metadata directives; no
object-file metadata is emitted. `__COUNTER__` starts at 0 for each translation
unit and increments only when expanded. MSVC `-fms-pragma` consumes
`__pragma(...)` and passes its payload to the pragma handler with source
provenance, independent of `-fms-va-args` and the selected standard,
consistent with the
[MSVC operator documentation](https://learn.microsoft.com/en-us/cpp/preprocessor/pragma-directives-and-the-pragma-keyword?view=msvc-170).

`#pragma pack`, `_Pragma("pack(...)")` and enabled `__pragma(pack(...))` retain
translation order for semantic record layout. Numeric caps, reset, nested
push/pop, identifiers, optional pop alignment and `show` are supported on all
targets. Malformed directives warn and preserve state; unknown pragmas retain
the existing ignore policy. `#pragma weak name` makes the external entity
`name` weak, and `#pragma weak name = target` makes `name` a weak alias of
`target`, a function or an object, on every target and back end and in the
interpreter (through the `alias` machinery), each identity as its compiler
does (`semantic_analysis/attributes/weak_pragmas.rs`). GCC applies both forms
to `name`'s declaration wherever it is, and declares a `name` the unit does
not; Clang carries a pragma out where it reads it if a file-scope
declaration answers the name it looks up (`name`, or `target` in the alias
form), and otherwise at the first later declaration with external linkage.
The alias form then declares `name` with `target`'s type, so later code may
call it, even within the function body or declaration that holds the pragma
or declares `target`; a `name` declared already stays declared beside it, so
a later use of it is ambiguous (`reference to 'a' is ambiguous`). Clang drops
the alias of a `name` whose definition it emits, and an alias of an alias
where it reads the pragma after the `alias` declaration of `target` (carried
out later, at that declaration, the pragma makes the alias of the alias),
keeps the first of two aliases of one name, reports an alias of itself as a
cycle where it generates code (not under `-fsyntax-only`, nor after another
error) and takes a later tentative definition of `name` into the alias,
where GCC refuses any definition of `name` (an `inline` one included), makes
the alias of an alias in either order of the pragmas, keeps the last, and
leaves a `name` declared only in a block weak and undefined. A later use of
a `name` declared before Clang's alias is ambiguous for two objects, or two
functions with prototypes; a function `name` declared without one stays
usable. Clang leaves strong a definition it emitted before the pragma and an
undefined entity it referenced before it from code it generates as it reads
it: an external definition's body (an `extern inline` one included) with its
`static` objects' initializers, an external object's initializer, and what
`used` retains. Clang replaces macros in
both operands and GCC in neither. A name no declaration answers gets Clang's
`weak identifier 'x' never declared` after the unit; a malformed pragma each
compiler's warning (Clang ignores a pragma with tokens after its operands,
GCC carries it out). bcc carries out the Clang identities' pragmas between
external declarations (one in a function body after it), at a use of `name`
that follows the pragma within one, and before a function's body for an
alias whose target it defines. It refuses by name, under Clang, an alias
whose `name` names another entity, which Clang makes a second symbol of the
name beside: one declared before with another kind, type or linkage (a
`static` one included), with an assembler label, or with a definition Clang
does not emit (an `inline` one); and under GCC a `static` `name` declared
after the pragma, which GCC makes a global alias under the pragma's name. Both
identities refuse by name, with their own reason, a `name` with an assembler
label whose symbol the compiler keeps apart from the alias: under Clang
anywhere, under GCC at block scope or after the pragma. Under Clang an alias
refused beside a block-scope declaration of `name` still declares `name` at
file scope, so a later use reaches the refusal, not an undeclared identifier. Known differences: bcc does not give Clang's
`-Wignored-attributes` warning that an alias of a weak alias resolves to its
final target, accepts a repeated identical alias pragma, which GCC 14 writes
twice and its assembler then refuses, and says `reference to 'a' is
ambiguous` where Clang says `call to` for a call. On WebAssembly a function's
alias is exported beside it as another name of the function, as a
freestanding module exports its external functions (`middle-end.md`, where
Clang's default hidden visibility exports neither). Semantic analysis also keeps the
names, so the values Clang's evaluator would not fold for a weak entity stay
unfolded where the dead-code model reads them (`semantic-analysis.md`). Under the GCC
identity, `#pragma scalar_storage_order big-endian` (GCC reads only `big`),
`little-endian` and `default` are retained in the same way: a structure or
union definition that ends while one is in effect, without its own
`scalar_storage_order` attribute, takes that order, so `big-endian` followed
by `default` before any definition changes nothing. `default` is the order
`-fsso-struct=big-endian|little-endian|native` names, the target's own
without the option. Under the Clang and clang-cl identities, `#pragma
ms_struct on` gives every structure and union whose definition begins after
it the bit-field layout of the `ms_struct` attribute (a `gcc_struct` or
`ms_struct` attribute of its own still wins), and `off` or `reset` give the
command line's again (`-m[no-]ms-bitfields`, else the target's, so Windows
targets keep Microsoft's), as in Clang 23; the operand is macro-replaced, and
another operand or extra tokens are ignored with Clang's `-Wignored-pragmas`
warning. The pragma inside a structure's or union's body is an error, as in
Clang (`this pragma cannot appear in struct declaration`), and changes no
layout. Under Clang's rules outside Windows, as in Clang 23's
`ItaniumRecordLayoutBuilder`: `#pragma pack` overrides `packed` on an
`ms_struct` bit-field; a zero-width bit-field of the open unit's size aligns
from the bit the unit reached and takes the data size back, so a later
member may use the unit's tail while the record keeps its end; and an
`aligned` bit-field in a packed record starts from its type's alignment
(System V too). A bit-field after such a zero-width field, where packing had
misaligned the unit, starts a unit where the zero-width field aligned the
data size, as Clang 23's AST layout (`-fdump-record-layouts`) places it;
Clang's code generation then stores such a member elsewhere (it disagrees
with its own layout), and bcc follows the layout. GCC 14 keeps `packed` under `ms_struct`, as
its identity does. Differentials against Clang 23: 1,200 records with
bit-fields toggled by the pragma (396 of whose layouts it changes) matched
in sizes, alignments and bit images; 4,000 random records mixing the pragma,
the `ms_struct` and `gcc_struct` attributes, `packed` and `aligned` on records
and members, `#pragma pack(1|2|4|8)`, zero-width, `_Bool` and enum
bit-fields, unions and nested records matched in sizes, alignments and
member offsets on `x86_64-unknown-linux-gnu` (with and without
`-mms-bitfields`) and `wasm32-unknown-unknown`, and in bit images on Linux
but for 3 records, the shape above, which now match. On MSVC targets an `aligned`
bit-field keeps its alignment past `#pragma pack` when it starts a unit and
is not packed, without becoming the record's required alignment. The same
4,000 records compared with Clang, `main` and this layout on
`x86_64-pc-windows-msvc` and `x86_64-w64-mingw32`: no record `main` laid out
as Clang does changed, and 125 (MSVC) and 376 (MinGW) more now match; the
Windows targets' own Microsoft layout still differs from Clang's for 183 and
237 of them, mostly zero-width bit-fields under packing, where on MinGW bcc
follows GCC (`semantic-analysis.md`), and GNU `packed` and `aligned` on
mixed bit-fields on MSVC targets. A later sweep of 5,200 records per row,
adding `packed` and `aligned(N)` on every kind of member, unnamed and
zero-width bit-fields included, and `#pragma pack(1|2|4|8|16)`, compared
`main` and this layout with Clang 23 on the four targets (Linux and MinGW
with and without their `-m[no-]ms-bitfields`, MSVC, WebAssembly): no record
`main` laid out as Clang does changed (2,126 more match on Linux and
WebAssembly, 549 more with `-mms-bitfields`, 497 on MinGW, 197 on MSVC),
the member bit images Clang's layout dump gives matched on Linux, and under
the GCC identity on Linux 9 records still differ from GCC 14, where `main`
missed 42. On MinGW bcc lays
records out as MinGW-w64 GCC does, so the pragma is not applied there: an
`on` that would change a layout (under `-mno-ms-bitfields`) is named with a
`-Wignored-pragmas` warning. GCC knows no such pragma on the targets bcc
has, so its identity ignores it as an unknown pragma.
Another operand is ignored with GCC's `-Wpragmas` warning. Packing is implementation-defined pragma behavior
under C99 §6.10.6p1, not a GNU/MSVC language-mode gate. Semantic analysis owns
the cap, bit-field placement and explicit-alignment interaction; see
[the retained layout contract](semantic-analysis.md#storage-natural-and-member-place-alignment),
[GCC's pragma documentation](https://gcc.gnu.org/onlinedocs/gcc/Structure-Layout-Pragmas.html),
and [MSVC pack](https://learn.microsoft.com/en-us/cpp/preprocessor/pack).

## Diagnostic pragmas

`#pragma GCC diagnostic` and `#pragma clang diagnostic` set a warning option to
`ignored`, `warning` or `error`, Clang's spelling also to `fatal`, and `push`
and `pop` save and restore the settings, as
[GCC](https://gcc.gnu.org/onlinedocs/gcc/Diagnostic-Pragmas.html) and
[Clang](https://clang.llvm.org/docs/UsersManual.html#controlling-diagnostics-via-pragmas)
document. `_Pragma` of each works too, in a macro's expansion included. They
are implementation-defined pragmas (C99 §6.10.6p1 and §6.10.9p1), and their
operands are not macro-replaced.

| Identity | `GCC diagnostic` | `clang diagnostic` | `warning(...)` |
| --- | --- | --- | --- |
| GCC | Read | Unknown pragma | Unknown pragma |
| Clang | Read, as Clang's own | Read, with `fatal` | With `-fms-extensions`: `push` and `pop` only |
| clang-cl | Read, as Clang's own | Read, with `fatal` | `push` and `pop` only: its warnings have no numbers |
| `cl` | Unknown pragma | Unknown pragma | `push`, `push, n` (level `n` until the `pop`), `pop`, and `disable`, `error`, `default`, levels, `once` and `suppress` (the pragma's line and the next) for the numbers bcc gives a warning |
| TCC | Unknown pragma | Unknown pragma | Unknown pragma |

A pragma covers the warnings of every phase by where they arise, by output-token
order, though later phases run once the whole unit is preprocessed
(`translation_phases/context/diagnostic_pragmas.rs`): a header read twice has
each setting in turn, a pragma in a header outlasts it, a macro's tokens count
where they are produced rather than where its body was written, and a `_Pragma`
in an expansion governs the tokens after it there, so `QUIET(x)` that wraps `x`
in `push`, `ignored` and `pop` silences `x` in both compilers. A diagnostic reads
the settings at its first token, except as the next paragraph says. A pragma
outranks the command line: `warning`
keeps a warning from `-Werror` and `-Werror=X`, `error` makes one an error
despite `-Wno-X` and `-Wno-error=X`, and only `-w` silences both. A pragma does
not bring a warning out of a system header. `-Wall`, `-Wunused` and `-Wextra` in
a pragma reach the groups bcc models under them, except that GCC's `ignored` of
one of them changes nothing, nor does its `ignored "-Wunused-variable"` reach
`-Wunused-const-variable=`, and that its `-Wextra` turns a parameter's warning on
only with `-Wunused`;
`-Wpedantic` covers extension diagnostics of every phase, and Clang's
`-Weverything` every group. Under Clang's rules, while a pragma naming
`-Wc11-extensions` or `-Wc23-extensions` (`-Wc2x-extensions`) is in force,
the extension diagnostics Clang files under those groups
(`clang_extension_groups`, each with every group that holds it, such as the
omitted variadic argument's GNU subgroups) follow the latest pragma naming
a group that holds them, as the option of that name does, and the command
line where none does; gnulib's `static_assert` check makes
`-Wc2x-extensions` an error so. Every other diagnostic, `_BitInt` (Clang's
`-Wbit-int-extension`) among them, is classified as below. A
pragma naming any other option leaves the
command line's classification of the extension diagnostics standing, as
does a `push` and `pop` around any pragma: `-Werror`, `-Werror=pedantic`,
Clang's `-Werror=c11-extensions` and the `-Wno-error=` forms still decide
them, and GCC's format still names `-Werror=pedantic`. One of GCC's own
options, such as `-Wlong-long` or `-Wvla`, reaches only what GCC files under
it, while Clang's options of those names reach all of them, since bcc files
Clang's `-Wvla-extension` and the like under `-Wpedantic`. Two of GCC's
behaviours remain unmodeled: what its preprocessor reports keeps the
extension policy's severity under a pragma naming `-Wpedantic`, and after a
`pop` GCC keeps reporting some diagnostics a pragma inside the `push` turned
on, its preprocessor's pedantic ones and `-Wsign-compare` under
`-Werror=extra -Wno-extra`, where bcc restores the settings the `push`
saved. A pragma naming `-Wpedantic` stops at what the option holds: a macro
redefinition or a member that declares nothing stays what `-pedantic-errors` made
it. GCC's plain `_Complex` is under it and Clang's has no group; so is Clang's
`#line 0`, where GCC's pragma can only turn the check on, and the warning stays
the command line's. `__extension__` silences what a pragma made a warning. `-E`
keeps each pragma, a `_Pragma` as a line, so compiling its text has the same
effect.

The unused warnings wait for the end of a scope or of the unit, and each compiler
asks the settings at its own place. Clang asks at the entity: the name of a
variable, parameter, function or file-scope object (its first declaration), the
definition of a label or the declaration of a `__label__` one, and the operator
or statement of a discarded value, though that one waits for the function's end.
GCC asks at the entity too (the last declaration of a file-scope object), except
that it reads a local `-Wunused-variable` and `-Wunused-label` at the last token
of their scope, by output-token order: the closing brace of the block, of the
function for an ordinary label, or the end of a `for` statement for its
declaration, whatever came after the declaration. So `QUIET(int x;)` silences an
unused `x` in Clang and not in GCC, and a pragma just before the brace does the
reverse. Clang's `-Wunused-but-set-global` is reported only if the group is on at
the end of the unit, and classified at the declaration. `-Wsign-compare` reads at
the comparison's operator in both, and GCC's `?:` form at the operand it converts,
though Clang's waits for the function's end to know the code can run;
`-Wmissing-field-initializers` reads at the initializer's closing brace. GCC
rejects a pragma inside an expression or an initializer, so only Clang can tell
those places from the statement's.

A diagnostic pragma reaches every extension through `-Wpedantic`, including those
each compiler gives a group of its own, whose tags name that group (above):
GCC's `-Wlong-long`, `-Wdeclaration-after-statement` and `-Wvla`, and Clang's
`-Wc23-extensions` but for its C23 directives, which the Clang personality
reports under `c23-extensions` (above). A pragma naming `-Wpedantic` therefore
reaches these in bcc alone. The four Clang warns of by default (a label at the
end of a block or before a declaration, `_Static_assert` without a message, an
unnamed parameter in a definition), and a typedef redefinition before C11, are
outside Clang's `-Wpedantic`, so in the Clang personality such a pragma leaves
their severity to
the command line: `-pedantic-errors` or `-Werror` makes them errors, an `error`
or `fatal` pragma does not. Where the extension policy leaves them unreported,
the pragma reports them as the warnings Clang gives; where no pragma governs
them, the command line's classification reports them as Clang does (above).
Clang's `-Weverything` holds those four, so in the Clang personality a pragma
naming it maps them as it maps a group, and one naming `-Wpedantic`, before or
after it, leaves them as it set them. The lexer runs when a file is opened, before any pragma in it, so
what `-pedantic-errors` decides there (an unterminated quote's wording, say) does
not follow a pragma.

Bad pragmas warn as each compiler does: GCC under `-Wpragmas`, which its `-E`
does not report, and Clang under `-Wunknown-pragmas` or, for an unknown group,
`-Wunknown-warning-option`, with a missing string an error. An option the
compiler knows and bcc has no group for is quiet and changes nothing; the lists
are the driver's (`src/cli/personality/options/`). GCC's `pop` without `push`
goes back to the command line silently and Clang's keeps the settings and warns.
Clang's `fatal` reports `fatal error` and ends the compilation. GCC's
`-Wfatal-errors` stops at the first error; Clang's makes an error fatal unless a
pragma made it one (`NoErrorAsFatal`): the `error` of a group, or of
`-Wpedantic` or `-Weverything` for the extension diagnostics, stays an error
even where `-pedantic-errors` made one too.

### Error limit

`-ferror-limit=N` (Clang's) and `-fmax-errors=N` (GCC's) limit the errors a
translation unit reports; `0` lifts the limit, and both spellings set it on
bcc's own command line. The Clang and clang-cl identities default to Clang's
driver's `-ferror-limit 19`; the GCC identity has no limit, as in GCC 14, and
neither have the `cl` identity (whose error C1003 bcc does not model) and
TCC's, which stops at its first error anyway. Under Clang's rules the error
after the limit is replaced by `fatal error: too many errors emitted, stopping
now [-ferror-limit=]`, which counts (`20 errors generated.`); under GCC's the
limit's own error is the last, followed by `compilation terminated due to
-fmax-errors=N.` and none of GCC's closing lines. Warnings do not count;
warnings `-Werror` or a pragma made errors do, in both compilers. Each value
is read as its compiler reads it (Clang: any LLVM radix, so `010` is 8; GCC:
decimal, `0x` or `0b`, at most `INT_MAX`), and a bad one is refused in its
words. The GCC personality refuses `-ferror-limit=` as GCC does, and the
Clang personality leaves `-fmax-errors=` without effect as Clang does
(without Clang's `argument unused` warning).

The limit only changes where the diagnostics stop: the output is the
unlimited output's first errors, with their notes and the warnings between
them, and then the limit's message, which a test checks over every
diagnostics fixture and generated malformed inputs. An error that ends the
unit in Clang, such as a missing header, is never replaced by the limit's,
in any diagnostic format (bcc's own reports a missing header as an error,
Clang's and GCC's as a fatal error) and in every view (`-E`, `--tokens`,
`--syntax-tree`, `--semantic-types`). Clang reads only its last
`-ferror-limit=`, GCC every `-fmax-errors=`. GCC reads an overlong
`-fmax-errors=` value as 4294967295 and then stops before the first
diagnostic of any kind, printing only `compilation terminated due to
-fmax-errors=4294967295.`; the GCC identity does the same.

The stop is prompt. On the compile path the preprocessor (between tokens and
between directives) and the parser (at its next block item or external
declaration, leaving open blocks open without end-of-input errors) stop once
the queued errors at distinct places, which the reporter never folds
together, reach twice the stopping error; extension diagnostics, which
`__extension__` may still suppress, are not counted. Semantic analysis stops
reading block items and external declarations once it has itself reported
the stopping error. bcc writes preprocessing errors first, then the parser's
in source order with the warnings, then semantic analysis's in the order
found, so nothing a stopped phase would have reported comes before the
stopping error. Each file is still lexed whole when it is opened and a unit
parsed whole before analysis, so a flood of semantic errors costs the parse.
`-E` writes its whole text, as Clang's does, and only the diagnostics stop. The library (`pipeline`) has no limit by default: the limit
is a `CompilerConfiguration` setting (`with_error_limit`), which the command
line sets.

These warnings gained a group for the pragmas to name, which the command line
now controls too: `cpp` (`#warnings` in Clang) for `#warning`, Clang's
`c23-extensions` (also `c2x-extensions`) for its C23 directives, Clang's
`#pragma-messages` for `#pragma GCC warning`, GCC's `pragmas`, and Clang's
`extra-tokens`, `deprecated-pragma`, `pragma-once-outside-header`,
`pragma-system-header-outside-header`, `include-next-outside-header`,
`include-next-absolute-path`, `invalid-pp-token` and `macro-redefined`.

Differences that remain:

- A `#pragma` directive inside macro arguments governs the tokens after it. GCC
  applies it only past the invocation's start, and Clang rejects the directive.
- A problem in a `_Pragma` is located in its string (`<pragma string>`), not at
  the operator or the macro invocation, as for other pragma diagnostics.
- A warning bcc has no group for, such as a repeated `const` or a semantic
  warning without one, or a specific extension group such as Clang's
  `-Wzero-length-array`, takes no pragma; extensions answer to `-Wpedantic`.
- GCC's "declared `static` but never defined" reads the settings at the end of
  the unit; bcc reads them at the declaration, as for "defined but not used".
- `#pragma GCC diagnostic ignored_attributes` is accepted and has no effect, and
  `-Wsystem-headers` is accepted and does not bring out a system header's
  warnings.
- Clang's fatal error stops its compilation where it arises. bcc reports in
  phases, so a semantic warning on an earlier line than a preprocessor's fatal
  error goes unreported.
- `cl` warns about a bad `#pragma warning` line (C4081 and others); bcc ignores
  it. clang-cl's words are reproduced.
- As in `cl`, `default` and a level specifier (`4: 4100`) show a numbered
  warning from that level again, undoing a `/wd` or `/we`, and `disable` and
  `error` replace a level; `once` shows it from its own level, the first
  time only, and `suppress` withholds it on the pragma's line and the next;
  when that next line is a `push`, until the `push`'s `pop`, since `cl`'s
  `suppress` then pops the `push`'s entry rather than its own.
  Under `/W0` a pragma brings nothing back, where `cl`'s `push, 4` or `error`
  would: bcc's `/W0` is `-w`.

## System headers

A header is a **system header** when it was found through a system directory,
following GCC's classification ("System Headers" in the GCC preprocessor
manual): an `-isystem` directory, `C_INCLUDE_PATH`, the resource directory, the
C library's `--sysroot` directories, or an `-idirafter` directory. A header
found beside a system header (a `"…"` include from it) is one too. A header
found through `-iquote`, `-I`, `CPATH` or beside a user file, one named by an
absolute path, and the primary source file are not. `#pragma GCC
system_header` (also through `_Pragma`) makes the rest of the current header
a system header; in the primary source file it is ignored with a warning, as
in GCC and Clang. A `#line` directive gives the following lines a new file
identity that is not a system header. A GNU line marker (`# 12 "file.c" 1 3`),
the form `-E` writes, is read as `#line 12 "file.c"`. Flag 3 makes the
following lines a system header until the next line marker in the same
physical file, which ends the region unless it has flag 3 too, as GCC and
Clang read preprocessed output; the other flags are ignored, and a `#line`
directive does not end the region. The flags must come in GCC's order, one of
`1` or `2`, then `3`, then `4` (only after `3`): the first token out of that
order is an error ("invalid flag"), and it and the flags after it are ignored,
so `1 2 3` or `1 wat 3` makes no system header. A header included from a
system header, a marked region or the part after `#pragma GCC system_header`
included, is a system header too however it is found (beside the includer,
through `-I`, or by an absolute path), as GCC takes the including position's
status. A header that is a system header by its
directory or pragma stays one. So `-E` output compiled again withholds its
system headers' warnings, also from ordinary source. Already
preprocessed input (`.i`, `-x cpp-output`) is read as GCC's
`-fpreprocessed` reads it: phases 1 and 2 replace no trigraph and delete no
line splice (CR and CRLF still end lines), no macro, builtin or not, is
replaced, and only line markers, `#pragma`, `#ident`, `#sccs`, `#define` and
`#undef` whose `#` starts the line are directives; any other directive is an
error. `#pragma GCC warning` and `#pragma GCC
error` report their macro-replaced string operand (optionally parenthesized,
adjacent literals concatenated) as a warning or an error, as GCC and Clang do;
any other operand is an error. glibc's `__glibc_macro_warning`, which bcc
reaches as Clang does, uses the warning form for deprecated macros.

Inside a system header, warnings, extension diagnostics and warning-group
diagnostics are withheld, the latter two at every severity, except the
message of a `#warning` directive, which GCC and Clang also emit there
(`#pragma GCC warning` stays withheld, as in GCC): under
`-pedantic-errors` an extension in a system header is not reported, and
neither is an `-Wincompatible-pointer-types`, `-Wint-conversion` or
`-Wincompatible-function-pointer-types` error, matching Clang, where such
diagnostics are warnings that default to or are promoted to errors and are
not emitted from system headers. Policy-governed
preprocessor diagnostics (macro redefinitions, `__VA_ARGS__` and `__VA_OPT__`
outside a variadic macro, empty variadic arguments, the `#if` comma operator,
`defined` produced by a function-like macro, a backslash in a quoted header
name) count as extensions. Errors, such as syntax errors, constraint violations
that are errors by default, and `#error`, are always reported.

The diagnostic's expansion location decides, as in Clang: for a token that a
macro expansion produced, where the outermost invocation begins, and
otherwise the token itself. The preprocessor records that location for every
output token it expands from a macro (`Context::record_expansion_start`), and
the record lasts for the whole translation unit, so semantic analysis reads
it too. A diagnostic in user code about something a system header declared or
defined, such as a redefinition of the header's macro, is reported, and so is
a construct that a system header's macro supplies to user code, like a
`long long` in C89 code or `SYS_SET(ip)` assigning an `unsigned *`, which is
reported at the user's invocation; a user macro expanded inside a system
header is withheld. Tokens of a macro argument take the invocation too, where
Clang would point at the argument's spelling; that changes only the column.
Preprocessing diagnostics keep their own locations. Suppression happens when
the diagnostic is reported, so withheld diagnostics are not counted.

## Decisions

- Macro redefinitions that change the form, parameters or replacement list are
  warnings, and errors under `-pedantic-errors`, as in GCC and Clang
  (`-Wmacro-redefined`); C99 §6.10.3p2 requires only a diagnostic. The new
  definition replaces the old one. A change of form is reported once.
- A `defined` operator that macro replacement produces in `#if` is undefined
  behavior (C99 §6.10.1p4). As in GCC and Clang, it is evaluated once the
  replacement list's parameters are replaced and its `##` operators applied,
  and its operand is not macro-replaced, so MinGW-w64's
  `defined(__INTRINSIC_DEFINED_ ## name)` works. It is diagnosed as Clang's
  `-Wexpansion-to-defined` is: from an object-like macro or a macro argument it
  is a warning under every policy; from a function-like replacement list,
  including a `defined` formed by `##`, it is a policy-governed extension. The
  diagnostic is placed at the outermost invocation, so it is withheld inside a
  system header but reported where a user file expands the system macro, as in
  GCC and Clang.
- C2y `__STDC_VERSION__` is `202400L`, following the
  [Clang user manual](https://clang.llvm.org/docs/UsersManual.html#differences-between-various-standard-modes).
  GCC used `202500L` in its
  [initial C2y implementation](https://gcc.gnu.org/pipermail/gcc-patches/2024-June/654270.html).
  Draft versions are implementation choices, not conformance claims.
- C2y scope is `0o` octal prefixes and `\x{}`/`\o{}` delimited escapes in the
  lexer, and `_Countof`, case ranges, selection declarations, named loop
  control, and type-controlling `_Generic` in the parser. Further draft
  features need an explicit matrix row and a supporting primary source.
- Reserved standard keywords stay recognized in older modes and are diagnosed
  by origin. C23 non-reserved aliases stay identifiers before C23; GNU `typeof`
  and `asm`, and GNU89 `inline`, are exceptions. `restrict` stays an identifier
  before C99 unless written with a reserved GNU alternate spelling.
- `_Alignas`/`alignas`, `_Static_assert`/`static_assert`, `_Bool`/`bool`, and
  `_Thread_local`/`thread_local`/GNU `__thread` share kinds. Aliases keep their original
  spelling for policy diagnostics, and token contents preserve it for parser
  consumers.
- Reserved GNU spellings are no extension diagnostic under any policy, since
  neither GCC nor Clang reports them under `-pedantic(-errors)`: the alternate
  keywords (`__inline__`, `__const`, `__signed__`, `__restrict__`,
  `__volatile__`, `__alignof__`, `__typeof__`, `__thread`, even in a revision
  without the keyword), `__attribute__`, `__asm__` statements and labels,
  `__real__`, `__imag__`, `__builtin_types_compatible_p`,
  `__builtin_choose_expr`, `__builtin_convertvector`, `__builtin_bit_cast`,
  and calls of `__builtin_*` functions. Only `__complex` and `__complex__`
  report the C99 origin of complex types before C99, as GCC and Clang do,
  and under every identity but Clang's `__builtin_complex` does too, as GCC
  reports it. Where the compilers differ, the identity decides: GCC reports
  `__int128` and `__label__` and Clang does not; Clang reports `__auto_type`
  and GCC does not. The GNU constructs spelled without a reserved name (case
  ranges, `?:` with an omitted operand, statement expressions, zero-length
  arrays and the like) stay reported.
- GNU alternate keywords map to existing C99 kinds where they exist. `__asm__`
  and reserved `__asm` accept GNU assembly in every mode, and file-scope
  `__asm` is always GNU. With MS assembly enabled, a statement `__asm` followed
  by `(`, `volatile`, `inline` or `goto` selects GNU
  grammar and anything else selects MSVC block or line grammar; `_asm` stays
  gated by the MS assembly flag. GNU `__inline` remains available with MSVC
  inline disabled because its GNU spelling is independently reserved. With its
  flag enabled, the preprocessor consumes `__pragma` as an operator before
  keyword classification.
- GNU/MSVC policy diagnostics stay active in their enabled dialects under
  pedantic options. `_Imaginary` reports the baseline unsupported-type
  diagnostic; classification does not claim imaginary type semantics.
- Implicit int and implicit function declarations are removed C89 features,
  not GNU extensions. Semantic analysis reports them under
  `-Wimplicit-int` and `-Wimplicit-function-declaration`, whose severity
  follows the identity and the revision
  ([C type-safety permerrors](#c-type-safety-permerrors-2026-11-02)). A call
  to an undeclared function declares it as C89 did, in every revision but
  Clang's C23. Known library names use the complete library prototype, as
  Clang does; all other names retain unprototyped int returns. Explicit
  declarations keep the user's type.
  Ordinary non-call identifier lookup never creates an implicit declaration.
- `__STRICT_ANSI__` is an implementation macro outside §6.10.8's protection, so
  `#undef` and `#define` apply to it as to any macro, as in GCC. The GNU builtins
  `__COUNTER__`, `__has_attribute`, and `__has_builtin` may be redefined or
  undefined with a warning; ISO predefined macros and C23 query names stay
  protected.
- `__LINE__` and `__FILE__` follow the claimed compiler. One spelled in the
  source, in a macro argument too, has its own line. One spelled in a
  replacement list has the line of the innermost macro being replaced whose
  name was spelled in the source, which a `#define` line does not hold
  (`preprocessing/runtime/location.rs`): `T(__LINE__)` in the body of `L`,
  and `OBJ` expanded in `ID(OBJ)` there, are at `L`'s invocation. For GCC
  that name must also have been read from the source or from an argument
  being expanded, so a macro whose name an argument supplied and whose call
  a body completes (`#define F(m) m()` called as `G(\nE)` through
  `#define G(x) F(x)`) is at the outer `G`'s line; Clang gives `E`'s line,
  as the Clang identities do. Clang gives a multi-line invocation's body the
  line of its closing parenthesis, which bcc does not reproduce.
- Because `e sign` may follow `' nondigit` in the pp-number grammar,
  `0x1'e+1` is one invalid pp-number, as GCC lexes it.

## Testing evidence

- Parser: `parsing::tests::standards`, `gnu`, `msvc` and `dialect_regressions`
  cover each feature in every revision, enabled and disabled gates, all policy
  severities, immutable nodes, provenance, every input prefix, recovery with a
  following declaration, and deep nesting. `node_sizes` pins the new nodes.
- Lexer and preprocessor: `preprocessing::tests::language_modes` and the
  regression modules beside it; token snapshots under `tests/fixtures/lexing/`
  pin the mode-dependent token streams, including the ISO, GNU and MSVC parser
  seams.
- CLI: [`tests/integration/cli.rs`](tests/integration/cli.rs) covers flag
  parsing and overrides;
  [`tests/integration/language_cli.rs`](tests/integration/language_cli.rs) runs
  every accepted standard spelling through preprocessing, parsing and syntax
  inspection, with GNU and MSVC programs, disabled gates and malformed
  cross-phase input.
- Diagnostics: golden inputs under `tests/fixtures/diagnostics/` take optional
  `.args` sidecars that select mode and policy; see its `COVERAGE.md`.
- Hosted translation:
  [`tests/integration/hosted_cli.rs`](tests/integration/hosted_cli.rs) covers the
  execution environment, the header search order and its options, resource
  headers chained to the fake glibc-like library under
  `tests/fixtures/hosted/`, `mm_malloc.h` against POSIX-, MinGW-w64- and
  MSVC-like runtimes, compiler identity per mode against Clang, and the
  system-header classification of every search group.
- Allocation: [`tests/allocation_count.rs`](tests/allocation_count.rs) checks
  that ISO, GNU, MSVC and pedantic-suppression parsing, and diagnostic
  rendering, make no global allocations.

## Performance

Measured 8 October 2026 against `main` at `938c0c2`: Windows x86-64, Rust
1.99.0, native LLVM 23.1.1 with fat LTO, `benchmarking-internals` without
`portable-simd`, unchanged strict-C99 benchmark inputs, seven interleaved
Criterion `--quick` runs, minimum point estimates. Treat the small sample set
as indicative.

| Pipeline | Change vs `main` |
| --- | ---: |
| Lexer only | -2.5% to +2.4% |
| Phases 1-6 | +1.0% to +4.8% |
| Full pipeline, phases 1-7 | +4.0% to +9.2% |
| Parser only | +8.9% to +16.2% |

Parser driver steps per token are unchanged. Retained syntax grows the
translation-unit arena by 3-15 MiB on the three large workloads; preprocessing
and expansion arenas are unchanged. The main parser causes identified so far are
general `TokenType` equality used for scalar keyword and operator tests,
`ParseFrame` widening from 144 to 176 bytes, and `Declaration` growing from 56
to 72 bytes. Fixes are pending.

## Target macro exclusions

Each name omitted from the pinned Clang target dump is listed individually.
The first two categories identify separate ownership, rather than unsupported
C features. `__STDC__`, version/strictness and embed constants remain in the
existing language-mode builtin mechanism. Clang's own identity macros
(`__clang__` and its version, `__llvm__`, `__VERSION__` and the literal
encodings) are not excluded: bcc claims the pinned Clang, so they are frozen
with each target. Feature promises below require further semantic or
backend work before they can be enabled.

The standard's macros follow each compiler, as `-dM -E` of Clang 23 and
GCC 14 lists them per language mode, target and `-undef`: the Clang
identities define `__STDC_UTF_16__` and `__STDC_UTF_32__` in every mode and
leave `__STDC__` out on the MSVC target, under Microsoft compatibility;
the GCC identity defines the UTF macros from C11 and no `__STDC_EMBED_`
macro (GCC 14 has no `#embed`); no identity defines
`__STDC_MB_MIGHT_NEQ_WC__`; `-undef` keeps `__STDC__`, `__STDC_VERSION__`,
`__STDC_HOSTED__`, the UTF macros and Clang's `#embed` ones, and drops the
target's (`__STDC_NO_THREADS__`). GCC's `<stdc-predef.h>`, which it
includes unless `-nostdinc` or `-ffreestanding`, adds its own.

| Macro | Reason |
| --- | --- |
| `_MSC_BUILD` | Compiler identity/version or hosted-mode contract owned separately. |
| `_MSC_EXTENSIONS` | Compiler identity/version or hosted-mode contract owned separately. |
| `_MSC_FULL_VER` | Compiler identity/version or hosted-mode contract owned separately. |
| `_MSC_VER` | Compiler identity/version or hosted-mode contract owned separately. |
| `_MSVC_CONSTEXPR_ATTRIBUTE` | The advertised pragma/attribute semantics are not implemented. |
| `_MSVC_TRADITIONAL` | Traditional Microsoft preprocessing is not implemented; bcc uses its conforming preprocessor. |
| `_M_FP_CONTRACT` | MS floating code-generation modes are not implemented. |
| `_M_FP_PRECISE` | MS floating code-generation modes are not implemented. |
| `__BITINT_MAXWIDTH__` | The widest _BitInt follows the compiler identity; defined beside the identity macros. |
| `__CONSTANT_CFSTRINGS__` | Objective-C and CoreFoundation string intrinsics are not implemented. |
| `__FPCLASS_NEGINF` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_NEGNORMAL` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_NEGSUBNORMAL` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_NEGZERO` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_POSINF` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_POSNORMAL` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_POSSUBNORMAL` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_POSZERO` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_QNAN` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__FPCLASS_SNAN` | The masks of __builtin_isfpclass follow the compiler identity; defined beside the identity macros. |
| `__GCC_CONSTRUCTIVE_SIZE` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__GCC_DESTRUCTIVE_SIZE` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__GCC_HAVE_DWARF2_CFI_ASM` | Follows the unwind tables and -g on ELF targets; defined beside the identity macros. |
| `__GNUC_MINOR__` | Compiler identity/version or hosted-mode contract owned separately. |
| `__GNUC_PATCHLEVEL__` | Compiler identity/version or hosted-mode contract owned separately. |
| `__GNUC_STDC_INLINE__` | Compiler identity/version or hosted-mode contract owned separately. |
| `__GNUC__` | Compiler identity/version or hosted-mode contract owned separately. |
| `__GXX_ABI_VERSION` | C++ ABI and type-info semantics are not implemented. |
| `__GXX_TYPEINFO_EQUALITY_INLINE` | C++ ABI and type-info semantics are not implemented. |
| `__MEMORY_SCOPE_CLUSTR` | Scoped atomic operations and memory scopes are not implemented. |
| `__MEMORY_SCOPE_DEVICE` | Scoped atomic operations and memory scopes are not implemented. |
| `__MEMORY_SCOPE_SINGLE` | Scoped atomic operations and memory scopes are not implemented. |
| `__MEMORY_SCOPE_SYSTEM` | Scoped atomic operations and memory scopes are not implemented. |
| `__MEMORY_SCOPE_WRKGRP` | Scoped atomic operations and memory scopes are not implemented. |
| `__MEMORY_SCOPE_WVFRNT` | Scoped atomic operations and memory scopes are not implemented. |
| `__OPTIMIZE__` | Defined by the identity macro builder when optimization is enabled. |
| `__OPTIMIZE_SIZE__` | Defined by the identity macro builder for `-Os` and `-Oz`. |
| `__NO_INLINE__` | Defined by the identity macro builder when optimization is disabled. |
| `__NO_MATH_ERRNO__` | Defined by the identity macro builder from the floating-point options and, under Clang's rules, the target's default (musl and WebAssembly). |
| `__OBJC_BOOL_IS_BOOL` | Objective-C and CoreFoundation string intrinsics are not implemented. |
| `__OPENCL_MEMORY_SCOPE_ALL_SVM_DEVICES` | Scoped atomic operations and memory scopes are not implemented. |
| `__OPENCL_MEMORY_SCOPE_DEVICE` | Scoped atomic operations and memory scopes are not implemented. |
| `__OPENCL_MEMORY_SCOPE_SUB_GROUP` | Scoped atomic operations and memory scopes are not implemented. |
| `__OPENCL_MEMORY_SCOPE_WORK_GROUP` | Scoped atomic operations and memory scopes are not implemented. |
| `__OPENCL_MEMORY_SCOPE_WORK_ITEM` | Scoped atomic operations and memory scopes are not implemented. |
| `__PIC__` | Relocation-model macros follow -fpic, -fpie and -fno-pic; defined beside the identity macros. |
| `__PIE__` | Relocation-model macros follow -fpic, -fpie and -fno-pic; defined beside the identity macros. |
| `__PRAGMA_REDEFINE_EXTNAME` | The advertised pragma/attribute semantics are not implemented. |
| `__SEG_FS` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__SEG_GS` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__STDC_EMBED_EMPTY__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__STDC_EMBED_FOUND__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__STDC_EMBED_NOT_FOUND__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__STDC_HOSTED__` | Compiler identity/version or hosted-mode contract owned separately. |
| `__STDC_UTF_16__` | Follows the language; written by the Clang identities' macros. |
| `__STDC_UTF_32__` | Follows the language; written by the Clang identities' macros. |
| `__STDC_VERSION__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__STDC__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__STRICT_ANSI__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__code_model_small__` | Code generation, relocation and optimization policy are not implemented. |
| `__pic__` | Relocation-model macros follow -fpic, -fpie and -fno-pic; defined beside the identity macros. |
| `__pie__` | Relocation-model macros follow -fpic, -fpie and -fno-pic; defined beside the identity macros. |
| `__seg_fs` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__seg_gs` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__tune_k8__` | Code generation, relocation and optimization policy are not implemented. |

## GCC target macros

Under the GCC identity (`--gcc-mode`, `--compiler-identity=gcc`) the Linux
targets read GCC 14.2's own predefined macros instead of the pinned Clang's:
`src/target/gcc/x86_64-unknown-linux-{gnu,musl}-{c11,gnu17}.h`, frozen by
`scripts/update_gcc_target_macros.py --cc1 PATH` from GCC 14.2's `cc1` (the
musl listing with `-mmusl`). `cc1` runs without the distribution driver, so
Ubuntu's defaults (`-fPIE`, `-fstack-protector-strong`, `-fcf-protection`)
stay out. The listing differs from Clang's in more than spelling (hex limits,
`long int`, `c ## L`, 36-digit floating constants, `__DECIMAL_DIG__` 21):
glibc's GCC makes `int_fast16_t` and `int_fast32_t` `long`
(`__INT_FAST16_TYPE__ long int`, width 64), where Clang says `short` and
`int`, and GCC defines none of Clang's own families (`__clang__`,
`__CLANG_ATOMIC_*`, `__INT8_FMTd__` and the other `printf` formats,
`__INT64_C_SUFFIX__` and the other constant suffixes, `__LLONG_WIDTH__`,
`__BOOL_WIDTH__`, `__UINTMAX_WIDTH__`, `__UINTPTR_WIDTH__`, `__POINTER_WIDTH__`,
`__LITTLE_ENDIAN__`, `__NO_MATH_INLINES`, `__FLOAT128__`, `__WINT_UNSIGNED__`).
It defines `__FLOAT_WORD_ORDER__` and `__MMX_WITH_SSE__`, which Clang does not,
and `__GCC_ASM_FLAG_OUTPUTS__`, since bcc lowers `=@ccCOND` flag outputs (the
Clang tables still leave it out).
The MinGW-w64 and WebAssembly targets have no GCC listing: the GCC identity
reads Clang's there without Clang's own families, spelling Clang's
`__CLANG_ATOMIC_*` as GCC's `__GCC_ATOMIC_*`, which Clang's MSVC target lacks. In C23 the identity adds
GCC's `__CHAR8_TYPE__` and keeps only GCC's spelling of the `char8_t`
lock-free macro. bcc's `<stdatomic.h>` reads `__GCC_ATOMIC_*` where there is
no `__CLANG_ATOMIC_*`.

On glibc, hosted and without `-nostdinc`, the GCC identity reads
`<stdc-predef.h>` before the `-include` files, as GCC does (its
`TARGET_C_PREINCLUDE`): glibc defines `__STDC_IEC_559__`,
`__STDC_IEC_559_COMPLEX__`, `__STDC_IEC_60559_BFP__`,
`__STDC_IEC_60559_COMPLEX__` and `__STDC_ISO_10646__` there, the first four
only while `__GCC_IEC_559` is positive, so not under `-ffast-math`. A missing
header is no error. `-M` lists it and `-H` does not, as with GCC. The Clang
identity reads none, as the pinned Clang does not.

`tests/integration/personality_cli.rs`
(`gcc_mode_predefines_the_host_gccs_macros`) compares the whole `-dM` listing
with the host GCC 13 or later in C99, GNU89, C11, GNU17, C2X and at `-O2`, apart
from the version, Ubuntu's driver defaults, and the exclusions below that bcc
does not define. `__STDC_MB_MIGHT_NEQ_WC__` stays a bcc builtin, which GCC does
not define. The macros another part of bcc writes for the GCC identity (the
interchange types' characteristics, `__GCC_IEC_559`, `__FLT_EVAL_METHOD__`,
the widths GCC spells otherwise and the identity claim) are left out of the
frozen listing too.

| Macro | Reason |
| --- | --- |
| `__ATOMIC_HLE_ACQUIRE`, `__ATOMIC_HLE_RELEASE` | Hardware lock elision memory-order bits are not implemented. |
| `__BFLT16_*`, `__FLT128_*`, `__FLT16_*`, `__FLT32X_*`, `__FLT32_*`, `__FLT64X_*`, `__FLT64_*`, `__FLT_EVAL_METHOD_TS_18661_3__` | Interchange floating characteristics follow the types the identity provides (target/interchange_floats.rs). |
| `__BITINT_MAXWIDTH__` | The widest _BitInt follows the compiler identity; defined beside the identity macros. |
| `__DBL_IS_IEC_60559__`, `__FLT_IS_IEC_60559__`, `__LDBL_IS_IEC_60559__`, `__VERSION__` | Part of the GCC identity claim, written beside the identity macros. |
| `__DEC128_*`, `__DEC32_*`, `__DEC64_*`, `__DECIMAL_BID_FORMAT__`, `__DEC_EVAL_METHOD__` | Decimal floating characteristics follow the targets that have the types (target/interchange_floats.rs). |
| `__FLT_EVAL_METHOD__`, `__GCC_IEC_559`, `__GCC_IEC_559_COMPLEX`, `__LONG_LONG_WIDTH__`, `__NO_INLINE__`, `__SCHAR_WIDTH__`, `__STDC_UTF_16__`, `__STDC_UTF_32__` | Follows the options and language mode; written by the GCC identity's macros. |
| `__GCC_CONSTRUCTIVE_SIZE`, `__GCC_DESTRUCTIVE_SIZE`, `__SEG_FS`, `__SEG_GS` | Vector/CPU intrinsics, inline assembly and address-space semantics are not implemented. |
| `__GCC_HAVE_DWARF2_CFI_ASM` | Follows the unwind tables and -g on ELF targets; defined beside the identity macros. |
| `__GNUC_EXECUTION_CHARSET_NAME`, `__GNUC_MINOR__`, `__GNUC_PATCHLEVEL__`, `__GNUC_STDC_INLINE__`, `__GNUC_WIDE_EXECUTION_CHARSET_NAME`, `__GNUC__`, `__STDC_HOSTED__` | Compiler identity/version or hosted-mode contract owned separately. |
| `__GXX_ABI_VERSION` | C++ ABI and type-info semantics are not implemented. |
| `__HAVE_SPECULATION_SAFE_VALUE` | __builtin_speculation_safe_value is not implemented. |
| `__PIC__`, `__PIE__`, `__pic__`, `__pie__` | Relocation-model macros follow -fpic, -fpie and -fno-pic; defined beside the identity macros. |
| `__PRAGMA_REDEFINE_EXTNAME` | The advertised pragma/attribute semantics are not implemented. |
| `__SIZEOF_FLOAT80__` | The __float80 type is not implemented. |
| `__STDC_VERSION__`, `__STDC__`, `__STRICT_ANSI__` | Existing language-mode preprocessor builtin; not a target definition. |
| `__code_model_small__` | Code generation, relocation and optimization policy are not implemented. |

## Atomic front-end support (2026-10-09)

`_Atomic(T)` and qualifier syntax share a distinct canonical atomic type. C11
and later are native; earlier revisions use the existing extension policy.
The type specifier rejects qualified, atomic, array, function and incomplete
operands. Qualifier syntax rejects arrays, functions and incomplete objects,
but can qualify an existing qualified or atomic typedef, as Clang does.
Lvalue conversion removes atomicity; assignments and increments retain their
ordinary C value result. Atomic casts retain their atomic type and do not
qualify as integer constant expressions.

The three builtin families are type generic, with eligible object pointers,
value/buffer conversions and result types checked. Constant invalid operation
orders are warnings; fences accept any integer-convertible order. Failure
orders cannot release, but need not be weaker than the success order in the
pinned Clang. GNU generic buffers and compare-exchange expected buffers warn
when their conversions discard qualifiers. Only lock-free queries fold:
1/2/4/8-byte operations and the zero-size query are lock-free on the four
default targets; 16-byte `is_lock_free` remains runtime: on Linux a call
of libatomic's `__atomic_is_lock_free`, as GCC and Clang emit (2026-12-12). An `always_lock_free`
query with a constant size can fold false. Pointer type alignment and typed
null pointers affect GNU lock-free queries, as in Clang.

As of 2026-10-16, atomic objects and all modeled builtin spellings execute in
the interpreter and LLVM backend. Aggregate operations use the platform
libatomic runtime; the native backend explicitly refuses atomic instructions.
See [atomic execution](middle-end.md#atomic-execution) for ordering, runtime
requirements and the extended-float interpreter limit.

The macro oracle now includes memory orders, supported lock-free promises and
legacy compare-and-swap widths. Its C23 additions have separate per-target
files because MSVC omits GCC spellings. Memory-scope extensions remain excluded.
`python scripts/update_target_macros.py --check` checks the C11/GNU17 contract
and C23 atomic additions against the pinned Clang.

`_Generic` now resolves associations and propagates the selected expression's
type, value category and constant value. This makes the atomic result-type
probes effective in bcc. Incomplete/void generic associations (a C2y extension
in Clang) remain outside the supported subset; void builtin results are
checked directly by semantic unit tests.

## Binary128 and type-generic math (2026-10-09)

`__float128`, `_Complex __float128` and `q`/`Q` floating suffixes are GNU
extensions in every ISO mode, governed by `Float128` and suppressed by
`__extension__` or system-header provenance. Linux GNU, Linux musl and MinGW
use IEEE binary128 (16 bytes, alignment 16), distinct from x87 long double,
with greater arithmetic rank. Complex binary128 occupies 32 bytes with
alignment 16. MSVC rejects the explicit type spelling, matching the pinned Clang 23.1.1,
but still accepts binary128 literals and their internal types through `typeof`.
Clang's target definitions now retain `__SIZEOF_FLOAT128__` on the three GNU
triples and `__FLOAT128__` on Linux. Clang defines no `__FLT128_*__` macros;
none are invented. The macro oracle has 82 documented exclusions.

The pinned Clang rejects native `_Float128`, `_Float32`, `_Float64`,
`_Float32x`, `_Float64x`, and `f128`/`F128` suffixes in C11, C17, GNU17,
C23 and GNU23. bcc follows that contract by default: glibc supplies its
`_FloatN` typedefs, so the names must stay identifiers. `-ffloatn-types`
(`CompilerConfiguration::with_interchange_float_types`, see
[Interchange floating types](#interchange-floating-types-2026-10-26)) gives
GCC 7's contract instead, and the `gcc` identity turns it on. Because bcc claims Clang, glibc's own `bits/floatn.h` enables
`__HAVE_FLOAT128` through `__glibc_clang_prereq (3, 9)` and declares the
complex type as `_Complex float __attribute__ ((__mode__ (__TC__)))`. The GNU
`mode` attribute selects real (`SF`, `DF`, `XF`, `TF`, `KF`) and complex
(`SC`, `DC`, `XC`, `TC`, `KC`) floating modes as Clang resolves them: `T`
and `K` name binary128 on the targets that spell `__float128`, and `X` the
x87 format where `long double` uses it. The earlier private `bits/floatn.h`
bridge, which compensated for the GCC 4.2.1 claim without Clang's, is gone.

`__typeof__`, compatible-type tests, choose-expression selection, generic
selection, type classification, and real/imaginary components now have
semantic types and constant eligibility.

`typeof(expression)` retains intrinsic typedef and record alignment while
excluding alignment attached only to an object's, member's or parameter's
storage; GNU `__alignof__(expression)` still observes that storage alignment.
An expression of an array type of unknown size has its element type's
alignment there: under GCC's rules a declared object or member (a flexible
array member, `extern int a[];`), as GCC refuses another such expression
(`__alignof__(*(int (*)[])p)`) as incomplete; under Clang's any. `_Alignof`
and `__alignof__` of such a type name are errors under GCC's rules, as in
GCC 14, and give the element type's alignment under Clang's, as Clang 23
does in every mode (a C2y change). Before C2y, Clang's `-pedantic` note
follows `_Alignof` and `alignof` of it (not `__alignof__`, and not inside
`__extension__`), in its words and group: "'alignof' on an incomplete array
type is a C2y extension [-Wc2y-extensions]". `-Wc2y-extensions` turns it on
without `-pedantic` and `-Wno-c2y-extensions` off, and Clang's
`#pragma clang diagnostic` naming `-Wc2y-extensions` maps it as one naming
`-Wpedantic` or `-Weverything` does (Clang's `-Wpre-c2y-compat` note in C2y
is not given); bcc files no other diagnostic under that group (its other C2y notes name `-Wpedantic`, where
Clang names `-Wc2y-extensions`), and says the option is partly implemented.
Equal arithmetic operands retain their aligned typedef type, subject to the
usual promotions. A later object redeclaration supplies its typedef-derived
alignment, while explicit object alignment requests remain inherited.

Lowering diagnostics for unmodeled types retain the actual construct through
typedefs, arrays and record members: `_BitInt`, decimal types,
types GCC infers from bit-fields, MSVC pointer modifiers or
`ext_vector_type` (fixed-underlying enums were among them until they were
modeled; see "C23 enumerations"). They no longer list unrelated possible causes.

The reachable old-GCC glibc
`tgmath.h` path uses these primitives, not `__builtin_tgmath`; the pinned
Clang rejects that builtin, which bcc provides under the GCC identity
(see [Decimal floating types](#decimal-floating-types-2026-12-11)). The embedded LLVM 23.1.1 resource `tgmath.h`
uses arithmetic promotion overloads, real/complex selection and an unavailable
variadic fallback. It is checked against pinned Clang in C17, GNU17 and C23
on all four targets. Its binary128 calls retain Clang's ambiguous-overload
diagnostic; the header does not define a binary128 promotion overload. The
resource and its LLVM license are distributed together under `src/headers/`.
bcc changes it in three places. Where the interchange floating types are on
(`__FLT32_MANT_DIG__` under `__bcc__`), `_Float32`, `_Float64`, `_Float32x`,
`_Float64x` and their complex types promote to the standard type with the
same format, so a call gives the value GCC's `_FloatN` function gives, with
the standard type as its type; `_Float128` stays refused like `__float128`,
and `nexttoward` refuses a `_FloatN` first argument, as GCC's tgmath does
(the C library has no such function). And under the GCC identity `conj` of
a real argument returns imaginary part -0, the conjugate of the +0 a real
number has as a complex one (§7.22p6, §7.3.9.3), as glibc and GCC give;
otherwise it returns the argument with +0, as Clang's header and the pinned
Clang do.

Binary128 literals are parsed exactly with arena-backed integer rational
conversion and one IEEE round-to-nearest-even step. Since 2026-10-27
binary128 arithmetic, comparisons and casts fold with software IEEE
binary128 arithmetic that rounds and propagates NaNs as libgcc does, so a
cast of a binary128 constant to an integer type is an integer constant
expression and static initializers hold the run-time bits; only the product
and quotient of two complex values stay unfolded. Programs compute with
binary128 on every back end: `fp128` in LLVM, libgcc's soft-float routines
(`__addtf3`, `__lttf2`, `__extenddftf2` …) in the native back end, and the
same software arithmetic in the interpreter, whose host also provides
glibc's `strtof128`, `strfromf128` and exact `_Float128` math functions.
The x87 helper is never used to approximate binary128. See
[semantic-analysis.md](semantic-analysis.md#binary128-arithmetic-and-folding-2026-10-27)
for verification and limits.

## Interchange floating types (2026-10-26)

`-ffloatn-types` (and `-fno-floatn-types`; the last wins) makes `_Float32`,
`_Float64`, `_Float128`, `_Float32x` and `_Float64x` keywords, as GCC 7 and
later have them in every C mode, with the C23 Annex H constant suffixes
`f32`, `f64`, `f128`, `f32x` and `f64x`, with `f` or `F` but only a lowercase
`x`, as GCC requires (§H.5.1-H.5.2). It is
off by default because glibc's `bits/floatn.h` declares these names as
typedefs for the Clang identity bcc claims by default. The `gcc` identity
(`--compiler-identity=gcc`, which the GCC personality selects), which makes
glibc expect the keywords, turns it on unless `-fno-floatn-types` is given;
`CompilerConfiguration::interchange_float_types` is the explicit choice, or
else whether the identity is GCC's. The `Feature` row is
`InterchangeFloatTypes`: origin C23, so `-pedantic` before C23 warns
"'_Float32' is a C23 extension" where GCC says "ISO C does not support the
'_Float32' type before C23".

Each type is distinct (§H.2.2p3, §H.2.4p2) and has the representation of a
type bcc already lowers: binary32 (`float`), binary64 (`double`, for
`_Float64` and `_Float32x`), the target's `long double` for `_Float64x`, and
binary128 for `_Float128`, which is the same type as `__float128`, as in GCC.
`_Generic`, `__builtin_types_compatible_p` and the usual arithmetic
conversions see the distinct types: within one precision an interchange type
is chosen over `long double`, then `double`, then the extended type
(§H.4.3p1), so `_Float32 + float` is `_Float32` and `_Float32x + double` is
`double`. The classes follow the target's formats: on the MSVC target, where
`long double` is binary64, `_Float64 + long double` is `_Float64` and
`_Float32x + long double` is `long double`, as GCC gives with
`-mlong-double-64`. Default argument promotions apply only to `float`, as in GCC.
`_Complex` combines with each in either order. On the MSVC target, whose
`long double` is binary64 and which has no binary128 type, `_Float64x` and
`_Float128` are refused as unsupported.

With the switch, the `__FLT32_*__`, `__FLT64_*__`, `__FLT32X_*__`,
`__FLT64X_*__` and `__FLT128_*__` characteristics macros are predefined
with GCC 15's x86-64 values (`target/interchange_floats.rs`), omitting the
types the target lacks, with `__FLT_EVAL_METHOD_TS_18661_3__` `0`, which
glibc's `<math.h>` prefers to `__FLT_EVAL_METHOD__`. A personality test
compares them with the host GCC's `-dM -E` (GCC 13 or later) when one is
installed. GCC defines no `__STDC_IEC_60559_TYPES__` for x86-64 and bcc
none either. The constant builtins glibc's GCC paths call
exist: `__builtin_huge_valfN`, `__builtin_inffN`, `__builtin_nanfN` and
`__builtin_nansfN` for `f32`, `f64`, `f32x` and `f64x` (the `f128` ones
already exist). The `nans` family, `__builtin_nans` included, gives a
signaling NaN of the result's format with the tag's payload, bit for bit as
GCC does. A constant conversion within one format (a cast to the operand's
own type, a `?:` arm of the result's type) keeps a signaling NaN, and one
to another format quiets it, explicit or implicit, an initializer's
included, as Clang and GCC do. Clang keeps the payload's leading bits;
under the GCC identity a NaN whose payload is only the bit below the quiet
bit, GCC's encoding of `__builtin_nans("")`'s empty payload, becomes the
default quiet NaN, and so does that payload spelled out
(`__builtin_nans("0x4000000000000")`, `__builtin_nansf("0x200000")`,
`__builtin_nansl("0x2000000000000000")`), which GCC keeps. Without the
switch these builtins are unknown to calls and `__has_builtin`.

Verified against real glibc 2.43 headers (`<math.h>`, `<complex.h>`,
`<stdlib.h>`, `<float.h>`, with and without `_GNU_SOURCE`) under an emulated
GCC 14 identity (`-U__clang__ -U__GNUC__ -D__GNUC__=14 ...`) in C11, GNU17
and C23, and programs using `HUGE_VAL_F32`, `sqrtf32`, `strtof64` and the
builtins print what GCC 15's builds print (`signbit` returns another
nonzero value). The resource `<float.h>` defines GCC's TS 18661-3 names
(`FLT128_MAX`, `FLT32X_EPSILON`, … and, after C17, `FLTN_SNAN`) when
`__STDC_WANT_IEC_60559_TYPES_EXT__` is defined, for each type whose
`__FLTN_MANT_DIG__` is predefined, as GCC's header does; a test checks
`FLT128_*` and `_Float128` arithmetic against GCC 15's output. Limits: the
resource `<tgmath.h>` takes the types with the standard type's functions and
result types (above), and refuses `_Float128`; GNU vector element types and
`__builtin_*f128` math beyond the existing primitives remain unsupported.
Imaginary `_FloatN` constants such as `1.0f32i` are described under
[Imaginary interchange constants](#imaginary-interchange-constants). `_Float16`, `__bf16`
and `__fp16` follow in
[Half-precision floating types](#half-precision-floating-types-2026-10-27).

## Half-precision floating types (2026-10-27)

`_Float16` (C23 Annex H's binary16 interchange type) is a keyword with its
`f16`/`F16` constant suffix for the identities whose compilers provide it on
x86-64 with SSE2: GCC 12 and later, and Clang (`clang` and `clang-cl`), in
every C mode (`Feature::Float16`). MSVC and TCC have no such type, so the
name stays an identifier there. GCC reports the type and the suffix before
C23 under `-pedantic`; Clang reports neither. Out-of-range constants warn
as other floating constants do. The predefined `__FLT16_*__` macros are
Clang's for the Clang identities (the frozen target tables no longer
exclude them) and GCC 15's, with `__FLT16_IS_IEC_60559__`, for the GCC
identity; `<float.h>` defines `FLT16_MANT_DIG` through `FLT16_TRUE_MIN`
under `__STDC_WANT_IEC_60559_TYPES_EXT__` where `__FLT16_MANT_DIG__` is
predefined. `FLT_EVAL_METHOD` and `__FLT_EVAL_METHOD__` stay 0, as both
compilers keep them.

Neither compiler computes in binary16: an operation converts its operands
to `float`, and the excess precision is removed where each compiler removes
it, which bcc follows per identity (verified against GCC 15 and the pinned
Clang on each back end, `tests/integration/half_precision.rs`):

| Use of a `_Float16` value | GCC | Clang |
| --- | --- | --- |
| Operand of `+ - * /`, unary `+ -` | excess kept | excess kept |
| Assignment, cast to `_Float16`, argument, return | rounded | rounded |
| Comparison, truth value | excess | rounded |
| Conversion to another type (`(double)x`, `float f = x`) | excess converted | rounded first |
| `?:`, comma operator | excess kept | rounded |
| `f16` constant | rounded to `float` | binary16 |
| Integer operand of an operation | converted to `float` | converted to `_Float16` |
| Constant expressions (`static_assert`, static initializers) | as above | each operation rounded |

Default argument promotions do not apply (a `_Float16` travels through `...`
as itself), and the System V ABI passes it in the low 16 bits of an SSE
register; structures and unions of halves are classified as usual. Native
code converts with libgcc's `__extendhfsf2` and `__trunc{sf,df,xf,tf}hf2`,
as GCC does without `-mf16c`.

`_Complex _Float16` (4 bytes, alignment 2) computes in `float _Complex`
in both compilers, multiplying and dividing with libgcc's `__mulsc3` and
`__divsc3` (not `__mulhc3`/`__divhc3`), and keeps the excess where a real
`_Float16` does. Both pass it in the low 32 bits of one SSE register, real
part first, as a structure of two halves.

`__bf16` (bfloat16: 8 exponent and 7 fraction bits) is an arithmetic type
in GCC 13 and later and in Clang on x86-64 with SSE2 (`Feature::BFloat16`),
in every mode and without a pedantic diagnostic, since the name is
reserved. It ranks below `_Float16` (`b + h` is a `_Float16`) and follows
the table above in each identity, the conversion of a `__bf16` operand to
`_Float16` included: GCC evaluates `__bf16 + _Float16` in `float`, so
`0x1p20` plus 1 is 1048577 there, while Clang converts the `__bf16` to
`_Float16` first, giving infinity. GCC carries a plain (not excess) value
of one half type converted to the other, by cast or implicitly, as its
exact `float` value: `(_Float16)b` keeps a `__bf16` beyond binary16's range
and `(__bf16)h` keeps binary16's precision. It rounds such a value only to
store, pass or return it, and as an arm of a `?:` whose type is
`_Complex _Float16` when neither arm is an excess-precision expression
(an arithmetic operation or an `f16` constant, seen through parentheses,
unary `+` and `-`, which are exact, the comma operator, `_Generic` and
`__builtin_choose_expr`). GCC's parser folds a cast whose operand is
already a constant node (a literal, an integer constant expression, a cast
of a constant node, the selected operand of a `?:` with a constant
condition, `__builtin_complex` of constant nodes, or arithmetic narrowed
to a standard floating type) and rounds that conversion where its
code does not: `(_Float16)(__bf16)0x1p20` is infinite, but
`(_Float16)(__bf16)-0x1p20` and `(_Float16)(__bf16)(0x1p19 + 0x1p19)`,
whose operands GCC folds only later, are `-0x1p20` and `0x1p20`. bcc
follows each case (`semantic_analysis/excess.rs`), with the known
deviations below;
`scripts/generate_half_matrix.py` writes a program converting every pair
of integer, real and complex types through `+`, `?:` and casts, with each
compiler's output as the expectation (`tests/integration/half_precision.rs`). The ABI passes it as `_Float16`; it is never promoted through `...`.
GCC has `bf16`/`BF16` constants, which `-pedantic` calls a non-standard
suffix, and predefines `__BFLT16_MANT_DIG__` and its relatives (with
`__BFLT16_IS_IEC_60559__` 0); the GCC identity provides both, and the Clang
identity neither, as Clang has neither. Conversions from integers differ:
Clang converts to `float` and rounds that (LLVM's lowering), so a wide
integer rounds twice, while GCC rounds once (through `double`, the x87
format or `__floattibf`); bcc follows the identity. Narrowing calls
libgcc's `__trunc{sf,df,xf,tf}bf2`, and widening shifts the encoding into a
`float`, as both compilers do inline, so a signaling NaN stays signaling
(GCC's `__extendbfsf2`, which it calls before arithmetic, quiets one; that
case alone can differ from GCC). Neither compiler has `_Complex __bf16`.

`__fp16` is Clang's binary16 storage type, which Clang accepts on x86-64
(`Feature::Fp16`, the Clang identities): every operation promotes its
value to `float`, a variadic argument to `double`, and assignment rounds
once; parameters and results of the type, and `_Complex __fp16`, are
refused with Clang's errors. GCC provides `__fp16` only on ARM, so the GCC,
MSVC and TCC identities keep the name an identifier, and GCC's "unknown
type name" follows from that.

Verified against GCC 15 and the pinned Clang on every back end
(`tests/integration/half_precision.rs`: `bfloat16.c`, `complex_half.c`,
`storage_half.c` and the ABI link tests). Limits: GCC's `__builtin_*f16`
constant builtins and `FLT16_SNAN` are absent; imaginary `f16i`
constants are described under
[Imaginary interchange constants](#imaginary-interchange-constants).

### Known GCC-identity folding deviations

bcc models GCC's parse-time folding by constant nodes (above) rather than
GCC's whole folder, so these folded constants still convert differently
under the GCC identity (`(double)` of each, GCC 15). The Clang identity
matches Clang in each.

| Expression | GCC | bcc |
| --- | --- | --- |
| `(_Float16)(__bf16)(1.0 == 1.0 ? 0x1p20 : -0x1p20)` (a comparison or `!` of floating constants as condition) | `inf` | `0x1p+20` |
| `(_Float16)(__bf16)((int)(0x1p19 + 0x1p19) ? 0x1p20 : -0x1p20)` (an integer conversion of arithmetic as condition) | `inf` | `0x1p+20` |
| `(_Float16)(__bf16)(float)(1 ? 0x1p19 + 0x1p19 : -0x1p20)` (a constant `?:` beneath a narrowing cast) | `inf` | `0x1p+20` |
| `(_Float16)(__bf16)(float)(0, (int)(0x1p19 + 0x1p19))` (a comma before an integer conversion) | `inf` | `0x1p+20` |
| `(_Float16)(__bf16)(float)(1e30 + 1e30)` (constants not exact in the narrower type, which GCC does not shorten) | `0x1.94p+100` | `inf` |
| `(__bf16)(h * 1)` (GCC simplifies `x * 1` to `x`) | unrounded | rounded |

Separately, a scalar compound literal in a static initializer, such as
`static double d = (double)((double){0x1p20});`, is refused as not
constant for every type (also on `main`); GCC and Clang accept it.

## Decimal floating types (2026-12-11)

C23's decimal floating types, `_Decimal32`, `_Decimal64` and `_Decimal128`
(§6.2.5 paragraph 13, p. 39; PDF p. 52), are a conditional feature
(§6.10.10.4). bcc provides them as GCC does on x86-64 Linux, in the binary
integer decimal (BID) encoding with libgcc's `__bid_*` routines, under the
GCC identity on the `x86_64-unknown-linux-gnu` and `-musl` targets
(`Target::decimal_types`). The keywords are `Feature::DecimalTypes`, an
extension before C23 that `-pedantic` reports ("'_Decimal32' is a C23
extension" and "'decimal floating constant' is a C23 extension", where GCC
says "ISO C does not support decimal floating-point before C2X" and
"decimal float constants are a C2X feature"); under the Clang identity
they stay what the pinned Clang makes of them, an error ("GNU decimal type
extension not supported"), and a `dd` constant an invalid suffix. The
Windows and WebAssembly targets report "decimal floating types are not
supported on this target": GCC's MinGW conventions for them are unverified,
and neither compiler has them on WebAssembly. GCC defines no
`__STDC_IEC_60559_DFP__`, and bcc defines none either.

Types. Each is a real floating type of its own (`TypeKind::Decimal`, not a
`Scalar`, whose floating types are binary), 4, 8 or 16 bytes with the same
alignment. `sizeof`, `_Generic`, casts, `_Atomic` objects, arrays and
members work as for the other scalar types. The usual arithmetic
conversions (§6.3.1.8 paragraph 1, pp. 48-49; PDF pp. 61-62) take the
wider decimal type and convert an integer operand to it; a standard
floating, complex or vector operand beside a decimal one is an error
("cannot mix operands of decimal floating and other floating types", with
GCC's wording for complex and vector operands), as are `%`, shifts,
bitwise operators and `~` on decimals, decimal bit-fields, array bounds,
`switch` operands, conversions to and from pointers, and `_Complex`,
`unsigned` or `long` with a decimal type. Assignment, initialization, casts
and arguments convert between decimal and binary floating types, as GCC
allows; no default argument promotion applies to a decimal type.

Constants. A constant with the suffix `df`, `dd` or `dl` (or `DF`, `DD`,
`DL`, not mixed in case; never on a hexadecimal constant, §6.4.4.3
paragraphs 1-2) keeps its digits as its coefficient (§6.4.4.3 paragraph 7):
`1.0dd` is 10 × 10^-1 and `1.00dd` 100 × 10^-2, rounded to nearest even
past 7, 16 or 34 digits. A value beyond the greatest finite one becomes an
infinity and a nonzero one that rounds to zero warns, as GCC warns
(`-Woverflow`). GCC's predefined `__DEC32_MANT_DIG__` through
`__DEC128_SUBNORMAL_MIN__`, `__DEC_EVAL_METHOD__` and
`__DECIMAL_BID_FORMAT__` are predefined for the GCC identity on those
targets, and `<float.h>` gives `DEC32_MANT_DIG` through `DEC128_MIN`,
`DEC_EVAL_METHOD`, the `*_SUBNORMAL_MIN` and `*_TRUE_MIN` macros under the
same conditions as GCC's header, and in C23 `DEC_INFINITY`, `DEC_NAN` and
`DEC32_SNAN`, `DEC64_SNAN`, `DEC128_SNAN`, spelled as GCC's header spells
them with the builtins below.

Builtins. GCC 14's 24 decimal builtins exist where the types do
(`src/builtins/decimal.rs`; `__has_builtin` answers 1 for them only under
the GCC identity on those targets): `__builtin_infd32`, `__builtin_nand32`
and `__builtin_nansd32` (and the `d64` and `d128` forms), which fold to the
positive infinity and the quiet and signaling NaNs with a zero payload, as
GCC 13 encodes a decimal NaN whatever its tag; `__builtin_fabsd32`, which
clears the sign bit and keeps the cohort member (`fabsd32(-2.50df)` is
`250E-2`); and the classifications of one fixed type, `__builtin_isnand32`,
`__builtin_isinfd32`, `__builtin_finited32` and `__builtin_signbitd32`. The
type-generic `__builtin_isnan`, `__builtin_isinf`, `__builtin_isinf_sign`,
`__builtin_isfinite`, `__builtin_isnormal`, `__builtin_signbit`,
`__builtin_fpclassify` and `__builtin_issignaling` take a decimal operand
(GCC 14 has no `__builtin_iszero` or `__builtin_issubnormal`; Clang's
`__builtin_isfpclass` takes no decimal operand under any identity, since
Clang has no decimal type), and the comparison builtins `__builtin_isless`
and its kin already did. Constant operands fold, so every one may
initialize a static object; `__builtin_isinf` of a negative infinity folds
to -1, as GCC folds it (for a binary operand too, under the GCC identity),
and is 1 at run time, as libgcc's `isinfd32` gives it. A run-time
`signbit` of a `_Decimal32` is the sign bit in place (`INT_MIN`), as GCC's
code gives it, and 1 for the wider types. GCC 13.3 fails with an internal
error ("in build_real, at tree.cc:2390") on `__builtin_isnormal` and
`__builtin_fpclassify` of a decimal operand everywhere and on
`__builtin_isinf`, `__builtin_isinf_sign` and `__builtin_isfinite` of one at
run time (GCC PR 43374 and PR 102674; GCC 14 was not available to check
whether it still does); bcc gives their C23 values (§7.12.3, a value is normal from
`10^emin`: `1E-95`, `1E-383`, `1E-6143`). GCC calls the library functions
`finited32` (which libgcc lacks, so such a program does not link) for a
run-time `__builtin_finited32` and `nand32` for a NaN tag that is not a
string literal; bcc computes the first in place and refuses the second
("not yet supported by lowering"). bcc folds `__builtin_signbitd32` of a
constant, which GCC 13 does not fold in a static initializer. The ordinary
names GCC also gives `isinfd32`, `isnand32`, `finited32`, `signbitd32` and
`nand32` in its GNU modes are not builtins in bcc: they stay the program's
own. `__builtin_expect` of a value the claimed compiler takes for a
constant folds to that value converted to `long`, as GCC and Clang fold it,
without evaluating the expected value, which need not be constant, so
`static long x = __builtin_expect(2.5df, 1);` is 2 and
`enum { b = __builtin_expect(2, hint) };` compiles under
`-pedantic-errors`. GCC folds as it builds the call, before a comma or a
subscript is a constant (`__builtin_expect((1, 8), ++n)` evaluates `++n`
and is no integer constant expression); Clang folds both, and folds a
`__builtin_constant_p` its evaluator leaves to the optimizer only in a
constant context. An operand a constant condition discards does not count
(`__builtin_expect(1 ? 8 : (1, 0), ++n)` folds under both). A value that
is itself a `__builtin_expect` call, through parentheses, integer
conversions and a comparison with an integer constant, makes GCC keep the
inner call and drop the outer expected value
(`__builtin_expect(__builtin_expect(v, ++i), ++o)` evaluates `++i` alone),
and so does the GCC identity; Clang evaluates both, as does its identity.
`__builtin_fpclassify`'s class codes are `int` arguments, which the GCC
identity requires to fold as GCC folds them: a converted floating or
decimal constant is one (`2.5df` is 2, `1e100` `INT_MAX`, a NaN 0), and an
evaluated comma, subscript or indirection is not (`(1, 2)`, `"ab"[0]`).

bcc decides whether such a value is a constant by its own
constant-expression rules, so it evaluates a hint with side effects in a
few forms the claimed compiler drops, and refuses a few static
initializers it folds. Evaluating a hint is the conservative side; tests
pin each case (`pipeline/tests/middle_end/expect_differences.rs`,
`expect_initializers_bcc_refuses`, `fpclassify_codes_are_constant_ints`):
- a discarded `?:` arm holding a `__builtin_constant_p` answered late:
  `__builtin_expect(1 ? 8 : __builtin_constant_p(argc), ++n)` evaluates
  `++n` under `--opt=bcc`;
- Clang's outer hint when the inner call's hint holds such a query:
  `__builtin_expect(__builtin_expect(8, __builtin_constant_p(argc)), ++n)`
  under the Clang identity;
- an indirection of a string literal, which both fold:
  `__builtin_expect(*"a", ++n)` evaluates `++n`, and
  `static long n = __builtin_expect(*"a", 0);` is refused;
- a product GCC and Clang annihilate: `static long y =
  __builtin_expect(x * 0, 0);` is refused;
- an address comparison: bcc folds no `&k != 0` to an integer, so it is no
  class code of `__builtin_fpclassify`, which GCC takes.
A classification of a binary128 constant folds, `isinf` of a negative
infinity to -1 under the GCC identity and 1 under Clang's.

GCC's `__builtin_tgmath (functions..., arguments...)` (GNU extension; GCC
manual, "Other Builtins") calls the function `<tgmath.h>`'s rules select
for the arguments, decimal functions among them, under the GCC identity
(`semantic_analysis/builtins/tgmath.rs`): an integer argument stands for
`_Float32x` beside a `_FloatNx` argument, else for `_Decimal64` among
decimal functions or arguments, else for `double` (so `__builtin_tgmath
(..., f32x, 1)` calls the `_Float32x` function, where C23 §7.27 paragraph 7
would choose `double`); and when no function has the selected type and the
functions share one real floating result type (a TS 18661 function that
rounds to a narrower type), the call is to the first function whose type's
format has at least the range and precision of the selected type's, as GCC
compares the formats, not the ranks: a `double` argument calls a
`_Float32x` function listed before a `long double` one. A builtin among the
functions may be named there and is called as a direct call of it, so it
folds and lowers as one. GCC's errors keep their words. GCC 15.2's `builtin-tgmath-1.c`,
`-2.c`, `-3.c` and `builtin-tgmath-dfp.c` run in every arm, and every
`dg-error` line of `builtin-tgmath-err-1.c`, `-err-2.c` and
`builtin-tgmath-dfp-err.c` gets the expected error.

Folding and code. Semantic analysis folds decimal constants (arithmetic,
comparisons, conversions, static initializers) with `crate::decimal_float`,
which computes what libgcc's routines compute bit for bit, and lowering
calls those routines (see [middle-end.md](middle-end.md), "Decimal floating
types"). A binary floating constant converted to a decimal type folds to
the cohort member GCC's fold gives (`(_Decimal64)1.0` is `10E-1`), where
libgcc's run-time conversion gives `1E0`; GCC itself gives the run-time
member at `-O0` and the folded one once it propagates a variable's
constant, and bcc folds wherever its value is a constant.

GCC's folder also drops the middle conversion of `(T)(M)x` when one of
`x`'s type and `M` is a binary and the other a decimal floating type and
`M` is at least as precise as `x`'s type (`match.pd`, by `TYPE_PRECISION`:
16 for `_Float16`, 80 for `long double`, the encoding's width for the
others), for any arithmetic `T`: `double r = (_Decimal32)f;` stores `f`
unrounded, where §6.3.1.5 rounds it to seven digits first. bcc follows
GCC within an expression, at every optimization level as GCC does at
`-O0` (`lowering/decimal.rs`, `note_dropped_casts`); a constant `x`
converts to `M` first in both.

Known differences from GCC. GCC folds `_Decimal32` arithmetic in
`_Decimal32`, while libgcc, and bcc's folding, compute it in `_Decimal64`
and round back, so a folded `_Decimal32` sum that rounds twice can differ
from GCC's fold in its last digit; and GCC may commute the operands of `+`
and `*`, which decides which of two NaN operands propagates. libgcc has no
`__int128` conversions (`__bid_fixddti`, `__bid_floattidd`), so a program
converting between `__int128` and a decimal type links with neither
compiler, and the interpreter does not provide them. Nor has libgcc 13 the
`__bf16` routines GCC calls (`__bid_truncddbf` and its kin, and
`__bid_extendbfsd`): a run-time decimal value converted to `__bf16` links
with neither compiler, a constant one folds in both, and bcc converts a
`__bf16` to `_Decimal32` through its exact `float` value, as GCC converts it
to the wider decimal types. A `_Decimal32`
constant with more digits than the format holds, just above the midpoint
between two neighbours (60 digits), takes the upper neighbour in bcc, as
§6.4.4.3 rounding to nearest requires, where GCC 13.3 stores the lower one.

GCC 15.2's `gcc.dg/dfp` and `c-c++-common/dfp` executable tests (those
whose `dg-do` is `run`, by default or for an x86-64 Linux or `lp64`
target), built by the host GCC 13.3 for reference, were run under the GCC
identity in the six arms of the torture runner. Of the 80 GCC builds and
passes, `main` at `a4b9758cc` compiled none in any arm; with the decimal
types (2026-12-11) the LLVM and native arms passed 63 and the
interpreter's two arms 59, the 17 others calling GCC builtins bcc lacked.
With the decimal builtins and `__builtin_tgmath` (2026-12-11, later) the
LLVM and native arms pass all 80 and the interpreter's two arms 75: the
interpreter failed the two that change libgcc's decimal rounding mode
(`__dfp_set_round`, `__dfp_get_round`: `convert-dfp-round.c` and
`convert-dfp-round-thread.c`) and the three that read its exception flags
(`__dfp_clear_except`, `__dfp_test_except`: `fe-binop.c`, `fe-convert-1.c`
and `fe-convert-2.c`). The interpreter's host now keeps libgcc's mode and
flags (2026-12-11, later; middle-end.md, "Decimal floating types"), and its
two arms pass 79: `convert-dfp-round-thread.c` creates threads, which the
interpreter does not run (`pthread_barrier_init` stops it).

A generated probe set prints the same bytes in all six arms as GCC 13.3
`-O0`: `__dfp_set_round` modes 0 to 4 × arithmetic, comparisons, every
conversion between the decimal formats, integers and the binary formats ×
27 boundary operands of each format, pairs of them for the binary
operations (60,285 results with their flags), and a band of products,
quotients and conversions around each format's least normal magnitude,
decimal and binary (11,550). libgcc decides tininess after rounding, so a
result that rounds up to the least normal value raises inexact without
underflow (`decimal_float::Environment`).

Three GCC behaviours differ from bcc's outside the default environment,
all conforming without `FENV_ACCESS` (which GCC ignores):
- GCC converts `(_Decimal32)-x` as `-(_Decimal32)x`, even at `-O0`, so a
  directed mode rounds the magnitude the other way.
- At `-O1` and above, GCC folds a decimal operation whose operands it can
  propagate as constants, rounding to nearest and raising nothing; bcc's
  arms all call libgcc.
- At `-O1` and above, GCC treats libgcc's routines as `const` and moves
  them across `__dfp_clear_except`, so the flags a program reads differ.

Both compilers fold an operation on constants (`1.DD / 3.DD`) to nearest.

A conversion to an integer type narrower than `int` calls libgcc's
routine for `int` or `unsigned int` by the destination's signedness, as
GCC's code does: `(unsigned char)-1.25DD` calls `__bid_fixunsddsi`, which
gives 0 with the invalid flag, where `__bid_fixddsi` would give -1 with the
inexact flag (fixed 2026-12-11, `decimal_float_narrow.c`).

A conversion between a decimal type and `_Float16` at run time goes
through `float`, as libgcc's `__bid_truncddhf` and `__bid_extendhfdd` do,
so it rounds twice: `(_Float16)1.000488281250001DD` is `0x3C00`, GCC's
result, where the interpreter rounded it once to `0x3C01` before
2026-12-11. The interpreter keeps libgcc's result, which every compiled arm
gets from libgcc itself (`decimal_float_rounding.c`, `tie->f16`).

A matrix of 7,818 decimal expressions (every operator, conversion,
assignment and builtin, at run time and in static initializers, for each
decimal type against every arithmetic type) compiled by both compilers
found 42 that GCC 13.3 accepts and bcc refused, all of them builtin calls,
before the builtins; now none, and the 5,134 both build print the same
bytes in all six arms. bcc accepts 15 GCC 13.3 fails on with an internal
error (`isinf`, `isinf_sign`, `isfinite` and `fpclassify` of a decimal
value at run time, and `fpclassify` of a decimal constant).

## GNU vectors and x86 SIMD resources (2026-10-09)

GNU vector semantics and x86 resource coverage follow [GCC Vector Extensions](https://gcc.gnu.org/onlinedocs/gcc/Vector-Extensions.html) and [Clang Language Extensions](https://clang.llvm.org/docs/LanguageExtensions.html); see semantic-analysis.md for the supported instruction families and constant-evaluation boundaries.

### GNU vector values (2026-10-29)

`vector_size` vectors compile and run on every back end (LLVM, native
x86-64, interpreter, wasm32): declarations, initializers and compound
literals (also in static initializers), assignment and loads and stores
through vector pointers (aligned or `aligned(1)`), the arithmetic, bitwise,
shift and comparison operators with vector or scalar operands, unary `+`,
`-` and `~`, subscripts (read and write, constant or variable index), casts
between vectors of one size and to and from scalars of that size,
`__builtin_shufflevector`, `__builtin_convertvector`, `__builtin_bit_cast`,
GCC's `__builtin_shuffle`, `sizeof`, `_Alignof`, vectors in structures and
arrays, `_Atomic` vectors and `va_arg` of a vector. Lowering keeps a vector
in memory and scalarizes every operator lane by lane (middle-end.md, "GNU
vector values"). `vector_size` arguments are integer constant expressions
(`vector_size(4 * sizeof(int))`).

Where GCC 15.2 and Clang 23 differ, each identity follows its compiler
(probed with both; `semantic_analysis/tests/vectors.rs` pins the cases):

| Rule | GCC identity | Clang identity |
| --- | --- | --- |
| Scalar operand of a vector operator | `scalar_to_vector`: an integer variable no wider than the lanes (sign changes allowed), an integer constant that fits (a negative one into unsigned lanes and an unsigned one into signed lanes allowed), an integer into floating lanes whose format holds its type's range, never a floating scalar into integer lanes, no `_Bool` or enumeration, nothing into enumeration lanes, which also shift and count nothing | `tryGCCVectorConvertAndSplat`: integers by rank (no sign change at equal rank) or a constant's significant bits; a floating scalar into integer lanes of its size; `_Bool` and enumerations as integers; otherwise a scalar as large as the whole vector reinterprets its bits (lax conversion), except as a compound assignment's right operand |
| Vectors of different types | binary operators need as many lanes of one kind and width, signedness aside; assignment, initialization, arguments, `return` and `?:` need compatible lane types | equal sizes suffice everywhere (lax vector conversions), the right operand reading as the left's type |
| Comparison result | an opaque mask that converts to any vector of its size | the signed mask vector |
| `++`, `--` | each lane | refused |
| `&v[i]` | allowed | refused |
| Lane count | power of two | any; the object rounds up |
| `__builtin_shuffle` | provided | absent |
| Two-operand `__builtin_shufflevector(v, mask)` | refused | run-time shuffle |
| Atomic vector operands | read first, also with a scalar operand, which a compound assignment converts as a variable (`b += 1` into `float` lanes is refused); `++`/`--` only where an `int` variable splats into the lanes; `v[i]` of an lvalue is an `_Atomic` lane lvalue (`v[1] = 2`, `&v[1]` of type `_Atomic int *`) | no scalar operand; two atomic operands only in a comparison; no `++`/`--`; `v[i]` is a value |
| Lane types besides integers and real floating types | `_Float16`, `__bf16`, enumerations; through pointer, array and function declarators to their element | `_Float16`, `__bf16`, `_BitInt(N)` of a power-of-two width of at least 8; never a pointer, array or function |

Calls pass vectors as the claimed compiler does (middle-end.md), and
`-Wpsabi` (on by default, System V only, where code is generated) warns as
each compiler does where a function without AVX passes or returns a vector
of 32 bytes, or one without AVX512F a vector of 64 bytes
(`lowering/psabi.rs`): under Clang's identity once per definition other
objects can call (the result and the first parameter that needs the
feature) and once at each direct call of one, in reading order, under GCC's
once per unit for each of GCC's four messages, after the unit, results
first. Made an error, it fails the compilation before any output is
written. Clang names the vector's typedef, which bcc spells as Clang spells
the vector type without one; GCC's note on the alignment change in GCC 4.6
is not given, nor are GCC's warnings under `-fsyntax-only`. Known
differences: GCC's `_Alignof` of a vector or structure aligned above 16
bytes reports 16 without `-mavx` (`__alignof__` reports the alignment, and
bcc reports it for both spellings); on Win64 a vector of 32 or 64 bytes
among a variadic call's `...` that the caller's registers split (32 bytes
without AVX, 64 without AVX512F) is refused, since Clang passes one
pointer per piece there and its `va_arg` reads one; on wasm32 Clang splits
a vector argument into its lanes, bcc passes it by reference. The elementwise and non-temporal builtins
(`__builtin_elementwise_*`, `__builtin_nontemporal_*`) are checked but not
lowered (refused by name), as are the `__builtin_ia32_*` builtins.
GCC accepts a braced initializer for an `_Atomic` vector and refuses a
vector element in a vector initializer (`{a}`) or braces around a lane
(`{1, {2}}`); bcc follows Clang in all three. Both compilers only warn
about an excess element in a vector initializer, which bcc refuses, as it
does for arrays (C99 §6.7.8p2). Clang folds vector arithmetic, unary
operators and subscripts of constant vectors in static initializers, which
both bcc identities refuse, as GCC does. `__builtin_bit_cast` is accepted
under the GCC identity too, though GCC provides it only for C++. A
half-precision lane computes in `float`. Under the GCC identity it rounds
after each operation, as GCC computes vector operations on them; under the
Clang identity `+`, `-`, `*`, `/` and unary `-` keep the `float` excess to
the end of the expression, as Clang promotes a `_Float16` or `__bf16`
vector to a `float` one and as bcc already does for scalars, so
`(a + b - b)[0]` with `a[0] == 1` and `b[0] == 2048` is 1, and a comparison
reads the rounded lanes. A GCC-only builtin
(`__builtin_shuffle`, `__builtin_parityg`, `__builtin_ffsg`,
`__builtin_clrsbg`) called under another identity is an undeclared
identifier, as Clang reports it. An `_Atomic` vector of more than 16 bytes,
or whose lanes leave padding (3 `int`s in 16 bytes), updates through a
byte-wise compare-exchange loop.


### x86 intrinsic headers (2026-10-30)

`<mmintrin.h>` (MMX), `<xmmintrin.h>` (SSE), `<emmintrin.h>` (SSE2),
`<pmmintrin.h>` (SSE3), `<tmmintrin.h>` (SSSE3), `<smmintrin.h>` (SSE4.1 and
SSE4.2, with `<crc32intrin.h>`) are bcc's own: written for bcc from Intel's
definitions of each intrinsic, not derived from GCC's or Clang's headers,
and under bcc's licence. Every intrinsic GCC 15 and Clang 23 declare in
them is plain C over GNU vector operations (and, for MMX, 8-byte vectors),
so it compiles and runs on the interpreter, LLVM and the native back end:
saturating, horizontal and widening arithmetic loop over lanes. The square
roots and the conversions to integers are the instructions themselves:
GCC's `__builtin_ia32_sqrt{ps,pd,ss,sd}` (which Clang 23 lacks: bcc has
them under the GCC identity on x86 targets, where `__has_builtin` reports
them as GCC 14's does, and the headers call them under every identity by
the spelling `__bcc_builtin_ia32_sqrtps` and kin, which `__has_builtin`
never reports), GCC's SSE and SSE2 bitwise builtins
`__builtin_ia32_{and,andn,or,xor}{ps,pd}` and
`__builtin_ia32_p{and,andn,or,xor}128` (GCC identity only, as GCC 14's
`__has_builtin` reports them; bcc's headers write the vector operators
instead, as GCC's now do), which lowering expands into the bitwise
operations on each 64-bit half, so a NaN's payload and a zero's sign pass
unchanged, and the `__builtin_ia32_cvt*2dq` and
`cvt*2si` builtins, which every back end but WebAssembly lowers, so a
negative lane leaves `errno` alone, a conversion rounds by MXCSR's mode,
gives the integer indefinite value for NaN and out of range and raises
`FE_INVALID` and `FE_INEXACT` as the instruction does (the interpreter
rounds to nearest and records no flags). The SSE square roots raise their
flags even for a lane the program never reads, as GCC's do: the LLVM back
end emits them as assembly it can neither delete nor move past a call.
Outside `-fsignaling-nans` it folds a root at `-O2` only where every rooted
lane (each lane of a packed root, lane 0 of `sqrtss` and `sqrtsd`) is a
constant that is non-negative and not NaN, as Clang folds `llvm.sqrt`,
giving the root rounded to nearest and dropping the precision exception of
an inexact one, which GCC 14 keeps. Otherwise the instruction roots every
lane at run time, as GCC 14's does: in a packed root with a variable,
negative or NaN lane, a constant lane follows MXCSR's rounding mode and
raises `FE_INEXACT` where its root is inexact, where Clang folds that lane
alone. Both are conforming, since bcc does not implement `FENV_ACCESS ON`
and without it the flags a program tests and the modes it runs under are
undefined (C99 §7.6.1p2, p. 189). Under `-fsignaling-nans` the instruction
runs for every operand, constants included, as GCC 14's does. Under
`#pragma STDC FENV_ACCESS ON`, `-ftrapping-math` given or `-fsignaling-nans`
the floating environment is observable for the whole unit (C99 §7.6.1p2):
bcc's optimizer keeps floating arithmetic, conversions and comparisons where
the program runs them, and the LLVM back end makes the unit's functions
`strictfp` with constrained operations, so an unused division, conversion,
comparison or generic square root still raises its flags there, as Clang 23
keeps the division and the generic square root under the pragma
(`middle-end.md`, "The floating environment"). The native back end still
drops an unused conversion to an integer there.
`_mm256_sqrt_ps` and `_mm256_sqrt_pd` remain
`__builtin_elementwise_sqrt`, as in Clang's `<avxintrin.h>`; `min` and
`max` keep the second operand for NaNs; the string comparisons
(`_mm_cmpistri` and family) follow the SDM's PCMPxSTRx definition.
The SSSE3 and SSE4.x intrinsics with an immediate operand are not plain C
either (`_mm_alignr_epi8`, `_mm_round_*`, `_mm_floor_*`, `_mm_ceil_*`,
`_mm_blend_*`, `_mm_dp_*`, `_mm_insert_*`, `_mm_extract_epi8`,
`_mm_mpsadbw_epu8` and the string comparisons `_mm_cmpistr*` and
`_mm_cmpestr*`): they are macros over the GCC/Clang builtin, as Clang's are,
and lower to the instruction (`roundps`, `pcmpistri`) or its lanes on every
back end; `_mm_round_ps` with `_MM_FROUND_NO_EXC` clear raises inexact as
ROUNDPS does. Any other intrinsic with an immediate operand is a macro that
also names the builtin inside `sizeof`, which is not evaluated. Either way
semantic analysis checks the immediate as before, and the builtin, spelled in
a system header's macro, is no `-pedantic` extension of the caller's code:
under the Clang identity an out-of-range constant is Clang's
`-Wargument-outside-range` ("argument value 256 is outside the valid range
[0, 255]"), an error that `-w`, `-Wno-argument-outside-range` and
`-Wno-error=argument-outside-range` relax, and under the GCC identity an
error;
GCC's `_mm_shuffle_pd` takes any constant and reads its low two bits.
`__m64` is GCC's two-`int` vector (with `__m64_u` and `__v2sf`) under the
GCC identity and Clang's one-`long long` vector under the Clang identity. `tests/integration/x86_intrinsics.rs`
compares two programs covering every intrinsic with the host GCC's builds,
which run the instructions, under both identities on every native arm.

SSE3, SSSE3, SSE4.1, SSE4.2 and CRC32 intrinsics need their feature in the
calling function, as in GCC 14 and Clang 23: from `-msse3` through
`-msse4.2` (each turning on those below it), `-mcrc32`, `-mavx` and up,
`-march=x86-64-v2` and later, `-march=native` on a processor with it, or the
function's `target` attribute. A function without it is refused in each
identity's words, the functions of `<pmmintrin.h>`, `<tmmintrin.h>`,
`<smmintrin.h>` and `<crc32intrin.h>` carrying the feature's `target`
attribute ("inlining failed in call to 'always_inline' '_mm_mullo_epi32':
target specific option mismatch" or "always_inline function
'_mm_mullo_epi32' requires target feature 'sse4.1' ...") and the macros
evaluating their builtin ("'__builtin_ia32_roundps' needs isa option
-msse4.1" or "needs target feature sse4.1"). Where the compilers differ, each
identity follows its own: Clang takes `_mm_loaddup_pd`, `_mm_alignr_pi8`,
`_mm_extract_epi32`, `_mm_extract_epi64` and `_mm_extract_ps` anywhere, GCC
refuses the first two without SSE3 or SSSE3, and refuses the three
extractions without SSE4.1 only when it optimizes, when they are its
functions; GCC takes `_mm_extract_epi8` anywhere when it does not optimize.
`_MM_EXTRACT_FLOAT` needs nothing in either. bcc gives the caret of a
refused builtin at its spelling in the header's macro, where Clang gives it at
the call, as for the AVX macros.

Every processor GCC 14 or Clang 23 takes after `-march=` is modelled
([Processors](#processors-for--march--mtune-and--mcpu-2026-12-25)), so
`-march=haswell` gives AVX2 and its macros as both compilers do. Features
are still lent where a personality passes `--lent-x86-features=` (for a
processor bcc would ignore, of which none is left): its features up to
SSE4.2 (SSE3, SSSE3, SSE4.1, SSE4.2, POPCNT and CRC32), and `cl` and TCC
lend all six in every function, since `cl` takes every intrinsic
without `/arch` and TCC has no `target` attribute; clang-cl refuses them as
Clang does (measured with `clang --driver-mode=cl` 23.1.5). Lending
leaves the predefined macros and the command line's code alone: a function
that calls such an intrinsic, or one of its builtins, borrows the feature for
its own code, so that LLVM may select the instruction there and the inliner
may expand the intrinsic into it, and every other function stays baseline
x86-64. A user `always_inline` function that borrowed lends in turn: every
function that calls it directly borrows the same features, through nested
wrappers and whatever the definitions' order, so that bcc's inliner and
LLVM's always-inliner expand it there at every optimization level (an
`extern inline` `gnu_inline` wrapper has no other definition to call). A
function whose own `target` attribute turned such a feature off is refused
at the call, as both compilers refuse to inline it there; Clang names the
first feature its function lacks (AVX under `-march=haswell`, which bcc
names too now that it models the processor). A wrapper without
`always_inline` that borrowed is a function of its own: bcc's inliner and
LLVM's expand it only into callers with its features, so its calls stay
calls. An explicit `-mno-sse4.1` takes the feature (and what needs it) back.

Differences: `_mm_rcp_ps` and `_mm_rsqrt_ps` return the correctly rounded
reciprocal (within the instructions' 1.5 * 2^-12 bound, but not a
processor's table), with the instructions' special cases: a subnormal
input reads as a zero of its sign (±infinity), and `_mm_rcp_ps` of a
magnitude of 2^126 or more is a zero; `_mm_undefined_*` return zero; non-temporal stores are
ordinary stores; `_mm_getcsr`, `_mm_setcsr`, the fences, `_mm_pause`,
`_mm_clflush`, `_mm_monitor` and `_mm_mwait` are inline assembly, which the
interpreter cannot run. The AVX, AVX2, AES, PCLMUL, 3DNow!, ADX and CPUID
headers are still Clang 23.1.1's (Apache-2.0 WITH LLVM-exception,
`src/headers/LICENSE-LLVM`): they type-check, and their intrinsics run on
every back end but WebAssembly (see `middle-end.md`, "x86 intrinsics").
`<xsaveintrin.h>` declares `_xgetbv` alone, in each identity's form:
Clang's macro over `__builtin_ia32_xgetbv` under the Clang identity, and
GCC's `always_inline` function with `target("xsave")`, returning `long
long`, under the GCC identity, where `<x86gprintrin.h>` includes it too, as
GCC's does; both identities find it in `<immintrin.h>`. A caller without
XSAVE hears Clang's "'__builtin_ia32_xgetbv' needs target feature xsave" or
GCC's "inlining failed in call to 'always_inline' '_xgetbv': target
specific option mismatch". The headers are x86 only, as GCC's and Clang's
are.

`<bmiintrin.h>`, `<bmi2intrin.h>` and `<lzcntintrin.h>` (2026-12-01) give
the BMI, BMI2 and LZCNT intrinsics as plain C over `__builtin_ctz`,
`__builtin_clz` and bit operations, exact for every operand: TZCNT and
LZCNT of zero are the operand's width, BEXTR's start and length and BZHI's
index may exceed it, PDEP and PEXT loop over the mask's set bits, and MULX
widens to `unsigned __int128`. Through LLVM at -O2, a caller with the
feature gets TZCNT, LZCNT, ANDN, BLSI, BLSMSK, BLSR and MULX selected from
that C; BEXTR and BZHI become shifts and masks, PDEP and PEXT stay loops,
and the native back end and the interpreter run the C as written. Each
identity gets its compiler's surface. Under the Clang identity (and
clang-cl), as in Clang 23, any caller may count trailing and leading zeros
(`__tzcnt_u16/32/64`, `_tzcnt_u32/64`, `_mm_tzcnt_32/64`, `_lzcnt_u32/64`,
`__lzcnt32`, and the `__lzcnt16` and `__lzcnt64` macros, which the MSVC
target leaves to MSVC's own `__lzcnt` family). bcc has no builtins for that
family yet (nor for `__popcnt` or `_BitScanForward`), so under clang-cl a
call to `__lzcnt16` or `__lzcnt64` is an undeclared function where clang-cl
accepts it. The other intrinsics, including `_bextr2_u32/64`, need BMI or
BMI2, and the `_andn_u32`-style names are macros. Under the GCC identity, as
in GCC 14, every function needs its feature, each name is its own function,
there is no `_mm_tzcnt_*` or `_bextr2_*`, `_mulx_u32` is 32-bit only, and
`<x86gprintrin.h>` declares them as well as `<immintrin.h>`. A caller
without the feature hears the same `always_inline` target-mismatch error as
for AVX.

### x86 intrinsic families (2026-12-17)

An audit measured every intrinsic Clang 23's x86 headers define for
x86-64-v1 to v3 and the common extras against the pinned Clang's builds on
every bcc arm (`scripts/x86_intrinsics_differential.py`;
`docs/research/x86-intrinsics-audit-2026-12-17.md`), and bcc's headers
now declare the families it found missing. All are bcc's own, written from
Intel's definitions of the instructions and under bcc's licence; each
needs its feature in the calling function, as in both compilers, and a
caller without it hears each identity's words, as for AVX.

- RDRAND and RDSEED (`_rdrand16/32/64_step`, `_rdseed16/32/64_step`) call
  `__builtin_ia32_rdrand*_step` and `__builtin_ia32_rdseed*_step`, which
  are the instructions on LLVM and the native back end and refused by name
  on WebAssembly ("x86 intrinsics" in `middle-end.md`). bcc's interpreter
  models a processor without them, so a step stops the run by name.
  Each identity has its compiler's builtins: Clang's
  `__builtin_ia32_rdseed{16,32,64}_step` answer `__has_builtin` only under
  the Clang identity and GCC's `__builtin_ia32_rdseed_{hi,si,di}_step` only
  under the GCC identity, and `__builtin_ia32_rdrand*_step` returns
  `unsigned int` under Clang's and `int` under GCC's, as in each compiler.
  `<rdseedintrin.h>` is its own header, which each identity's umbrella
  includes; RDRAND is in `<immintrin.h>`, as in Clang, and in
  `<x86gprintrin.h>` under GCC's identity, as in GCC.
- FMA (`<fmaintrin.h>`, all 32) computes each lane with
  `__bcc_builtin_elementwise_fma`, Clang's `__builtin_elementwise_fma`
  under a spelling of bcc's own, which `__has_builtin` does not report
  (bcc computes `float` and `double` lanes, where Clang takes every
  floating type): `x * y + z` rounded once, the instruction where the
  function has FMA and C's `fma` elsewhere, as Clang calls it, and a
  constrained operation rounding in the program's mode where the floating
  environment is observable. `fmsub`, `fnmadd` and `fnmsub` negate an
  operand first, so a negated NaN operand comes out with its sign flipped,
  as from Clang and GCC at `-O0`; Clang at `-O1` folds the negation into
  the instruction, which keeps the sign. `fmaddsub` and `fmsubadd` negate
  the alternate lanes of the addend and fuse each lane once, so they raise
  only their own lanes' exceptions.
- F16C (`<f16cintrin.h>`) is the instructions, `vcvtps2ph` through
  `__builtin_ia32_vcvtps2ph` and `vcvtph2ps` through bcc's
  `__bcc_builtin_ia32_vcvtph2ps`, on LLVM and the native back end, so
  MXCSR's rounding mode, DAZ and flags apply as on the processor. Under
  `FENV_ACCESS` (the pragma, `FENV_ROUND`, or the options that make the
  rounding mode dynamic) they are operations on the floating environment
  that no optimizer drops or merges: a conversion whose result goes unused
  still raises its flags, and two on either side of a rounding change stay
  two. Without it LLVM's optimizer may drop an unused conversion or merge
  two of one operand, as Clang's builtins let it at any level. The
  interpreter converts exactly in its modeled MXCSR (to nearest, DAZ
  clear) and refuses reading the flags afterwards, as for the other SSE
  instructions. SHA (`<shaintrin.h>`) is plain C over the four lanes from
  the SDM's definitions; LLVM does not select the instructions from it, and
  `_mm_sha1rnds4_epu32`'s selector is checked through
  `__bcc_builtin_ia32_sha1rnds4`, unevaluated, which `__has_builtin` does
  not report.
- ADX (`<adxintrin.h>`, `_addcarryx_u32/64`, which Clang gates on ADX and
  GCC does not) and the `_addcarry`/`_subborrow` of `<adcintrin.h>`, which
  `<immintrin.h>` now includes.
- `<ia32intrin.h>` (through `<x86intrin.h>`, and `<immintrin.h>` and
  `<x86gprintrin.h>` under GCC's identity): bit scans, byte swaps, rotates,
  `__popcnt*`, the `_cast*` bit casts and `__crc32b/w/d/q` in plain C over
  bcc's builtins; `__rdtscp` and `__rdpmc` as assembly; `__readeflags`,
  `__writeeflags` and `_wbinvd` are declared `unavailable` and so refused
  by name, since PUSHF and POPF in assembly would write below the stack
  pointer, where a function's red zone may hold its data.
- MOVBE (`_loadbe_*`, `_storebe_*`, Clang's identity only, as GCC 14 has
  none) is plain C over unaligned byte swaps. RDPID, FSGSBASE, CLFLUSHOPT,
  CLWB, FXSR and the XSAVE family (`_xsave*`, `_xrstor*`, `_xsavec*`,
  `_xsaveopt*`, `_xsaves*`, `_xrstors*`, `_xsetbv`) are the instructions as
  assembly, as `_mm_clflush` and `_mm_pause` already were: the interpreter
  and the direct object writer refuse them by name, and the native back
  end's assembly path and LLVM run them. The restores clobber every
  register they replace (the x87, MMX and XMM registers, with the YMM
  upper halves, the flags and the x87 status word), so no value lives
  there across them.

`-mrdrnd`, `-mrdseed`, `-msha`, `-madx`, `-mfsgsbase`, `-mxsaveopt`,
`-mxsavec`, `-mxsaves`, `-mclflushopt`, `-mclwb` and `-mrdpid` (and their
`-mno-` forms) now turn their features on for the whole unit, as `-mfma` and
`-maes` did, under bcc's own command line and both personalities, and
define their macros (`__RDRND__`, `__SHA__`, ...); `-march=native` finds
RDRAND, RDSEED, SHA, ADX, XSAVEOPT, XSAVEC and XSAVES where the processor
has them, and FSGSBASE, CLFLUSHOPT, CLWB and RDPID from CPUID leaf 7, as
Clang does. `#pragma GCC target` and Clang's `#pragma clang attribute` with
`target` give the functions of their regions the features
([target pragmas](#target-pragmas-2026-12-18)).

### Function multiversioning (2026-12-18)

GNU `target_clones` (`semantic_analysis/attributes/target_clones.rs`,
`lowering/multiversion.rs`), measured against GCC 14.2 and Clang 23 on
x86-64 Linux with glibc:

- Each listed feature gets a version of the function, lowered with that
  feature as a `target` attribute would give it, and `default` one with the
  command line's features. A resolver calls the runtime's
  `__cpu_indicator_init`, reads `__cpu_model` and `__cpu_features2`, and
  returns the first version whose feature the processor has, in the
  compiler's priority order (`target::clone_priority`: GCC's 21 features,
  Clang's 36, measured from each compiler's resolver with the list
  forwards and backwards), not the list's, else the default. The function
  itself becomes a GNU indirect function on the resolver, so every back end
  (LLVM, native assembly and direct objects, with and without `--opt=bcc`)
  and the interpreter, which runs the resolver against its modeled processor
  (`backend/interpreter/processor.rs`), carry it as they carry `ifunc`.
- Symbols are each compiler's, so that objects from bcc and from the
  imitated compiler link together whichever defines the function: Clang's
  `f.avx2.0` (the feature as written and its number in the list leaving
  `default` out, which takes the number after the last), external unless
  the function is `static`; the resolver `f.resolver`, a COMDAT
  `weak_odr` definition; `f` and its alias `f.ifunc` weak indirect
  functions (Clang's `weak_odr`; bcc writes `f.ifunc` as another indirect
  function on the resolver, the same symbol in the object). GCC's `f.avx2`,
  `f.sse4_2` (`.` and `-` made `_`) and `f.default`, local to the unit that
  defines them, the resolver weak in a COMDAT group and `f` a global indirect
  function; a `static` function's are all local. A unit that only declares
  the function makes the resolver too, over versions another unit defines,
  as both compilers do (GCC's then links only when the defining object comes
  first, as with GCC itself). Under GCC's identity a call of the function
  in one of its own versions calls that version, as GCC does; under Clang's
  it goes through the indirect function.
- A call, and the address (which both compilers' executables make a PLT
  entry), reach the indirect function. A version is reached only through
  the resolver, so no inliner copies one into a caller without its
  features. Each version gets `-finstrument-functions`' hooks and the
  stack protector; the resolver, which bcc writes, gets neither, and
  `-fsplit-stack` exempts it as it exempts every resolver.
- Diagnostics in each compiler's words: Clang's warning for a feature it
  makes no version for (`unsupported 'f16c' in the 'target_clones'
  attribute string; 'target_clones' attribute ignored`), after which the
  function is ordinary, for a repeated entry (`-Wfunction-multiversion`,
  which drops it) and for strings mixed with commas
  (`-Wtarget-clones-mixed-specifiers`), and its errors for a list without
  `default`, an argument that is no string and `target` on the same
  function; GCC's errors for a missing or repeated `default`, an empty
  entry, an unknown feature (`attribute 'target_clone' argument 'bogus' is
  unknown`) and a `target` feature it makes no version for (`ISA 'f16c' is
  not supported in 'target' attribute, use 'arch=' syntax`), and its
  warnings for a list of one version and for `target` on the same function,
  either of which it then ignores. With `always_inline` Clang refuses the
  function (`noinline` too), and GCC ignores whichever of the two comes
  second, with its warning. The differential generator
  `scripts/multiversion_differential.py` compares generated programs on
  every arm against GCC and Clang, the version each runs on the host, the
  symbol tables, and objects linked across compilers. Evidence
  (2026-12-18, seeds 1-200 on a host with AVX2 and AVX-512 but no SSE4A,
  XOP or FMA4): 488 multiversioned functions, 150 of them static; all 16
  arms (LLVM at three levels, both identities, `-finstrument-functions`;
  native assembly and direct objects with and without `--opt=bcc`, the
  stack protector, `-fPIC`, GCC's identity; the interpreter three ways)
  print what GCC 13.3 at `-O0` prints, every executable arm runs the
  version the host's features select under its identity's names, GCC at
  `-O2` and the pinned Clang at `-O0` and `-O2` agree, bcc's objects have
  each compiler's symbols on both back ends (800 comparisons), and 708
  links of bcc's definitions with the other compiler's callers, and the
  other way round, run alike.
- Where bcc makes no versions the compiler would, the default version
  runs, which is a correct translation (every version computes the same
  function), with a warning that names why, as before multiversioning:
  off x86-64 Linux with glibc (`attribute ignored`: Clang calls a resolver
  directly on Windows; musl has no indirect functions), a version for a
  processor (`arch=`), a feature bcc's `target` does not implement, a
  function passing or returning a vector of 32 bytes or more (whose
  registers would differ between versions), under GCC's identity a
  repeated feature (which GCC compiles into two definitions of one
  symbol), an external inline definition (whose versions GCC never
  emits), and under Clang's identity a body whose static object holds a
  label's address (Clang's versions share that table, which points into
  the default version). Clang's `target` multiversioning is below;
  `cpu_dispatch` and `cpu_specific` stay refused by name.
- Other attributes: GCC refuses to copy a body whose static object holds a
  label's address (`clones for 'target_clones' attribute cannot be
  created`). Clang refuses `target_clones` beside any declaration
  attribute but `nothrow`, `nonnull`, `noreturn`, `artificial`,
  `gnu_inline` and calling conventions (measured: `weak`, `visibility`,
  `section`, `used`, `constructor`, `destructor`, `cold`, `format` and the
  rest), on any declaration of the function, in its words, and an alias of
  the function (`alias must point to a defined variable or function`).
  Under GCC's identity every symbol of the function has the default
  visibility, whatever `visibility` or `-fvisibility=` says (Clang's are
  definitions `-fvisibility=` reaches); the default version stays in
  `.text` where the others keep a `section`; an alias of the function is
  one more indirect function on its resolver; and a constructor or
  destructor registers its default version, as GCC 14 emits them. Static
  objects of the body are one object shared by every version, as in both
  compilers, and so are `__func__` and nested functions' statics.

Clang's `target` multiversioning in C
(`semantic_analysis/attributes/target_versions.rs`,
`lowering/target_versions.rs`, 2026-12-20), measured against Clang 23 on
x86-64 Linux with glibc and read from its source (`CheckMultiVersionFunction`
in `SemaDecl.cpp`, `emitMultiVersionFunctions` in `CodeGenModule.cpp`):

- Several declarations of one function whose `target` texts differ declare
  versions of it, each with a body of its own. `target("default")` alone
  makes a function multiversioned; another text on the first declaration,
  or on one redeclaring a function with no `target` or the same text, is an
  ordinary `target`. A declaration with another text makes the function
  multiversioned: the earlier declarations become the version of their
  text, or, when the new one is `default` and they had none, declare the
  default ahead of it. From then on the same text redeclares its version,
  a new text adds one, and a declaration without `target` is Clang's error.
  The versions share their return type, calling convention, linkage and
  `inline` (Clang does not require the same parameter types; bcc refuses
  different ones by name, below); their bodies, and so their static
  objects, are their own.
- Clang's errors, in its words and at its places: a version with a feature
  or processor the resolver cannot test (`function multiversioning doesn't
  support feature 'f16c'`, `'no-avx2'`, `architecture 'x86-64-v3'`; the 36
  features `target_clones` takes, and the processors `__builtin_cpu_is`
  knows), texts that read alike in another order or spelling
  (`multiversioned function redeclarations require identical target
  attributes`), a function that something outside its own body used before
  it became multiversioned, a declaration without a prototype, `main`, a
  different return type, calling convention, `inline` or linkage, any
  attribute but `used`, `nonnull`, `nothrow` and the function type's
  (`noreturn`, `regparm`, the conventions), an assembler label or
  `_Noreturn`, a declaration without `target` once the function is
  multiversioned (or an earlier one that inherited the text), two
  definitions of one version (`redefinition`), and a call or address of the
  function before its default is declared (`no matching function for call
  to 'f'` for a call; `reference to overloaded function could not be
  resolved; did you mean to call it?` otherwise, where Clang words an
  initializer, assignment, argument or `return` as a conversion from
  `'<overloaded function type>'`). `target_clones` on another declaration
  is `multiversioning attributes cannot be combined`, and `target_version`
  is unknown on x86, as in Clang.
- Symbols are Clang's: the default version is the function's own symbol
  `f`, each other `f.` followed by its processor as `arch_name` and its
  features by priority, joined by `_` (`f.avx2`, `f.arch_skylake-avx512`,
  `f.popcnt_sse4.2`), external definitions; the indirect function
  `f.ifunc` and its resolver `f.resolver` are `weak_odr`, the resolver in a
  COMDAT group, and a `static` function's are all local. Versions of a C99
  inline definition are weak and emitted only by a unit that refers to the
  function, as Clang's `linkonce` ones. A unit makes the resolver and
  indirect function only when it refers to the function, over the versions
  it declares, defined there or not, so a unit that only declares the
  versions calls those another unit defines; `-fvisibility=hidden` reaches
  all of them. Every call and address, in a version too, reaches
  `f.ifunc`. A version's static objects are named after its version's
  symbol, except a version whose external body was read before the
  function was multiversioned, which Clang emitted as the plain function's
  (`f.calls`, then `f.calls.1` for the default's).
- The resolver calls `__cpu_indicator_init` and tests the versions in
  Clang's priority, highest first (`target::clang_version_priority`): a
  version ranks as its best feature, twice its `target_clones` priority,
  and a processor twice its key feature's and one (measured from Clang 23's
  resolvers for every processor its `target` takes,
  `scripts/measure_x86_multiversion_processors.py`), so `arch=nehalem`
  tests between `popcnt` and `sse4.2`; versions of equal priority in the
  order of their first declarations. A processor is compared with
  `__cpu_model`'s type or subtype as `__builtin_cpu_is` does, the features
  as `__builtin_cpu_supports` does, and the default is returned last. The
  interpreter runs the resolver against its modeled processor, which no
  `arch=` names.
- A version that only tunes (`tune=`, which Clang names `f.`) has no test:
  the resolver returns the first version without one in priority and
  declaration order, the default or the tuning version, as Clang's does.
- Where bcc makes no versions of a `static` function, its default version
  runs alone, one of the program's executions, with a warning that names
  why: off x86-64 Linux with glibc (Clang calls a resolver directly on
  Windows and musl, through `f.resolver`), or a function returning a
  vector of 64 bytes or more whose registers a version's features (AVX,
  AVX512F) change from the unit's. An external function in either case is
  refused by name, since a caller Clang builds would reach `f.ifunc`,
  which bcc would not define. Every version passes vector arguments, and
  returns 32-byte vectors, as the unit's features have them, so those make
  versions, and a Clang-built caller of bcc's versions gets the right
  value. Clang passes arguments so too, but its AVX versions return a
  32-byte vector in YMM where a caller without AVX reads two XMM
  registers, and its versions return 64-byte and 128-byte vectors apart
  as well, so its own programs compute wrong values there. Lowering
  refuses by name each call or address it emits of an external
  multiversioned function whose versions return a vector in other
  registers than the unit reads (a version turning AVX on or off, from
  32 bytes; one changing AVX512F alone, from 64): another object's
  versions, Clang's among them, would return a value the call does not
  read, wherever the versions are defined and whatever the visibility or
  code model: a preloaded library's version or an executable's export
  replaces a default-visibility one, and the linker may keep another unit's
  weak `f.ifunc` and COMDAT `f.resolver` (Clang's, from a unit that declares
  the versions and defines one more, linked first or through `ld -r`), which
  choose that unit's versions for this unit's calls. Only a `static`
  function's versions, which no other object can supply, are reached by its
  calls alone; bcc's return the unit's way, and those whose 64-byte result
  the versions return apart run the default version alone. The message
  suggests compiling the unit with the versions' vector features or
  returning the vector through a pointer. A reference lowering never emits
  is none: a discarded `_Generic` association or `__builtin_choose_expr`
  operand, an unevaluated operand (`sizeof`, `_Alignof`, `typeof`,
  `__builtin_types_compatible_p`, `__builtin_constant_p`), a statement or
  `&&`/`||` operand a constant condition skips, an unused `static inline`
  function. Dead code that lowering still emits is refused like live code:
  the dead operand of a constant `?:`, the body of `while (0)`. The refusal
  is reported where every lowering refusal is, as on `main`: those of object
  initializers, which lowering defines first, before those of function
  bodies, each body stopping at its first refusal. A caller that sees only
  an ordinary prototype, without `target` attributes, cannot know the
  function is multiversioned: only `-Wpsabi`, at its direct call and at the
  versions' definitions, applies there. Neither can a call through a
  function pointer whose target the unit cannot see, received from another
  unit, and there nothing warns, in Clang either (`-Wpsabi` covers direct
  calls and functions other objects can call by name, not a pointer's call
  nor a `static` function), and Clang's own programs compute the same wrong
  value. For example, a unit Clang builds that defines `static` versions of
  `V f(int)` (`V` a 32-byte vector) for `default` and `avx2` and returns `f`
  from `F get(void)`, and a unit without AVX that calls `get()(19)`: Clang's
  AVX2 version returns the vector in YMM, the caller reads two XMM
  registers, and the upper lanes are wrong, whether bcc or Clang builds the
  caller (bcc's is the one `main` emits, byte for byte); bcc's own `static`
  versions return the unit's way, so a provider bcc builds gives the right
  value.
  Measured by linking bcc's and Clang's units both ways on every back end,
  direct and indirect calls, for 16, 32 and 64-byte arguments and results,
  version sets with AVX2, AVX512F and both, with and without `-mavx2` and
  `-mavx512f`, external and `static`, against the mathematically correct
  values: no bcc-built program computes a wrong value; the refusals are by
  name.
  The same caveat covers calls a version's or `target_clones` clone's body
  makes through a function pointer. Neither compiler knows the pointer's
  callee, so both pass and return its vectors as the calling body's own
  instruction set has them, as for a plain `target` function: a body whose
  vector registers differ from the callee's (one has AVX and the other not,
  for 32 bytes; one has AVX-512, AVX alone or neither and the other another
  of these, for 64 bytes) reads a returned vector from the wrong registers,
  and under the GCC identity passes an argument in them too, whichever
  version or clone the body is and in either direction, and bcc's program
  computes the same wrong value as the reference compiler's. Under
  the GCC identity such a call can crash rather than compute: GCC's
  convention returns a vector of 32 bytes or more from a callee without the
  features through a hidden pointer that the calling body, which expects the
  vector in a register, never passes, so the callee writes through whatever
  `%rdi` holds. bcc's two back ends lower that call alike (the vector in
  `%ymm0`, no pointer); LLVM's code happens to leave a stack address there,
  so its build prints a wrong value, and the native back end's a copied data
  word, so its build crashes (exit 139), as GCC's own build does in the
  64-byte rows.
  bcc's direct calls from a version or clone body pass and receive the
  vectors as the callee takes them. Arguments travel alike under either
  identity: in memory or in the one YMM or ZMM register both functions have.
  A result Clang's convention returns whole, which LLVM spreads over up to
  four of the widest registers each function has, comes back from a callee
  with narrower registers than the body in the callee's own (XMM or YMM
  registers, which the body has too), so a `target_clones("default",
  "avx512f")` clone gets a 64-byte vector from a `target("avx2")` callee
  right, where Clang's build of the same call reads ZMM0 and computes a
  wrong value. In a unit with code whose vector registers are wider than a
  function's, that function's signature names the registers it returns such
  a result in (which is where it returns it anyway), so every direct call
  receives it there, a call that an `always_inline` helper makes and an
  inliner moves into a clone, a version or a plain `target` function
  included. A call through a pointer, whose callee neither compiler knows,
  names the calling code's own registers by the same rule, so that a call
  from code with the callee's features has the callee's signature exactly
  (`musttail` through a pointer, or a tail call that becomes a jump). Under Clang's identity a `target` version's direct call is
  still refused by name where its features and the callee's would give a
  vector different registers, as Clang refuses it. A clone's is refused
  only where the clone lacks the callee's registers: a default clone
  without AVX calling a callee with AVX that returns a 32-byte vector in
  YMM0, or a 64-byte one in YMM0 and YMM1. Clang checks every clone by the
  first listed clone's features, so it accepts such a call when the AVX
  clone comes first and its build's default clone reads the wrong
  registers (unseen on a processor whose resolver picks the AVX clone, which
  is why Clang's program looks right there); it refuses, by the first
  clone's features, calls that bcc compiles right in every clone. A clone
  that inlines an `always_inline` helper whose features it lacks (an
  `avx512f` helper in `target_clones("avx512f", "default")`) is refused by
  name: Clang accepts it, but its default clone calls the helper out of line
  and so runs AVX-512 instructions on a processor without them. Measured
  on 648 programs of a version body calling a `static` or external (bcc-
  or Clang-built) function directly or through a pointer, for 32- and
  64-byte arguments and results, `avx2` and `avx512f` versions and callees,
  with and without `-mavx` and `-mavx2`, on five arms each, and on 216
  programs of `target_clones` bodies under each identity, every clone
  called directly besides the one the resolver picks, on three arms each:
  bcc gets right every result the reference compiler's own build gets
  right in every clone, computes no wrong value on a direct call, and
  refuses by name only where the reference compiler refuses the call or
  its own build computes a wrong value or crashes; its wrong results are
  all pointer calls between a body and a callee whose registers differ,
  returning a vector (and under the GCC identity passing one too, which
  GCC's convention gives the body's registers), where the reference
  compiler's are wrong too.
- Every unit reads the indirect function's address from the GOT, on both
  back ends, as it reads that of one it only declares, for a plain `ifunc`
  and `target_clones` too: GNU ld fills the GOT and initialized data of a
  position-independent executable with the chosen function but gives a
  PC-relative reference the PLT entry, so Clang's units, which reference
  `f.ifunc` PC-relative in an executable, compare two addresses of it
  unequal there, and so do theirs mixed with bcc's; under LLD, bcc's
  default linker, every mix agrees. Two programs of bcc's fail as Clang's
  own do, loudly rather than with a wrong call:
  - A shared library defining `target` versions and an executable that
    refers to the function: `lib.c` holds
    `__attribute__((target("default"))) int f(void) { return 7; }`, the
    `avx2` version, `int lib_call(void) { return f(); }` and `int
    (*lib_pointer(void))(void) { return f; }`; `exe.c` declares both
    versions. Every unit that refers to the function defines `f.ifunc`, and
    the executable's preempts the library's, so glibc refuses to load a
    program whose library refers to the executable's `f.ifunc` (`IFUNC
    symbol 'f.ifunc' referenced in 'liblib.so' is defined in the executable
    and creates an unsatisfiable circular dependency`, exit 127), on every
    back end and for the all-Clang build. Built `-fPIC -shared` and `-fPIE
    -pie`, under GNU ld it fails so whatever `exe.c` does; under LLD an
    `exe.c` that also takes `f`'s address (comparing it with `lib_pointer()`
    and with initialized data) runs, but one that only calls `f()` and
    `lib_call()` fails so too. Avoiding it would leave Clang's symbols (a
    unit that only declares the versions would refer to `f.ifunc` without
    defining it) and break links with Clang-built definitions that never
    refer to the function.
  - The same two units, both defining `f.ifunc` (or a `target_clones`
    function on `main` too), under `-fvisibility=hidden` in a PIE linked by
    GNU ld: LLVM addresses a hidden indirect function PC-relative, which GNU
    ld gives the PLT entry, while initialized data (`int (*q)(void) = f;`)
    holds the chosen function, so the comparison is unequal (exit 99), as in
    the all-Clang build; bcc's native back end reads the GOT there and
    agrees, and under LLD both agree.
  `used` on a set keeps
  its resolver in `llvm.compiler.used`, which cannot hold an indirect
  function. An external version defined before the function became
  multiversioned keeps the plain symbol `f` when no other version is
  defined and nothing refers to the function afterwards, as Clang emits
  it; an alias of the function names that version, and an alias of a
  version the unit does not define is refused by name.
- bcc refuses by name (`bcc does not implement ...`) what Clang accepts but
  bcc does not yet lower faithfully: a block-scope declaration of a
  multiversioned function, a version declared `inline` without `static`,
  `nothrow`, `nonnull`, `used` and `noreturn` on a version (Clang lets
  some of them reach other versions' declarations), versions with
  different parameter types (Clang leaves such a version out of the
  resolver), an alias of one version by its mangled name, and a
  `#pragma weak` naming a multiversioned function as `NAME` or `TARGET`,
  external or after a `static` one's first declaration (Clang carries it out on the declaration it finds where it
  reads it: the default becomes weak before a first `default`, a later
  version is `cannot be combined with attribute 'weak'`, and after the
  second version the set is `never declared`; a `static` function's
  pragma before all its declarations is `never declared` in both).
  Attributes
  Clang ignores (an unknown name, `optimize`, `gnu_inline` or `artificial`
  on a function that is not inline) do not block versioning, and of two
  `target` attributes the valid one counts, as in Clang. A non-call
  reference to a set of two or more versions inside `sizeof`, `typeof` or
  `_Generic` is Clang's `reference to overloaded function could not be
  resolved`.
- Known differences: Clang 23 miscompiles a plain declaration followed by
  `target("default")` and two more versions whose address the unit takes
  (`f` becomes the indirect function, without the default's body or a
  resolver, and the link fails); bcc emits the default version. Clang's
  second error at an invalid first declaration (a default without a
  prototype that a later version redeclares) is not given. A static
  object's number in a repeated name follows bcc's count for each name,
  where LLVM counts over the whole module.
- Evidence: `scripts/multiversion_differential.py --attribute target`
  generates programs with two to five versions of each function (single
  features, pairs, processors and processors with a feature, AVX-512
  among them), declared in random order, ahead of their definitions or
  after a plain declaration, `static`, `static inline` and `inline`, some
  recursive, each version returning a value of its own and counting its
  calls in a static object, called directly, from another function and
  through stored and taken pointers. Each runs on the host and against a
  processor the program describes itself (its own `__cpu_model` and an
  empty `__cpu_indicator_init`), which every arm, the interpreter too,
  then chooses for, and the version each arm runs must be the one Clang's
  priority picks; symbol tables (`readelf`: name, type, binding,
  visibility) with and without `-fvisibility=hidden`, and bcc's versions
  linked with Clang's caller and the other way round, must agree.
  Evidence (2026-12-20, seeds 1-300, on a host with AVX2 and AVX-512):
  587 multiversioned functions with 1,911 versions (400 for a processor,
  363 with an AVX-512 feature, 430 with several parts; 137 `static` and
  95 `static inline`); all 15 arms (LLVM at three levels,
  `-finstrument-functions`, `-fvisibility=hidden` and `-fPIC`; native
  assembly and direct objects with and without `--opt=bcc`, the stack
  protector, `-fPIC` and `-finstrument-functions`; the interpreter twice)
  print what Clang 23 at `-O0` prints and run the version Clang's
  priority picks, on the host and against each program's own processor
  (8,400 runs); Clang at `-O2` agrees (1,200 oracle checks); bcc's
  objects have Clang's symbols on both back ends, with and without
  `-fvisibility=hidden` (1,200 comparisons; a local static object's
  number is left out, which LLVM counts over the whole module and bcc for
  each name, as also outside multiversioning); and 476 links of bcc's
  versions with Clang's caller and the other way round run alike. The
  generator makes no non-`static` inline versions, which bcc refuses.
  Generated redeclarations (4,264 units of two to five declarations with
  every `target` text pair, attributes, storage, uses, other kinds of the
  name, block scopes and parameter types): none that Clang rejects does
  bcc accept, none panics, and each of the 378 Clang accepts and bcc
  rejects is refused by name (162 block scope, 86 parameter types, 44
  `inline` without `static`, 86 kept attributes); the 423 of them that
  link with a `main` in both run alike. Two-unit and three-unit links of
  versions, callers and taken addresses built by Clang and by each of
  bcc's back ends, as executables, under `-fPIC` and as shared objects,
  return what the all-Clang build returns (285 links).

### Target pragmas (2026-12-18)

The pragmas that give a region's functions a `target` attribute
(`translation_phases/pragma_target.rs`), measured against GCC 14.2 and
Clang 23:

- Under the GCC identity, `#pragma GCC target("...")` (or `target "..."`;
  several strings, adjacent strings joined, escape sequences decoded)
  appends its text to the list in force, `push_options` saves the list,
  `pop_options` restores it and `reset_options` returns to the command
  line's features. Each function declared while a list is in force reads
  it as a `target` attribute before its own, as GCC's `decl_attributes`
  does, one pragma at a time: GCC settles the options after each pragma
  and each attribute, so in bcc a feature one brought by default (POPCNT
  and CRC32 with SSE4.2) stays on after a later pragma's `no-sse4.2`,
  where GCC 14 drops POPCNT there and calls `__popcountdi2` (an open
  item, 2026-12-30). A pragma or a
  redeclaration's `target` whose options come out as the command line's
  changes nothing: `target("rdrnd")` and then `target("no-rdrnd")` leaves
  RDRAND on, and a redeclaration in a `no-rdrnd` region keeps the earlier
  declaration's options, before or after the definition; GCC 14 rebuilds
  them nonetheless where the text turns off SSE3, SSSE3, SSE4.1, SSE4.2,
  AVX, AVX2, XSAVE or a baseline feature, as measured. Any other
  redeclaration's `target` replaces the options, after the definition
  too, as GCC compiles the body last.
  The feature macros (`__AVX2__`, `__RDRND__`, ...) of the features bcc's
  command line implements, and the baseline's (`__MMX__`, `__FXSR__`,
  `__SSE__`, `__SSE2__` and the `__SSE_MATH__` pair), follow the list from
  the pragma on, in `-E` too, as GCC 14's do (GCC 13's `-E` left them
  alone); `tests/fixtures/preprocessing/gcc-target-pragma.matrix`,
  measured from GCC 14 by `scripts/generate_x86_gcc_pragma_matrix.py`
  (checked in CI), pins them for every feature turned on and then every
  feature turned off. The processor macros an `arch=` or `tune=` brings
  (`__haswell__`, `__tune_znver3__`) are not changed. Where a pragma
  defines a feature macro the program defined otherwise than `1`, GCC 14's
  warning that the macro is redefined is given, at the pragma (GCC names
  `<built-in>`); one the pragma turns off is removed silently, as in GCC.
  GCC's warnings (`'#pragma GCC option' is not a string`, a
  missing `)`, junk after the option pragmas, `pop_options` without
  `push_options`, all `-Wpragmas`) and errors (a badly formed line, a text
  GCC refuses as it refuses the attribute's, and a pragma inside a
  function) are reported in its words; the pragma is then ignored.
  `#pragma GCC optimize` and the `optimize` attribute, under GCC's identity,
  read their lists as GCC does (a number is `-O` of it, the last level
  wins, a level resets `-ffast-math` to what it implies before the command
  line's own floating options come back). GCC applies only its optimization
  options to a function and ignores any other with "bad option '-f...' to
  attribute 'optimize'" (`-Wattributes`) or "to pragma 'optimize'"
  (`-Wpragmas`), at the pragma and again at each function declared after
  it, and a C++ option with its "valid for C++ but not for C" warning: bcc
  does the same, from GCC 14's list (`configuration/optimize/
  gcc-optimize-options.list`, `scripts/update_optimize_options.py`), so
  `no-strict-overflow`, `strict-overflow`, `no-builtin`, `-m` and `-W`
  options, `trivial-auto-var-init=` and every unknown name are ignored with
  GCC's warning, as GCC ignores them. bcc has no per-function options and
  compiles every function with the command line's, so it applies each of
  GCC's lists to the options in force before it and compares the result
  with the command line's (`configuration/optimize.rs`, which lists every
  option's side). An option that only permits more than the command line
  (`Ofast`, the `fast-math` family down to `no-signed-zeros`,
  `no-trapping-math`, `associative-math`, `reciprocal-math` and
  `no-math-errno`, `cx-limited-range`, `fp-contract=fast`,
  `allow-store-data-races`, `no-semantic-interposition`,
  `omit-frame-pointer`, and `no-wrapv` or `no-trapv` under `-fwrapv` or
  `-ftrapv`) is accepted and ignored, with one warning per unit and
  severity (`-Wattributes` for the attribute, `-Wpragmas` for the pragma,
  in bcc's words, since GCC honors the option and has no such warning; a
  later occurrence an error-making pragma or option reaches is reported
  again): compiling the function without the permission is one of the
  executions it allows. Protection bcc gives per function is honored
  through the function's attributes: `no-stack-protector` as
  `no_stack_protector`, `stack-protector` and its `-strong` and `-all`
  forms as `stack_protect` where the command line protects some functions
  (`-explicit`, which guards only `stack_protect` functions, is met under
  `-fstack-protector-explicit` and refused otherwise), `align-functions=N`
  and `min-function-alignment=N` as the
  function's `aligned`. Every other option whose effect a program can
  observe, in its results, its layout, its ABI or the contents its object
  must have, is refused by name unless the command line gives the same:
  `wrapv`, `trapv`, `wrapv-pointer`, `no-delete-null-pointer-checks`,
  `single-precision-constant`, `semantic-interposition`, `signaling-nans`,
  `rounding-math`, `exceptions`, `non-call-exceptions`,
  `excess-precision=16`, `pack-struct` and `pack-struct=N`,
  `short-enums`, `short-wchar`, `reg-struct-return`,
  `strict-volatile-bitfields`, `stack-protector*` without a command-line
  stack protector, `stack-protector-explicit` under another one,
  `no-omit-frame-pointer`, `stack-clash-protection`,
  `stack-check`, `patchable-function-entry=N`, the `harden-*` options, a
  floating-point guarantee the command line gives up (`math-errno` or
  `trapping-math` under `-ffast-math`), and an invalid level, which GCC
  rejects; main accepted the layout and protection options silently and
  compiled them with the command line's semantics. `no-strict-aliasing`
  and `float-store` are honored by bcc's output as it is (no type-based
  alias analysis, each floating type evaluated in its own format). A level
  changes only speed, and is accepted; after the pragma, as GCC 14
  compiles it, `__OPTIMIZE__` and `__OPTIMIZE_SIZE__` say what the level
  says, and `__FAST_MATH__`, `__FINITE_MATH_ONLY__`, `__NO_MATH_ERRNO__`,
  `__NO_SIGNED_ZEROS__`, `__NO_TRAPPING_MATH__`, `__RECIPROCAL_MATH__`,
  `__ASSOCIATIVE_MATH__` and `__SUPPORT_SNAN__` say what the options say,
  until `pop_options` restores or `reset_options` returns to the command
  line's. GCC compares each pragma's options with those in force before
  it, which the end of a function definition puts back to the command
  line's without redefining a macro, so a macro a region defined stays
  defined after a `pop_options` or `reset_options` that follows a function
  of the region; bcc follows the file-scope braces to do the same
  (`preprocessing/runtime/function_definitions.rs`), and replacing the
  program's own definition is a redefinition, as in GCC. The states after
  each step of 169 generated sequences under six command lines, repeated
  pragmas and the program's own definitions among them, and the
  redefinition warnings, equal GCC 14's
  (`tests/fixtures/semantic/optimize-pragma-macros.list`,
  `scripts/optimize_pragma_macros.py`), but where bcc refuses
  `no-fast-math` under a command line that gives fast math up. GCC's and
  bcc's `-E` run no pragma handler and leave them, and GCC leaves
  `__NO_INLINE__`, `__GCC_IEC_559` and `__GCC_IEC_559_COMPLEX` alone.
  Defining them while bcc evaluates strictly keeps every use correct:
  glibc's `<math.h>` reads them only for `math_errhandling`, which then
  promises less than bcc gives. The attribute's levels and options leave
  the macros alone. Every other option changes only speed or size
  (`unroll-loops`, `no-inline`, `strict-aliasing`, which bcc's absent
  type-based alias analysis makes the same as `no-strict-aliasing`, and
  their kin) and is accepted and ignored, which no program can tell. Clang
  knows neither the attribute nor GCC's pragma: its identity ignores both,
  the attribute with Clang's `-Wunknown-attributes` warning, and `#pragma
  clang optimize off`, which changes only speed, is accepted and ignored.
- Under Clang's rules, `#pragma clang attribute push(attributes, apply_to =
  subjects)`, a bare `push` followed by `#pragma clang attribute
  (attributes, apply_to = subjects)`, `pop`, and their `namespace.` forms
  (a `pop` closes its namespace's latest group, leaving later groups of
  other namespaces), with the operands macro-replaced as Clang replaces
  them: a `target` (or `__target__`) whose subjects are `function`, alone
  or in `any(...)`, applies to each function declared in the region, after
  the declaration's own, the outermost region's first, as
  `Sema::AddPragmaAttributes` adds them; `function(is_member)` matches
  nothing in C. A declaration after the function's definition gets nothing,
  with Clang's warning that the attribute declaration must precede the
  definition, so a body keeps the features it was defined with. A
  redeclaration with another region's text is multiversioning in Clang,
  which bcc refuses by name: it reads a declaration's own `target`
  attributes for multiversioning ([Function
  multiversioning](#function-multiversioning-2026-12-18)), not a region's. The macros do not change. Clang's errors for the
  operand are Clang's words: an unknown subject rule, extra tokens, a
  missing `apply_to`, a `target` on another subject than functions, a `pop`
  without a `push` and a `push` open at the end of the unit. Every other
  attribute in such a region, and a region opened inside a function, whose
  block-scope declarations Clang would give it, bcc refuses by name rather
  than leave out; Clang's `-Wpragma-clang-attribute` warning for an
  attribute no declaration used is not given. Clang ignores GCC's pragmas
  with `-Wunknown-pragmas`, and GCC Clang's, under each identity.
- A function in a region is checked like one with the attribute: calls of
  an `always_inline` function defined in a region from outside it, and
  builtins called after the region, are refused in each compiler's words.
  The regions are read root by root: a GCC pragma within an external
  declaration is placed after it.

AMX, AVX10, AVX512-FP16, AVX512-BF16 and the other extensions remain
undeclared (out of scope; the audit records their use); AVX-512's phase 1
follows.

### AVX-512 (2026-12-19)

`docs/design/avx512.md` has the design and the phases.

- **Features.** `-mavx512f`, `-mavx512vl`, `-mavx512bw`, `-mavx512dq`,
  `-mavx512cd`, `-mavx512vbmi`, `-mavx512vbmi2`, `-mavx512vnni`,
  `-mavx512bitalg`, `-mavx512vpopcntdq`, `-mavx512ifma`, `-mvpclmulqdq`,
  `-mvaes`, `-mgfni` and `-mavxvnni` (and their `-mno-` forms) turn on what
  each compiler's feature needs, as measured (Clang's AVX512F brings F16C
  and FMA, GCC's neither), define the macros, and reach LLVM. GCC's AVX512F
  also defines `__EVEX512__` and, with AVX512VL, `__EVEX256__`, and its
  `__FP_FAST_FMA` macros; `-mno-evex512` and a `target` with `no-evex512`
  are refused by name (bcc has no AVX-512 code of 256 bits only), as Clang
  23, which has no such option, refuses the option.
  `-mprefer-vector-width=` changes no macro in either compiler and stays a
  tuning option bcc ignores. `-march=x86-64-v4` is a level of its own
  (AVX512F, VL, BW, DQ and CD); `arch=` of a processor with AVX-512 in a
  `target` attribute gives its features, and so does `-march=` of a named
  processor (`skylake-avx512`, `znver4` and every other either compiler
  takes; [Processors](#processors-for--march--mtune-and--mcpu-2026-12-25)).
  `-march=native` finds the AVX-512 subfeatures, VPCLMULQDQ, VAES, GFNI and
  AVX-VNNI, and defines no macro of a feature bcc does not implement (SSE4A,
  AVX512BF16, AVX512VP2INTERSECT and others, which Clang defines on Zen 5).
  `__builtin_cpu_supports` and `target_clones` already knew every name and
  priority.
- **Types and the convention.** `__m512`, `__m512d`, `__m512i` (and the
  `_u` forms), the masks `__mmask8` to `__mmask64`, and the internal
  `__v16si` family, as Clang names them. Under System V, a function with
  AVX512F passes a 64-byte vector, or a record wrapping one as the psABI
  classifies it in each compiler's way, whole in a ZMM register as an
  argument and as a result; without it, as before; `static` functions too.
  A direct call passing or returning such a vector in registers between
  functions of which only one has AVX512F (or AVX, for 32 bytes) is refused,
  as Clang refuses it. A
  `target` attribute that turns AVX512F on where the command line has it off
  passes them as each compiler does: GCC whole in ZMM by the function's
  features, Clang the arguments by the unit's and the result whole; a
  32-byte vector keeps its convention where the command line has AVX. One
  that turns AVX512F off is refused for 64-byte vectors another object can
  pass (`docs/design/driver-modes.md`).
  `va_arg` reads a 64-byte vector from the overflow area, as for 32 bytes.
  Both compilers' `-Wpsabi` warnings for a vector passed without its
  feature are given (`lowering/psabi.rs`).
- **Intrinsics.** bcc's own headers (`scripts/generate_avx512_headers.py`
  writes them), in C over GNU vectors and the 128- and 256-bit builtins bcc
  already implements: the AVX512F core (arithmetic, logic, shifts and
  rotates, comparisons into masks, blends, permutes, shuffles, broadcasts,
  extracts and inserts, gathers and scatters, expansion and compression,
  conversions, integer reductions, the mask operations, and the masked
  scalar operations), AVX512BW's byte and word operations, AVX512VL's
  masked forms and its masked loads and stores, CD, BITALG, VBMI, VBMI2,
  IFMA, VNNI and AVX-VNNI, VPOPCNTDQ, VPCLMULQDQ, VAES and GFNI, each with
  Clang's signature and `target`; the differential checks each against the
  Clang-compiled run on every arm. Phase 3 adds what real projects use of
  the rest: AVX512DQ and its VL forms, the floating reductions (Clang's
  `-O0` order and flags at every level), `getexp`, `getmant`,
  `roundscale`, `fixupimm`, `fmaddsub`, `cvt_roundps_epi32` and
  `cvt_roundpd_epi32` (rounding operand 4 or 8 to 11, checked in each
  compiler's words), the 16-bit `permutex2var`, and VL's narrowing
  conversions, each exact in values and MXCSR flags against the hardware
  in every rounding mode and under denormals-are-zero and flush-to-zero
  (`scripts/avx512_exact_check.py`); a unit loads them only when it names
  one. Not yet: the other embedded-rounding
  and SAE (`_round`) forms, `scalef`, `range`, `reduce`, `rcp14` and
  `rsqrt14`, the unsigned 64-bit conversions, FP16 and BF16
  (`docs/design/avx512.md`, "Phase 3"). `<immintrin.h>` loads them only for a
  unit that names what they declare: the command line preprocesses lazily
  first and starts again with them when the unit does
  (`preprocessing/lazy_headers.rs`), so every other unit's tokens, text and
  code are those of the headers before them. A macro intrinsic evaluates
  each operand once, refuses a non-constant immediate as Clang does, and
  checks one out of range as each compiler's builtin does, in its words
  (`scripts/avx512_immediates.tsv`); it names bcc's helper where Clang names
  its builtin when the function lacks the feature. A masked floating
  operation or comparison raises no exception for the lanes its mask leaves
  out, and the comparisons signal as their predicate says (so do AVX's
  `_mm_cmp_ps` and kin now). `__has_builtin` reports no AVX-512 builtin.
  Under the GCC identity, where VAES does not imply AES, VAES's intrinsics
  need only VAES.
- **Back ends.** LLVM gets the features and the `<8 x i64>` arguments and
  results it gives ZMM registers. The native back end compiles the
  intrinsics as scalar lane code, as it does AVX2's, and refuses by name a
  function whose 64-byte vectors travel in ZMM registers. The interpreter
  runs them exactly, and its modeled processor reports no AVX-512 feature
  (`backend/interpreter/processor.rs`).

### When GCC declares an x86 builtin (2026-12-19)

GCC 14 declares an x86 builtin of an ISA extension only once something
before it has enabled the extension, and keeps it declared from then on
(`ix86_add_new_builtins`); until then `__has_builtin` answers 0 and a call
is an implicit declaration, which GCC 14 refuses. Measured with GCC 14.2
and its own headers, what enables an extension is:

- the command line (`-mavx2`, `-march=x86-64-v3`);
- a `#pragma GCC target`, also one popped (`pop_options`) or reset
  (`reset_options`) since, when compiling and under `-E` alike;
- when compiling only, a `target` attribute its parser has read on a
  function declaration, a prototype or a definition, in any spelling
  (`__target__`, `[[gnu::target]]`, through a macro, with several strings);
  under `-E` GCC runs no parser and no attribute counts;
- nothing else: not a call of a function named `target`, nor
  `target_clones`.

GCC's intrinsic headers open a pragma region for their extensions, so a
header declares their builtins under `-E` too: `<pmmintrin.h>` SSE3,
`<tmmintrin.h>` SSSE3 as well, `<smmintrin.h>` and `<nmmintrin.h>` SSE4.1,
SSE4.2 and CRC32 as well, `<immintrin.h>` and `<x86intrin.h>` all of
bcc's.

Under the GCC identity bcc follows that rule for the `__builtin_ia32_`
names of its registry. `src/target/x86_features/gcc_builtins.rs`, generated
from GCC 14 by `scripts/generate_x86_gcc_builtin_isa.py`, gives each one's
gate (153 always declared, 224 gated by one option or, for
`__builtin_ia32_monitor` and `__builtin_ia32_mwait`, by `-msse3` or
`-mmwait`, and 35 never: Clang's names, which bcc's headers still call).
The preprocessor records what is declared from which output token on
(`Context::gcc_declared_isa`): the command line's extensions, each `#pragma
GCC target`'s, and, when compiling, each `target` attribute's, which it
finds by following the attribute syntax in its output
(`preprocessing/runtime/target_attribute.rs`); `__has_builtin` answers from
the record. Semantic analysis counts a gated builtin as declared where a
function uses it if it was before the external declaration began, or the
function's own `target` enables it, and otherwise treats it as an
undeclared identifier. bcc's intrinsic headers open the same pragma
regions as GCC's under the GCC identity, empty, since bcc's functions carry
their own `target` attributes. The script also writes
`tests/fixtures/preprocessing/gcc-builtin-declarations.matrix`: GCC's
`__has_builtin` answer for every name in 24 states, compiled and under
`-E`, and how a direct call of one builtin of each gate fares in seven
contexts; `target_pragmas::gcc_builtin_declarations_match_gcc_14` checks
bcc against all of it, and CI checks the matrix against GCC 14.

Left: GCC ignores a `target` attribute on anything but a function (a
`typedef`, with a warning), which the preprocessor, reading tokens, counts;
and a `target` attribute on another declaration earlier in the same
external declaration (a nested function's) does not count for calls in
it, where GCC counts it. A call of one of the 35 names GCC lacks is
accepted, as bcc's headers need them.

### Common GCC scalar intrinsics (2026-10-12)

`GnuBuiltins` is a GNU-origin feature in the existing configuration vocabulary.
The semantic checker reports it for ordinary-call bit counts/swaps, expectation
and alignment hints, trap/unreachable/prefetch, constant/object-size queries,
overflow operations and stack allocation. `__has_builtin` recognizes the
implemented reserved names through the shared classifier; generic unsupported
builtin names remain false. `alloca` is also recognized in GNU mode, retaining
ordinary local/internal names. GNU syntax for case ranges, omitted conditional
operands and statement expressions continues to use its existing parser gates;
C2y case ranges retain their ISO gate. The lowering/backend contracts and
conservative query choices are documented in [middle-end.md](middle-end.md).

### PR #41 round-1 mode corrections (2026-10-13)

Plain `alloca` requires a GNU mode and an unshadowed implementation binding;
user declarations and definitions remain ordinary calls in every mode.
`__builtin_alloca` is available in strict modes when unshadowed. Freestanding
compilation keeps C89 implicit `int ()` for ordinary library spellings, while
explicit reserved library aliases retain their prototypes. The expression-only
varargs spellings are ordinary identifiers with binding-aware intrinsic
checking; `__builtin_va_arg` keeps its reserved type-operand syntax. GNU89
extern-inline mode follows the MSVC body's existing target rule unless an
explicit `gnu_inline` attribute requests GNU omission. Semantic diagnostics
now enforce the GCC prohibition on entering statement expressions while
preserving internal and outward jumps.

## 2026-10-13: GNU representations and initializer support

`packed`, `aligned`, scalar `mode`, union casts and range designators now have
semantic and lowering support under the existing GNU extension policy. `_Alignas`
has C11 constraints and completed-declarator storage alignment. Retained layouts
also support existing `typeof`, `__builtin_types_compatible_p`, `__builtin_offsetof`
and expression-alignment queries. `__builtin_signbit[f/l]`, `__builtin_isinf[f/l]`,
`__builtin_copysign[f/l]` and `__builtin_snprintf` are binding-aware builtins.
The type-generic `__builtin_isnan`, `__builtin_isfinite`, `__builtin_isnormal`,
`__builtin_isinf_sign` and `__builtin_fpclassify`, which glibc's `<math.h>`
selects for Clang, fold constants and lower to ordered comparisons.
`__builtin_complex`, which glibc's C11 `CMPLX` uses for Clang, takes a real and
an imaginary part of one real floating type, without promotion, and folds two
constants into a complex constant. It evaluates both operands once and lowers
supported F32/F64/F80 complex values through pair-valued expressions, component
lvalues, conversions, arithmetic, object initialization and ABI boundaries.
F32/F64 execute in the interpreter, LLVM and native backend; x87 complex
arithmetic uses LLVM and retains the existing native/interpreter F80 boundary.
Real and complex binary128 lowering remain explicitly unsupported. The
interpreter supports complex component extraction functions; full complex libm
coverage is not implied.
`__builtin_frame_address` and `__builtin_return_address` take a constant level
and lower level 0 (MinGW-w64's Clang `setjmp` passes the frame address), and
levels 1 to 64 outside Windows by walking the frame-pointer chain as GCC does,
which unoptimized Linux code and `-fno-omit-frame-pointer` keep (see
[middle-end.md](middle-end.md#outer-frame-addresses-2026-11-08));
`__builtin_extract_return_addr` and its inverse `__builtin_frob_return_addr`,
which GCC and Clang both take as `void *(void *)`, are the identity.
GCC's `__builtin_setjmp (void *)` and `__builtin_longjmp (void *, 1)`
([Nonlocal Gotos](https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html))
take GCC's `void *` buffer and require an integer constant that converts
to the `int` 1, as GCC and Clang do (a value the conversion changes gets
`-Wconstant-conversion`, which bcc reports only there so far); they run on every back end with LLVM's buffer layout (see
[middle-end.md](middle-end.md#gccs-builtin-setjmp-and-longjmp-2026-10-27)).

GCC's `__builtin_apply_args ()`, `__builtin_apply (void (*) (), void *,
size_t)` and `__builtin_return (void *)`
([Constructing Calls](https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html))
forward a function's arguments to another function and return what it
returns, without either type. They are GCC's alone: the GCC identity has
them on the Linux targets, with GCC's x86-64 block layout, in the
interpreter and through the LLVM and native back ends; the Windows and
WebAssembly targets refuse them by name, and Clang's identities report
the names as unknown builtins, as Clang does (see
[middle-end.md](middle-end.md#gccs-untyped-calls-__builtin_apply-2026-12-10)).

GCC's `__builtin_clear_padding (T *)`
([Other Builtins](https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html))
zeroes the bits of an object that hold no part of its value, on every back end,
in a loop for a large array. Measured against GCC 14.2 and Clang 23.1 with
[`builtin_clear_padding.c`](tests/fixtures/programs/builtin_clear_padding.c),
the value bits are those of the members, the 10 bytes of an x87 `long double` in
16 and the low `N` bits of a `_BitInt(N)`; every bit of a `_Bool` is value.
Each identity follows its compiler where they differ:

| | GCC | Clang |
| --- | --- | --- |
| Array or function designator operand | decays | refused |
| Pointer to a function | accepted, clears nothing | refused |
| Pointer to `const` array elements | accepted | refused |
| Pointer to `_Atomic` | refused | accepted |
| Pointer to a variable length array | clears each element | accepted, clears nothing |
| Bit-field directly in a union | whole bytes it reaches are value | its bits are value |
| `nullptr_t` member | padding | value |

Clang 23.1 also leaves an array of constant length alone where its type was
spelled with a typedef, `typeof` or parentheses, so `struct S (*p)[3]` is not
cleared and `&a` of `struct S a[3]` is. bcc's types do not keep that spelling,
and it clears them all. A union over 1 MiB that no member covers with value bits,
and a type that takes over 2^20 runs to describe, are refused by name.

GCC contracts: [common attributes](https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html),
[union casts](https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html),
[designated initializers](https://gcc.gnu.org/onlinedocs/gcc/Designated-Inits.html),
and [other builtins](https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html).
ISO constraints and arithmetic/address constant classification remain those of
C99 §6.6 and §6.7.8; standard alignment follows C11 §6.7.5. GNU range expressions
execute once for the entire selected range. Vector execution, inline assembly
and nested functions remain outside this change; label relocations
arrived with labels as values below.

PR #42 round-1 repairs complete explicit alignment of packed System V
bit-fields, occupied-bit sizing of packed unions and lowering/static packing
of fields spanning more than their declared slot. Microsoft bit-field units
follow bundled Clang, including its MinGW/MSVC alignment difference.
GNU `aligned` uses semantic integer constant evaluation; `vector_size` retains
its token reducer. In a member's declaration, among its specifiers or after its
declarator, alone or beside `vector_size` in either order and spelling,
`aligned` sets the member's storage alignment, which it can only raise, also
for a vector member (`V v __attribute__((aligned(8)))` with a 32-byte `V`,
and `int v __attribute__((vector_size(32), aligned(8)))`, stay at a 32-byte
offset, as in GCC and Clang); on a typedef or an object it sets the vector
type's alignment, which it may lower. C11 §6.7.5p4,p6 combines multiple `_Alignas` requests before
checking natural alignment, including runtime-sized arrays and VLA typedefs.
In a declaration that declares no object (`_Alignas (0) struct s;`), the
operand is checked as each compiler checks it (an incomplete structure, union
or enumeration is an error for both; GCC also rejects an array of unknown size,
`_Alignas (int[]) struct t;`, and an expression that is no valid alignment,
which Clang does not read), and then, where the declaration
declares a tag, the specifier is ignored with a warning: GCC's `useless
'_Alignas' in empty declaration`, in no group, and Clang's `'_Alignas'
attribute ignored [-Wignored-attributes]`.
See [the semantic repair record](semantic-analysis.md#pr-42-round-1-layout-and-alignment-repairs-2026-10-13)
and [GCC's packed/aligned sections](https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html).

## GNU entity attributes and attribute status (2026-10-14)

Semantic analysis validates every attribute once and retains its meaning as
facts; lowering consumes the facts and never reads attribute tokens
([semantic-analysis.md](semantic-analysis.md#gnu-entity-attributes-and-cleanup-regions-2026-10-14)).
Each name in an attribute list, in any position (declarations, type names,
pointer levels, members, tags, enumerators and statements), is looked up once
in `semantic_analysis/attributes/catalog.rs`, under the spellings bundled
Clang knows for the target (`catalog/spellings.rs`, read from the pinned
Clang): GCC's attributes take `[[gnu::...]]` and Clang's own `[[clang::...]]`,
so `[[clang::weak]]` and `[[gnu::overloadable]]` are unknown;
GNU and `gnu::` `dllimport`, `dllexport` and `guard` exist only on the
Windows targets and `ifunc` only for glibc. Non-Windows
`__declspec(dllimport)` and `__declspec(dllexport)` warn under
`-Wignored-attributes`; their GNU spellings remain unknown, and attribute
availability queries remain zero. Unknown names warn as Clang's `-Wunknown-attributes`
("unknown attribute 'gnu::name' ignored", at the namespace, ranged through
the name, and for a GNU list through its arguments, as Clang ranges them); a
vendor prefix other than `gnu::` or `clang::` is unknown, as in Clang. GCC
attributes Clang lacks (`noipa`, `access`, `optimize`, `copy`, `noplt` and
the others the table marks GCC-only) are unknown under the Clang identity in
their GNU and `gnu::` spellings since 2026-12-23, as in Clang: they get
Clang's unknown-attribute warning and mean nothing (`noipa` no longer marks a
function `noinline` there, as Clang does not); `__has_attribute` answers
Clang's 0 for them. The rule: an attribute that only hints, optimizes or
diagnoses may be dropped as Clang drops it, but one a correct call or
layout needs is honored or refused by name, never dropped, even where
Clang's own build drops it: GCC's `no_callee_saved_registers` (a callee
that preserves no register), in the spellings GCC applies (`__attribute__`
and `[[gnu::]]`, not `[[clang::]]`, which GCC ignores), gets Clang's warning
and is refused when code is generated, as before; it is the only one of GCC's own attributes bcc
honored or refused before that changes calls, layout or linkage. The GCC identity keeps GCC's meaning and answers, and
`target_version`, which GCC implements on AArch64 and RISC-V only, gets
GCC's "not supported on this machine" warning (`-Wattributes`) there.

GCC's `strub` (stack scrubbing), measured from GCC 14's code, changes a
function's interface only in its "at-calls" mode, which `strub` without
an argument means on a function or a function type: GCC passes the
function a hidden watermark pointer and brackets its body with
`__strub_enter` and `__strub_leave`, and calls through a pointer to such a
type the same way. Under GCC's identity bcc refuses such a function,
function type or call by name when it generates code (in the GNU and
`gnu::` spellings GCC knows), and gives GCC's diagnostics for the
argument: "'strub' attribute ignored because of argument" for a mode GCC
does not know, "ignoring attribute 'strub' because of excess arguments"
for an argument on what is no function, and "wrong number of arguments"
for two. "callable" and "disabled" change no code; "internal", and `strub`
on a variable, scrub the stack inside a wrapper whose interface is the
function's own: bcc accepts them without scrubbing the stack. Clang does
not know the attribute, and its own build passes no watermark: under its
identity `strub` is Clang's unknown attribute and nothing more, as with
Clang.

GCC's `copy` under its identity (Clang does not know it) gives exactly
GCC 14's effect, measured case by case
(`tests/fixtures/semantic/gcc-copy-effects.list`, 1,290 cases recorded
from GCC 14's assembly by `scripts/gcc_copy_effects.py`, checked in CI, and
replayed against bcc by `tests/integration/gcc_copy.rs`), or is an error
naming it ("'copy' attribute not yet supported here"), reported during
analysis because the layout it would give decides constant expressions.
The cases cover the reviewers' shapes: every spelling and declarator
position, redeclarations of the destination before and after the copy and
at block scope, explicit attributes beside it, two copies, chains, and
member, element, enumerator, qualified, thread-local and vector sources. A
code case compiles three ways (with the copy, plain, and with the attribute
written on the destination) and requires bcc's copy to give the code GCC's
does, the written or the plain one, wherever bcc's written attribute
changes the code at all, and the written attribute's code exactly where it
does not (`const`, `pure`, `cold`, `hot`). What bcc carries:

- On a function naming a function (`f` or `&f`) and on a variable naming
  a variable, every attribute GCC copies (`catalog/copy.rs`, generated by
  `scripts/gcc_copy_attributes.py`) that the named entity was declared
  with, on any of its declarations and through a `copy` of its own,
  applies as though written there, through the same handling and records
  written ones use: `section`, `used`, `constructor`, `format`,
  `format_arg`, `alloc_size`, `returns_nonnull`, `cleanup`, a function's
  `aligned`, `target`, and `noreturn` in any spelling (`_Noreturn`,
  `[[noreturn]]`), so calls and later declarations treat the copy alike.
  The generator writes each attribute on a source shape GCC 14 takes it
  on (a pointer return, a format position, a character array, a local),
  and fails on an attribute no shape suits unless a hand-checked list
  says why (another kind's, a statement's, another target's); it measures
  members too. A copy carrying an attribute GCC then ignores with a
  warning, or that GCC cannot be asked about (`__builtin_has_attribute`
  crashes on the `no_sanitize` family), or one bcc drops with a warning
  when written, is refused naming `copy`. A member takes nothing but the
  layout below and what changes nothing on a member (`nonstring` on one
  is refused). The argument is a use of the source: a deprecated one gets
  GCC's warning, an unavailable one its error.
- A variable takes the named variable's user alignment in place of its
  own, and of its typedef's, below its type's too: the alignment a
  declaration asks for with `aligned` (raised to the variable's own), else
  that of its structure or union type, or of the one a pointer points to
  (not an array's element); `_Alignas` and a typedef's alignment are not
  carried. With an alignment the declarations ask for themselves
  (`aligned`, `_Alignas`, an earlier copy) the larger stays. The alignment
  goes where a written `aligned` goes, so the object's later declarations
  keep it. A member takes the same alignment, and
  the packing of the variable's structure, union or enumeration type, or
  a function's code alignment.
- A typedef takes the alignment of the named entity's structure, union or
  enumeration type, else the oldest `aligned` its declarations write, which
  may lower it; GCC's warning for `packed`, which it ignores there.
- After the destination's definition, and on a block-scope declaration
  of an entity with linkage, only a copy that changes nothing there (no
  alignment, no `noreturn`, and nothing but `unused`, `common` and
  `nocommon`) is carried; GCC still gives such a declaration the
  alignment and section, and merges the block's into the entity's other
  declarations.
- In a type position GCC gives `copy` to the type: the standard
  `[[gnu::copy]]` after a specifier or a declarator, a GNU list after a `*`
  or at the start of a parenthesized declarator, a list in a type name and
  one on a structure, union or enumeration specifier. That type takes the
  attributes of the type of what is named, or of the type it points to,
  and a function type takes a function's `noreturn`. bcc carries nothing
  there silently when nothing changes (a source of a type without such
  attributes, `packed` on a type that is no definition, alignment on an
  enumeration); gives the declared function's own type a copied
  `noreturn` (`int f(int) [[gnu::copy(g)]]`, `int (__attribute__((copy(g)))
  f)(int)`); and refuses the rest.

Everything else is the error, each a case whose effect bcc cannot give:
another form of argument (`*p`, a cast, a member, an element); a type
position whose type would take an alignment, packing or `noreturn` (the
pointer after `int * __attribute__((copy(x)))` with `x` of an aligned
structure type, a structure definition, a parameter's pointer type); a
bit-field, which takes no copied alignment in bcc's layout; a GNU list
inside parentheses after the name, which GCC's grammar rejects; a copy
after the definition or on a block-scope declaration with linkage that
carries anything; a weak reference source; a copied
calling convention other than the target's own, a representation,
`hardbool`, and the effects bcc gives no declaration even when written
(`retain`'s retained section, `noinit`, `persistent`, `symver`, `strub`); a
constructor or destructor copied onto a function with parameters, which
bcc does not run; a typedef whose source carries more than `aligned`
(GCC rejects `section` there). `__has_attribute(copy)` answers GCC's 1.

The rule is closed-world. What a `copy`'s source carries is read from its
own declarations as written, never from its type's shape (bcc's types are
structural, and two equal types written through different typedefs are
different sources): the attributes on any of its declarations, and every
attribute anywhere in its type, at every level, through typedefs (each
typedef's own attributes and its type's), the structure, union or
enumeration it names (its attributes, however written), pointers, arrays,
function results and parameters, qualifiers, `_Atomic` and `typeof`. GCC
reads the attributes of one type of the source's: a variable's own type or,
for a pointer, the type it points to (never the pointer type itself), and a
function's own function type; never a parameter's or the result's type, an
array's element, or what a pointer to a pointer, to an array or to a
function reaches. GCC also gives a function the declaration attributes of
the typedef its declaration specifiers name, at any declarator depth (not
through a typedef chain, `typeof` or a type-position list), and its copy
carries them: the typedef's `aligned` gives a member that alignment and a
function its code alignment, which bcc carries; what changes nothing there
is dropped; `noreturn` (a pointer-to-function typedef, which makes the
destination not return), `warn_if_not_aligned` and `used`, which change
GCC's diagnostics, are refused. A GNU list after the `*` of a function's
result appertains as GCC's `ATTR_FLAG_FUNCTION_NEXT` gives it: the
attributes the `pointer.` cases measure to reach the function are among its
own (but `noreturn`, which bcc gives as Clang does), and a copy from a
function with `noreturn` there, with `noreturn` beside an attribute GCC
excludes it with on any of its declarations, or with one GCC keeps on the
pointer (`aligned`, `cold`, `hot`, `format`, `deprecated`, `visibility`,
`warn_unused_result`, `sentinel`, `alloc_size`, `alloc_align`,
`assume_aligned`) is refused, as is a GNU list after another `*` or after a
variable's `*`, and a source declared with `__auto_type` or `typeof` of an
expression. The generator measures each of these levels for each kind of
source with a detector GCC takes there and whose copy shows (its `level.`
probes: a packed structure there, copied onto a pointer member, packs it
only where GCC reads it; `unused` written on the type there silences
`-Wunused` only where GCC reads it; the specifier typedef's `aligned`; a
function's own type through a `format` typedef), fails when a level has no
such probe or GCC ignores a detector, and `catalog/copy_types.rs` records
them; what a level GCC does not read carries is dropped. bcc carries a
`copy` only when each attribute at a level GCC reads is, where it is
written, a class the effect generator measured onto that kind of
destination and the replay test covers; `catalog/copy_types.rs` lists them,
written by `scripts/gcc_copy_effects.py` from its kept cases: a structure's
`aligned` or `packed`, an enumeration's `packed` and a union's `aligned` on
the source's own type, a structure's `aligned` through one pointer or as an
array's element, and a typedef's `aligned` or `vector_size`, each onto a
variable, a member, a typedef or a type position, and onto a bit-field
where the source carries nothing else. Any other source carrying an
attribute at a level GCC reads is refused naming `copy`, as is a function
source whose own function type carries any (a typedef's `format`, a
standard attribute after the declarator). So is a variable holding a
function type with an attribute on its declarations that GCC gives that
function type (`noreturn`, `format`, `nonnull`, `const`, ...: any that is
not a variable's); its own `aligned`, `section` or `used` are carried as
from any variable (measured). Onto a function, GCC ignores a copy from any
variable with a warning, and so does bcc. A source carrying no attribute at
all, on its declarations or in its type, changes nothing, as in GCC.
Refused although GCC's copy does nothing there: attributes that reach a
function type through a typedef or a position GCC does not copy from
(`noreturn` before the `*` inside parentheses, `[[gnu::noreturn]]` on the
function or pointer type), `pure` or `const` through a typedef, a tag's or
typedef's `may_alias`, `deprecated` or `transparent_union`, a `mode`
typedef, a `weak`, `vector_size` or `mode` source onto a typedef or a
parameter, and an aligned structure onto a block-scope `extern`. GCC's
"'packed' attribute ignored" warnings for a packed structure or enumeration
object copied onto a member or a block-scope `extern` are not given; the
code is the same. bcc acts on none of `nonnull` on a function pointer,
`returns_nonnull` on one, `sentinel`, `warn_unused_result`, `access`,
`format_arg`, `assume_aligned`, `alloc_align`, or `format` on a member even
when they are written. A copy of them onto a function is the written
attribute's (nothing more); from a function pointer or onto a member it is
refused under the closed-world rule.

In a unit with a `copy` attribute written attributes behave as on main under
both identities ([GCC's order](#gccs-order-for-noreturn-2026-12-28) leaves
such a unit alone). Follow-ups, each refused when copied: GCC gives a GNU
`noreturn` after the `*` nearest a function declarator to that function
(also `void * const __attribute__((noreturn)) (* f(int))(void)`), where
bcc gives it, as Clang does, to a function type the pointer points to;
GCC applies `noreturn` or an attribute it excludes (`const`, `pure`,
`returns_twice`; `malloc`, `alloc_size` and `alloc_align` on a function
returning a pointer; `warn_unused_result` on one not returning `void`)
in an order of its own across the declaration's lists and earlier
declarations, with an "ignoring attribute" warning, where bcc applies
both; and the other attributes GCC keeps on the pointer after a result's
`*` bcc gives the function (their code differs from GCC's where they
act: `aligned`, `cold`, `hot`, `visibility`, `deprecated`). A parameter
as a `copy` source is refused at any level, also where GCC reads nothing
(`X s[2][3]`, `X *s(void)`).

The rule under GCC's identity: `copy` gives GCC 14's effect, or behaves
exactly as the same attribute written on the destination does in bcc (for
what bcc does not act on or does not diagnose even when written: `cold`,
`hot`, `const`, `pure`, `tls_model` and section type conflicts), or is
refused naming `copy`. Code without `copy` behaves as before, except that
`tls_model` gets GCC's own diagnostics.

- A copied section is the same section written on the destination: two
  on one declaration get the written warning, and bcc diagnoses no
  section type conflict (an open item below).
- A copied `common` or `nocommon` on a declaration that defines nothing
  is dropped, as GCC drops it (the object's last definition decides);
  written ones keep bcc's rule.
- `tls_model`, written or copied, is accepted and not applied, silently
  where GCC accepts it, with GCC's warnings where GCC ignores it (not a
  variable, no thread storage) and its error for an unknown model: bcc
  chooses each access model itself, the general-dynamic one where the
  variable may be another module's, which is correct for every model.
- bcc merges no attribute of a block-scope declaration of an entity with
  linkage into the entity's other declarations, which GCC 14 does (an
  open item): a `copy` on such a declaration that would carry anything
  (an alignment, a section, `noreturn`, ...) is refused naming `copy`;
  one whose source carries nothing changes nothing, as in GCC.
- `copy` naming the entity its own first declaration declares is GCC's
  "undeclared"; a weak reference source is refused naming `copy`.

Open items that predate the rule and contradict it, recorded on
2026-12-24 for separate work:

- `cold` and `hot`, written or copied, leave a function in `.text`, where
  GCC 14 places it in `.text.unlikely` or `.text.hot`.
- Sections under GCC's identity, written or copied, keep bcc's verdict
  where GCC 14 differs: entities of different kinds in one named section
  (a `const volatile` object and a writable one, a function and data) are
  GCC's section type conflict, which bcc accepts, and two sections on one
  declaration get Clang's warning rather than GCC's.
- A block-scope `extern` declaration's attributes (its alignment, for
  one) reach the entity's other declarations in GCC 14, before and after
  the block, and not in bcc. The reviewers' `BLK` matrix (342 programs,
  `-O0` and `-O2`) is the specification.
- Shared with main, no fix yet: `counted_by` whose count is a member of an
  anonymous union (Clang's "cannot refer to a union member") or names an
  enumerator is accepted where Clang 23 rejects it; and `strub` with no
  argument on a variable gives it a type of its own in GCC 14, so using
  its address as a plain pointer (`int *p = &v;`) is GCC's
  incompatible-pointer error, which bcc's GCC identity accepts.
- Settled on 2026-12-25: `counted_by` (and `counted_by_or_null`,
  `sized_by`, `sized_by_or_null`) gets Clang's errors under its identity
  for an argument that names nothing ("use of undeclared identifier"), an
  object outside the record ("field 'n' in 'counted_by' not inside
  structure"), no single identifier ("argument must be a simple
  declaration reference") or a member of no integer type but `bool`,
  and on a union's member ("cannot be applied to a union member"),
  without Clang's note at the object and with a point caret where Clang
  ranges an expression or the member. Clang looks for the count among the
  record's earlier members through anonymous structures in both
  directions, into an earlier anonymous member and out to the record an
  anonymous structure or union is a member of (the Linux `struct_group`
  pattern), and so does bcc. Still open, as on main: Clang's errors for a
  fixed-size array, a non-pointer, a parameter, a missing argument, a
  pointer to a function and `sized_by` on an array; and a count found
  across a named nested structure is "use of undeclared identifier" where
  Clang says it "isn't within the same struct". GCC 14 does not know the
  attribute and GCC's identity accepts it as before. Two calling conventions on one function declaration are
  Clang's error "X and Y attributes are not compatible" for each later one
  whose meaning on the target differs from the first's (the target's own
  convention named `cdecl`, which those Clang ignores there also mean;
  `regparm`, `device_kernel` and `no_callee_saved_registers` never
  conflict), measured on every pair of the 24 conventions; GCC's identity
  gives GCC's error for `ms_abi` with `sysv_abi` only, as GCC 14 does.
  `noinline` or `always_inline` with `target_clones` is Clang's error on
  one declaration only, at the function's name, as Clang 23 gives it;
  bcc refused them on separate declarations too. Still open: on Windows
  targets bcc ignores `target_clones` with a warning where Clang refuses
  it beside `noinline`.
- Calling conventions in function types: bcc's diagnostics differ from
  Clang 23's and GCC 14's in general wording only
  (`tests/fixtures/semantic/convention-types.gaps`,
  `docs/design/calling-conventions.md`, "Remaining differences"), and
  attributed-type sugar is not printed: a written convention that changes
  no type (`int (int) __attribute__((stdcall))` on Linux) prints as the
  plain type.
- An attribute argument list with unbalanced delimiters in a standard
  list is bcc's parse error under both identities. GCC 14 rejects every
  such list ("expected ')' before ']' token"), as C23 §6.7.13.2 asks a
  balanced token sequence, and so does Clang 23 for an attribute it knows
  (`[[gnu::aligned((8)]]`, `[[deprecated(("x")]]`). For one it does not
  know, Clang decides so while parsing and skips the argument with
  `Parser::SkipUntil(tok::r_paren)`, which skips nested `()`, `[]` and
  `{}` and stops before a closer that matches a delimiter open anywhere in
  the parse (the list's own `[[`, or an enclosing parenthesis or brace):
  `[[gnu::foo(("x")]]`, `[[gnu::target_version(("default")]]`,
  `[[gnu::foo({)]]` and `[[clang::foo((1)]]` get only the unknown-attribute
  warning, while `[[gnu::foo((]]`, `[[gnu::foo(]]` and `[[gnu::foo([)]]`
  consume a `]` of the list and are Clang's "expected ']'" error (measured
  on 14 forms). Matching it would need the parser to know Clang's
  attribute names, a semantic table, and the depth of every delimiter open
  around the list, and to give Clang's follow-on errors, so it stays open.

Under the GCC identity only, GCC's `scalar_storage_order` (GNU and
`gnu::` spellings) follows GCC: a missing or invalid argument is GCC's error;
on a structure or union definition the last one names the byte order of the
record's scalars, `"little-endian"` being the native order of every bcc
target and `"big-endian"` the reverse one ("Scalar storage order" below). On
an object, function, parameter, member, enumeration definition or a typedef
of another type it is ignored with a warning, and on a tag that is only named
or declared silently, as in GCC. On a typedef of a structure or union type
GCC makes a variant of the type in the given order; bcc refuses such a
typedef when the order is not the record's own, and in a type name, such as
a cast's, ignores the attribute without GCC's warning. `#pragma scalar_storage_order` is described
with the other pragmas. The other identities keep the unknown-attribute
warning: Clang and clang-cl ignore the attribute, and TCC compiles it in the
native order without a diagnostic. Unknown-attribute and dropped-attribute warnings follow
`-Wno-unknown-attributes` and `-Wno-ignored-attributes`, respectively, and
the matching `-Werror=` options. Warnings are withheld inside system headers,
so library headers stay quiet.

An attribute that a redeclaration adds after the entity's function body or
initialized definition is ignored with Clang's "attribute declaration must
precede definition" warning, unless a declaration up to the definition
already wrote it; type attributes (layouts, conventions, `noreturn`) still
apply, a late `alias` is the alias-definition error, and a tentative
definition completes only at the end of the unit. String arguments may carry
an encoding prefix, which Clang's `-Winvalid-unevaluated-string` warning
reports and ignores. `constructor()` takes the default priority, and too many
arguments are an argument error, not a syntax error.

Implemented meanings, with Clang's applicability diagnostics:

- `cleanup(f)` on an automatic variable calls `f(&var)` on every exit from its
  scope (fallthrough, `break`, `continue`, `return`, `goto`, the end of a
  statement expression), innermost variable first and interleaved with VLA
  storage release, after the return or tail value is computed. `f` must be a
  function taking one parameter that `&var` converts to; discarded qualifiers
  and `void *` are accepted, as Clang does. Elsewhere it warns as ignored. A
  goto or switch case that enters the variable's scope, and an indirect goto
  that enters or leaves it, are errors, as in Clang. `longjmp` does not run
  cleanups. Under `-fexceptions` the cleanups also run while an exception
  or a forced unwind (`_Unwind_ForcedUnwind`, glibc's thread cancellation)
  leaves a call in the scope, innermost first; calls of `nothrow`
  functions, and under Clang's identity of `const` and `pure` ones, need
  none, as the two compilers decide; a cleanup function that unwinds while
  unwinding runs the outer cleanups under GCC's identity and calls `abort`
  under Clang's (`middle-end.md`, "Cleanups while unwinding"). For a
  returned structure, GCC's value semantics apply: Clang's
  named return value optimization lets a cleanup modify the returned copy,
  bcc's and GCC's results do not see that change.
- `constructor`/`destructor` with an optional integer constant priority
  (default 65535) register a function definition: `llvm.global_ctors` and
  `llvm.global_dtors` in the LLVM back end; the interpreter runs constructors
  before `main` in increasing priority (ties in definition order) and
  destructors after `main` returns or `exit`, in decreasing priority (ties in
  reverse order), not after `abort`. Priorities outside 0-65535 are errors and
  0-100 warn as reserved, as GCC does (bundled Clang accepts both silently).
  A constructor or destructor with parameters is refused.
- `alias("target")` makes a declaration another name for a definition of the
  same translation unit, resolved through alias chains (an LLVM global alias).
  Clang's errors apply: the target must be defined (by its emitted symbol name),
  an alias cannot be a definition (a non-`static` file-scope object without `extern`
  is a tentative definition), functions alias functions and objects objects,
  and cycles are rejected; differing function types warn
  (`-Wattribute-alias`). Overload aliases remain distinct and can be exported
  from Windows DLLs; target strings use the target's Itanium or Microsoft name.
  Repeated alias definitions diagnose. Block-scope aliases validate their
  arguments and participate in redefinition checks but neither emit an alias
  nor resolve its target, as in Clang.
  An alias names its target by the target's symbol, as both compilers
  resolve it: an assembler label replaces the C name (`int x __asm__ ("y")`
  is the target `"y"`, and `alias ("x")` names nothing), and an alias with a
  label of its own is emitted under that label. Of the entities that share a
  symbol (`int f (void) __asm__ ("g")` and `extern int g (void)`), the
  definition is the target, whichever is declared last.
  A thread-local alias of a thread-local object is a `thread_local` LLVM
  alias, as Clang emits it; an alias whose storage duration differs from its
  target's, which Clang accepts and emits as an alias of the wrong storage,
  is refused.
- `weak` gives definitions weak linkage and declarations `extern_weak`
  linkage, so an undefined weak function or non-thread-local object has a
  null address on every target: bundled Clang emits the same LLVM linkage for COFF, where LLD
  resolves it as a weak external (checked by linking with Clang-compiled
  units on x86_64-w64-windows-gnu and, under WSL, x86_64-unknown-linux-gnu).
  Internal or no linkage is an error. Thread-local objects keep their thread
  storage: a weak definition is a weak `thread_local` global and a weak
  declaration an `extern_weak` one, as in Clang. Natively the address of an
  undefined weak thread-local object on ELF is computed from the thread's TLS
  block with offset zero, with Clang as with bcc. The interpreter models
  that shared nonnull thread base, so different unresolved weak TLS names
  have equal addresses, while ordinary undefined weak symbols remain null.
  The unresolved TLS address has no initialized object storage; a data
  access reports the missing definition. COFF cannot link an unresolved
  weak TLS address: LLD rejects its section-relative relocation to an
  absolute symbol. The bcc inliner never inlines a weak
  definition; the interpreter resolves a weak declaration to its default
  host function when the host provides one, else to null.
- `section("name")`, `used`, `visibility("default"|"hidden"|"internal"|
  "protected")` and `aligned(N)` on functions are emitted on the symbol;
  `used` is `llvm.compiler.used` on ELF and `llvm.used` on COFF, as Clang
  emits it. `section` and `alias` on an automatic variable, a typedef, a
  member or a parameter are errors, as in Clang; `used` there warns.
- `noinline` and `noipa` keep the bcc inliner from expanding a function and
  mark it `noinline` for LLVM (bcc has no other interprocedural pass, so
  `noipa` means the same under the GCC identity; LLVM's own interprocedural
  passes do not see it). Under the Clang identity `noipa` is unknown and
  means nothing, as in Clang.
  `always_inline` asks the inliner to expand every direct call it can copy,
  regardless of size, and LLVM to as well; an `always_inline` GNU or C99
  inline body that supplies no external definition becomes a private copy
  that direct calls reach.
- A goto in a cleanup variable's own initializer (a statement expression)
  may jump to a label in the variable's scope, as Clang allows; the cleanup
  then runs when the scope ends.
  Visibility on an entity with internal linkage is accepted silently and has
  no effect, as in Clang.

Under Clang's identity, GCC's own attributes, which Clang knows for no
target (`noipa`, `access`, `copy`, `designated_init`, `noclone`,
`optimize`, `simd`, `strict_flex_array`, `target_version` and the others
`catalog/spellings.rs` lacks), are unknown, as in Clang: they get Clang's
unknown-attribute warning and mean nothing, whatever their row below says,
except `no_callee_saved_registers` in the spellings GCC applies, which a
correct call needs and which stays refused by name when code is generated. The rows give the GCC
identity's status for those names.

| Status | Attributes |
| --- | --- |
| Implemented (entity) | `noinline`, `noipa` (GCC's identity), `always_inline`, diagnostic `nonnull`, `alias`, `cleanup`, `constructor`, `destructor`, `section` (and MSVC `allocate`), `used`, `visibility`, `weak`, `aligned` on functions, `selectany`, `returns_twice` (the same retained fact the external-symbol catalog gives `setjmp`, `_setjmp`, `__sigsetjmp`, `vfork` and their MinGW-w64 spellings; the native back end refuses calls to such functions) |
| Implemented (call diagnostics) | GNU `error("message")`, `warning("message")`, including `gnu::` spelling; emitted direct calls after bcc and LLVM IR optimization, with `-Wattribute-warning` control |
| Implemented (call contracts) | `overloadable`, `pass_object_size`, `pass_dynamic_object_size`, `diagnose_if`, `enable_if`, `unavailable` on an overload; unsupported predicate shapes diagnose and unmodeled object-size origins remain unknown |
| Implemented (use diagnostics) | `deprecated` (`-Wdeprecated-declarations`) and `unavailable` (an error) at each use of a function, object, parameter, typedef, tag, member or enumerator, in every spelling the mode knows; `nodiscard` and `warn_unused_result` (`-Wunused-result`, and Clang's `-Wunused-value` for a type) at a discarded call; see `semantic-analysis.md`, "Deprecated, unavailable and discarded declarations". GCC's `warn_unused_result` warning, which GCC's middle end gives when it compiles, is not modeled |
| Implemented (object sizes) | `strict_flex_array (N)` on a member (GCC's identity): its `-fstrict-flex-arrays` level for `__builtin_object_size` and `__builtin_dynamic_object_size` under GCC's rules (`middle-end.md`, "Subobjects under GCC's rules"); `alloc_size` on a function, a pointer or member that points to one, or a typedef of either: the size of the object a call returns, in every mode (`middle-end.md`, "Object sizes") |
| Implemented (representation) | `aligned`, `packed`, scalar `mode` and `mode` on an enumeration definition, `vector_size`, `transparent_union`; `gnu_inline`; `ms_struct` and `gcc_struct`, which give the record Microsoft's or System V's bit-field layout whatever the target's (`-mms-bitfields` and `-mno-ms-bitfields` give it to every record that names neither, as in GCC 14 and Clang 23), with each identity's rules where GCC and Clang differ (union bit-field alignment, zero-width fields in packed records, an attribute on an earlier declaration); under Clang's rules a `gcc_struct` record on an MSVC target is an error, as in Clang 23, but at its definition rather than where its layout is first needed |
| Calling conventions | bcc implements only the target's own convention. Whether a compiler applies a convention is measured from the code it emits, not from its warnings (`catalog/conventions.rs`, generated by `scripts/calling_convention_effects.py` from Clang 23's code for every bcc target and GCC 14's for x86-64 Linux, on probe functions with aggregate, complex, `__int128`, `long double` and vector parameters and results, and checked in CI; `tests/integration/calling_conventions.rs` checks bcc against it). The table is kept per spelling, `__attribute__`, `[[gnu::]]` and `[[clang::]]`, since the compilers differ by spelling: Clang applies `vectorcall`, `swiftcall` and `device_kernel` written `[[clang::]]` but knows no `[[gnu::]]` form of them, and neither compiler applies `[[clang::ms_abi]]` or `[[clang::no_callee_saved_registers]]`. A convention the identity's compiler applies on the target is refused by name ("not yet supported by lowering: calling conventions"): under Clang's identity on x86-64, `vectorcall`, `regcall`, `preserve_*`, `swift*`, `intel_ocl_bicc`, `device_kernel` (which Clang warns it does not support and still applies), `ms_abi` outside Windows and `sysv_abi` on Windows; on WebAssembly `swiftcall`; under GCC's on x86-64 Linux, `ms_abi` and `no_callee_saved_registers`. `no_callee_saved_registers` in the spellings GCC applies, which Clang knows on no target, is refused under Clang's identity as well, after Clang's unknown-attribute warning: Clang's own build of a call to such a function keeps values in registers the callee does not preserve. Every other convention compiles to exactly the program without it. Under Clang's identity a convention Clang knows but warns the target does not support gets that warning, "'name' calling convention is not supported for this target" (`-Wignored-attributes`), as Clang gives it: on x86-64, `pascal`, `pcs`, `m68k_rtd`, `device_kernel`, `aarch64_*` and `riscv_*`, and outside Windows `stdcall`, `fastcall` and `thiscall`; on WebAssembly every convention but the C one, `cdecl` and `swiftcall`, where `swiftasynccall` and `regparm` are Clang's errors. Under GCC's identity one GCC 14 does not know there (`pcs`, `aarch64_*`, `riscv_*`, `device_kernel` on x86-64) is GCC's unknown attribute ("attribute directive ignored", `-Wattributes`), and GCC's identity warns of `stdcall`, `fastcall` and `thiscall` outside Windows and of `pascal`. `device_kernel` on anything but a function is Clang's error, and in a type name (a cast, `sizeof`, `typeof`, a compound literal), which declares nothing, it is Clang's warning "'device_kernel' attribute ignored when parsing type" (`-Wignored-attributes`) and the type stays plain; `[[clang::device_kernel]]` there is Clang's "cannot be applied to types" error. Every other convention means in a type name what it means on a declaration, as in Clang 23 and GCC 14, measured over the 24 conventions in three spellings, in a cast, `sizeof`, a compound literal, `_Generic` and `typeof`, on every target; a unit that writes a convention its compiler applies is refused even where it only names the type (`sizeof`), where Clang compiles it. A convention the compiler keeps in the type on the target is part of bcc's function type (`FunctionAbi`; which ones, per spelling, target and compiler, is measured from `_Generic` by `scripts/convention_types.py`, whose 40,728 cases `tests/integration/convention_types.rs` checks): compatibility and composite types (C99 §6.2.7, §6.7.5.3p15), assignment, arguments, `?:`, equality, `_Generic`, `__builtin_types_compatible_p`, `typeof` and `musttail` tell the conventions apart with each compiler's verdicts and diagnostics; Clang's redeclaration merges a convention a later declaration leaves out and refuses another ("function declared 'regcall' here was previously declared 'vectorcall'"), where GCC's types conflict; Clang's `-Wcast-calling-convention` warns of a plain function cast to another convention, and its variadic and no-prototype errors are given. Clang's `regparm(0)` to `regparm(6)` are distinct types, and a count outside that range or a missing one is Clang's error (GCC warns of one above 6); Clang's `no_caller_saved_registers` is part of the function type too, with its own redeclaration error. Where a convention lands is decided in one place (`Analyzer::convention_landing` in `semantic_analysis/conventions.rs`) and measured by `scripts/convention_landing.py`, which probes both compilers with `__builtin_types_compatible_p` witnesses for every place a declaration takes a convention (before the declaration, before and after the type specifier, inside parentheses before a `*`, after the `*` of each pointer level, before and after the declared name, after a parameter list, after the whole declarator), in each spelling, over each kind of specifier (`int`, a typedef name of `int`, of a function, of a pointer to a function and of one with a convention of its own, a structure, `typeof`) and each shape of declarator; its 9,158 cases (`tests/fixtures/semantic/convention-landing.list`, checked by `tests/integration/convention_landing.rs`) all land where the compiler lands them (2026-12-28). A convention among the specifiers lands on the declared function, else on the function its pointers and arrays lead to (Clang) or one pointer leads to (GCC, which otherwise ignores it). One inside a declarator lands on the function the type so far leads to (Clang through its pointers and arrays, GCC as the type or one pointer to it); otherwise Clang moves a GNU attribute or keyword to the nearest function declarator nearer the name (`int *__vectorcall f(int)` and `int *__attribute__((ms_abi)) f(int)` are `f`'s), and GCC passes one directly before a function declarator on to the declaration, which it checks as its own; a standard list after a `*` is that pointer's alone, and else each compiler says it applies only to function types, at the attribute (Clang, naming the type as written, `'p2 *' (aka 'int ***')`) or at the declaration (GCC). Under GCC every list after the name is the declaration's. A convention Clang does not keep in the type (one it ignores on the target, or the target's default) gives the function the default convention, replacing one a typedef gave it, and Clang refuses an unsupported convention on WebAssembly (`swiftasynccall`) only where it lands on a function type; Clang gives `device_kernel` only to a function the declarator writes, never one a typedef name or `typeof` gives. Neither compiler takes a GNU attribute list after the name or a suffix inside parentheses ("expected ')'"), and Clang ends a declaration at `__pascal` or `__regcall` straight after a structure or union body ("expected ';' after struct"). A standard list after a type specifier is that specifier's type's (C23 §6.7.1p9: `int [[clang::preserve_all]] f(int)` leaves `f` plain, a function typedef's takes it); a convention keyword after a declarator's name is Clang's syntax error; under GCC's identity a definition with an identifier list takes an earlier declaration's convention it does not write; a declarator with no function type for it, among the specifiers or after its name, gets each compiler's "only applies to function types" warning. `__pascal` and `__regcall` are convention keywords beside `__cdecl`, `__stdcall`, `__fastcall`, `__thiscall` and `__vectorcall` (with Microsoft's extensions or on the MSVC target), and on MinGW the double-underscore convention macros (`__cdecl` as `__attribute__((__cdecl__))`) are then left undefined, as Clang leaves them; the single-underscore ones (`_cdecl`) stay macros, where Clang has keywords. Diagnostics print each compiler's form (Clang's `int (int) __attribute__((vectorcall))` and `__attribute__((preserve_most)) int (int)`, GCC's `int (__attribute__((ms_abi)) *)(int)` and `int(int) [[gnu::ms_abi]]`). Code generation is unchanged: a convention bcc does not implement is still refused by name, which `tests/integration/convention_codegen.rs` pins for every convention, spelling, target and identity, in IR and both back ends' assembly, with each compiled cell byte-identical to the program without the convention; a convention keyword is refused where Clang's code applies it (`__regcall` and `__vectorcall` on x86-64, not on WebAssembly) |
| Implemented (x86 code features) | `target("...")` on functions: features (`avx2`, `no-avx`, ...), `arch=` and `tune=`, below |
| Machine entries (Linux targets; refused by lowering on the others) | `interrupt` (handlers, below), `no_caller_saved_registers`, and under GCC's identity `naked` |
| Implemented (GNU indirect functions, glibc targets) | `ifunc("resolver")` on a function declaration: the LLVM back end emits an LLVM `ifunc`; the native back end writes the symbol as its resolver with the type `@gnu_indirect_function` (`STT_GNU_IFUNC`) in the listing and the direct ELF encoder, keeps every reference to it a relocation against that symbol and reaches it through the GOT and PLT in `-fpic`/`-fPIC` code, for executables and shared libraries; the interpreter runs each resolver once before the constructors and binds the function to its result as GNU ld links an executable: a pointer to the function in initialized data takes the chosen function's address, while code that takes its address gets one of the function's own, and a null result traps only when the function is called. An alias of an indirect function, directly or through other aliases, weak or not, is another indirect function on the same resolver, as GCC and Clang emit it. An `ifunc` whose resolver is itself an indirect function is an error under Clang's identity (`ifunc must point to a defined function`); under GCC's that function is the resolver, so its type must return a pointer. Known differences: the interpreter runs a resolver once per indirect function, where an executable GNU ld links runs it once per data relocation too (`int (*p)(void) = f, (*q)(void) = f;` calls it three times there); and an alias `g` of an indirect function `f` is a symbol of its own, so `f == g` is 0 in the interpreter and native code, as with Clang, where GCC (and bcc's LLVM arm) give 1. The native back end refuses it by name on COFF and the WebAssembly back end on wasm, where the attribute is unknown anyway |
| Refused by lowering (dropping would change behavior) | `weakref`, `naked` under Clang's identity, `cpu_dispatch`, `cpu_specific`, `address_space`, Swift ABI parameter attributes, `internal_linkage` |
| Ignored with each compiler's warning | `target_version`, which GCC implements on AArch64 and RISC-V only: GCC's identity warns "'target_version' attribute is not supported on this machine" (`-Wattributes`) after GCC's checks of its one argument (another number of them, or an undeclared identifier, is GCC's error); Clang's identity gives Clang's unknown-attribute warning, and Clang's error for a GNU spelling whose argument is no string literal |
| Implemented (function multiversioning, x86-64 Linux with glibc) | `target_clones("avx2", "sse4.2", "default")`, and under Clang's identity `target` on several declarations of one function, each a version with its own body (`target("default")`, `target("avx2")`, `target("arch=skylake")`): see [Function multiversioning](#function-multiversioning-2026-12-18) |
| Dropped with a warning | `common` (bcc emits ordinary definitions), `weak_import` (still weak where the dead-code model folds) |
| Implemented (GCC's identity) | `copy`, below |
| Supported | `dllimport` and `dllexport`: Clang's diagnostics, `__imp_name` references, export directives, and inline-body retention with COMDAT linkage |
| Accepted, nothing to honor | hints, diagnostics and optimization promises: `access` (no diagnostics, and object sizes do not read it: its size bounds the access, not the object), `alloc_align`, `artificial`, `assume`, `assume_aligned`, `cold`, `const`, `counted_by`, `designated_init`, `fallthrough`, `flag_enum`, `flatten`, `format`, `format_arg`, `hot`, `leaf`, `malloc`, `maybe_unused`, `may_alias` (no type-based alias analysis), `no_*` instrumentation and sanitizer controls (`no_sanitize` and its spellings keep a function out of the sanitizers bcc has), `noclone`, `nocommon`, `nonstring` (it silences `-Wunterminated-string-initialization`), `noreturn` (its only effect is on which code counts as emitted; see `semantic-analysis.md`), `nothrow`, `optimize` (options that change only speed or size; GCC's ignored options get its warning, protection bcc gives per function is honored, and the others are ignored with a warning or refused under GCC's identity, see [target pragmas](#target-pragmas-2026-12-18)), `pure`, `retain`, `returns_nonnull` (which `-fsanitize=returns-nonnull-attribute` checks), `sentinel`, `simd`, `tls_model` (accepted and not applied; see `copy` above), `unused`, the thread-safety capability attributes, and the C23 standard attributes; see the catalog for the full list |
| Implemented (statement) | `musttail` (`__attribute__((musttail))`, `[[clang::musttail]]`) on a `return` of a call, under Clang's identity: Clang's checks (a `return` whose value is a call, a callee with a prototype, neither function variadic, the same result and parameter types up to qualifiers at every pointer level); the call is marked `musttail` in the IR, its structure or complex result goes straight to the caller's own result object, a variable length array's storage goes with the frame, and a `cleanup` it would skip is refused as Clang refuses it. Every back end makes it a sibling call or refuses it by name; never an ordinary call (`middle-end.md`, "Sibling calls"). On a WebAssembly target Clang 23 knows the attribute only with `-mtail-call` (the tail-call proposal), and so does bcc (2026-12-19): with it the call is a `return_call` or `return_call_indirect` (refused by name when an argument or the result travels through either frame's memory, as LLVM refuses such a WebAssembly tail call) and `__has_attribute (musttail)` is 1; without it `musttail` is an unknown attribute, ignored with a warning, `__has_attribute` answers 0 and the call is an ordinary one, where bcc refused the call before. Not checked: `not_tail_called` and calling-convention mismatches. GCC 14 has no `musttail` (GCC 15 added it): `__has_attribute (musttail)` is 0, `[[gnu::musttail]]` and `[[clang::musttail]]` are ignored with a warning and `__attribute__((musttail)) return` is a syntax error, so under GCC's identity no spelling requires a tail call and the call is an ordinary one (which `-foptimize-sibling-calls` may still make a sibling call). Under GCC's identity bcc gives GCC's error for a `return` after a GNU attribute list that opens a block item ("expected identifier or '(' before 'return'"), `musttail` or any other, as GCC 14 parses those attributes as a declaration's; GCC 14 knows no attribute in the `clang::` namespace either, so under GCC's identity bcc takes both standard spellings of `musttail`, and every `clang::` attribute, as unknown, and warns as GCC 14 does: in GCC's format, on a statement by the attribute's name alone, as GCC words every attribute it leaves on one (`'musttail' attribute ignored [-Wattributes]`, `c_warn_unused_attributes`), and on a declaration with its scope (`'clang::musttail' scoped attribute directive ignored`). Clang's identity keeps its words and groups in every format |

| GCC identity only | `scalar_storage_order` on a structure or union definition, with `#pragma scalar_storage_order` and `-fsso-struct`: implemented ("Scalar storage order" below); a typedef that changes a record's order is refused; ignored with a warning elsewhere; unknown under the other identities |
| GCC identity only | `hardbool`, `hardbool (false)`, `hardbool (false, true)` on an integer type: implemented as GCC 14 has it ("GCC hardbool types" below); `++`, `--`, compound assignment, subscripts and atomic builtins of such an object, and such a parameter of an old-style definition, are refused; unknown under the other identities |
| Unknown (warning, as in bundled Clang) | every other name, including GCC-only `noinit`, `symver` and `persistent`, MSVC `restrict`, `uuid`, `allocate` and `align` through MinGW's `__declspec` macro, a name in the other vendor scope, and target-specific names on other targets |

An x86 `interrupt` function is a handler the processor enters: its first
parameter points at the frame the processor pushed, and a second, in an exception
handler, is the error code pushed below that frame. Each compiler's checks of the
signature are its own, in its words: GCC takes any 64-bit integer as the second
parameter and reports each fault, Clang takes an unsigned one and stops at the
first, and neither allows a direct call. GCC also wants `-mgeneral-regs-only`
of a handler or `no_caller_saved_registers` function it compiles, since it saves
no SSE state ("sorry, unimplemented"), and refuses `interrupt` with `naked`;
Clang saves SSE registers and warns of calls under `-Wexcessive-regsave`. Carets
stand at the attribute, where GCC's stand at the declaration and Clang's at the
offending part of it. A variadic handler, which both compilers accept, is refused.
The LLVM back end marks a handler `x86_intrcc` with its frame `byval`, and the
native back end gives it its own prologue and epilogue (`docs/design/native-backend.md`);
both clear the direction flag, return with `iretq`, or `uiret` under `-muintr`,
and keep the handler's own frame out of the red zone. The red zone of the code it
interrupts is that code's to give up, by `-mno-red-zone`, which System V targets
still refuse. The interpreter and the WebAssembly back end refuse handlers and
naked functions by name.

An x86 `target("...")` attribute gives a function its own features, read over the
command line's: a comma list of features (`avx2`, `sse4.2`, `no-avx`), `arch=CPU`,
which gives the processor's features as defaults, and `tune=CPU`. The predefined
macros stay the command line's, as in both compilers. Which names each compiler takes
and what each feature and processor turns on in each are measured from GCC 14.2 and
Clang 23 (`scripts/measure_x86_target_attribute.py` writes
`src/target/x86_features/table.rs`); the parsing, faults and merging are in
`src/target/x86_features.rs` and `semantic_analysis/attributes/function_target.rs`.

- Clang takes one string literal, trims each part and its processor names, and
  ignores the whole attribute with its `-Wignored-attributes` warning (`unsupported
  'foo' in the 'target' attribute string; 'target' attribute ignored`, `unknown CPU`,
  `unknown tune CPU`, `duplicate 'arch='`, and `fpmath=` anywhere); not a function,
  more arguments or no string literal are errors. GCC takes one or more strings as one
  list, reads each part as written, and refuses an unknown part, processor, repeated
  `arch=`/`tune=`, bad `fpmath=`/`prefer-vector-width=` value or
  `no-general-regs-only` with its error; an empty string warns under `-Wattributes`,
  and an object or typedef gets bcc's ignored-attribute warning. GCC also takes
  `fpmath=`, `prefer-vector-width=`, `cld`, `ieee-fp`, `recip` and the other code
  options, which bcc accepts with nothing to do.
- In Clang `arch=` replaces the processor's defaults and keeps the explicit
  features; in GCC it also forgets every feature turned on or off before it, the
  command line's too, so `"avx2,arch=core2"` has no AVX2 there.
- Over an entity's declarations, Clang keeps a declaration's first `target`, which
  later declarations inherit; another text on a redeclaration declares a
  multiversioned function ([Function
  multiversioning](#function-multiversioning-2026-12-18)), as does Clang's
  `target("default")`, and an attribute after the definition is ignored with Clang's
  warning. GCC knows
  `target` multiversioning in C++ only and reads `target("default")` in C as no
  options, silently, as bcc does under its identity. GCC reads each `target` of a declaration in turn, and a
  later declaration's replace an earlier one's, even after the definition.
- A direct call of an `always_inline` function whose features the caller lacks, when
  either has a `target`, is an error in each compiler's words in emitted code, at every
  level: Clang's `always_inline function 'f' requires target feature 'avx2', but would
  be inlined into function 'g' ...` and GCC's `inlining failed in call to
  'always_inline' 'f': target specific option mismatch`. The intrinsics of bcc's SSE3
  through SSE4.2, CRC32, AVX, AVX2, AES and POPCNT headers, whose functions carry
  `target`, are refused so outside a function with their feature, as both compilers
  refuse them, unless the command line lends the feature ([x86 intrinsic
  headers](#x86-intrinsic-headers-2026-10-30)). Clang names the first
  feature the callee's attribute names; for one only its `arch=` brings, Clang's
  choice follows its hash table, and bcc names the first missing in name order. GCC
  also refuses such a call in a `static` function nothing emits, which bcc does not
  check.
- A call of an `__builtin_ia32_*` builtin that needs a feature the caller lacks is
  Clang's `'__builtin_ia32_pavgb256' needs target feature avx2` (measured for each
  builtin bcc knows) or, under GCC's identity, `needs isa option -mavx2`. GCC declares
  such builtins only where something enables their feature. Lowering has no x86
  instructions, so a call the features allow is still refused as an unsupported
  builtin.
- A `target` that turns off x87, MMX, FXSR, SSE or SSE2, or asks for
  `general-regs-only`, is refused when the function is emitted, as is a `static`
  function whose attribute turns AVX off under the command line's AVX while it passes
  a vector of 32 bytes or more by value, or AVX512F off while something other than
  this unit's calls reaches it and it passes one of 64; an external one keeps the
  refusal of `docs/design/driver-modes.md`. GCC's `no-evex512` is refused too
  ([AVX-512](#avx-512-2026-12-19)).
- `target_clones` makes versions of a function ([Function
  multiversioning](#function-multiversioning-2026-12-18)). `#pragma GCC target` and
  `#pragma clang attribute` give the functions of their regions a `target` ([target
  pragmas](#target-pragmas-2026-12-18)); a region around a `target_clones` function
  is that function's `target`, which GCC's identity ignores `target_clones` for and
  Clang's refuses, as each compiler does.

A `naked` function has no prologue or epilogue, and falls off its end into a
trap, as GCC's does. GCC documents only basic `asm` in one; a C body also compiles,
keeping what it needs below the entry stack pointer, and a read of a local register
variable in `%rsp` gives the entry value. Assigning to such a variable is refused.

GNU `error` and `warning` require one unevaluated string argument and apply
only to functions. The first declaration supplies the contract; unannotated
redeclarations inherit it, conflicting kinds are errors, and a changed message
warns while retaining the first. Native code generation and interpretation
diagnose evaluated identifier calls (including parenthesized identifiers) that
remain after the selected bcc passes and, for LLVM object/executable output,
the actual LLVM IR pass pipeline. Diagnostics are reported before object
emission. Address references, pointer calls, unevaluated
operands, unreachable blocks and discarded internal bodies do not diagnose.
Syntax/semantic-only and IR-only output modes defer these code-generation
checks. `warning` is controlled by `-Wattribute-warning`, including per-group
error promotion; `error` remains an error. These contracts are distinct from
`diagnose_if`, which is checked during semantic analysis. LLVM source-marker
retention follows pinned Clang, including suppression when LLVM merges distinct
call sites and discards their source markers.

`__declspec` modifiers use the names Clang supports there: `align(N)` is
Clang's `aligned` attribute (it sets an object's or typedef's alignment, also
below the natural one and replacing the alignment a typedef carries, raises a
record's and cannot lower a member's; after a record body, directly or behind
other specifiers as in `} const __declspec(align(1)) name`, every
`__declspec` is a declaration specifier, so it describes the declared object
and not the record), `allocate` is `section` (also on function-local statics),
`selectany` makes an external data definition `weak_odr` in a comdat of its
own name, as Clang emits it, so units that each define it link to one object
(on a function or data without external linkage it is Clang's error; the
native back end emits it in a COMDAT section; a `selectany` declaration without an initializer,
`extern` included, defines its object zero-initialized, as Clang does, so a
later initialized declaration is a redefinition and the type must be
complete), `thread` is thread storage
duration (also in the GNU spelling MinGW's `__declspec` macro produces; see
the thread-local storage notes), `naked` is refused, `noinline` is the GNU
attribute, and `dllimport` and `dllexport` are accepted on Windows and
warn as ignored on other targets. Their applicability and redeclaration
rules follow Clang's: a redeclaration adding one warns, or is an error after
an evaluated use (a constant `sizeof` operand is no use), and one dropping
`dllimport` drops it. Code generation exports what the declarations end
exporting (an `/EXPORT` or `-export` linker directive) and imports, through
`__imp_name`, what the unit's last evaluated reference in emitted code named
imported, or, when no emitted code references it, what any evaluated reference
in a body lowering emits named imported: lowering still emits some code Clang
skips, such as the code after a call that does not return, and a reference
there links only through the import it was written with. `dllexport` also retains MSVC inline
bodies as described above.
`noreturn` ends the code Clang emits after a call in an expression statement,
which decides that last reference (`semantic-analysis.md`); `nothrow`,
`deprecated`, `restrict`, `noalias`, `novtable`, `uuid` and similar
declaration annotations are accepted. Space-separated modifiers, as in
`__declspec(selectany allocate("s"))`, are one list. Other names, such as the
GNU `__declspec(weak)`, warn as Clang's unsupported `__declspec` attributes.

## GCC's order for `noreturn` (2026-12-28)

Under GCC's identity a function's `noreturn` and the attributes it excludes
apply as GCC 14 applies them (`emission/noreturn/gcc_order.rs`) wherever
every part of the function's declarations lies in the world GCC was measured
in; everywhere else bcc keeps its own rule and gives no conflict warning of
this kind. The Clang and other identities are unchanged.

GCC applies a declaration's attributes one at a time and ignores one that
conflicts with one already applied to the declaration or to the function's
earlier file-scope declarations, with GCC's "ignoring
attribute 'X' because it conflicts with attribute 'Y'" (`-Wattributes`) at
the first token of the line of the token after the declarator, and a
"previous declaration here" note at the latest earlier declaration's name
(at the latest one in a system header once a system header declared the
function: GCC keeps that declaration's place for the merged one), under the
`#pragma GCC diagnostic` state in force there; after a conflict made an
error (`-Werror=attributes`), GCC goes on checking the later declarations.
The line is the physical one the tokens came from, under the file and line
a `#line` or line marker presumes, as in preprocessed input. On such a
renamed line GCC counts columns from the file its presumed name finds on
disk, so a declaration with a tab or a character outside ASCII before its
name or its warning there stays outside, as does one after a line marker GCC
ignores for its nesting (a flag-2 marker returning to a file no flag-1
marker entered from, as bcc's `-E` of standard input writes), until the
next line marker. The warning
names `-Wattributes`, whose severity holds against global `-Werror` in any
order (`-Werror -Wno-error=attributes` warns, as in GCC; the `severity.`
cases measure every ordered choice of up to three of `-Werror`,
`-Wno-error=attributes`, `-Werror=attributes`, `-Wno-attributes`,
`-Wattributes`, `-w` and `-Wno-error`, and the diagnostic pragmas under up
to two).
`noreturn` excludes and is excluded by `const`, `pure`, `returns_twice`,
`malloc`, `alloc_size`, `alloc_align` and `warn_unused_result`; `const` and
`pure` exclude each other and the three allocation attributes. An attribute
GCC's handler rejects is not applied and excludes nothing (`malloc`,
`alloc_size`, `alloc_align` on a function not returning a pointer,
`warn_unused_result` on one returning `void`). The order is GCC's, not the
source's: the list after the `*` nearest the function declarator, whose
attributes GCC passes to the function but for those that stay on the pointer
(`cold`, `hot`, `unused`; a list after another `*` applies to that pointer
type and to nothing here); then GNU lists after the declarator; then the
declaration specifiers' lists, where a run of lists with no other token
between them is one group, later groups first and each in order, a leading
standard list being a group of its own. A leading standard `[[noreturn]]` is
never ignored but excludes what comes after it; `_Noreturn` is no attribute.
GCC checks a new attribute against the declaration's own attributes, and
against its type's (`warn_unused_result`, `alloc_size`, `alloc_align`) only
while it has no attribute of its own, so `__attribute__((cold,
warn_unused_result, noreturn))` does not return; against an earlier
declaration with none of its own, it reports a conflict with its type's
attributes twice. An incoming type attribute that conflicts with an earlier
declaration meets the declaration's own attributes too only while both
declarations' types carry the same attributes (the `matrix.` cases).
Before the written attributes, GCC gives a declaration some of its own:
the `optimize` or `target` attribute of a `#pragma GCC optimize` or
`target` in force, and the attributes `noipa` (`noinline`, `noclone`,
`no_icf`) and `naked` (`noipa`) imply. Once it has them, its type's
attributes no longer conflict with a later `noreturn`. `const` and `pure`
that GCC ignores no longer make bcc treat the call as free of side effects.

The measured world, which bcc checks declaration by declaration:

- the unit has no `#pragma GCC optimize`, `target`, `push_options`,
  `pop_options` or `reset_options` (GCC gives the functions declared while
  one is in force its attribute first). Probed against GCC 14.2, the other
  pragmas (`visibility`, `redefine_extname`, `pack`,
  `scalar_storage_order`, `GCC diagnostic`, `message`, `poison`,
  `system_header`, the `STDC` ones) change nothing here, nor do the options
  `-finstrument-functions`, `-fvisibility`, `-fno-builtin`, `-O0` to `-O3`
  and `-Os`, `-ffunction-sections`, `-fno-inline`, `-fstack-protector-all`,
  `-pg`, `-fcf-protection`, `-fexceptions`, `-fPIC` and `-fcommon` beyond
  the builtins some of them declare (below). The `-fsanitize=` kinds declare
  the sanitizers' entry points as builtins, which the builtin table holds.
  bcc refuses `-fopenmp`, `-fopenmp-simd`, `-fopenacc`,
  `-fpatchable-function-entry` and `-mgeneral-regs-only`; GCC ignores the
  `omp` and `acc` pragmas without the first three, but with them
  `#pragma omp declare target` and `#pragma acc routine` change the result,
  so a test fails if bcc accepts those options, pointing here: a unit with
  such a pragma must then stay outside;
  and `#pragma weak` names no declaration of the function (the pragma gives
  it an attribute `weak` of its own, which changes which of an earlier
  declaration's type attributes GCC checks);
- no attribute named `copy` is parsed in the unit (`copy` or `__copy__`, in
  any syntax or with any prefix, after preprocessing: GCC's `copy` applies the
  source's attributes in an order of its own, which the table does not
  measure, so in such a unit, `copy` included, bcc behaves exactly as
  before). The word in an unused macro, a comment or a string does not
  count: glibc's `<sys/cdefs.h>` defines `__attribute_copy__` with
  `__copy__`, and none of the 213 headers under `/usr/include` (with and
  without `_GNU_SOURCE`) expands it, so units that include them stay inside.
  Nor do a standard attribute's arguments hold braces, which the parser keeps
  as balanced tokens without parsing what they hold, and the unit had no
  error before analysis;
- the storage class is none or `extern`, without `inline`, the type
  specifier is one of the basic types the `result.` cases measure (not a
  typedef name, `__typeof__`, `_Complex`, structure, union or
  enumeration), and the only qualifier, among the specifiers or after a
  `*`, is `const`;
- the declarator is pointers, the name and a parameter list the `param.`
  cases measure: basic types, `const`, `volatile` or `_Atomic`, and
  pointers to them, `const` or `restrict`, without attributes, and `...`,
  `(...)`, `()` and `(void)`; no parentheses, arrays, standard lists after
  the name or the parameters, or assembler label;
- GNU lists among the specifiers, after a `*` and after the declarator, and a
  leading standard list, each attribute in a spelling the table measures:
  GNU `x` or `__x__`, `[[gnu::x]]`, and `[[noreturn]]` (not
  `[[_Noreturn]]`, `[[__noreturn__]]` or `[[__gnu__::x]]`);
- the attributes are the tracked ones (`alloc_size` and `alloc_align` naming
  one integer parameter), `[[noreturn]]`, and after the declarator or the
  result's `*` the attributes without arguments whose class the `class.` and
  `pass.` cases measure, those GCC keeps on the pointer or the function's
  type only on a function's only declaration, each also measured beside
  every type-kept attribute (`warn_unused_result`, `alloc_size`,
  `alloc_align`, `nonnull`, `unused`) and `noreturn`, in each place and
  order, on one and two declarations (`imply.` cases: the generator reads
  the model's lists, so a name added without its rows fails `--check`);
- the unit does not define the function (GCC learns from a body) and binds
  its name in no scope but file scope: no declaration of the function, nor
  an object, typedef, enumerator or parameter of that name, in a block, a
  statement expression, a nested function or a parameter list (GCC does not
  check a block-scope declaration against one in a sibling or closed scope
  once a file-scope one exists). The parser records every name a
  declaration binds outside file scope where it publishes the binding
  (`ScopeStack::publish_nested`, read through `DeclarationFacts`), which
  every such declaration passes wherever it stands in the grammar; the
  `outside.walk.` cases plant a declaration at each field of the syntax tree
  that can hold an expression, a type name or a statement, a list the
  generator reads from the syntax types, and GCC 14
  does not declare it as a builtin (a library function such as `malloc` or
  `strchr`, or a `__builtin_` name, carries attributes no declaration
  shows: `scripts/gcc_noreturn_order.py` generates the names from GCC into
  `emission/noreturn/gcc_builtins.rs`, taking the union of the names GCC
  declares under each option that adds builtins (the `-fsanitize=` kinds,
  `-fopenmp`, `-fopenacc`, profiling, coverage, `-fgnu-tm`,
  `-finstrument-functions` and the others in `BUILTIN_OPTIONS`), which stay
  outside whatever options a compilation uses); neither the function's name nor the token after its declarator
  comes from a macro expansion (GCC places its warning and its note through
  the expansion); no error was reported before the declaration's attributes are
  applied (in the unit so far, the declaration itself included: GCC stops
  checking a redeclaration it rejects), the conflicts this order made errors
  apart; and the declaration is the function's last
  in the unit: GCC gives every call the
  function's final attributes, a later declaration included, while bcc
  decides a call where it reads it, so an earlier declaration keeps bcc's
  rule for the calls before the last.

`scripts/gcc_noreturn_order.py` measures this against GCC 14 by the code
after a call (`int h(int n) { f(n); return 42; }` at `-O2`) and checks the
warnings against it: every pair of positions (two groups of specifiers
around `extern`, one after the type, a leading `[[gnu::]]` list,
`[[noreturn]]`, `_Noreturn`, after the result's `*` and after an inner
`*`, after the declarator, and an earlier, later or block-scope
declaration) for `noreturn` and each excluded attribute over a `void`, `int`
and pointer result; a sample of three attributes; which other attributes
GCC keeps as the declaration's own (`class.` cases) or passes on from the
result's `*` (`pass.` cases); `#pragma GCC diagnostic` around conflicting
declarations (`pragma.` cases, silence, warning or error as GCC's state
says); every basic result type (`result.` cases) and the reserved spellings
(`spelling.` cases); each parameter list the world admits (`param.`
cases); each admitted attribute beside each type-kept one (`imply.` cases);
line markers and `#line` (`marker.` cases);
which of two declarations' conflicts GCC reports for each incoming
attribute (`matrix.` cases); and shapes outside the world (`outside.` cases, `copy` from and onto
each shape, a block-scope declaration at every syntax position
(`outside.walk.`), and the reviewers' reproducers among them). `--write` and
`--check` take GCC 14's driver (`--gcc`), which must answer
`-print-prog-name=cc1`: the builtin names come from its `cc1`. CI checks the table
(`tests/fixtures/semantic/gcc-noreturn-order.list`) and the builtin names,
and `tests/integration/gcc_noreturn_order.rs` holds bcc to every row inside
the world (the code, the conflict warnings with their lines and columns, and
the notes) and, outside it, to silence and to bcc's own verdict as a build
of main gave it (`gcc-noreturn-order.outside`, `--main-verdicts`).

Open, with bcc's own rule unchanged: GCC ignores a standard `[[noreturn]]`
or `[[gnu::noreturn]]` in a type position (after a type specifier or the
parameter list: "'noreturn' attribute ignored", "does not apply to types")
where bcc applies it; GCC does not carry a declaration's `noreturn` through
a typedef or `__typeof__` of the function where bcc does, and a typedef's
or `__typeof__`'s `warn_unused_result` excludes a written `noreturn`;
`leaf` on a static function; invalid `alloc_size` or `alloc_align`
arguments; parenthesized declarators; macro-expanded names and declarators (GCC
reports a declaration inside a multi-line macro argument at the invocation's
line, and notes a macro-expanded earlier name at the macro's definition with
"in expansion of macro"); `volatile` or `_Atomic` after a parameter's `*`; `cold`, `hot` or
`unused` after the result's `*` (which stay on the pointer type), and the
attributes GCC keeps on the function's type rather than the declaration
(`nonnull`, for one), on a function with another declaration, where GCC
counts a later type attribute's conflicts differently;
GCC's builtins (a redeclaration of
`malloc` with `noreturn` after its `*`, which GCC ignores beside the
builtin's own `malloc`); `[[_Noreturn]]` and the other standard spellings,
which GCC gives `_Noreturn`'s meaning; block-scope declarations; `copy`,
whose order GCC applies its own way (it applies the source's attributes
most recently applied first, and an attribute it rejects there does not
count as the destination's own), to be measured separately; a declaration
of `longjmp` without attributes after a `jmp_buf` typedef, which bcc treats
as not returning (Clang's builtin) where GCC keeps the code after the call;
`enum`, typedef or attributed parameters (beside an `enum` parameter GCC
places its warning elsewhere); neutral attributes in a leading standard
list or among the specifiers; `noipa` and `naked` anywhere, and the
attributes with arguments, `optimize` and `target` among them (GCC gives a
declaration further attributes of its own for them); and GCC's other warnings in these positions
("attribute does not apply to types", "'const' attribute on function
returning 'void'"), and the effects of an excluded attribute other than
`noreturn`, `const` and `pure` (an excluded `warn_unused_result` still warns
at a call).

## Windows headers, intrinsics and macro rescanning (2026-10-16)

Checked against MinGW-w64 13.0.0 and Microsoft's published `win32metadata`
headers for `x86_64-w64-windows-gnu` (C99, cross-target; no Windows program
was run):

- A UTF-8 byte-order mark that begins a source file is skipped, as Clang and
  GCC do (Microsoft's `icu.h`); one elsewhere is a stray character.
- A forward reference to an enum tag, as in WinRT's `typedef enum E E;`
  before `enum E { ... }`, is accepted in every mode as GCC and Clang accept
  it, reported only under `-pedantic` as a GNU extension; the type is
  incomplete until its list.
- When a function-like macro call reads past the end of the replacement
  that supplied its name, that replacement's macro may expand again inside
  the call's replacement, as GCC and Clang choose (C11 §6.10.3.4p4 allows
  either); `TraceLoggingProvider.h` counts arguments that way.
- `__builtin_cpu_supports`, `__builtin_cpu_is` and `__builtin_cpu_init` read
  libgcc's or compiler-rt's `__cpu_model` and `__cpu_features2` on x86-64, with
  each compiler's names, bits and words for an unknown name
  (`target/cpu_model.rs`; `docs/design/driver-modes.md`). WebAssembly refuses them.
  The interpreter fills those objects, and answers CPUID (`<cpuid.h>`'s macros,
  MSVC's `__cpuid` and `__cpuidex`, and a program's own `asm("cpuid")` with its
  operands in EAX to EDX) and `xgetbv` of XCR0, from one modeled processor
  (`backend/interpreter/processor.rs`): baseline x86-64 through x86-64-v3 with
  AES, PCLMULQDQ, SHA and ADX and CLFLUSH (which it runs as nothing, having
  no cache), without RDRAND, RDSEED or AVX-512, and without FXSR and XSAVE,
  whose `fxsave` and `xsave` would write a register state the interpreter
  does not keep (OSXSAVE stays, so that `xgetbv` reports the AVX state): no
  real processor answers so, but every feature it reports runs there. Its
  vendor is `BccInterpret`, which `__builtin_cpu_is` names as no processor.
  `-march=native` reads the processor running bcc, for a cross target of
  the same architecture too, as Clang does.
- `__rdtsc` is Clang's x86 builtin in every x86 target and mode
  (`unsigned long long __rdtsc(void)`, `llvm.x86.rdtsc`); the interpreter
  gives an increasing counter and the native back end refuses it.
  `__builtin_ia32_rdtsc` is the same read under GCC's and Clang's spelling.
  `__builtin_ia32_pause`, `_lfence`, `_sfence` and `_mfence` each run their
  instruction, ordered against memory accesses, on both native-code back ends;
  the interpreter refuses them as inline assembly. None of these exists on a
  WebAssembly target, so `__has_builtin` is 0 there.
  `__debugbreak` is the Microsoft breakpoint with Microsoft extensions
  (`llvm.debugtrap`, `int3`); the interpreter ends the program as an
  undebugged breakpoint does.
  `__assume(e)` is Microsoft's promise that `e` holds, with Microsoft
  extensions (`void (bool)`, as in Clang): `__assume(0)` marks the point
  unreachable, for the return-flow warnings and in the IR, and another
  operand becomes an `assume` instruction, `llvm.assume` for LLVM's back
  end, which the optimizer drops first for the other back ends, and the
  native back end skips with what only its condition needs. An operand with
  side effects is never evaluated, as in `cl` and Clang; the Clang
  identities warn of it (`-Wassume`), `cl` does not. The Clang identities
  count side effects as Clang's `Expr::HasSideEffects` does: a call of a
  function declared `const` or `pure`, or of a builtin Clang's tables mark
  so (`src/builtins/clang_purity.rs`, a math function's only under
  `-fno-math-errno`, `-ffast-math` or clang-cl's `/fp:fast`, but `fma`'s
  also where the C library never sets `errno` from it: glibc, MinGW-w64's
  and the UCRT), has only its operands', `_Generic` and
  `__builtin_choose_expr` only their selected operand's, `sizeof` and
  `__builtin_offsetof` none, and `va_arg` one; such an operand is evaluated
  for `llvm.assume`, as Clang does, unless it runs an `asm` statement or a
  variable length array's size, or calls a builtin bcc knows but does not
  implement, which would stop the compilation where the promise can simply
  be dropped. `__assume(&x)` draws Clang's
  `-Wpointer-bool-conversion`.
  Clang's `__builtin_assume(e)` is `__assume` under another name, with the
  same `void (bool)` type, lowering and `-Wassume`, in every mode of the
  Clang identities (Clang and clang-cl, which `--zig-cc-mode`, `--icx-mode`
  and `--icx-cl-mode` claim too). Its `long __builtin_unpredictable(long)`
  gives its operand, has no side effects of its own (Clang marks it
  `const`), and, as in Clang, is no constant expression; Clang's
  `!unpredictable` metadata on a branch or switch that tests it has no place
  in the IR, so bcc emits none. GCC 14 has neither: `__has_builtin` is 0
  for both under the GCC, MSVC and TCC identities, and a call is refused
  there as a builtin bcc does not know (GCC 14 rejects it as an implicit
  declaration).
  `__annotation(L"...", ...)`, which `TraceLoggingProvider.h` writes, is
  Microsoft's debug-information annotation with Microsoft extensions: its
  arguments must be wide string literals and it does not execute (bcc emits
  no CodeView annotation).
  `__va_start(&ap, last)`, through which the MSVC `<vadefs.h>` defines
  `va_start` on x64, is Microsoft's `va_start` of the list its first
  operand points to, with Microsoft extensions (`void (char **, ...)`, as
  in Clang). A header's declaration of one of these Microsoft intrinsics
  with a compatible type keeps it the intrinsic, as Clang keeps a
  redeclared builtin; a declaration of another type is an error (Clang's
  `conflicting types for '__va_start'`), and so is a definition (Clang's
  `definition of builtin function`). Without Microsoft extensions the names
  are ordinary.

### Scalar storage order (2026-12-10)

GCC's `scalar_storage_order("big-endian" | "little-endian")` type attribute,
`#pragma scalar_storage_order big-endian|little-endian|default` and
`-fsso-struct=big-endian|little-endian|native` are implemented under the GCC
identity (GCC manual, "Common Type Attributes", "Scalar Storage Order
Pragmas" and "Options Controlling C Dialect"). Clang has none of them: its
identity keeps the unknown-attribute warning, ignores the pragma, and stores
every record in the target's order, as Clang does. bcc reads `-fsso-struct`
under every identity and applies it under GCC's only (Clang rejects the
option). The rules below were verified against GCC 13.3 on x86-64, compiled
at `-O0` and `-O2`, by raw byte dumps of objects.

- **Which records.** A structure or union definition takes the order of its
  last `scalar_storage_order` attribute, before the tag or after the closing
  brace; without one, the pragma in effect where the definition ends; without
  either, `-fsso-struct`. A nested record, named or anonymous, has its own
  order: the attribute does not reach it, the pragma and the option do.
- **Which members.** In a record whose order is not the target's, every
  integer, `_Bool`, enumeration, floating and complex member is stored with
  its bytes reversed, a complex one part by part, and so is each such element
  of an array member, however many dimensions. Pointers and vectors keep the
  target's order, and so does the byte a `char` is. Layout is unchanged:
  size, alignment and `__builtin_offsetof` are those of the native record.
  Reading `__real__` or `__imag__` of a volatile complex member reads both
  parts, real first, as GCC does; writing one writes only that part.
- **Bit-fields.** A bit-field keeps the bit offset the native layout gives
  it, counted from the other end: bits are numbered from the most
  significant bit of each byte, so a record's bit-fields read as one
  big-endian bit stream, across byte boundaries and in packed records.
- **Whole objects.** Assignment, initialization, argument passing, `va_arg`
  and return of a whole record copy its bytes. A record of one order is not
  compatible with one of another, which the two distinct tags already imply.
- **Addresses.** `&` of a scalar in reverse order, a `char` or `_Bool`
  included, is an error ("cannot take address of scalar with reverse storage
  order"); a pointer member is not such a scalar. GCC takes the address of
  a part of a reverse complex scalar (`&__real__ s.z`), and a read through
  that pointer reads it in the target's order; `&__real__ s.x` of a real
  scalar is the error. The address of an array in
  reverse order, by `&` or by array-to-pointer conversion, is the
  `-Wscalar-storage-order` warning "address of array with reverse scalar
  storage order requested": an element read through the resulting pointer to
  a scalar is read in the target's order. Subscripting the array in place
  (`s.a[i]`, `i[s.a]`, `s.m[i][j]`) is no conversion. An array of `char` or
  of records is not a reverse array.
- **Unions.** A union member that is a record, or an array of records, of
  another order than the union's is the warning "type punning toggles scalar
  storage order". Scalar members of a reverse union are each reversed.
- **Pointer conversions.** Converting, as by assignment, between a pointer
  to a reverse record or array and a pointer to anything else (`void *`
  included) is the warning "incompatible scalar storage order"; a cast, a
  null pointer constant (GCC 14, PR c/104822), an argument of a built-in
  function such as `memcpy`, and the result of an allocation call are silent.
- **Static initializers.** A constant is stored in the member's order, in
  the order of the innermost record holding it, through nested casts to
  unions too. An address constant cannot initialize a scalar of a reverse
  record, a pointer member included, nor the member of a reverse union a
  cast to it initializes: "initializer element is not constant". A string literal
  initializing a wider-than-`char` array member is stored in the target's
  order, as GCC stores it.
- **Not implemented by GCC.** Access to an x87 `long double` in reverse
  order ("sorry, unimplemented: reverse storage order for XFmode"; a static
  initializer still stores all sixteen bytes reversed) and any access to an
  `_Atomic` scalar in reverse order (it takes the scalar's address). bcc
  reports both as errors.

Where bcc differs from GCC:

- GCC makes the order part of a type: `typedef struct S
  __attribute__((scalar_storage_order("big-endian"))) T;` is a variant of
  `struct S` in the other order, and an array member's type carries the
  order, so `__typeof__ (s.a)` and `__auto_type p = &s.a;` declare objects
  that are read reversed. bcc carries the order on expressions, not types
  (`semantic-analysis.md`, "GCC scalar storage order"): it refuses such a
  typedef, `__typeof__` of a reverse array or of a pointer to one, and
  `__auto_type` from a pointer to one. `(*&s.a)[i]`, `(*s.m)[j]`,
  `(*(s.m + i))[j]` and `(c ? s.m : s.m)[i][j]` are read reversed as in
  GCC; a conditional whose arms point to arrays of the two orders is
  refused.
- GCC's type of a pointer to an element of a reverse array has no order:
  GCC reads through it in reverse order only where it folds the access
  back to the element, so `*(s.a + 1)`, `(s.a + 1)[0]`, `*s.a` and
  `**&s.m[1]` are reversed, `**(s.m + 1)` is not, and a declared pointer
  never is. Whether it folds an offset that is not an integer constant
  (`*(s.a + i - i)` folds, `*(s.a + i)` does not, and a `const` variable
  folds at `-O2` only), a cast (only to the element's very type, typedef
  name included), a conditional, or a comma or statement expression
  depends on GCC's folder, so bcc refuses a read or write through such a
  pointer: "the scalar storage order of an access through this pointer is
  not supported". `&*(s.a + 1)` gives back an unfolded pointer, so an
  access through it is refused too.
- GCC stores a vector member in the target's order at run time and its
  static initializer element by element in the record's order; bcc stores
  both in the target's order. GCC 13.3 emits zero for a static `_Float16`
  member's initializer in a reverse record; bcc stores the value, reversed.
- bcc reports the atomic and x87 accesses wherever a member access
  designates such a scalar, a `sizeof` operand included, where GCC reports
  only an evaluated access.
- The warning for a pointer conversion is one sentence for every site, and
  is not given for the result of any call, where GCC exempts only functions
  with the `malloc` attribute.
- A `_BitInt` of more than 128 bits, a bit-field under
  `-fstrict-volatile-bitfields`, and a packed bit-field that touches
  seventeen bytes are refused by lowering in a reverse record.

### GCC hardbool types (2026-12-12)

GCC 14's `hardbool` type attribute (GCC manual, "Common Type Attributes") is
implemented under the GCC identity, in every language mode; the other
identities keep the unknown-attribute warning, as Clang has no such
attribute. The rules below were verified against GCC 14.2's `cc1`, by running
the programs it compiles (assembled and linked by the host GCC) at `-O0` and
`-O2` and by reading its assembly; `tests/fixtures/programs/hardbool.c`
holds most of them.

- **The type.** On an integer type (`char`, the signed and unsigned
  standard types and `__int128`, qualified or `_Atomic`), through a typedef
  or directly, the attribute makes a distinct type of that size, alignment
  and signedness, compatible with the integer type but not with another
  hardbool type, whose `false` and `true` are stored as the given patterns:
  by default `0`, and the bitwise negation of the false pattern in the
  integer type. Wherever a declaration writes it (among the specifiers,
  after the declarator, on a member or a parameter, or in a type name), it
  applies to the type the declaration declares, so on a pointer, array or
  function declarator it is an error. `_Bool`, an enumeration, a hardbool
  type, `_BitInt`, floating, complex and record types are errors too ("only
  supported on integral types"), as are more than two arguments and two
  patterns that are one in the integer type; on a structure, union or
  enumeration specifier (before the tag or after the body) too. An argument
  is any integer constant expression, of any width, `_BitInt` included; its
  low bits give the pattern. Converted to a signed type, it warns
  (`-Wattributes`, "overflows in conversion ... changes value") when the
  pattern converted back to the argument's type differs from it, printed in
  hexadecimal beyond 64 bits as GCC prints it; to an unsigned type it wraps
  silently. A hardbool type is no GNU vector element.
- **Values.** Every use of a hardbool operand's value, wherever C reads a
  value (an operator's operand, the first operand of GNU `?:`, read once, an
  initializer, an argument, a returned value, a condition, a `switch`, a
  variable length array's bound, a member of a structure value, a discarded
  expression, a call's result),
  compares the stored pattern with the two and traps on any other, as GCC's
  `__builtin_trap` does; otherwise the value is a `_Bool`. So `+b` and
  `b + 0` are `int`, `(c, b)` and `__auto_type x = b` are `_Bool`, `c ? b :
  b` is `int`, `switch (b)` warns as for a `_Bool` condition, and a variadic
  argument passes `int` 0 or 1. `sizeof`, `__typeof__`, `_Generic` and
  `__builtin_classify_type` (GCC's enumeration class, 1) see the hardbool
  type itself, unevaluated. An `asm` input takes the value; a `+` operand
  takes the stored pattern unchecked, and an output stores raw.
- **Conversions to it.** An arithmetic value converts to a hardbool type as
  to `_Bool`, and its truth selects the pattern: by assignment,
  initialization, argument passing, return and cast. A pointer converts only
  by a cast; as by assignment it is an error ("incompatible types when
  assigning to type ... from type ..."), as an aggregate is.
- **Constants.** A cast to a hardbool type folds to its truth, which an
  integer constant expression may use (`(hb)5 == 1`); a static object
  initialized with a constant holds the pattern for its truth. An object
  with static storage duration that is not explicitly initialized, and an
  element or member an initializer list leaves out, is zero-filled: zero is
  then a valid value only when it is the false or true pattern. (The GCC
  manual says the implied zero converts to the false pattern; GCC 14.2 does
  not do that, and bcc follows GCC 14.2.)
- **Bit-fields.** A bit-field of a hardbool type holds both patterns cut to
  its width and extended by the type's signedness. A written pattern that
  this changes warns for a signed type, and two patterns that become one
  are an error ("requires different values for `false` and `true` for type
  `enum <anonymous>`"), a zero-width field of an unsigned type included. A
  bit-field narrower than its type, and an assignment to one, have a type of
  that width, which only `default` selects in `_Generic` (GCC does this for
  every narrow bit-field, so bcc does under its identity); `__typeof__` of
  a hardbool bit-field is GCC's error "'typeof' applied to a bit-field".
- **Objects.** Copying a structure or union, `memcpy` and access through a
  union member of another type move patterns without a check; reading the
  hardbool member afterwards checks it. `volatile` and `_Atomic` objects are
  read once and checked, and written with the pattern.

Where bcc differs from GCC 14.2:

- GCC 14 computes `++`, `--` and compound assignment of a hardbool object on
  the stored pattern rather than on the boolean value (`++b` adds the true
  pattern to the stored one, `b |= x` stores whether the stored pattern or-ed
  with `x` is nonzero), which often stores no pattern of the type. bcc
  refuses all three with an error.
- GCC 14 indexes an array with a hardbool subscript's stored pattern,
  unchecked (`a[b]` reads `a[0xa5]` for a true `b` of `hardbool (0x5a)`),
  where pointer arithmetic (`a + b`) converts the value; bcc refuses such a
  subscript. GCC 14 reads the `int` an old-style definition's hardbool
  parameter receives as its pattern, so `f(1)` traps unless 1 is the true
  pattern; bcc refuses such a parameter.
- GCC 14's atomic builtins (`__atomic_*`, `__atomic_*_n`, `__sync_*`) and
  its `<stdatomic.h>` macros work on a hardbool object's stored pattern:
  `atomic_store(&b, 1)` stores the byte 1, `atomic_load` returns the raw
  pattern, `__atomic_exchange_n` returns the raw old byte's truth, and an
  invalid pattern loads without a trap. bcc's `<stdatomic.h>` is Clang's,
  on `__c11_atomic_*`, so it refuses every atomic builtin on a hardbool
  object; reading and assigning an `_Atomic` hardbool object works as in
  GCC.
- GCC 14 errs on a zero-width field of a signed hardbool type only after a
  zero-width field of an unsigned one in the same unit; bcc never does for
  a signed type.
- `__builtin_constant_p` of a hardbool bit-field whose pattern bcc's
  optimizer knows (stored through a union just before) is 1 under
  `--opt=bcc` and `-O2`; GCC 14 answers 0, as the check is not folded
  before its query. `__builtin_classify_type` of a plain `_Bool` stays
  Clang's 4 under every identity (GCC 14 gives 1).
- `__typeof__` of any other bit-field is accepted, as before, where GCC
  and Clang reject it.
- GCC 14 crashes on an argument that is not an integer constant expression
  (a variable, a floating constant, a string); bcc reports "`hardbool`
  attribute argument is not an integer constant", for a null pointer
  constant too, which GCC takes as 0.
- GCC reports the bit-field diagnostics at the record's closing brace; bcc
  at the member's declarator. GCC's words for a conversion of a pointer or
  aggregate name the hardbool type through its typedef with an `aka`, which
  GCC 14's printer garbles; bcc names it `enum <anonymous>`.

## GNU labels as values (2026-10-14)

`&&label` and `goto *expression`
([GCC Labels as Values](https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html))
keep their parser-owned `LabelsAsValues` diagnostics: silent in GNU dialects,
`'label address'` and `'computed goto'` GNU-origin extension reports under
Warn/Deny in ISO modes, as Clang's `-Wgnu-label-as-value`. Semantic analysis
and lowering then follow Clang: `&&label` is a `void *` address constant of
the enclosing function, `goto *e` converts `e` to `const void *` by simple
assignment, and a computed goto is an error when its function takes no label
address, when the operand is not convertible, or when one of its possible
targets lies inside a statement expression or the scope of a variably
modified identifier that the goto is outside of. `&&label` outside a function
is an error. `&&a - &&b` for labels of one function is a link-time constant
in static initializers, converted to an integer of 32 to 64 bits that is no
wider than the value it converts. Clang rejects other widths (`_Bool`, `short`,
`__int128`), widening a narrowed difference, bit-field destinations and
arithmetic on the difference, and so does bcc. GNU `__label__` local labels now lower as ordinary labels.

`VoidPointerArithmetic` is a new GNU-origin feature, accepted in every mode
([GCC Pointer Arith](https://gcc.gnu.org/onlinedocs/gcc/Pointer-Arith.html)):
addition, subtraction, increments, compound assignment and subscripts on
`void *` use an element size of 1, also in address constants and constant
differences, and report `'arithmetic on a pointer to void'` or
`'subscript of a pointer to void'` under Warn/Deny, like Clang's
`-Wgnu-pointer-arith`. `p[i]` is a `void` rvalue that is never read; `&p[i]`
is its address. `sizeof` of `void` is 1 in every mode (`'sizeof of void'`
under Warn/Deny, as Clang's `-Wpointer-arith`); `sizeof` of a function type
stays GNU-only. Function-pointer arithmetic is not accepted.

## Pointer diagnostic defaults (2026-10-14, issue #46)

The oracle is bundled Clang **23.1.1**, Rust LLVM revision
`1b9c0d5ff9bbe7634aead059efe6b11a7eeba145`, with `-fsyntax-only` and no warning flags.
`python scripts/probe_pointer_diagnostics.py` retains source, argv, status and
complete stderr in `target/pointer-diagnostics/matrix.json`. All 25 probes
have identical default severity, group and wording on Linux GNU, Windows GNU
and Windows MSVC, in `c89`, `gnu89`, `iso9899:199409`, `c99`, `gnu99`, `c11`,
`gnu11`, `c17`, `gnu17`, `c23`, `gnu23`, `c2y`, `gnu2y` (975 invocations).

| Probe | Clang group | Default | Exact Clang wording |
| --- | --- | --- | --- |
| distinct-equality | `compare-distinct-pointer-types` | **warning** | `comparison of distinct pointer types ('int *' and 'unsigned int *')` |
| distinct-order | `compare-distinct-pointer-types` | **warning** | `comparison of distinct pointer types ('int *' and 'float *')` |
| object-assignment | `incompatible-pointer-types` | **error** | `incompatible pointer types assigning to 'char *' from 'float *'` |
| object-initialization | `incompatible-pointer-types` | **error** | `incompatible pointer types initializing 'char *' with an expression of type 'float *'` |
| object-argument | `incompatible-pointer-types` | **error** | `incompatible pointer types passing 'float *' to parameter of type 'char *'` |
| object-return | `incompatible-pointer-types` | **error** | `incompatible pointer types returning 'float *' from a function with result type 'char *'` |
| pointer-sign | `pointer-sign` | **warning** | `assigning to 'int *' from 'unsigned int *' converts between pointers to integer types with different sign` |
| char-sign | `pointer-sign` | **warning** | `assigning to 'char *' from 'signed char *' converts between pointers to integer types where one is of the unique plain 'char' type and the other is not` |
| nested-sign | `incompatible-pointer-types` | **error** | `incompatible pointer types assigning to 'int **' from 'unsigned int **'` |
| discard-qualifiers | `incompatible-pointer-types-discards-qualifiers` | **warning** | `assigning to 'int *' from 'const int *' discards qualifiers` |
| nested-qualifiers | `incompatible-pointer-types-discards-qualifiers` | **warning** | `assigning to 'const int **' from 'int **' discards qualifiers in nested pointer types` |
| nested-discard-qualifiers | `incompatible-pointer-types-discards-qualifiers` | **warning** | `assigning to 'int **' from 'const int **' discards qualifiers in nested pointer types` |
| pointer-qualifiers | `incompatible-pointer-types-discards-qualifiers` | **warning** | `assigning to 'int **' from 'int *const *' discards qualifiers` |
| function-assignment | `incompatible-function-pointer-types` | **error** | `incompatible function pointer types assigning to 'int (*)(int)' from 'int (*)(double)'` |
| function-object | `incompatible-pointer-types` | **error** | `incompatible pointer types assigning to 'int (*)(int)' from 'int *'` |
| function-void | `pedantic when requested` | **silent** | `No default diagnostic` |
| integer-pointer | `int-conversion` | **error** | `incompatible integer to pointer conversion assigning to 'int *' from 'int'; take the address with &` |
| pointer-integer | `int-conversion` | **error** | `incompatible pointer to integer conversion assigning to 'int' from 'int *'; dereference with *` |
| pointer-integer-equality | `pointer-integer-compare` | **warning** | `comparison between pointer and integer ('int *' and 'int')` |
| pointer-integer-order | `no named group` | **warning** | `ordered comparison between pointer and integer ('int *' and 'int')` |
| pointer-zero-order | `pedantic when requested` | **silent** | `No default diagnostic` |
| function-order | `ordered-compare-function-pointers` | **warning** | `ordered comparison of function pointers ('int (*)(int)' and 'int (*)(int)')` |
| function-distinct-order | `ordered-compare-function-pointers`, then `compare-distinct-pointer-types` | **two warnings** | `ordered comparison of function pointers ('int (*)(int)' and 'int (*)(double)')`; `comparison of distinct pointer types ('int (*)(int)' and 'int (*)(double)')` |
| function-equality | `compare-distinct-pointer-types` | **warning** | `comparison of distinct pointer types ('int (*)(int)' and 'int (*)(double)')` |
| void-order | `compare-distinct-pointer-types` | **warning** | `comparison of distinct pointer types ('int *' and 'void *')` |

`-Wdiscarded-qualifiers` is a GCC spelling, not a Clang or bcc alias. bcc
warns about unsupported warning groups and continues, as Clang does.
Use `-Wincompatible-pointer-types-discards-qualifiers` instead. The GCC
personality (`--gcc-mode`) reads GCC's spelling as this group, as its
`#pragma GCC diagnostic` does under GCC's rules, and GCC's diagnostic format
names it (`discards 'const' qualifier from pointer target type
[-Wdiscarded-qualifiers]`); there, unlike Clang's,
`-Wno-incompatible-pointer-types` leaves it on. A qualifier lost from a
pointed-to array's elements (`int (*)[3]` from `const int (*)[3]`) is GCC's
own `-Wdiscarded-array-qualifiers` there, in the same words, which
`-Wdiscarded-qualifiers` does not reach; from C23 on it is a pedantic
warning that `-pedantic-errors` makes an error. Before C23, GCC's
`-pedantic` also reports `invalid use of pointers to arrays with different
qualifiers in ISO C before C23 [-Wpedantic]` wherever it takes such
pointers as compatible (a conversion by assignment, either direction, a
comparison, a subtraction and the arms of `?:`), and reports a qualified
`void *` converted to a pointer to an array whose elements have its
qualifiers as discarding them all, under `-Wdiscarded-qualifiers`. Neither
applies to the operands of the `__atomic` and `__sync` builtins, which GCC
converts as by a cast. GCC's
`-Wc11-c23-compat` forms of both are not modelled. Clang knows neither GCC
option and reports both conversions in this group.
Clang warns about the option itself with
`unknown warning option '-Wdiscarded-qualifiers'; did you mean '-Wignored-qualifiers'?`
in `[-Wunknown-warning-option]`; it does not select a pointer diagnostic group.

For the eight named pointer constraint groups above (excluding `pedantic`),
bcc supports `-WGROUP`, `-Wno-GROUP`,
`-Werror=GROUP` and `-Wno-error=GROUP`. Global `-Werror` promotes warnings
from every translation phase; `-Wno-error` restores their defaults. Specific
group severity overrides win over global `-Werror` regardless of order.
Repeated options for a group use the last setting. `-Werror=GROUP` enables
the group; `-Wno-error=GROUP` does not enable a disabled group. The
`incompatible-pointer-types` parent controls qualifier and function-pointer
children at its argv position; subsequent child options override it.
Disabling and re-enabling a default-error group makes it a warning, subject to
global `-Werror`, matching Clang; it also clears an explicit group error
promotion while preserving an explicit group demotion.
`pointer-sign` is independent. `-w` suppresses warning groups even with
`-Werror`; default errors remain errors unless suppressed or demoted.
Ordering distinct function pointer types emits both applicable comparison
groups; each group's options control its diagnostic independently.

`-pedantic-errors` retains Deny for language extensions and promotes the
pointer constraint warnings, following Clang. Explicit group options can
suppress or demote those constraint diagnostics. `-pedantic` leaves their
defaults unchanged. Warnings retain ordinary pointer conversion facts and
permit lowering; errors block it. Atomic builtin value operands use the
assignment groups; other intrinsic-specific contracts remain strict.
The `float *` to `char *` argument execution regression explicitly uses
`-Wno-error=incompatible-pointer-types`; accepting it by default would
contradict the observed Clang behavior. Function/void pointer conversions
and pointer/zero ordering use the existing GNU extension policy adapter.

Every mode, the inspection views included, returns failure after an error
diagnostic, as a compiler must; code-generation modes (`--emit=ir`,
`--interpret`, `-c`, `-o`) also stop before lowering, and flag regressions
verify that gate.

These defaults satisfy the diagnostic requirement of C99 §5.1.1.3p1
(printed p. 11; PDF p. 23). The constraints remain §6.5.16.1p1
(p. 92; PDF p. 104), §6.5.9p2 (p. 86; PDF p. 98), §6.5.8p2
(p. 85; PDF p. 97), §6.5.2.2p2/p7 (pp. 71-72; PDF pp. 83-84),
§6.8.6.4p3 (p. 139; PDF p. 151), and §6.7.8p11 (p. 126; PDF p. 138).

### PR #44 review fixes (2026-10-14)

Each rule below was checked against the same bundled Clang on
`x86_64-unknown-linux-gnu`, `x86_64-w64-windows-gnu` and
`x86_64-pc-windows-msvc` in `c89`, `c99`, `gnu17` and `c23`, with
`target/review/cmp.py`; the shared classifier in
`semantic_analysis/expressions/pointers.rs` and the group table in
`configuration/diagnostics.rs` own them.

| Construct | Clang group | Default | Result or decision |
| --- | --- | --- | --- |
| `c ? ip : up`, `c ? f1 : f2`, `c ? f1 : vp`, `c ? pa : cpa` | `pointer-type-mismatch` | **warning** | Unqualified `void *`. Clang 23 does not merge the targets' qualifiers here (`_Generic(c ? cip : vup, void *: 1)` selects `void *`), so neither does bcc. |
| `c ? ip : l`, `c ? 1 : f1` | `conditional-type-mismatch` | **warning** | The pointer arm's type; the integer converts to it, and a constant integer arm stays an address constant. |
| `c ? ip : cip`, `c ? vp : cip` | none | silent | Composite or `void` target with the union of qualifiers (C99 §6.5.15p6). |
| `cpa = pa`, `f(a)` for `const double m[][3]`, `[n]` and `(*)[]` parameters, `cpa == pa` | none | silent | An array target's element qualifiers count as the array's own when pointer targets are compared for qualifier inclusion and compatibility (C23 §6.7.4.1p10, which Clang applies in every mode). The conditional operator keeps them part of the target, as Clang does. |
| `pa = cpa` | `incompatible-pointer-types-discards-qualifiers` | **warning** | Only dropping a qualifier warns. |
| `const int (**)[]` from `int (**)[3]` | `incompatible-pointer-types` | **error** | Below the first pointer level Clang requires identical array derivations, so the nested-qualifier walk keeps exact bounds. |
| `unsigned *` from `enum N *` (`N` has a negative enumerator) | `pointer-sign` | **warning** | Clang compares targets after a character type becomes `unsigned char` and a signed integer type, or an enumeration with a signed compatible type, becomes its unsigned counterpart. An enumeration with an unsigned compatible type stays itself, so `int *` from `enum E *` is an error on Linux, while MSVC (enums are `int`) makes `unsigned *` from `enum E *` a `pointer-sign` warning. |
| `__atomic_store_n(&ip, up, 0)`, `__atomic_exchange_n`, `__sync_val_compare_and_swap`, `__c11_atomic_store` | the assignment groups | as assignment | Atomic builtin value operands convert through the assignment adapter; address and buffer contracts stay builtin errors. |
| `long s = &x;` with int-conversion demoted | `int-conversion` | as configured | An address constant in an integer type exactly as wide as a pointer (also through an explicit cast) is a static initializer and lowers to a relocation; narrower types, including MSVC's 32-bit `long`, report that the initializer is not constant, as Clang does. |

`-Wpointer-type-mismatch` and `-Wconditional-type-mismatch` accept the same
option forms as the other groups, are promoted by `-Werror` and
`-pedantic-errors` and are withheld by `-w`. `DiagnosticGroup::ALL`, `COUNT`,
the names and `parse` come from one `diagnostic_groups!` table, which also
records each group's default and whether `-pedantic-errors` promotes it.

The system-header rule uses the expansion location, so a system macro
expanded in user code reports its pointer diagnostics at the user's
invocation, and every warning group, including the three that default to
errors, is withheld inside a system header at any severity
(`sema-pointer-system-header`). Clang 23 also reports a `long long` that a
system macro supplies to C89 user code at the invocation, which the
`pp-system-header-diagnostics` snapshot now shows.

Warnings that Clang does not report by default are off by default in bcc as
well, so `-Werror` rejects nothing that Clang accepts. Each has a group that
enables it, `-Werror=GROUP` included, and a system header withholds it:

| Diagnostic | Group | Clang |
| --- | --- | --- |
| Missing or escaped final newline | `newline-eof` | Off; Clang has no escaped-newline warning. |
| Identifier evaluated as 0 in `#if` | `undef` | Off. |
| Unknown `#pragma` | `unknown-pragmas` | Off (an unknown `STDC` pragma and a malformed diagnostic pragma keep their own diagnostics). |
| Unused undefined `static` function | `unused-function` | Off. |
| Constant that takes a wider type of its list | `constant-promotion` (bcc only) | Not diagnosed. |

`__VA_ARGS__` outside a variadic replacement list, `#line 0` and a `#line`
number from 2147483648 to 4294967295 are reported only under `-pedantic`, as
Clang reports them. The line number applies, as in Clang, and a later line
past 4294967295 wraps to 0; a larger `#line` number is an error and is
ignored (C99 §6.10.4p3, p. 158; PDF p. 170, leaves these values undefined).
Under the Clang identities a nonzero line number written with a leading zero,
with or without digit separators, draws Clang's ungrouped warning `#line
directive interprets number as decimal, not octal` (`GNU line marker directive
...` for a line marker); GCC says nothing.


## C type-safety permerrors (2026-11-02)

GCC 14 made six C type-safety warnings errors in C99 and later
("permerrors", GCC 14 release notes, "Porting to GCC 14"); `-fpermissive`
or `-Wno-error=NAME` makes each a warning again, `-Wno-NAME` silences it,
and `-w` leaves an error. Clang 16 and later (here the pinned Clang 23)
refuse the same programs by default. bcc reports each under its `-W` group
with a default that depends on the compiler identity and the revision
(`CompilerConfiguration::permerror_default`); `-fpermissive` affects only
the GCC identity, as in the compilers (Clang accepts and ignores it).
Probed with GCC 14.2's `cc1`, host GCC 13 (wording), Clang 23.1.1 and TCC
`mob`:

| Diagnostic (`-W` group) | GCC identity | Clang identity (and the default CLI) | TCC | MSVC |
| --- | --- | --- | --- | --- |
| Call to an undeclared function (`implicit-function-declaration`) | error from C99 (C23 too); silent in C89 | error in C99 to C17; silent in C89; C23: undeclared identifier | warning | warning (`cl` C4013) |
| Undeclared library function (same group) | error from C99; C89: GCC's `-Wbuiltin-declaration-mismatch` wording, warning | error from C99; warning in C89 | warning | warning |
| Implicit int: declaration, member declaration (a bit-field included), function result, undeclared identifier-list parameter, prototype parameter, named or not (`implicit-int`) | error from C99 (C23 too); silent in C89 | error in C99 to C17; silent in C89; C23: `a type specifier is required for all declarations`, no option | silent | silent |
| `return;` in a function with a result (`return-mismatch`) | error from C99; silent in C89 | error in every mode | warning | warning |
| `return` with a value in a `void` function (`return-mismatch`) | error from C99; warning in C89 | error in every mode | warning | warning |
| Identifier list in a declaration that is no definition (`declaration-missing-parameter-type`) | error from C99; warning in C89 | error in every mode, no option | silent | error, as clang-cl |
| Integer/pointer conversion (`int-conversion`) | error from C99; warning in C89 | error in every mode | warning (driver) | error |
| Incompatible pointers (`incompatible-pointer-types`, and Clang's `incompatible-function-pointer-types`, which GCC's group holds) | error from C99; warning in C89 | error in every mode | warning (driver) | error |
| Conditional operands pointing to incompatible types (GCC: `incompatible-pointer-types`; Clang: `pointer-type-mismatch`) | error from C99; warning in C89, even with `-fno-permissive` | warning | warning | warning |

An explicit `-fno-permissive` makes GCC's C89 warnings in the table errors
(the `void` return, identifier lists and both pointer groups), and leaves
what C89 accepts silently, an undeclared library function and the
conditional mismatch as they were; the last of `-fpermissive` and
`-fno-permissive` decides. GCC re-enables a disabled group
(`-Wno-implicit-function-declaration -Wimplicit-function-declaration`) at
its default severity, where Clang makes it a warning.

`-Wall` and `-Wno-all` follow each compiler (GCC 14.2's `cc1`, Clang 23):

- GCC's `-Wall` holds `-Wimplicit`, the parent of the two implicit groups,
  and sets them only where no option of their own did, whatever the order
  (`-Wno-implicit-function-declaration -Wall` stays silent); `-Wno-all`
  turns them off, even from C99, where they are errors otherwise. Either
  option makes GCC warn about C89's `return;` in a function with a result.
- Clang's `-Wall` and `-Wno-all` set the implicit groups and
  `-Wreturn-mismatch` at their place on the command line: a later option of
  the group's own wins, and a group `-Wall` turns back on after a `-Wno-`
  or `-Wno-all` is a warning.

In a system header, GCC 14 reports a permerror that is an error (so not
under `-fpermissive`, or in C89 where it warns); Clang withholds its
default errors there as it withholds warnings, and TCC and MSVC keep bcc's
withholding of warnings.

In C89, GCC warns about an undeclared library function only when its type
is incompatible with `int ()` (`printf`, `strlen`), not for `abs`.

The GCC, Clang and TCC diagnostic formats use each compiler's words:

| Diagnostic | GCC 14 | Clang 23 | TCC |
| --- | --- | --- | --- |
| implicit declaration | `implicit declaration of function 'f'` | `call to undeclared function 'f'; ISO C99 and later do not support implicit function declarations` | `implicit declaration of function 'f'` |
| library function | as above | `call to undeclared library function 'printf' with type 'int (const char *, ...)'; ISO C99 and later do not support implicit function declarations` | as above |
| implicit int | `type defaults to 'int' in declaration of 'x'`, `return type defaults to 'int'`, `type of 'x' defaults to 'int'` (at the function's name), `type defaults to 'int' in type name` (an unnamed parameter or bit-field) | `type specifier missing, defaults to 'int'; ISO C99 and later do not support implicit int` (once per declaration), `parameter 'x' was not declared, defaults to 'int'; ...` | |
| return mismatch | `'return' with no value, in function returning non-void`, `'return' with a value, in function returning void` (at the value) | `non-void function 'f' should return a value`, `void function 'g' should not return a value` | `'return' with no value`, `void function returns a value` |
| identifier list | `parameter names (without types) in function declaration` (at the declaration) | `a parameter list without types is only allowed in a function definition` (at the first name) | |
| int-conversion | `initialization of 'int *' from 'int' makes pointer from integer without a cast`, `assignment to ...`, `passing argument 1 of 'f' makes ...`, `returning 'int' from a function with return type 'int *' makes ...` (an initialization at its initializer) | `incompatible integer to pointer conversion initializing 'int *' with an expression of type 'int'`, `assigning to ... from ...`, `passing 'int' to parameter of type 'int *'`, `returning ... from a function with result type ...`, with `; take the address with &` or `; dereference with *` where that would fit | `assignment makes pointer from integer without a cast` (bcc keeps its own) |
| incompatible pointers | `initialization of 'long int *' from incompatible pointer type 'int *'`, `passing argument 1 of 'f' from incompatible pointer type`, `returning 'int *' from a function with incompatible return type 'long int *'` | `incompatible pointer types initializing 'long *' with an expression of type 'int *'`; `incompatible function pointer types ...` for functions, which spell the source as Clang does (`int (int)`, `int[2]`) | `assignment from incompatible pointer type` |

Deviations: an unnamed implicit-int parameter is reported at its
specifiers, where GCC points at the declaration and Clang just past the
specifiers, and GCC's conditional mismatch at the `?` rather than the `:`,
without GCC's notes naming both types; Clang's own wording for the
conditional mismatch (`pointer type mismatch ('int *' and 'long *')`) is
not modelled. A struct member or type name without a type specifier
(`struct S { const m; }`, `sizeof(const)`) stays the parser's hard
"missing type specifier" error, where both compilers report
`-Wimplicit-int` permerrors. bcc keeps no typedef names, so a type is spelled from its
canonical form (`unsigned long` where Clang writes `'size_t' (aka 'unsigned
long')`), and an unnamed tag or a vector keeps bcc's words; the notes are
bcc's C99 citations, not GCC's `expected 'int *' but argument is of type
'int'` or Clang's `passing argument to parameter 'p' here`; Clang's
`-Wdeprecated-non-prototype` warning on an old-style definition is not
modelled; MSVC keeps the Clang errors for the two pointer groups, where `cl`
warns (C4047, C4133). The GCC torture survey lost no test
(see the pull request).

C99 converts function pointers only to other function pointers
(§6.3.2.3p1, p8), and lists casts between them and object pointers as a
common extension (§J.5.7). Both compilers accept them. Under GCC's identity,
`-pedantic` reports them in GCC 14's words (`build_c_cast`,
`convert_for_assignment`, `build_binary_op` and `build_conditional_expr` in
`c-typeck.cc`):

- a cast either way, "ISO C forbids conversion of object pointer to function
  pointer type" and "... of function pointer to object pointer type", at its
  `(`; a null pointer constant may become a function pointer silently.
- an assignment, initialization, `return` or argument between `void *` and
  a function pointer, "ISO C forbids initialization between function pointer
  and 'void *'" and its `assignment`, `return` and `passing argument 1 of
  'f'` forms, an initialization at its initializer.
- equality between them, "ISO C forbids comparison of 'void *' with function
  pointer".
- a conditional between them, "ISO C forbids conditional expr between 'void
  *' and function pointer", at its `:`. GCC takes the `void *` as the result,
  where bcc refused it as a pointer mismatch before.

An `__extension__` operand or a marked declaration silences each, and a
system header spelling the place, as a system macro's body does, withholds it
even under `-pedantic-errors`. A call through anything but a name
(`s.cb(g)`, `ps->cb(g)`, `tab[1](g)`, `get()(g)`, `(*pf)(g)`) keeps bcc's
"'conversion between function and void pointers' is a GNU extension", since
GCC names the callee as it prints the expression, which bcc does not model.

Like the `__FUNCTION__`, enumerator, case-label and
static-assertion reports, these name the option as GCC's
`compiler_diagnostic_option_name` does: `[-Werror=pedantic]` on an error that
`-Werror`, `-Werror=pedantic` or `#pragma GCC diagnostic error "-Wpedantic"`
made, followed by `cc1:`'s line, and `[-Wpedantic]` on one that
`-pedantic-errors` made and on a warning `-Wno-error=pedantic` or a pragma
kept, in any order of the options and after any pragma naming another option
or `push` and `pop` (see "Diagnostic pragmas"). The parser's extension
reports name it the same way. The extension machinery decides it
(`Context::report_gcc_tagged_extension`) as it decides the severity.
Clang reports no cast, words the rest as its own, and warns of the
conditional by default (`-Wpointer-type-mismatch`); its identity is
unchanged. GCC's note naming the parameter after an argument's report is not
written.

Under TCC, a `__builtin_` name TCC does not know (TCC `mob`'s `tcctok.h`
and `tccdefs.h`: `expect`, `constant_p`, `frame_address`,
`return_address`, `unreachable`, `types_compatible_p`, `choose_expr`, the
`va_*` and `offsetof` macros, the library aliases `memcpy` to `abort`, and
the `ffs`/`clz`/`ctz`/`clrsb`/`popcount`/`parity` families) is an ordinary
identifier outside a system header: a call declares it implicitly with
TCC's warning, and the program may define it (`int __builtin_frob(int x)`),
as TCC does. `__builtin_abs(0)` then fails to link, as with TCC. A known
difference remains: `__has_builtin`, which TCC 0.9.27 lacks, still answers
from the registry there, so it advertises names such as `__builtin_abs`
whose calls declare an ordinary function (744 on Linux; answering 0 for them
sends glibc 2.39's `<stdbit.h>` to fallbacks that miscompute `_BitInt`
operands), and only `__builtin_frob_return_addr`, which bcc's TCC identity
lacks entirely, answers 0.

### Diagnostic parity follow-up (issues #49 and #54)

C23 `nullptr` has its own retained scalar type, with pointer size and alignment.
It converts to pointers and Boolean values; arithmetic conversions and ordered
comparisons reject it. `typeof(nullptr)` preserves the type. Implicit Boolean
conversion warns in `-Wnull-conversion`. GNU subtraction and arithmetic of
function pointers use a byte stride, as GNU `void *` arithmetic already does.

Default warning groups now include `non-literal-null-conversion`,
`pointer-compare`, `pointer-bool-conversion`, `pointer-to-int-cast`,
`void-ptr-dereference`, and `nonnull`. Visible K&R definitions diagnose argument
pointer signedness while calls keep default argument promotions. GNU `nonnull`
annotations retain their checked parameter positions over redeclarations.
All these groups support the existing enable, suppress and error controls.
`-Wall`, `-Wextra`, and `-Wconversion` are accepted; unsupported `-W` spellings
warn through `unknown-warning-option`, which can be suppressed or promoted.
These umbrella options select supported warning groups, not a claim to implement
every Clang warning under each umbrella.

Unknown STDC pragmas warn in `unknown-pragmas`; directives written inside macro
arguments execute before prescan, as in Clang and GCC. Pedantic diagnostics
render `[-Wpedantic]`, predefined identifier warnings render their Clang group,
and assignment/initializer diagnostics identify the operator/declarator.
Semantic and parser primary locations use macro invocation locations while
preserving physical locations for tokens written as macro arguments.
`__PRETTY_FUNCTION__` resolves typedef spellings at the declaration scope, so
an intervening body declaration cannot change a function's result spelling.

The #49 static function-designator-to-`void *` initializer remains accepted as
a GNU extension and is diagnosed only under pedantic policy. Regression tests
replay its original reproducer, retain a function relocation in the static table,
and call through the stored address in interpreter and native execution.
`tests/integration/diagnostic_parity.rs` compares constraints, warnings, modes
and locations with the pinned Clang; semantic and pipeline tests cover the retained facts.

## Folded pointer constants (issues #83 / #88, 2026-10-19)

Absolute pointer arithmetic retains its byte value for static initializers,
including zero-valued BSS data without relocations. Pointer-to-integer casts
and address differences remain non-ICEs. As in Clang 23.1.1, file-scope, static
local and member array bounds fold with `-Wgnu-folding-constant`; automatic
arrays and abstract type names remain variably modified. Cases accept the
folded values, with the same warning group enabled explicitly or by pedantic.
Addition to a null pointer uses `-Wgnu-null-pointer-arithmetic`, off by default
and enabled by pedantic. Both groups support suppression and error promotion.

## Compound literals in constant expressions (2026-10-28)

`static double d = (double)((double){0x1p20});` was "not a constant
expression" under both identities. Each identity now follows a survey of
GCC 15.2 and the bundled Clang 23.1.1 in C99 through C23, with and without
`-pedantic`:

| Initializer | GCC | Clang |
| --- | --- | --- |
| `(T){v}`, `(struct S){...}`, at file or block scope | `-Wpedantic` | silent |
| `(double)((double){v})`, `(int)(long)(int){v}`, `*&(T){v}`, `1 ? (T){v} : x` | `-Wpedantic` | silent |
| `_Generic(0, int: (T){v})`, `__builtin_choose_expr(1, (T){v}, 0)`, also in braces | `-Wpedantic` | silent |
| `(_Float16)(__bf16)(_Float16){0.1}` (kept unrounded by GCC), `(long double)(__float128)(long double){v}` | `-Wpedantic` | silent |
| `{ (int)(int){v} }`, `{ 1 ? (int){v} : 0 }` (inside braces) | error | silent |
| `(int){3} + 1`, `(int)(double){2.5}`, `static double d = (int){3};`, C23 `(int){} + 1` | error | silent |
| `(int)(double)(int){3}`, `(int)(char)(int){300}`, `(__float128)(long double)(__float128){v}` | error | silent |
| `static int x = (unsigned)(int){3};`, `static float f = (double)(float){1};` | error | silent |
| `enum { E = (int){3} };`, `case (int){3}:`, `char a[(int){3}];` at file scope | error | `-Wgnu-folding-constant` |
| `static char (*p)[(int){3}];` in a block | variable bound | variable bound |
| `&(T){v}`, `(T[]){...}`, `&(T[]){...}[1]`, `&(struct S){...}.m` at file scope | silent | silent |
| `&(T){v}`, `(T[]){...}` in a block-scope `static` initializer | error | error |
| `(volatile int){3} + 1`, `(int[]){1, 2}[1]`, `*(int[]){1}` | error | error |
| `__builtin_constant_p((int){1})` | 0 | 1 |

The GCC identity accepts the literal only as the whole initializer, inside
the wrappers listed under `ConstantCompoundLiteral` above. GCC's folder
compares floating types by their precision in bits, so it removes a
conversion pair through an equally wide format that cannot hold every value
(`__bf16` for `_Float16`) and keeps the literal's value unrounded; bcc copies
the literal's bytes the same way. Under the Clang identity (and clang-cl) a
non-volatile scalar arithmetic literal whose initializer is an arithmetic
constant, or the empty initializer, also folds into any constant
expression, at file and block scope and in every mode, as Clang's evaluator
reads it: it is an arithmetic constant, never an integer constant expression,
so integer contexts accept it as the folded pointer constants above,
reported under `-Wgnu-folding-constant`. A cast around a whole literal may
then convert it to the object's type too (`(unsigned)(int){-1}` for an
`int`), and the conversions it passes through must keep every value, as
Clang's evaluator converts through them. Function code still loads the
literal, as Clang emits it, so `__builtin_constant_p((g, (int){1}))` stays 0
there. Under the GCC identity a query whose evaluated operands read a
literal is 0, as GCC answers even optimizing; operands that are never
evaluated (a `_Generic` controlling expression, `sizeof`, and the operand a
constant `?:`, with or without its middle operand, `&&`, `||` or
`__builtin_choose_expr` skips, a null pointer or an object's address
deciding it too) do not count, so `__builtin_constant_p(1 ? 2 : (int){3})`
and `__builtin_constant_p(&g ? 2 : (int){1})` are 1. A block-scope static pointer
to an array keeps a bound Clang does not fold, a compound literal's or an
address difference's, as a variable bound without a diagnostic; Clang folds
only where the type could not be variably modified: a static object's own
array bounds, and every bound of an extern object's type. A file-scope literal has static storage and a
block-scope one automatic storage (C99 §6.5.2.5p6), so only the former's
address is an address constant (§6.6p9), under both identities.

These are the answers of the front end, which every constant expression
and a compilation without the bcc optimizer use. With `--opt=bcc`, a query
in function code whose operand is no constant yet and is straight-line
arithmetic on parameters and the unit's own objects is answered by the
optimizer instead, after inlining and constant propagation, as GCC and Clang
answer it when they optimize (`middle-end.md`, "Constant queries"):
`__builtin_constant_p (x)` is 1 in a function inlined with a constant
argument. An operand whose evaluation could be observed or could fail (a
call, `?:`, `&&`, a statement expression, a read through a pointer, a
division that may trap) keeps the front end's answer, since the builtin
never evaluates its operand; GCC and Clang answer 1 for some of those when
they optimize. The literal reads GCC answers 0 for stay 0 under its identity
there too.

The MSVC and TCC identities take the GCC identity's rules, the stricter
ones; neither compiler was surveyed, since no `tcc` or `cl.exe` is
available here. TCC implements the GNU dialect, so GCC's whole-literal
rule is the nearer model; MSVC is assumed not to read literals in constant
expressions either.

These cases remain different from the compiler each identity claims:

- GCC accepts `static int i = (0, (int){3});` and even `(v, (int){3})` with
  two `-Wpedantic` warnings, but rejects `((int){1}, (int){3})`; bcc rejects
  every comma around a literal under the GCC identity.
- Clang also reads a member of a structure literal (`(struct S){1, 2}.b`,
  `(&(struct S){1, 2})->b`), an element of a `const` array literal
  (`(const int[]){1, 2}[1]`) and a pointer literal's value
  (`(char *)(int *){&g}`, `(intptr_t)(int *){0}`); bcc folds only scalar
  arithmetic literals.
- Clang folds a literal's value where bcc still requires an integer
  constant expression: an automatic array with an initializer
  (`char a[(int){3}] = {0};` in a block, which Clang folds with
  `-Wgnu-folding-constant`), an array designator (`[(int){1}] = 2`) and a
  GNU case range (`case 1 ... (int){3}:`).
- C23 `constexpr` compound literals (`(constexpr int){3}`), which GCC 14
  accepts in integer constant expressions, are named constants under the
  GCC identity (see "C23 `constexpr` objects"). The bundled Clang parses
  no storage-class specifier in a compound literal ("expected
  expression"), and bcc's Clang identity reports one too.
- GCC folds a `?:` before the casts around it, so `static int x = (int)(1
  ? (long)(int){3} : 0L);` is constant for GCC; bcc requires the `?:` to
  have the object's type and rejects it.
- A `?:` whose operands share a type node keeps it, so GCC accepts
  `1 ? (I){3} : (I){4}` for a typedef `I`, and the same with a typedef of
  a structure; bcc requires a literal of exactly the `?:`'s own type there.
  Conversely GCC rejects `(int)(__typeof__(I)){3}` and `(int)(int
  __attribute__((aligned(8)))){3}` as distinct variants of `int`, which
  bcc, seeing no typedef name, accepts.
- A block-scope static object whose member is a pointer to an array with a
  literal bound (`static struct { char (*p)[(int){3}]; } s;`) and a static
  or extern array of pointers to such arrays (`static char
  (*a[2])[(int){3}];`, `extern char (*b[2])[(int){3}];`): GCC
  accepts both (the first with a `-Wpedantic` warning) and Clang folds the
  first with `-Wgnu-folding-constant` and accepts the second silently; the
  GCC identity rejects both as variably modified statics, and the Clang
  identity warns about the second too.
- GCC accepts integer-zero literals as null-pointer elements (`{ (int){0} }`
  into `int *`); bcc and Clang reject them.
- Inside braces only an arithmetic literal converts to another element
  type; a pointer literal of another pointer type (`{ (int *){&g} }` for a
  `const int *`) stays rejected under both identities, and under the Clang
  identity a pointer literal under a qualifying cast (`static const int *x
  = (const int *)(int *){&g};`) too. Clang's `-Wenum-conversion` for
  `(enum B)(enum A){A0}` is not reproduced.
- GCC prints a `-Wpedantic` warning before its error for a literal inside
  braces within a cast; bcc prints the error alone. Clang's
  `-Wconstant-conversion` and overflow warnings for a literal's
  initializer (`(unsigned char){300} + 0`, `(int){2147483647} + 1`) are not
  reproduced, as they are not for other initializers.

The problems found while surveying that have nothing to do with literal
reads are fixed; see "Semantic analysis gaps" below.

`tests/fixtures/programs/static_compound_literals.c` runs every accepted
form, the half-precision ones and their excess precision included, on the
interpreter, LLVM and the native back end under each identity against the
GCC and Clang builds (`tests/integration/static_compound_literals.rs`);
`backend/wasm/tests/execution.rs` checks the binary128 `long double` and
`__fp16` bytes literals give static objects on `wasm32-wasip1`;
`semantic_analysis/tests/compound_literal_statics.rs` and the
`sema-static-compound-literal-{gcc,clang}` diagnostic goldens cover the
rejections.

## Semantic analysis gaps (2026-10-28)

Each rule below was surveyed against GCC 15.2 and the bundled Clang 23 in
C99, C17 and C23, GNU and ISO modes, with and without `-pedantic` and
`-pedantic-errors`, and follows the selected `--compiler-identity`. One
`CompilerConfiguration` helper per rule (`RuleSet`) says which identity
takes which side; neither TCC nor MSVC 19.33 was surveyed:

| Rule | GCC side | Clang side |
| --- | --- | --- |
| pointer/integer cast warnings (`pointer_cast_rules`) | GCC, TCC | Clang, clang-cl, MSVC (C4311/C4312 warn for narrower integers) |
| `_BitInt` widths (`bit_int_rules`) | GCC, TCC, MSVC | Clang, clang-cl |
| array compound literals (`array_literal_rules`) | GCC, TCC, MSVC | Clang, clang-cl |
| floating values out of an integer's range (`float_conversion_rules`) | GCC, TCC, MSVC | Clang, clang-cl |

Neither TCC nor MSVC 19.33 has `_BitInt` or arrays initialized by compound
literals. bcc's identities do not gate language features, which follow
`-std`; so `_BitInt` is a reported C23 extension before C23, and an array
compound literal keeps GCC's static-only rule with its pedantic report.

### TCC's test suite rules (2026-11-07)

Probed with host GCC 13.3, the bundled Clang 23.1.1 and TCC `mob` (the
build TinyCC's `tests/tests2` runs against):

| Rule | GCC | Clang | TCC |
| --- | --- | --- | --- |
| A function's result qualifiers (`const int f(void);` then `int f(void) {}`, `150_return_qualifiers`) | dropped from C11 on, as C17's §6.7.6.3p5 (DR 423) says; C89 and C99 keep them, refusing a `const` difference and warning about a `volatile` one | kept in every revision: "conflicting types" | dropped in every revision |
| An `aligned(n)` bit-field under `#pragma pack(m)`, `n > m` (`95_bitfields`) | starts at an `m`-byte boundary | at the bit cursor | as GCC |
| `&atomic_signal_fence` and the other `<stdatomic.h>` functions (`151_atomic_header`) | libatomic, with `-latomic` | libatomic, with `-latomic` | `libtcc1.a`, linked into every program |

bcc follows each column, except that GCC's C99 `volatile` difference is an
error too. Under `--tcc-mode`, a unit that references one of
those functions without defining it gets a weak definition compiled from
`src/lowering/tcc_runtime/libtcc1.c`, so a program's own definition still
wins. The `--gcc-mode` and `--clang-mode` links still leave the functions to
libatomic. `(const void *)0` is no null pointer constant in any identity:
§6.3.2.3p3 allows only a cast to `void *` itself (`94_generic`).

TCC's `-mms-bitfields`, and `#pragma comment(option, "-mms-bitfields")`
and `"-mno-ms-bitfields"` (`95_bitfields_ms`), select TCC's own Microsoft
layout (`struct_layout` in `tccgen.c`), which `--tcc-mode` follows rather
than GCC's `ms_struct`: bit-fields share a run by basic type (`_Bool` and
`char` do not), a zero-width bit-field ends a run only after one of its own
type and then reserves a unit, every union member reserves its type's bytes,
`packed` is ignored, an `aligned` request survives `#pragma pack`, and a
record such a request raises past the pack is rounded only to the pack (an
array of it then has elements its alignment does not hold, as in TCC). A
`long long` bit-field that fits in 32 bits has type `int` only in TCC's
System V layout. The pragma applies from where it is to every record whose
definition ends after it; bcc follows only these two options and a char
signedness option that asks for the signedness in effect, refuses the
others, and adds no library for `#pragma comment(lib, "...")` (`m` is
linked anyway; another name draws a warning).

TCC differences bcc does not model: an `aligned(n)` member or bit-field
takes `n` as its alignment even below its type's (TCC's `struct { char c;
__attribute__((aligned(1))) int x; }` is 5 bytes; under `#pragma pack` in
TCC's Microsoft layout bcc follows it); TCC ignores `ms_struct` and
`gcc_struct`, which `--tcc-mode` reads; TCC lays out a Windows target's
records as a Linux one's unless given `-mms-bitfields`; and in TCC's System
V layout a zero-width bit-field in a union reserves its type's bytes.

### `_BitInt` widths

The width N of `_BitInt(N)` is an integer constant expression of at least 2
(1 for `unsigned _BitInt`) and at most `BITINT_MAXWIDTH` (C23 §6.7.3.1p4).
Both compilers check it wherever the type is named: declarations,
typedefs, members, casts, compound literals, `sizeof` and `_Generic`. They
read the value differently:

| Width | GCC (`BITINT_MAXWIDTH` 65535) | Clang (`BITINT_MAXWIDTH` 2^23) |
| --- | --- | --- |
| not an integer constant expression (`int n; _BitInt(n)`, `_BitInt(2.0)`) | error | error |
| `_BitInt((int){8})`, `_BitInt(1 ? 8 : n)`, `_BitInt(0 ? n : 8)` | error, in every mode | folded in every mode; `-Wgnu-folding-constant` under `-pedantic` |
| `_BitInt(1)`, `signed _BitInt(1)` | error: at least 2 | error: at least 2 |
| `_BitInt(0)` | error: not positive | error: at least 2 |
| `unsigned _BitInt(0)` | error: not positive | error: at least 1 |
| `_BitInt(-1)` | error: not positive | error: too large (the `int`'s 32 bits read unsigned) |
| `_BitInt((signed char)-1)`, `_BitInt((short)-2)` | error: not positive | 255 and 65534 bits |
| `_BitInt(65536)` | error: too large | accepted |
| `_BitInt(8388609)`, `_BitInt(4294967298LL)` | error: too large | error: too large |

Clang zero-extends the value from its type and keeps the low 64 bits
(`BuildBitIntType`), which the identity reproduces. Clang also folds a read
of a `static const int k` in `_BitInt(k)`, in every mode. bcc's typing
reads such an object only in GNU modes, so the Clang identity folds
`_BitInt(k)` there and rejects it in ISO modes; the GCC identity rejects it
in every mode, as GCC does. Before C23, GCC reports the type under
`-pedantic` only once its width is valid ("ISO C does not support
'_BitInt(8)' before C23"), so the GCC identity reports it from semantic
analysis; Clang reports the keyword (`-Wbit-int-extension`, bcc's
`[-Wpedantic]`).

`__BITINT_MAXWIDTH__` is predefined in every mode and `<limits.h>` defines
`BITINT_MAXWIDTH` from C23, as 65535 under GCC's rules and 8388608 under
Clang's on x86-64, and as Clang's 128 on WebAssembly, which GCC does not
target (`CompilerConfiguration::bit_int_max_width`). The frozen Clang target tables keep excluding the macro, which is
defined beside the identity macros instead.

A cast between a `_BitInt` and a pointer takes the pointer-cast warnings
below (`(void *)(_BitInt(32))x`, `(_BitInt(32))p`), as both compilers
report; a constant cast to a `_BitInt` (`(_BitInt(32))3`) is an integer
constant expression there. A width that contains a `sizeof` of a `_BitInt`
is range-checked like any other (`_BitInt(sizeof(_BitInt(16)) * 65536)` is
too large for GCC, `* 0` too small for both). The check is
`Analyzer::bit_int_width`; the `sema-bitint-width-{gcc,clang}` goldens and
`semantic_analysis/tests/bit_int_widths.rs` pin it. A width that reads an
unanalyzed construct leaves the type unmodeled.

### `_BitInt` types

A checked `_BitInt(N)` or `unsigned _BitInt(N)` is an integer type of its
own (`TypeKind::BitInt`), distinct for each width and signedness, so
`_Generic` tells them apart (C23 §6.2.5p5-8). Its layout is the same on
every bcc target, as the x86-64 psABI (§3.1.2) fixes it and Clang follows it
on Win64 and WebAssembly:

| Width N | Size | Alignment |
| --- | --- | --- |
| 1-8 | 1 | 1 |
| 9-16 | 2 | 2 |
| 17-32 | 4 | 4 |
| 33-64 | 8 | 8 |
| 65 and up | 8 per 64-bit limb, ceil(N / 64) limbs | 8 |

Semantics follow C23:

- **Promotions and conversions.** A bit-precise type is not promoted, not
  even from a bit-field: the bit-field `_BitInt(40) a : 10` computes in
  `_BitInt(40)` (§6.3.1.1p2). In the usual arithmetic conversions ranks
  follow widths, and a standard type outranks a bit-precise type of its own
  width, so `(_BitInt(32))x + 1` is `int`, `(_BitInt(33))x + 1U` is
  `_BitInt(33)` and `(_BitInt(40))x + (unsigned _BitInt(40))y` is
  `unsigned _BitInt(40)` (§6.3.1.1p1, §6.3.1.8p1). Both compilers agree,
  including `__int128`, which outranks `_BitInt(128)`.
- **Constants.** `wb` and `uwb` constants take the narrowest width that holds
  the value and, for `wb`, a sign bit (`3wb` is `_BitInt(3)`, `0uwb`
  `unsigned _BitInt(1)`; §6.4.4.2p6), in every radix and up to
  `BITINT_MAXWIDTH` (`18446744073709551616wb` is `_BitInt(66)`); one wider
  is "too large", as GCC reports it. A token of more than 64 bits keeps
  its spelling, which semantic analysis reads into the exact value
  (`IntegerTokenType::WideBitInt`, `preprocessing::bit_precise_magnitude`).
  Folding computes at the type's width: an unsigned result wraps
  modulo 2^N and a signed one outside the type's range overflowed and is no
  constant. A shift checks its count and result against N, not against
  the `int` a narrow operand computes in: a count of N or more and a signed
  result past the sign bit are undefined and no constant (`(_BitInt(31))3
  << 30`, which both compilers warn "requires 33 bits", and
  `(unsigned _BitInt(8))1 << 8`, which Clang folds to 0x80 and GCC to 0,
  are refused as `1u << 32` is), while a nonnegative value shifted into
  (not past) the sign bit folds to its two's-complement result, as for
  `int` (`(_BitInt(8))1 << 7` is -128 in both compilers). Values of widths
  above 128 bits, up to `BITINT_MAXWIDTH`, fold exactly: `Integer` keeps a
  value `i128` holds in place, and any other names its two's-complement
  64-bit limbs, interned in the unit's table (`WideIntegers`, which
  `SemanticTranslationUnit::integer_limbs` reads for lowering). Every
  operator, conversion and context folds as at narrow widths, with the
  same rules at N bits: products are schoolbook and quotients Knuth's
  algorithm D (a release build checks 600 assertions with about 5,000
  operations on 65535-bit values in 0.6 s). A wide value converts to a floating type rounded
  once to nearest even (its top 128 bits from the leading one and a sticky
  bit, `bits::from_scaled`), and a floating value converts to a wide type
  truncated exactly (`double` reaches 2^1024, `long double` and
  `__float128` 2^16384); out of range it is no constant, as for narrow
  types. The overflow builtins compare the exact result with the
  destination's range at any width.
- **Bit-fields** take a `_BitInt` of at most its width; the record lays the
  field out in storage units of the declared type, as both compilers do.
- **Overflow builtins** accept bit-precise operands and results and check
  the result's width N.
- **Atomics.** Clang rejects `_Atomic _BitInt(N)` ("_Atomic cannot be
  applied to integer type"), the `__atomic` builtins on a `_BitInt`
  object except `__atomic_test_and_set` and `__atomic_clear` ("argument to
  atomic builtin of type '_BitInt' is not supported"), and the `__sync`
  builtins unless N is a power of two ("atomic memory operand must have a
  power-of-two size"); the Clang identity does the same, with Clang's
  wording. GCC accepts all of them, and its results wrap at the width. Both
  refuse a `__sync` builtin on a `_BitInt` of more than 16 bytes (Clang:
  "address argument to atomic builtin must be a pointer to 1,2,4,8 or 16
  byte type").
  Two refusals predate `_BitInt` and hold for every type under every
  identity: an `_Atomic` object in the `__atomic` builtins, which GCC
  accepts and Clang refuses, and `__atomic_clear` on an object other than
  `_Bool` or a character type, which both accept (storing one byte).
- **`_Generic` of a bit-field.** GCC types the bit-field `_BitInt(40) a : 10`
  as `_BitInt(10)` for `_Generic`; bcc, like Clang, keeps `_BitInt(40)`.

Lowering holds a `_BitInt` of up to 128 bits in the IR integer of its
storage (`i8` to `i128`), extended from N bits by its signedness after
every operation that can reach the bits above N, atomic ones included
(`Repr::narrow`, `FunctionLowerer::normalize`), so every IR operation reads
its value and the back ends need nothing new. Static initializers store the
value extended from N bits too. The padding bits are implementation-defined
(§6.2.6.2p1-2) and the psABI leaves them unspecified. Both compilers store
them extended in memory; in registers GCC extends a result to its type
(a `_BitInt(7)` only within its byte) and Clang returns a signed
`_BitInt(33)` zero-extended to 64 bits and the high word of a
`_BitInt(65)` unextended, and passes `_BitInt(N)` of up to 16 bits
`signext`/`zeroext` as `char` and `short`. Neither reads them: GCC
re-extends every incoming value. bcc stores and passes values extended and
extends again everything it reads (loads, parameters, call results,
`va_arg`), so it interoperates with both.

Calls follow each target's convention as Clang implements it:

| Width N | System V x86-64 | Microsoft x64 | WebAssembly |
| --- | --- | --- | --- |
| up to 64 | as the integer type of its size | as the integer type of its size | as the integer type of its size |
| 65-128 | two general registers, else the stack 8-aligned (unlike `__int128`'s 16); results in RAX:RDX | by reference to a caller copy; results through `sret` | as an `i128` (two `i64`) |
| 129 and up | in memory, as an array of limbs | by reference; `sret` | not available (Clang's limit is 128) |

`lowering/bit_int.rs` gives the x86-64 conventions' 65-128-bit values to ABI
lowering as the structure of their two limbs, storing and loading them at
the call (`types::limb_argument`).

A `_BitInt` of more than 128 bits has no IR type: lowering keeps it in
memory as the psABI lays it out, like a structure
(`lowering/wide_bit_int.rs`), so objects, members, arrays, calls, results
and `va_arg` take the aggregate paths, which pass it as the table above
says. Its value is the address of an object holding it, padding bits
extended; each operation writes a fresh object. Conversions to and from
integers of at most 128 bits load or build the low limbs inline; the
arithmetic, bitwise, shift and comparison operators, `++`/`--`, compound
assignments, conversions between wide widths and to and from the real
floating types, `switch` (a comparison with each case), bit-fields and the
overflow builtins call routines of a C runtime,
`lowering/wide_bit_int/runtime.c`. The middle end compiles it with bcc for
the unit's target whenever a module calls one of its routines and moves
the routines the module reaches into it as internal functions (named
`bcc.bitint.*`, which no C identifier can spell, so a program's own
`__bcc_bitint_add` keeps its name and meaning), so every
back end (the interpreter, LLVM and the native back end) runs the same
code and no program needs libgcc's `__mulbitint3`, `__divmodbitint4`,
`__floatbitint*` and `__fix*bitint`, which GCC 13's libgcc lacks. The
routines read only an operand's value bits, so a value whose padding
another compiler left unextended (GCC 15 does, in memory, for some
results) computes correctly. Division uses Knuth's algorithm D on 64-bit
digits; a conversion to a floating type rounds once, from the value's top
128 bits and a sticky bit; `_Float16` goes through `float`, which loses
nothing where binary16 does not overflow, and `__bf16` rounds once for GCC
and through `float` for Clang, as each compiler converts (and as bcc
converts `__int128`). An atomic compound
assignment loops on a compare-exchange of the object's bytes. A result's
stack slot is freed once an operation has read it, and every slot at the
next statement, so a chain of operations in one expression takes a slot or
two and a balanced tree one per level (a 1024-term `_BitInt(65535)` chain
needs three); a function whose results would still need more than 6 MiB of
stack is refused ("not yet supported by lowering: functions whose wide
_BitInt results need more than 6 MiB of stack"). The runtime's division
works in place in two arrays of the operands' limbs, 2 MiB at Clang's
widest type, 8388608 bits; its conversions to floating types take one. LLVM never
sees a wide `iN`, so its legalization of very wide integers does not
apply. A conversion between a wide `_BitInt` and a complex type is refused
("not yet supported by lowering: conversions between complex types and
_BitInt types of more than 128 bits").

Two Clang 23 conversions of wide values to x87 `long double` are wrong,
and bcc converts as GCC does under both identities: an `unsigned
_BitInt(N)` of more than 128 bits whose top bit is set becomes negative
(also in `__float128`), and at `-O0` some values close to halfway between
two `long double`s, signed ones too, round one ulp the wrong way (15 of the
780 conversions of the review probe `cl50e.c`). `tests/integration/bit_int.rs` compares every operator, conversion and
folded constant at widths 1-128 (`bit_int.c`) and at widths 129, 192, 255,
256, 257, 512, 1000 and 4096, and 65535 for GCC (`bit_int_wide.c`, from
`scripts/generate_wide_bit_int_program.py`), with the bundled Clang and GCC
15 on every back end, and with wasi-sdk's Clang on `wasm32-wasip1` for
widths up to 128; it links calls between bcc, Clang and GCC objects at
both sizes (`bit_int_abi.c`, `bit_int_wide_abi.c`).

### Imaginary interchange constants

An imaginary suffix (`i`, `I`, `j` or `J`) combines with an interchange
suffix in either order (`1.0f16i`, `1.0if16`, `0x1p0jF16`), as with the
standard suffixes (`ImaginaryConstants`). The constant has the complex type
of its real component's, and its imaginary part has the value a real
constant of that suffix has:

| Suffix | GCC | Clang |
| --- | --- | --- |
| `f16` | `_Complex _Float16`, its part in `float`'s precision (`__imag__ 0.1f16i` is `0x1.99999ap-4`) | `_Complex _Float16`, its part rounded to `_Float16` (`0x1.998p-4`) outside chains of arithmetic operators |
| `f32`, `f64`, `f32x`, `f64x`, `f128` | `_Complex _FloatN`/`_FloatNx` | invalid suffix, as for the real constants |
| `bf16` | a complex `__bf16` without a name | invalid suffix |

bcc has no complex `__bf16` type (#164 rejects `_Complex __bf16`), so it
still rejects `1.0bf16i` under the GCC identity. An invalid constant
(`1.0f32i` under Clang) reports only its error. Under `-pedantic` the
constants report the imaginary extension (GCC: "imaginary constants are a
C2Y feature or GCC extension", Clang: `-Wc2y-extensions`) and, under GCC
before C23, the suffix. Arithmetic, conversions and storage use the
existing complex `_Float16` lowering of #164, with each identity's excess
precision. `tests/fixtures/programs/imaginary_interchange_constants.c`
compares the values with each compiler on the interpreter, LLVM and the
native back end; `preprocessing/tests/language_modes.rs`,
`semantic_analysis/tests/imaginary_constants.rs` and the
`sema-imaginary-interchange-{gcc,clang}` goldens cover the forms.

### Floating values converted out of an integer's range

Converting a floating value whose integral part an integer type cannot
represent is undefined (C99 §6.3.1.4p1). bcc refused such a static
initializer (`static int x = 1e10;`); both compilers fold the conversion to
the nearest bound of the integer, or to 0 for a NaN, and store that:

| | GCC | Clang |
| --- | --- | --- |
| stored value | the nearest bound; a bit-field saturates to its own width (`100.0` in an `int : 4` stores 7) | the nearest bound of the declared type, whose low bits a bit-field keeps (`100.0` stores 4) |
| scalar static initializer | stored | refused by Clang's code generation ("cannot compile this static initializer yet"); bcc stores the value its evaluator computes, as Clang does inside braces |
| bit-field of static storage | stored | error, "initializer element is not a compile-time constant", once per initializer |
| warning | `-Woverflow`, default on, for an implicit conversion of any floating constant in a static initializer only ("overflow in conversion from 'double' to 'int' changes value ...") | `-Wliteral-conversion`, default on and under `-Wconversion`, for an implicit conversion of a floating literal (possibly signed and parenthesized) to a builtin integer type (not an enumeration, not `_Atomic`) anywhere: out of range ("... is undefined"), with a fraction dropped, -0 included (`int i = 2147483647.5;`, `int i = -0.0;`), or to `_Bool` from neither 0 nor 1 |
| `-pedantic` | "overflow in constant expression" `[-Woverflow]` for every overflowing static element, explicit casts and arithmetic on them included (`(int)-1e10 / 2`) and the operand `?:` selects, but not a comparison's result (`(int)1e10 == 2147483647`), a `?:` condition or unselected operand, or a conversion to `_Bool`; an error under `-pedantic-errors` | nothing more |
| `__builtin_constant_p((int)1e10)` | 0 | 1 |

The stored values match each compiler's object file on the interpreter,
LLVM and the native back end
(`tests/fixtures/programs/float_integer_initializers.c`), from `float`,
`double`, `long double` and NaN or infinite operands into every integer
width up to `__int128`. Such a conversion is no integer constant
expression in either identity: an enumerator, array bound, bit-field width
or `_Static_assert` rejects it, as GCC does, where Clang folds the
saturated value. A conversion in function code keeps its run-time
evaluation. GCC's pedantic warning for signed integer overflow in a static
initializer (`(int)1e10 + 1`) and Clang's `-Winteger-overflow` and
`-Wbitfield-constant-conversion` on such a converted value are not reproduced;
bcc still rejects the first, and its `__builtin_constant_p((int)1e10 + 1)` is 0
where Clang's is 1.

GCC's pedantic report is a pedantic child of `-Woverflow` (as GCC's
`pedwarn` with `OPT_Woverflow` is): only `-pedantic` reports it, and
`-Wno-overflow`, `-Werror=overflow` and `-Wno-error=overflow` disable it or
set its severity, so `-pedantic-errors -Wno-overflow` accepts
`static int a = 1e10;`. bcc's reporter folds a second error at one
location into the first, so under `-pedantic -Werror=overflow` only the
conversion error is printed there, though both count. Under Clang's rules
`-Wconversion`'s parent group takes `-Werror=conversion` and
`-Wno-error=conversion` too, for the groups without options of their own;
GCC's `-Wconversion` holds none of Clang's groups, so under GCC's rules it
leaves them (`-Wpointer-bool-conversion` included) alone. `Analyzer::saturated_float_cast` computes the value,
`Analyzer::static_float_conversion` stores it and warns for GCC, and
`Analyzer::literal_conversion_warning` warns for Clang; the
`sema-float-integer-{gcc,clang}` goldens and
`semantic_analysis/tests/float_integer_conversions.rs` pin the rules.

### Arrays initialized by array compound literals

C requires a braced list or a string literal for an array (C99 §6.7.8p16);
both compilers also accept a compound literal of the array's own type,
possibly parenthesized, as if its braced list were written in its place
(`ArrayCompoundLiteral`, GNU origin):

| | GCC | Clang |
| --- | --- | --- |
| storage | static only; an automatic array is an error ("array initialized from non-constant array expression", or "invalid initializer" when the literal has side effects) | any; a literal with side effects (`(int[2]){i++, 2}`) is an error |
| types | compatible once each element type's qualifiers, `_Atomic` included, are dropped | the same element type |
| bounds | equal, or the object's unknown (`char a[] = (char[3]){"ab"}` completes it) | the same |
| inside braces (`{ (char[3]){"ab"}, 1 }` for a member, a row of a 2-D array) | the element or member is initialized whole | the literal decays and converts to the first character (`-Wint-conversion`) |
| `-pedantic` | "initializer element is not constant", bcc's `ConstantCompoundLiteral` report | `-Wgnu-compound-literal-initializer`, bcc's `ArrayCompoundLiteral` report |

A size or element-type mismatch (`char a[4] = (char[3]){"ab"}`, `char a[3]
= (unsigned char[3]){"ab"}`) is an error in both. GCC's additional
pedantic "array initialized from parenthesized string constant" for a
member initialized by a string compound literal is not reproduced. Only the
object's own unknown bound completes from a literal: a flexible array
member inside braces takes none (`struct F f = { 1, (int[2]){7, 8} }`),
and both compilers reject it, as bcc does after `-Wint-conversion`. A
static object takes the literal's bytes; an automatic one copies the
literal's object.

A string literal longer than its array, null character aside, stores the
characters that fit and is a warning in both compilers that
`-pedantic-errors` makes an error (GCC prints it without an option, Clang
under `-Wexcess-initializers`); bcc rejected it before. This covers string
literals inside a compound literal (`(char[3]){"abcd"}`) too.

One whose null character alone does not fit (`char a[3] = "abc"`) gets
Clang's `-Wunterminated-string-initialization` under the Clang identities,
which `-Wextra` holds, at the string, unless the last character kept is
itself a null character (`"ab\0"`); for every character array and literal
kind, in braces, members and nested arrays, as Clang 23 gives it. GNU
`nonstring` silences it for the declaration it is written on, the object
or the member whose array the string fills, reached through arrays only,
as Clang's `CheckStringInit` walks the initialized entity's parents: not
for the member's neighbours, nor for a member of a record the object
holds. As in Clang, a `nonstring` Clang does not apply silences nothing:
one with an argument is an error, one on a typedef or a function, or on a
declaration of no character array or pointer type, gets Clang's
`-Wignored-attributes` warning, and one in an unknown namespace is an
unknown attribute (`-Werror` makes the warnings errors and leaves the
declaration valid, as Clang goes on checking it). Where a standard list
stands decides what it appertains to, under Clang's rules for every
attribute: a leading sequence of any length belongs to the declaration,
however written or expanded from a macro; one after the last declaration
specifier, a `*`, an array or a function declarator belongs to the type
(the parser records each list's position), where Clang takes only a type
attribute such as `address_space` or a calling convention (the list
`catalog/type_attributes.rs`, generated from the pinned Clang by
`scripts/clang_type_attributes.py` and checked in CI). Any other attribute
there gets one verdict (`catalog::type_position_verdict`) and then means
nothing: after a declarator any `gnu::` one, known or not, is ignored with
`-Wignored-attributes`; one Clang knows for some target (`musttail` on
WebAssembly without `-mtail-call` too) is an error ("cannot be
applied to types"), both marked with a caret alone, as Clang marks them;
any other is unknown, a warning at its namespace. `written::written`, which every pass reads attributes
through, leaves those attributes out, so none has its arguments checked,
applies to anything or is reported again, in a declaration or a type
name (`sizeof(int [[gnu::aligned(16)]])` is an error, as in Clang):
`int f(void) [[gnu::error("x")]];` is a warning, as in Clang, and
`gnu::aligned` or `gnu::packed` after a `*` or an array changes no layout
under the Clang identity, as in Clang (GCC's identity keeps GCC's layout,
which applies them); a list after a K&R identifier list, a list between
two declaration specifiers (a storage class, a
qualifier, a function specifier or a keyword type specifier after it; an
alignment specifier, a GNU attribute, a `__declspec` or a calling
convention leaves it for the type), after a pointer's qualifiers or after
a file-scope `__extension__` but under `-fms-extensions` is "an attribute
list cannot appear here", and dropped. Generated declarations with
sequences of standard, `gnu::`, `clang::` and unknown-namespace
attributes in every position, at file scope, in members and in blocks,
get Clang 23's verdict, and no attribute of the catalog, with or without
a valid argument list, after the specifiers, a `*`, an array or a function
declarator or beside a calling convention is rejected where Clang or GCC
accepts it (`tests/fixtures/semantic/attribute-type-positions.list`,
`scripts/attribute_type_positions.py`) but the lines the test lists as
gaps, as before: Clang ignores an argumentless `gnu::vector_size` after the
specifiers, and GCC ignores a declaration attribute such as `error` or
`alias` in a type position, both with a warning, where bcc rejects them.
Which spellings Clang knows comes from the pinned Clang for every bcc
target (`scripts/clang_attribute_spellings.py`, which CI checks). GNU
attributes after a declarator's name end it, as in GCC and Clang. Clang's
`-Wc++-unterminated-string-initialization` follows at the same string,
whatever `nonstring` or the last character says; bcc models it under its
own option, `-Wc++-compat` (whose other warnings it does not give) and
`-Weverything`. GCC 14 has no such warning in C (GCC 15's is not
imitated).
`tests/integration/unterminated_strings.rs` pins it.

So does an element beyond the object (`int a[2] = {1, 2, 3}`): the element is
dropped unevaluated. GCC reports each such element and goes on applying the
list's later designators (`int a[1] = {1, 2, [0] = 3}` gives 3); Clang reports
a list's first and drops the rest of that list (it gives 1).
`--tcc-mode` and `--msvc-mode` keep the error, as TCC and `cl` do.
`Analyzer::copy_array_literal` holds the rules;
`tests/fixtures/programs/array_compound_literals.c` runs the accepted forms
on every back end against each compiler (`tests/integration/identity_programs.rs`),
and the `sema-array-compound-literal-{gcc,clang}` goldens and
`semantic_analysis/tests/array_compound_literals.rs` cover the rejections.

### Casts between pointers and integers of another width

A cast between a pointer and an integer whose width differs from the
pointer's is implementation-defined and may not be representable (C99
§6.3.2.3p5-6), and both compilers warn by default:

| Cast | GCC | Clang |
| --- | --- | --- |
| integer to pointer | `-Wint-to-pointer-cast` when a plain integer type (not `_Bool`, not an enumeration) has any other width and the operand is not constant; an address constant (`(int)(long)&x`) counts as constant | `-Wint-to-pointer-cast` when the integer type (not `_Bool`, not an enumeration) is narrower and the operand is no integer constant expression; `-Wint-to-void-pointer-cast` for a `void *` destination |
| pointer to integer | `-Wpointer-to-int-cast` for any other width of a plain integer type | `-Wpointer-to-int-cast` for a narrower integer other than `_Bool`; `-Wpointer-to-enum-cast` for an enumeration, and `-Wvoid-pointer-to-int-cast`/`-Wvoid-pointer-to-enum-cast` from a `void *` |

So GCC warns for `(char *)q` with an `__int128 q` and for `(__int128)p`,
Clang does not; Clang warns for `(enum E)p`, GCC does not. An operand that
reads an object even in an unevaluated arm (`(char *)(1 ? 2 : i)`) or a
compound literal (`(void *)(int){0}`) is not constant for either. Clang's
groups nest: `int-to-pointer-cast` holds `int-to-void-pointer-cast`, and
`pointer-to-int-cast` holds `pointer-to-enum-cast` and
`void-pointer-to-int-cast`, which both hold `void-pointer-to-enum-cast`;
a parent's `-W`, `-Wno-` or `-Werror=` applies to its children at its
position on the command line, so `-Wno-int-to-void-pointer-cast
-Werror=int-to-pointer-cast` makes both errors again. GCC has only the two
parent groups, which control its warnings whatever the child options say.
GCC also withholds the warning for a cast spelled in a macro defined in a
system header (`-isystem`, `#pragma GCC system_header`), where Clang reports
it at the user's expansion; each identity follows its compiler. The rules
are in
`Analyzer::pointer_integer_cast_warning`; the
`sema-pointer-int-cast-{gcc,clang,options,system-gcc,system-clang}` goldens
and
`semantic_analysis/tests/pointer_integer_casts.rs` pin them.

## Type-generic bit builtins and `<stdbit.h>` (2026-10-29)

`__builtin_popcountg`, `__builtin_clzg` and `__builtin_ctzg` (with their
optional result for zero), and the `__builtin_stdc_*` forms of C23's
`<stdbit.h>` functions with GCC 15's `__builtin_stdc_rotate_left` and
`__builtin_stdc_rotate_right`, exist for every identity under `GnuBuiltins`,
as GCC 15 and Clang 23 provide them. GCC 14's `__builtin_parityg`,
`__builtin_ffsg` and `__builtin_clrsbg` exist for the GCC identity only
(`Feature::GccOnlyBuiltins`, which also gates `__builtin_shuffle` and
`__builtin_iseqsig`), as Clang 23 lacks them. Each computes at its
operand's width, for every unsigned integer type up to `unsigned __int128`
and every `unsigned _BitInt(N)`. The registry shard is `src/builtins/bits.rs`;
`semantic_analysis/builtins/bits.rs` types, checks and folds the calls.

Arithmetic on a bit-field wider than `int` follows the identity too.
GCC gives a field of width N, between `int`'s width and its declared type's,
a type of that width, which converts as `_BitInt(N)` does: with
`unsigned long long u40 : 40`, `u40 + 1`, `u40 + 1u`, `u40 << 8`, `-u40` and
`~u40` are computed in 40 bits, `u40 + 1ull` in 64, and a variadic argument
passes the value at the declared type's width. The value of a postfix
`++` or `--` and of a statement expression ending in the field keeps that
type too (`(s.u40++) + 1` and `({ s.u40; }) + 1` wrap at 40 bits), and so a
narrow field read that way promotes to `int`. Clang, and bcc's TCC and MSVC
identities, which follow GCC's rules elsewhere, promote the field to its
declared type, and give postfix operators and statement expressions the
declared type (TCC itself promotes a narrow field read through a statement
expression, which bcc does not follow). A field at most as wide as `int`
promotes to `int` under every identity in arithmetic. bcc does not model
GCC's distinct type in `_Generic`, which matches an unpromoted wide field
against its declared type.

The identity's rules (`bit_builtin_rules`) decide what each accepts, both
compilers having been probed:

| Rule | GCC 15 | Clang 23 |
| --- | --- | --- |
| Operand | an unsigned integer type that is neither `bool` nor an enumeration; a signed one for `ffsg` and `clrsbg` | an unsigned integer type; `bool` and enumerations also for `popcountg`, `clzg`, `ctzg` and the rotations, at 1 bit or the underlying type's width |
| Bit-field operand | at the field's width (a `bit_ceil` of 5 in `unsigned : 3` is 0) | at the declared type's width |
| Result for zero | `int` after the default argument promotions, a `_BitInt` narrower than `int` (or a signed one as wide) included | `int` after the integer promotions |
| Rotation count | any integer type but an enumeration; a negative count is undefined | any integer type; a negative count turns the other way |
| `clzg`/`ctzg` of constant zero without a result | folds to the width | no constant |

A call whose operands are integer constant expressions is one at every
width. bcc reduces a negative rotation count as Clang does under both
identities, and folds a rotation of every `_BitInt` (GCC 15 does not fold
one of `unsigned _BitInt(N)` in a static assertion for some widths that no
standard type has, such as 2, 7, 63, 65 and 127). An enumeration with a fixed
underlying type, which bcc does not lower, is refused wherever GCC or Clang
refuses any enumeration. Not modeled: GCC's
`-Wshift-count-negative` warning for a negative constant count, and GCC's
bit-field type as a result type (bcc gives a value-returning form on a
bit-field the field's declared type; the value is GCC's). The misuse
diagnostics are `BitBuiltinNotInteger`, `BitBuiltinSigned`,
`BitBuiltinUnsigned`, `BitBuiltinBoolOrEnum`, `BitBuiltinFallback` and
`BitBuiltinRotateCount`, with the existing wrong-argument-count error. Clang
23 crashes ("unsupported library call operation") rotating a `_BitInt` wider
than 128 bits by a count that is not a constant; bcc computes it.

Lowering (`lowering/builtins/bits.rs`) derives every operation from the
ones, leading and trailing counts of the operand: at most 128 bits from the
IR's `popcount`, `clz_defined` and `ctz_defined` on the value's IR type,
corrected for the bits above its width; wider through new routines of the
`_BitInt` runtime (`popcount`, `leading`, `trailing`, `clrsb`, `bit_floor`,
`bit_ceil`, `rotate`, `residue`). `clzg` and `ctzg` without a result for zero
use the IR's `clz` and `ctz`, undefined at zero. The native back end now
selects `i128` bit counts from its halves' counts; bcc has no CPU-feature
model, so native code keeps its baseline `bsf`/`bsr` and SWAR sequences
rather than `popcnt`, `lzcnt` or `tzcnt`. `tests/integration/stdbit.rs` runs
`tests/fixtures/programs/stdbit{,_gcc,_clang}.c` on every back end against
Clang 23 and GCC 15 (and wasi-sdk's Clang for wasm32), and the
`sema-stdbit-{gcc,clang}` goldens pin the misuse diagnostics.

## GNU complex integer types (2026-10-30)

`_Complex` combines with the integer type specifiers in any order
(`_Complex int`, `unsigned short _Complex`, `long _Complex`, `_Complex long
long`), as GCC and Clang accept it: the parser wraps the integer specifiers
in `ExtendedType::ComplexInteger`, and semantic analysis gives
`Scalar::ComplexChar` through `Scalar::ComplexUnsignedLongLong`, laid out as
an array of two of the real type. `-pedantic` reports "complex integer
type", under the GNU complex-number feature `ImaginaryConstants`. Integer
imaginary constants (`2i`, `2li`) have the complex type of their real
constant's type, as in both compilers. `_Complex _Bool` is refused, as both
refuse it; `_Complex __int128`, which GCC accepts and Clang refuses, is
refused under both identities ("cannot combine"), and plain `_Complex`
(GCC's `_Complex double`) stays an error. A repeated `_Complex` is an error
under both identities, as in GCC; Clang 23 only warns
(`-Wduplicate-decl-specifier`), as for `_Complex _Complex double`, which bcc
already refused.

Typing follows both compilers: a complex integer operand takes part in the
usual arithmetic conversions through its real type unpromoted
(`_Complex char + _Complex char` is `_Complex char`), a real integer
operand promotes (`_Complex char + char` is `_Complex int`), and a floating
operand makes the result complex floating. Of two parts of equal rank, the
unsigned one's type wins; of equal signedness too (`_Complex signed char`
and `_Complex char`), Clang takes the left operand's type and GCC the
left's only if it is unsigned, else the right's (its `c_common_type`). `~` on any complex value is its
conjugate (also for complex floating types, a GNU extension Clang shares),
`!` and conditions test both parts, `==` and `!=` compare both, and
`__real__` and `__imag__` are lvalues. Conversions go part by part:
an integer part wraps, a floating part truncates.

Division differs between the compilers and follows the identity
(`CompilerConfiguration::complex_integer_rules`): GCC divides by the
divisor part of larger magnitude first (`expand_complex_div_wide`:
with `|c| < |d|`, `r = c / d`, `t = c r + d`, the quotient is
`((a r + b) / t) + ((b r - a) / t)i`, and symmetrically), Clang computes
`(ac + bd) / (cc + dd)` and `(bc - ad) / (cc + dd)`; both in the parts'
type, wrapping. GCC divides each part by a real divisor; Clang applies its
formula to it as `c + 0i`, so `(100000 + 7i) / 70000` is `1` under GCC and
`-2` under Clang, whose `cc` wraps. Constant
expressions fold with the same rules, the parts held exactly in the floating
carrier, so a complex integer constant initializes a static object.

Not modeled: `_Atomic` complex integers (refused by lowering, as every
atomic complex object is), and the `-pedantic` diagnostic for `~` as conjugate
under the Clang identity (reported as "`~` for complex conjugation" under
the `RealImag` feature for both).

## GCC library and scalar builtins (2026-10-30)

A survey of GCC 15.2's run tests under `--gcc-mode` refused 67 files with
"a type built from an extension semantic analysis does not model". None was
an extension type: each called a `__builtin_` name the registry had no
contract for, which semantic analysis binds as an opaque intrinsic of
unknown result. About 35 are the `<math.h>` comparison builtins and
`__builtin_roundeven`, which #190 registered since. The rest, by file: GCC's library aliases
(8), `_FloatN` math aliases folded in static initializers (6, below),
`__builtin_apply` and its siblings (5, implemented since, below), `__auto_type` (3),
`__builtin_bswap128` (3), the `q` and `f16` constructors (2),
`__builtin_conjf` (2), `__builtin_assoc_barrier` (2), and one each for
`__builtin_addc`, `__builtin_alloca_with_align`, `__builtin___clear_cache`,
`__builtin_clear_padding`, `__builtin_powi`, `__builtin_call_with_static_chain`
and two `__builtin_ia32_*` names no header declares.

Now registered, with the availability `__has_builtin` reports under each
identity (GCC 15 and Clang 23 checked):

- Library aliases, lowered as calls of the C library function: `strcat`,
  `strncat`, `strstr`, `strspn`, `strcspn`, `strpbrk`, `strdup`, `strndup`,
  `stpcpy`, `stpncpy`, `mempcpy`, `bcopy`, `bzero`, `bcmp`, `index`,
  `rindex`, `strcasecmp`, `strncasecmp`, `realloc`, `labs` and `llabs` for
  both identities; `strnlen`, `aligned_alloc` and the `<ctype.h>`
  classifiers and `toupper`/`tolower` for GCC only (Clang knows those names
  as library functions but not their `__builtin_` aliases). Their ordinary
  names take the library type when called undeclared in a hosted mode, as
  the other aliases' do; the POSIX and BSD ones only in GNU modes, as GCC's
  `DEF_EXT_LIB_BUILTIN` makes them.
- `__builtin_addc`, `__builtin_subc` and their `l` and `ll` forms (GCC 14
  and Clang): the carry or borrow of either step, stored through the
  fourth operand.
- `__builtin_alloca_with_align` (both) and
  `__builtin_alloca_with_align_and_max` (GCC): `alloca` storage aligned to
  the constant power-of-two bit count, at least 16 bytes.
- `__builtin___clear_cache` (both), which needs nothing on x86.
- `__builtin_creal`, `__builtin_cimag` and `__builtin_conj` with their `f`
  and `l` forms (both), on the operand converted to the complex type.
- `__builtin_bswap128` and `__builtin_assoc_barrier` (GCC). A byte swap of
  a constant now folds, so `__builtin_bswap64 (1)` initializes a static
  object, as both compilers allow.
- `__builtin_fabsf16`, `__builtin_copysignf16`, `__builtin_nanf16`,
  `__builtin_nansf16`, `__builtin_inff16` and `__builtin_huge_valf16`
  (both), `__builtin_nansf16b` (GCC; GCC 15 has no other `f16b` builtin),
  and GCC's `q` spellings `__builtin_nanq`, `__builtin_nansq`,
  `__builtin_infq`, `__builtin_huge_valq`, `__builtin_fabsq` and
  `__builtin_copysignq`. `__builtin_fabsf128` and `__builtin_copysignf128`
  moved from the binary128 primitives, which only folded, to sign
  operations, so a call with a run-time operand lowers too.

Deviations: bcc folds `__builtin_fabsq` and `__builtin_copysignq` in a
static initializer, where GCC 15 reports "initializer element is not
constant" (it folds the `f128` spellings), and folds the `f16` sign
builtins under the Clang identity, which Clang 23 does not. GCC's
`__builtin_fabsf16` of a signaling NaN gives a quiet NaN (it computes in
`float`); Clang and bcc clear only the sign bit, under both identities.

Operand checks follow GCC 14 and Clang 23: the carry pointer of
`__builtin_addc`/`subc` converts as a prototyped argument, so a pointer to
the signed type or to a `const` one draws `-Wpointer-sign` or the
discarded-qualifier warning and one to another width an error;
`__builtin_alloca_with_align` takes a constant power of two from 8 bits to
2^31 under GCC (2^30 under Clang, which allows at most 2147483647), and
`_and_max` a constant bound. `__builtin_bswap*` of any arithmetic constant
folds (an integer constant expression only if its operand is one);
`__builtin_assoc_barrier` folds a constant and, as GCC, takes pointers and
structures; and under the GCC identity `__builtin_creal`, `cimag` and `conj`
of a constant fold, as GCC folds them and Clang does not.

Still refused, now by name ("not yet supported by lowering:
`__builtin_stack_save`"): `__builtin_speculation_safe_value` and
`__builtin_stack_{save,restore}`,
also as an operand of an operator (`__builtin_stack_save () != 0`);
any other unregistered `__builtin_` name is "a builtin this compiler does
not know". `__auto_type` and C23 `auto` inference are implemented since
(see "Type inference"). GCC's `_FloatN` aliases of the math
functions (`__builtin_acoshf32`, …) stay unregistered: `floatN-builtin.c`
needs them folded in static initializers with MPFR's correctly rounded
results, which bcc has no evaluator for.

GCC's `__builtin_has_attribute (type-or-expression, attribute)` (GCC
manual, "Other Builtins") is refused by name under GCC's identity
("`__builtin_has_attribute` is not supported"), as the parser meets it: its
second operand is an attribute, not an expression, and its answer is an
integer constant expression a program branches on, so a 0 for an attribute
bcc does not keep would silently change the program. Answering it needs
the attributes each declaration and type was written with, which bcc
reduces to the facts it uses: GCC 14.2 looks first at the declaration's
own attributes, merged over its declarations, then at its type's (a
variable of a `packed` structure type answers 1 for `packed`), reads
`aligned`, `noreturn`, `const` and `pure` from flags rather than the list,
compares arguments (`aligned (8)`, `section ("x")`, `alloc_size (1)`), and
answers 0 for `deprecated` on an enumerator. `__has_builtin
(__builtin_has_attribute)` is 0 under every identity. Under the Clang
identities the name is an undeclared function, as Clang 23 reports it ("use
of unknown builtin"). gcc.dg's `c23-attr-reproducible-5` and
`c23-attr-unsequenced-5` call it with GCC 15's `reproducible` and
`unsequenced` and stay failing.

## `__builtin_powi` (2026-11-22)

`__builtin_powi`, `__builtin_powif` and `__builtin_powil` raise a `double`,
`float` or `long double` base to an `int` exponent, under every identity
that has GCC's builtins, as GCC 14 and Clang 23 provide them (not TCC's).
Both compute the power with the runtime's `__powidf2`, `__powisf2`,
`__powixf2` or `__powitf2` (libgcc's or compiler-rt's): the base squared
once for each bit of the exponent's magnitude, the squares its set bits
select multiplied in from the lowest, and the reciprocal taken for a
negative exponent. bcc lowers the call to the IR's `powi` intrinsic, which
the LLVM back end emits as `llvm.powi`, the native and WebAssembly back
ends as a call of the routine, and the interpreter computes as libgcc does;
the bundled WebAssembly runtime defines the routines. On Windows, whose C
runtimes lack them, LLVM calls `pow`, `powf` or `powl` of the exponent
converted to the base's type for Clang's `llvm.powi`, while MinGW-w64's GCC
calls libgcc's routine; bcc makes the same call there under each identity,
on both back ends (`cl` has no such builtin; its identity takes `pow`). The
Microsoft target needs `clang_rt.builtins` for a GCC-identity call, as for
the other runtime routines.

Over 27 bases (zeros, ±1, ±2, subnormals, the largest finite value,
infinities, NaNs) and 31 exponents (0, ±1, ±2, up to ±1,000,000, `INT_MAX`,
`INT_MIN` and `INT_MIN + 1`), each of the three forms gives the bits GCC
14 and Clang 23 give at `-O0` and `-O2` on x86-64 Linux, on both back ends
at `-O0` and `-O2` and in the interpreter, and `wasm32-wasip1`'s binary128
`__builtin_powil` gives the bits of libgcc's algorithm on `__float128`. A
constant exponent and base may fold or expand to multiplications instead:
GCC folds `__builtin_powi (1.1, 15)` in its own extended precision at every
level, and Clang and bcc at `-O2` through LLVM, where at `-O0` both call
the runtime, whose last bit differs. GCC also folds a constant call in a
static initializer, which Clang and bcc refuse as no constant.

## A designator into a flexible array member (2026-12-13)

GCC lets a designator lead into the flexible array member of a static
object's own initializer; Clang refuses it. Probed with GCC 14.2 and Clang
23.1.5, for `struct T { int a; char b[]; };`:

| | GCC 14 | Clang 23 |
| --- | --- | --- |
| `struct T t = { .a = 1, .b[2] = 'a' };`, a range (`.b[0 ... 3] = 7`), elements after a string or list for the member (`.b = "abcd", .b[0] = '2'`) | accepted; `-Wpedantic` "initialization of a flexible array member"; the symbol's size covers the last element (`t` is 7 bytes) | "designator into flexible array member subobject" |
| a string or list for the whole member after elements (`.b[4] = 'x', .b = "q"`) | accepted; it replaces them, extent included (6 bytes) | error |
| a `static` local | accepted | error |
| an automatic object | "non-static initialization of a flexible array member" | error |
| the member of a nested structure (`.t.b[2] = 3`) | "initialization of flexible array member in a nested context" | error |

`sizeof` stays the structure's in both. Under the GCC identity bcc accepts the
rows GCC accepts, with bcc's `-pedantic` report of a flexible array
initialization, and sizes the object as GCC does; under the Clang identity it keeps Clang's error.

## A string for a nested flexible array member (2026-12-07)

GCC accepts a string literal as the initializer of a flexible array member
below the outermost level of a static object; Clang accepts only the
object's own member. Probed with GCC 14.2 and Clang 23.1.5, for
`struct A { int a; char b[]; };`:

| | GCC 14 | Clang 23 |
| --- | --- | --- |
| `union { struct A a; char b[36]; } u = { { 1, "text" } };` (pr28865) | accepted; `-Wpedantic` "initialization of a flexible array member" | "initialization of flexible array member is not allowed" |
| the same by brace elision (`{ 1, "text" }`), by a designator (`.a = { 1, "text" }`, `.a.b = "text"`), in a structure's last member, in a union in a union, in a `static` local | accepted | error |
| the string in braces of its own (`{ { 1, { "text" } } }`, `.a.b = { "text" }`; C99 §6.7.8p14) | accepted | error |
| a string longer than the enclosing object | accepted; the bytes are emitted past the symbol, whose size stays `sizeof` | error |
| a later initializer that replaces the structure or selects another union member (`{ .a = { 1, "text" }, .a = { 2 } }`, `{ .a = { 1, "text" }, .x = 2 }`) | accepted; the string is discarded with the structure (§6.7.8p19) | error |
| a later string, for the same member or one that begins elsewhere (`{ .a = { 1, "text" }, .b = { 2, { 3, "x" } } }`) | accepted; only the last is emitted, where its member begins | error |
| a brace-enclosed list with elements (`{ { 1, { 'a' } } }`) | "initialization of flexible array member in a nested context" | error |
| an array of such objects, or an array member of a union beside an accepted one (`union { struct A a; struct A v[1]; } u = { .v[0] = { 1, "text" } }`) | the same error | error |
| an automatic object | "non-static initialization of a flexible array member" | error |
| a structure that members follow (`struct { struct A a; int n; }`) | accepted, and the string overwrites what follows (the assembly has a negative `.zero`) | error |
| a flexible array member directly in a union | error in GCC 14 ("flexible array member in union"), accepted from GCC 15 | accepted |

Under the GCC identity bcc accepts the rows GCC accepts, with two deliberate
differences:

- **A structure that members follow is refused**, where GCC writes the string
  over them. Whether members follow is decided on the path the initializer
  takes: in `union { struct A a; struct { struct A inner; int after; } b; }`,
  `.a` may take a string and `.b.inner` may not.
- **The symbol's size covers the string.** The object gets the larger of its
  type's size and the end of the string the last initializer leaves, so the
  symbol covers the bytes GCC emits past it. GCC allocates none of them when
  the object's image is all zero (`{ .a.b = { "" } }` is `sizeof` bytes of
  `.bss`); bcc keeps the terminator.

GCC emits no bytes for a subobject of size zero, so it drops a string for a
nested member below one, and bcc does too: in
`struct O { char h; struct S { char z[0]; char a[]; } s; } x = { .h = 1, .s.a = "abc" };`
`x` is the one byte of `h` in both (GCC 13.3 and 14.2), and the member has no
elements. A differential probe of 647 generated initializers of the shapes
below with a zero-length array before the member, or a one-byte member before
the structure, found no difference in the emitted bytes of the 201 both
accept; in 11 of them, whose string was dropped, GCC keeps the all-zero
object in `.data` where bcc places it in `.bss`. Initializers where GCC's brace
elision keeps an element for a zero-length array inside it ("excess elements
in array initializer", then the string for that array) were left out: bcc
moves on to the next member.

The bytes and `sizeof` are otherwise GCC's: a differential probe of 13,520
generated initializers (nesting to three levels, anonymous members, arrays,
trailing members, unions of several such members; braced, brace-elided,
designated, repeated and overriding designators, optional braces, empty, wide
and concatenated strings; file scope, `static` locals, `const` and
thread-local objects) found no other
difference in what is accepted, in the emitted bytes, or in program output
on the interpreter, LLVM and native arms. Under the other identities every
row but the last stays an error. A flexible array member directly in a union
is accepted under every identity, as before. A designator into the elements
of the object's own member (`struct A a = { .b[0] = 'q' }`), which GCC
accepts, stays Clang's error under every identity.

Neighbouring behaviours follow GCC 13.3 and 14.2 under every identity, for
`union I { struct A a; int n; char r[16]; };`:

- **A static copy keeps its union's member.** GCC folds a copy into the
  object's constant, so selecting another member of a union a copy
  initialized replaces the copied bytes:
  `struct { union I i; } o = { .i = (union I){ .n = 11 }, .i.a.b = "abc" };`
  leaves `o.i.a.a` 0; the same member keeps them. Clang refuses such a static
  initializer ("cannot compile this static initializer yet"). An automatic
  object keeps the copied bytes for any member, as Clang does; GCC there
  drops the whole earlier expression once a designator reaches inside it, for
  a structure too, which bcc does not model.
- **Object sizes of subobjects (GCC's identity).** `__builtin_object_size`
  and `__builtin_dynamic_object_size` in modes 1 and 3 follow GCC 14: the
  closest subobject of a pointer held in a variable or passed to an inlined
  function is found once optimized (`--opt=bcc`), a trailing array reached
  through a pointer is flexible as `-fstrict-flex-arrays[=N]` (`=0`, the
  default, to `=3`; the bare option is 3, `-fno-strict-flex-arrays` is 0)
  and a member's `strict_flex_array (N)` decide, and a smaller allocation
  bounds a member. Without optimization, as GCC `-O0`, pointer
  arithmetic on an address leaves modes 1 and 3 unknown; bcc answers what
  GCC `-O0` leaves unknown through variables and inlined calls. bcc does not copy GCC answers that break the bound their mode
  promises: mode 3 of a member past its declared bytes, mode 1 of 0 for
  a pointer moved out of its subobject (`container_of`), and `strndup`'s
  size one byte short for an unterminated source (`middle-end.md`,
  "Subobjects under GCC's rules").
  Under Clang's identity the option sets the same levels, which only
  `__builtin_object_size`'s trailing-array rule reads.
- **Static object-size bounds (GCC's identity).** With optimization, a
  static `__builtin_object_size` of a pointer moved by a runtime offset or
  by a loop is bounded as GCC 15 bounds it (`middle-end.md`, "Ranges"),
  and the copies `strdup` and `strndup` make of a string that is not
  constant have at least one byte; Clang's identity leaves these unknown,
  as Clang does. Both identities follow `memcpy`-like calls to the
  destination they return and size copies of constant strings.
- **Object sizes of allocations (both identities).** GNU `alloc_size`
  sizes the object a call returns for `__builtin_object_size` and
  `__builtin_dynamic_object_size`, through a function, a pointer or member
  declared with it, or a typedef of either (GCC reads it from the function
  type; Clang only from a function), and the dynamic builtin computes
  `calloc`'s runtime product. A product that overflows, or a size above
  `PTRDIFF_MAX`, answers unknown, where GCC answers the wrapped number.
  Under Clang's identity mode 3 stays 0, as Clang answers it. Pointer
  parameters are not sized from `access` attributes or array bounds, as
  GCC 14's dynamic builtin sizes them, since those bound the access and
  not the object (`middle-end.md`, "Object sizes").
- **Object sizes of a flexible array member.** A pointer into the member of a
  declared object is bounded by the object in every mode of
  `__builtin_object_size` and `__builtin_dynamic_object_size`: by the storage
  through the initializer's elements for the object's own member (as in GCC
  and Clang, whose mode 3 keeps the member's size, none), and by the object's
  type for a nested member: `union I u = { .a = { 1, "abc" } };` answers 12
  for `u.a.s`. The object's own member is its last, of incomplete array type;
  a nested member that begins where the last member does stays nested:
  `x.s.a` of `struct O { char h; struct S { char z[0]; char a[]; } s; } x`
  answers 0. A decayed row of the member, `z.s[1]` of
  `struct { int n; char s[][4]; } z`, is bounded by the object too, as GCC
  answers it (8 for three rows); the elements of a row, `&z.s[1][1]`, by the
  row. Under Clang's rules mode 3 keeps the row's size (4) where Clang
  answers 0.
- **A cast to a union selects GCC's member.** A static copy of a cast to a
  union selects the member GCC initializes: the first whose type, qualifiers
  and typedefs aside, is the operand's and that is not a bit-field narrower
  than its declared type, which has a type of its own in GCC.
  `.u = (union U)0x11223344u, .u.b = 1` for `union U { unsigned b:1; unsigned n; }`
  selects `n` and then `b`, which replaces the cast's bytes: `u.n` is 1, as in
  GCC 13.3 (and Clang 23, which drops the cast once a designator reaches
  inside it). Under Clang's identity the cast selects `b`, as Clang's cast
  does, so `b` keeps the cast's bytes and `u.n` stays `0x11223345`; bcc does
  not model Clang's dropping of the cast.

## Variably modified members (2026-10-31)

GCC accepts a structure or union member of variably modified type in block
and prototype scope (`struct s { int a; int b[n]; int c; };`) and lays the
record out at run time when its declaration is reached: `sizeof`, the
offsets of the members after the variable one, copies and arrays of the
record all read the bounds evaluated there. 19 of GCC 15.2's C torture
tests use them (8 under `execute/`, 11 under `compile/`; found with
Clang's "fields must have a constant size" error), with more in
`gcc.dg`.

bcc's lowering maps every record to an IR aggregate of constant layout, so
it has no run-time record layout yet. Under the GCC identity, semantic
analysis now accepts these members where GCC does, as it accepts other
unmodeled types, and lowering refuses any declaration, expression or `asm`
operand that needs it, pointer arithmetic on a pointer to it included,
with "not yet supported by lowering: structures with variably modified
members", instead of reporting a constraint violation GCC does not have.
The record's type is variably modified, as GCC's `C_TYPE_VARIABLE_SIZE`
makes it, so what GCC rejects for a variable-sized type is rejected for it:
an initializer or compound literal of it, a `static` or `extern` object, a
function returning it, a jump or `switch` into the scope of an object of
it or of a pointer to it, and a `_Generic` association naming it. An array
of pointers to it (or to a VLA) has a constant size and may be initialized,
as in GCC; bcc used to reject `int (*a[2])[n] = {0, 0};`. Its members are
not modeled, though: `-fsyntax-only` accepts uses GCC rejects, such as a
member it lacks (`s.zz`), or the record as an arithmetic, scalar or
assignment operand (`s + 1`, `(int)s`, `s ? 1 : 0`, `s = 5`); code
generation then refuses them by name. At file scope GCC rejects them ("variably modified 'a' at file
scope"), and so does bcc. The Clang and clang-cl identities report
"fields must have a constant size" for every such member, as Clang does in
every scope; TCC and MSVC keep the C99 §6.7.5.2p2 error.

Of those 19 torture tests under `--compiler-identity=gcc`, all pass
analysis; 15 are refused by name at lowering, and the other 3 compile
because nothing of their records is lowered (`920501-16.c` only declares
the type, `pr77754-6.c` only names a pointer to it in a prototype, and
`20050801-2.c` uses it in an inline definition that is not emitted). One
(`pr39394.c`, an `asm` memory operand of the type) used to end in an
internal error, because analysis retains no `asm` facts for an unanalyzed
operand; lowering now refuses such an operand by its type, which also fixes
the same internal error for `_Decimal32` and other unmodeled operand types.

**Run-time layout (2026-11-02).** These records are now laid out and
lowered as GCC lays them out (`middle-end.md`, "GNU records with members
of variable size"); the paragraphs above describe the state before. The
record is modeled: its members are typed, so a missing member or the
record as an arithmetic, scalar or assignment operand is the constraint
error GCC reports. Its bounds are evaluated where the declaration or type
name that defines it is reached, once for all its declarators (GCC
evaluates `struct s { char b[n]; }` before a later `n++`). `sizeof`,
`offsetof` (with run-time indices too), member access, copies, arrays of
and pointers to the record, records nested in records, unions, and passing
one through `...` (`va_arg` of its type) work on every back end; a
record passed by value travels by invisible reference, as GCC passes it.
A record whose only variably modified member is a pointer to a VLA has a
constant layout and may be initialized, as in GCC. A result of such a type,
which only a nested function can have, is returned in memory the caller
allocates. Refused by name ("this use of a structure or union with a
member of variable size"): a volatile copy and an `asm` operand of it; under
Microsoft record layout (the Windows targets, or `ms_struct`) the record
stays unmodeled and is refused as "structures with variably modified
members in Microsoft record layout".

## Type inference: C23 `auto` and GNU `__auto_type` (2026-10-31)

An object declared with C23 `auto` and no type specifier, or with GNU
`__auto_type` (every mode; GCC and Clang accept it in C89 too), takes the
type of its initializer after lvalue conversion and array and function
decay, qualified by the declaration's qualifiers (C23 §6.7.10p2): `const
auto k = c;` is `const int` for an `int` or `const int` `c`, `auto s =
"ab";` is `char *`, and `auto f = g;` a pointer to `g`'s type. A lone
`auto` is no storage-class specifier, so a file-scope `auto a = 3.5;` has
external linkage; `static`, `extern`, `register` and `_Thread_local` keep
their meaning beside it. Semantic analysis types the initializer before it
binds the object, then binds and initializes it as an ordinary declaration,
so every back end (the interpreter, LLVM, native and wasm32) lowers it
without change; the macros the GCC manual shows, such as
`({ __auto_type _a = (a); __auto_type _b = (b); _a > _b ? _a : _b; })`,
evaluate each argument once. Variably modified types keep their run-time
bounds (`__auto_type p = &vla;` reads the bound evaluated at `vla`'s
declaration), and complex, vector, `_BitInt`, `_Float16` and `__float128`
operands give those types; `_Float16` arithmetic gives `_Float16`, whatever
precision computes it.

The constraints and C23's implementation-defined forms follow the claimed
compiler, as GCC 13.3, GCC 15's `c-parser.cc` and Clang 23 behave:

| Declaration | GCC | Clang |
| --- | --- | --- |
| no initializer, or a braced one | error | error |
| more than one declarator | error at the second | each deduced; error if they differ |
| `*p`, `(*f)(int)`, `(*a)[3]` declarators | error ("plain identifier") | deduced through the derivations; error if the initializer does not match, an unsized `[]` matching only an unsized array |
| `auto __auto_type x = 1;` in C23 | `auto` is a storage class | error |
| array or function declarator | error | error |
| the name in its own initializer | C23 `auto`: error; `__auto_type`: the outer declaration | error for both |
| a bit-field member access, parenthesized or not | `__auto_type`: error; C23 `auto`: the bit-field's own type (refused by lowering) | error for both |
| another operand of a bit-field's type: `(0, s.b)`, `(s.b = 1)`, `++s.b`, `s.b++`, `({ s.b; })` | the bit-field's own type (refused by lowering) | its promoted type, usually `int` |
| an `_Atomic` operand | atomic dropped | `_Atomic` kept |
| a tag declared in a C23 `auto` initializer | error | accepted |
| C23 `auto` redeclaring a name of the same scope | error | error |
| `__auto_type` redeclaring one | ordinary redeclaration rules | ordinary redeclaration rules |
| in a parameter, member, type name, typedef or function definition | error | error |
| `auto` with another storage class and a type specifier | error | error |

Unit tests in `semantic_analysis/tests/inference.rs` pin each row under
both identities; `sema-auto-type-{gcc,clang}` render the diagnostics, one
per error the compiler reports for the same source. The
`auto_type.c` (GNU17) and `inferred_auto.c` (GNU23) programs in
`tests/integration/identity_programs.rs` run under both identities on every
arm, wasm32 included, and print what GCC 13.3 and Clang 23 print.

Deviations and limits:

- `constexpr auto` infers its type and is a named constant like any
  `constexpr` object.
- GCC types a C23 `auto` object inferred from a bit-field with the
  bit-field's own type (`sizeof` 1 for a 2-bit field), which lowering
  refuses ("types inferred from bit-fields"); GCC 13 and 15 agree.
- Clang's `-Wauto-decl-extensions` pedantic warning for a deduced pointer or
  function declarator is not reported: the extension policy has no feature
  bit left for it.
- A file-scope `register auto` is an error under both identities; GCC 13
  accepts it without a diagnostic.
- Clang keeps the shadowing name visible inside a `__auto_type` initializer
  for typedef lookup too (`__auto_type T = (T)1;` is a syntax error there);
  bcc's parser follows GCC and publishes the name after the initializer
  under both identities.
- GCC 13 has no `_BitInt`; GCC 14 and later infer it as Clang does.
- Clang 23 reads C23 `auto` followed by a typedef name as an inferred
  declaration of that name (`typedef int T; auto T x = 1;` is an error, and
  `auto T = 1.0;` declares `T`), and rejects `auto _Atomic x = 1;` while it
  accepts `_Atomic auto x = 1;`; bcc's parser takes the typedef name as the
  type under both identities, as GCC does, and accepts both `_Atomic`
  orders.
- An attribute after the declarator (`auto x __attribute__((unused)) = 1;`,
  `auto x [[maybe_unused]] = 1;`) used to be misread as an unknown type name
  followed by a declarator; after a storage-class specifier the identifier
  is now the declarator, as in GCC and Clang.

## C23 `constexpr` objects (2026-11-02)

A `constexpr` object is an ordinary object whose type is implicitly
`const` (an array's elements are) and which has internal linkage at file
scope; at block scope it is automatic unless `static` is also given, and
lowering stores it as any `const` object with its initializer (C23 §6.7.2p16-17).
`named_constants.rs` checks its initializer against §6.7.2p5-6: every value
it stores is a constant of the kind its subobject asks for (an integer
constant expression for an integer, an arithmetic constant expression for
a floating type, a null pointer for a pointer, a named constant or
`constexpr` literal for a copied structure or union) and converts to that
type without changing value, a signaling NaN keeping its type; no member,
recursively, is atomic, volatile or restrict-qualified, and the type is not
variably modified. A `constexpr` compound literal is checked the same way.

Its name, a `.` member of it (through copies of whole structures, only for
a union's initialized member, and for a bit-field with the value of its
width) and a `constexpr` compound literal are
named constants (§6.6p7, p13-15): they designate a subobject of the named
constant's initializer, whose plan gives a scalar one its value. An integer
one is an integer constant expression operand, so `constexpr int n = 4;
int a[n];` declares an ordinary array, and `static_assert`, case labels,
bit-field widths, `alignas`, designators and enumerators take them; any is a
constant in a static initializer, a structure one copied from its
initializer's bytes. A null pointer named constant is no null pointer
constant (§6.6 footnote 118). Lowering still evaluates a named constant as
an object, so its address may be taken.

The constraints are checked against GCC 14.2's `cc1` and Clang 23 with the
`gcc.dg/c23-constexpr-*.c` tests: under the GCC identity bcc reports an
error on exactly the lines GCC 14 does in each of them. The identities
differ where the compilers do:

| Form | GCC | Clang |
| --- | --- | --- |
| `(int) d` for a floating named constant `d` | integer constant expression operand (§6.6p8) | folded with `-Wgnu-folding-constant` |
| integer object initialized by `(int)(double)1.0` | error (not an integer constant expression) | accepted (an integer constant) |
| a narrow string's elements | read as `char`, so `-funsigned-char` matters | read as `signed char` whatever `char` is |
| a complex initializer that rounds | error | accepted |
| a bit-field initializer its width cannot hold | error | accepted, the member reading the truncated value |
| a `constexpr` compound literal | named constant | error, as Clang parses no storage class in a compound literal |
| more than one declarator, the name in its own initializer, a same-scope redeclaration, a tag declared in the declaration or initializer (C23 §6.7.1p12, implementation-defined) | error | accepted |

Under both identities `constexpr` beside `extern` or `typedef`, a repeated
`constexpr`, `constexpr` on a function, a parameter or an empty declaration,
a missing initializer and `auto` with `constexpr` and a type specifier are
errors; before C23 `constexpr` is no keyword, as in GCC and Clang.

Deviations:

- Clang 23 folds an element of a `constexpr` array read with a constant
  index (`arr[1]`) with `-Wgnu-folding-constant`; bcc reads no element, as
  GCC does, and reports a non-constant expression under both identities.
- Clang 23 warns when a bit-field takes a value its width truncates
  (`-Wbitfield-constant-conversion`); bcc does not.
- Clang 23 reports `static const int v; constexpr const int v = 1;` as a
  non-static declaration following a static one, although it gives the
  object internal linkage; bcc accepts it under the Clang identity.
- bcc's diagnostics have their own wording; GCC's and Clang's messages
  differ from each other too.

## Compound-literal storage classes (2026-11-02)

A C23 compound literal's storage-class specifiers declare its object as
`SC typeof(T) ID = { IL };` would in the literal's scope (C23 §6.5.3.6p4-7):

| Specifiers | File scope | Block scope |
| --- | --- | --- |
| none, `constexpr` | static | automatic |
| `static` (with `constexpr` too) | static | static: one object, initialized once before the program starts, keeping its value between evaluations |
| `thread_local` with `static` | thread | thread |
| `thread_local` alone | thread | error, as for a declaration (§6.7.2p3) |
| `register` | error (§6.9p2); a file-scope `register` object with a register for its assembler label is a GNU global register variable instead | automatic; neither `&` nor an array's conversion to a pointer takes its address |
| `typedef`, `auto`, `extern` | error | error |

A static literal's initializer must be constant, as a static object's is,
and its address is an address constant; a thread-local literal's address is
not (C11 §6.6p9). A modifiable static or thread-local literal in an inline
definition of a function with external linkage breaks C99 §6.7.4p3 as a
static object there does; a `const` one does not. Lowering gives a
block-scope static literal an internal global, and a thread-local one a
thread-local global, like a file-scope literal's; GCC 14 accepts and runs
`gcc.dg/c23-complit-*.c` the same way, and bcc reports an error on every
line GCC 14 does there except one. GCC still subscripts a `register`
array, literal or object, which Clang rejects with the conversion; bcc
follows each identity. Under the Clang identity a storage-class specifier
in a compound literal is an error, as the bundled Clang parses none.

Deviations:

- GCC rejects a repeated `thread_local` in a literal (`(static
  thread_local thread_local int){0}`) as in a declaration; bcc warns, as
  Clang does for a declaration.
- GCC reports a `register` array's conversion at the start of the
  function that contains it; bcc reports it at the operand.

## Exceptional integer constants (2026-11-07)

C99 §6.6p4 makes a constant expression that overflows or divides by zero a
constraint violation, and plain bcc refuses one with `ConstantOverflow`. Both
compilers fold most of them with a warning, so `--compiler-extensions`, which
only the GNU personalities pass, turns on `exceptional_constants.rs`; the
identity could not tell, since plain bcc has Clang's. Values were measured with
GCC 13.3 (running programs) and GCC 14.2's `cc1` and Clang 23.1:

| `int x = E;` | GCC | Clang |
| --- | --- | --- |
| `2147483647+1` | -2147483648, `-Woverflow` | -2147483648, `-Winteger-overflow` |
| `(-2147483647-1)/-1`, `%-1` | -2147483648, 0, `-Woverflow` | -2147483648, 0, silently |
| `1<<40`, `1u<<32`, `(char)1<<40` | 0 | -2147483648 (count clamped to width - 1) |
| `1>>40`, `-1>>40` | 0, -1 | 0, -1 |
| `1LL<<64` | 0 | -9223372036854775808 |
| `1<<-1`, `1>>-1` | not constant | 0, 2 (shifts the other way) |
| `-1>>-1`, `0<<-1` | -1, 0 (the operand decides) | -2, 0 |
| `1<<(1LL<<33)` | 1 (the count converts to `int`) | -2147483648 |
| `1/0`, `1%0` | not constant | not constant |

What each context makes of a value:

| Context | GCC | Clang |
| --- | --- | --- |
| Static initializer | any value; under `-pedantic` "overflow in constant expression" or "initializer element is not a constant expression" | any value |
| Enumerator, `case`, `_Static_assert`, bit-field width | any value; under `-pedantic` the overflow report, or "... is not an integer constant expression" in the context's words | any value; under `-pedantic` `-Wgnu-folding-constant`, but not for a `case` |
| Array bound | only a wrapped value that is negative stays a constant, and is refused; anything else is variable length, so an error at file scope | folds with `-Wgnu-folding-constant` in every scope, except a minimum over -1, which is variable length |
| `_Alignas`, `_BitInt` width | only arithmetic that wrapped; a shift or comparison is no constant | any value, except `_Alignas` of a minimum over -1 |
| Code | the folded value | a wrapped value; poison from an undefined shift or minimum over -1, which reads as any value there, and bcc reads 0 |

GCC's result stays a constant through arithmetic and conversions, but a
comparison, `!`, `&&`, `||` or `?:` makes it what its parser no longer reads as
one (`ConstantFolding::Wrapped` against `Undefined`). A shift into or past the
sign bit (`1<<31`, `-1<<1`) is such a value too from C99 on, and a plain
integer constant expression before it; Clang keeps `1<<31` as one, and its
`-1<<1` wraps.

Warnings follow the same split as the compilers' own code paths. GCC warns as it
parses an operator, unless the operand is under `sizeof`, `_Alignof`, `typeof`,
a `_Generic` controlling expression or an association of another type, or is
what a constant `&&`, `||` or `?:` skips; unreachable code still warns. Clang
reports shift counts and zero divisors with `DiagRuntimeBehavior`, so not in a
constant context or in code it can tell is unreachable, and in a function after
what it reports at once, as the function ends (`semantic-analysis.md`,
"Unused entities and values"), and overflow from a
single evaluation of each full expression (`Sema::CheckForIntOverflow`), so
that `y ? 2147483647+1 : 0` says nothing and `y + (2147483647+1)` does. The
groups are `-Woverflow` (GCC), `-Winteger-overflow` (Clang),
`-Wshift-count-overflow`, `-Wshift-count-negative`, `-Wshift-overflow` (GCC
prints `-Wshift-overflow=`), `-Wshift-negative-value`, GCC's
`-Wdiv-by-zero` and Clang's `-Wdivision-by-zero`, which also answers to
`-Wno-div-by-zero`. `-Wno-overflow` does not reach Clang's warning.

`-Wshift-negative-value` differs most. Clang's is on by default and needs a
constant count. GCC's ("left shift of negative value") is off by default,
and `-Wextra` enables it from C99 on, before or after the standard option
(`c_common_post_options` in GCC's `c-opts.cc`). `-Werror=extra` enables
`-Wextra` and so the warning, which stays a warning, and the last of
`-Wextra`, `-Wno-extra` and `-Werror=extra` decides. The other options
`-Wextra` holds (`-Wsign-compare`, `-Wempty-body`,
`-Wmissing-field-initializers`, `-Wtype-limits`, `-Wimplicit-fallthrough=`
and, with `-Wunused`, the parameter warnings) become errors under `-Werror=extra` unless a form of
their own came first, and a later `-Wno-error=` of one takes that back;
`-Wno-error=extra` reaches none of them. Clang's `-Werror=extra` and
`-Wno-error=extra` set each option of its group as the option's own forms
do, and its `-Wextra` holds no `-Wempty-body`. Its own option, `-Werror=` or
a pragma naming it enables it in C90 too, while a pragma naming `-Wextra`
does not reach it. GCC warns at the operator whatever the count
(`-1 << x`), when the left operand is a negative integer constant of a type
that does not wrap. A comma operand, `-fwrapv`, unevaluated operands and an
operator a system header spells are silent, and `__extension__` does not
silence it. GCC also warns of a statement expression such as
`({ -1; }) << 1`, which bcc does not fold. Only GCC's identity reports it
this way; TCC's and MSVC's report no negative left shift.

Known differences that remain: `1LL<<(1ULL<<63)`, a 64-bit left operand with
that count, is no constant under GCC and 1 here; Clang's code shifts
`1<<(1LL<<33)` by the low bits of the count, where bcc reads 0; GCC's second
"overflow in constant expression" on `1?(2147483647+1):2` under `-pedantic`,
Clang's `-Wgnu-folding-constant` on `_Alignas` under `-pedantic` and on a
`__builtin_choose_expr` operand it does not select are not reproduced; Clang's
silence in the body of `while (0)` is not, since bcc's unreachable-code model
does not cover it; a `case` label's `?:` warns under Clang's overflow check here
but not there; Clang's refusal of `struct { int b : 4; } t = { 1 << 40 };` is
not modeled; and
`int *p = (int *)(2147483647 + 1);` keeps a false `-Wint-to-pointer-cast`.

## Implicit fallthrough (2026-12-07)

`-Wimplicit-fallthrough` warns about a `case` or `default` label that the code
before it can fall into (C99 §6.8.4.2; the `fallthrough` attribute is C23
§6.7.13.6). Each identity enables and words it as its compiler does;
[semantic-analysis.md](semantic-analysis.md#implicit-fallthrough) describes
the two analyses.

| | GCC | Clang |
| --- | --- | --- |
| Enabled by | `-Wextra`, `-Wimplicit-fallthrough`, `-Wimplicit-fallthrough=1` to `5`, `-Werror=extra`, `-Werror=implicit-fallthrough`, `-Werror=implicit-fallthrough=1` to `5` | `-Wimplicit-fallthrough`, `-Weverything`; not `-Wall` or `-Wextra` |
| Disabled by | `-Wno-implicit-fallthrough`, `-Wimplicit-fallthrough=0` or `-Werror=implicit-fallthrough=0`, before or after `-Wextra`; `-w` | `-Wno-implicit-fallthrough`, `-w` |
| Level | `=N` says which comments count: any at 1, `falls?[ \t-]*thr(ough\|u)` at 2, the listed spellings at 3 and by case at 4, none at 5. The last option that names the warning sets it: the unnumbered forms and `-Wextra` (when no option of its own does) give 3, `-Werror=implicit-fallthrough=N` gives N, and `-Wno-error=implicit-fallthrough=N` names a level without setting one | none; `=N` is an unknown warning option |
| Tag | `[-Wimplicit-fallthrough=]`, `[-Werror=implicit-fallthrough=]` | `[-Wimplicit-fallthrough]`, `[-Werror,-Wimplicit-fallthrough]` |
| Words | `this statement may fall through` at the statement, `note: here` at the label | `unannotated fall-through between switch labels` at the label, with the notes `insert '__attribute__((fallthrough));' to silence this warning` (`[[fallthrough]];` from C23) and `insert 'break;' to avoid fall-through` |
| Annotation | `__attribute__((fallthrough));`, `[[fallthrough]];`, `[[gnu::fallthrough]];`, or a comment | the same statements; `[[clang::fallthrough]]` is unknown in C, and no comment counts |
| Misplaced statement | warning `attribute 'fallthrough' not preceding a case label or default label`, under no option; outside any `switch`, the error `invalid use of attribute 'fallthrough'` | errors `fallthrough annotation does not directly precede switch label` and `fallthrough annotation is outside switch statement` |
| `-fsyntax-only` | says nothing: the middle end gives the warnings | unaffected |
| Certainty | warns only where bcc's model of GCC's lowering is certain: may miss a warning GCC gives, never gives one GCC does not (a deliberate deviation) | follows Clang's graph |
| Partly annotated functions | no such option | `-Wimplicit-fallthrough-per-function` alone warns only in a function that has a `fallthrough` statement |

The GCC identity deviates from GCC on purpose. GCC enables the warning with
`-Wextra`, so a warning GCC does not give would fail a `-Wextra -Werror` build
that GCC accepts, while a missed one loses only the diagnostic. bcc models the
statement sequence GCC's gimplifier leaves, and where that sequence rests on a
step it only approximates (folding beyond integer constant expressions,
conditional expression statements whose operands GCC may fold or drop, calls
that do not return inside an expression, calls of `const` and `pure`
builtins, GNU builtin forms, statement expressions with more than
declarations and expression statements, and the `break` GCC drops after a
statement that cannot fall through), the label after it stays quiet unless
plain statements follow. On the generated and torture corpora this leaves no
warning GCC 14.2 does not give; the cost is a share of GCC's warnings in
code built from those constructs, while `case 0: g(); case 1:`, `if (c)
g();`, loops and calls of ordinary functions warn as in GCC
([semantic-analysis.md](semantic-analysis.md#implicit-fallthrough)).

`#pragma GCC diagnostic` and `#pragma clang diagnostic` name the option as any
other, read at the statement GCC reports and at the label Clang reports; a
pragma naming `-Wextra` reaches it in GCC. GCC's pragma may name the option
with a level (`"-Wimplicit-fallthrough=2"`), which classifies the warning at
the places after it. The comments that count are those of the command line's
level, and none when the command line left the warning off. A `warning` or
`error` pragma that names the option also sets its value (3 for the unnumbered
form; a `-Wextra` pragma gives 3 while no option of its own set one), which
`push` and `pop` do not restore and which GCC reads only once the unit has
ended: when the last value is 0, no label of the unit warns, so `error
"-Wimplicit-fallthrough=0"` silences the functions before it too. GCC reads
the pragma's value as its command line's (decimal or `0x` digits), checks no
range but that of an `int`, and keeps the value in one: `=256` and
`=99999999999999999999` turn the warning on, `=9223372036854775808` off, and
a value that is no number, an empty one or one above `INT_MAX` is an error at
the pragma's `GCC` that leaves the pragma without effect; `ignored` reads no
value. Only a pragma that names the option or `-Wextra` makes the GCC
identity look at a function the command line left the warning off in. A system header's labels
are quiet unless `-Wsystem-headers` asks for the warnings of system headers,
as it does for every warning under both identities. GCC's misplaced-statement
warning is a `pedwarn` with no option: `-Werror` makes it an error tagged
`[-Werror]`, and `-pedantic-errors` an error.

A comment counts for GCC wherever its mark reaches the label's first token:
through a macro's replacement list or argument, a `##` whose left operand
carries it, and an included file's own first label, but not across the end of
a file or a directive. An annotation's form is checked as each compiler checks
it: GCC warns of `__attribute__((fallthrough(1)))` (`-Wattributes`) and still
takes it, ignores the attribute on a declaration, after a user's label, and in
`[[fallthrough]];` as the body of an `if` or a loop; Clang rejects arguments
and the attribute on a declaration or after a user's label. The command line
takes any spelling GCC reads of a level from 0 to 5 (`03`, `0x3`); the `gcc`
driver personality rejects any other level as GCC does.

## An address's truth in a constant (2026-11-07)

An object or function has a non-null address (C99 §6.3.2.3p3), so what its truth
decides is known without a link. `_Bool b = &g;` is an address constant
converted by §6.3.1.2p1, and every mode stores it, without a relocation. The
other forms are §6.6p10's latitude, so `--compiler-extensions` turns them on
(`semantic_analysis/address_truth.rs`), as it does exceptional constants: `!&g`,
`&g ? 1 : 2`, `&g == 0`, `&g && 1`, `!f`, `(a + 1) != 0`, `"x" == 0` and
`(void *)0 ? 1 : 2`, in a static initializer and in an enumerator, `case`,
`_Static_assert` or bit-field width, with `-pedantic`'s report of a value that is
no integer constant expression. Measured against GCC 14.2 (13.3 for values)
and Clang 23.1:

| | GCC | Clang |
| --- | --- | --- |
| `_Bool b = E;` | `&g`, an array or function, `a + 0`, through pointer casts | any address, `&a[1]`, `a + 1`, `"x"`, `(long)&g` |
| A weak entity | known if this unit defines it (`_Bool b = &g;`, `!&g`), but not to `==`; refused if only declared | refused |
| `(long)&g != 0`, `&g > 0` | folds | refused |
| Array bound | variable length | folds with `-Wgnu-folding-constant` |
| `_Static_assert(&g, "x")` | refused | accepted |
| An automatic or thread-local object | known, since only its truth is read | same |

Known differences that remain: GCC refuses a second conversion of the same
symbol to `_Bool` in one unit (`_Bool a = &g; _Bool b = &g;`, "not computable at
load time"), which looks like an accident of when it creates the symbol, and bcc
accepts it; GCC's `int a[!&g + 1];` at file scope is a warning, where bcc reports
its usual variably modified error; Clang's `-Wtautological-pointer-compare` is
not reproduced; and in function code bcc still references the symbol, so that
`if (&g)` or `_Bool n = &g;` needs `g` defined where both compilers fold it away.

## `-pedantic` under a personality (2026-11-07)

bcc's own `-pedantic` reports every extension. GCC and Clang do not, and each
refuses some of what bcc takes, so `--compiler-extensions` follows them.
`CompilerConfiguration::silent_extension` lists what goes unreported and
`semantic_analysis/compiler_parity.rs` holds what only the compiler a personality
stands in for says. Measured on GCC 14.2 and Clang 23.1 at `-std=c89`, `c99`,
`c11`, `gnu89`, `gnu17` and `c23`:

| Program | GCC | Clang |
| --- | --- | --- |
| `#foo` in an active group | refused | refused |
| `#assert`, `#unassert` | reported, then ignored; without `-pedantic`, `-Wdeprecated` (2026-12-18) | refused |
| `#import` | includes a header once; reported as an extension, and without `-pedantic` under `-Wdeprecated` (2026-12-18) | includes a header once, silently |
| `#elifdef` before C23 | ISO modes: an invalid directive. `gnu` modes: reported only if the group is taken | accepted, reported |
| `#embed` | refused, until GCC 15 | accepted |
| `for (int i...)` before C99 | refused | reported |
| `int a[] = {};` | refused, only while GCC's `pedantic` flag is set: accepted silently without `-pedantic` and inside `__extension__` (a marked declaration or an enclosing operand); a pragma that silences `-Wpedantic` leaves it refused | reported |
| `_Decimal64` and its kin | reported before C23 | refused |
| A comma in an enumerator, `case`, `_Static_assert`, bit-field or file-scope bound | refused | folds, reported |
| `int x = (1,2);`, `(1,2)+1` | reported; from C99 refuses the second. Refuses both where the `pedantic` flag is clear (without `-pedantic`, inside `__extension__`), where the initializer's type is not the object's (`long x = (1,2);`), and in a braced list ([`__extension__`](#__extension__) has the rules) | accepted |
| `__float128` | silent | silent |
| `__COUNTER__`, an empty macro argument, `, ## __VA_ARGS__` | silent | reported |
| `$` in an identifier | reported only before C99 | reported |
| `typeof`, `__VA_OPT__`, hex floats, `inline`, an omitted `...` argument | silent in a `gnu` mode | reported |
| `//` in `gnu89` | reported | silent |
| `struct { int x; };`, `int;` | warns by default, with no option (its `-Wmissing-declarations` is an external definition without an earlier declaration) | warns by default, `-Wmissing-declarations` |
| `__FUNCTION__`, `__PRETTY_FUNCTION__`; `__func__` before C99 | reported | silent |
| `# 5 "f.c"` outside preprocessed input | reported | reported |
| `'ab'` | `-Wmultichar` | `-Wmultichar`; not `'abcd'` |
| A variable length array before C99 | reported | reported |
| `sizeof(void)`, `sizeof(f)` | reported | reported |

A reported extension keeps bcc's words (`'inline' is a C99 extension
[-Wpedantic]`) unless this document or `exceptional_constants.rs` quotes the
compiler's. `void f(void) { int a = {}; }` already compiled under both before
this work, so the entry for it in the original probe no longer applied.

Known differences that remain: `-Woverflow` and `-Wconstant-conversion` on an
implicit conversion such as `int x = 2147483648;`; `-Wmultichar` in a `#if`, and
GCC's and Clang's other words for a constant of more than four characters; GCC's
`int x = L'ab';`, which bcc refuses as Clang does; `_Decimal64 d = 1.0dd;`, whose
constant bcc refuses under the Clang identity as Clang does, though before
C23 it only reports the type, which Clang refuses (under the GCC identity bcc
compiles it and reports `_Decimal64` before C23 as GCC does; checked
2026-12-12); Clang's `-Wunused-value` on a comma, which #284 adds; and its `-Wdeprecated-non-prototype`.

## Math builtins in constant expressions (2026-12-12)

GCC folds a math builtin whose arguments are constants when every argument
is finite and the correctly rounded result (MPFR's) is finite, so
`static double d = __builtin_cbrt (27.0);` compiles; GCC 15's
`torture/float{16,32,64,128,32x,64x}-builtin` tests initialize statics
that way. Clang 23 folds none of them ("initializer element is not a
compile-time constant"), and bcc's Clang identity keeps refusing them.

Under the GCC identity bcc folds the `__builtin_` spellings
(`builtins/math_folding.rs`) only where the mathematical result is exact
and representable in the result's format, so that the value is GCC's in
every rounding mode: `f(±0) = ±0` for `asin`, `asinh`, `atan`, `atanh`,
`sin`, `sinh`, `tan`, `tanh`, `erf`, `expm1` and `log1p`; `f(±0) = 1` for
`cos`, `cosh`, `exp`, `exp2` and `erfc`; `f(1) = +0` for `acos`, `acosh`
and `log`; `exp2` of an integer, `log2` of a power of two, `log10` of a
power of ten; `cbrt` and `sqrt` of an exact cube or square; `logb`,
`ilogb`; `tgamma` of a positive integer whose factorial fits; `trunc`,
`floor`, `ceil`, `round`, `roundeven`, `lround`, `llround`; `atan2(±0, x)`
for `x > 0` or `+0`; `fdim`, `fma` and `pow` with an integer power from 2
to 128 when the result is exact; `pow(1, y)`, `pow(x, ±0)`, `pow(x, 1)`
and `pow(±0, y > 0)`; `fmax` and `fmin` but for two zeros of opposite
signs; `fmod` and `remainder` (always exact); `hypot` with a zero operand
or a sum of squares that is an exact square; `nextafter(x, x)`; `ldexp`,
`scalbn` and `scalbln` whose result needs no rounding and whose exponent
lies within twice the format's exponent range (GCC's own rules, which
leave `ldexp (0.0, 4090)` a call). A sum of two zeros is -0 only when both
are (IEEE 754 §6.3), so `fma (0, 1, -0)` is +0. Exact subnormal results
fold in every format, the x87 ones without their integer bit. Each
argument converts to its parameter type first: `ldexp (1.0f, 3.7)` takes
3, and a floating argument outside the parameter's range, or a NaN, leaves
the call unfolded, as GCC does (with its `-Woverflow` warning). A sweep of
15,944 initializers over every format, every sign of zero and of finite,
infinite and NaN operands (`fma` with all 729 operand triples per format)
found bcc folding 8,499, each byte for byte GCC 14.2's, and none GCC
refuses; GCC folds 1,795 more, all inexact results, `nextafter` of
distinct operands, and `fmin`/`fmax` of zeros of opposite signs, which
bcc leaves to the library. Every other call stays a call, and a static initializer
refuses it by name: an inexact result (`__builtin_exp (1.0)`,
`__builtin_cbrt (2.0)`) that GCC folds is not reproduced, to avoid a value
one unit in the last place from MPFR's. GCC 14 itself folds no `rint`,
`nearbyint`, `lrint`, `llrint` or `lgamma` (which sets `signgam`), nor the
pointer-taking `frexp`, `modf` and `remquo`, and neither does bcc.
`-fno-builtin` and `-ffreestanding` keep the `__builtin_` forms; the
ordinary names stay calls as described in the stream output section below.

The `_FloatN` and `_FloatNx` math builtins GCC 14 declares (60 functions
for each of `f16`, `f32`, `f64`, `f128`, `f32x` and `f64x`, read from GCC
14.2's `__has_builtin`) are registered under the GCC identity
(`builtins/interchange.rs`). A call that does not fold calls the library
function of the builtin's name (`acoshf32`), as GCC does: glibc defines
them, and the interpreter computes glibc's `f32`, `f64`, `f32x` and `f64x`
aliases as the `float`, `double` and `long double` functions, and the
exact binary128 ones (`sqrtf128`, `fmodf128`, `ldexpf128`, ... in
`host/quad.rs`) in binary128; any other `f128` function, such as
`cbrtf128`, stops it with "unsupported by the interpreter: an f80 or f128
library function", as `cbrtl` does where `long double` is binary128. No C library
defines the `_Float16` functions, which GCC calls too. `fabs` and
`copysign` of every such format are sign operations.

## Stream output builtins (2026-12-07)

GCC 15's torture suite calls library builtins bcc had no descriptor for,
so lowering refused them as unknown. Probed with GCC 14.2 and 14.4 and
Clang 23.1.5:

| | GCC 14 | Clang 23 |
| --- | --- | --- |
| `__builtin_fprintf`, `__builtin_vprintf`, `__builtin_vfprintf`, `__builtin_vsprintf`, `__builtin_vsnprintf`, `__builtin___printf_chk`, `__builtin___fprintf_chk` | builtins | builtins |
| `__builtin_fputs`, `__builtin_fputc`, `__builtin_putc`, `__builtin_fwrite`, `__builtin_imaxabs`, and `__builtin_NAME_unlocked` for `printf`, `fprintf`, `puts`, `putchar`, `putc`, `fputc`, `fputs`, `fwrite` | builtins | "use of unknown builtin" |
| `__builtin_uabs`, `__builtin_ulabs`, `__builtin_ullabs`, `__builtin_uimaxabs` | GCC 15 only: undeclared, and `__has_builtin` is 0 | "use of unknown builtin" |
| a stream parameter | `void *`: `__builtin_fprintf (0, "x")` needs no header, any object pointer converts | a pointer to the latest `FILE` declared in the translation unit's context (at file scope, in a file-scope prototype or in a member list) when the builtin is first used: a typedef, or a structure, union or enumeration tag, so `struct FILE;` serves; an error before any (`-Wbuiltin-requires-header`) |
| the address of a `__builtin_` library alias | the library function's | "builtin functions must be directly called", for every alias, and for every builtin the program declares itself (`int __builtin_vprintf (const char *, __builtin_va_list);`); only an unknown `__builtin_` name declares an ordinary function |
| `__builtin_abs`, `__builtin_labs`, `__builtin_llabs`, `__builtin_imaxabs` of a constant | folded, also in a static initializer and an integer constant expression; the most negative value folds to itself outside one ("overflow in constant expression") | folded (it has no `__builtin_imaxabs`); the most negative value is not |
| `__builtin_fabs`, `__builtin_fabsf`, `__builtin_fabsl` of a constant | folded, also in a static initializer, with `-fno-builtin` or `-pedantic-errors` (`__builtin_copysign` and its forms fold too) | the same |
| the ordinary names (`fabs`, `abs`, `copysign`, a `<tgmath.h>` `fabs`) of a constant in a static initializer | folded, with "initializer element is not a constant expression" under `-Wpedantic` (an error with `-pedantic-errors`); "initializer element is not constant" with `-fno-builtin` or `-ffreestanding` | "initializer element is not a compile-time constant" |
| undeclared `fprintf`, `vfprintf`, `fwrite` | implicit declaration with the builtin's type, except `vfprintf`'s `int ()` as in the next row | with `FILE` declared, "call to undeclared library function"; without, an ordinary `int ()` |
| undeclared `fputs`, `fputc`, `putc` | implicit declaration `int ()`, which the builtin's type is compatible with: a call passes its promoted arguments, of any number, and GCC warns where they miss the builtin's (`-Wbuiltin-declaration-mismatch`); so too `vprintf`, `vfprintf`, `vsprintf`, `vsnprintf` and the `_unlocked` forms of `puts`, `putchar`, `putc`, `fputc` and `fputs` | an ordinary `int ()` |
| `imaxabs`, `vsnprintf` (and `snprintf`, `llabs`, the C99 math functions) | builtins from `-std=c99` and in every GNU mode; under `-std=c89` and `-std=iso9899:199409` the program's own names (`DEF_C99_BUILTIN`) | builtins in every mode |
| undeclared `fputs_unlocked` and the other `_unlocked` names | builtins in `gnu` modes (`DEF_EXT_LIB_BUILTIN`) | an ordinary `int ()` |
| a declaration after a call declared the builtin implicitly | replaces the builtin: silently if only the stream type differs (`<stdio.h>`'s `FILE *`), else `-Wbuiltin-declaration-mismatch` | replaces it, with `-Wincompatible-library-redeclaration` if incompatible |
| `-fno-builtin`, `-ffreestanding` | the ordinary names are plain identifiers; the `__builtin_` aliases stay | the same |
| a conflicting or `static` declaration of one of the names | the declaration's own function (`-Wbuiltin-declaration-mismatch`) | the declaration's own function |
| a retained `static` function of a builtin's library spelling | what the `__builtin_` alias calls: its assembler name is that symbol | the same |
| `-Wformat` | checks `printf_unlocked` and `fprintf_unlocked` too, where the name is the builtin: a GNU mode and a declaration of the builtin's result and shape | does not know them |

bcc follows each column under that identity, except that it folds none
of the ordinary names, under GCC's identity too, so a static initializer
calling one is an error there. Under the Clang identity `__builtin_fmin`
and `__builtin_fmax` are not folded: Clang folds them for any operands,
GCC only for finite ones, which the GCC identity now folds (next
paragraph). The GCC-only aliases are
`Feature::GccOnlyBuiltins`; `builtins::gcc_name` keeps the ordinary names
from being library functions under the other identities, and
`builtins::strict_revision` holds the revision from which GCC's strict
modes have each ordinary name (surveyed for every library and math name
with GCC 14.2: 73 are C90's, `aligned_alloc` C11's, `strdup`, `strndup`
and `roundeven` C23's, the rest C99's). GCC 15's `__builtin_uabs` family
is not provided: bcc's GCC identity claims GCC 14, which rejects the names
and answers `__has_builtin` with 0, so a configure probe takes the path it
takes under GCC 14; the ordinary names `uabs`, `ulabs`, `ullabs` and
`uimaxabs` (C2y) stay the program's. Each alias is a call of the library
function of its name; glibc has no `printf_unlocked`, `fprintf_unlocked`
or `puts_unlocked`, so a call of those aliases links only where the
program defines the function, as with GCC. Where the unit keeps an
internal function of an alias's library spelling and of the builtin's
type, the alias calls it on every back end (an internal function of
another type is refused); the memory aliases bcc executes inline
(`__builtin_memcpy` and its kin) do not, as GCC's do not at `-O2`.

A generated probe (each of the 18 ordinary names, declared not at all, by
its header before or after the first use, by a compatible or incompatible
declaration before or after it, by an external or static definition, by
a definition of seven `int` parameters after a call of seven arguments, and
under `-fno-builtin`, `-fno-builtin-NAME` and `-ffreestanding`, in
`-std=c89`, `gnu89`, `c99`, `gnu17` and `c23`: 1710 cases per identity)
compares acceptance and warning counts with GCC 14.2 and Clang 23.1.5.
Every case is accepted or rejected as the compiler of its identity does.
The warning counts differ in 370 GCC and 156 Clang cases, each by the
reference's extra warnings: the declaration warnings named below, and
GCC's warning beside its error for an implicit declaration from C99 on.

Not reproduced: GCC's `-Wbuiltin-declaration-mismatch` and Clang's
`-Wbuiltin-requires-header` and `-Wincompatible-library-redeclaration`
warnings themselves, GCC's `-Woverflow` on a folded most negative value,
GCC's folding of `printf_unlocked ("")` and the like to nothing, its
`-Wnonnull` on a null stream, and format checking of the `__*_chk`
aliases.

Known differences, which predate these builtins: an unknown or removed
`__builtin_` name, such as GCC 15's `__builtin_uabs (-1)`, passes
`-fsyntax-only` and fails only at lowering, since semantic analysis binds
every unknown `__builtin_` name as an opaque builtin. Under the GCC
identity a `static` definition after a call that declared the builtin
implicitly (`fputs` called, then `static int fputs (...)`) is rejected for
giving the name both internal and external linkage, where GCC accepts it.
Under the Clang identities a declaration of a builtin's reserved name with
an incompatible type (`int __builtin_vprintf (const char *, int);`) is
accepted, where Clang reports conflicting types.

## C23 tag compatibility (2026-12-12)

From C23 on, in both identities, two complete structures or unions declared
with the same tag are compatible when their members correspond one to one:
compatible types, the same names and bit-field widths, in the same order,
anonymous members compared the same way, and a flexible array member (or
GNU's array of length zero) matched only by another or by an array of
variable length (N3220 §6.2.7p1). Each member must also be placed at the same
alignment, as GCC 14 compares its `DECL_ALIGN`: what decides is the alignment
the layout applied, not the `packed`, `aligned`, `_Alignas` or `#pragma pack`
that gave it, so `struct __attribute__((packed)) S { char x; }`, a member's
`aligned(4)` on an `int`, or a `#pragma pack(4)` around `struct S { int x;
int a[n]; }` changes nothing, while `packed` on an `int` member, or
`aligned(8)` on an `int` placed at offset 8 anyway, does. bcc also requires
the same representation: the same size and alignment, the same member
offsets, byte order (`scalar_storage_order`), bit-field layout (`ms_struct`,
`gcc_struct`) and `transparent_union`; for a record with a member of variable
size, which has no constant offsets to compare, the same alignment and, for
each bit-field, the same packing, alignment request (as `#pragma pack` caps
it) and typedef alignment, so a twin whose bit-field has a redundant-looking
`aligned(4)` that moves it is incompatible, as GCC 14 finds it. GCC 14 compares none of these, so it takes a twin
with a record `aligned(16)`, a packed one whose bit-fields give it another
size, or a `transparent_union` for compatible, and reads members at the
other's offsets; bcc refuses them under both identities, as it refuses
Clang 23's packed or more aligned twins. A named
member's untagged record type is compatible only with itself under GCC's
rules, and compared member by member under Clang's, as each compiler does.
Two enumerations of one tag compare by their members and underlying types
(see "C23 enumerations"). One comparison compares each pair of tags once. A pointer to one converts
to a pointer to the other silently, and a conditional's composite is the one
whose member types are each the composite of the pair (`char (*)[n]` beside
`char (*)[]`), else the first; bcc builds no merged record when the members'
composites come from both, so `extern struct f { char (*x)[3]; char (*y)[]; }
q;` redeclared with `char (*x)[]; char (*y)[4];` keeps the first's `y`.

A structure or union defined again in its tag's scope is that same type when
its members have the same, not merely compatible, types (§6.7.3.4p1); the
redefinition's declarators declare the first definition's type. A redefinition
with other members, with a variably modified member, or nested inside another
definition of its tag is the error it was before C23; under GCC's rules a
member whose type is a new untagged record (`struct { int x; } a[1];`) makes
the redefinition such an error, as GCC reports it. An enumeration defined
again in its scope follows the same rule (see "C23 enumerations").

Known differences from GCC 14: an `int` bit-field and a `signed int` one are
the same type to bcc, so `struct s { int x:3; }` and `struct s { signed int
x:3; }` correspond; GCC's `transaction_safe` type attribute does not make two
records incompatible. Clang 23 gives `1 ? &s : &t` the type `void *` for two
such records and does not match an array of length zero with a flexible array
member; bcc follows GCC under both identities.

## C23 enumerations (2026-12-12)

An enumeration may name a fixed underlying type (`enum E : unsigned char {
... }`, N3220 §6.7.3.3): any integer type, through a typedef, `typeof` or
with qualifiers, which are dropped, and `bool` and `char` included; not an
enumeration, a bit-precise integer type, or a non-integer type. GCC drops
`_Atomic` from it, which Clang refuses, and bcc follows each. The
enumeration is complete from its `:` on, so `enum E : short { A = sizeof
(enum E) }` and the opaque declaration `enum E : short;` followed by uses
of `enum E` work; it is compatible with its underlying type and has its
size, alignment, conversions and promotions, so `enum E : unsigned char`
promotes to `int`, and a conversion to an enumeration over `bool` tests
truth (`(enum B)5 == 1`), in constants, static initializers and on every
back end. Under GCC's rules a pointer or `nullptr` also converts to one by
its truth, as GCC accepts; Clang refuses it. A bit-field of such a type is
as wide as the underlying type at most (one bit for `bool`), and promotes as
an integer bit-field of that type and width does, so under GCC's rules a
33-bit one of `enum E : unsigned long long` has GCC's 33-bit type. Each
enumerator has the enumeration's type and a value the underlying type must
hold, over the whole range of a 128-bit underlying type: GCC compares the
value itself, Clang its significant bits, so Clang takes `enum E :
unsigned { A = -1 }`. An implicit value past the
underlying type's maximum is GCC's "overflow in enumeration values" in both
identities. `enum E : T` that neither defines the enumeration nor is the
whole declaration `enum E : T;` is an error (`enum E : int x;`, a member,
a parameter, a type name, an unnamed `enum : long;`), and under GCC's rules
so is another specifier beside it (`extern enum E : int;`), which Clang
only warns of and bcc accepts. `enum E : T;` alone declares the tag in its
scope, hiding an outer one. A redeclaration with an incompatible underlying
type, or with and without one, is an error; a specifier nested in the type
of the one that declares the tag (`enum E : typeof ((enum E : long {
... })0, 0L)`) sees it as fixed. GCC ignores `packed` and `aligned` on such an
enumeration, and so does bcc under its rules; Clang raises its alignment by
an `aligned` written on any declaration of it, the opaque one included, and
so does bcc under Clang's. DWARF describes it with its underlying type
as the base type. Before C23 both compilers accept the underlying type as
an extension, reported under `-pedantic` as before.

An enumeration without a fixed underlying type whose values `int` does not
all hold gives each enumerator, while its list is open, its expression's
type, or for an implicit value the previous enumerator's type, widened to
`long`, `long long` or `__int128`, or `unsigned long`, when that does not
hold it (§6.7.3.3p12); a bit-precise expression keeps its own type. No
value is truncated: a value past `unsigned long long` or below `long long`
is refused as before. Once complete, each takes
the enumeration's own type (§6.7.3.3p15). GCC 14 and Clang
23 type them so in every revision, and so does bcc now; before, they kept
`intmax_t` or `uintmax_t`. An enumeration that is packed or has a fixed
underlying type narrower than `int` now promotes to `int`, where bcc gave
the narrower type.

The members of each enumeration and their values are retained with its
tag. From C23 on, two enumerations of one tag in different scopes are
compatible when they have the same members with the same values, in any
order, the same compatible integer type, and compatible fixed underlying
types or none (§6.2.7p1); `__attribute__((packed))` on one changes its
compatible type and so its compatibility. Two opaque declarations `enum E :
int;` in two scopes are compatible, as both compilers take them; one beside
a defined `enum E : int { A }` is compatible under Clang's rules and not
under GCC's, as each compiler has it. GCC 14 also takes `enum E { A }`
for compatible with `enum E : unsigned { A }`, whose underlying type is
its compatible type; bcc follows the standard and Clang 23 there. A
definition again in its scope with the same members is the same type, and
its enumerators are declared again without an error (§6.7.3.3p14,
§6.7.3.4p1). While its list is open, a constant it declares again has the
type the first definition's list gave it, so `enum E { A = 0x80000000, B =
sizeof (A), C = -0x80000001L }` written twice is accepted as GCC accepts
it; under Clang's rules a reference to such a constant there is ambiguous,
as Clang 23 reports it; one with other members is the error it was before C23, and
GCC's rules also report an enumerator whose value changed, as GCC does,
where Clang reports the definition once. Before C23 nothing changes.

Not reproduced: Clang's `-Wunderlying-cv-qualifier-ignored` warning, GCC's
`-Wattributes` warning for `packed` on a fixed enumeration, GCC's warning
that a bit-field is narrower than its enumeration's values, and GCC's
`-Woverflow` for a constant that changes value when assigned to an
enumeration over a narrower type. `_Thread_local` beside `enum E : T;` is
not refused under GCC's rules. Clang names its pre-C23 warning group
`-Wfixed-enum-extension`; bcc's is `-Wc23-extensions`.

## Processors for `-march`, `-mtune` and `-mcpu` (2026-12-25)

`-march=NAME` takes every processor the identity's compiler takes for
x86-64, `-mtune=NAME` every one its `-mtune=` takes, and wasm32's `-mcpu=`
Clang's `generic`, `lime1` and `bleeding-edge`. The names, the macros each
defines and each compiler's refusals are measured from the pinned Clang 23
and GCC 14.2 by `scripts/measure_x86_processors.py` into
`src/target/x86_features/processors/{clang,gcc}.rs`, with the fixture
`tests/fixtures/x86_processors/` that `tests/integration/x86_processors.rs`
compares bcc's predefined macros with; CI checks Clang's half
(`--check --only clang`), GCC's where its `cc1` is. A processor's features
are those `table.rs` gives it per compiler (measured by
`scripts/measure_x86_target_attribute.py`), or for GCC's `knl` and `knm`,
which its `arch=` refuses, those its `-march=` macros name.

- **Features.** `-march=NAME` enables the processor's features as its
  compiler does: what LLVM may generate, intrinsics without a `target`
  attribute, the vector convention for 32- and 64-byte vectors and
  `-Wpsabi`, `cmpxchg16b` (`__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16` where the
  processor has it, not on the first K8s), GCC's `__FP_FAST_FMA` (FMA4
  counts), and the native back end's selection where it already reads a
  feature. A `-m<feature>` or `-mno-<feature>` outranks the processor's
  default wherever it stands, and a later `-march=` replaces an earlier
  one's processor, as in both compilers. What a `-mno-<feature>` takes away
  is each compiler's, for every processor and every feature bcc implements,
  in either order (measured into the fixtures
  `x86_processors/{clang,gcc}-without.list`, which a unit test of
  `src/target/x86_features.rs` compares; 2026-12-26): under GCC, CRC32 comes with
  SSE4.2 only by default, so `-march=haswell -mno-sse4.2` (or
  `-mno-sse4.1`, `-mno-ssse3`, `-mno-sse3`) drops `__CRC32__` and LLVM's
  `+crc32`, while POPCNT, the processor's own, stays, and the same holds for
  `#pragma GCC target("arch=haswell,no-sse4.2")`; GCC's `knl` and `knm` have
  EVEX512 only by default with AVX512F, so `-mno-avx512f` (or anything AVX512F
  needs) drops `__EVEX512__` there, while `skylake-avx512` and later keep it
  as GCC does. Under Clang, CRC32 is the processor's own and stays. A
  feature macro is defined only where everything it gates works as in the
  reference (2026-12-29): the intrinsics and builtins its headers give
  under it, the code it changes, and every `-mno-` and `no-` spelling that
  clears it. The 71 feature macros that fall short are the recorded gaps
  of `x86_processors/macro-gaps.list`, each with its reason: the headers
  whose intrinsics bcc lacks (`__SSE4A__` and `ammintrin.h`, `__PKU__` and
  `pkuintrin.h`, `__AVX512FP16__` and `avx512fp16intrin.h`, the AMX,
  AVX10, Key Locker and 3DNow! families), `__PRFCHW__` (bcc lowers
  `__builtin_prefetch` to nothing and has no `_m_prefetchw`),
  `__UINTR__` (GCC's handlers return with `uiret` under it, which bcc gives
  with `-muintr` alone; an explicit `-muintr` to the GNU drivers still
  defines it, as both references do), GCC's `__ABM__` (which GCC keeps after
  `-mno-lzcnt`, so code it gates calls `_lzcnt_u32` where bcc refuses it)
  and Clang's APX macros (`__APX_F__`, `__EGPR__` and the rest, whose
  `-mapx-features=` and `-mno-apx-features=` bcc does not take). They stay
  undefined, as for `-march=native` (GCC's `__ABM__` and both compilers'
  `__PRFCHW__` on an AMD host), and the tests compare every other feature
  macro exactly and fail when the gaps grow or shrink. Five gaps no
  processor brings are recorded with the options the reference defines
  them with, which the measurement script checks against the reference:
  `__RTM__`, `__RAOINT__`, GCC's `__AVX10_1_256__` and Clang's `__CF__`
  (`-mrtm`, `-mraoint`, `-mavx10.1`, `-mapx-features=cf`, options bcc
  refuses), and Clang's `__AVX10_2_512__` (`-march=novalake -mno-adx`).
  Open items in the option handling, as on main (2026-12-30): bcc's
  command line and drivers implement `-mno-F` only for the 45 features of
  the command line. The GNU drivers take the `-mno-` options of the
  others without a warning, and such an option cancels only an earlier
  `-mF` on the same command line (`-muintr -mno-uintr` defines no
  `__UINTR__`, as in both references): it takes nothing from the
  processor, so `-march=diamondrapids -mno-apxf` is taken without effect
  (a plain function gets LLVM's generic x86-64 target machine with no APX
  in its feature string either way), and `-mno-amx-tile`, `-mno-uintr`
  and their kind leave the processor's feature on. bcc's own command
  line refuses those options and GCC 14's Xeon Phi ones
  (`-mno-avx512er`), and Clang's personality `-mno-3dnow`, which the
  references take; `--gcc-mode` ignores a `-mG` bcc does not
  implement (`-mabm`) with a warning wherever it stands, where
  `--compiler-identity=gcc` refuses it and GCC 14 takes it; clang-cl leaves
  `__MMX__` defined after `-mno-mmx`, where clang-cl removes it, and the
  GNU drivers give LLVM MMX after it; bcc refuses `-mno-sse`, `-mno-sse2`,
  `-mno-fxsr` and `-mno-80387`, whose baseline its code uses; `--gcc-mode`
  takes GCC 15's `-mavx10.2` and `-mamx-fp8` with a warning that it
  ignores them, which GCC 14 refuses (as `--compiler-identity=gcc` does),
  and bcc accepts `-mevex512` under Clang's identity, which Clang 23
  refuses; under GCC's
  rules `-march=knl -mno-f16c` keeps F16C in LLVM (which AVX-512
  Foundation implies there) and converts `_Float16` with `vcvtps2ph`, where
  GCC 14 calls `__truncsfhf2`; and bcc widens `_Float16` to `double`
  through `float` where GCC calls `__extendhfdf2`, which gives the same
  value. A measured model of each compiler's option processing is to
  replace these (`agent/x86-option-order`). The other macros among those GCC and
  Clang define with these options and others (`__SEG_FS`, `__SEG_GS`,
  `__code_model_small__`, `__CET__`, `_SOFT_FLOAT`, `__CX16__`,
  `__SAHF__`, `__pentium4__`, `__FP_FAST_FMAL`, `__FP_FAST_FMAF64x`)
  follow the target, the code model or options other than the processor's,
  and are outside these comparisons. LLVM keeps the generic `x86-64` processor and receives
  the features: bcc has no tuning model, so code is scheduled for no
  processor in particular.
- **Processor macros.** Clang's `-march=` replaces the target's `__k8`,
  `__k8__` (and Clang's `__tune_k8__`, which bcc leaves out without
  `-march=`) with the processor's (`__corei7`, `__corei7__`,
  `__tune_corei7__` for `haswell`; none for `x86-64-v3`); Clang's
  `-mtune=` changes no macro. GCC's `-march=` defines the processor's own
  (`__haswell`, `__core_avx2` and their `__` forms) and the tuning macros of
  the last `-mtune=`, or of that processor (`__tune_haswell__`,
  `__tune_core_avx2__`), and `generic`'s none after `-march=x86-64`; a
  `-mtune=` alone adds its tuning macros. `#pragma GCC target("arch=...")`
  changes them as it changes the features, under GCC's rules.
- **`-march=native`** reads the processor running bcc (CPUID for the
  features, LLVM's host name for the macros, `__znver5__` on Zen 5) as
  Clang does; under GCC's rules the same name, which GCC 14 detects alike.
- **clang-cl's `/arch:`** (and icx-cl's): the values clang-cl takes for
  x86-64 (`AVX`, `AVX2`, `AVX512`, `AVX512F`, `AVX10.1`, `AVX10.2`) select
  the features and processor macros clang-cl gives them, measured from the
  pinned clang-cl into Clang's table (rows named `/arch:AVX2`) and the
  `arch` lines of the fixture. As in clang-cl, an `-m` option outranks the
  value wherever it stands, any `-march=` replaces it, and the last `/arch:`
  decides. Another value (`SSE2` and `IA32` too, which clang-cl does not take
  for x86-64) is clang-cl's warning, `ignoring invalid /arch: argument ...
  [-Wunused-command-line-argument]`. `cl` takes `SSE2` (its default),
  `AVX`, `AVX2` and `AVX512` with the same features and only the macros
  Microsoft documents (`__AVX__`, `__AVX2__`, and AVX-512's `F`, `CD`,
  `BW`, `DQ` and `VL`); bcc refuses its `SSE4.2`, `AVX10.1` and `AVX10.2`,
  whose macros it does not know, and warns of any other value as `cl` warns
  of an unknown option (D9002). Before 2026-12-26 every `/arch:` but `SSE2`
  was refused as baseline-only. A last value clang-cl does not take leaves
  no processor at all, as `-march=` alone does (no `__k8`, no `__FXSR__`).
  clang-cl's `/vlen=512` goes with `AVX512`, `AVX512F` or `AVX10.x`, and
  `/vlen=256` with `AVX` and `AVX2` too, checked against the last `/arch:` as
  written, whose name its warning gives (`SSE2` without one).
- **What LLVM is given** (2026-12-26). LLVM turns on with a feature
  everything its own feature graph implies (`vaes` brings `avx2` and
  `aes`, `x86-64-v2` brings `crc32`), which the identity's compiler may have
  off: GCC keeps VAES and VPCLMULQDQ after `-mno-avx2`, `-mno-xsave` or
  `-mno-aes`. bcc closes the feature list it hands LLVM under that graph,
  read from the pinned LLVM's own subtarget (the features its
  `MCSubtargetInfo` ends with, so `avx10.1-512` implies the AVX-512 family;
  `scripts/x86_llvm_subtarget.cpp`) into
  `src/target/x86_features/processors/llvm.rs` (implications without
  Clang's own front-end defaults, and what each processor name brings): a
  feature on whose closure leaves the compiler's features is turned off
  instead, and everything the processor name brings beyond what stays on
  is turned off explicitly. This holds on the command line, in `target`
  attributes and pragmas, `target_clones`, `-march=native` and `/arch:`,
  and a unit test checks, by applying each list as LLVM does, that LLVM's
  features stay within what the reference compiler recorded for every
  cell: every processor with every feature off on the command line (both
  orders), in GCC's `target("arch=NAME,no-FEATURE")` and `#pragma GCC
  target("no-FEATURE")` for every feature GCC's `target` takes, and in
  Clang's for every feature Clang's takes, against what LLVM's subtarget
  ends with for Clang's own function. Two exceptions are deliberate. The
  first is AVX-512 Foundation's FMA and F16C (`covered_by` in
  `src/target/x86_features.rs`): LLVM's back end has `avx512f` imply both,
  so it cannot have AVX512F without them, and their instructions are
  AVX512F's own EVEX forms, which GCC 14 emits under `-mavx512f -mno-fma`
  too (VEX `vfmadd132sd` after `-march=skylake-avx512 -mno-fma`,
  `vcvtps2ph` after `-mno-f16c`). The second is `cmpxchg16b`, which bcc
  decides from `-mcx16` and the processor apart from the rest.
  The macros stay the compiler's: `__VAES__` after `-mno-avx2` under GCC,
  whose intrinsics bcc writes over the 128-bit AES and PCLMUL instructions,
  so they need nothing LLVM's `vaes` implies.
- **Pragmas and attributes over a processor** follow GCC 14's table
  (`tests/fixtures/x86_processors/gcc-pragma.list`): GCC reads a `target`
  over the command line's features as they came out, so a feature `-march=`
  brought by default stays (`-march=haswell` with `#pragma GCC
  target("no-sse4.2")` keeps `__CRC32__`, `-march=knl` with `no-avx512f`
  keeps `__EVEX512__`), while `target("arch=NAME,no-FEATURE")` takes from
  `arch=NAME` what GCC's does, for every name GCC's `target` takes in its
  `no-` form, the value forms GCC lists (`fpmath=387`,
  `prefer-vector-width=256`) and every feature macro but the recorded gaps;
  the names come from GCC's own `--help=target` (2026-12-27), so `no-abm`,
  `no-sse4a`, `no-3dnow` and the options that choose code
  (`no-align-stringops`) are measured too, and bcc reports GCC's error
  where GCC refuses (`no-default`, `no-general-regs-only`); the unit test
  that compares bcc with `gcc-pragma.list` skips GCC's `no-sse4` cells,
  which the fixture keeps, a recorded gap: GCC 14 reads it in a
  `target` or pragma as `sse4` (its `OPT_msse4` handler ignores the
  negation) and emits `popcnt` and `crc32` there, while bcc turns SSE4.1
  off as `-mno-sse4` does on GCC's command line and `no-sse4` under Clang
  (2026-12-30). A processor's feature that GCC gives it only as
  another feature's default goes with that feature (2026-12-27):
  `arch=amdfam10,no-abm` has no LZCNT or POPCNT, `arch=bdver4,no-abm` no
  LZCNT, as in GCC 14, where bcc kept both and handed LLVM `+lzcnt`.
  `table.rs` keeps each GCC processor's own features, those `-march=NAME`
  keeps with every feature that brings them turned off. GCC's
  `__FP_FAST_FMA` and `__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16` follow the
  command line only.
- **Inlining refusals.** When Clang refuses to inline an `always_inline`
  function into one without its features, it names the first the caller
  lacks of those the callee's `target` names, as written, then of its
  `arch=` processor's in the order Clang's feature map holds them
  (`avx512cd` for `arch=skylake-avx512` into `arch=haswell`), which the
  generator measures per processor by giving the caller each named feature
  in turn. bcc names the same one.
- **Refusals**, as each compiler words them: Clang's `unknown target CPU
  'NAME'` with its note listing the valid names, and `unsupported option
  '-mcpu=' for target`; GCC's `bad value 'NAME' for '-march=' switch` with
  its note, `'generic' CPU can be used only for '-mtune=' switch`, `CPU you
  selected does not support x86-64 instruction set` for a 32-bit processor,
  its warning for a deprecated processor (`-march=knl`, `-mtune=x86-64`),
  and its deprecated `-mcpu=`, which it reads as `-mtune=` and refuses as
  that with its note (`cc1: error: bad value 'foo' for '-mtune=' switch`).
  Without a name, GCC's driver says `missing argument to '-march='` (or
  `-mtune=`, or after its warning `-mcpu=`). GCC's driver words come
  first, then `cc1` checks the last `-march=` and then the last `-mtune=`
  (or `-mcpu=`); Clang checks the tuning only after a processor it takes.
  Clang takes `-march=` alone as
  no processor at all, with no processor macros, and `-mtune=` alone as no
  change, and warns `joined argument expects additional value: '-mcpu='`
  before it refuses that. A build without LLVM (the site and the WebAssembly
  explorer, whose options name no processor today) cannot tell the host's
  processor and refuses `-march=native` by name: `the host processor is not
  known to this build`. Under a
  personality GCC's come from `cc1` (`cc1: error: ...`) and Clang's from its
  front end (no driver name), as the real compilers print them.
- **wasm32 `-mcpu=`**: `generic` (the default), `lime1` (no bulk memory or
  reference types macros) and `bleeding-edge` (with tail calls, as
  `-mtail-call` gives them, which an explicit `-m[no-]tail-call` decides);
  the macros of proposals bcc's WebAssembly code does not use (SIMD,
  atomics, extended constants) stay undefined. `mvp` is refused by name:
  bcc's code uses sign extension, non-trapping float-to-int conversion and
  bulk memory, which it lacks.
- **Not modelled**: tuning (no scheduling model, so `-mtune=` changes only
  GCC's macros); GCC's `__BIGGEST_ALIGNMENT__` of 32 or 64 with AVX or
  AVX-512, which stays 16 as for `-mavx`; GCC's "did you mean" suggestion
  after a misspelled processor. Floating-point contraction is unchanged:
  bcc does not fuse `a * b + c` where the references would with FMA.
  GCC 14 gives `__FLT_EVAL_METHOD__` and `__FLT_EVAL_METHOD_TS_18661_3__`
  the value 16 for the processors with AVX512-FP16 (`sapphirerapids`,
  `emeraldrapids`, `graniterapids`, `graniterapids-d`), since it evaluates
  `_Float16` arithmetic in `_Float16` there; bcc has no AVX512-FP16
  arithmetic and keeps 0. `target_clones("arch=NAME")` stays ignored with
  its warning, the default version running, as before: the resolver tests
  one feature bit per version (`__builtin_cpu_supports`), and a processor's
  version needs its whole feature set, or GCC's `__builtin_cpu_is`, which
  bcc's multiversioning does not take. Under Clang's identity
  `__tune_k8__` stays undefined inside a `#pragma GCC target` region as
  outside it (bcc leaves out Clang's default tuning macro everywhere).
  GCC 14 takes `target("arch=knl")` and `arch=knm` (in a pragma too) with
  its deprecation warning, which it repeats where the pragma's functions
  begin; bcc's `target` refuses them, as `table.rs` measures `arch=`.
  GCC's `-mno-evex512` (AVX-512 limited to 256 bits) is refused: bcc passes
  64-byte vectors in ZMM registers wherever AVX512F is on.

## Constant folding where C asks for a constant (2026-12-30)

C99 §6.6 paragraph 10 (p. 96; PDF p. 108) lets an implementation accept
other forms of constant expressions. Clang uses it wherever C asks for a
constant and gets something else: it evaluates the expression
(`Expr::EvaluateAsRValue`) and folds it if the evaluation succeeds. Its
evaluator reads a `const` object that is not `volatile` and whose
initializer is constant, of any type, with its members and elements; a read
through a `const` pointer to such an object, within the subobject the
pointer designates, when the pointer's `&` initializer is an address
constant; a union's active member, of a union named or a compound literal
(not through a pointer); a `const` compound literal (and any compound
literal inside a function); string literal elements; floating arithmetic
and comparisons; the difference of two addresses in one object. It reads no
weak object, no `extern` or tentative definition without an initializer, no
parameter, no structure with a flexible array member, no address converted
to an integer, and no expression with a side effect; an atomic operand has
no integer type where a `case` value, a bit-field width or a designator
index needs one. Under the Clang identities (and clang-cl), with compiler
extensions on (`--compiler-extensions`, which `--clang-mode` implies), bcc
folds the same in every language mode:

| Context | Clang 23 | bcc's Clang identities |
| --- | --- | --- |
| enumerator, `case` value or range, bit-field width, `_Static_assert`, designator index | folded; `-pedantic` reports "expression is not an integer constant expression; folding it to a constant is a GNU extension" (`-Wgnu-folding-constant`) at the first read its evaluation notes | the same, at Clang's column on every measured row |
| static initializer, file scope or block scope | folded, no report | the same; the object holds the folded value |
| `__builtin_choose_expr`, `aligned`, `_Alignas`, `vector_size` | integer constant expressions only | the same |

A bound is folded per declaration, not by itself. The bound Clang's fold
reads stays a variable length array's until a declaration asks to fold its
type (`Sema::tryToFixVariablyModifiedVarType`): an object with linkage (at
file scope, or `extern`); a file-scope, `static` or initialized object, or a
compound literal, whose type is a variable length array (an array of no
constant size, an array of one included); a member; a file-scope typedef.
The whole type folds then, through pointers and through the elements of
such arrays, with one warning, "variable length array folded to constant
array as an extension" (`-Wgnu-folding-constant`), at the declared name (a
compound literal's `(`). Where an array of constant size or a function
stands between, or a bound is negative or has no value, the type stays
variable length, and refused where C needs a constant size. Any other
declaration, parameter or type name keeps a variable length array.

That rule holds on the measured shapes only. A declarator of more than four
pointer, array and function derivations, counting those of a typedef name it
starts from (`handler (*table[n])(int)` with `handler` a pointer to a
function has five), and any declaration with thread storage, is analyzed by
`main`'s rules: its bounds, its verdict, its diagnostics and its code are
`main`'s, as the sample in `deep-declarators.expected` pins. Four things
about such a declaration are not the declarator's own and take the new
rules, each as Clang does: a `__typeof__(int [n])` base, analyzed before the
declarator (`_Thread_local __typeof__(int [n]) x[n + E][n + E];` is refused,
as Clang refuses it, where `main` took it); a static initializer inside a
statement expression in a bound (`int ****a[({ { static int si = *cp; } 2;
})];` is taken, as Clang takes it); a `-Wconstant-conversion` inside such a
statement expression, which Clang does not give either; and the initializer
of a thread-storage object, which is no declarator (`static _Thread_local
int t = sizeof(int[n]);` is refused, as Clang refuses it).

Clang's evaluator goes past an operation C leaves undefined (an overflow, a
shift count out of range, a minimum over -1) with the wrapped value, so an
enumerator, a `case` value or a static initializer folds it; an array bound
refuses such a fold, and a negative one. Where that operation reads an
automatic object's value, Clang warns of it (`-Winteger-overflow`,
`-Wshift-count-overflow`, an error under `-Werror`), which bcc does not
give, so the fold keeps `main`'s refusal; so does a read of an automatic
`_BitInt` object. A builtin call reading a `const` object
(`__builtin_abs(k)`) is an integer constant expression to Clang when its
evaluation succeeds, warned of at the read. The constant conversion and
bit-field truncation warnings ask the same evaluator wherever code may run,
and say nothing in an array bound, an enumerator or a `case` label. An
expression reading an object whose declaration reported an error keeps
`main`'s evaluation. An object is "too large" under the Clang identities
when its size needs more than 61 bits (or `size_t`'s), and under the GCC
identity above the target's `PTRDIFF_MAX` bytes, as GCC (so `char
a[2147483648ULL]` is refused on wasm32, where `main` took it). Under Clang's
rules an old-style field designator (`x: 1`) draws Clang's default "use of
GNU old-style field designator extension" (`-Wgnu-designator`).

A block-scope array whose bound reads a `const` object is variable length
under Clang's rules, yet Clang's generated code has such a bound as a
constant: it emits a `const` object's name as its value where the object's
initializer is a constant (`CodeGenFunction::tryEmitAsConstant`; not `const
int q = (argc, 3);`) and folds a member of integer type whole, and,
optimizing, LLVM folds the other reads Clang's evaluator makes. bcc's code
does the same: the bound is lowered as its constant, `__builtin_constant_p`
of the array's sizes is 1 in function code, and `__builtin_object_size` of
its elements (and the checked calls it feeds, as `__builtin___memcpy_chk`)
answers as for a constant array, but 0 in mode 3, and in mode 1 from the
whole array where the row is itself variable length, as Clang's code
answers. A constant context (`enum { E = __builtin_constant_p(sizeof a) }`,
`__builtin_choose_expr`, a static initializer) keeps Clang's evaluator's
answer. `vla-builtins.expected` records what Clang 23's programs print for
70 bound classes (eight of them `const` objects with and without a constant
initializer) in nine forms, each program run with two values of `argc`, at
`-O0` and `-O2`, which bcc prints on both back ends, but for the rows where
LLVM's optimizer folds more than Clang's evaluator (a never-written static
object or a tentative definition, the target of a non-`const` pointer, a
read outside the pointed-to subobject, an inactive union member, a `?:`
between constants on a run-time condition, a non-`const` local propagated
into a bound) or an address converted to an integer is compared, where bcc
keeps its answer, marked.

Without compiler extensions (the plain default), bcc folds what `main`
folds (a `const` object's value in an enumerator, `const int k = 3; enum {
E = k };`, as GNU C allows), and differs from `main` only where Clang does:
it reads no weak object (`enum { E = wk }` is refused, as Clang refuses
it), sizes `__builtin_object_size(&a[i], 0)` with a constant index, limits
an object to 61 bits, gives the `-Wgnu-designator` warning, checks a `case`
value's overflow bit-wise (`-Wswitch`), and gives no `-Wconstant-conversion`
inside an array bound (`int a[({ char c = 300; 2; })];`), where Clang gives
none either.

GCC 14 folds no read of an object in an integer constant expression or an
array bound (a file-scope one is an error, a block-scope one variable
length), and in a static initializer folds reads of `const` objects in every
mode but not through a pointer, a compound literal's array or a comma.
bcc's GCC identity keeps main's verdicts and output here, but for two
changes toward GCC: the object limit of the target's `PTRDIFF_MAX` above,
and a `vector_size` attribute whose size reads a `const` object (`const int
n = 4; typedef int v __attribute__((vector_size(n * 4)));`), which GCC 14
and Clang refuse and `main` took. Its verdicts differ from GCC's on 1,302
of the table's cells (marked `gcc-differs`), most of them `const` reads GCC
refuses in integer constant expressions under GNU modes and accepts in
static initializers under ISO modes; changing them is follow-up work.
`main-verdicts.expected` records `main`'s verdicts on every table file under
the GCC identity and the plain default (`clang_constant_table.py --main`,
frozen), and `constant_folding_matrix` holds both to it but for the
`vector_size` rows above.

`scripts/clang_constant_table.py` records the tables these rules come from:
2,211 rows of 65 expression classes in 35 contexts under `-std=gnu17`,
`c99`, `c11` and `c23`, with and without `-pedantic`, with Clang's and GCC's
verdicts, Clang's warnings and the data Clang emits for each accepted row;
and 4,577 declarator rows, 199 chains of up to four pointer, array and
function derivations around a bound that reads a `const` object (or an
address difference), in 23 contexts (each storage class at file and block
scope, with and without an initializer, a parameter, a member, and each kind
of type name); 630 rows of what function code asks of a variable length
array (`vla-builtins.expected`, above); and 453 declarators beyond the
measured shapes with `main`'s diagnostics in three modes
(`deep-declarators.expected`, recorded by `--main` and frozen). The
integration tests `constant_folding_matrix`, `declarator_shapes` and
`vla_builtins` hold the Clang identity to every row and its data, and the
GCC identity to the rows not marked; CI runs `--check` against the pinned
Clang, which re-measures Clang's answers and keeps the committed GCC
verdicts (`--gcc` re-measures them). Open items, which bcc refuses where
Clang folds, as `main`: a chain of block-scope `const` objects deeper than
the evaluator's 64 levels, a static pointer initialized from another `const`
pointer (`p1 = p0`), `__builtin_strcmp` and `__builtin_strlen(&s[1])`, a
member of a file-scope compound literal, a union member other than a named
or literal union's own, and a bit-field, vector element or complex part of a
`const` object. A declarator kept to `main`'s rules differs from Clang as
`main` does: it lacks Clang's folding warning on a bound `main` folds
silently, refuses some bounds Clang folds (a block-scope `static` pointer to
an array of a `const` bound), accepts some Clang refuses (`int
(*(*a[n])(void))[n] = { 0 }`), and takes a `static _Thread_local` variable
length array, which Clang refuses. Its code follows: where `main` folds a
bound Clang keeps variable, the operand of a `sizeof` of such a type is not
evaluated where C and Clang evaluate it (`static int (****p)[n]; sizeof
****(cnt++, p)` leaves `cnt` unchanged); a declaration with thread storage,
and a shallow declaration nested in a deep one's bound, do the same; and the
edge is arbitrary: `enum { A5 = sizeof(int ****[n]) }` is taken where `enum
{ A4 = sizeof(int ***[n]) }` is refused, as Clang refuses both.
