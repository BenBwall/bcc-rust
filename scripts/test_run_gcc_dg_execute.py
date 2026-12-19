"""gcc.dg runner regressions; python -m unittest discover -s scripts -p 'test_run_gcc_dg*.py'."""

import sys
import unittest
from pathlib import Path
import tempfile
from types import SimpleNamespace
from unittest.mock import patch

from run_gcc_dg_execute import (OTHER_ARCHITECTURES, directive_records, evaluate_selector, expected_failure,
                                select_tests, survey_test, dg_options)
import run_gcc_torture_execute as torture


def result(stderr="", exit_code=0, timeout=False, stdout=""):
    return {"stderr": stderr, "stdout": stdout, "exit": exit_code, "timeout": timeout, "seconds": 0}


def args(root, **flags):
    values = {"output": root / "output", "bcc": Path("bcc"), "timeout": 1, "target": "x86_64-unknown-linux-gnu",
              "memory_limit_mb": 0, "bcc_option": ["--compiler-identity=gcc"], "additional_sources": False,
              "target_selectors": False, "shouldfail": False}
    return SimpleNamespace(**{**values, **flags})


class SelectionTests(unittest.TestCase):
    def test_run_tests_are_selected_as_the_surveys_selected_them(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "torture").mkdir()
            files = {
                "run.c": "/* { dg-do run } */",
                "compile.c": "/* { dg-do compile } */",
                "x86.c": "/* { dg-do run { target { i?86-*-* x86_64-*-* } } } */",
                "hppa.c": "/* { dg-do run { target hppa*-*-hpux* } } */",
                "negated.c": "/* { dg-do run { target { ! ia32 } } } */",
                "var-expand3.c": "/* { dg-do run { target { powerpc*-*-* && vmx_hw } } } */",
                "torture/run.c": "/* { dg-do run } */",
                "torture/mips-hilo-2.c": "/* { dg-do run { target mips*-*-* } } */",
            }
            for name, text in files.items():
                (root / name).write_text(text, encoding="utf-8")
            self.assertEqual(select_tests(root), ["negated.c", "run.c", "x86.c", "torture/run.c"])
        self.assertEqual(len(OTHER_ARCHITECTURES), 9)


class SelectorTests(unittest.TestCase):
    def test_triplets_and_known_effective_targets_are_decided(self):
        for selector, expected in [
            ("{ target *-*-* }", True),
            ("{ target x86_64-*-* }", True),
            ("{ target i?86-*-* }", False),
            ("{ target { i?86-*-* x86_64-*-* } }", True),
            ("{ target i?86-*-* x86_64-*-* }", True),
            ("{ target *-*-linux* }", True),
            ("{ target hppa*-*-hpux* }", False),
            ("{ target lp64 }", True),
            ("{ target int128 }", True),
            ("{ target ia32 }", False),
            ("{ target { ! ia32 } }", True),
            ("{ target { ! x86_64-*-* } }", False),
            ("{ target { lp64 && int128 } }", True),
            ("{ target { ia32 || lp64 } }", True),
            ("{ target { { i?86-*-* x86_64-*-* } && lp64 } }", True),
            ("{ target { { i?86-*-* x86_64-*-* } && ia32 } }", False),
        ]:
            self.assertEqual(evaluate_selector(selector), expected, selector)

    def test_anything_else_is_left_undecided(self):
        for selector in ["{ target sse2_runtime }", "{ target { ! strndup } }", "{ xfail *-*-* }",
                         "{ target { lp64 && avx_runtime } }", "{ target { ia32 || avx_runtime } }",
                         "{ target { lp64 && } }", "{ target }", ""]:
            self.assertIsNone(evaluate_selector(selector), selector)
        # A false or a true operand still decides.
        self.assertFalse(evaluate_selector("{ target { ia32 && sse2_runtime } }"))
        self.assertTrue(evaluate_selector("{ target { lp64 || sse2_runtime } }"))


class OptionTests(unittest.TestCase):
    SOURCE = '''/* { dg-options "-w" }
       { dg-options "-std=gnu89" { target { i?86-*-* x86_64-*-* } } }
       { dg-additional-options "-DHPUX" { target hppa*-*-hpux* } }
       { dg-additional-options "-DSSE" { target sse2_runtime } }
       { dg-additional-options "-include ${srcdir}/gcc.dg/x.h" } */'''

    def test_selectors_stay_deferred_without_the_flag(self):
        options = dg_options(self.SOURCE, Path("/suite"), False)
        self.assertEqual(options, torture.source_options(self.SOURCE))
        self.assertEqual(options["applied_options"], ["-w", "-include", "${srcdir}/gcc.dg/x.h"])

    def test_selectors_are_evaluated_with_the_flag(self):
        options = dg_options(self.SOURCE, Path("/suite"), True)
        self.assertEqual(options["applied_options"], ["-std=gnu89", "-include", "/suite/gcc.dg/x.h"])
        reasons = [item.get("deferred_reason") for item in options["option_directives"]]
        self.assertEqual(reasons, [None, None, "target selector false for the target",
                                   "target selector not evaluated", None])

    def test_additional_sources_and_shouldfail_are_read_in_every_spelling(self):
        source = '''/* { dg-additional-sources "a.c b.c" }
           { dg-additional-sources c.c }
           { dg-additional-sources {d.c} { target hppa*-*-* } }
           { dg-shouldfail }
           { dg-shouldfail "trapv" { target sse2_runtime } } */'''
        records = directive_records(source, True)
        self.assertEqual([(item["directive"], item["text"], item.get("deferred_reason")) for item in records], [
            ("additional-sources", "a.c b.c", None),
            ("additional-sources", "c.c", None),
            ("additional-sources", "d.c", "target selector false for the target"),
            ("shouldfail", "", None),
            ("shouldfail", "trapv", "target selector not evaluated"),
        ])
        self.assertEqual(directive_records(source, False)[2]["deferred_reason"], "target selector not evaluated")


class SurveyTests(unittest.TestCase):
    def survey(self, source, extra=None, outcome=result(), **flags):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "test.c"
            path.write_text(source, encoding="utf-8")
            for name in extra or ():
                (root / name).write_text("int x;", encoding="utf-8")

            def run(command, *rest):
                if "-o" in command:
                    Path(command[command.index("-o") + 1]).write_bytes(b"")
                    return result()
                return outcome

            with patch("run_gcc_torture_execute.ARMS", {"A0": ["--llvm-opt=O0"]}), \
                    patch("run_gcc_torture_execute.invoke", side_effect=run):
                row = survey_test(path, root, args(root, **flags), {})
            return row, root

    def test_without_flags_the_command_is_the_torture_runners(self):
        source = '/* { dg-additional-sources "aux.c" } { dg-shouldfail } { dg-options "-w" } */'
        row, root = self.survey(source, ["aux.c"], outcome=result(exit_code=1))
        command = row["arms"]["A0"]["command"]
        self.assertEqual(command, ["bcc", str(root / "test.c"), "--target=x86_64-unknown-linux-gnu",
                                   "--compiler-identity=gcc", "-w", "--llvm-opt=O0", "-o",
                                   str(root / "output/work/test.c/A0/test.exe")])
        self.assertEqual(row["arms"]["A0"]["status"], "wrong-result")
        self.assertEqual(row["unapplied"], ["dg-additional-sources 'aux.c': not enabled",
                                            "dg-shouldfail '': not enabled"])

    def test_additional_sources_follow_the_test(self):
        row, root = self.survey('/* { dg-additional-sources "aux.c more.c" } */', ["aux.c", "more.c"],
                                additional_sources=True)
        self.assertEqual(row["arms"]["A0"]["command"][1:4],
                         [str(root / "test.c"), str(root / "aux.c"), str(root / "more.c")])
        self.assertEqual(row["unapplied"], [])

    def test_shouldfail_inverts_the_program_result(self):
        row, _ = self.survey("/* { dg-shouldfail } */", outcome=result(exit_code=-6), shouldfail=True)
        self.assertEqual(row["arms"]["A0"]["status"], "pass")
        row, _ = self.survey("/* { dg-shouldfail } */", outcome=result(exit_code=0), shouldfail=True)
        self.assertEqual(row["arms"]["A0"]["status"], "wrong-result")
        row, _ = self.survey("/* { dg-shouldfail } */", outcome=result(timeout=True, exit_code=None),
                             shouldfail=True)
        self.assertEqual(row["arms"]["A0"]["status"], "timeout")

    def test_shouldfail_never_counts_a_module_that_does_not_load(self):
        # Node could not compile the module bcc wrote: a compiler defect, not
        # the program failure dg-shouldfail asks for.
        outcome = result("cannot instantiate: WebAssembly.instantiate(): Compiling function #7 failed\n",
                         exit_code=1)
        row, _ = self.survey("/* { dg-shouldfail } */", outcome=outcome, shouldfail=True)
        self.assertEqual(row["arms"]["A0"]["status"], "compiler-crash")
        self.assertIn("does not load", row["arms"]["A0"]["detail"])

    def test_webassembly_arms_need_node_before_the_survey_starts(self):
        import run_gcc_dg_execute as survey
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "output"
            argv = ["survey", "--source", directory, "--bcc", sys.executable, "--output", str(output),
                    "--output-anywhere", "--arms", "W0"]
            arms = dict(torture.ARMS)
            try:
                with patch.object(sys, "argv", argv), patch("shutil.which", return_value=None), \
                        patch("sys.stderr"), self.assertRaises(SystemExit) as stopped:
                    survey.main()
            finally:
                torture.ARMS = arms
            self.assertEqual(stopped.exception.code, 2)
            self.assertFalse(output.exists())

    def test_expected_failure_keeps_compiler_and_interpreter_failures(self):
        for status in ("frontend-error", "interpreter-trap", "timeout", "compiler-crash"):
            self.assertEqual(expected_failure({"status": status}), {})


if __name__ == "__main__":
    unittest.main()
