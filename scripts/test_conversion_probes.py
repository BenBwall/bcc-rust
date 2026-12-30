"""Tests for conversion_probes.py's corpus, parser and record."""

import contextlib
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

import conversion_probes as probes


class CorpusTests(unittest.TestCase):
    def test_the_committed_corpus_is_the_generators(self):
        for name, text in probes.corpus("small", probes.RECORDED_RANDOM).items():
            self.assertEqual((probes.RECORD / name).read_bytes(), text.encode("utf-8"), name)

    def test_each_probe_is_one_line_with_its_own_function(self):
        for name, text in probes.corpus("small").items():
            names = [line.split("(")[0].split()[-1] for line in text.splitlines()
                     if line.split("(")[0].split()[-1:] and line.split("(")[0].split()[-1].startswith("p")
                     and line.split("(")[0].split()[-1][1:].isdigit()]
            self.assertEqual(len(names), len(set(names)), name)
            self.assertGreater(len(names), 100, name)

    def test_the_small_profile_crosses_fewer_types(self):
        full = {spelling for spelling, _, _ in probes.c_types("c23")}
        small = {spelling for spelling, _, _ in probes.c_types("c23", "small")}
        self.assertLess(small, full)
        self.assertEqual(small, probes.SMALL & full)


class RandomCorpusTests(unittest.TestCase):
    def test_a_seed_gives_the_same_files_for_each_target(self):
        import conversion_random
        for kind in probes.TARGETS:
            first = conversion_random.random_corpus("c23", kind, 1, 200, 7)
            self.assertEqual(first, conversion_random.random_corpus("c23", kind, 1, 200, 7))
            self.assertIn("sysmac.h", first)
            self.assertEqual(probes.file_target(f"c23-{kind}-p00.c"), probes.TARGETS[kind])
            self.assertEqual(probes.file_extra(f"c23-{kind}-p00.c"), ["-ffreestanding"])
        self.assertEqual(probes.file_target("gnu17-pairs.c"), probes.TARGET)
        self.assertEqual(probes.file_extra("gnu17-pairs.c"), [])


class ShapesCorpusTests(unittest.TestCase):
    def test_a_seed_gives_the_same_shapes_for_each_target(self):
        import conversion_shapes
        for kind in probes.SHAPES_TARGETS:
            first = conversion_shapes.shapes_corpus("gnu17", kind, 1, 200, 7)
            self.assertEqual(first, conversion_shapes.shapes_corpus("gnu17", kind, 1, 200, 7))
            self.assertIn("sys2.h", first)
            self.assertEqual(probes.file_target(f"gnu17-{kind}-s00.c"), probes.TARGETS[kind])
            self.assertEqual(probes.file_extra(f"gnu17-{kind}-s00.c"), ["-ffreestanding"])


class ConstantsCorpusTests(unittest.TestCase):
    def test_a_seed_gives_the_same_constants_for_each_target(self):
        for kind in probes.CONSTANTS_TARGETS:
            first = probes.constants_corpus("gnu17", kind, 100, 7)
            self.assertEqual(first, probes.constants_corpus("gnu17", kind, 100, 7))
            self.assertIn("sys3.h", first)
            self.assertIn('#include "sys3.h"', first[f"gnu17-{kind}-c00.c"])
            self.assertEqual(probes.file_target(f"gnu17-{kind}-c00.c"), probes.TARGETS[kind])
            self.assertEqual(probes.file_extra(f"gnu17-{kind}-c00.c"), ["-ffreestanding"])


class ParseTests(unittest.TestCase):
    def test_reads_both_compilers_formats(self):
        text = ("a.c:3:14: warning: implicit conversion loses integer precision: 'int' to 'short' "
                "[-Wimplicit-int-conversion]\n"
                "a.c:4:5: error: unsigned conversion from 'int' to 'unsigned char' changes value "
                "from '300' to '44' [-Werror=overflow]\n"
                "a.c:5:6: error: implicit conversion loses integer precision: 'long' to 'int' "
                "[-Werror,-Wshorten-64-to-32]\n"
                "    3 |   short s = i;\n")
        self.assertEqual(probes.parse(text), [
            ("a.c", 3, 14, "warning", "-Wimplicit-int-conversion",
             "implicit conversion loses integer precision: 'int' to 'short'"),
            ("a.c", 4, 5, "error", "-Woverflow",
             "unsigned conversion from 'int' to 'unsigned char' changes value from '300' to '44'"),
            ("a.c", 5, 6, "error", "-Wshorten-64-to-32",
             "implicit conversion loses integer precision: 'long' to 'int'"),
        ])

    def test_record_lines_sort_by_place(self):
        lines = ["b.c:2:1: [-Wx] t", "a.c:10:1: [-Wx] t", "a.c:9:12: [-Wx] t", "a.c:9:3: [-Wx] t"]
        self.assertEqual(sorted(lines, key=probes.record_order),
                         ["a.c:9:3: [-Wx] t", "a.c:9:12: [-Wx] t", "a.c:10:1: [-Wx] t", "b.c:2:1: [-Wx] t"])


class CheckTests(unittest.TestCase):
    def test_check_skips_without_clang_unless_required(self):
        with tempfile.TemporaryDirectory() as directory:
            missing = str(Path(directory) / "no-clang")
            for required, status in ((False, 0), (True, 1)):
                argv = ["conversion_probes.py", "record", "--check", "--clang", missing]
                if required:
                    argv.append("--require-clang")
                with mock.patch.object(sys, "argv", argv), contextlib.redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(probes.main(), status)
                self.assertIn("skipped", out.getvalue())

    def test_check_reports_a_stale_corpus(self):
        with tempfile.TemporaryDirectory() as directory:
            probes.generate(directory, "small")
            path = Path(directory) / "gnu17-misc.c"
            path.write_text(path.read_text(encoding="utf-8") + "int extra;\n", encoding="utf-8")
            argv = ["conversion_probes.py", "record", "--check", "--directory", directory]
            with mock.patch.object(sys, "argv", argv), contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(probes.main(), 1)
            self.assertIn("gnu17-misc.c", out.getvalue())


if __name__ == "__main__":
    unittest.main()
