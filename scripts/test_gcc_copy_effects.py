"""Tests for gcc_copy_effects.py's readers of GCC's and bcc's assembly."""

import unittest

import gcc_copy_effects as effects


class ReaderTests(unittest.TestCase):
    def test_layout_values_read_gcc_and_bcc_forms(self):
        gcc = "R0:\n\t.long\t64\nR1:\n\t.zero\t4\n"
        bcc = "R0:\n\t.byte\t64,0,0,0\nR1:\n\t.zero\t4\n"
        self.assertEqual(effects.layout_values(gcc, 2), [64, 0])
        self.assertEqual(effects.layout_values(bcc, 2), [64, 0])
        self.assertIsNone(effects.layout_values(gcc, 3))

    def test_symbol_facts_read_the_copies_only(self):
        assembly = "\n".join([
            '\t.section\t.xs,"ax",@progbits', "\t.globl\tsrc", "src:", "\t.p2align\t6", "\t.globl\tdst",
            "dst:", '\t.section\t.init_array.00200,"aw"', "\t.quad\tdst", "\t.quad\tsrc", "\t.comm\tmid,4,32",
        ])
        self.assertEqual(effects.symbol_facts(assembly), [
            "mid COMMON LOCAL DEFAULT align32=1", "dst .xs GLOBAL DEFAULT align32=1", "array .init_array.200:dst"])

    def test_every_case_has_an_expectation(self):
        text = effects.FIXTURE.read_text()
        for block in text.split("=== ")[1:]:
            name, rest = block.split("\n", 1)
            source, expected = rest.split("--- gcc\n")
            self.assertTrue(expected.strip(), name)
            self.assertIn("copy(", source, name)


if __name__ == "__main__":
    unittest.main()
