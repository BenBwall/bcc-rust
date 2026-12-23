#!/usr/bin/env python3
"""Edge-input check of bcc's exact AVX-512 emulations against the hardware.

The AVX-512 headers (`scripts/generate_avx512_headers.py`) compute some
instructions in C rather than with the instruction: VGETEXP, VGETMANT,
VRNDSCALE, VFIXUPIMM, VFPCLASS, the embedded-rounding conversions, the
64-bit conversions, the floating reductions and VFMADDSUB. This script
checks each, values and exception flags both, against a build of the same
program by the pinned Clang, which emits the instructions themselves, on
this host (it needs AVX512F, VL and DQ).

The program runs every case under each of MXCSR's four rounding modes with
the flags cleared before the call, and prints the result's bytes and the
six flags MXCSR collected (the denormal-operand flag too, which `fenv.h`
leaves out). The operands come from a pool of edge values (signed zeros,
the smallest and largest denormals and normal numbers, ones, halves and
other rounding boundaries, infinities, quiet and signaling NaNs with
payloads, values around the integer limits) and from random bits; each
masked form runs with an all-ones, a zero and a random mask; and the
immediates cover each instruction's fields at their boundaries. The
optimizing arm builds with `-frounding-math`, since the flags and modes are
observable only under `FENV_ACCESS` (C99 §7.6.1p2). The interpreter, which
runs no MXCSR access, reads no flags after the SSE instructions it runs
and runs them only to nearest (it refuses each by name), compares values
to nearest only, against a build of that variant by Clang.

    python3 scripts/avx512_exact_check.py --bcc <bcc-rust> --output <dir> \\
        [--arms A0,A3,I0] [--trials 48]

A line of an arm that differs from Clang's is a failure: the script prints
the first ones per case and exits 1. Linux x86-64 with AVX-512 only.
"""

import argparse
import re
import random
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CLANG = ROOT / "target/llvm/bin/clang"
FEATURES = "-mavx512f -mavx512vl -mavx512dq -mavx512bw"
# MXCSR's control states each case runs in: none, denormals-are-zero,
# flush-to-zero, both.
CONTROLS = (0, 0x40, 0x8000, 0x8040)
ARMS = {
    "A0": ["--llvm-opt=O0"],
    # Flags are observable only under `FENV_ACCESS` (C99 §7.6.1p2), which
    # `-frounding-math` puts the whole unit, the headers too, under.
    "A3": ["--opt=bcc", "--llvm-opt=O2", "-frounding-math"],
    "I0": ["--interpret", "--interpret-step-limit=0"],
    "B0": ["--backend=native"],
}

F64 = [0x0, 0x8000000000000000, 0x1, 0x8000000000000001, 0x000FFFFFFFFFFFFF, 0x800FFFFFFFFFFFFF,
       0x0008000000000000, 0x0010000000000000, 0x8010000000000000, 0x3FF0000000000000,
       0xBFF0000000000000, 0x3FE0000000000000, 0xBFE0000000000000, 0x3FF8000000000000,
       0xC004000000000000, 0x3FF0000000000001, 0x3FEFFFFFFFFFFFFF, 0x4330000000000000,
       0x4330000000000001, 0x432FFFFFFFFFFFFF, 0x41DFFFFFFFC00000, 0x41E0000000000000,
       0xC1E0000000000000, 0xC1E0000000100000, 0x43E0000000000000, 0xC3E0000000000000,
       0x7FEFFFFFFFFFFFFF, 0xFFEFFFFFFFFFFFFF, 0x7FF0000000000000, 0xFFF0000000000000,
       0x7FF8000000000000, 0xFFF8000000000000, 0x7FF8000000001234, 0x7FF0000000000001,
       0xFFF4000000000ABC, 0x400921FB54442D18, 0x3FB999999999999A, 0x4059000000000000,
       0x40C3880000000000, 0x3F1A36E2EB1C432D]
F32 = [0x0, 0x80000000, 0x1, 0x80000001, 0x007FFFFF, 0x807FFFFF, 0x00400000, 0x00800000, 0x80800000,
       0x3F800000, 0xBF800000, 0x3F000000, 0xBF000000, 0x3FC00000, 0xC0200000, 0x3F800001,
       0x3F7FFFFF, 0x4B000000, 0x4B000001, 0x4AFFFFFF, 0x4EFFFFFF, 0x4F000000, 0xCF000000,
       0xCF000001, 0x5F000000, 0xDF000000, 0x7F7FFFFF, 0xFF7FFFFF, 0x7F800000, 0xFF800000,
       0x7FC00000, 0xFFC00000, 0x7FC01234, 0x7F800001, 0xFFA00ABC, 0x40490FDB, 0x3DCCCCCD,
       0x42C80000, 0x461C4000, 0x38D1B717]


def imm_list(name):
    """The immediates each case runs with."""
    if "roundscale" in name:
        return [m << 4 | low for m in (0, 1, 3, 15) for low in range(16)]
    if "getmant" in name:
        return [(b, c) for b in range(4) for c in range(3)]
    if "fixupimm" in name:
        return [0, 0xFF, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x5A]
    if "fpclass" in name:
        return [1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0xFF, 0x81, 0x22]
    if "cvt_round" in name:
        return [4, 8, 9, 10, 11]
    return [None]


def cases():
    """(name, C expression with `a`, `b`, `c`, `t`, `m` and `IMM`, the
    lane type of the float operands, the mask width or 0)."""
    out = []
    for lane, bits in (("pd", 512), ("ps", 512)):
        t = "__m512d" if lane == "pd" else "__m512"
        n = 8 if lane == "pd" else 16
        out += [(f"_mm512_getexp_{lane}", "_mm512_getexp_{l}(a)", lane, 0),
                (f"_mm512_mask_getexp_{lane}", "_mm512_mask_getexp_{l}(b, m, a)", lane, n),
                (f"_mm512_maskz_getexp_{lane}", "_mm512_maskz_getexp_{l}(m, a)", lane, n),
                (f"_mm512_getmant_{lane}", "_mm512_getmant_{l}(a, IMM0, IMM1)", lane, 0),
                (f"_mm512_mask_getmant_{lane}", "_mm512_mask_getmant_{l}(b, m, a, IMM0, IMM1)", lane, n),
                (f"_mm512_roundscale_{lane}", "_mm512_roundscale_{l}(a, IMM)", lane, 0),
                (f"_mm512_maskz_roundscale_{lane}", "_mm512_maskz_roundscale_{l}(m, a, IMM)", lane, n),
                (f"_mm512_fixupimm_{lane}", "_mm512_fixupimm_{l}(a, b, t, IMM)", lane, 0),
                (f"_mm512_mask_fixupimm_{lane}", "_mm512_mask_fixupimm_{l}(a, m, b, t, IMM)", lane, n),
                (f"_mm512_maskz_fixupimm_{lane}", "_mm512_maskz_fixupimm_{l}(m, a, b, t, IMM)", lane, n),
                (f"_mm512_fpclass_{lane}_mask", "_mm512_fpclass_{l}_mask(a, IMM)", lane, 0),
                (f"_mm512_cvt_round{lane}_epi32", "_mm512_cvt_round{l}_epi32(a, IMM)", lane, 0),
                (f"_mm512_maskz_cvt_round{lane}_epi32", "_mm512_maskz_cvt_round{l}_epi32(m, a, IMM)", lane, n),
                (f"_mm512_reduce_add_{lane}", "_mm512_reduce_add_{l}(a)", lane, 0),
                (f"_mm512_reduce_mul_{lane}", "_mm512_reduce_mul_{l}(a)", lane, 0),
                (f"_mm512_reduce_max_{lane}", "_mm512_reduce_max_{l}(a)", lane, 0),
                (f"_mm512_reduce_min_{lane}", "_mm512_reduce_min_{l}(a)", lane, 0),
                (f"_mm512_mask_reduce_add_{lane}", "_mm512_mask_reduce_add_{l}(m, a)", lane, n),
                (f"_mm512_mask_reduce_mul_{lane}", "_mm512_mask_reduce_mul_{l}(m, a)", lane, n),
                (f"_mm512_mask_reduce_max_{lane}", "_mm512_mask_reduce_max_{l}(m, a)", lane, n),
                (f"_mm512_mask_reduce_min_{lane}", "_mm512_mask_reduce_min_{l}(m, a)", lane, n),
                (f"_mm512_fmaddsub_{lane}", "_mm512_fmaddsub_{l}(a, b, c)", lane, 0),
                (f"_mm512_mask_fmsubadd_{lane}", "_mm512_mask_fmsubadd_{l}(a, m, b, c)", lane, n),
                (f"_mm512_maskz_fmaddsub_{lane}", "_mm512_maskz_fmaddsub_{l}(m, a, b, c)", lane, n)]
        del t
    for bits, p in ((512, "_mm512"), (256, "_mm256"), (128, "_mm")):
        n = bits // 64
        out += [(f"{p}_cvtpd_epi64", f"{p}_cvtpd_epi64(A)", "pd", 0),
                (f"{p}_cvttpd_epi64", f"{p}_cvttpd_epi64(A)", "pd", 0),
                (f"{p}_mask_cvtpd_epi64", f"{p}_mask_cvtpd_epi64(I, m, A)", "pd", n),
                (f"{p}_cvtps_epi64", f"{p}_cvtps_epi64(H)", "ps", 0),
                (f"{p}_maskz_cvttps_epi64", f"{p}_maskz_cvttps_epi64(m, H)", "ps", n),
                (f"{p}_cvtepi64_pd", f"{p}_cvtepi64_pd(I)", "pd", 0),
                (f"{p}_maskz_cvtepi64_pd", f"{p}_maskz_cvtepi64_pd(m, I)", "pd", n),
                (f"{p}_cvtepi64_ps", f"{p}_cvtepi64_ps(I)", "pd", 0),
                (f"{p}_mask_cvtepi64_ps", f"{p}_mask_cvtepi64_ps(HW, m, I)", "pd", n),
                (f"{p}_fpclass_pd_mask", f"{p}_fpclass_pd_mask(A, IMM)", "pd", 0)]
    return out


# The operands of a `bits`-bit case: `A` (doubles) and `I` (64-bit
# integers) of the case's width, `H` floats of half its width, `HW` a float
# passthrough of that width.
WIDTH_OPERANDS = {512: ("__m512d", "__m512i", "__m256", "__m256"),
                  256: ("__m256d", "__m256i", "__m128", "__m128"),
                  128: ("__m128d", "__m128i", "__m128", "__m128")}

PRELUDE = r"""#include <immintrin.h>
#include <stdio.h>
#include <string.h>
static unsigned char pool[%(pool_size)d] __attribute__((aligned(64)));
static unsigned long long seeds[%(trials)d];
static void dump(const char *tag, int trial, int ctl, int mode, int mask, const void *p, unsigned n,
                 unsigned flags) {
  const unsigned char *b = p;
  printf("%%s/%%d/%%d/%%d/%%d:", tag, trial, ctl, mode, mask);
  for (unsigned i = 0; i < n; i++)
    printf("%%02x", b[i]);
  printf(" f%%02x\n", flags);
}
#ifdef REFERENCE
/* VFMADDSUB and VFMSUBADD in the encodings Intel documents for the
   intrinsics (132 with A the destination for the mask forms) or Clang uses
   (213 with B the destination): each writes the product A * B, so its NaN
   is the first of A, B and C, and C's sign is never flipped, where Clang's
   build of fmsubadd negates C. */
#define FMA_REFERENCE(name, type, op213, op132)                                        \
  static __attribute__((target("avx512f"))) type ref_##name(type a, type b, type c) { \
    __asm__ volatile(op213 " %%2, %%1, %%0" : "+v"(b) : "v"(a), "v"(c));                  \
    return b;                                                                         \
  }                                                                                   \
  static __attribute__((target("avx512f"))) type ref_mask_##name(type a, unsigned m, type b, type c) { \
    __asm__ volatile("kmovw %%3, %%%%k1\n\t" op132 " %%2, %%1, %%0%%{%%%%k1%%}"                  \
                     : "+v"(a) : "v"(c), "v"(b), "r"(m) : "k1");                      \
    return a;                                                                         \
  }                                                                                   \
  static __attribute__((target("avx512f"))) type ref_maskz_##name(unsigned m, type a, type b, type c) { \
    __asm__ volatile("kmovw %%3, %%%%k1\n\t" op213 " %%2, %%1, %%0%%{%%%%k1%%}%%{z%%}"             \
                     : "+v"(b) : "v"(a), "v"(c), "r"(m) : "k1");                      \
    return b;                                                                         \
  }
FMA_REFERENCE(fmaddsub_ps, __m512, "vfmaddsub213ps", "vfmaddsub132ps")
FMA_REFERENCE(fmaddsub_pd, __m512d, "vfmaddsub213pd", "vfmaddsub132pd")
FMA_REFERENCE(fmsubadd_ps, __m512, "vfmsubadd213ps", "vfmsubadd132ps")
FMA_REFERENCE(fmsubadd_pd, __m512d, "vfmsubadd213pd", "vfmsubadd132pd")
#define _mm512_fmaddsub_ps ref_fmaddsub_ps
#define _mm512_fmaddsub_pd ref_fmaddsub_pd
#define _mm512_fmsubadd_ps ref_fmsubadd_ps
#define _mm512_fmsubadd_pd ref_fmsubadd_pd
#define _mm512_mask_fmaddsub_ps(a, m, b, c) ref_mask_fmaddsub_ps(a, (unsigned)(m), b, c)
#define _mm512_mask_fmaddsub_pd(a, m, b, c) ref_mask_fmaddsub_pd(a, (unsigned)(m), b, c)
#define _mm512_mask_fmsubadd_ps(a, m, b, c) ref_mask_fmsubadd_ps(a, (unsigned)(m), b, c)
#define _mm512_mask_fmsubadd_pd(a, m, b, c) ref_mask_fmsubadd_pd(a, (unsigned)(m), b, c)
#define _mm512_maskz_fmaddsub_ps(m, a, b, c) ref_maskz_fmaddsub_ps((unsigned)(m), a, b, c)
#define _mm512_maskz_fmaddsub_pd(m, a, b, c) ref_maskz_fmaddsub_pd((unsigned)(m), a, b, c)
#define _mm512_maskz_fmsubadd_ps(m, a, b, c) ref_maskz_fmsubadd_ps((unsigned)(m), a, b, c)
#define _mm512_maskz_fmsubadd_pd(m, a, b, c) ref_maskz_fmsubadd_pd((unsigned)(m), a, b, c)
#endif
static unsigned long long masks[3] = {~0ull, 0, 0};
/* MXCSR's denormals-are-zero (0x40) and flush-to-zero (0x8000) bits. */
#ifdef CHECK_FENV
static const unsigned controls[] = {0};
#else
static const unsigned controls[] = {%(controls)s};
#endif
#define CONTROLS (sizeof controls / sizeof controls[0])
/* The reference of a masked form: the lanes its mask leaves out hold 2,
   which raises nothing in any of these operations, so that Clang's -O0
   build, which computes those lanes unmasked and blends, raises what the
   masked instruction raises; their results are not selected. */
static void quiet_lanes(void *p, unsigned size, unsigned width, unsigned long long m, int integer) {
  unsigned char *b = p;
  for (unsigned i = 0; i < size / width; i++) {
    if (m >> i & 1)
      continue;
    if (integer) {
      unsigned long long two = 2;
      memcpy(b + i * width, &two, width);
    } else if (width == 4) {
      float two = 2;
      memcpy(b + i * width, &two, 4);
    } else {
      double two = 2;
      memcpy(b + i * width, &two, 8);
    }
  }
}
#ifdef CHECK_FENV
/* The interpreter runs no MXCSR access: <fenv.h>'s modes and flags, which
   leave the denormal flag out. */
#include <fenv.h>
static const int modes[4] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
#define SET_MODE(c, m) ((void)(c), feclearexcept(FE_ALL_EXCEPT), fesetround(modes[m]))
#define FLAGS() ((fetestexcept(FE_INVALID) ? 1 : 0) | (fetestexcept(FE_DIVBYZERO) ? 4 : 0) | \
                 (fetestexcept(FE_OVERFLOW) ? 8 : 0) | (fetestexcept(FE_UNDERFLOW) ? 16 : 0) | \
                 (fetestexcept(FE_INEXACT) ? 32 : 0))
#define RESET() (feclearexcept(FE_ALL_EXCEPT), fesetround(FE_TONEAREST))
#ifdef CHECK_NO_FLAGS
/* The interpreter refuses by name to read the flags after an SSE
   instruction it runs, or to run one in another mode than to nearest:
   values only, to nearest. */
#undef FLAGS
#define FLAGS() 0
#undef SET_MODE
#define SET_MODE(c, m) ((void)(c), (void)(m), feclearexcept(FE_ALL_EXCEPT))
#endif
#else
#define SET_MODE(c, m) _mm_setcsr(0x1F80 | (c) | (m) << 13)
#define FLAGS() (_mm_getcsr() & 0x3F)
#define RESET() _mm_setcsr(0x1F80)
#endif
"""


def case_function(index, name, expr, lane, nmask, imm, trials):
    """One C function: the case under every trial, mode and mask."""
    l = lane
    body = expr.replace("{l}", l)
    if isinstance(imm, tuple):
        body = body.replace("IMM0", str(imm[0])).replace("IMM1", str(imm[1]))
        tag = f"{name}#{imm[0]},{imm[1]}"
    else:
        body = body.replace("IMM", str(imm)) if imm is not None else body
        tag = name + (f"#{imm}" if imm is not None else "")
    bits = 512
    for width, prefix in ((256, "_mm256_"), (128, "_mm_")):
        if name.startswith(prefix):
            bits = width
    vt = "__m512d" if l == "pd" else "__m512"
    wa, wi, wh, whw = WIDTH_OPERANDS[bits]
    feature = "avx512f,avx512dq" + (",avx512vl" if bits < 512 else "")
    # The operands a masked form reads lane for lane with its mask, as
    # (variable, lane bytes, integer).
    quiet = ""
    if nmask and "reduce" not in name:
        width = 4 if l == "ps" else 8
        for var, size, integer in (("a", width, 0), ("b", width, 0), ("c", width, 0), ("A", 8, 0),
                                   ("H", 4, 0), ("I", 8, 1)):
            if re.search(rf"\b{var}\b", body):
                quiet += f"quiet_lanes(&{var}, sizeof {var}, {size}, m, {integer}); "
        # The values from the call itself, the flags from a second one
        # whose masked-off lanes raise nothing.
        quiet = (f"\n#ifdef REFERENCE\n        {{ {quiet}SET_MODE(controls[ctl], mode); __auto_type q = {body}; "
                 "flags = FLAGS(); RESET(); (void)q; }\n#endif")
    return f"""
static __attribute__((noinline, target("{feature}"))) void case{index}(void) {{
  for (int trial = 0; trial < {trials}; trial++)
    for (unsigned ctl = 0; ctl < CONTROLS; ctl++)
    for (int mode = 0; mode < 4; mode++)
      for (int k = 0; k < 3; k++) {{
        if (k && !({nmask})) break;
        const unsigned char *src = pool + (unsigned)trial * 256;
        {vt} a, b, c; __m512i t; {wa} A; {wi} I; {wh} H; {whw} HW;
        memcpy(&a, src, 64); memcpy(&b, src + 64, 64); memcpy(&c, src + 128, 64); memcpy(&t, src + 192, 64);
        memcpy(&A, src, sizeof A); memcpy(&I, src + 64, sizeof I); memcpy(&H, src + 128, sizeof H);
        memcpy(&HW, src + 192, sizeof HW);
        unsigned long long m = k == 2 ? seeds[trial] : masks[k];
        (void)a; (void)b; (void)c; (void)t; (void)A; (void)I; (void)H; (void)HW; (void)m;
        SET_MODE(controls[ctl], mode);
        __auto_type r = {body};
        unsigned flags = FLAGS();
        RESET();{quiet}
        dump("{tag}", trial, (int)ctl, mode, k, &r, sizeof r, flags);
      }}
}}
"""


def pool_bytes(trials, rng):
    """Each trial's 256 bytes: the first trials lanes from the edge pools
    (doubles in the first 128 bytes and the table, floats in the rest),
    then random bits."""
    out = bytearray()
    for trial in range(trials):
        block = bytearray()
        if trial < trials - 8:
            # Doubles in the first 128 bytes on even trials, floats on odd
            # ones; floats in the next 64.
            for k in range(16):
                block += (struct.pack("<Q", rng.choice(F64)) if trial % 2 == 0 else
                          struct.pack("<II", rng.choice(F32), rng.choice(F32)))
            for k in range(16):
                block += struct.pack("<I", rng.choice(F32))
            for k in range(8):
                # fixupimm tables: random nibbles, and each token's response
                # walking through the sixteen.
                block += struct.pack("<Q", rng.getrandbits(64) if k % 2 else
                                     int("".join("%x" % ((trial + j) % 16) for j in range(16)), 16))
        else:
            block += bytes(rng.getrandbits(8) for _ in range(256))
        out += block
    return bytes(out)


def program(trials, seed, controls=CONTROLS, only=None):
    rng = random.Random(seed)
    pool = pool_bytes(trials, rng)
    text = [PRELUDE % {"pool_size": len(pool), "trials": trials,
                       "controls": ", ".join(f"0x{c:x}" for c in controls)}]
    functions = []
    index = 0
    for name, expr, lane, nmask in cases():
        if only and not re.search(only, name):
            continue
        for imm in imm_list(name):
            text.append(case_function(index, name, expr, lane, nmask, imm, trials))
            functions.append(index)
            index += 1
    init = ", ".join(str(b) for b in pool)
    seeds = ", ".join(str(rng.getrandbits(64)) + "ull" for _ in range(trials))
    text.append(f"static const unsigned char init[] = {{{init}}};")
    text.append(f"static const unsigned long long init_seeds[] = {{{seeds}}};")
    text.append("int main(void) {\n  memcpy(pool, init, sizeof pool);\n  memcpy(seeds, init_seeds, sizeof seeds);")
    text += [f"  case{i}();" for i in functions]
    text.append("  return 0;\n}\n")
    return "\n".join(text)


def run(command, timeout=900):
    return subprocess.run(command, capture_output=True, text=True, timeout=timeout)


def build_and_run(command, binary):
    built = run(command)
    if built.returncode:
        return None, built.stderr[-4000:]
    ran = run([str(binary)]) if binary else built
    return ran.stdout.splitlines(), ran.stderr[-2000:]


def compare(reference, lines):
    """The differing lines, grouped by case (the tag before the trial)."""
    failures = {}
    if len(reference) != len(lines):
        failures["<line count>"] = [f"{len(reference)} lines expected, {len(lines)} printed"]
    for expected, actual in zip(reference, lines):
        if expected != actual:
            tag = expected.split("/")[0]
            failures.setdefault(tag, []).append(f"expected {expected}\n      got {actual}")
    return failures


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--bcc", required=True)
    parser.add_argument("--clang", default=str(DEFAULT_CLANG))
    parser.add_argument("--output", required=True)
    parser.add_argument("--arms", default="A0,A3,I0")
    parser.add_argument("--trials", type=int, default=48)
    parser.add_argument("--seed", type=int, default=20261220)
    parser.add_argument("--cases", help="a regular expression the intrinsics checked must match")
    parser.add_argument("--controls", default=",".join(f"0x{c:x}" for c in CONTROLS),
                        help="MXCSR control bits to run each case under, comma-separated")
    parser.add_argument("--bcc-flag", action="append", default=[], help="an extra option for every bcc build")
    args = parser.parse_args(argv)
    out = Path(args.output)
    out.mkdir(parents=True, exist_ok=True)
    source = out / "exact.c"
    source.write_text(program(args.trials, args.seed, [int(c, 0) for c in args.controls.split(",")], args.cases))
    reference, err = build_and_run([args.clang, "-O0", "-DREFERENCE", *FEATURES.split(), str(source), "-o",
                                    str(out / "clang.out")],
                                   out / "clang.out")
    if reference is None:
        sys.exit("clang failed:\n" + err)
    print(f"reference: {len(reference)} lines")
    status = 0
    fenv_reference = None
    for arm in args.arms.split(","):
        flags = ARMS[arm] + args.bcc_flag
        if arm == "I0":
            if fenv_reference is None:
                fenv_reference, err = build_and_run(
                    [args.clang, "-O0", "-DREFERENCE", "-DCHECK_FENV", "-DCHECK_NO_FLAGS", *FEATURES.split(), str(source), "-lm", "-o", str(out / "clang-fenv.out")],
                    out / "clang-fenv.out")
                if fenv_reference is None:
                    sys.exit("clang failed:\n" + err)
            lines, err = build_and_run([args.bcc, *flags, "-DCHECK_FENV", "-DCHECK_NO_FLAGS", *FEATURES.split(), str(source)], None)
        else:
            binary = out / f"bcc-{arm}.out"
            lines, err = build_and_run([args.bcc, *flags, *FEATURES.split(), str(source), "-o", str(binary)], binary)
        if lines is None:
            print(f"{arm}: build failed\n{err}")
            status = 1
            continue
        failures = compare(fenv_reference if arm == "I0" else reference, lines)
        wrong = sum(len(v) for v in failures.values())
        print(f"{arm}: {len(lines)} lines, {wrong} differ in {len(failures)} cases")
        for tag, items in sorted(failures.items()):
            print(f"  {tag}: {len(items)}")
            for item in items[:1]:
                print("    " + item)
        status |= bool(failures)
    return status


if __name__ == "__main__":
    sys.exit(main())
