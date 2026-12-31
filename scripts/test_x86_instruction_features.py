"""Tests of scripts/x86_instruction_features.py's allowed sets.

The fixture tests need no compiler; the object test needs iced-x86 and
binutils' `as`, `readelf` and `objcopy`, and is skipped without them.
"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import x86_instruction_features as audit

IGNORED = [("clang", "attribute", processor, "abm") for processor in ("amdfam10", "bdver4", "btver2")]


class ReferenceTest(unittest.TestCase):
    def setUp(self):
        self.reference = audit.references()

    def test_an_attribute_clang_ignores_allows_only_the_baseline(self):
        # Clang 23 does not take `abm` and ignores the whole attribute, so
        # the processor's POPCNT and LZCNT are not the reference's.
        for cell in IGNORED:
            self.assertEqual(self.reference[cell], set(), cell)
            self.assertEqual(audit.beyond({"popcnt"}, self.reference[cell]), {"popcnt"}, cell)

    def test_an_option_clang_refuses_has_no_cell(self):
        for processor in ("amdfam10", "bdver4", "btver2"):
            self.assertNotIn(("clang", "command-line", processor, "abm"), self.reference)

    def test_gcc_takes_no_abm(self):
        # GCC's `no-abm` takes LZCNT and POPCNT from `amdfam10` and LZCNT
        # from `bdver4`, which keeps POPCNT.
        self.assertFalse({"lzcnt", "popcnt"} & self.reference[("gcc", "attribute", "amdfam10", "abm")])
        allowed = self.reference[("gcc", "attribute", "bdver4", "abm")]
        self.assertIn("popcnt", allowed)
        self.assertNotIn("lzcnt", allowed)

    def test_a_spec_clang_takes_keeps_the_processor(self):
        allowed = self.reference[("clang", "attribute", "haswell", "popcnt")]
        self.assertNotIn("popcnt", allowed)
        self.assertIn("avx2", allowed)


@unittest.skipUnless(audit.Decoder is not None and all(map(shutil.which, ("as", "readelf", "objcopy"))),
                     "needs iced-x86 and binutils")
class ObjectTest(unittest.TestCase):
    def test_popcnt_under_an_ignored_attribute_is_flagged(self):
        reference = audit.references()
        with tempfile.TemporaryDirectory(prefix="bcc-instruction-features-test-") as name:
            source, obj = Path(name) / "popcnt.s", Path(name) / "popcnt.o"
            source.write_text(".text\nf:\n\tpopcntl %edi, %eax\n\tret\n")
            subprocess.run(["as", "--64", str(source), "-o", str(obj)], check=True)
            for cell in IGNORED:
                found = audit.outside(obj, reference[cell])
                self.assertEqual(len(found), 1, cell)
                self.assertIn("popcnt", found[0], cell)


if __name__ == "__main__":
    unittest.main()
