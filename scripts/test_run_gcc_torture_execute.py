"""Classifier regressions; python -m unittest discover -s scripts -p 'test_run_gcc_torture*.py'."""

import unittest
import os
import signal
import subprocess
from pathlib import Path
import sys
import time
import tempfile
from types import SimpleNamespace
from unittest.mock import patch

import run_gcc_torture_execute
from run_gcc_torture_execute import (classify, disagreement, implemented_options, invoke, summary, source_options,
                                     supported_options, survey_file, target_option, use_implemented_options,
                                     x_file_options, ARMS, LANGUAGE_FLAGS, TARGET)


def result(stderr="", exit_code=0, timeout=False, stdout=""):
    return {"stderr": stderr, "stdout": stdout, "exit": exit_code, "timeout": timeout}


class SourceOptionsTests(unittest.TestCase):
    def test_supported_and_unsupported_options_are_separated(self):
        options = source_options('/* { dg-options "-fgnu89-inline -std=gnu89 -w -ftree-vrp" } */')
        self.assertEqual(options["applied_options"], ["-fgnu89-inline", "-std=gnu89", "-w"])
        self.assertEqual(options["unsupported_options"], ["-ftree-vrp"])

    def test_code_generation_contracts_are_applied(self):
        flags = ["-fwrapv", "-fno-strict-overflow", "-fno-trapping-math", "-fno-common",
                 "-fno-inline", "-fno-builtin", "-fno-builtin-abort", "-fsso-struct=big-endian"]
        self.assertEqual(supported_options(flags), (flags, []))
        self.assertEqual(supported_options(["-fsso-struct=middle"]), ([], ["-fsso-struct=middle"]))
        self.assertEqual(supported_options(["-fno-builtin-", "-finstrument-functions"]),
                         ([], ["-fno-builtin-", "-finstrument-functions"]))

    def test_implemented_floating_and_machine_options_are_applied(self):
        flags = ["-fsignaling-nans", "-fexcess-precision=standard", "-fno-signed-zeros",
                 "-mms-bitfields", "-mno-ms-bitfields", "-fstack-protector",
                 "-fstack-protector-strong", "-fstack-protector-all", "-fno-stack-protector",
                 "-fshort-wchar", "-fno-short-wchar", "-foptimize-sibling-calls",
                 "-fno-optimize-sibling-calls", "-frounding-math", "-fno-rounding-math"]
        self.assertEqual(supported_options(flags), (flags, []))
        self.assertEqual(supported_options(["-fstack-protector-explicit"]),
                         (["-fstack-protector-explicit"], []))
        # bcc's own command line spells these two its own way.
        self.assertEqual(supported_options(["-mgeneral-regs-only", "-muintr", "-mcx16"]),
                         (["--general-regs-only", "--user-interrupts"], ["-mcx16"]))

    def test_implemented_options_are_passed_only_when_asked(self):
        flags = ["-fstrict-flex-arrays=2", "-funsigned-bitfields", "-fsigned-char", "-fno-strict-aliasing",
                 "-fno-asynchronous-unwind-tables", "-fno-unwind-tables", "-fstrict-flex-arrays"]
        self.assertEqual(supported_options(flags), ([], flags))
        with patch.object(run_gcc_torture_execute, "LANGUAGE_FLAGS", set(LANGUAGE_FLAGS)):
            use_implemented_options()
            self.assertEqual(supported_options(flags), (flags, []))
            # Excluded options and values bcc refuses stay unapplied.
            refused = ["-fdiagnostics-color=always", "-fsanitize=undefined", "-fcf-protection",
                       "-fstack-clash-protection", "-fno-pic", "-fstrict-flex-arrays=4",
                       "-fexcess-precision=16", "-ftree-vrp"]
            self.assertEqual(supported_options(refused), ([], refused))
        self.assertEqual(supported_options(flags), ([], flags))

    def test_the_implemented_list_holds_every_f_option_already_passed(self):
        listed = implemented_options()
        self.assertEqual({flag for flag in LANGUAGE_FLAGS if flag.startswith("-f") and not
                          flag.startswith(("-fms-", "-fno-ms-"))} - listed, set())
        self.assertNotIn("-fdiagnostics-color", listed)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "options.list"
            path.write_text("# comment\n-fwrapv  # trailing\n!-fshow-column\n\n", encoding="utf-8")
            self.assertEqual(implemented_options(path), {"-fwrapv"})

    def test_contradicting_options_pass_through_in_source_order(self):
        # bcc takes the last of each pair, as GCC does. Dropping the second, or
        # adding -Wno-error=implicit-int for -fpermissive, turned sources that
        # must fail into passes.
        for flags in (["-fpermissive", "-fno-permissive"], ["-fwrapv", "-fno-wrapv"],
                      ["-fno-strict-overflow", "-fstrict-overflow"], ["-fno-inline", "-finline"],
                      ["-fno-builtin", "-fbuiltin"], ["-fno-common", "-fcommon"],
                      ["-fno-trapping-math", "-ftrapping-math"]):
            self.assertEqual(supported_options(flags), (flags, []))
            self.assertEqual(supported_options(flags[::-1]), (flags[::-1], []))
        options = source_options('/* { dg-options "-fpermissive -fno-permissive -fwrapv -fno-wrapv" } */')
        self.assertEqual(options["applied_options"], ["-fpermissive", "-fno-permissive", "-fwrapv", "-fno-wrapv"])

    def test_no_option_is_added_to_the_ones_a_source_states(self):
        self.assertEqual(supported_options(["-fpermissive"]), (["-fpermissive"], []))

    def test_brace_quoted_options_are_read(self):
        # 930529-1.c spells its directive this way.
        options = source_options('/* { dg-options { "-fwrapv" } } */\nint main(void) { return 0; }')
        self.assertEqual(options["applied_options"], ["-fwrapv"])
        self.assertEqual(options["option_directives"][0]["text"], '"-fwrapv"')
        self.assertNotIn("deferred_reason", options["option_directives"][0])
        options = source_options('''/* { dg-options {-fwrapv -DX="a b"} { target { x86_64-*-* } } }
            { dg-additional-options { -fno-inline -ftree-vrp } }
            { dg-additional-options -w }
            { dg-additional-options { -w */''')
        self.assertEqual(options["applied_options"], ["-fno-inline"])
        self.assertEqual(options["unsupported_options"], ["-ftree-vrp"])
        self.assertEqual([item.get("deferred_reason") for item in options["option_directives"]],
                         ["target selector not evaluated", None])

    def test_additional_options_and_replacement_preserve_order(self):
        options = source_options('''/* { dg-additional-options "-D X=1" }
            { dg-options "-std=c99" }
            { dg-options "-std=gnu17 -fgnu89-inline -fno-gnu89-inline" }
            { dg-additional-options "-U X" } */''')
        self.assertEqual(options["applied_options"],
                         ["-std=gnu17", "-fgnu89-inline", "-fno-gnu89-inline", "-D", "X=1", "-U", "X"])

    def test_selectors_are_deferred_without_replacing_unconditional_flags(self):
        options = source_options('''/* { dg-options "-w" }
            { dg-options "-std=c89" { target { { x86_64-*-* } && ia32 } } }
            { dg-additional-options "-DSIGNAL_SUPPRESS" { target { ! signal } } } */''')
        self.assertEqual(options["applied_options"], ["-w"])
        self.assertEqual(len(options["option_directives"]), 3)
        self.assertEqual(options["option_directives"][1]["deferred_reason"], "target selector not evaluated")

    def test_quoting_joined_operands_and_language_flags(self):
        options = source_options('/* { dg-options "-I\'dir with spaces\' -std c99 -DVALUE=7 -fms-extensions -pedantic" } */')
        self.assertEqual(options["applied_options"],
                         ["-Idir with spaces", "-std", "c99", "-DVALUE=7", "-fms-extensions", "-pedantic"])

    def test_invalid_values_missing_operands_and_arm_flags_are_unsupported(self):
        self.assertEqual(supported_options(["-std=unknown", "-std", "c++17", "-O2", "-c", "-I"]),
                         ([], ["-std=unknown", "-std", "c++17", "-O2", "-c", "-I"]))
        self.assertEqual(source_options('/* { dg-options "-w')["applied_options"], [])

    def test_survey_passes_and_records_flags_per_source(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "test.c"
            source.write_text('/* { dg-options "-fgnu89-inline -fno-dce" } */\nint main(void) { return 0; }',
                              encoding="utf-8")
            args = SimpleNamespace(output=root / "output", bcc=Path("bcc"), timeout=1, target=TARGET,
                                   memory_limit_mb=0, bcc_option=[])
            with patch("run_gcc_torture_execute.ARMS", {"interpret": ["--interpret"]}), \
                    patch("run_gcc_torture_execute.invoke", return_value={**result(), "seconds": 0}) as call:
                row = survey_file(source, root, args, {})
            self.assertEqual(row["applied_options"], ["-fgnu89-inline"])
            self.assertEqual(row["unsupported_options"], ["-fno-dce"])
            command = call.call_args.args[0]
            self.assertIn("-fgnu89-inline", command)
            self.assertNotIn("-fno-dce", command)
            self.assertEqual(row["arms"]["interpret"]["command"], command)

    def test_x_file_flags_are_read_only_from_trivial_top_level_statements(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            cases = {
                # compare-fp-3.x, uabs-1.x, abs-1.x and pr38016.x.
                "lappend": ('lappend additional_flags "-fno-trapping-math"\nreturn 0\n',
                            ["-fno-trapping-math"], [], []),
                "set": ('# comment\nset additional_flags "-fno-builtin-uabs -std=c2y"\nreturn 0\n',
                        ["-fno-builtin-uabs", "-std=c2y"], [], []),
                "bare": ("set additional_flags -fno-builtin-abs\nreturn 0\n", ["-fno-builtin-abs"], [], []),
                "unsupported": ('lappend additional_flags "-fno-ivopts" "-fno-gcse"\nreturn 0\n',
                                [], ["-fno-ivopts", "-fno-gcse"], []),
                # 920810-1.x and fp-cmp-6.x: conditional flags and skips are listed.
                "conditional": ('load_lib target-supports.exp\nif { [check_effective_target_newlib_nano_io] } {\n'
                                '    lappend additional_flags "-Wl,-u,_printf_float"\n}\nreturn 0\n', [], [],
                                ["if { [check_effective_target_newlib_nano_io] } {",
                                 'lappend additional_flags "-Wl,-u,_printf_float"']),
                "skip": ('lappend additional_flags "-std=gnu17"\nif [istarget "avr-*-*"] {\n    return 1\n}\n',
                         ["-std=gnu17"], [], ['if [istarget "avr-*-*"] {']),
            }
            for name, (text, applied, unsupported, unapplied) in cases.items():
                (root / f"{name}.x").write_text(text, encoding="utf-8")
                options = x_file_options(root / f"{name}.c")
                self.assertEqual((options["applied_options"], options["unsupported_options"], options["unapplied"]),
                                 (applied, unsupported, unapplied), name)
            self.assertIsNone(x_file_options(root / "none.c"))

    def test_x_file_flags_follow_the_source_options_only_when_asked(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "test.c"
            source.write_text('/* { dg-options "-w" } */\nint main(void) { return 0; }', encoding="utf-8")
            (root / "test.x").write_text('lappend additional_flags "-fno-trapping-math"\nreturn 0\n',
                                         encoding="utf-8")
            for asked, expected in ((False, ["-w"]), (True, ["-w", "-fno-trapping-math"])):
                args = SimpleNamespace(output=root / f"output-{asked}", bcc=Path("bcc"), timeout=1, target=TARGET,
                                       memory_limit_mb=0, bcc_option=[], x_file_options=asked)
                with patch("run_gcc_torture_execute.ARMS", {"interpret": ["--interpret"]}), \
                        patch("run_gcc_torture_execute.invoke", return_value={**result(), "seconds": 0}) as call:
                    row = survey_file(source, root, args, {})
                self.assertEqual(row["applied_options"], expected)
                self.assertEqual(call.call_args.args[0][3:-1], expected)
                self.assertEqual("x_file" in row, asked)

    def test_every_arm_compiles_for_the_selected_target_and_caps_the_program(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "test.c"
            source.write_text("int main(void) { return 0; }", encoding="utf-8")
            args = SimpleNamespace(output=root / "output", bcc=Path("bcc"), timeout=1,
                                   target="x86_64-unknown-linux-gnu", memory_limit_mb=64,
                                   bcc_option=["--compiler-identity=gcc"])

            def compiled(command, *rest):
                if "-o" in command:
                    Path(command[command.index("-o") + 1]).write_bytes(b"")
                return {**result(), "seconds": 0}

            with patch("run_gcc_torture_execute.invoke", side_effect=compiled) as call:
                row = survey_file(source, root, args, {})
            self.assertEqual(list(row["arms"]), list(ARMS))
            for run in row["arms"].values():
                self.assertEqual(run["command"][2:4],
                                 ["--target=x86_64-unknown-linux-gnu", "--compiler-identity=gcc"])
            compiles = [item.args for item in call.call_args_list if item.args[0][0] == "bcc"]
            programs = [item.args for item in call.call_args_list if item.args[0][0] != "bcc"]
            # Only generated programs are capped: the compiler reserves large arenas.
            self.assertEqual({len(item) for item in compiles}, {4})
            self.assertEqual([item[4] for item in programs], [64] * 4)


    def test_an_extra_compiler_option_cannot_name_a_target(self):
        for option in ("--target=x86_64-pc-windows-msvc", "--target", "-target", "-target=x86_64-pc-windows-msvc",
                       "@options.rsp"):
            self.assertEqual(target_option(["--compiler-identity=gcc", option]), option)
        self.assertIsNone(target_option(["--compiler-identity=gcc", "-DTARGET=1", "--targets"]))
        import run_gcc_torture_execute as survey
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "test.c").write_text("int main(void) { return 0; }", encoding="utf-8")
            output = Path(directory) / "output"
            argv = ["survey", "--source", directory, "--bcc", sys.executable, "--output", str(output),
                    "--output-anywhere", "--target", "x86_64-unknown-linux-gnu",
                    "--bcc-option=--target=x86_64-pc-windows-msvc"]
            with patch.object(sys, "argv", argv), patch("sys.stderr"), self.assertRaises(SystemExit) as stopped:
                survey.main()
            self.assertEqual(stopped.exception.code, 2)
            self.assertFalse(output.exists())


class ExecuteClassifierTests(unittest.TestCase):
    def test_pass_and_warning(self):
        self.assertEqual(classify(result("warning: old-style declaration\n"), "compile")["status"], "pass")

    def test_frontend_errors_even_with_zero_exit(self):
        for code in (0, 1):
            self.assertEqual(classify(result("error: undeclared identifier\n", code), "compile")["status"],
                             "frontend-error")

    def test_lowering_collects_constructs(self):
        run = classify(result("error: not yet supported by lowering: variable length arrays\n"
                              "error: not yet supported by lowering: computed goto\n", 1), "compile")
        self.assertEqual(run["status"], "lowering-unsupported")
        self.assertEqual(run["constructs"], ["computed goto", "variable length arrays"])

    def test_abi_failure(self):
        self.assertEqual(classify(result("error: va_arg of type f128 is not yet supported by ABI lowering for this target\n", 1), "compile")["status"],
                         "abi-unsupported")

    def test_opaque_type_is_a_lowering_limit(self):
        run = classify(result("error: construct not supported by code generation: its type was not analyzed\n", 1),
                       "compile")
        self.assertEqual(run["status"], "lowering-unsupported")
        self.assertEqual(run["constructs"], ["type not analyzed by semantic analysis"])

    def test_panics_override_diagnostics(self):
        self.assertEqual(classify(result("error: syntax\nthread 'main' panicked at x.rs:42\n", 101), "interpret")["status"],
                         "compiler-crash")

    def test_internal_error_is_a_crash(self):
        self.assertEqual(classify(result("error: internal error: lowering is missing a semantic fact: name\n", 1),
                                  "compile")["status"], "compiler-crash")

    def test_trap_kind_and_location(self):
        run = classify(result("error: the interpreter stopped the program: undefined behaviour: branch on poison "
                              "(in @main at inst4)\n", 70), "interpret")
        self.assertEqual(run["status"], "interpreter-trap")
        self.assertEqual(run["trap_kind"], "undefined behaviour: branch on poison")

    def test_program_status_70_is_not_a_trap(self):
        self.assertEqual(classify(result(exit_code=70), "interpret")["status"], "wrong-result")

    def test_abort_and_native_fault_are_wrong_results(self):
        for phase, code in (("interpret", 134), ("execute", 3), ("execute", 3221225477)):
            self.assertEqual(classify(result(exit_code=code), phase)["status"], "wrong-result")

    def test_native_program_diagnostic_text_is_not_a_compiler_failure(self):
        self.assertEqual(classify(result("error: test output\n", 0), "execute")["status"], "pass")
        self.assertEqual(classify(result(stdout="error: test output\n"), "interpret")["status"], "pass")

    def test_abnormal_compiler_exit(self):
        for code in (101, 3221225477):
            self.assertEqual(classify(result(exit_code=code), "compile")["status"], "compiler-crash")

    def test_timeout_precedes_partial_output(self):
        self.assertEqual(classify(result("thread 'main' panicked at x.rs\n", None, True), "compile")["status"], "timeout")

    def test_timeout_stops_descendants_holding_output_pipes(self):
        child = "import time; time.sleep(3)"
        parent = ("import subprocess,sys,time; subprocess.Popen([sys.executable, '-c', "
                  + repr(child) + "]); time.sleep(3)")
        started = time.perf_counter()
        run = invoke([sys.executable, "-c", parent], 0.3, os.environ, Path.cwd())
        self.assertTrue(run["timeout"])
        self.assertIsNone(run["exit"])
        self.assertLess(time.perf_counter() - started, 2.5)

    @unittest.skipIf(os.name == "nt", "sessions are a POSIX concept")
    def test_timeout_bounds_a_descendant_that_left_the_process_group(self):
        # The descendant survives the group kill and keeps the pipes open.
        child = "import time; time.sleep(3)"
        parent = ("import subprocess,sys,time; print('started', flush=True); subprocess.Popen([sys.executable, '-c', "
                  + repr(child) + "], start_new_session=True); time.sleep(3)")
        started = time.perf_counter()
        run = invoke([sys.executable, "-c", parent], 0.5, os.environ, Path.cwd())
        elapsed = time.perf_counter() - started
        self.assertTrue(run["timeout"])
        self.assertIsNone(run["exit"])
        self.assertEqual(run["stdout"], "started\n")
        self.assertLess(elapsed, 1.5)

    def test_standard_input_is_inherited_on_windows_and_empty_elsewhere(self):
        with patch("run_gcc_torture_execute.subprocess.Popen", wraps=subprocess.Popen) as popen:
            run = invoke([sys.executable, "-c", "pass"], 20, os.environ, Path.cwd())
        self.assertEqual(run["exit"], 0)
        self.assertEqual(popen.call_args.kwargs["stdin"], None if os.name == "nt" else subprocess.DEVNULL)
        if os.name != "nt":
            read = "import sys; print(repr(sys.stdin.read()))"
            self.assertEqual(invoke([sys.executable, "-c", read], 20, os.environ, Path.cwd())["stdout"], "''\n")

    @unittest.skipIf(os.name == "nt", "address-space limits are POSIX resource limits")
    def test_memory_limit_never_exceeds_an_inherited_one(self):
        # Under an inherited hard limit below the survey's cap, raising the
        # limit failed in the child and the survey stopped before any result.
        import resource
        report = ("import resource; print(*resource.getrlimit(resource.RLIMIT_AS), "
                  "*resource.getrlimit(resource.RLIMIT_CORE))")
        survey = ("import os, resource, sys; from pathlib import Path\n"
                  "resource.setrlimit(resource.RLIMIT_AS, (768 << 20, 768 << 20))\n"
                  "from run_gcc_torture_execute import invoke\n"
                  f"run = invoke([sys.executable, '-c', {report!r}], 20, os.environ, Path.cwd(), 1024)\n"
                  "print(run['exit'], run['stdout'], run['stderr'])")
        outer = subprocess.run([sys.executable, "-c", survey], capture_output=True, text=True,
                               cwd=Path(__file__).parent, timeout=60)
        self.assertEqual(outer.stdout.split(), ["0", str(768 << 20), str(768 << 20), "0", "0"], outer.stderr)
        run = invoke([sys.executable, "-c", report], 20, os.environ, Path.cwd(), 64)
        inherited = [limit for limit in resource.getrlimit(resource.RLIMIT_AS) if limit != resource.RLIM_INFINITY]
        self.assertEqual(run["stdout"].split()[:2], [str(min([64 << 20, *inherited]))] * 2)

    @unittest.skipIf(os.name == "nt", "address-space limits are POSIX resource limits")
    def test_memory_limit_is_applied_outside_the_runner_process(self):
        # No preexec_fn: the runner starts programs from a thread pool.
        with patch("run_gcc_torture_execute.subprocess.Popen", wraps=subprocess.Popen) as popen:
            run = invoke(["true"], 20, os.environ, Path.cwd(), 64)
        self.assertEqual(run["exit"], 0)
        self.assertNotIn("preexec_fn", popen.call_args.kwargs)
        missing = invoke(["/nonexistent/program"], 20, os.environ, Path.cwd(), 64)
        self.assertEqual(missing["exit"], 1)
        self.assertIn("cannot start /nonexistent/program", missing["stderr"])

    @unittest.skipUnless(sys.platform == "linux", "reads the ignored-signal mask from /proc")
    def test_memory_limit_starts_the_program_as_a_direct_launch_does(self):
        # The launcher is Python, which ignores SIGPIPE and SIGXFSZ and adds
        # LC_CTYPE under the C locale; a capped program that raised SIGPIPE
        # went on to exit 0, a failure recorded as a pass.
        plain = {"PATH": os.environ.get("PATH", ""), "LANG": "C"}
        for limit in (0, 64):
            with self.subTest(limit=limit):
                run = invoke(["sh", "-c", "kill -PIPE $$; echo survived"], 20, plain, Path.cwd(), limit)
                self.assertEqual((run["exit"], run["stdout"]), (-signal.SIGPIPE, ""))
                run = invoke(["sh", "-c", "grep SigIgn /proc/$$/status; env | grep -c -e ^LC_ -e ^PYTHONCOERCE"],
                             20, plain, Path.cwd(), limit)
                _, ignored, variables = run["stdout"].split()
                self.assertEqual(int(ignored, 16) & (1 << signal.SIGPIPE - 1 | 1 << signal.SIGXFSZ - 1), 0)
                self.assertEqual(variables, "0", run["stdout"])
        kept = invoke(["sh", "-c", "echo $PYTHONCOERCECLOCALE"], 20, {**plain, "PYTHONCOERCECLOCALE": "warn"},
                      Path.cwd(), 64)
        self.assertEqual(kept["stdout"], "warn\n")

    @unittest.skipIf(os.name == "nt", "address-space limits are POSIX resource limits")
    def test_memory_limit_stops_a_program_that_allocates_without_bound(self):
        hog = "data = bytearray(512 * 1024 * 1024); print('allocated')"
        run = invoke([sys.executable, "-c", hog], 20, os.environ, Path.cwd(), 256)
        self.assertFalse(run["timeout"])
        self.assertNotEqual(run["exit"], 0)
        self.assertNotIn("allocated", run["stdout"])
        self.assertIn("allocated", invoke([sys.executable, "-c", hog], 20, os.environ, Path.cwd())["stdout"])

    def test_link_error_and_invalid_llvm(self):
        for stderr, expected in (("error: cannot build `test.exe`: undefined symbol: foo\n", "link-error"),
                                 ("error: cannot build `test.exe`: x.ll:10:2: error: invalid phi\n", "compiler-crash")):
            self.assertEqual(classify(result(stderr, 1), "compile")["status"], expected)

    def test_native_refusals_and_invalid_assembly(self):
        run = classify(result("error: not yet supported by the native back end: f64 values (in @half)\n", 1),
                       "compile")
        self.assertEqual((run["status"], run["constructs"]), ("native-unsupported", ["f64 values"]))
        stderr = "error: cannot build `test.exe`: clang failed:\nx.exe.bcc-1-0.s:12:3: error: invalid operand\n"
        self.assertEqual(classify(result(stderr, 1), "compile")["status"], "compiler-crash")

    def test_webassembly_refusals_links_and_traps(self):
        run = classify(result("error: the WebAssembly back end does not support inline assembly with "
                              "instructions in its template (in function f)\n", 1), "compile")
        self.assertEqual((run["status"], run["constructs"]),
                         ("wasm-unsupported", ["inline assembly with instructions in its template"]))
        self.assertEqual(classify(result("error: undefined symbol: longjmp, setjmp\n", 1), "compile")["status"],
                         "link-error")
        run = classify(result("trap: memory access out of bounds\n", 132), "execute")
        self.assertEqual((run["status"], run["trap_kind"]), ("wrong-result", "memory access out of bounds"))
        self.assertIsNone(classify(result("", 134), "execute")["trap_kind"])
        for stderr in ("cannot instantiate: Compiling function #7 failed\n", "invalid module: bad\n"):
            self.assertEqual(classify(result(stderr, 1), "execute")["status"], "compiler-crash")

    def test_webassembly_arms_compile_for_wasi_and_run_under_node_uncapped(self):
        import run_gcc_torture_execute as survey
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "test.c"
            source.write_text("int main(void) { return 0; }", encoding="utf-8")
            args = SimpleNamespace(output=root / "output", bcc=Path("bcc"), timeout=1,
                                   target="x86_64-unknown-linux-gnu", memory_limit_mb=64, bcc_option=[])

            def compiled(command, *rest):
                if "-o" in command:
                    Path(command[command.index("-o") + 1]).write_bytes(b"")
                return {**result(), "seconds": 0}

            arms = dict(survey.ARMS)
            try:
                survey.select_arms(["W0", "W1"])
                with patch("run_gcc_torture_execute.invoke", side_effect=compiled) as call:
                    row = survey_file(source, root, args, {})
            finally:
                survey.ARMS = arms
            self.assertEqual(list(row["arms"]), ["W0", "W1"])
            self.assertEqual(row["arms"]["W1"]["command"][2:], ["--target=wasm32-wasip1", "--opt=bcc", "-o",
                                                               str(root / "output/work/test.c/W1/test.wasm")])
            programs = [item.args for item in call.call_args_list if item.args[0][0] != "bcc"]
            self.assertEqual([item[0][:3] for item in programs],
                             [["node", "--no-warnings", str(survey.WASM_RUNNER)]] * 2)
            self.assertEqual([item[4] for item in programs], [0, 0])

    def test_arm_selection_restricts_the_survey(self):
        import run_gcc_torture_execute as survey
        with patch("run_gcc_torture_execute.ARMS", dict(ARMS)):
            survey.select_arms(["B0", "interpret"])
            self.assertEqual(list(survey.ARMS), ["B0", "interpret"])
            self.assertEqual(survey.ARMS["B0"], ["--backend=native"])

    def test_summary_keeps_capability_disagreements_and_source_counts(self):
        arms = {arm: classify(result("error: not yet supported by lowering: this builtin\n", 1), "compile")
                for arm in ARMS}
        self.assertFalse(disagreement(arms))
        totals = summary([{"file": "a.c", "arms": arms, "disagreement": False}])
        self.assertEqual(totals["unsupported"], [("this builtin", 1)])
        arms["A0"] = classify(result(), "compile")
        self.assertTrue(disagreement(arms))
        arms["A1"] = classify(result(exit_code=3), "execute")
        totals = summary([{"file": "a.c", "arms": arms, "disagreement": True}])
        self.assertTrue(totals["disagreements"][0]["pass_vs_wrong"])


if __name__ == "__main__":
    unittest.main()
