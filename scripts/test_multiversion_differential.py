"""Tests for the multiversioning differential generator.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_multiversion_differential.py"`.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import multiversion_differential as harness


class GeneratorTests(unittest.TestCase):
    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            self.assertEqual(harness.Program(seed).source(), harness.Program(seed).source())

    def test_seeds_give_different_programs(self):
        sources = {harness.Program(seed).source() for seed in range(1, 21)}
        self.assertEqual(len(sources), 20)

    def test_every_list_has_one_default_and_no_repeats(self):
        for seed in range(1, 200):
            for function in harness.Program(seed).functions:
                versions = function["versions"]
                self.assertEqual(versions.count("default"), 1, seed)
                self.assertEqual(len(set(versions)), len(versions), seed)

    def test_every_shape_occurs(self):
        programs = [harness.Program(seed) for seed in range(1, 80)]
        functions = [function for program in programs for function in program.functions]
        self.assertTrue(any(function["static"] for function in functions))
        self.assertTrue(any(not function["static"] for function in functions))
        self.assertTrue(any(function["recursive"] for function in functions))
        self.assertTrue(any(function["static"] and function["inline"]
                            for function in functions))
        self.assertEqual({function["kind"] for function in functions},
                         {"int", "long", "double"})
        source = "".join(program.source() for program in programs)
        for text in ("target_clones(", "static inline ", "stored_mv0", "taken_mv0", "@ mv0",
                     "where_mv0 = &&here;"):
            self.assertIn(text, source)

    def test_the_resolver_order_is_the_compilers(self):
        host = {"avx", "avx2", "sse4_2", "popcnt", "pni"}
        self.assertEqual(harness.chosen(["sse4.2", "default", "avx2"], host, True), "avx2")
        self.assertEqual(harness.chosen(["sse3", "popcnt", "default"], host, False), "popcnt")
        self.assertEqual(harness.chosen(["fma4", "default"], host, True), "default")

    def test_version_names_follow_each_compiler(self):
        self.assertEqual(harness.version_name("f", "sse4.2", 1, True), "f.sse4_2")
        self.assertEqual(harness.version_name("f", "sse4.2", 1, False), "f.sse4.2.1")
        self.assertEqual(harness.version_name("f", "default", 0, True), "f.default")

    def test_native_and_interpreter_arms_are_there(self):
        options = [" ".join(options) for options in harness.ARMS.values()]
        self.assertTrue(any("--native-object" in option for option in options))
        self.assertTrue(any("--interpret" in option for option in options))
        self.assertTrue(any("--compiler-identity=gcc" in option for option in options))

    def test_identical_failures_are_never_agreement(self):
        program = next(harness.Program(seed) for seed in range(1, 20)
                       if any(not function["static"] for function in harness.Program(seed).functions))

        def fails_to_link(command, timeout=120):
            return (0, "", "") if "-c" in command else (1, "", "ld returned 1 exit status")

        row = {"interlink": {}}
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(harness, "run", side_effect=fails_to_link):
            harness.interlink("bcc", "clang", Path(directory), program, row)
        self.assertTrue(row["interlink"])
        self.assertTrue(all(status != "agree" for status in row["interlink"].values()), row)

    @unittest.skipUnless(shutil.which("gcc") and Path("/proc/cpuinfo").exists(),
                         "needs GCC on Linux")
    def test_gcc_runs_the_expected_versions(self):
        host = harness.host_features()
        with tempfile.TemporaryDirectory() as directory:
            for seed in (1, 2, 3):
                program = harness.Program(seed)
                path = Path(directory) / f"m{seed}.c"
                path.write_text(program.source())
                executable = path.with_suffix(".exe")
                subprocess.run(["gcc", "-O0", "-w", str(path), "-o", str(executable)],
                               check=True)
                done = subprocess.run([str(executable)], capture_output=True, text=True,
                                      timeout=30, check=True)
                _, ran = harness.versions_ran(executable, done.stdout)
                self.assertEqual(ran, harness.expected_versions(program, host, True), seed)


if __name__ == "__main__":
    unittest.main()
