# Diagnostic parity with Clang 23 and GCC 14 (2026-12-18)

Which warnings and errors bcc reports, compared with the compiler each of
its identities imitates, on the same sources and command lines. Wording,
columns and notes are not compared; presence, severity, line and warning
group are. Measured on `main` at `5c2bff1c3` (after PR #542 put
diagnostics in reading order), then on this branch.

## Method

`scripts/diagnostic_parity.py` runs bcc under an identity and the matching
compiler on each unit, reduces every diagnostic to (file, line, severity,
group), with `fatal error` read as `error`, the `-Werror` part of an option
list dropped and an ungrouped diagnostic keyed by its severity alone, and
counts per group (or, without one, per class of words with names and
numbers blanked) the diagnostics both give, those only the reference gives
("bcc misses") and those only bcc gives ("bcc extra"). Two unmatched
diagnostics of one line and severity in different groups count once, as
"regrouped". `report` ranks the classes by the files they affect, the
real-world corpus first. Its unit tests are `scripts/test_diagnostic_parity.py`.

- Clang identity: `bcc --clang-mode -fsyntax-only` against Clang 23.1.5
  (`toolchains/llvm-23.1.5`) `-fsyntax-only`.
- GCC identity: `bcc --gcc-mode -S -o /dev/null` against GCC 14.2's `cc1`
  (`gcc-14` wrapper) `-S`. GCC reports some front-end warnings only when it
  generates code (`-Wimplicit-fallthrough` and `-Wreturn-type` from its
  gimplifier, unused file-scope entities from its call graph), and bcc's GCC
  identity models that, so both compile; GCC's middle-end warnings at `-O0`
  (`-Wuninitialized`, `-Wmaybe-uninitialized`, `-Wunused-result`, ...) then
  appear and are marked "(middle end)", out of scope.
- Every compiler runs under a deadline in a systemd scope capped at 1 GiB
  (`--memory-max`), and at most 2,000 diagnostics of one run are kept (the
  `limits-*` torture units report 100,000).

Corpora:

| Corpus | Units | Options |
| --- | --- | --- |
| `fixtures` | the 699 `tests/fixtures/diagnostics` units under the Clang or GCC identity on x86-64 Linux, with their recorded `.args` (the reference gets the same options; bcc's own are dropped) | recorded |
| `programs` | the 192 `tests/fixtures/programs` sources | `-Wall -Wextra` |
| `gcc-testsuite` | `gcc.dg/*.c`, `gcc.c-torture/compile/*.c` and `execute/*.c` of GCC 15.2's testsuite (10,761 sources; `dg-options` ignored) | `-std=gnu17 -Wall -Wextra` on all; `-std=c99`, `-std=c23` with `-Wall -Wextra`, and the three with `-pedantic` added, on every tenth (1,076 sources) |
| `realworld` | zlib 1.3.1, Lua 5.4.7 (`-DLUA_USE_LINUX`), cJSON 1.7.18, lz4 1.10.0, bzip2 1.0.8, libyaml 0.2.5, BearSSL 0.6 and SQLite 3.47.2's amalgamation: 351 translation units with their own include paths, compiled one by one (no configure step) | `-Wall -Wextra` |
| `realworld-strict` | the same | `-Wall -Wextra -pedantic -Wshadow -Wmissing-prototypes -Wstrict-prototypes -Wmissing-declarations -Wpointer-arith -Wcast-qual -Wundef -Wformat=2 -Wwrite-strings -Wconversion`, a maintainer's build |
| `flow` | 161 generated units (`diagnostic_parity.py generate`), one construct each, for the flow-sensitive and scope-end warnings | `-Wall -Wextra`, and with `-Wshadow -Wconversion -Wformat=2 -Wmissing-prototypes -Wstrict-prototypes -Wunreachable-code -Wswitch-enum -Wcast-qual -Wpointer-arith -Wmissing-declarations -Wnull-dereference -Wdouble-promotion` |

The runs, from the repository root (the scratch runner used for these
tables is `run-corpora.sh` in the evidence directory below):

    python3 scripts/diagnostic_parity.py generate DIR
    python3 scripts/diagnostic_parity.py run --bcc BCC --identity gcc \
        --reference gcc-14 --corpus realworld --cwd zlib-1.3.1 --include . \
        --options '-Wall -Wextra' --memory-max 1G --sources *.c --output out.jsonl
    python3 scripts/diagnostic_parity.py run --bcc BCC --reference clang=CLANG \
        --reference gcc=GCC --corpus fixtures --fixtures tests/fixtures/diagnostics \
        --output fixtures.jsonl
    python3 scripts/diagnostic_parity.py report *.jsonl > table.md

## Before (main, 5c2bff1c3)

| Identity | Corpus | Units | Same set | Both | bcc misses | bcc extra | Regrouped | bcc crashes |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| clang | fixtures | 570 | 401 | 1970 | 65649 | 105 | 158 | 0 |
| clang | flow | 322 | 151 | 1363 | 201 | 2 | 2 | 0 |
| clang | gcc-testsuite | 16141 | 11696 | 75467 | 33980 | 27404 | 6431 | 0 |
| clang | programs | 192 | 123 | 2338 | 806 | 469 | 221 | 0 |
| clang | realworld | 351 | 351 | 16 | 0 | 0 | 0 | 0 |
| clang | realworld-strict | 351 | 18 | 31 | 3760 | 0 | 8620 | 0 |
| gcc | fixtures | 129 | 100 | 1101 | 37 | 80 | 19 | 0 |
| gcc | flow | 322 | 136 | 1340 | 229 | 0 | 4 | 0 |
| gcc | gcc-testsuite | 16141 | 12169 | 81185 | 28462 | 17277 | 1917 | 0 |
| gcc | programs | 192 | 122 | 715 | 548 | 57 | 23 | 0 |
| gcc | realworld | 351 | 348 | 45 | 4 | 5 | 0 | 0 |
| gcc | realworld-strict | 351 | 16 | 329 | 4363 | 83 | 7878 | 0 |

### clang: fixtures

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `error: expected '_'` | 9 | 4 | 12 | 11 | 4 | 0 | m: parser-expected-closing-curly-brace-in-compound-statement.c:1; e: parser-expected-closing-curly-brace-in-compound-statement.c:2 |
| `-Winvalid-pp-token` | 8 | 0 | 0 | 8 | 0 | 0 | m: pp-multi-character-literals-unsupported-empty.c:1 |
| `error: expected identifier or '_'` | 7 | 1 | 17 | 7 | 1 | 0 | m: parser-declaration-list-after-parameter-type-list.c:1; e: parser-expected-declarator-after-opening-parenthesis-in-direct-declarator-eof.c:2 |
| `warning: integer overflow in preprocessor expression` | 7 | 0 | 0 | 7 | 0 | 0 | m: pp-binary-minus-overflow.c:1 |
| `-Wpedantic` | 0 | 5 | 11 | 0 | 6 | 0 | e: language-integration-policy.c:3 (-std=gnu17 -fms-extensions -pedantic) |
| `error: '_' file not found` | 0 | 5 | 7 | 0 | 5 | 0 | e: pp-unterminated-header-name.c:1 |
| `-Wundef as warning: '_' is not defined; it evaluates to N` | 0 | 0 | 0 | 0 | 0 | 7 | r: pragma-system-header.h:3 (pp-system-header-diagnostics.c -std=c89 -pedantic-errors -Wundef -is...) |
| `error: expected expression` | 4 | 1 | 15 | 4 | 1 | 0 | m: parser-expected-closing-parenthesis-in-statement.c:1; e: pp-unexpected-end-of-input.c:3 |
| `-Wunknown-pragmas` | 4 | 0 | 9 | 4 | 0 | 0 | m: pp-extra-tokens-after-pragma-operator.c:1 |
| `error: use of undeclared identifier '_'` | 4 | 0 | 15 | 4 | 0 | 0 | m: parser-expected-closing-square-bracket-in-subscript.c:1 |
| `-Wextra-tokens as warning: extra tokens at end of '_' directive` | 0 | 0 | 0 | 0 | 0 | 4 | r: pp-extra-tokens-after-ifdef-directive.c:1 |
| `-Winitializer-overrides as warning: initializer overrides prior initialization of this subobject` | 0 | 0 | 0 | 0 | 0 | 9 | r: sema-initializer-overrides.c:3 (-std=gnu11) |
| `-Wunused-value` | 2 | 1 | 26 | 5 | 3 | 0 | m: parser-expected-goto-label.c:1; e: sema-builtin-designators.c:2 (-std=gnu11) |
| `error: initializer element is not a compile-time constant` | 3 | 0 | 10 | 5 | 0 | 0 | m: pp-hash-operator-must-be-followed-by-a-macro-argument.c:2 |
| `-Wc2y-extensions` | 2 | 1 | 12 | 2 | 1 | 0 | m: parser-case-range-c17.c:3 (-std=c17 -pedantic); e: language-integration-policy.c:1 (-std=gnu17 -fms-extensions -pedantic) |

### clang: flow

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wmissing-prototypes` | 151 | 0 | 0 | 151 | 0 | 0 | m: address_always_true.c:6 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Wunreachable-code` | 8 | 0 | 0 | 8 | 0 | 0 | m: function_always_true.c:8 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Warray-bounds` | 3 | 0 | 0 | 6 | 0 | 0 | m: bounds_constant.c:8 (-Wall -Wextra) |
| `-Wsign-conversion` | 3 | 0 | 0 | 3 | 0 | 0 | m: conversion_enum.c:8 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Wstrict-prototypes` | 2 | 0 | 0 | 2 | 0 | 0 | m: missing_prototype.c:6 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Wconstant-logical-operand` | 1 | 0 | 0 | 2 | 0 | 0 | m: logical_constant.c:8 (-Wall -Wextra) |
| `-Wint-in-bool-context` | 1 | 0 | 0 | 2 | 0 | 0 | m: int_in_bool_context.c:8 (-Wall -Wextra) |
| `-Wmemset-transposed-args` | 1 | 0 | 0 | 2 | 0 | 0 | m: memset_args.c:8 (-Wall -Wextra) |
| `-Wmisleading-indentation` | 1 | 0 | 0 | 2 | 0 | 0 | m: misleading_indent.c:10 (-Wall -Wextra) |
| `-Wnull-dereference` | 1 | 0 | 0 | 2 | 0 | 0 | m: null_deref.c:8 (-Wall -Wextra) |
| `-Wself-assign` | 1 | 0 | 0 | 2 | 0 | 0 | m: assign_self.c:8 (-Wall -Wextra) |
| `-Wsizeof-pointer-div` | 1 | 0 | 0 | 2 | 0 | 0 | m: sizeof_pointer.c:8 (-Wall -Wextra) |
| `-Wstring-compare` | 1 | 0 | 0 | 2 | 0 | 0 | m: char_comparison_literal.c:8 (-Wall -Wextra) |
| `-Wstring-plus-int` | 1 | 0 | 0 | 2 | 0 | 0 | m: string_plus_int.c:8 (-Wall -Wextra) |
| `-Wtautological-bitwise-compare` | 1 | 0 | 0 | 2 | 0 | 0 | m: bitwise_compare.c:8 (-Wall -Wextra) |

### clang: gcc-testsuite

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wunknown-attributes` | 716 | 1 | 311 | 8493 | 1 | 0 | m: gcc.c-torture/compile/dll.c:4 (-std=gnu17 -Wall -Wextra); e: gcc.dg/nonnull-9.c:21 (-std=gnu17 -Wall -Wextra) |
| `-Wstrict-prototypes` | 326 | 0 | 0 | 1381 | 0 | 0 | m: gcc.c-torture/compile/20000314-1.c:5 (-std=c99 -Wall -Wextra -pedantic) |
| `-Wimplicit-function-declaration` | 228 | 48 | 1004 | 1733 | 274 | 0 | m: gcc.c-torture/compile/20000105-1.c:6 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/920625-2.c:73 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-value` | 108 | 21 | 2592 | 4324 | 509 | 0 | m: gcc.c-torture/compile/20000701-1.c:4 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/pr37327.c:40 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-parameter` | 61 | 42 | 8797 | 200 | 98 | 0 | m: gcc.c-torture/compile/20010605-1.c:2 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/limits-fndefn.c:23 (-std=gnu17 -Wall -Wextra) |
| `error: use of undeclared identifier '_'` | 92 | 11 | 4176 | 1215 | 34 | 0 | m: gcc.c-torture/compile/20010226-1.c:21 (-std=gnu17 -Wall -Wextra); e: gcc.dg/builtins-45.c:30 (-std=gnu17 -Wall -Wextra) |
| `error: expected '_' after top level declarator` | 63 | 0 | 351 | 275 | 0 | 0 | m: gcc.dg/builtin-tgmath-3.c:57 (-std=gnu17 -Wall -Wextra) |
| `-Wimplicit-int` | 60 | 2 | 3588 | 240 | 2 | 0 | m: gcc.c-torture/compile/20040317-3.c:3 (-std=gnu17 -Wall -Wextra); e: gcc.dg/c11-noreturn-5.c:15 (-std=gnu17 -Wall -Wextra) |
| `-Wimplicit-function-declaration as error: use of undeclared identifier '_'` | 0 | 0 | 0 | 0 | 0 | 225 | r: gcc.c-torture/compile/930623-1.c:10 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-variable` | 30 | 27 | 7371 | 146 | 1140 | 0 | m: gcc.c-torture/compile/20000804-1.c:16 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/pr22269.c:8 (-std=gnu17 -Wall -Wextra) |
| `-Wdeprecated-non-prototype` | 36 | 19 | 1778 | 87 | 131 | 0 | m: gcc.c-torture/execute/920428-2.c:5 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/execute/pr117432.c:46 (-std=gnu17 -Wall -Wextra) |
| `-Warray-bounds` | 51 | 0 | 0 | 237 | 0 | 0 | m: gcc.c-torture/compile/20050206-1.c:5 (-std=gnu17 -Wall -Wextra) |
| `-Wignored-attributes` | 38 | 11 | 48 | 211 | 29 | 0 | m: gcc.c-torture/compile/20031112-1.c:2 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/pr43288.c:1 (-std=gnu17 -Wall -Wextra) |
| `error: expected identifier or '_'` | 28 | 20 | 30 | 85 | 796 | 0 | m: gcc.dg/asm-qual-3.c:5 (-std=gnu17 -Wall -Wextra); e: gcc.dg/asm-qual-1.c:11 (-std=gnu17 -Wall -Wextra) |
| `-Wunknown-pragmas` | 47 | 0 | 6 | 142 | 0 | 0 | m: gcc.c-torture/compile/attr-complex-method-2.c:4 (-std=gnu17 -Wall -Wextra) |

### clang: programs

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `error: use of undeclared identifier '_'` | 12 | 3 | 271 | 80 | 9 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/constexpr_objects.c:15 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/builtin_apply.c:245 (-Wall -Wextra) |
| `-Wimplicit-function-declaration` | 12 | 0 | 3 | 83 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/decimal_float_builtins.c:105 (-Wall -Wextra) |
| `-Wimplicit-function-declaration as error: use of undeclared identifier '_'` | 0 | 0 | 0 | 0 | 0 | 188 | r: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/builtin_apply.c:27 (-Wall -Wextra) |
| `error: invalid floating constant '_'` | 0 | 6 | 0 | 0 | 82 | 0 | e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/decimal_float_builtins.c:59 (-Wall -Wextra) |
| `error: invalid suffix '_' on floating constant` | 5 | 0 | 421 | 28 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/decimal_float_builtins.c:105 (-Wall -Wextra) |
| `-Wint-conversion` | 4 | 1 | 5 | 15 | 1 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/builtin_apply.c:225 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/inferred_auto.c:16 (-Wall -Wextra) |
| `-Wunknown-attributes` | 5 | 0 | 55 | 10 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_object_size_bounds.c:28 (-Wall -Wextra) |
| `error: function definition is not allowed here` | 1 | 4 | 65 | 2 | 4 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/variable_record_sites.c:35 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/nested_functions.c:18 (-Wall -Wextra) |
| `-Wimplicit-const-int-float-conversion` | 2 | 2 | 596 | 304 | 3 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/complex_half.c:71 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/atomic_half.c:116 (-Wall -Wextra) |
| `error: static-storage initializer requires a constant expression` | 0 | 4 | 0 | 0 | 262 | 0 | e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/constexpr_objects.c:11 (-Wall -Wextra) |
| `error: use of undeclared identifier '_'; did you mean '_'?` | 4 | 0 | 24 | 56 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/decimal_float_exceptions.c:37 (-Wall -Wextra) |
| `-Wunused-parameter` | 4 | 0 | 116 | 8 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_selection_declarations.c:10 (-Wall -Wextra) |
| `-Wbitfield-constant-conversion` | 4 | 0 | 0 | 5 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_c23_fixed_enum.c:58 (-Wall -Wextra) |
| `error: expected expression` | 3 | 0 | 0 | 19 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_named_loops.c:86 (-Wall -Wextra) |
| `-Wformat` | 2 | 1 | 15 | 15 | 1 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_c23_enum_values.c:49 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/inferred_auto.c:59 (-Wall -Wextra) |

### clang: realworld-strict

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wimplicit-int-conversion` | 298 | 0 | 0 | 1552 | 0 | 0 | m: inc/bearssl_ssl.h:1253 (bearssl-0.6/src/aead/ccm.c -Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wundef as warning: '_' is not defined; it evaluates to N` | 0 | 0 | 0 | 0 | 0 | 8459 | r: inc/bearssl_hash.h:727 (bearssl-0.6/src/aead/ccm.c -Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wsign-conversion` | 70 | 0 | 0 | 1702 | 0 | 0 | m: src/aead/ccm.c:345 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wshorten-64-to-32` | 28 | 0 | 0 | 156 | 0 | 0 | m: src/int/i15_modpow2.c:139 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wcast-qual` | 26 | 0 | 0 | 273 | 0 | 0 | m: src/hash/ghash_pclmul.c:304 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wmissing-prototypes` | 3 | 0 | 0 | 4 | 0 | 0 | m: lz4.c:1587 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wincompatible-pointer-types-discards-qualifiers` | 1 | 0 | 0 | 60 | 0 | 0 | m: sqlite3.c:31878 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wimplicit-int-float-conversion` | 1 | 0 | 0 | 9 | 0 | 0 | m: sqlite3.c:25589 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wimplicit-float-conversion` | 1 | 0 | 0 | 3 | 0 | 0 | m: sqlite3.c:25105 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wstrict-prototypes` | 1 | 0 | 0 | 1 | 0 | 0 | m: src/rsa/rsa_i62_keygen.c:43 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wgnu-label-as-value as -Wpedantic` | 0 | 0 | 0 | 0 | 0 | 161 | r: ljumptab.h:28 (src/lvm.c -Wall -Wextra -pedantic -Wshadow -Wmi...) |

### gcc: realworld

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wimplicit-function-declaration` | 0 | 2 | 5 | 0 | 5 | 0 | e: gzlib.c:14 (-Wall -Wextra) |
| `-Wunused-value` | 1 | 0 | 0 | 4 | 0 | 0 | m: src/emitter.c:28 (-Wall -Wextra) |

### gcc: fixtures

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wpedantic` | 3 | 2 | 89 | 4 | 3 | 0 | m: sema-array-compound-literal-gcc.c:14 (--compiler-identity=gcc -std=gnu17 -p...); e: sema-array-compound-literal-gcc.c:23 (--compiler-identity=gcc -std=gnu17 -p...) |
| `-Wreturn-type` | 2 | 1 | 11 | 2 | 1 | 0 | m: sema-global-register-gcc.c:20 (--compiler-identity=gcc --diagnostic-...); e: sema-asm-operand-return-gcc.c:8 (--compiler-identity=gcc --diagnostic-...) |
| `-Wundef as warning: '_' is not defined; it evaluates to N` | 0 | 0 | 0 | 0 | 0 | 4 | r: pragma-diagnostic-gcc.c:7 (--compiler-identity=gcc --diagnostic-...) |
| `-Wbuiltin-declaration-mismatch` | 2 | 0 | 1 | 2 | 0 | 0 | m: sema-permerrors-gcc.c:18 (--compiler-identity=gcc --diagnostic-...) |
| `-Wnonnull` | 0 | 1 | 0 | 0 | 10 | 0 | e: sema-nonnull-arguments-gcc.c:13 (--compiler-identity=gcc --diagnostic-...) |
| `-Wdiscarded-array-qualifiers` | 0 | 1 | 7 | 0 | 9 | 0 | e: sema-discards-array-qualifiers-gcc.c:15 (--compiler-identity=gcc --diagnostic-...) |
| `-Wattributes` | 0 | 1 | 3 | 0 | 7 | 0 | e: hardbool-gcc.c:17 (--compiler-identity=gcc --diagnostic-...) |
| `error: '_' attribute only supported on integral types` | 0 | 1 | 7 | 0 | 7 | 0 | e: hardbool-gcc.c:20 (--compiler-identity=gcc --diagnostic-...) |
| `error: '_' attribute requires different values for '_' and '_' for type '_'` | 0 | 1 | 1 | 0 | 4 | 0 | e: hardbool-gcc.c:18 (--compiler-identity=gcc --diagnostic-...) |
| `error: increment, decrement and compound assignment of a hardbool object are not supported` | 0 | 1 | 0 | 0 | 4 | 0 | e: hardbool-gcc.c:40 (--compiler-identity=gcc --diagnostic-...) |
| `error: an atomic builtin on a hardbool object is not supported` | 0 | 1 | 0 | 0 | 3 | 0 | e: hardbool-gcc.c:69 (--compiler-identity=gcc --diagnostic-...) |
| `-Wdiscarded-qualifiers` | 0 | 1 | 23 | 0 | 2 | 0 | e: sema-discards-array-qualifiers-gcc.c:25 (--compiler-identity=gcc --diagnostic-...) |
| `-Wpragmas` | 1 | 1 | 16 | 1 | 1 | 0 | m: pragma-diagnostic-malformed-gcc.c:19 (--compiler-identity=gcc --diagnostic-...); e: <pragma string>:1 (pragma-diagnostic-malformed-gcc.c --compiler-identity=gcc --diagnostic-...) |
| `-Wpsabi` | 1 | 0 | 0 | 2 | 0 | 0 | m: sema-x86-immediates-gcc.c:2 (--compiler-identity=gcc --diagnostic-...) |
| `-Wunused-function` | 1 | 0 | 9 | 2 | 0 | 0 | m: sema-unused-order-syntax-only-gcc.c:8 (--compiler-identity=gcc --diagnostic-...) |

### gcc: flow

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wmissing-prototypes` | 148 | 0 | 0 | 148 | 0 | 0 | m: address_always_true.c:6 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Wmisleading-indentation` | 7 | 0 | 0 | 14 | 0 | 0 | m: empty_body_for.c:8 (-Wall -Wextra) |
| `-Wstrict-prototypes` | 4 | 0 | 0 | 4 | 0 | 0 | m: missing_prototype.c:6 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Waddress` | 2 | 0 | 0 | 4 | 0 | 0 | m: address_always_true.c:8 (-Wall -Wextra) |
| `-Wtautological-compare` | 2 | 0 | 0 | 4 | 0 | 0 | m: bitwise_compare.c:8 (-Wall -Wextra) |
| `-Wsign-conversion` | 2 | 0 | 0 | 3 | 0 | 0 | m: conversion_sign.c:8 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Wfloat-conversion` | 2 | 0 | 0 | 2 | 0 | 0 | m: conversion_float.c:8 (-Wall -Wextra -Wshadow -Wconversion -...) |
| `-Waddress as -Wpointer-bool-conversion` | 0 | 0 | 0 | 0 | 0 | 4 | r: array_always_true.c:8 (-Wall -Wextra) |
| `-Wunused-variable` | 1 | 0 | 22 | 4 | 0 | 0 | m: unused_after_syntax_error.c:8 (-Wall -Wextra) |
| `-Wbool-compare` | 1 | 0 | 0 | 2 | 0 | 0 | m: bool_compare.c:8 (-Wall -Wextra) |
| `-Wchar-subscripts` | 1 | 0 | 0 | 2 | 0 | 0 | m: conversion_char_subscript.c:8 (-Wall -Wextra) |
| `-Wextra` | 1 | 0 | 0 | 2 | 0 | 0 | m: pointer_compare_zero.c:8 (-Wall -Wextra) |
| `-Wint-in-bool-context` | 1 | 0 | 0 | 2 | 0 | 0 | m: int_in_bool_context.c:8 (-Wall -Wextra) |
| `-Wmemset-transposed-args` | 1 | 0 | 0 | 2 | 0 | 0 | m: memset_args.c:8 (-Wall -Wextra) |
| `-Wsequence-point` | 1 | 0 | 0 | 2 | 0 | 0 | m: unsequenced.c:8 (-Wall -Wextra) |

### gcc: gcc-testsuite

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wbuiltin-declaration-mismatch` | 249 | 0 | 0 | 2226 | 0 | 0 | m: gcc.c-torture/compile/20000314-2.c:1 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-variable` | 114 | 35 | 18021 | 376 | 254 | 0 | m: gcc.c-torture/compile/20041005-1.c:5 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/20001018-1.c:4 (-std=gnu17 -Wall -Wextra) |
| `-Wattributes` | 113 | 36 | 135 | 788 | 249 | 0 | m: gcc.c-torture/compile/dll.c:4 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/20190827-1.c:104 (-std=gnu17 -Wall -Wextra) |
| `-Wreturn-type` | 116 | 13 | 1125 | 251 | 61 | 0 | m: gcc.c-torture/compile/20060202-1.c:44 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/20020927-1.c:27 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-value` | 107 | 18 | 4856 | 2254 | 43 | 0 | m: gcc.c-torture/compile/20000701-1.c:6 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/20040317-1.c:3 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-parameter` | 109 | 3 | 8934 | 416 | 12 | 0 | m: gcc.c-torture/compile/dll.c:3 (-std=gnu17 -Wall -Wextra); e: gcc.dg/gnu23-attr-syntax-2.c:10 (-std=gnu17 -Wall -Wextra) |
| `-Wimplicit-function-declaration` | 46 | 58 | 1002 | 88 | 371 | 0 | m: gcc.c-torture/compile/900313-1.c:7 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/20031113-1.c:14 (-std=gnu17 -Wall -Wextra) |
| `-Wpedantic` | 50 | 57 | 1717 | 2807 | 4371 | 0 | m: gcc.c-torture/compile/920501-16.c:3 (-std=c99 -Wall -Wextra -pedantic); e: gcc.c-torture/compile/980511-1.c:4 (-std=c99 -Wall -Wextra -pedantic) |
| `-Wimplicit-int` | 56 | 3 | 3725 | 226 | 4 | 0 | m: gcc.c-torture/compile/dll.c:3 (-std=gnu17 -Wall -Wextra); e: gcc.dg/c11-noreturn-5.c:15 (-std=gnu17 -Wall -Wextra) |
| `error: expected '_' before '_'` | 45 | 0 | 1870 | 423 | 0 | 0 | m: gcc.dg/asm-qual-3.c:6 (-std=gnu17 -Wall -Wextra) |
| `-Woverflow` | 40 | 12 | 213 | 219 | 20 | 0 | m: gcc.c-torture/compile/20010209-1.c:5 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/20020409-1.c:7 (-std=gnu17 -Wall -Wextra) |
| `-Wmissing-braces` | 42 | 0 | 0 | 224 | 0 | 0 | m: gcc.c-torture/compile/20030305-1.c:14 (-std=gnu17 -Wall -Wextra) |
| `error: expected '_', found identifier '_'` | 0 | 42 | 0 | 0 | 69 | 0 | e: gcc.c-torture/compile/pr115143-2.c:9 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-function` | 38 | 5 | 179 | 104 | 5 | 0 | m: gcc.c-torture/compile/20010605-1.c:9 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/compile/dll.c:14 (-std=gnu17 -Wall -Wextra) |
| `-Wunused-but-set-variable` | 39 | 2 | 1162 | 71 | 2 | 0 | m: gcc.c-torture/compile/pr35431.c:5 (-std=gnu17 -Wall -Wextra); e: gcc.c-torture/execute/930526-1.c:8 (-std=gnu17 -Wall -Wextra) |

### gcc: programs

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `error: '_' undeclared (first use in this function)` | 4 | 5 | 158 | 13 | 7 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/constexpr_objects.c:54 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/exit_handlers.c:71 (-Wall -Wextra) |
| `warning: anonymous struct declared inside parameter list will not be visible outside of this defini` | 5 | 0 | 0 | 9 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/variable_record_dimensions.c:12 (-Wall -Wextra) |
| `-Wimplicit-function-declaration` | 5 | 0 | 4 | 8 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/stdbit.c:127 (-Wall -Wextra) |
| `error: inlining failed in call to '_' '_': target specific option mismatch` | 4 | 4 | 0 | 159 | 7 | 0 | m: /usr/lib/gcc/x86_64-linux-gnu/13/include/avx2intrin.h:815 (/home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/avx_vector_abi.c -Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/avx_vector_abi.c:147 (-Wall -Wextra) |
| `error: expected '_' before '_'` | 4 | 0 | 121 | 154 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/bit_int.c:15658 (-Wall -Wextra) |
| `-Wint-in-bool-context` | 4 | 0 | 0 | 22 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/atomic_compound_integers.c:83 (-Wall -Wextra) |
| `-Wpsabi` | 4 | 0 | 0 | 8 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/avx_vector_abi.c:146 (-Wall -Wextra) |
| `-Woverflow` | 3 | 1 | 44 | 4 | 2 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/complex_integers.c:24 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/x86_wide_immediates.c:42 (-Wall -Wextra) |
| `-Wformat=` | 3 | 1 | 2 | 3 | 2 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/complex_half.c:42 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/posix_string_names.c:16 (-Wall -Wextra) |
| `error: expected expression before '_'` | 3 | 0 | 0 | 19 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_named_loops.c:86 (-Wall -Wextra) |
| `-Wunused-value` | 2 | 1 | 8 | 7 | 2 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_selection_vla_lifetime.c:19 (-Wall -Wextra); e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/hardbool.c:127 (-Wall -Wextra) |
| `-Wreturn-type` | 3 | 0 | 1 | 4 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/compound_literal_storage.c:12 (-Wall -Wextra) |
| `-Woverride-init as warning: initializer overrides prior initialization of this subobject` | 0 | 0 | 0 | 0 | 0 | 11 | r: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/gcc_dg_flexible_designators.c:15 (-Wall -Wextra) |
| `-Wcast-function-type` | 2 | 0 | 0 | 42 | 0 | 0 | m: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/builtin_apply.c:18 (-Wall -Wextra) |
| `error: expected a declaration, found identifier '_'` | 0 | 2 | 0 | 0 | 6 | 0 | e: /home/agent/workspace/bcc-rust/worktrees/diagnostic-parity/tests/fixtures/programs/stdbit_clang.c:23 (-Wall -Wextra) |

### gcc: realworld-strict

| Class | Files missed | Files extra | Both | Missed | Extra | Regrouped | Examples |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `-Wsign-conversion` | 319 | 0 | 0 | 2091 | 0 | 0 | m: src/inner.h:1516 (bearssl-0.6/src/aead/ccm.c -Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wconversion` | 304 | 0 | 0 | 1850 | 0 | 0 | m: inc/bearssl_ssl.h:1253 (bearssl-0.6/src/aead/ccm.c -Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wundef as warning: '_' is not defined; it evaluates to N` | 0 | 0 | 0 | 0 | 0 | 7878 | r: inc/bearssl_hash.h:727 (bearssl-0.6/src/aead/ccm.c -Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wcast-qual` | 26 | 0 | 0 | 273 | 0 | 0 | m: src/hash/ghash_pclmul.c:304 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wmissing-prototypes` | 3 | 0 | 0 | 4 | 0 | 0 | m: lz4.c:1587 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wimplicit-function-declaration` | 0 | 2 | 5 | 0 | 5 | 0 | e: gzlib.c:14 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wpedantic` | 1 | 1 | 265 | 78 | 78 | 0 | m: ljumptab.h:12 (src/lvm.c -Wall -Wextra -pedantic -Wshadow -Wmi...); e: lvm.c:1181 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wdiscarded-qualifiers` | 1 | 0 | 0 | 60 | 0 | 0 | m: sqlite3.c:31878 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wunused-value` | 1 | 0 | 0 | 4 | 0 | 0 | m: src/emitter.c:28 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |
| `-Wfloat-conversion` | 1 | 0 | 0 | 3 | 0 | 0 | m: sqlite3.c:25103 (-Wall -Wextra -pedantic -Wshadow -Wmi...) |

The full per-class results (every row, examples) are in the evidence
directory, `build/scratch.diagparity` on the measuring host.
