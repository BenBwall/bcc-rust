"""Tests for calling_convention_effects.py's table."""

import contextlib
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

import calling_convention_effects as effects


def block(text):
    return text.split(effects.START, 1)[1].split(effects.END, 1)[0]


class TableTests(unittest.TestCase):
    def test_every_convention_has_one_sorted_row_with_known_bits(self):
        rows = effects.entries(block(effects.TABLE.read_text()))
        keys = [(name, spelling) for name, spelling, _, _ in rows]
        self.assertEqual(keys, [(name, spelling) for name, _ in sorted(effects.CONVENTIONS)
                                for spelling, _ in effects.spellings(name)])
        bits = {flag for flag, _ in effects.TARGETS} | {"0"}
        for name, _, clang, gcc in rows:
            self.assertLessEqual({part.strip() for part in clang.split("|")}, bits, name)
            self.assertLessEqual({part.strip() for part in gcc.split("|")}, set(effects.GCC_TARGETS) | {"0"}, name)

    def test_keywords_are_measured_for_clang_alone(self):
        rows = {(name, spelling): (clang, gcc)
                for name, spelling, clang, gcc in effects.entries(block(effects.TABLE.read_text()))}
        for name in effects.KEYWORDS:
            self.assertEqual(rows[name, "KEYWORD"][1], "0", name)
        # Clang applies `__regcall` on x86-64, not on WebAssembly.
        self.assertEqual(rows["regcall", "KEYWORD"][0], "LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC")

    def test_device_kernel_is_applied_on_x86_64_though_clang_warns(self):
        rows = {(name, spelling): (clang, gcc)
                for name, spelling, clang, gcc in effects.entries(block(effects.TABLE.read_text()))}
        self.assertEqual(rows["device_kernel", "GNU"], ("LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC", "0"))
        self.assertEqual(rows["riscv_vector_cc", "GNU"], ("0", "0"))

    def test_gcc_applies_no_callee_saved_registers_in_its_own_spellings_only(self):
        rows = {(name, spelling): (clang, gcc)
                for name, spelling, clang, gcc in effects.entries(block(effects.TABLE.read_text()))}
        for spelling in ("GNU", "GNU_SCOPE"):
            self.assertEqual(rows["no_callee_saved_registers", spelling], ("0", "LINUX_GNU | LINUX_MUSL"))
        self.assertEqual(rows["no_callee_saved_registers", "CLANG_SCOPE"], ("0", "0"))

    @unittest.skipUnless(effects.CLANG.is_file(), "the pinned Clang is not built")
    def test_the_check_rejects_an_edited_row(self):
        text = effects.TABLE.read_text()
        edited = text.replace('("riscv_vector_cc", GNU, 0, 0)', '("riscv_vector_cc", GNU, LINUX_GNU, 0)', 1)
        self.assertNotEqual(edited, text)
        for label, mutated, expected in (("unmodified", text, 0), ("edited", edited, 1)):
            with tempfile.TemporaryDirectory() as directory:
                table = Path(directory) / "conventions.rs"
                table.write_text(mutated)
                with mock.patch.object(effects, "TABLE", table), mock.patch.object(effects, "ROOT", Path(directory)), \
                        mock.patch.object(sys, "argv", ["calling_convention_effects.py", "--check", "--only", "clang"]), \
                        contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                    self.assertEqual(effects.main(), expected, label)


if __name__ == "__main__":
    unittest.main()
