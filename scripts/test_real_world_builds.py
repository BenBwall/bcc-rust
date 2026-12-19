"""Tests for the real-world build driver: manifest, wrapper, parsers, cleanup.

Run from the repository root with
`python -m unittest discover -s scripts -p "test_real_world_builds.py"`.
The end-to-end tests need a POSIX shell and `make`, and skip without them.
"""

import hashlib
import io
import json
import os
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import time
import unittest
from pathlib import Path

import real_world_builds as rwb


def make_archive(path, top, files):
    """Write a .tar.gz holding `top/<name>` for each (name, text, mode)."""
    with tarfile.open(path, "w:gz") as tar:
        for name, text, mode in files:
            data = text.encode()
            info = tarfile.TarInfo(f"{top}/{name}")
            info.size = len(data)
            info.mode = mode
            tar.addfile(info, io.BytesIO(data))
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class ManifestTests(unittest.TestCase):
    def test_tracked_manifest_loads_and_pins_every_archive(self):
        manifest = rwb.load_manifest()
        self.assertGreaterEqual(len(manifest), 12)
        for name, project in manifest.items():
            self.assertTrue(project["archives"], name)
            for archive in project["archives"]:
                self.assertRegex(archive["sha256"], r"^[0-9a-f]{64}$")
                self.assertTrue(archive["url"].startswith("https://"), name)

    def test_manifest_data_files_exist(self):
        for project in rwb.load_manifest().values():
            for step in project["steps"]:
                if "stdin" in step:
                    path = Path(step["stdin"].replace("{data}", str(rwb.DATA)))
                    self.assertTrue(path.is_file(), path)

    def test_bad_manifests_are_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "m.json"
            base = {"version": "1", "top": "x", "steps": [],
                    "archives": [{"file": "x.tar.gz", "sha256": "0" * 64, "url": "https://x"}]}
            for change in ({"archives": [{"file": "../x", "sha256": "0" * 64, "url": ""}]},
                           {"archives": [{"file": "x", "sha256": "abc", "url": ""}]},
                           {"steps": [{"name": "s", "kind": "deploy", "argv": []}]}):
                path.write_text(json.dumps({"p": {**base, **change}}))
                with self.assertRaises(ValueError):
                    rwb.load_manifest(path)


class ParserTests(unittest.TestCase):
    def test_automake_summaries_are_summed_skips_apart_and_xpass_fails(self):
        text = ("# TOTAL: 3\n# PASS:  2\n# SKIP:  1\n# XFAIL: 0\n# FAIL:  0\n# XPASS: 0\n# ERROR: 0\n"
                "# TOTAL: 2\n# PASS:  0\n# SKIP:  0\n# XFAIL: 1\n# FAIL:  0\n# XPASS: 1\n# ERROR: 0\n")
        counts = rwb.count_tests("automake", text, Path("."))
        self.assertEqual(counts, {"total": 4, "pass": 2, "skip": 1, "xfail": 1, "fail": 1, "error": 0})

    def test_a_missing_summary_is_none_not_zero_tests(self):
        self.assertIsNone(rwb.count_tests("automake", "make: Nothing to be done\n", Path(".")))
        self.assertIsNone(rwb.count_tests("ctest", "no summary", Path(".")))

    def test_ctest_summary(self):
        counts = rwb.count_tests("ctest", "95% tests passed, 1 tests failed out of 20\n", Path("."))
        self.assertEqual(counts, {"total": 20, "pass": 19, "fail": 1, "skip": 0})

    def test_ctest_skips_are_not_passes(self):
        # CTest counts a test skipped by SKIP_RETURN_CODE among those passed.
        text = ("1/2 Test #1: pass ....   Passed    0.00 sec\n"
                "2/2 Test #2: skip ....***Skipped   0.00 sec\n\n"
                "100% tests passed, 0 tests failed out of 2\n\n"
                "The following tests did not run:\n\t  2 - skip (Skipped)\n")
        self.assertEqual(rwb.count_tests("ctest", text),
                         {"total": 1, "pass": 1, "fail": 0, "skip": 1})

    def test_a_regex_step_that_matched_nothing_is_unreported(self):
        self.assertIsNone(rwb.count_tests({"kind": "regex", "pass": "^ok"}, "nothing\n"))
        self.assertEqual(rwb.count_tests({"kind": "regex", "pass": "^ok", "expect": 2}, "x\n"),
                         {"total": 0, "pass": 0, "fail": 0, "not_run": 2})

    def test_only_a_shells_signal_report_is_a_crash(self):
        for text, crashes in (("Killed test scenarios are disabled\n", 0),
                              ("Aborted reading the input: retrying\n", 0),
                              ("Segmentation fault (core dumped)\n", 1),
                              ("Killed\n", 1),
                              ("/bin/sh: line 1: 4242 Aborted (core dumped) ./t\n", 1),
                              ("bash: line 3: 77 Killed                  ./t --long\n", 1)):
            self.assertEqual(rwb.count_crashes(text), crashes, text)

    def test_an_independent_outer_failure_after_a_sub_make_counts(self):
        # The recipe that ran an ignored failing sub-make is not repeated
        # by the next, independent failure one level up (review probe).
        text = ("make[1]: *** [Inner:2: check] Error 1\n"
                "make: [Makefile:3: inner] Error 2 (ignored)\n"
                "make: *** [Makefile:5: outer] Error 1\n")
        self.assertEqual(rwb.make_failures(text), ["check", "outer"])

    def test_a_known_harness_failure_is_reported_as_known(self):
        step = {"name": "check", "kind": "test", "summary": "automake",
                "harness_failures": r"(\S+):err\b", "known_failures": ["./198.sysval"]}
        text = ("# TOTAL: 3\n# PASS:  2\n# SKIP:  1\n# XFAIL: 0\n# FAIL:  0\n# XPASS: 0\n"
                "# ERROR: 0\nFailed checks were:\n  ./198.sysval:err\n")
        outcome = {"name": "check", "kind": "test", "exit": 2}
        rwb.recount_step(outcome, step, text)
        self.assertEqual(outcome["status"], "known-fail")
        self.assertEqual(outcome["tests"]["known_fail"], 1)
        self.assertEqual(rwb.aggregate_status([outcome]), "known-fail")
        outcome = {"name": "check", "kind": "test", "exit": 2}
        rwb.recount_step(outcome, step, text.replace("198.sysval", "199.other"))
        self.assertEqual(outcome["status"], "fail")
        self.assertEqual(outcome["tests"]["fail"], 1)

    def test_regex_summary_reports_tests_not_run(self):
        summary = {"kind": "regex", "pass": r"^ok", "fail": r"^bad", "expect": 3}
        self.assertEqual(rwb.count_tests(summary, "ok\nok\nbad\n", Path(".")),
                         {"total": 3, "pass": 2, "fail": 1})
        self.assertEqual(rwb.count_tests(summary, "ok\n", Path("."))["not_run"], 2)

    def test_a_nested_make_failure_and_a_crash_count_once(self):
        # tcc's `make -k test` when the reference program crashes: the
        # recipe fails once, and two enclosing makes report it again.
        text = ("Segmentation fault (core dumped)\n"
                "make[2]: *** [Makefile:114: test.ref] Error 139\n"
                "------------ abitest-cc ------------\n"
                "make[2]: *** [Makefile:200: other] Error 1\n"
                "make[1]: *** [Makefile:84: all] Error 2\n"
                "make: *** [Makefile:462: test] Error 2\n")
        self.assertEqual(rwb.make_failures(text), ["test.ref", "other"])
        self.assertEqual(rwb.count_crashes(text), 1)
        self.assertEqual(rwb.count_crashes("/bin/sh: line 1: 123 Aborted (core dumped) ./t\n"), 1)
        summary = {"kind": "regex", "pass": r"^-+ \S+ -+$", "started": True,
                   "make_failures": True, "expect": 4}
        self.assertEqual(rwb.count_tests(summary, text, Path(".")),
                         {"total": 2, "pass": 0, "fail": 2, "not_run": 2})

    def test_config_header_defines_and_undefs(self):
        text = ("#define HAVE_A 1\n/* #undef HAVE_B */\n#  define EMPTY\n"
                "#define STR \"x y\"  \n")
        self.assertEqual(rwb.parse_config_header(text),
                         {"HAVE_A": "1", "HAVE_B": None, "EMPTY": "", "STR": "\"x y\""})

    def test_confdefs_of_a_configure_log(self):
        text = ("configure:1: checking\n#define NOT_THIS 1\n## ----------- ##\n"
                "## confdefs.h. ##\n## ----------- ##\n\n/* confdefs.h */\n"
                "#define PACKAGE_NAME \"p\"\n#define HAVE_AVX512FINTRIN_H 1\n\n"
                "configure: exit 0\n")
        self.assertEqual(rwb.parse_confdefs(text),
                         {"PACKAGE_NAME": '"p"', "HAVE_AVX512FINTRIN_H": "1"})
        self.assertEqual(rwb.parse_confdefs("no section\n#define X 1\n"), {})

    def test_make_settings_of_a_hand_written_configure(self):
        text = ("# generated\nCFLAGS_AUTO = -O2 -pipe\nARCH = x86_64\nCFLAGS_AUTO += -fPIC\n"
                "prefix ?= /usr/local\nCC:=cc\n\tnot = a setting\n")
        self.assertEqual(rwb.parse_make_settings(text),
                         {"CFLAGS_AUTO": "-O2 -pipe -fPIC", "ARCH": "x86_64",
                          "prefix": "/usr/local", "CC": "cc"})

    def test_config_cache_and_cmake_cache(self):
        log = "ac_cv_header_x_h=yes\nac_cv_c_bigendian=no\nother=1\ngl_cv_func_f='no'\n"
        self.assertEqual(rwb.parse_config_cache(log),
                         {"ac_cv_header_x_h": "yes", "ac_cv_c_bigendian": "no", "gl_cv_func_f": "no"})
        cache = ("HAVE_X:INTERNAL=1\nFLAG_SUPPORTED_Wall:INTERNAL=1\n"
                 "CMAKE_C_COMPILER:FILEPATH=/usr/bin/cc\nX_PATH:INTERNAL=/a/b\n"
                 "CMAKE_HAVE_LIBC_PTHREAD:INTERNAL=1\n")
        self.assertEqual(rwb.parse_cmake_cache(cache),
                         {"HAVE_X": "1", "FLAG_SUPPORTED_Wall": "1"})


class CompileLogTests(unittest.TestCase):
    def record(self, argv, cwd="/o/work/p-bcc/src", cpu=1.0, rss=1000, exit=0):
        return {"argv": argv, "cwd": cwd, "cpu": cpu, "maxrss_kb": rss, "exit": exit}

    def test_only_project_translation_units_are_keyed(self):
        key = rwb.translation_unit_key
        self.assertIsNone(key(self.record(["conftest.c", "-o", "conftest"])))
        self.assertIsNone(key(self.record(["-c", "conftest.c"])))
        self.assertIsNone(key(self.record(["-c", "a.c"], cwd="/o/CMakeFiles/CMakeScratch/x")))
        self.assertIsNone(key(self.record(["-o", "app", "a.o", "b.o"])))
        self.assertEqual(key(self.record(["-O2", "-c", "-o", "a.o", "a.c"])),
                         "/o/work/p-bcc/src|a.c|a.o")

    def test_keys_of_two_arms_match_and_ratios_find_outliers(self):
        def arm(label, cpus):
            records = [self.record(["-c", f"/o/work/{label}/src/u{i}.c", "-o", f"u{i}.o"],
                                   cwd=f"/o/work/{label}/src", cpu=cpu)
                       for i, cpu in enumerate(cpus)]
            return {"label": label, "status": "pass", "steps": [],
                    "compiles": rwb.summarize_compiles(records)}
        reference = arm("p-clang", [1.0] * 5)
        candidate = arm("p-bcc", [2.0, 2.0, 2.0, 2.0, 100.0])
        report = rwb.compare_results(reference, candidate)
        self.assertEqual(report["units_compared"], 5)
        self.assertEqual(report["cpu_ratio_median"], 2.0)
        self.assertEqual(list(report["cpu_ratio_outliers"].values()), [100.0])

    @unittest.skipUnless(os.name == "posix" and hasattr(os, "wait4"),
                         "the wrapper is a POSIX script that uses os.wait4")
    def test_wrapper_logs_and_keeps_the_exit_status(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fake = root / "fake-cc"
            fake.write_text(f"#!{sys.executable}\nimport sys\nprint(sys.argv[1:])\n"
                            "sys.exit(3 if '--fail' in sys.argv else 0)\n")
            fake.chmod(0o755)
            log = root / "compiles.jsonl"
            wrapper = rwb.write_wrapper(root / "bin", fake, ["--gcc-mode"], log)
            done = subprocess.run([wrapper, "-c", "x.c"], capture_output=True, text=True, check=False)
            self.assertEqual(done.returncode, 0)
            self.assertIn("'--gcc-mode', '-c', 'x.c'", done.stdout)
            self.assertEqual(subprocess.run([wrapper, "--fail"], capture_output=True,
                                            check=False).returncode, 3)
            records = rwb.read_compile_log(log)
            self.assertEqual([r["argv"] for r in records], [["-c", "x.c"], ["--fail"]])
            self.assertEqual([r["exit"] for r in records], [0, 3])


class ComparisonTests(unittest.TestCase):
    def test_wrapper_paths_compare_equal_but_another_tool_does_not(self):
        reference = {"label": "p-clang", "status": "pass", "steps": [],
                     "configure": {"config.h:HAVE_X": "1",
                                   "cache:ac_cv_prog_CC": "/o/bin/p-clang/cc",
                                   "cache:ac_cv_prog_CPP": "/o/bin/p-clang/cc -E",
                                   "cache:ac_cv_objext": "o",
                                   "cache:lt_cv_objdir": "/o/work/p-clang/p-1/.libs"}}
        candidate = {"label": "p-bcc-clang", "status": "pass", "steps": [],
                     "configure": {"config.h:HAVE_X": None,
                                   "cache:ac_cv_prog_CC": "/x/bin/p-bcc-clang/cc",
                                   "cache:ac_cv_prog_CPP": "/lib/cpp",
                                   "cache:ac_cv_objext": "o",
                                   "cache:lt_cv_objdir": "/x/work/p-bcc-clang/p-1/.libs"}}
        report = rwb.compare_results(reference, candidate)
        self.assertEqual(report["configure_differences"],
                         [("cache:ac_cv_prog_CPP", "$CC -E", "/lib/cpp"),
                          ("config.h:HAVE_X", "1", None)])
        self.assertIn("config.h:HAVE_X", rwb.render_comparison(report))

    def test_outputs_are_compared_by_hash(self):
        step = {"name": "smoke", "status": "pass", "output_sha256": "aa"}
        report = rwb.compare_results({"label": "a", "status": "pass", "steps": [step]},
                                     {"label": "b", "status": "pass",
                                      "steps": [{**step, "output_sha256": "bb"}]})
        self.assertIs(report["tests"][0]["output_matches"], False)
        self.assertIn("DIFFERS", rwb.render_comparison(report))

    def test_a_captured_dispatch_path_is_kept_and_compared(self):
        text = "Using AVX2\nmore\nUsing AVX2\nUsing SSE2 fallback\n"
        outcome = {"exit": 0, "status": "pass"}
        rwb.recount_step(outcome, {"capture": r"^Using (\S+)"}, text)
        self.assertEqual(outcome["captured"], ["AVX2", "SSE2"])
        step = {"name": "dispatch", "kind": "test", "status": "pass", "captured": ["AVX2"]}
        report = rwb.compare_results({"label": "a", "status": "pass", "steps": [step]},
                                     {"label": "b", "status": "pass",
                                      "steps": [{**step, "captured": ["SSE2"]}]})
        self.assertEqual(report["tests"][0]["captured"], (["AVX2"], ["SSE2"]))
        self.assertIn("[SSE2; reference: AVX2]", rwb.render_comparison(report))
        same = rwb.compare_results({"label": "a", "status": "pass", "steps": [step]},
                                   {"label": "b", "status": "pass", "steps": [step]})
        self.assertIn("[AVX2]", rwb.render_comparison(same))


class SandboxTests(unittest.TestCase):
    def test_a_loopback_step_runs_as_the_user_with_lo_up(self):
        command = rwb.sandbox(["sh", "-c", "id -u; cat /sys/class/net/lo/operstate"],
                              60, "1G", "unit", False, loopback=True)
        # The part after the scope and the deadline, which needs no systemd.
        inner = command[command.index("unshare"):]
        if shutil.which("unshare") is None or shutil.which("ip") is None:
            self.skipTest("needs unshare and ip")
        probe = subprocess.run(["unshare", "--user", "--map-root-user", "--net", "true"],
                               capture_output=True, check=False)
        if probe.returncode != 0:
            self.skipTest("unprivileged user namespaces are unavailable")
        output = subprocess.run(inner, capture_output=True, text=True, check=True).stdout
        self.assertEqual(output.split(), [str(os.getuid()), "unknown"])
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "sub").mkdir()
            command = rwb.sandbox(["sh", "-c", "pwd; ls; id -u"], 60, "1G", "unit", False,
                                  short=(directory, f"{rwb.SHORT_ROOT}/sub"))
            (Path(directory) / "sub" / "marker").write_text("")
            output = subprocess.run(command[command.index("unshare"):], capture_output=True,
                                    text=True, check=True).stdout
            self.assertEqual(output.split(), [f"{rwb.SHORT_ROOT}/sub", "marker",
                                              str(os.getuid())])
        plain = rwb.sandbox(["true"], 60, "1G", "unit", False)
        self.assertEqual(plain[plain.index("unshare"):],
                         ["unshare", "--user", "--map-current-user", "--net", "--", "true"])


class ReportTests(unittest.TestCase):
    def test_each_arm_is_reported_against_its_identity_reference(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            def write(label, arm, personality, tests, configure):
                (output / f"{label}.json").write_text(json.dumps({
                    "project": "p", "arm": arm, "personality": personality, "label": label,
                    "status": "pass", "configure": configure,
                    "steps": [{"name": "check", "kind": "test", "status": "pass", "tests": tests}],
                    "compiles": {"units": {}}}))
            write("p-clang", "clang", None, {"total": 3, "pass": 2, "skip": 1}, {"h:A": "1"})
            write("p-gcc", "gcc", None, {"total": 3, "pass": 3}, {"h:A": "2"})
            write("p-bcc-clang", "bcc", "clang", {"total": 3, "pass": 1, "fail": 1, "skip": 1},
                  {"h:A": "1"})
            write("p-bcc-gcc", "bcc", "gcc", {"total": 3, "pass": 3}, {"h:A": "1"})
            table = rwb.render_report(output).splitlines()
            self.assertIn("| p | bcc (clang) | pass | 0 | check: 2/3 (1 skip) → 1/3 (1 skip, 1 fail) |  |",
                          table)
            self.assertIn("| p | bcc (gcc) | pass | 1 | check: 3/3 → 3/3 |  |", table)
            self.assertIn("| p | clang | pass | | check: 2/3 (1 skip) | |", table)


class ResultTests(unittest.TestCase):
    def test_kept_logs_are_recounted_with_the_current_parsers(self):
        # A result an older driver wrote: a step without an Automake summary
        # counted as 0 of 0 and passed, and a crash counted twice.
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            logs = output / "logs" / "p-bcc"
            logs.mkdir(parents=True)
            (logs / "check.log").write_text("make: Nothing to be done for 'check'.\n")
            (logs / "test.log").write_text(
                "ok\nSegmentation fault (core dumped)\n"
                "make[1]: *** [Makefile:1: t] Error 139\nmake: *** [Makefile:2: test] Error 2\n")
            old = {"project": "p", "arm": "bcc", "label": "p-bcc", "status": "pass", "steps": [
                {"name": "check", "kind": "test", "exit": 0, "status": "pass",
                 "tests": {"total": 0, "pass": 0}},
                {"name": "test", "kind": "test", "exit": 2, "status": "pass",
                 "tests": {"total": 3, "pass": 1, "fail": 2}}]}
            (output / "p-bcc.json").write_text(json.dumps(old))
            manifest = {"p": {"steps": [
                {"name": "check", "kind": "test", "summary": "automake"},
                {"name": "test", "kind": "test", "tolerate_exit": True,
                 "summary": {"kind": "regex", "pass": "^ok", "started": True, "make_failures": True}}]}}
            result = rwb.load_result(output / "p-bcc.json", manifest)
            check, test = result["steps"]
            self.assertEqual(check["status"], "unreported")
            self.assertNotIn("tests", check)
            self.assertEqual(test["tests"], {"total": 1, "pass": 0, "fail": 1})
            self.assertEqual(test["crashes"], 1)
            self.assertEqual(result["status"], "test-unreported")


class VolatileAnswerTests(unittest.TestCase):
    def test_a_projects_volatile_answers_are_not_compared(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "p-bcc.json"
            path.write_text(json.dumps({
                "project": "p", "arm": "bcc", "label": "p-bcc", "status": "pass", "steps": [],
                "configure": {"autoconf.h:STAMP": "\"12:00\"", "autoconf.h:HAVE_X": "1"}}))
            manifest = {"p": {"steps": [], "volatile_answers": ["autoconf.h:STAMP"]}}
            result = rwb.load_result(path, manifest)
            self.assertEqual(result["configure"], {"autoconf.h:HAVE_X": "1"})


class AggregateTests(unittest.TestCase):
    def test_a_recounted_result_takes_its_steps_status(self):
        # An older result said test-fail for a step a newer manifest
        # tolerates; its kept log passes (review probe).
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            logs = output / "logs" / "p-bcc"
            logs.mkdir(parents=True)
            (logs / "check.log").write_text(
                "# TOTAL: 1\n# PASS:  1\n# SKIP:  0\n# XFAIL: 0\n# FAIL:  0\n# XPASS: 0\n"
                "# ERROR: 0\n")
            (output / "p-bcc.json").write_text(json.dumps({
                "project": "p", "arm": "bcc", "label": "p-bcc", "status": "test-fail",
                "steps": [{"name": "check", "kind": "test", "exit": 2, "status": "fail"}]}))
            manifest = {"p": {"steps": [{"name": "check", "kind": "test", "summary": "automake",
                                         "tolerate_exit": True}]}}
            self.assertEqual(rwb.load_result(output / "p-bcc.json", manifest)["status"], "pass")

    def test_results_are_written_whole_and_report_skips_a_broken_one(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            rwb.write_result(output / "p-clang.json", {
                "project": "p", "arm": "clang", "label": "p-clang", "status": "pass",
                "steps": []})
            self.assertEqual(sorted(path.name for path in output.iterdir()), ["p-clang.json"])
            (output / "q-clang.json").write_text('{"project": ')
            self.assertIn("| Project |", rwb.render_report(output))


class FileSafetyTests(unittest.TestCase):
    def test_remove_tree_refuses_paths_outside_the_root(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "out"
            (root / "work" / "x").mkdir(parents=True)
            with self.assertRaises(ValueError):
                rwb.remove_tree(Path(directory), root)
            with self.assertRaises(ValueError):
                rwb.remove_tree(root, root)
            read_only = root / "work" / "x" / "ro"
            read_only.mkdir()
            (read_only / "f").write_text("x")
            read_only.chmod(0o500)
            rwb.remove_tree(root / "work" / "x", root)
            self.assertFalse((root / "work" / "x").exists())

    def test_extraction_refuses_members_outside_the_destination(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "evil.tar.gz"
            with tarfile.open(archive, "w:gz") as tar:
                info = tarfile.TarInfo("../escape")
                info.size = 1
                tar.addfile(info, io.BytesIO(b"x"))
            destination = Path(directory) / "dest"
            destination.mkdir()
            with self.assertRaises(tarfile.TarError):
                rwb.extract(archive, destination)
            self.assertFalse((Path(directory) / "escape").exists())

    def test_check_archive_refuses_a_wrong_hash(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "a.tar.gz"
            path.write_bytes(b"data")
            with self.assertRaises(SystemExit):
                rwb.check_archive(Path(directory), {"file": "a.tar.gz", "sha256": "0" * 64,
                                                    "url": "https://x"})

    def test_substitution_leaves_shell_braces(self):
        self.assertEqual(rwb.substitute("{cc} ${HOME} {unknown}", {"cc": "/c"}),
                         "/c ${HOME} {unknown}")


@unittest.skipUnless(os.name == "posix" and shutil.which("make"), "needs make and a POSIX shell")
class EndToEndTests(unittest.TestCase):
    """A tiny project with a Makefile, built with a fake compiler."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        root = Path(self.directory.name)
        self.sources = root / "sources"
        self.sources.mkdir()
        self.output = root / "out"
        makefile = ("all:\n\t$(CC) -c -o a.o a.c\n\t$(CC) -c -o b.o b.c\n"
                    "check:\n\t@echo ok-1; echo ok-2; test \"$$SLEEP\" = \"\" || sleep 60\n"
                    "temporary:\n\t@mktemp\n")
        digest = make_archive(self.sources / "tiny-1.tar.gz", "tiny-1",
                              [("Makefile", makefile, 0o644), ("a.c", "int a;\n", 0o644),
                               ("b.c", "int b;\n", 0o644)])
        self.compiler = root / "fake-cc"
        self.compiler.write_text("#!/bin/sh\n# a compiler that writes its output name\n"
                                 "while [ $# -gt 0 ]; do [ \"$1\" = -o ] && touch \"$2\"; shift; done\n")
        self.compiler.chmod(0o755)
        self.manifest = {"tiny": {
            "version": "1", "top": "tiny-1",
            "archives": [{"file": "tiny-1.tar.gz", "sha256": digest, "url": "https://example.invalid/"}],
            "steps": [{"name": "build", "kind": "build", "argv": ["make", "CC={cc}"]},
                      {"name": "check", "kind": "test", "argv": ["make", "check"], "timeout": 30,
                       "env": {"SLEEP": ""},
                       "summary": {"kind": "regex", "pass": "^ok-", "expect": 2}}]}}

    def tearDown(self):
        self.directory.cleanup()

    def arguments(self, *extra):
        return ["run", "--sources", str(self.sources), "--output", str(self.output),
                "--project", "tiny", "--arm", "bcc", "--cc", str(self.compiler),
                "--no-sandbox", *extra]

    def run_main(self, *extra):
        original = rwb.load_manifest
        rwb.load_manifest = lambda path=None: self.manifest
        try:
            return rwb.main(self.arguments(*extra))
        finally:
            rwb.load_manifest = original

    def test_a_passing_run_writes_its_result_and_removes_the_work_tree(self):
        self.assertEqual(self.run_main(), 0)
        result = json.loads((self.output / "tiny-bcc.json").read_text())
        self.assertEqual(result["status"], "pass")
        self.assertEqual(result["steps"][1]["tests"], {"total": 2, "pass": 2, "fail": 0})
        self.assertEqual(len(result["compiles"]["units"]), 2)
        self.assertFalse((self.output / "work" / "tiny-bcc").exists())
        self.assertFalse((self.output / "bin" / "tiny-bcc").exists())

    def test_steps_keep_their_temporary_files_inside_the_work_tree(self):
        self.manifest["tiny"]["steps"].append(
            {"name": "temporary", "kind": "test", "argv": ["make", "temporary"]})
        outside = Path(self.directory.name) / "outside"
        outside.mkdir()
        saved = {name: os.environ.get(name) for name in ("TMPDIR", "TMP", "TEMP")}
        os.environ.update(TMPDIR=str(outside), TMP=str(outside), TEMP=str(outside))
        try:
            self.assertEqual(self.run_main(), 0)
        finally:
            for name, value in saved.items():
                if value is None:
                    os.environ.pop(name, None)
                else:
                    os.environ[name] = value
        made = (self.output / "logs" / "tiny-bcc" / "temporary.log").read_text().strip()
        self.assertTrue(made.startswith(str((self.output / "work" / "tiny-bcc").resolve())), made)
        self.assertEqual(list(outside.iterdir()), [])
        self.assertFalse((self.output / "work" / "tiny-bcc").exists())

    def test_an_automake_step_without_a_summary_is_unreported(self):
        self.manifest["tiny"]["steps"][1]["summary"] = "automake"
        self.assertEqual(self.run_main(), 1)
        result = json.loads((self.output / "tiny-bcc.json").read_text())
        self.assertEqual(result["steps"][1]["status"], "unreported")
        self.assertNotIn("tests", result["steps"][1])

    def test_an_interruption_as_a_step_starts_stops_its_child(self):
        # SIGTERM right after Popen returns, before the driver registers the
        # child (review probe): the child must not outlive the driver.
        marker = Path(self.directory.name) / "child-completed"
        self.manifest["tiny"]["steps"][1] = {
            "name": "check", "kind": "test", "timeout": 30,
            "argv": ["sh", "-c", f"sleep 2; touch {marker}"]}
        script = (f"import os, signal, subprocess, sys; sys.path.insert(0, {str(Path(rwb.__file__).parent)!r})\n"
                  "import real_world_builds as rwb, json\n"
                  f"rwb.load_manifest = lambda path=None: json.loads({json.dumps(json.dumps(self.manifest))})\n"
                  "real = subprocess.Popen\n"
                  "class Popen(real):\n"
                  "    def __init__(self, argv, *args, **kwargs):\n"
                  "        super().__init__(argv, *args, **kwargs)\n"
                  "        if 'sleep 2' in ' '.join(map(str, argv)):\n"
                  "            os.kill(os.getpid(), signal.SIGTERM)\n"
                  "rwb.subprocess.Popen = Popen\n"
                  f"sys.exit(rwb.main({self.arguments()!r}))\n")
        done = subprocess.run([sys.executable, "-c", script], capture_output=True, check=False)
        self.assertEqual(done.returncode, 128 + signal.SIGTERM, done.stderr)
        time.sleep(3)
        self.assertFalse(marker.exists())
        self.assertFalse((self.output / "work" / "tiny-bcc").exists())
        self.assertFalse((self.output / "bin" / "tiny-bcc").exists())

    def test_an_interruption_during_setup_leaves_nothing(self):
        script = (f"import os, signal, sys; sys.path.insert(0, {str(Path(rwb.__file__).parent)!r})\n"
                  "import real_world_builds as rwb, json\n"
                  f"rwb.load_manifest = lambda path=None: json.loads({json.dumps(json.dumps(self.manifest))})\n"
                  "original = rwb.write_wrapper\n"
                  "def interrupt(*args):\n"
                  "    path = original(*args)\n"
                  "    os.kill(os.getpid(), signal.SIGTERM)\n"
                  "    return path\n"
                  "rwb.write_wrapper = interrupt\n"
                  f"sys.exit(rwb.main({self.arguments()!r}))\n")
        done = subprocess.run([sys.executable, "-c", script], capture_output=True, check=False)
        self.assertEqual(done.returncode, 128 + signal.SIGTERM, done.stderr)
        self.assertFalse((self.output / "work" / "tiny-bcc").exists())
        self.assertFalse((self.output / "bin" / "tiny-bcc").exists())

    def test_keep_leaves_the_work_tree(self):
        self.assertEqual(self.run_main("--keep"), 0)
        self.assertTrue((self.output / "work" / "tiny-bcc" / "tiny-1" / "a.o").exists())

    def test_a_tampered_archive_stops_before_any_work(self):
        (self.sources / "tiny-1.tar.gz").write_bytes(b"tampered")
        with self.assertRaises(SystemExit):
            self.run_main()
        self.assertFalse((self.output / "work").exists())

    def test_a_finished_step_leaves_nothing_running(self):
        # A step that leaves a process behind (as nginx's daemon would).
        marker = self.output / "leftover.pid"
        self.manifest["tiny"]["steps"].append({
            "name": "daemon", "kind": "test", "timeout": 60,
            "argv": ["sh", "-c", f"sleep 300 & echo $! > {marker}"]})
        self.assertEqual(self.run_main(), 0)
        pid = int(marker.read_text())
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                break
            time.sleep(0.05)
        with self.assertRaises(ProcessLookupError):
            os.kill(pid, 0)

    def test_a_missing_compiler_stops_before_any_work(self):
        # An earlier run's logs and results stay; nothing new is made.
        self.assertEqual(self.run_main(), 0)
        logs = self.output / "logs" / "tiny-bcc"
        self.assertTrue(logs.is_dir())
        with self.assertRaises(SystemExit) as stop:
            self.run_main("--cc", str(self.output / "no-such-cc"))
        self.assertIn("no such executable", str(stop.exception.code))
        self.assertTrue(logs.is_dir())
        self.assertTrue((self.output / "tiny-bcc.json").is_file())
        self.assertFalse((self.output / "work" / "tiny-bcc").exists())
        self.assertFalse((self.output / "bin" / "tiny-bcc").exists())

    def test_an_interrupted_run_removes_its_work_tree(self):
        self.manifest["tiny"]["steps"][1]["env"]["SLEEP"] = "1"
        script = (f"import sys; sys.path.insert(0, {str(Path(rwb.__file__).parent)!r})\n"
                  "import real_world_builds as rwb, json\n"
                  f"rwb.load_manifest = lambda path=None: json.loads({json.dumps(json.dumps(self.manifest))})\n"
                  f"sys.exit(rwb.main({self.arguments()!r}))\n")
        child = subprocess.Popen([sys.executable, "-c", script], stdout=subprocess.DEVNULL,
                                 stderr=subprocess.PIPE, start_new_session=True)
        work = self.output / "work" / "tiny-bcc" / "tiny-1"
        deadline = time.monotonic() + 30
        while not (work / "b.o").exists() and time.monotonic() < deadline:
            time.sleep(0.1)
        self.assertTrue((work / "b.o").exists())
        time.sleep(0.5)
        child.send_signal(signal.SIGTERM)
        child.wait(timeout=30)
        self.assertEqual(child.returncode, 128 + signal.SIGTERM)
        self.assertFalse((self.output / "work" / "tiny-bcc").exists())


if __name__ == "__main__":
    unittest.main()
