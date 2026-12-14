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


if __name__ == "__main__":
    unittest.main()
