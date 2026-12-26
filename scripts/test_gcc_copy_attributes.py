"""Tests for gcc_copy_attributes.py's table."""

import unittest

import gcc_copy_attributes as copy


def block(text):
    return text.split(copy.START, 1)[1].split(copy.END, 1)[0]


class TableTests(unittest.TestCase):
    def test_every_kind_is_listed_sorted(self):
        kinds = copy.entries(block(copy.TABLE.read_text()))
        self.assertEqual(list(kinds), [kind[0] for kind in copy.KINDS])
        for kind, names in kinds.items():
            self.assertEqual(names, sorted(names), kind)

    def test_linkage_visibility_and_inlining_stay_the_function_s_own(self):
        kinds = copy.entries(block(copy.TABLE.read_text()))
        self.assertIn("section", kinds["FUNCTION"])
        self.assertIn("section", kinds["VARIABLE"])
        for name in ("alias", "weak", "visibility", "noinline", "always_inline"):
            self.assertNotIn(name, kinds["FUNCTION"], name)

    def test_entries_ignore_layout(self):
        self.assertEqual(copy.entries('const A: &[&str] = &["x", "y"];\nconst B: &[&str] = &[\n    "z",\n];'),
                         {"A": ["x", "y"], "B": ["z"]})


if __name__ == "__main__":
    unittest.main()
