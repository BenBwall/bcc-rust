"""Tests for gcc_copy_attributes.py's table and probes."""

import unittest

import gcc_copy_attributes as copy


def block(text):
    return text.split(copy.START, 1)[1].split(copy.END, 1)[0]


class TableTests(unittest.TestCase):
    def test_every_list_is_present_and_sorted(self):
        kinds = copy.entries(block(copy.TABLE.read_text()))
        self.assertEqual(list(kinds), [f"{kind}{suffix}" for kind in copy.SHAPES for suffix in ("", "_IGNORED")]
                         + ["UNMEASURED"])
        for kind, names in kinds.items():
            self.assertEqual(names, sorted(names), kind)

    def test_linkage_visibility_and_inlining_stay_the_function_s_own(self):
        kinds = copy.entries(block(copy.TABLE.read_text()))
        self.assertIn("section", kinds["FUNCTION"])
        self.assertIn("section", kinds["VARIABLE"])
        for name in ("alias", "weak", "visibility", "noinline", "always_inline"):
            self.assertNotIn(name, kinds["FUNCTION"], name)

    def test_attributes_measured_on_a_fitting_shape_are_copied(self):
        kinds = copy.entries(block(copy.TABLE.read_text()))
        for name in ("format", "format_arg", "alloc_size", "returns_nonnull", "malloc", "access"):
            self.assertIn(name, kinds["FUNCTION"], name)
        for name in ("cleanup", "nonstring", "uninitialized"):
            self.assertIn(name, kinds["VARIABLE"], name)

    def test_the_lists_of_kinds_an_attribute_is_not_for_are_disjoint(self):
        self.assertFalse(copy.FUNCTION_ONLY & copy.VARIABLE_ONLY)
        self.assertFalse(set(copy.UNKNOWN_HERE) & (copy.FUNCTION_ONLY | copy.VARIABLE_ONLY))

    def test_a_local_probe_stands_in_a_function(self):
        text = copy.program("LOCAL ATTR int src;", "__attribute__((copy(src))) int dst;",
                            "__attribute__((cleanup(cl)))", "cleanup", "dst")
        self.assertIn("void f(void) {\n__attribute__((cleanup(cl))) int src;", text)
        self.assertIn("static int hd = __builtin_has_attribute(dst, cleanup);", text)
        self.assertTrue(text.rstrip().endswith("o2 = hd; }"))

    def test_entries_ignore_layout(self):
        self.assertEqual(copy.entries('const A: &[&str] = &["x", "y"];\nconst B: &[&str] = &[\n    "z",\n];'),
                         {"A": ["x", "y"], "B": ["z"]})


if __name__ == "__main__":
    unittest.main()
