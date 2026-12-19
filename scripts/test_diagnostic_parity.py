"""Tests of the diagnostic parity tool's reading, matching and reporting.

Run from the repository root with
`python3 -m unittest scripts/test_diagnostic_parity.py`. The test that runs
compilers needs `BCC` (a bcc-rust executable) and `CLANG` in the
environment and is skipped, by name, without them.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import diagnostic_parity as parity  # noqa: E402

CLANG_OUTPUT = """\
a.c:3:7: warning: unused variable 'x' [-Wunused-variable]
    3 |   int x;
      |       ^
a.c:5:1: error: call to undeclared function 'g'; ISO C99 and later do not support \
implicit function declarations [-Wimplicit-function-declaration]
a.c:6:2: warning: comparison of integers of different signs [-Werror,-Wsign-compare]
a.c:6:2: note: expanded from macro 'M'
In file included from a.c:1:
b.h:2:9: fatal error: 'c.h' file not found
<command line>:1:9: warning: 'X' macro redefined [-Wmacro-redefined]
clang: warning: argument unused during compilation: '-c' [-Wunused-command-line-argument]
2 warnings and 2 errors generated.
"""

GCC_OUTPUT = """\
a.c: In function 'f':
a.c:3:7: warning: unused variable 'x' [-Wunused-variable]
a.c:4:3: error: expected ';' before '}' token
a.c:9:5: warning: format '%d' expects argument of type 'int' [-Wformat=]
a.c:10:5: error: 'y' is used uninitialized [-Werror=uninitialized]
cc1: all warnings being treated as errors
cc1: warning: command-line option '-Wfoo' is valid for C++ but not for C
"""


class ParseTests(unittest.TestCase):
    def test_clang_lines_become_keys(self):
        diagnostics = parity.parse_diagnostics(CLANG_OUTPUT)
        keys = [parity.diagnostic_key(d) for d in diagnostics]
        self.assertEqual(keys, [
            ("a.c", 3, "warning", "unused-variable"),
            ("a.c", 5, "error", "implicit-function-declaration"),
            ("a.c", 6, "warning", "sign-compare"),
            ("b.h", 2, "error", ""),
            ("<command line>", 1, "warning", "macro-redefined"),
            ("<driver>", 0, "warning", "unused-command-line-argument"),
        ])

    def test_gcc_lines_become_keys(self):
        diagnostics = parity.parse_diagnostics(GCC_OUTPUT)
        keys = [parity.diagnostic_key(d) for d in diagnostics]
        self.assertEqual(keys, [
            ("a.c", 3, "warning", "unused-variable"),
            ("a.c", 4, "error", ""),
            ("a.c", 9, "warning", "format="),
            ("a.c", 10, "error", "uninitialized"),
            ("<driver>", 0, "warning", ""),
        ])

    def test_option_lists(self):
        self.assertEqual(parity.option_group("-Werror,-Wsign-compare"), "sign-compare")
        self.assertEqual(parity.option_group("-Werror=uninitialized"), "uninitialized")
        self.assertEqual(parity.option_group("-Werror"), "")
        self.assertEqual(parity.option_group("-Wformat="), "format=")

    def test_classes_hide_names_and_numbers(self):
        self.assertEqual(parity.message_class("use of undeclared identifier 'foo'"),
                         "use of undeclared identifier '_'")
        self.assertEqual(parity.message_class("array index 4 is past the end"),
                         "array index N is past the end")


def diagnostic(line, group="", severity="warning", file="a.c", message="m"):
    return {"file": file, "line": line, "severity": severity, "group": group,
            "message": message}


class CompareTests(unittest.TestCase):
    def test_matches_count_duplicates(self):
        both, missed, extra, regrouped = parity.compare(
            [diagnostic(1, "x"), diagnostic(1, "x"), diagnostic(2, "y")],
            [diagnostic(1, "x"), diagnostic(3, "z")])
        self.assertEqual(len(both), 1)
        self.assertEqual([d["line"] for d in missed], [1, 2])
        self.assertEqual([d["line"] for d in extra], [3])
        self.assertEqual(regrouped, [])

    def test_another_group_on_one_line_is_regrouped(self):
        both, missed, extra, regrouped = parity.compare(
            [diagnostic(4, "gnu-label-as-value")], [diagnostic(4, "pedantic")])
        self.assertEqual((both, missed, extra), ([], [], []))
        self.assertEqual([(r["group"], b["group"]) for r, b in regrouped],
                         [("gnu-label-as-value", "pedantic")])

    def test_one_message_class_pairs_first(self):
        both, missed, extra, regrouped = parity.compare(
            [diagnostic(4, "", "error", message="expected ';'"),
             diagnostic(4, "pedantic", message="label 'x' as value")],
            [diagnostic(4, "gnu-label-as-value", message="label 'y' as value"),
             diagnostic(4, "", "error", message="other words")])
        self.assertEqual(len(both), 1)
        self.assertEqual([(r["message"], b["message"]) for r, b in regrouped],
                         [("label 'x' as value", "label 'y' as value")])

    def test_another_severity_is_no_regrouping(self):
        _, missed, extra, regrouped = parity.compare(
            [diagnostic(4, "x", "error")], [diagnostic(4, "x", "warning")])
        self.assertEqual((len(missed), len(extra), regrouped), (1, 1, []))

    def test_middle_end_groups(self):
        self.assertTrue(parity.is_middle_end("gcc", diagnostic(1, "maybe-uninitialized")))
        self.assertTrue(parity.is_middle_end(
            "gcc", diagnostic(1, "uninitialized", message="'x' is used uninitialized")))
        self.assertFalse(parity.is_middle_end(
            "gcc", diagnostic(1, "uninitialized", message="'x' is initialized with itself")))
        self.assertFalse(parity.is_middle_end("clang", diagnostic(1, "uninitialized")))


class FixtureOptionTests(unittest.TestCase):
    def test_identity_and_options(self):
        self.assertEqual(
            parity.translate_fixture_options(
                ["--compiler-identity=gcc", "--diagnostic-format=gcc", "-std=gnu17", "-Wall",
                 "--target=x86_64-unknown-linux-gnu", "-I", "dir"]),
            ("gcc", ["-std=gnu17", "-Wall", "-I", "dir"]))
        self.assertEqual(parity.translate_fixture_options(["--std=c99", "-pedantic"]),
                         ("clang", ["-nostdlibinc", "-std=c99", "-pedantic"]))

    def test_other_identities_and_targets_are_skipped(self):
        self.assertIsNone(parity.translate_fixture_options(["--compiler-identity=msvc"]))
        self.assertIsNone(parity.translate_fixture_options(["--target=x86_64-pc-windows-msvc"]))
        self.assertIsNone(parity.translate_fixture_options(["--diagnostic-format=bcc"]))


class ReportTests(unittest.TestCase):
    def result(self, corpus, source, reference, bcc):
        return {"identity": "gcc", "corpus": corpus, "source": source, "options": "-Wall",
                "cwd": "/w/proj", "reference": reference, "bcc": bcc,
                "reference_status": 0, "bcc_status": 0}

    def test_real_world_classes_rank_first(self):
        results = [
            self.result("suite", "a.c", [diagnostic(1, "many")], []),
            self.result("suite", "b.c", [diagnostic(1, "many")], []),
            self.result("realworld", "c.c", [], [diagnostic(2, "rare")]),
        ]
        table = parity.tally(results)
        order = [entry["class"] for entry in parity.ranked(table.values())]
        self.assertEqual(order, ["-Wrare", "-Wmany"])
        rare = table[("gcc", "realworld", "-Wrare")]
        self.assertEqual(rare["files"]["extra"], {"proj/c.c"})
        self.assertEqual(rare["examples"]["extra"], ["a.c:2 (proj/c.c -Wall)"])

    def test_markdown_summary(self):
        results = [self.result("suite", "a.c", [diagnostic(1, "x")], [diagnostic(1, "x")])]
        counts, units = parity.summary(results)
        text = parity.render_markdown(parity.tally(results), counts, units, 10, 2)
        self.assertIn("| gcc | suite | 1 | 1 | 1 | 0 | 0 | 0 | 0 | 0 |", text)

    def test_a_compiler_that_did_not_start_is_not_compared(self):
        missing = self.result("suite", "a.c", [diagnostic(1, "x")], [])
        missing["bcc_status"] = "failed: [Errno 2] No such file or directory"
        counts, _ = parity.summary([missing])
        self.assertEqual(counts[("gcc", "suite", "exact")], 0)
        self.assertEqual(counts[("gcc", "suite", "skipped")], 1)
        self.assertEqual(counts[("gcc", "suite", "bcc_crash")], 1)
        self.assertEqual([entry["class"] for entry in parity.tally([missing]).values()],
                         ["bcc failed"])

    def test_cut_and_failed_units_are_not_compared(self):
        cut = self.result("suite", "a.c", [diagnostic(1, "x")], [])
        cut["bcc_dropped"] = True
        failed = self.result("suite", "b.c", [diagnostic(1, "x")], [])
        failed["reference_status"] = "timeout"
        counts, units = parity.summary([cut, failed])
        self.assertEqual(counts[("gcc", "suite", "skipped")], 2)
        self.assertEqual(parity.tally([cut, failed]), {})


class GeneratedCorpusTests(unittest.TestCase):
    def test_units_are_distinct_and_named(self):
        units = list(parity.flow_corpus())
        names = [name for name, _ in units]
        self.assertEqual(len(names), len(set(names)))
        self.assertGreater(len(units), 150)
        for name, text in units:
            self.assertRegex(name, r"^[a-z0-9_]+$")
            self.assertTrue(text.endswith("\n") or name == "missing_newline", name)


@unittest.skipUnless(os.environ.get("BCC") and shutil.which(os.environ.get("CLANG", "")),
                     "needs BCC and CLANG naming a bcc-rust and a clang executable")
class CompilerTests(unittest.TestCase):
    def test_a_unit_runs_against_clang(self):
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "u.c"
            source.write_text("int f(void) { int unused; return 0; }\n")
            output = Path(directory) / "out.jsonl"
            status = parity.main(["run", "--bcc", os.environ["BCC"], "--identity", "clang",
                                  "--reference", os.environ["CLANG"], "--corpus", "t",
                                  "--options=-Wall", "--cwd", directory,
                                  "--sources", "u.c", "--output", str(output)])
            self.assertEqual(status, 0)
            result = json.loads(output.read_text())
            self.assertEqual([parity.diagnostic_key(d) for d in result["reference"]],
                             [("u.c", 1, "warning", "unused-variable")])
            self.assertEqual(parity.compare(result["reference"], result["bcc"])[1:],
                             ([], [], []))


if __name__ == "__main__":
    unittest.main()
