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


class RoundTwoTests(unittest.TestCase):
    """The second round's shapes (`--shapes r2`)."""

    SEEDS = range(1, 151)

    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            first, second = harness.generate(seed, "r2"), harness.generate(seed, "r2")
            self.assertEqual(first.source, second.source)
            self.assertEqual(first.options, second.options)

    def test_every_section_occurs(self):
        features = set()
        for seed in self.SEEDS:
            features |= harness.generate(seed, "r2").features
        for feature in ("aggregate", "union", "bitfield", "initializer", "complex", "bitint",
                        "int128", "decimal", "vector", "atomic", "setjmp", "goto", "recursion",
                        "misc", "x87", "c23", "memory", "loops"):
            self.assertIn(feature, features)

    def test_only_restricts_the_sections(self):
        for seed in range(1, 20):
            program = harness.generate(seed, "r2", ["vector"])
            self.assertIn("vector", program.features)
            self.assertNotIn("aggregate", program.features)

    def test_compilers_and_identities_follow_the_features(self):
        for seed in self.SEEDS:
            program = harness.generate(seed, "r2")
            compilers = program.external_compilers("gcc-14", "clang")
            self.assertEqual("clang" in program.identities(), "decimal" not in program.features)
            self.assertEqual("clang" in compilers, "decimal" not in program.features)
            self.assertEqual("gcc13" in compilers, "bitint" not in program.features)
            self.assertEqual("-std=gnu23" in program.bcc_options(), "c23" in program.features)
            if program.features & harness.R2_WASM_LACKS:
                self.assertIsNone(program.wasm())

    def test_usual_arithmetic_conversions(self):
        bitint = harness.bitint
        self.assertEqual(harness.promote(harness.UCHAR), harness.INT)
        self.assertEqual(harness.promote(bitint(8, False)), bitint(8, False))
        self.assertEqual(harness.common(harness.INT, harness.UINT), harness.UINT)
        self.assertEqual(harness.common(harness.LLONG, harness.UINT), harness.LLONG)
        # A standard type outranks a _BitInt of its width (C23 6.3.1.1).
        self.assertEqual(harness.common(bitint(32, True), harness.UINT), harness.UINT)
        self.assertEqual(harness.common(bitint(32, False), harness.INT), harness.UINT)
        self.assertEqual(harness.common(bitint(40, True), harness.UINT), bitint(40, True))
        self.assertEqual(harness.c_div(-7, 2), -3)
        self.assertEqual(bitint(5, True).wrap(17), -15)

    def test_hex_float_constants_are_exact(self):
        from fractions import Fraction
        for value in (Fraction(3, 8), Fraction(-1029, 4), Fraction(1 << 70), Fraction(0)):
            text = harness.ShapeGenerator.hex_float(value, "")
            self.assertEqual(Fraction(float.fromhex(text)), value, text)

    def run_sanitized(self, compiler, seeds):
        ran = 0
        with tempfile.TemporaryDirectory() as directory:
            for seed in seeds:
                program = harness.generate(seed, "r2")
                if program.features & {"decimal"}:
                    continue
                source = Path(directory) / f"p{seed}.c"
                source.write_text(program.source)
                exe = Path(directory) / f"p{seed}"
                build = subprocess.run(
                    [compiler, "-w", "-fsanitize=undefined", "-fno-sanitize-recover=all",
                     str(source), "-o", str(exe), "-latomic"] + program.bcc_options(),
                    capture_output=True, text=True)
                self.assertEqual(build.returncode, 0, f"seed {seed}: {build.stderr[-2000:]}")
                result = subprocess.run([str(exe)], capture_output=True, text=True, timeout=60)
                self.assertEqual(result.stderr, "", f"seed {seed}")
                self.assertRegex(result.stdout, r"^checksum [0-9a-f]+\n", f"seed {seed}")
                ran += 1
        self.assertGreater(ran, 5)

    @unittest.skipUnless(shutil.which("clang"), "needs a host clang")
    def test_programs_run_clean_under_the_undefined_behaviour_sanitizer(self):
        self.run_sanitized("clang", range(1, 25))


class RoundThreeTests(unittest.TestCase):
    """The third round's composed programs (`--shapes r3`)."""

    SEEDS = range(1, 151)

    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            first, second = harness.generate(seed, "r3"), harness.generate(seed, "r3")
            self.assertEqual(first.source, second.source)
            self.assertEqual(first.options, second.options)

    def test_every_fragment_and_wrapper_occurs(self):
        features = set()
        for seed in self.SEEDS:
            features |= harness.generate(seed, "r3").features
        for feature in ("fenv", "fenv-round", "fenv-access", "fenv-restore", "cleanup", "non-call",
                        "exceptions", "guard", "throw", "unwind", "tail", "musttail", "inline",
                        "objsize", "r3-atomic", "packed-atomic", "complex", "c2y", "bitint",
                        "setjmp"):
            self.assertIn(feature, features)

    def test_options_and_compilers_follow_the_features(self):
        for seed in self.SEEDS:
            program = harness.generate(seed, "r3")
            options = program.bcc_options()
            self.assertEqual("-fexceptions" in options, "exceptions" in program.features)
            if "throw" in program.features:
                self.assertIn("-fexceptions", options)
            self.assertEqual("-std=gnu2y" in options, "c2y" in program.features)
            compilers = program.external_compilers("gcc-14", "clang")
            self.assertEqual("gcc14" in compilers, "c2y" not in program.features)
            self.assertIn("clang", compilers)
            self.assertEqual(program.identities(), ["clang", "gcc"])
            # GCC's identity ignores FENV_ACCESS, as GCC does.
            self.assertNotIn("-frounding-math", program.identity_options("clang"))
            self.assertEqual("-frounding-math" in program.identity_options("gcc"),
                             "fenv" in program.features)
            self.assertIsNone(program.wasm())
            # GCC's -fnon-call-exceptions, under its identity only.
            self.assertEqual("-fnon-call-exceptions" in program.identity_options("gcc"),
                             "non-call" in program.features)
            self.assertNotIn("-fnon-call-exceptions", program.identity_options("clang"))
            if "non-call" in program.features:
                self.assertIn("exceptions", program.features)
            # bcc links the math library itself.
            self.assertNotIn("-lm", options)
            self.assertEqual(program.external_link == ["-lm"], "fenv" in program.features)

    def test_a_rounding_pragma_names_a_direction_that_stays_an_identifier(self):
        for seed in self.SEEDS:
            source = harness.generate(seed, "r3").source
            self.assertNotIn("<fenv.h>", source)
            for line in source.splitlines():
                if "FENV_ROUND" in line:
                    self.assertIn(line.split()[-1], harness.ROUND_DIRECTIONS3)

    def test_object_sizes_are_checked_against_the_bytes_left(self):
        unknown = (1 << 64) - 1
        output = "\n".join([
            "checksum 1",
            "objsize 1 0o 40 40 40",        # exact
            f"objsize 1 0d {unknown} 40 9",  # unknown
            "objsize 1 1o 9 40 9",           # the subobject's
            "objsize 1 2o 0 40 9",           # unknown minimum
            "objsize 1 3d 9 40 9",
            "objsize 2 0o 39 40 40",         # too few for a maximum
            "objsize 2 1d 8 40 9",           # too few for the subobject
            "objsize 2 2o 41 40 40",         # too many for a minimum
            "objsize 2 3o 10 40 9",
        ])
        self.assertEqual([l.split()[2] for l in harness.objsize_unsound(output)],
                         ["0o", "1d", "2o", "3o"])

    def test_fenv_and_object_size_lines_stay_among_bccs_arms(self):
        runner = harness.Runner("bcc", ".", [], None, None, [], False)

        def kinds(ref, got, keep, external=False):
            record = {"arms": {}, "findings": []}
            runner.compare(record, "clang", "A2", (0, ref, "", "run"), (0, got, "", "run"),
                           keep, external)
            return [finding["kind"] for finding in record["findings"]]

        ref = "checksum 1\nfenv 2\nobjsize 1 0o 8 8 8\n"
        self.assertEqual(kinds(ref, "checksum 1\nfenv 3\nobjsize 1 0o 8 8 8\n", True), ["fenv"])
        self.assertEqual(kinds(ref, "checksum 1\nfenv 2\nobjsize 1 0o 9 8 8\n", True),
                         ["objsize-exact"])
        self.assertEqual(kinds(ref, "checksum 1\nfenv 3\n", False, True), [])
        self.assertEqual(kinds(ref, "checksum 2\nfenv 2\n", False, True), ["mismatch"])

    @unittest.skipUnless(shutil.which("clang") and shutil.which("gcc"), "needs host compilers")
    def test_programs_run_clean_and_alike_under_clang_and_gcc(self):
        """The programs without C2y's named loops, under the undefined behaviour
        sanitizer with the host Clang, print the checksum the host GCC's do."""
        ran = 0
        with tempfile.TemporaryDirectory() as directory:
            for seed in range(1, 41):
                program = harness.generate(seed, "r3")
                if program.features & {"c2y", "bitint"}:
                    continue
                source = Path(directory) / f"p{seed}.c"
                source.write_text(program.source)
                outputs = []
                for compiler, extra in (("clang", ["-fsanitize=undefined",
                                                   "-fno-sanitize-recover=all"]),
                                        ("gcc", ["-O2"])):
                    exe = Path(directory) / f"p{seed}-{compiler}"
                    build = subprocess.run(
                        [compiler, "-w", str(source), "-o", str(exe)] + extra
                        + program.gcc_options() + program.external_link + ["-latomic"],
                        capture_output=True, text=True)
                    self.assertEqual(build.returncode, 0, f"seed {seed}: {build.stderr[-2000:]}")
                    result = subprocess.run([str(exe)], capture_output=True, text=True,
                                            timeout=60)
                    self.assertEqual(result.stderr, "", f"seed {seed} {compiler}")
                    self.assertRegex(result.stdout, r"checksum [0-9a-f]+\nfenv [0-9a-f]+\n",
                                     f"seed {seed}")
                    outputs.append((result.returncode,
                                    harness.checksum_lines(result.stdout, False)))
                self.assertEqual(outputs[0], outputs[1], f"seed {seed}")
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
