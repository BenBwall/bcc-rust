"""Tests of scripts/avx512_exact_check.py that need no compiler."""

import random
import re
import struct
import unittest

import avx512_exact_check as check


class ProgramTest(unittest.TestCase):
    def test_every_case_and_immediate_is_a_function_called_once(self):
        text = check.program(2, 1, [0, 0x40])
        expected = sum(len(check.imm_list(name)) for name, *_ in check.cases())
        defined = re.findall(r"^static __attribute__\(\(noinline, target\(\"[^\"]+\"\)\)\) void case(\d+)\(void\)",
                             text, re.MULTILINE)
        called = re.findall(r"^  case(\d+)\(\);$", text, re.MULTILINE)
        self.assertEqual(len(defined), expected)
        self.assertEqual(defined, called)

    def test_controls_are_the_mxcsr_bits_given(self):
        text = check.program(1, 1, [0, 0x40, 0x8000])
        self.assertIn("static const unsigned controls[] = {0x0, 0x40, 0x8000};", text)
        # The interpreter's variant runs with the defaults alone.
        self.assertIn("#ifdef CHECK_FENV\nstatic const unsigned controls[] = {0};", text)

    def test_masked_forms_take_their_reference_flags_from_quiet_lanes(self):
        text = check.program(1, 1, [0])
        masked = check.case_function(0, "_mm512_mask_getexp_pd", "_mm512_mask_getexp_{l}(b, m, a)", "pd", 8,
                                     None, 1)
        self.assertIn("#ifdef REFERENCE", masked)
        self.assertIn("quiet_lanes(&a, sizeof a, 8, m, 0);", masked)
        self.assertIn("quiet_lanes(&b, sizeof b, 8, m, 0);", masked)
        # A reduction's mask chooses its start values, not lanes it leaves
        # uncomputed: no second call.
        reduction = check.case_function(0, "_mm512_mask_reduce_add_ps", "_mm512_mask_reduce_add_{l}(m, a)", "ps",
                                        16, None, 1)
        self.assertNotIn("REFERENCE", reduction)
        unmasked = check.case_function(0, "_mm512_getexp_ps", "_mm512_getexp_{l}(a)", "ps", 0, None, 1)
        self.assertNotIn("REFERENCE", unmasked)
        self.assertIn("quiet_lanes", text)

    def test_immediates_cover_each_field(self):
        self.assertEqual(check.imm_list("_mm512_cvt_roundpd_epi32"), [4, 8, 9, 10, 11])
        self.assertEqual(len(check.imm_list("_mm512_getmant_ps")), 12)
        self.assertIn(0xF0, check.imm_list("_mm512_roundscale_pd"))
        self.assertEqual(check.imm_list("_mm512_reduce_add_ps"), [None])

    def test_pool_puts_float_edges_in_the_first_operands_on_odd_trials(self):
        pool = check.pool_bytes(10, random.Random(3))
        self.assertEqual(len(pool), 10 * 256)
        odd = struct.unpack("<32I", pool[256:384])
        self.assertTrue(all(value in check.F32 for value in odd))
        even = struct.unpack("<16Q", pool[0:128])
        self.assertTrue(all(value in check.F64 for value in even))


class CompareTest(unittest.TestCase):
    def test_differences_are_grouped_by_case(self):
        reference = ["a#1/0/0/0/0:00 f00", "a#1/1/0/0/0:01 f00", "b/0/0/0/0:02 f01"]
        lines = ["a#1/0/0/0/0:00 f00", "a#1/1/0/0/0:ff f00", "b/0/0/0/0:02 f00"]
        failures = check.compare(reference, lines)
        self.assertEqual(sorted(failures), ["a#1", "b"])
        self.assertEqual(len(failures["a#1"]), 1)

    def test_a_short_run_is_a_failure(self):
        self.assertIn("<line count>", check.compare(["x/0:00 f00"], []))


if __name__ == "__main__":
    unittest.main()
