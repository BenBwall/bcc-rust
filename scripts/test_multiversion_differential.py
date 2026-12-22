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


class VersionGeneratorTests(unittest.TestCase):
    def test_a_failed_readelf_is_no_agreement(self):
        program = harness.VersionProgram(1)
        row = {"symbols": {}}

        def readelf_fails(command, timeout=120):
            if command[0] == "readelf":
                return 2, "", "readelf: broken"
            return 0, "", ""

        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(harness, "run", side_effect=readelf_fails):
            harness.compare_version_symbols("bcc", "clang", Path(directory), program, row)
        self.assertTrue(row["symbols"])
        self.assertTrue(all(status != "agree" for status in row["symbols"].values()), row)

    """The generator of Clang's `target` multiversioning (`--attribute
    target`)."""

    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            self.assertEqual(harness.VersionProgram(seed).source(),
                             harness.VersionProgram(seed).source())

    def test_every_function_has_one_default_and_distinct_versions(self):
        for seed in range(1, 200):
            for function in harness.VersionProgram(seed).functions:
                versions = function["versions"]
                self.assertEqual(versions.count("default"), 1, seed)
                keys = set()
                for text in versions:
                    arch, features = harness.parse_version(text)
                    keys.add((arch, tuple(sorted(features))))
                self.assertEqual(len(keys), len(versions), seed)

    def test_every_shape_occurs(self):
        programs = [harness.VersionProgram(seed) for seed in range(1, 120)]
        functions = [function for program in programs for function in program.functions]
        self.assertEqual({function["storage"] for function in functions},
                         {"", "static ", "static inline "})
        for key in ("recursive", "declared", "plain"):
            self.assertTrue(any(function[key] for function in functions), key)
        texts = [text for function in functions for text in function["versions"]]
        self.assertTrue(any(text.startswith("arch=") and "," in text for text in texts))
        self.assertTrue(any("," in text and "arch=" not in text for text in texts))
        self.assertTrue(any(text.startswith("avx512") for text in texts))
        source = "".join(program.source() for program in programs)
        for text in ('target("default")', "FAKE_MODEL", "stored_tv0", "taken_tv0",
                     "static int calls;"):
            self.assertIn(text, source)

    def test_symbols_are_clangs(self):
        self.assertEqual(harness.version_suffix("default"), "")
        self.assertEqual(harness.version_suffix("sse4.2,popcnt"), ".popcnt_sse4.2")
        self.assertEqual(harness.version_suffix("arch=skylake-avx512"),
                         ".arch_skylake-avx512")
        self.assertEqual(harness.version_suffix("avx2,arch=haswell"), ".arch_haswell_avx2")

    def test_the_resolver_order_is_clangs(self):
        # Measured from Clang 23: `arch=nehalem` between `popcnt` and
        # `sse4.2`, a processor just above its key feature, and versions of
        # equal priority in the order of their first declarations.
        order = sorted(["sse4.2", "arch=nehalem", "popcnt"],
                       key=lambda text: -harness.version_priority(text))
        self.assertEqual(order, ["popcnt", "arch=nehalem", "sse4.2"])
        model = {"type": 0, "subtype": 13, "features": {"avx2", "bmi", "popcnt"}}
        self.assertEqual(harness.expected_version(["default", "avx2", "arch=haswell"], model),
                         "arch=haswell")
        self.assertEqual(harness.expected_version(["avx2,bmi", "avx2"], model), "avx2,bmi")
        self.assertEqual(harness.expected_version(["avx2", "avx2,bmi"], model), "avx2")
        self.assertEqual(harness.expected_version(["arch=skylake", "default"], model),
                         "default")
        self.assertEqual(harness.expected_version(["avx512f", "default"], model), "default")

    def test_a_fake_processor_sets_the_runtime_bits(self):
        model = {"type": 3, "subtype": 0, "features": {"avx2", "avx512vnni"}}
        macros = harness.model_macros(model)
        self.assertIn("-DFAKE_TYPE=3", macros)
        self.assertIn(f"-DFAKE_F0={1 << 10}u", macros)
        self.assertIn(f"-DFAKE_F1={1 << 2}u", macros)

    def test_versions_ran_are_read_from_the_output(self):
        program = next(harness.VersionProgram(seed) for seed in range(1, 50)
                       if len(harness.VersionProgram(seed).functions) == 1)
        function = program.functions[0]
        text = function["versions"][1]
        output = f"{function['name']} 12 1003\n{function['name']} same 1\n"
        self.assertEqual(program.ran(output), {function["name"]: text})


if __name__ == "__main__":
    unittest.main()
