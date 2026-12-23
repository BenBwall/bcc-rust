"""Tests for attribute_type_positions.py's sweep."""

import unittest

import attribute_type_positions as sweep


class SweepTests(unittest.TestCase):
    def test_every_catalog_name_is_swept_in_gnu_spelling(self):
        spellings = sweep.attributes()
        for name in ("gnu::optimize", "gnu::noipa", "gnu::nonstring", "gnu::aligned", "deprecated"):
            self.assertIn(name, spellings)
        self.assertEqual(len(spellings), len(set(spellings)))

    def test_attributes_that_take_arguments_are_also_swept_with_them(self):
        spellings = sweep.attributes()
        for spelling in ('gnu::error("x")', 'gnu::optimize("O3")', "gnu::aligned(16)",
                         "clang::address_space(1)", 'deprecated("x")'):
            self.assertIn(spelling, spellings)

    def test_a_unit_has_the_prelude_then_one_declaration_a_line(self):
        text = sweep.unit("array", ["gnu::noipa", "deprecated"])
        self.assertEqual(text, sweep.PRELUDE + "\nint a0[2] [[gnu::noipa]];\nint a1[2] [[deprecated]];\n")
        text = sweep.unit("cconv-specifier", ["gnu::noipa"])
        self.assertEqual(text, sweep.PRELUDE + "\nint [[gnu::noipa]] __cdecl c0(void);\n")

    def test_the_fixture_has_a_verdict_for_each_spelling_and_position(self):
        lines = [line for line in sweep.FIXTURE.read_text().splitlines() if not line.startswith("#")]
        self.assertEqual(lines[0], f"@prelude|{sweep.PRELUDE}")
        declared = [line.split("|", 2)[1] for line in lines if line.startswith("@position|")]
        self.assertEqual(declared, list(sweep.POSITIONS))
        rows = [line for line in lines if not line.startswith("@")]
        self.assertEqual(len(rows), len(sweep.attributes()) * len(sweep.POSITIONS))
        for row in rows:
            position, _, clang, gcc = row.split("|")
            self.assertIn(position, sweep.POSITIONS)
            self.assertIn(clang, ("error", "warning", "none"))
            self.assertIn(gcc, ("error", "warning", "none"))


if __name__ == "__main__":
    unittest.main()
