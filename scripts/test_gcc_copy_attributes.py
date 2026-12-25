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

    def test_layout_follows_what_gcc_14_copies(self):
        kinds = copy.entries(block(copy.TABLE.read_text()))
        for kind in kinds:
            self.assertIn("aligned", kinds[kind], kind)
        self.assertIn("packed", kinds["TYPE"])
        self.assertIn("packed", kinds["MEMBER_FROM_TYPE"])
        self.assertNotIn("packed", kinds["VARIABLE_FROM_TYPE"])
        # Linkage, visibility and inlining stay the function's own.
        for name in ("alias", "weak", "visibility", "noinline", "always_inline"):
            self.assertNotIn(name, kinds["FUNCTION"], name)

    def test_entries_ignore_layout(self):
        self.assertEqual(copy.entries('const A: &[&str] = &["x", "y"];\nconst B: &[&str] = &[\n    "z",\n];'),
                         {"A": ["x", "y"], "B": ["z"]})


if __name__ == "__main__":
    unittest.main()
