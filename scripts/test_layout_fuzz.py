"""Tests for layout_fuzz.py's choice of reference compilers."""

from pathlib import Path
import unittest

import layout_fuzz as fuzz


class ReferenceTests(unittest.TestCase):
    def test_the_default_clang_is_the_pinned_one(self):
        clang = fuzz.default_clang()
        self.assertEqual(clang.parent, fuzz.ROOT / "target/llvm/bin")
        self.assertIn(clang.name, ("clang", "clang.exe"))
        self.assertEqual(fuzz.CLANG, clang)

    def test_the_linux_references_run_the_given_clang(self):
        commands = fuzz.linux_references(Path("/pinned/bin/clang"), Path("/w/lf_1.c"))
        self.assertEqual(commands["clang"], ["/pinned/bin/clang", "-w", "-O0", "/w/lf_1.c"])
        self.assertEqual(commands["gcc"][0], "gcc")
        self.assertNotIn("clang", [command[0] for command in commands.values()])

    def test_the_wsl_arm_needs_a_named_clang(self):
        linux_host = fuzz.LINUX_HOST
        try:
            fuzz.LINUX_HOST = False
            with self.assertRaises(SystemExit) as stopped:
                fuzz.build_and_run("linux", Path("/w/lf_1.c"), Path("/w"), Path("/bcc"), None,
                                   clang=Path("/pinned/bin/clang"))
            self.assertIn("--wsl-clang", str(stopped.exception))
        finally:
            fuzz.LINUX_HOST = linux_host


if __name__ == "__main__":
    unittest.main()
