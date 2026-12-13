Research date: 2026-12-13.

GCC 15.2.0's `gcc.dg` and `gcc.dg/torture` `dg-do run` tests were run through
bcc's optimized arms, A1 (bcc's optimizer, LLVM's code generator) and B1 (bcc's
optimizer, the native back end), under the GCC identity. The surveys since
2026-12-11 ([2026-12-12](gcc-dg-failures-2026-12-12.md)) run only A0 and B0,
so a test that passes there and fails with `--opt=bcc` had not been seen. An
object-size run reported three B1 compiler crashes (`20001108-1`,
`fastmath-1`, `ifelse-2`) that started this survey.

The compiler is the **dev-profile** binary of `main` at `579c24a8a`, and of
`agent/b1-crashes` (`main` plus the fix below). The 2,117 sources are the
2026-12-12 survey's.

## Commands

```sh
cargo build                                       # dev profile
python3 scripts/run_gcc_dg_execute.py --source <gcc-15.2.0> --bcc <bcc> \
    --arms A0,B0,A1,B1 --bcc-option=--compiler-identity=gcc \
    --target x86_64-unknown-linux-gnu --output <dir> --output-anywhere \
    --jobs 3 --timeout 60 --additional-sources --target-selectors --shouldfail
```

The runs and binaries are in `build/scratch.b1/` (`dg-main-gcc`, `dg-gcc`).

## Counts

| Binary | A0 pass | B0 pass | A1 pass | B1 pass |
| --- | ---: | ---: | ---: | ---: |
| `main` at `579c24a8a` | | | 1,978 | 1,981 |
| `agent/b1-crashes` | 1,980 | 1,982 | 1,981 | 1,984 |

`main` and the branch differ only in the three crashes. No other arm or test
changes.

## The three crashes

`20001108-1`, `fastmath-1` and `ifelse-2` made bcc panic in `gvn` ("only a
binary instruction has flags a pass may change", `optimizer/draft.rs`) under
the GCC identity, on every arm that runs the optimizer (`interpret-bcc`, A1,
B1), with `--emit=ir` too. The Clang identity, the unoptimized arms and
host gcc 13.3 at `-O2` with each test's options all pass.

The first bad commit is `f6fe8e46e` (#507), which gave `fcmp` a `signaling`
flag. Bisected on kept survey binaries: `fda59705e` (the branch's base) is
good, `2a8a8f252` (docs only after `f6fe8e46e`) is bad, and so are the
merges `1d5c04dd2` and everything after it on `main`.

Reduced:

```c
int main(void) {
    double x = 5.0;
    _Bool a = x > 10.0;   /* fcmp.f64 signaling ogt */
    _Bool b = x != x;     /* quiet */
    return a + b;
}
```

`combine` decides both comparisons. The draft records the decision beside
the instruction, so `v2`'s record stays `fcmp.f64 signaling ogt`, though the
IR prints the constant:

```text
*** IR after combine of @main ***
    v2 = iconst.i1 0          ; record: fcmp.f64 signaling ogt v0, v1
    v4 = iconst.i1 0          ; record: fcmp.f64 une v0, v0
```

`gvn` keys a decided instruction as its constant, so `v4` finds `v2` as its
twin. The merge then narrowed the twin's flags to those both records had, as
it does for `nsw` and `inbounds`; `v2` lost `signaling`, and `set_flags`,
which takes only binary operations, panicked. Before `f6fe8e46e` no
comparison had flags, and the narrowing of a decided binary operation was
harmless.

Fix (`optimizer/gvn.rs`): narrow the flags only when the key is a binary
operation's, the one key that leaves flags out. A comparison's key holds
its `signaling` flag, and a decided instruction is its constant. Tested by
`optimizer::tests::gvn::a_decided_signaling_comparison_merges_as_its_constant`
(red before the fix) and
`signaling_compares::a_decided_signaling_comparison_merges_with_an_equal_constant`.

## Tests that pass in A0 and B0 but fail in A1 or B1

| Test | A1 | B1 | Cause |
| --- | --- | --- | --- |
| `20001108-1` | crash | crash | `gvn` flag narrowing, above; fixed |
| `fastmath-1` | crash | crash | the same; fixed |
| `ifelse-2` | crash | crash | the same; fixed |
| `field-merge-6` | wrong result | wrong result | `dg-shouldfail`: the test needs the load through a null `b.p` to run, but `f`'s result is unused, so inlining and dead-code elimination drop the loads and the program exits with 0. Host gcc 13.3 at `-O` and `-O2` exits with 0 too. The test asserts that the dereference is kept; not a bcc bug. |

## Other differences between the arms

These pass in an optimized arm and fail in an unoptimized one, or differ by
back end, and are not optimizer bugs:

- `atomic-store-6`: link errors in A0 and A1 (LLVM back end), passes in B0
  and B1.
- `fwrapv-2`, `va-arg-pack-len-1`: wrong results in A0, B0 and A1, pass in B1
  only.
- `torture/bfloat16-builtin-issignaling-1`: wrong result in A0 only.
- `torture/pr27302`: undefined `link_error` in A0 and B0, passes in A1 and
  B1, whose optimizer decides the comparisons guarding the calls, as the
  test expects of an optimizing compiler.

## Torture `execute` survey on A1 and B1

The four torture runs of the 2026-12-12 survey (`top` and `rec`, each under
both identities) on arms A1 and B1 with the branch's binary, against that
survey's `main` at `1d5c04dd2`: no test regresses. `ieee/fp-cmp-7` (Clang
identity) and `ieee/compare-fp-3` (GCC identity) now link and pass in both
arms, from changes on `main` since `1d5c04dd2`.

| Run | A1 pass, `1d5c04dd2` → branch | B1 pass, `1d5c04dd2` → branch |
| --- | ---: | ---: |
| `top` (Clang identity, 1,677) | 1,581 → 1,581 | 1,582 → 1,582 |
| `top`, GCC identity | 1,666 → 1,666 | 1,668 → 1,668 |
| `rec` (Clang identity, 1,890) | 1,649 → 1,650 | 1,650 → 1,651 |
| `rec`, GCC identity | 1,733 → 1,734 | 1,735 → 1,736 |
