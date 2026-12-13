"""Tests for the GCC-identity differential generator and its comparison.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_gcc_identity_differential.py"`.
"""

from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

import gcc_identity_differential as harness

SEEDS = range(1, 201)


class GeneratorTests(unittest.TestCase):
    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            first, second = harness.generate(seed), harness.generate(seed)
            self.assertEqual(first.source, second.source)
            self.assertEqual(first.features, second.features)
            self.assertEqual(first.options, second.options)

    def test_seeds_give_different_programs(self):
        sources = {harness.generate(seed).source for seed in range(1, 21)}
        self.assertEqual(len(sources), 20)

    def test_every_section_and_mode_occurs(self):
        features = set()
        for seed in SEEDS:
            features |= harness.generate(seed).features
        for feature in ("fcmp", "bool", "hardbool", "fixed-enum", "floatn", "tail", "objsize",
                        "c2y", "integer", "mode-default", "mode-no-trapping", "mode-finite",
                        "mode-fenv", "mode-trapping", "mode-signaling-nans"):
            self.assertIn(feature, features)

    def test_finite_math_programs_have_no_nan_or_infinity(self):
        seen = 0
        for seed in SEEDS:
            program = harness.generate(seed)
            if "-ffinite-math-only" not in program.options:
                continue
            seen += 1
            self.assertNotIn("__builtin_nan", program.source)
            self.assertNotIn("__builtin_inf", program.source)
            self.assertNotIn("__builtin_huge_val", program.source)
        self.assertGreater(seen, 0)

    def test_fenv_mode_writes_the_pragma(self):
        for seed in SEEDS:
            program = harness.generate(seed)
            self.assertEqual("mode-fenv" in program.features,
                             "#pragma STDC FENV_ACCESS ON" in program.source)

    def test_identities_and_standards_follow_the_features(self):
        for seed in SEEDS:
            program = harness.generate(seed)
            identities = program.identities()
            self.assertIn("gcc", identities)
            self.assertEqual("clang" in identities,
                             not program.features & harness.CLANG_IDENTITY_LACKS)
            if program.features & {"c2y", "fixed-enum"}:
                self.assertIn("-std=gnu2y", program.bcc_options())

    def test_main_prints_the_checksum(self):
        program = harness.generate(3)
        self.assertIn('printf ("checksum %llx\\n", h);', program.source)
        self.assertTrue(program.source.rstrip().endswith("}"))

    @unittest.skipUnless(shutil.which("gcc"), "needs a host gcc")
    def test_gcc_compiles_and_runs_the_programs_it_supports(self):
        with tempfile.TemporaryDirectory() as directory:
            ran = 0
            for seed in range(1, 41):
                program = harness.generate(seed)
                if program.features & harness.GCC13_LACKS:
                    continue
                source = Path(directory) / f"p{seed}.c"
                source.write_text(program.source)
                exe = Path(directory) / f"p{seed}"
                build = subprocess.run(
                    ["gcc", "-O2", "-Werror=implicit-function-declaration", "-w", str(source),
                     "-o", str(exe)] + program.gcc_options(), capture_output=True, text=True)
                self.assertEqual(build.returncode, 0, f"seed {seed}: {build.stderr}")
                result = subprocess.run([str(exe)], capture_output=True, text=True, timeout=30)
                self.assertRegex(result.stdout, r"^checksum [0-9a-f]+\n", f"seed {seed}")
                ran += 1
            self.assertGreater(ran, 5)


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        self.runner = harness.Runner("bcc", ".", [], None, None, [], False)

    def compare(self, ref, got, keep_objsize=True, external=False):
        record = {"arms": {}, "findings": []}
        self.runner.compare(record, "gcc", "B1", ref, got, keep_objsize, external)
        return [finding["kind"] for finding in record["findings"]]

    def test_equal_output_and_status_is_no_finding(self):
        ref = (3, "checksum 1\n", "", "run")
        self.assertEqual(self.compare(ref, (3, "checksum 1\n", "", "run")), [])

    def test_a_panic_is_a_crash_even_with_the_right_output(self):
        ref = (3, "checksum 1\n", "", "run")
        got = (101, "", "thread 'main' panicked at src/optimizer/gvn.rs", "compile")
        self.assertEqual(self.compare(ref, got), ["crash"])

    def test_a_different_checksum_or_status_is_a_mismatch(self):
        ref = (3, "checksum 1\n", "", "run")
        self.assertEqual(self.compare(ref, (3, "checksum 2\n", "", "run")), ["mismatch"])
        self.assertEqual(self.compare(ref, (4, "checksum 1\n", "", "run")), ["mismatch"])

    def test_exact_object_sizes_count_only_between_bcc_arms(self):
        ref = (3, "checksum 1\nobjsize 5\n", "", "run")
        got = (3, "checksum 1\nobjsize 6\n", "", "run")
        self.assertEqual(self.compare(ref, got), ["objsize-exact"])
        self.assertEqual(self.compare(ref, got, keep_objsize=False, external=True), [])

    def test_an_external_compiler_rejecting_the_program_is_its_own_kind(self):
        ref = (3, "checksum 1\n", "", "run")
        got = (1, "", "error: unknown type name", "compile")
        self.assertEqual(self.compare(ref, got, external=True), ["external-compile"])


if __name__ == "__main__":
    unittest.main()
