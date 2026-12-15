"""Tests for the unwinding differential generator.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_unwind_differential.py"`.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import unwind_differential as harness


class GeneratorTests(unittest.TestCase):
    def test_the_native_arms_cover_both_object_forms(self):
        native = {arm: options for arm, options in harness.ARMS.items()
                  if "--backend=native" in options}
        self.assertIn("B0", native)
        self.assertIn("B1", native)
        self.assertTrue(any("--native-object" in options for options in native.values()))
        self.assertTrue(any("-fstack-protector-all" in options for options in native.values()))
        self.assertTrue(any("-fPIC" in options for options in native.values()))

    def test_some_scopes_nest_eight_deep(self):
        depths = set()
        for seed in range(1, 120):
            source = harness.Program(seed).source()
            depths.add(max(len(line) - len(line.lstrip()) for line in source.splitlines()))
        self.assertTrue(any(depth >= 36 for depth in depths))

    def test_a_seed_always_gives_the_same_program(self):
        for seed in (1, 17, 4242):
            self.assertEqual(harness.Program(seed).source(), harness.Program(seed).source())

    def test_seeds_give_different_programs(self):
        sources = {harness.Program(seed).source() for seed in range(1, 21)}
        self.assertEqual(len(sources), 20)

    def test_every_mode_ending_and_shape_occurs(self):
        programs = [harness.Program(seed) for seed in range(1, 80)]
        source = "".join(program.source() for program in programs)
        self.assertEqual({p.facts["mode"] for p in programs}, {"forced", "forced-exit", "raise"})
        self.assertEqual({p.facts["ending"] for p in programs}, {"longjmp", "exit"})
        shapes = {shape for p in programs for shape in p.facts["shapes"]}
        self.assertEqual(shapes, {"none", "block", "loop", "goto", "vla", "alloca", "live",
                                  "aligned"})
        for text in ("_Unwind_ForcedUnwind", "_Unwind_RaiseException", "cleanup(cl_exit)",
                     "cleanup(cl_s)", "cleanup(cl_p)", "cleanup(cl_long)", "always_inline",
                     ", ...)", "va_arg", "longjmp(env, 1)", "__builtin_alloca", "continue;",
                     "break;", "goto out", "qsum(q", "long k"):
            self.assertIn(text, source)

    def test_each_program_unwinds_from_one_thrower_through_the_barrier(self):
        for seed in range(1, 30):
            source = harness.Program(seed).source()
            self.assertEqual(source.count("thrower(a, 1, 2, 3, 4, 5, 6, 7, 8);"), 1, seed)
            self.assertIn("cleanup(cl_barrier)", source)

    @unittest.skipUnless(shutil.which("gcc"), "needs GCC")
    def test_programs_run_alike_at_both_gcc_levels(self):
        with tempfile.TemporaryDirectory() as directory:
            for seed in (1, 2, 3, 4):
                path = Path(directory) / f"u{seed}.c"
                path.write_text(harness.Program(seed).source())
                outputs = []
                for level in ("-O0", "-O2"):
                    executable = path.with_name(f"{path.stem}{level}.exe")
                    subprocess.run(["gcc", level, "-fexceptions", "-w", str(path), "-o",
                                    str(executable)], check=True)
                    done = subprocess.run([str(executable)], capture_output=True, text=True,
                                          timeout=30)
                    outputs.append((done.returncode, done.stdout))
                self.assertEqual(outputs[0], outputs[1], seed)
                self.assertIn("c9 42", outputs[0][1])


if __name__ == "__main__":
    unittest.main()
