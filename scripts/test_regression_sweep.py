"""Tests for the regression sweep's runner and comparisons.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_regression_sweep.py"`.
"""

import argparse
import json
import tempfile
import unittest
from pathlib import Path

import regression_sweep as sweep


def survey_args(**overrides):
    values = {
        "survey": "torture", "bcc": "bcc", "corpus": "gcc", "output": "out",
        "identity": "clang", "arms": None, "implemented_options": False,
        "recursive": False, "all_flags": False, "match": [], "target": "x86_64-unknown-linux-gnu",
        "scripts": "scripts", "jobs": 3, "timeout": 60, "memory_max": None,
    }
    values.update(overrides)
    return argparse.Namespace(**values)


def record(name, **arms):
    return {"file": name, "arms": {arm: {"status": status, "detail": detail}
                                   for arm, (status, detail) in arms.items()}}


class SurveyCommandTests(unittest.TestCase):
    def test_the_clang_identity_adds_no_option(self):
        command = sweep.survey_command(survey_args())
        self.assertTrue(command[1].endswith("run_gcc_torture_execute.py"))
        self.assertFalse(any("--compiler-identity" in part for part in command))

    def test_identity_arms_and_options_reach_the_runner(self):
        command = sweep.survey_command(survey_args(
            survey="dg", identity="gcc", arms="A0,B0", implemented_options=True,
            all_flags=True, match=["pr1.c"]))
        self.assertTrue(command[1].endswith("run_gcc_dg_execute.py"))
        self.assertIn("--bcc-option=--compiler-identity=gcc", command)
        self.assertEqual(command[command.index("--arms") + 1], "A0,B0")
        for option in ("--implemented-options", "--additional-sources",
                       "--target-selectors", "--shouldfail"):
            self.assertIn(option, command)
        self.assertEqual(command[command.index("--match") + 1], "pr1.c")

    def test_a_memory_cap_runs_in_a_scope(self):
        command = sweep.survey_command(survey_args(memory_max="6G"))
        self.assertEqual(command[:3], ["systemd-run", "--user", "--scope"])
        self.assertIn("MemoryMax=6G", command)
        self.assertTrue(command[command.index("--") + 2].endswith("run_gcc_torture_execute.py"))

    def test_a_flag_of_the_other_survey_is_refused(self):
        with self.assertRaises(SystemExit):
            sweep.survey_command(survey_args(survey="dg", recursive=True))
        with self.assertRaises(SystemExit):
            sweep.survey_command(survey_args(all_flags=True))


class CompareTests(unittest.TestCase):
    def write(self, directory, records):
        path = Path(directory) / "results.jsonl"
        path.write_text("".join(json.dumps(r) + "\n" for r in records), encoding="utf-8")
        return directory

    def test_results_load_by_file_from_a_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            self.write(directory, [record("a.c", A0=("pass", None))])
            self.assertEqual(list(sweep.load_results(directory)), ["a.c"])

    def test_summary_counts_passes_per_arm_and_on_every_arm(self):
        results = {
            "a.c": record("a.c", A0=("pass", None), B0=("pass", None)),
            "b.c": record("b.c", A0=("pass", None), B0=("fail", "wrong")),
        }
        summary = sweep.summarize(results, ["A0", "B0"])
        self.assertEqual(summary, {"tests": 2, "per_arm": {"A0": 2, "B0": 1}, "all_arms": 1})

    def test_differences_separate_verdicts_from_messages(self):
        base = {
            "a.c": record("a.c", A0=("pass", None)),
            "b.c": record("b.c", A0=("refused", "/tmp/x/b.c: no")),
            "c.c": record("c.c", A0=("refused", "/tmp/x/c.c: one")),
            "d.c": record("d.c", A0=("pass", None)),
        }
        new = {
            "a.c": record("a.c", A0=("fail", "/tmp/y/a.c: wrong")),
            "b.c": record("b.c", A0=("refused", "/tmp/y/b.c: no")),
            "c.c": record("c.c", A0=("refused", "/tmp/y/c.c: two")),
            "e.c": record("e.c", A0=("pass", None)),
        }
        verdicts, messages = sweep.differences(base, new, ["A0"])
        self.assertEqual([v[:4] for v in verdicts], [
            ("a.c", "A0", "pass", "fail"),
            ("d.c", None, "only in base", None),
            ("e.c", None, "only in new", None),
        ])
        self.assertEqual(verdicts[0][4], "/a.c: wrong")
        self.assertEqual(messages, [("c.c", "A0", "/c.c: one", "/c.c: two")])


class DiagnosticsCompareTests(unittest.TestCase):
    def unit(self, source, bcc, bcc_status=0, reference=None):
        return {"corpus": "realworld-plain", "identity": "clang", "cwd": "/x/zlib",
                "source": source, "bcc": bcc, "bcc_status": bcc_status,
                "reference": bcc if reference is None else reference,
                "reference_status": 0}

    def test_units_load_by_corpus_identity_directory_and_source(self):
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "zlib.jsonl").write_text(
                json.dumps(self.unit("a.c", [])) + "\n", encoding="utf-8")
            self.assertEqual(list(sweep.load_units(directory)),
                             [("realworld-plain", "clang", "zlib", "a.c")])

    def test_matches_and_changes_are_counted(self):
        key = lambda source: ("realworld-plain", "clang", "zlib", source)
        base = {key("a.c"): self.unit("a.c", []), key("b.c"): self.unit("b.c", ["w"], 0, [])}
        new = {key("a.c"): self.unit("a.c", ["w"], 0, []), key("b.c"): self.unit("b.c", [])}
        counts, changed = sweep.compare_units(base, new)
        self.assertEqual(counts[("realworld-plain", "clang", "units")], 2)
        self.assertEqual(counts[("realworld-plain", "clang", "match base")], 1)
        self.assertEqual(counts[("realworld-plain", "clang", "match new")], 1)
        self.assertEqual([change[0][3] for change in changed], ["a.c", "b.c"])

    def test_a_failure_status_alone_is_a_mismatch(self):
        self.assertFalse(sweep.unit_matches(self.unit("a.c", [], bcc_status=1)))


class ImmediateTests(unittest.TestCase):
    def test_the_corpus_is_three_intrinsics_in_twelve_contexts(self):
        programs = sweep.immediate_programs()
        self.assertEqual(len(programs), 36)
        self.assertEqual(
            programs["shuffle_deadcode.c"],
            "#include <immintrin.h>\nint f(__m512i a, __m512i i, int k) { int n = 0; "
            "if (0) { n = (_mm512_shuffle_epi32(a, 300))[0]; } return n; }\n")

    def test_only_differing_verdicts_are_disagreements(self):
        self.assertEqual(sweep.verdict(0), "accept")
        self.assertEqual(sweep.verdict(1), "reject")
        records = [
            {"program": "a.c", "reference": "accept", "bcc": "accept"},
            {"program": "b.c", "reference": "accept", "bcc": "reject"},
        ]
        self.assertEqual([r["program"] for r in sweep.disagreements(records)], ["b.c"])


class BuildAndCiTests(unittest.TestCase):
    def test_a_build_summary_lists_failed_and_summarized_steps(self):
        build = {"status": "fail", "steps": [
            {"name": "configure", "status": "pass"},
            {"name": "test", "status": "pass", "summary": "100/100"},
            {"name": "build", "status": "fail"},
        ]}
        self.assertEqual(sweep.build_summary(build),
                         [("test", "pass", "100/100"), ("build", "fail", None)])

    def test_the_test_step_is_read_from_the_job(self):
        job = {"steps": [
            {"name": "Checkout", "startedAt": "2026-12-24T00:00:00Z",
             "completedAt": "2026-12-24T00:01:00Z"},
            {"name": "Run cargo test --all-targets --locked", "startedAt": "2026-12-24T00:01:00Z",
             "completedAt": "2026-12-24T00:16:30Z"},
        ]}
        self.assertEqual(sweep.minutes(*sweep.test_step(job)), 15.5)
        self.assertIsNone(sweep.test_step({"steps": []}))

    def test_build_end_and_test_results_are_read_from_a_log(self):
        log = ("Tests\tRun cargo test\t2026-12-24T00:08:30.5Z \x1b[1m\x1b[92m    Finished\x1b[0m `test` profile "
               "[unoptimized] target(s) in 7m 29s\n"
               "Tests\tRun cargo test\t2026-12-24T00:10:00.1Z test result: ok. 3502 passed; "
               "0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 412.50s\n"
               "Tests\tRun cargo test\t2026-12-24T00:11:00.1Z running 12 tests\n")
        start = sweep.instant("2026-12-24T00:01:00Z")
        self.assertEqual(sweep.minutes(start, sweep.build_finished(log)), 7.5)
        self.assertEqual(sweep.test_results(log), [(3502, 412.5)])
        self.assertIsNone(sweep.build_finished("no build here\n"))


if __name__ == "__main__":
    unittest.main()
