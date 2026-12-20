"""Tests for the x86 intrinsic audit's inventory, case generation and
judgement.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_x86_intrinsics_differential.py"`.
"""

import unittest

import x86_intrinsics_differential as audit

RESOURCE = "/opt/clang/include"

AST = f"""\
|-FunctionDecl 0x1 <{RESOURCE}/xmmintrin.h:97:1, line:100:1> line:98:1 used _mm_add_ps '__m128 (__m128, __m128)' static inline internal-linkage
| |-ParmVarDecl 0x2 <col:12, col:19> col:19 used __a '__m128':'float __attribute__((ext_vector_type(4)))'
| |-ParmVarDecl 0x3 <col:24, col:31> col:31 used __b '__m128':'float __attribute__((ext_vector_type(4)))'
| |-CompoundStmt 0x4 <col:36, line:100:1>
| `-TargetAttr 0x5 <col:70, col:88> "sse"
|-FunctionDecl 0x6 <line:120:3> col:3 implicit used __builtin_ia32_foo 'int (int)' extern
|-FunctionDecl 0x7 <{RESOURCE}/immintrin.h:165:1, line:169:1> line:166:1 _rdrand32_step 'int (unsigned int *)' static inline internal-linkage
| |-ParmVarDecl 0x8 <col:16, col:30> col:30 used __p 'unsigned int *'
| `-TargetAttr 0x9 <col:70, col:88> "rdrnd"
|-FunctionDecl 0xa </usr/include/stdlib.h:102:1, col:76> col:15 atof 'double (const char *)' extern
"""

DEFINES = f"""\
# 1 "{RESOURCE}/xmmintrin.h" 1 3
#define _mm_shuffle_ps(a,b,mask) ((__m128)__builtin_ia32_shufps((__v4sf)(__m128)(a), (__v4sf)(__m128)(b), (int)(mask)))
#define _mm_load_ps1(p) _mm_load1_ps(p)
#define __zext128(x) (x)
#undef __zext128
#define __DEFAULT_FN_ATTRS __attribute__((__always_inline__))
# 1 "/usr/include/stdio.h" 1 3
#define _IO_thing(x) (x)
"""


class InventoryTests(unittest.TestCase):
    def test_functions_come_from_the_resource_headers_with_their_features(self):
        functions = audit.parse_functions(AST, RESOURCE)
        self.assertEqual([f.name for f in functions], ["_mm_add_ps", "_rdrand32_step"])
        add, rdrand = functions
        self.assertEqual(add.result, "__m128")
        self.assertEqual(add.params, [["value", "__m128"], ["value", "__m128"]])
        self.assertEqual((add.feature, add.family), ("sse", "sse"))
        self.assertEqual(rdrand.params, [["pointer", "unsigned int *"]])
        self.assertEqual((rdrand.feature, rdrand.family), ("rdrnd", "rdrnd"))

    def test_macros_skip_helpers_the_header_undefines(self):
        macros = {m.name: m for m in audit.parse_macros(DEFINES, RESOURCE)}
        self.assertEqual(set(macros), {"_mm_shuffle_ps", "_mm_load_ps1"})
        self.assertEqual(macros["_mm_shuffle_ps"].params,
                         [["value", "__m128"], ["value", "__m128"], ["immediate", "int"]])
        # An uncast operand is taken for an immediate until Clang says otherwise.
        self.assertEqual(macros["_mm_load_ps1"].params, [["immediate", "int"]])

    def test_a_macro_parameter_takes_its_cast(self):
        classify = audit.classify_macro_parameter
        self.assertEqual(classify("p", "__builtin_prefetch((const void *)(p), 0)"),
                         ["pointer", "const void *"])
        self.assertEqual(classify("X", "(int)__builtin_ia32_vec_ext_v4hi((__v4hi)X, (int)n)"),
                         ["value", "__v4hi"])
        self.assertEqual(classify("n", "(int)__builtin_ia32_vec_ext_v4hi((__v4hi)X, (int)n)"),
                         ["immediate", "int"])

    def test_families_follow_the_header_or_the_feature(self):
        self.assertEqual(audit.family_of("avx2intrin.h", "avx2"), "avx2")
        self.assertEqual(audit.family_of("immintrin.h", "fsgsbase"), "fsgsbase")
        self.assertEqual(audit.family_of("ia32intrin.h", ""), "ia32")
        self.assertEqual(audit.family_of("avx512fintrin.h", "avx512f"), "avx512f")

    def test_usage_counts_identifiers_and_skips_intrinsic_headers(self):
        import tempfile
        from pathlib import Path
        with tempfile.TemporaryDirectory() as root:
            project = Path(root) / "proj"
            project.mkdir()
            (project / "a.c").write_text("x = _mm_add_ps(a, b); y = _mm_add_ps_extra(1);\n")
            (project / "myintrin.h").write_text("_mm_add_ps _mm_add_ps\n")
            totals, projects = audit.count_usage(["_mm_add_ps"], [root])
            self.assertEqual(totals["_mm_add_ps"], 1)
            self.assertEqual(projects["_mm_add_ps"]["proj"], 1)


def intrinsic(name="_mm_add_ps", params=(("value", "__m128"), ("value", "__m128")), result="__m128",
              feature="sse"):
    return audit.Intrinsic(name, "xmmintrin.h", "function", "sse", feature=feature, result=result,
                           params=[list(p) for p in params])


class GenerationTests(unittest.TestCase):
    def test_cases_are_deterministic_and_cover_three_input_sets(self):
        first = audit.make_cases(intrinsic())
        second = audit.make_cases(intrinsic())
        self.assertEqual([c.seed for c in first], [c.seed for c in second])
        self.assertEqual([c.mode for c in first], [0, 1, 2])
        self.assertEqual([c.mode for c in audit.make_cases(intrinsic("_mm_i32gather_epi32"))], [1])

    def test_immediates_avoid_zero_and_keep_fixed_values(self):
        shuffle = intrinsic("_mm_shuffle_ps", [("value", "__m128"), ("value", "__m128"),
                                               ("immediate", "int")])
        for case in audit.make_cases(shuffle):
            self.assertNotEqual(case.immediates[2], 0)
        xgetbv = intrinsic("_xgetbv", [("immediate", "unsigned int")], "unsigned long long", "xsave")
        self.assertEqual({c.immediates[0] for c in audit.make_cases(xgetbv)}, {0})

    def test_a_program_maps_each_argument_line_to_its_case(self):
        cases = audit.make_cases(intrinsic())
        source, line_map = audit.program_source(cases, [audit.RUN] * len(cases))
        lines = source.splitlines()
        arguments = [(line, role) for line, role in line_map.items()
                     if isinstance(line, int) and role[1] is not None]
        self.assertTrue(arguments)
        for line, (index, argument) in arguments:
            self.assertEqual(lines[line - 1].strip().rstrip(","), f"a{argument}")
        self.assertIn('__attribute__((noinline, target("sse")))', source)
        self.assertIn('dump("_mm_add_ps#0", &r, sizeof r);', source)

    def test_nondeterministic_results_print_only_their_flag(self):
        rdrand = intrinsic("_rdrand32_step", [("pointer", "unsigned int *")], "int", "rdrnd")
        source, _ = audit.program_source(audit.make_cases(rdrand), [audit.RUN] * 3)
        self.assertIn('printf("_rdrand32_step#0:%s\\n", r == 1 || (r == 0 && zero)', source)
        self.assertNotIn('dump("_rdrand32_step#0+m"', source)

    def test_compile_only_cases_are_not_run(self):
        setcsr = intrinsic("_mm_setcsr", [("value", "unsigned int")], "void")
        cases = audit.make_cases(setcsr)
        source, _ = audit.program_source(cases, [audit.COMPILED] * len(cases))
        self.assertIn('printf("_mm_setcsr#0:not-run\\n");', source)
        # The body stays reachable, so that every arm emits it.
        self.assertIn("if (never) case0();", source)

    def test_undefined_upper_halves_are_not_compared(self):
        cast = intrinsic("_mm256_castps128_ps256", [("value", "__m128")], "__m256", "avx")
        source, _ = audit.program_source(audit.make_cases(cast), [audit.RUN] * 3)
        self.assertIn('dump("_mm256_castps128_ps256#0", &r, 16);', source)
        wide = intrinsic("_mm512_castsi256_si512", [("value", "__m256i")], "__m512i", "avx512f")
        source, _ = audit.program_source(audit.make_cases(wide), [audit.RUN] * 3)
        self.assertIn('dump("_mm512_castsi256_si512#0", &r, 32);', source)

    def test_avx512_operands_and_features(self):
        add = intrinsic("_mm512_mask_add_ps", [("value", "__m512"), ("value", "__mmask16"),
                                               ("value", "__m512"), ("value", "__m512")],
                        "__m512", "avx512f")
        source, _ = audit.program_source(audit.make_cases(add), [audit.RUN] * 3)
        self.assertIn("__m512 a0; fill(&a0, sizeof a0,", source)
        self.assertIn("'f');", source)
        self.assertIn('target("avx512f")', source)
        self.assertEqual(audit.HOST_FLAGS["avx512vnni"], "avx512_vnni")
        self.assertEqual(audit.vector_type("vector of 16 'float' values"), "__m512")
        self.assertEqual(audit.vector_type("vector of 8 'long long' values"), "__m512i")


class JudgementTests(unittest.TestCase):
    def test_a_failing_exit_fails_every_case(self):
        import tempfile
        from pathlib import Path
        from types import SimpleNamespace
        cases = audit.make_cases(intrinsic())
        reference = {case.tag: [f"{index:02x}"] for index, case in enumerate(cases)}
        original = audit.arm_build_and_run
        try:
            audit.arm_build_and_run = lambda *_: ("run", dict(reference), "run: exit 1")
            results = {case.tag: {} for case in cases}
            details = {case.tag: {} for case in cases}
            with tempfile.TemporaryDirectory() as directory:
                audit.audit_arm(SimpleNamespace(bcc="bcc", identity="clang"), "A0", cases, reference,
                                lambda _: audit.RUN, Path(directory), "f", results, details)
        finally:
            audit.arm_build_and_run = original
        self.assertEqual({results[case.tag]["A0"] for case in cases}, {"error"})

    def test_vector_types_come_from_clang_diagnostics(self):
        self.assertEqual(audit.vector_type(
            "invalid conversion between vector type '__m256d' (vector of 4 'double' values) "
            "and integer type 'int' of different size"), "__m256d")
        self.assertEqual(audit.vector_type(
            "passing 'int' to parameter of incompatible type '__attribute__((__vector_size__(4 * "
            "sizeof(float)))) float' (vector of 4 'float' values)"), "__m128")
        self.assertEqual(audit.vector_type(
            "passing 'int' to parameter of incompatible type '__m128i' (vector of 2 'long long' "
            "values)"), "__m128i")
        self.assertIsNone(audit.vector_type("expected expression"))

    def test_error_lines_read_bcc_and_clang_formats(self):
        stderr = ("error: implicit declaration of function: `_foo`\n"
                  "  --> /work/f_sse-A0.c:42:14\n"
                  "/work/f_sse-A0.c:7:3: error: use of undeclared identifier 'x'\n"
                  "  --> /elsewhere/other.c:3:1\n")
        self.assertEqual(audit.error_lines(stderr, "/work/f_sse-A0.c"),
                         {42: "error: implicit declaration of function: `_foo`",
                          7: "use of undeclared identifier 'x'"})

    def test_failures_are_classified_by_name(self):
        self.assertEqual(audit.classify_failure(
            "error: implicit declaration of function: `_rdrand32_step`", "_rdrand32_step"),
            "missing")
        self.assertEqual(audit.classify_failure(
            "unsupported by the interpreter: inline assembly", "_mm_pause"), "refused")
        self.assertEqual(audit.classify_failure("segmentation fault", "_mm_add_ps"), "error")

    def test_cases_compare_their_result_and_memory_lines(self):
        case = audit.make_cases(intrinsic())[0]
        reference = {case.tag: ["00"], case.tag + "+m": ["11"]}
        self.assertEqual(audit.judge_case(case, reference, dict(reference), "")[0], "pass")
        changed = {case.tag: ["00"], case.tag + "+m": ["12"]}
        self.assertEqual(audit.judge_case(case, reference, changed, "")[0], "wrong")
        self.assertEqual(audit.judge_case(case, reference, {}, "run: exit 139"),
                         ("error", "run: exit 139"))

    def test_approximations_compare_within_their_bound(self):
        import struct
        exact = struct.pack("<4f", 1.0, 0.5, float("nan"), -2.0).hex()
        near = struct.pack("<4f", 1.0001, 0.49995, float("nan"), -2.0002).hex()
        far = struct.pack("<4f", 1.01, 0.5, float("nan"), -2.0).hex()
        self.assertTrue(audit.lanes_close(exact, near))
        self.assertFalse(audit.lanes_close(exact, far))
        rcp = audit.make_cases(intrinsic("_mm_rcp_ps", [("value", "__m128")]))[0]
        self.assertEqual(audit.judge_case(rcp, {rcp.tag: [exact]}, {rcp.tag: [near]}, "")[0],
                         "pass")

    def test_negating_fmas_ignore_the_sign_of_nans(self):
        nan_plus = "000000000000f87f000000000000d8c3"
        nan_minus = "000000000000f8ff000000000000d8c3"
        self.assertTrue(audit.same_but_nan_signs(nan_plus, nan_minus, 8))
        # Two NaNs of other payloads compare equal too; a NaN and a number
        # do not.
        self.assertTrue(audit.same_but_nan_signs("ffffffff", "fdffffff", 4))
        self.assertFalse(audit.same_but_nan_signs("0000c07f", "0000803f", 4))
        self.assertFalse(audit.same_but_nan_signs("0000803f", "000080bf", 4))
        fnmsub = audit.make_cases(intrinsic("_mm_fnmsub_pd", [("value", "__m128d")] * 3,
                                            "__m128d", "fma"))[0]
        self.assertEqual(audit.judge_case(fnmsub, {fnmsub.tag: [nan_plus]},
                                          {fnmsub.tag: [nan_minus]}, "")[0], "pass")
        add = audit.make_cases(intrinsic("_mm_add_pd", [("value", "__m128d")] * 2, "__m128d"))[0]
        self.assertEqual(audit.judge_case(add, {add.tag: [nan_plus]}, {add.tag: [nan_minus]},
                                          "")[0], "wrong")

    def test_random_steps_are_judged_by_their_contract(self):
        rdrand = intrinsic("_rdrand32_step", [("pointer", "unsigned int *")], "int", "rdrnd")
        cases = audit.make_cases(rdrand)
        source, _ = audit.program_source(cases, [audit.RUN] * len(cases))
        # Status 1 with any number, or status 0 with the destination zero:
        # the reference's status and the arm's may differ.
        self.assertIn("for (unsigned i = 0; i < 4; i++) zero &= buf[i] == 0;", source)
        self.assertIn('r == 1 || (r == 0 && zero) ? "contract" : "broken"', source)
        case = cases[0]
        reference = {case.tag: ["contract"]}
        self.assertEqual(audit.judge_case(case, reference, {case.tag: ["contract"]}, "")[0], "pass")
        self.assertEqual(audit.judge_case(case, reference, {case.tag: ["broken"]}, "")[0], "wrong")

    def test_a_timeout_keeps_what_ran_and_reruns_it(self):
        import tempfile
        from pathlib import Path
        from types import SimpleNamespace
        cases = audit.make_cases(intrinsic())[:2]
        first, second = cases
        reference = {case.tag: ["00"] for case in cases}
        calls = []

        def arm(_bcc, _arm, path, _binary, _identity):
            source = Path(path).read_text()
            calls.append(source.count("static __attribute__"))
            if "case1();" in source:
                # The second case hangs after the first printed its line.
                return "run", {first.tag: ["00"]}, "run: timeout"
            return "ok", {first.tag: ["00"]}, ""
        original = audit.arm_build_and_run
        try:
            audit.arm_build_and_run = arm
            results = {case.tag: {} for case in cases}
            details = {case.tag: {} for case in cases}
            with tempfile.TemporaryDirectory() as directory:
                audit.audit_arm(SimpleNamespace(bcc="bcc", identity="clang"), "B1", cases,
                                reference, lambda _: audit.RUN, Path(directory), "f", results,
                                details)
        finally:
            audit.arm_build_and_run = original
        self.assertEqual(results[second.tag]["B1"], "error")
        self.assertEqual(results[first.tag]["B1"], "pass")
        # The first case ran again alone, where its program had to exit 0.
        self.assertEqual(calls, [2, 1])

    def test_a_timeout_returns_what_was_printed(self):
        result = audit.run(["sh", "-c", "echo case:00; sleep 5"], timeout=1)
        self.assertIsNone(result.returncode)
        self.assertEqual(audit.parse_output(result.stdout), {"case": ["00"]})

    def test_an_intrinsic_takes_its_worst_case(self):
        self.assertEqual(audit.intrinsic_status(["pass", "wrong", "compiled"]), "wrong")
        self.assertEqual(audit.intrinsic_status(["pass", "compiled"]), "compiled")
        self.assertEqual(audit.intrinsic_status(["compiled", "host-skipped"]), "host-skipped")
        self.assertEqual(audit.intrinsic_status(["refused", "missing"]), "missing")


if __name__ == "__main__":
    unittest.main()
