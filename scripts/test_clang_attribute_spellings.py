"""Tests for clang_attribute_spellings.py's table."""

import contextlib
import io
from pathlib import Path
import re
import sys
import unittest
from unittest import mock

import clang_attribute_spellings as spellings

FLAGS = {"GNU", "GNU_SCOPE", "CLANG_SCOPE", "DECLSPEC", "WINDOWS_ONLY", "GLIBC_ONLY",
         "WASM_ONLY", "X86_ONLY", "OTHER_TARGETS_ONLY"}


class TableTests(unittest.TestCase):
    def test_the_committed_table_is_sorted_with_known_flags(self):
        # `catalog::spellings` searches the table by binary search.
        _, block, _ = spellings.committed()
        rows = spellings.entries(block)
        self.assertGreater(len(rows), 300)
        names = [name for name, _ in rows]
        self.assertEqual(names, sorted(set(names)))
        for name, flags in rows:
            written = {flag.strip() for flag in flags.split("|")}
            self.assertLessEqual(written, FLAGS, name)
            self.assertLessEqual(len(written & {"WINDOWS_ONLY", "GLIBC_ONLY", "WASM_ONLY", "X86_ONLY",
                                                "OTHER_TARGETS_ONLY"}), 1, name)

    def test_entries_read_wrapped_and_unwrapped_rows(self):
        block = '    ("aligned", GNU | GNU_SCOPE | DECLSPEC),\n    (\n        "export_name",\n' \
                '        GNU | CLANG_SCOPE | WASM_ONLY,\n    ),\n'
        self.assertEqual(spellings.entries(block), [("aligned", "GNU | GNU_SCOPE | DECLSPEC"),
                                                    ("export_name", "GNU | CLANG_SCOPE | WASM_ONLY")])

    def test_names_known_for_other_targets_and_wasm_are_listed(self):
        rows = dict(spellings.entries(spellings.committed()[1]))
        self.assertIn("OTHER_TARGETS_ONLY", rows["target_version"])
        for name in ("export_name", "import_module", "import_name"):
            self.assertIn("WASM_ONLY", rows[name])

    def test_the_recorded_count_and_digest_catch_a_deleted_row(self):
        # Without Clang's own list, CI sees a deleted row only through them.
        block = spellings.committed()[1]
        self.assertIn(spellings.summary(block), block)
        deleted = re.sub(r'\n\s*\("model", [A-Z0-9_| ]+\),', "", block, count=1)
        self.assertNotEqual(deleted, block)
        self.assertNotIn(spellings.summary(deleted), deleted)

    def test_check_is_skipped_visibly_without_the_pinned_clang(self):
        missing = Path(spellings.ROOT / "target" / "no-such-llvm" / "bin" / "clang")
        output = io.StringIO()
        with mock.patch.object(spellings, "CLANG", missing), \
                mock.patch.object(sys, "argv", ["clang_attribute_spellings.py", "--check"]), \
                contextlib.redirect_stdout(output):
            self.assertEqual(spellings.main(), 0)
        self.assertTrue(re.match(r"skipped: the pinned Clang is not built", output.getvalue()))


if __name__ == "__main__":
    unittest.main()
