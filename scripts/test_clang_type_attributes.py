"""Tests for clang_type_attributes.py's list."""

import re
import unittest

import clang_attribute_spellings
import clang_type_attributes as generator


class ListTests(unittest.TestCase):
    def test_the_committed_list_is_sorted_with_known_positions(self):
        # `catalog::clang_type_attribute` searches the list by binary search.
        text = generator.LIST.read_text()
        block = text.split(generator.START, 1)[1].split(generator.END, 1)[0]
        rows = clang_attribute_spellings.entries(block)
        self.assertGreater(len(rows), 40)
        names = [name for name, _ in rows]
        self.assertEqual(names, sorted(set(names)))
        for name, flags in rows:
            self.assertLessEqual({flag.strip() for flag in flags.split("|")}, {"SPECIFIER", "DECLARATOR"}, name)

    def test_calling_conventions_and_vectors_are_type_attributes(self):
        text = generator.LIST.read_text()
        for name in ("vector_size", "address_space", "stdcall", "ms_abi", "preserve_none"):
            self.assertRegex(text, rf'\("{name}", SPECIFIER \| DECLARATOR\)')
        self.assertRegex(text, r'\("nocf_check", DECLARATOR\)')
        # Clang takes the bounds attributes after the specifiers only.
        self.assertRegex(text, r'\("counted_by", SPECIFIER\)')

    def test_each_scoped_table_name_is_measured_once_with_its_arguments(self):
        measured = dict(generator.spellings())
        self.assertEqual(measured["cleanup"], "gnu::cleanup(cl)")
        self.assertEqual(measured["preserve_none"], "clang::preserve_none")
        # Names known for other targets only are measured too.
        self.assertIn("riscv_vector_cc", measured)


class EntriesTests(unittest.TestCase):
    def test_every_row_of_the_spelling_table_is_read(self):
        # A flag with digits (`X86_ONLY`) once hid its rows from the check.
        block = clang_attribute_spellings.committed()[1]
        self.assertEqual(len(clang_attribute_spellings.entries(block)), len(re.findall(r'^\s*\(\s*$|^\s*\("', block, re.M)))


if __name__ == "__main__":
    unittest.main()
