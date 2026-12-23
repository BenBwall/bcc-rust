"""Tests for optimize_pragma_macros.py's units and for
update_optimize_options.py's list."""

import unittest

import optimize_pragma_macros as macros
import update_optimize_options as options


class UnitTests(unittest.TestCase):
    def test_each_step_is_written_and_probed(self):
        text = macros.source(["push", "Ofast", "function", "pop"])
        self.assertIn("#pragma GCC push_options\n", text)
        self.assertIn('#pragma GCC optimize("Ofast")\n', text)
        self.assertIn("void f3(void) {}\n", text)
        self.assertIn("#pragma GCC pop_options\n", text)
        # Before the first step and after each of the four.
        self.assertEqual(text.count("int s"), 5 * len(macros.MACROS))
        self.assertIn("#if __FINITE_MATH_ONLY__\nint s4_finite = 1;\n", text)

    def test_a_program_definition_is_written_as_the_step_names_it(self):
        text = macros.source(["fast-math", "function", "define-fast", "fast-math"])
        self.assertIn("#define __FAST_MATH__ 7\n", text)
        self.assertTrue(all(macros.valid(steps) for steps in macros.REPEATS))

    def test_a_pop_needs_a_push_before_it(self):
        self.assertFalse(macros.valid(["pop"]))
        self.assertFalse(macros.valid(["push", "pop", "pop"]))
        self.assertTrue(macros.valid(["push", "function", "pop"]))
        self.assertTrue(all(macros.valid(steps) for steps in macros.THREE_STEPS + macros.FOUR_STEPS))


class OptionListTests(unittest.TestCase):
    def test_values_fold_into_the_name(self):
        text = options.frozen([("align-functions=16", ""), ("align-functions", ""),
                               ("rtti", "C++/D/ObjC++")])
        lines = [line for line in text.splitlines() if not line.startswith("#")]
        self.assertEqual(lines, ["align-functions", "align-functions=", "rtti C++/D/ObjC++"])

    def test_the_frozen_list_names_what_gcc_ignores_by_omission(self):
        listed = {line.split(" ")[0] for line in options.OUT.read_text().splitlines()
                  if line and not line.startswith("#")}
        for applied in ("fast-math", "no-math-errno", "wrapv", "pack-struct", "align-functions="):
            self.assertIn(applied, listed)
        for ignored in ("strict-overflow", "no-strict-overflow", "builtin", "no-builtin"):
            self.assertNotIn(ignored, listed)


if __name__ == "__main__":
    unittest.main()
