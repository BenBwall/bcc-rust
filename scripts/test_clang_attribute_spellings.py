"""Tests for clang_attribute_spellings.py's table."""

import contextlib
import io
from pathlib import Path
import re
import sys
import tempfile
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

    @unittest.skipUnless(spellings.CLANG.is_file(), "the pinned Clang is not built")
    def test_the_check_rejects_a_deleted_edited_or_reordered_row_without_clangs_list(self):
        # CI's installation lacks Clang's own list; the count, digest and
        # order recorded in the table must still catch each mutation.
        text = spellings.TABLE.read_text()
        # Whole rows swapped, flags and all: only their order changes.
        aligned = re.search(r'\n    \("aligned", [A-Z0-9_| ]+\),', text).group(0)
        weak = re.search(r'\n    \("weak", [A-Z0-9_| ]+\),', text).group(0)
        swapped = text.replace(aligned, "\0").replace(weak, aligned).replace("\0", weak)
        mutations = {
            "unmodified": (text, 0),
            "deleted": (re.sub(r'\n\s*\("model", [A-Z0-9_| ]+\),', "", text, count=1), 1),
            "edited": (text.replace('("vectorcall", GNU', '("vectorcall", DECLSPEC | GNU', 1), 1),
            "reordered": (swapped, 1),
        }
        for label, (mutated, expected) in mutations.items():
            self.assertTrue(label == "unmodified" or mutated != text, label)
            with tempfile.TemporaryDirectory() as directory:
                table = Path(directory) / "spellings.rs"
                table.write_text(mutated)
                with mock.patch.object(spellings, "TABLE", table), \
                        mock.patch.object(spellings, "ROOT", Path(directory)), \
                        mock.patch.object(spellings, "NAMES", Path(directory) / "missing.inc"), \
                        mock.patch.object(sys, "argv", ["clang_attribute_spellings.py", "--check", "--require-clang"]), \
                        contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(spellings.main(), expected, label)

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
