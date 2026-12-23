"""Tests for the rounding-mode differential generator and its comparison.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_rounding_differential.py"`.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import rounding_differential as harness


class GeneratorTests(unittest.TestCase):
    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            first = harness.Program(seed, 50, "pragma").source()
            second = harness.Program(seed, 50, "pragma").source()
            self.assertEqual(first, second)

    def test_seeds_give_different_programs(self):
        sources = {harness.Program(seed, 20, "option").source() for seed in range(1, 11)}
        self.assertEqual(len(sources), 10)

    def test_the_access_decides_the_pragma(self):
        self.assertTrue(harness.Program(3, 5, "pragma").source().startswith(
            "#pragma STDC FENV_ACCESS ON\n"))
        self.assertNotIn("FENV_ACCESS", harness.Program(3, 5, "option").source())

    def test_every_context_and_kind_occurs(self):
        source = "".join(harness.Program(seed, 200, "option").source() for seed in range(1, 6))
        for text in ("static const", "static volatile", " / ", "fma", "sqrt", "lrint",
                     "isless", "(uint64_t)", "(int8_t)", "long double r", "r +=",
                     "__builtin_nan", "__builtin_inf"):
            self.assertIn(text, source)

    def test_extended_programs_add_the_run_time_contexts(self):
        source = "".join(harness.Program(seed, 200, "pragma", True).source() for seed in (1, 2))
        for text in ("sizeof (char[g_one + ", "sizeof (char[(int)", "table", " ? 1 : 2",
                     "return (", "identity"):
            self.assertIn(text, source)
        self.assertNotIn("g_one", harness.Program(1, 200, "pragma").source())

    def test_each_case_runs_in_all_four_modes(self):
        source = harness.Program(5, 10, "pragma").source()
        for mode in harness.MODES:
            self.assertIn(mode, source)
        self.assertEqual(source.count("static void case"), 10)

    def test_round_programs_start_each_case_with_a_constant_mode(self):
        source = harness.Program(4, 60, "round").source()
        self.assertTrue(source.startswith("#pragma STDC FENV_ACCESS ON\n"))
        self.assertEqual(source.count("#pragma STDC FENV_ROUND "), source.count("static void case"))
        for direction in harness.ROUND_DIRECTIONS:
            self.assertIn(f"#pragma STDC FENV_ROUND {direction}\n", source)
            self.assertIn(f"#undef {direction}\n", source)
        # A static initializer would round in the constant mode during
        # translation, which the emulation cannot.
        self.assertNotRegex(source, r"static const [a-z_0-9 ]+ r =")
        self.assertIn("static const int modes[] = { M_TONEAREST", source)

    def test_the_emulation_brackets_what_clang_rounds_in_the_constant_mode(self):
        for seed in range(1, 4):
            plain = harness.Program(seed, 80, "round").source()
            emulated = harness.Program(seed, 80, "round", emulate=True).source()
            gcc = harness.Program(seed, 80, "round", identity="gcc", emulate=True).source()
            self.assertNotIn("FENV_ROUND", emulated)
            self.assertNotIn("#undef", emulated)
            # The same cases, with the mode installed around some of them.
            self.assertEqual(emulated.count("static void case"), plain.count("static void case"))
            self.assertEqual(emulated.count("fesetround(FE_"),
                             emulated.count("    fesetround(saved);"))
            self.assertGreater(emulated.count("fesetround(saved)"), 0)
            # Never around a dynamic one, a comparison or `sqrt`.
            for case in emulated.split("static void case")[1:]:
                case = case.split("\n}\n")[0]
                if "fesetround(saved)" in case:
                    self.assertNotIn("FE_DYNAMIC", case)
                    self.assertNotIn(" < ", case)
                    self.assertNotIn("sqrt", case)
            # GCC ignores the pragma: no mode is installed.
            self.assertNotIn("fesetround(saved)", gcc)

    def test_types_add_software_cases_that_print_no_flags(self):
        source = "".join(harness.Program(seed, 200, "pragma", types=("f128", "f16", "bf16")).source()
                         for seed in (1, 2))
        for text in ("__float128 r", "_Float16 r", "__bf16 r", "sqrtf128(", "Q)",
                     "((_Float16) ", "((__bf16) "):
            self.assertIn(text, source)
        for case in source.split("static void case")[1:]:
            case = case.split("\n}\n")[0]
            if any(name in case for name in ("__float128", "_Float16", "__bf16", "Q)")):
                self.assertNotIn("fetestexcept", case, case)
        self.assertNotIn("__float128", harness.Program(1, 200, "pragma").source())

    def test_clangs_own_pragma_build_is_counted_apart(self):
        _, _, against = harness.judge(
            {"I0": ["0 0 1 20", "1 0 2 20"]},
            {"clang-O0": ["0 0 1 20", "1 0 2 20"], "clang-pragma-O0": ["0 0 1 20", "1 0 3 20"]})
        self.assertEqual(against["clang-pragma-O0 agrees"], 1)
        self.assertEqual(against["clang-pragma-O0 differs"], 1)

    def test_the_clang_references_run_the_given_clang(self):
        self.assertEqual(harness.reference_command("clang-O2", "/pinned/clang"),
                         ["/pinned/clang", "-O2", "-ffp-model=strict"])
        self.assertEqual(harness.reference_command("gcc-O0", "/pinned/clang"),
                         ["gcc", "-O0", "-frounding-math"])

    def test_the_default_clang_is_the_pinned_one_when_built(self):
        pinned = [path for path in (harness.PINNED_CLANG,
                                    harness.PINNED_CLANG.with_suffix(".exe"))
                  if path.is_file()]
        if pinned:
            self.assertEqual(harness.default_clang(), str(pinned[0]))
        else:
            with self.assertRaises(SystemExit) as stopped:
                harness.default_clang()
            self.assertIn("is not built", str(stopped.exception))

    @unittest.skipUnless(shutil.which("cc"), "needs a C compiler")
    def test_programs_compile_with_the_host_compiler(self):
        with tempfile.TemporaryDirectory() as directory:
            for seed in (1, 2):
                path = Path(directory) / f"r{seed}.c"
                path.write_text(harness.Program(seed, 60, "option").source())
                result = subprocess.run(
                    ["cc", "-std=gnu11", "-frounding-math", "-c", str(path), "-o",
                     str(path.with_suffix(".o"))],
                    capture_output=True)
                self.assertEqual(result.returncode, 0, result.stderr.decode())


class JudgeTests(unittest.TestCase):
    def test_agreeing_arms_count_their_lines(self):
        lines = ["0 0 3fd5555555555555 20", "1 0 3fd5555555555556 20"]
        agree, findings, against = harness.judge(
            {"I0": lines, "B0": list(lines)},
            {"gcc-O0": lines, "gcc-O2": lines, "clang-O0": lines, "clang-O2": lines})
        self.assertEqual(agree, 2)
        self.assertEqual(findings, [])
        self.assertEqual(against["both"], 2)

    def test_a_disagreeing_arm_is_a_finding(self):
        agree, findings, _ = harness.judge(
            {"I0": ["0 0 1 0"], "A0": ["0 0 2 0"]}, {})
        self.assertEqual(agree, 0)
        self.assertEqual(len(findings), 1)
        self.assertIn("I0 vs A0", findings[0])

    def test_gcc_is_no_oracle_where_its_levels_disagree(self):
        _, _, against = harness.judge(
            {"I0": ["0 0 1 20"]},
            {"gcc-O0": ["0 0 1 20"], "gcc-O2": ["0 0 1 0"], "clang-O0": ["0 0 1 20"],
             "clang-O2": ["0 0 1 20"]})
        self.assertEqual(against["clang (gcc levels differ)"], 1)

    def test_a_line_neither_reference_gives_is_counted(self):
        _, _, against = harness.judge(
            {"I0": ["0 0 1 20"]},
            {"gcc-O0": ["0 0 2 20"], "gcc-O2": ["0 0 2 20"], "clang-O0": ["0 0 3 20"]})
        self.assertEqual(against["neither"], 1)


class ReferenceClangTests(unittest.TestCase):
    def test_a_missing_pinned_clang_stops_instead_of_taking_paths(self):
        pinned = harness.PINNED_CLANG
        try:
            harness.PINNED_CLANG = Path("/does-not-exist/target/llvm/bin/clang")
            with self.assertRaises(SystemExit) as stopped:
                harness.default_clang()
            self.assertIn("--clang", str(stopped.exception))
        finally:
            harness.PINNED_CLANG = pinned


if __name__ == "__main__":
    unittest.main()
