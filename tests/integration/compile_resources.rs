//! Memory and time of whole compilations on inputs whose cost once grew
//! faster than the input. Each runs the compiler as a child process with
//! `--memory-report` and kills it as soon as it outgrows its memory or time
//! budget. Memory is the most bytes the compiler's arenas held committed at
//! once, which it reports as it exits and which the same input repeats to
//! the byte. Time is the child's processor time (`wait4`), which waiting for
//! a loaded machine does not inflate, against that of a smaller input of the
//! same shape or another input of the same size. The wall-clock budget only
//! stops a run that never ends.

#[cfg(test)]
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
mod tests {
    use std::{
        fmt::Write as _,
        fs,
        os::unix::process::CommandExt as _,
        path::PathBuf,
        process::{
            Command,
            Stdio,
        },
        sync::atomic::{
            AtomicUsize,
            Ordering,
        },
        thread,
        time::{
            Duration,
            Instant,
        },
    };

    /// What one compilation may use: its peak resident set and wall time.
    #[derive(Clone, Copy, Debug)]
    struct Budget {
        megabytes: u64,
        seconds:   u64,
    }

    /// A scratch directory for one compilation, removed with its files.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "bcc-compile-resources-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            for name in ["input.c", "output.o", "stderr.txt", "report.txt"] {
                drop(fs::remove_file(self.0.join(name)));
            }
            drop(fs::remove_dir(&self.0));
        }
    }

    /// One compiler run: its `wait4` status, what it wrote to standard error
    /// other than its memory report, the processor time it used, user and
    /// system, and the most bytes its arenas held committed at once.
    struct Run {
        status:    i32,
        messages:  String,
        processor: Duration,
        committed: u64,
    }

    /// Compiles `source` with `args` and `-c`, failing if the compiler
    /// exceeds `budget` or does not succeed.
    fn compile_within(source: &str, args: &[&str], budget: Budget) {
        _ = run_within(source, args, true, budget);
    }

    /// Runs the compiler on `source` with `args`, and with `-c` if
    /// `compile`, failing if it exceeds `budget` (wall time, which only
    /// catches a run that does not end) or does not succeed; the processor
    /// time the compiler used.
    fn run_within(source: &str, args: &[&str], compile: bool, budget: Budget) -> Duration {
        let run = run_child(source, args, compile, budget);
        assert!(
            libc::WIFEXITED(run.status) && libc::WEXITSTATUS(run.status) == 0,
            "{args:?}: status {:#x}\n{}",
            run.status,
            run.messages
        );
        run.processor
    }

    /// The prefix of the line `--memory-report` writes.
    const REPORT: &str = "bcc: memory report: ";

    /// Runs the compiler as [`run_within`] does, with `--memory-report` to a
    /// file of its own, which nothing else the compiler or a program writes
    /// reaches, whether or not it succeeds. The report is the compiler's own: a
    /// parent cannot tell the peak of a child it forked (`wait4`'s
    /// `ru_maxrss` includes this test binary's image before `exec`, 108 MiB
    /// against the compiler's 18 MiB once), and reading `/proc` while the
    /// child runs misses what it does after the last reading. A run without
    /// the report, or with one that does not parse, fails the test. The
    /// report's resident peak, which only Linux gives, bounds the run by
    /// `budget`, as the resident set read while it runs stops a runaway.
    fn run_child(source: &str, args: &[&str], compile: bool, budget: Budget) -> Run {
        let scratch = Scratch::new();
        let input = scratch.0.join("input.c");
        fs::write(&input, source).unwrap();
        let stderr = fs::File::create(scratch.0.join("stderr.txt")).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
        let report_file = scratch.0.join("report.txt");
        _ = command
            .args(args)
            .arg(format!("--memory-report={}", report_file.display()));
        // The compiler's arenas ask for transparent huge pages, which a host
        // grants or not by its fragmentation and `defrag` policy, so a
        // resident set counted in them depends on the host as much as on the
        // compiler. Without them it counts 4 KiB pages.
        // SAFETY: the hook calls only `prctl`, which touches no memory of
        // the forked child.
        unsafe {
            _ = command.pre_exec(disable_huge_pages);
        }
        if compile {
            _ = command
                .arg("-c")
                .arg(&input)
                .arg("-o")
                .arg(scratch.0.join("output.o"));
        } else {
            _ = command.arg(&input);
        }
        #[expect(
            clippy::zombie_processes,
            reason = "`Child` below reaps it, or kills and reaps it as a failing test unwinds."
        )]
        let spawned = command
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .unwrap();
        let mut child = Child {
            pid:    libc::pid_t::try_from(spawned.id()).unwrap(),
            reaped: false,
        };
        let limit = budget.megabytes << 20;
        let start = Instant::now();
        let (status, processor) = loop {
            if let Some(exited) = child.try_wait() {
                break exited;
            }
            // Until the child has executed the compiler, `/proc` describes
            // the forked copy of this test binary.
            let resident = if executed_compiler(child.pid) {
                resident_bytes(child.pid)
            } else {
                0
            };
            let elapsed = start.elapsed();
            // Dropping the child kills and reaps it.
            assert!(
                resident <= limit && elapsed.as_secs() < budget.seconds,
                "{args:?} exceeded {budget:?}: {} MiB resident after {elapsed:?}",
                resident >> 20
            );
            thread::sleep(Duration::from_millis(1));
        };
        let messages = fs::read_to_string(scratch.0.join("stderr.txt")).unwrap();
        let written = fs::read_to_string(&report_file).unwrap_or_default();
        let report = written
            .strip_prefix(REPORT)
            .and_then(|fields| fields.strip_suffix('\n'))
            .filter(|fields| !fields.contains('\n'))
            .unwrap_or_else(|| {
                panic!("{args:?}: the memory report is {written:?}, status {status:#x}\n{messages}")
            });
        let field = |name: &str| {
            report
                .split(' ')
                .find_map(|field| field.strip_prefix(name)?.strip_prefix('='))
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or_else(|| panic!("{args:?}: no {name} in the memory report {report:?}"))
        };
        let committed = field("peak-committed-bytes");
        let resident = field("peak-resident-bytes");
        assert!(
            resident <= limit,
            "{args:?}: peak {} MiB exceeds {budget:?}",
            resident >> 20
        );
        Run {
            status,
            messages,
            processor,
            committed,
        }
    }

    /// A compiler process this test started and has not reaped. Dropping it
    /// unreaped, as a failing test unwinds, kills and reaps it, so that no
    /// test leaves a compiler running or a zombie behind.
    struct Child {
        pid:    libc::pid_t,
        reaped: bool,
    }

    impl Child {
        /// The child's `wait4` status and processor time, user and system,
        /// once it has exited; `None` while it runs.
        fn try_wait(&mut self) -> Option<(i32, Duration)> {
            let mut status = 0;
            // SAFETY: `rusage` is plain old data that wait4 fills in.
            let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
            let reaped = loop {
                // SAFETY: `pid` is this test's unreaped child; the
                // out-pointers are live locals.
                let reaped = unsafe {
                    libc::wait4(self.pid, &raw mut status, libc::WNOHANG, &raw mut usage)
                };
                let error = std::io::Error::last_os_error();
                if reaped >= 0 || error.kind() != std::io::ErrorKind::Interrupted {
                    assert!(reaped >= 0, "wait4: {error}");
                    break reaped;
                }
            };
            if reaped == 0 {
                return None;
            }
            self.reaped = true;
            Some((
                status,
                processor_time(&usage.ru_utime) + processor_time(&usage.ru_stime),
            ))
        }
    }

    impl Drop for Child {
        fn drop(&mut self) {
            if self.reaped {
                return;
            }
            // SAFETY: `pid` is this test's unreaped child, so the signal
            // cannot reach another process; it succeeds even on a zombie.
            if unsafe { libc::kill(self.pid, libc::SIGKILL) } != 0 {
                eprintln!("kill {}: {}", self.pid, std::io::Error::last_os_error());
            }
            let mut status = 0;
            loop {
                // SAFETY: As above; this reaps the killed child.
                if unsafe { libc::waitpid(self.pid, &raw mut status, 0) } == self.pid {
                    break;
                }
                let error = std::io::Error::last_os_error();
                if error.kind() != std::io::ErrorKind::Interrupted {
                    eprintln!("waitpid {}: {error}", self.pid);
                    break;
                }
            }
        }
    }

    /// Whether the child `pid` runs the compiler yet, rather than the copy
    /// of this test binary it was forked as.
    fn executed_compiler(pid: libc::pid_t) -> bool {
        fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| {
            fs::canonicalize(env!("CARGO_BIN_EXE_bcc-rust")).is_ok_and(|compiler| exe == compiler)
        })
    }

    /// A `timeval` from `wait4`'s resource usage as a duration.
    fn processor_time(time: &libc::timeval) -> Duration {
        Duration::from_secs(u64::try_from(time.tv_sec).unwrap())
            + Duration::from_micros(u64::try_from(time.tv_usec).unwrap())
    }

    /// Runs the compiler as [`run_within`] does on `source` at `size` and at
    /// a quarter of it, in pairs ([`within_eight_times`]), and fails unless
    /// the larger input takes less than eight times the processor time of
    /// the smaller: four times the input may cost four times as much, where
    /// a cost that grows with its square costs sixteen. Each run keeps to
    /// `budget`, whose wall time only stops a run that never ends.
    fn assert_linear_within(
        size: usize,
        source: impl Fn(usize) -> String,
        args: &[&str],
        compile: bool,
        budget: Budget,
    ) {
        let (few, many) = (source(size / 4), source(size));
        let (within, pairs) = within_eight_times(|| {
            let reference = run_within(&few, args, compile, budget);
            (run_within(&many, args, compile, budget), reference)
        });
        eprintln!("{args:?}: {size} against a quarter took {pairs:?}");
        assert!(
            within,
            "{args:?}: {size} against a quarter took {pairs:?} of processor time; the bound is \
             eight times in the median pair"
        );
    }

    /// Whether the larger input of `pair`, which runs the smaller input and
    /// then the larger one and returns their processor times, larger first,
    /// takes less than eight times as long as the smaller in the median of
    /// three pairs, and the pairs run. Two pairs that agree decide the
    /// median, so a third runs only when they disagree. Each pair ran under
    /// much the same load, which its ratio cancels, and the median passes
    /// over one pair a burst of load disturbed in either direction: one run
    /// of each size, retried once, failed once in 100 runs of the module on
    /// a loaded machine, and the least ratio of several pairs, or the least
    /// time of each size, let a cost 2.7 times the linear one's through.
    fn within_eight_times(
        mut pair: impl FnMut() -> (Duration, Duration),
    ) -> (bool, Vec<(Duration, Duration)>) {
        let mut pairs = Vec::new();
        let mut within = 0;
        while pairs.len() < 3 {
            let (larger, smaller) = pair();
            within += usize::from(larger < smaller * 8);
            pairs.push((larger, smaller));
            if within == 2 || pairs.len() - within == 2 {
                break;
            }
        }
        (within >= 2, pairs)
    }

    /// The wall time of a run [`assert_linear_within`] times, which only
    /// stops one that never ends, however loaded the machine.
    const HANG_GUARD: u64 = 300;

    /// Runs the compiler on `source(size)`, `source(size / 4)` and
    /// `source(size / 16)`, with `args` and whatever their exit status, and
    /// fails unless the largest input costs less than eight times the
    /// processor time of the quarter, and its committed peak grows from the
    /// quarter's less than six times as much as the quarter's grows from the
    /// sixteenth's. Four times the input may cost four times as much, where
    /// a cost that grows with its square costs sixteen.
    ///
    /// The peak is compared by its increments, in which what every unit
    /// commits cancels out. A region commits up to one step (1 MiB, or a
    /// huge page) ahead of its use, so each increment can be off by a few
    /// MiB; the smaller one must be at least [`LEAST_INCREMENT`]. In a debug
    /// build the eleven shapes the callers measure grow 3.39 to 3.96 times as
    /// much from the quarter as to it, never nearer than 34% to the bound;
    /// a peak whose square term is as large as its linear term at the full
    /// size grows about seven times as much, and a square alone sixteen.
    ///
    /// The processor times are compared in pairs, a run of the quarter and
    /// then one of the whole ([`within_eight_times`]); the sizes keep
    /// the quarter's run several times the compiler's start (6 ms in a debug
    /// build), which would otherwise make growth look slower than it is.
    /// Every run of one input must report the same committed peak. `budget`
    /// only stops a runaway. Returns what the largest run wrote to standard
    /// error, less the report, and its status, for the caller's checks.
    fn assert_growth_linear(
        size: usize,
        source: impl Fn(usize) -> String,
        args: &[&str],
        budget: Budget,
    ) -> (i32, String) {
        let (sixteenth, quarter, whole) = (source(size / 16), source(size / 4), source(size));
        let smallest = run_child(&sixteenth, args, false, budget).committed;
        let mut quarters = Vec::new();
        let mut wholes = Vec::new();
        let (within, pairs) = within_eight_times(|| {
            let smaller = run_child(&quarter, args, false, budget);
            let larger = run_child(&whole, args, false, budget);
            let pair = (larger.processor, smaller.processor);
            quarters.push(smaller);
            wholes.push(larger);
            pair
        });
        let committed = |runs: &[Run]| {
            assert!(
                runs.iter().all(|run| run.committed == runs[0].committed),
                "{args:?}: one input committed {:?} bytes",
                runs.iter().map(|run| run.committed).collect::<Vec<_>>()
            );
            runs[0].committed
        };
        let (quarter_peak, whole_peak) = (committed(&quarters), committed(&wholes));
        let largest = wholes.pop().unwrap();
        assert!(
            !largest.messages.contains("nesting depth limit"),
            "{args:?}: {size} levels reach the nesting limit, which ends the compilation early"
        );
        let lower = quarter_peak.saturating_sub(smallest) >> 10;
        let upper = whole_peak.saturating_sub(quarter_peak) >> 10;
        // Ratios in hundredths, for the log only; the bounds compare whole
        // numbers.
        let hundredths = |over: u128, under: u128| {
            let ratio = over * 100 / under.max(1);
            format!("{}.{:02}", ratio / 100, ratio % 100)
        };
        let ratios: Vec<_> = pairs
            .iter()
            .map(|(larger, smaller)| hundredths(larger.as_micros(), smaller.as_micros()))
            .collect();
        eprintln!(
            "{args:?}: {size} took {ratios:?} times a quarter's processor time; the committed \
             peak grew {upper} KiB from the quarter and {lower} KiB to it from the sixteenth's {} \
             KiB ({} times)",
            smallest >> 10,
            hundredths(u128::from(upper), u128::from(lower))
        );
        assert!(
            lower >= LEAST_INCREMENT,
            "{args:?}: {size} grows too little from a sixteenth to a quarter ({lower} KiB) for \
             its increments to tell growth from commit steps"
        );
        assert!(
            within && upper < lower * 6,
            "{args:?}: {size} against a quarter took {pairs:?} of processor time, and its \
             committed peak grew {upper} KiB from the quarter against {lower} KiB to it; the \
             bounds are eight times in the median pair and six times"
        );
        (largest.status, largest.messages)
    }

    /// The least growth, in KiB, from the sixteenth to the quarter that
    /// [`assert_growth_linear`] accepts: twelve times the largest commit
    /// step of a region of ordinary pages (`vm::MAX_COMMIT_STEP`).
    const LEAST_INCREMENT: u64 = 12 << 10;

    /// Turns transparent huge pages off for this process and what it
    /// executes ([`run_child`]); a kernel that refuses fails the spawn
    /// rather than measure with them.
    fn disable_huge_pages() -> std::io::Result<()> {
        // SAFETY: `PR_SET_THP_DISABLE` takes integer arguments only; the
        // setting carries across `execve`.
        if unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, 1, 0, 0, 0) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    /// The child's current resident set (`VmRSS`), which stops a runaway;
    /// 0 when `/proc` cannot tell it, as once the child has exited.
    fn resident_bytes(pid: libc::pid_t) -> u64 {
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kilobytes| kilobytes << 10)
    }

    /// Semantic analysis grows a hundred-odd tables side by side with the
    /// input. Each copy a table outgrew stayed in its arena until the large-
    /// block threshold (16 MiB then, 1 MiB now) gave it a region of its own,
    /// so on a unit of 12,500 small functions (1.15 MB) the outgrown copies
    /// were a third of the peak. In a debug build the unit commits 273 bytes
    /// above an empty unit's for each source byte, and 383 with the 16 MiB
    /// threshold back. The bound, [`SEMANTIC_BOUND`], lies between them; a
    /// ratio to the input's size holds on any host where an absolute peak
    /// would not, and the committed peak repeats exactly, so one run tells it.
    #[test]
    fn semantic_analysis_keeps_few_outgrown_tables() {
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        let mut source = String::new();
        for index in 0..12_500 {
            writeln!(
                source,
                "int f{index}(int a, int b) {{ int c = a * {index} + b; if (c > {index}) return c \
                 - b; return a + c; }}"
            )
            .unwrap();
        }
        let args = ["-fsyntax-only", "-w"];
        let empty = run_child("", &args, false, budget).committed;
        let run = run_child(&source, &args, false, budget);
        assert!(
            libc::WIFEXITED(run.status) && libc::WEXITSTATUS(run.status) == 0,
            "status {:#x}\n{}",
            run.status,
            run.messages
        );
        let per_byte = run.committed.saturating_sub(empty) / source.len() as u64;
        eprintln!("{per_byte} committed bytes per source byte above an empty unit");
        assert!(
            per_byte <= SEMANTIC_BOUND,
            "semantic analysis committed {per_byte} bytes above an empty unit per source byte"
        );
    }

    /// The committed bytes per source byte above an empty unit that
    /// [`semantic_analysis_keeps_few_outgrown_tables`] allows: 17% above
    /// what the unit commits and 16% below what it committed when outgrown
    /// tables stayed in their arenas.
    const SEMANTIC_BOUND: u64 = 320;

    /// The error limit ends the compilation promptly: once the errors reach
    /// it the parser and analysis read no further, nor does the preprocessor
    /// before any token, so 100,000 bad declarations, or a function
    /// of 100,000 bad statements, 50,000 `#error` directives or a function
    /// with 50,000 undeclared names, cost a small part of what they cost
    /// with the limit lifted, and so do the directives after a declaration,
    /// which the preprocessor reads on through without queueing them, and
    /// 30 `#error` lines before 100,000 valid functions, which stop at the
    /// stopping error since no token precedes them. Each file is still lexed
    /// whole when it is opened, and a unit is parsed whole before analysis
    /// starts.
    #[test]
    fn error_limit_stops_the_phases() {
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        let mut declarations = String::new();
        let mut statements = String::from("void f(void) {\n");
        let mut directives = String::new();
        let mut undeclared = String::from("int g(void) {\n");
        for index in 0..100_000 {
            writeln!(declarations, "int x{index} = ;").unwrap();
            writeln!(statements, "  x{index} = ;").unwrap();
        }
        // Directives that produce no token, and semantic errors in one
        // function, whose block items analysis stops reading.
        for index in 0..50_000 {
            writeln!(directives, "#error e{index}").unwrap();
            writeln!(undeclared, "  u{index} = 1;").unwrap();
        }
        statements.push_str("}\n");
        undeclared.push_str("  return 0;\n}\n");
        // A token before the directives: the preprocessor reads on, so that
        // the parser sees the whole unit, but queues nothing more.
        let after_token = format!("int x;\n{directives}");
        // Fewer errors than twice the limit, before a large valid unit:
        // before any token the preprocessor stops at the stopping error.
        let mut early = "#error early\n".repeat(30);
        for index in 0..100_000 {
            writeln!(
                early,
                "static int v{index}(int a) {{ return a + {index}; }}"
            )
            .unwrap();
        }
        for source in [
            early,
            declarations,
            statements,
            directives,
            after_token,
            undeclared,
        ] {
            let mut ratios = Vec::new();
            for _ in 0..2 {
                let unlimited = run_child(&source, &["-ferror-limit=0"], false, budget).processor;
                let limited = run_child(&source, &[], false, budget).processor;
                let ratio = limited.as_secs_f64() / unlimited.as_secs_f64();
                eprintln!("limited {limited:?} against unlimited {unlimited:?}: {ratio:.2}");
                if ratio < 0.5 {
                    break;
                }
                ratios.push(ratio);
            }
            assert!(
                ratios.len() < 2,
                "the limited runs took {ratios:.2?} of the unlimited"
            );
        }
    }

    /// GCC's `limits-fndefn.c` defines a function with 100,000 parameters.
    /// The LLVM back end added each parameter's attributes one at a time,
    /// and LLVM keeps every intermediate attribute list, each as long as the
    /// highest index so far: 1.5 GiB for 20,000 parameters, tens of GiB for
    /// GCC's test. Calls, including variadic ones, annotate their arguments
    /// the same way.
    #[test]
    fn many_parameters_and_arguments_stay_linear() {
        let count = 20_000;
        let mut source = String::from("void f(");
        for index in 0..count {
            write!(source, "int p{index}, ").unwrap();
        }
        source.push_str("int last) {}\nint printf(const char *, ...);\nvoid g(void) { f(");
        for index in 0..count {
            write!(source, "{index}, ").unwrap();
        }
        source.push_str("0); printf(\"\"");
        for index in 0..count {
            write!(source, ", {index}").unwrap();
        }
        source.push_str("); }\n");
        for optimization in ["-O0", "-O2"] {
            compile_within(
                &source,
                &["-w", optimization],
                Budget {
                    megabytes: 400,
                    seconds:   HANG_GUARD,
                },
            );
        }
    }

    /// GCC's `pr39323-1.c` asks for 2^29-byte alignment, which GCC rejects
    /// and Clang ignores. Honouring it padded the object to 512 MiB, and
    /// the LLVM back end held about twice that while building it.
    #[test]
    fn alignments_above_two_to_the_28_cost_no_padding() {
        let source = "int foo __attribute__((aligned(1 << 29))) = 20;\n__attribute__((aligned(1 \
                      << 30))) int f(void) { return foo; }\n";
        for backend in ["--backend=llvm", "--backend=native"] {
            compile_within(
                source,
                &["--compiler-identity=clang", "-w", backend],
                Budget {
                    megabytes: 160,
                    seconds:   HANG_GUARD,
                },
            );
        }
    }

    /// An object holding a 2^28-aligned definition (GCC's `pr39323-2.c`) is
    /// a 256 MiB file, nearly all padding. The LLVM back end built it in a
    /// growing buffer and copied it before writing it: over 540 MiB
    /// resident, where GCC's assembler and Clang stream it to the file in a
    /// few MiB.
    #[test]
    fn large_objects_stream_to_their_file() {
        let source = "int x __attribute__((aligned(1 << 28))) = 1;\n";
        for optimization in ["-O0", "-O2"] {
            compile_within(
                source,
                &["-w", optimization],
                Budget {
                    megabytes: 160,
                    seconds:   HANG_GUARD,
                },
            );
        }
    }

    /// A typedef'd chain of `depth` pointers, then `depth / 4` declarations
    /// of 20 objects of its deepest type each, every declaration led by
    /// `attribute`.
    fn pointer_chain_declarations(depth: usize, attribute: &str) -> String {
        let mut source = String::from("typedef int p0;\n");
        for level in 1..depth {
            writeln!(source, "typedef p{} *p{level};", level - 1).unwrap();
        }
        for line in 0..depth / 4 {
            write!(source, "{attribute}p{} ", depth - 1).unwrap();
            for object in 0..20 {
                let separator = if object == 19 { ";\n" } else { ", " };
                write!(source, "a{line}_{object}{separator}").unwrap();
            }
        }
        source
    }

    /// Each declarator of a declaration asked whether its type reaches a
    /// function for a calling convention by walking the type's whole
    /// pointer chain, whatever the declaration wrote, which cost the square
    /// of the chain's depth: a 16,000-level chain of typedef'd pointers with
    /// 80,000 declarators took 9.4 s against 2.4 s before. Each type now
    /// knows it from its pointee, with or without an attribute list.
    #[test]
    fn typedef_pointer_chains_stay_linear() {
        for attribute in ["", "__attribute__((unused)) "] {
            for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
                assert_linear_within(
                    16_000,
                    |depth| pointer_chain_declarations(depth, attribute),
                    &[identity],
                    false,
                    Budget {
                        megabytes: 2000,
                        seconds:   HANG_GUARD,
                    },
                );
            }
        }
    }

    /// A typedef'd chain of `depth` pointers to `end` (a function type or
    /// `int`), then `uses` objects of its deepest type, each with a calling
    /// convention written `spelling` (`{}` stands for the convention).
    fn convention_chain_uses(depth: usize, uses: usize, end: &str, spelling: &str) -> String {
        let mut source = format!("typedef {end};\n");
        for level in 1..depth {
            writeln!(source, "typedef p{} *p{level};", level - 1).unwrap();
        }
        let written = spelling.replace("{}", "preserve_all");
        for object in 0..uses {
            writeln!(source, "p{} {written} a{object};", depth - 1).unwrap();
        }
        source
    }

    /// A convention written on an object of a deep typedef'd pointer chain
    /// cost each use time in the chain's depth where it reached a function
    /// at the end, rebuilding the chain (2,000 uses of a 16,000-level chain
    /// took 4.5 s against main's 0.36 s), and memory in its square where it
    /// reached none, spelling the type for Clang's "only applies to function
    /// types" a pointer at a time (1 GB for a 1,000-level chain). The chain
    /// is now rebuilt once per type and what is written on it, and the type
    /// spelled once, so both grow with the depth alone at a fixed number of
    /// uses, under both identities and in each spelling. A warning that is
    /// not given spelled the type all the same (12,000 levels and uses under
    /// `-w`: 10.5 s and 799 MB against main's 59 MB); it is now spelled only
    /// when given, so with the warning suppressed the cost grows with the
    /// input as the depth and the number of uses grow together. Printed, the
    /// warnings themselves grow with both, as Clang's do.
    #[test]
    fn conventions_on_typedef_pointer_chains_stay_linear() {
        for end in ["void p0(void)", "int p0"] {
            for spelling in ["__attribute__(({}))", "[[clang::{}]]"] {
                for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
                    let (_status, _messages) = assert_growth_linear(
                        32_000,
                        |depth| convention_chain_uses(depth, 500, end, spelling),
                        &[identity, "-std=gnu23"],
                        Budget {
                            megabytes: 2000,
                            seconds:   HANG_GUARD,
                        },
                    );
                }
            }
            for identity in ["--compiler-identity=clang", "--compiler-identity=gcc"] {
                for quiet in ["-w", "-Wno-ignored-attributes"] {
                    let (_status, _messages) = assert_growth_linear(
                        16_000,
                        |size| convention_chain_uses(size, size, end, "__attribute__(({}))"),
                        &[identity, quiet, "-std=gnu23"],
                        Budget {
                            megabytes: 2000,
                            seconds:   HANG_GUARD,
                        },
                    );
                }
            }
        }
    }

    /// GCC's check of each `fallthrough` statement looked for the end of
    /// the scope around it from the start of the `switch` body, so a
    /// `switch` of annotated cases cost the square of their number: 8 s for
    /// 30,000 cases, and no end in sight for 100,000.
    #[test]
    fn annotated_cases_stay_linear() {
        assert_linear_within(
            50_000,
            |count| {
                let mut source = String::from("void g(void);\nvoid f(int n) {\n switch (n) {\n");
                for index in 0..count {
                    writeln!(source, " case {index}: g(); __attribute__((fallthrough));").unwrap();
                }
                source.push_str(" default: g();\n }\n}\n");
                source
            },
            &["--compiler-identity=gcc", "-Wextra"],
            true,
            Budget {
                megabytes: 1500,
                seconds:   HANG_GUARD,
            },
        );
    }

    /// Each function with a `switch` was looked up among all the earlier
    /// ones, whether or not the fallthrough warning was on. The lookup is
    /// semantic analysis's, so no code is generated: CI's runner took more
    /// than a minute to generate the code of 100,000 functions.
    ///
    /// A time budget alone does not tell that lookup from a loaded machine:
    /// in a debug build on a 4-CPU machine, 100,000 functions took 11 s to
    /// 19 s with each identity, and 64 s to 68 s with the quadratic lookup,
    /// so a budget the linear version kept clear of under load let the
    /// quadratic one pass too. So the check is relative: the processor time
    /// of 50,000 functions with a `switch` against as many with an `if`,
    /// which waiting for a loaded machine does not inflate. With the lookup
    /// that took 1.16 to 1.33 times as long (5.1 s to 5.9 s against 4.4 s),
    /// and with the quadratic lookup 3.6 to 3.9 times (18 s to 20 s against
    /// 5 s to 5.3 s); the bound is twice, in either of two tries. The wall
    /// clock budget only stops a run that never ends.
    #[test]
    fn functions_with_a_switch_stay_linear() {
        let count = 50_000;
        let mut switches = String::new();
        let mut conditions = String::new();
        for index in 0..count {
            writeln!(
                switches,
                "void f{index}(int n) {{ switch (n) {{ case 0: break; }} }}"
            )
            .unwrap();
            writeln!(conditions, "void f{index}(int n) {{ if (n) {{ n = 0; }} }}").unwrap();
        }
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let args = [identity, "-fsyntax-only"];
            // A second measurement before failing, so that one disturbance
            // (a cold cache, memory pressure) is not taken for the lookup.
            let mut times = Vec::new();
            for _ in 0..2 {
                let reference = run_within(&conditions, &args, false, budget);
                let measured = run_within(&switches, &args, false, budget);
                if measured < reference * 2 {
                    break;
                }
                times.push((measured, reference));
            }
            assert!(
                times.len() < 2,
                "{identity}: {count} functions with a switch against as many with an if took \
                 {times:?}"
            );
        }
    }

    /// Under Clang's rules semantic analysis asks after each function
    /// whether the unit has an error, which counted every diagnostic queued
    /// so far, warnings included, so a unit of warned-about functions cost
    /// the product of the two: with one `-Wempty-body` warning in each of
    /// 25,000 functions, 58 s, against 4.5 s now, and 225 s against 9.4 s
    /// for 50,000. As for the switch lookup, the check is relative: the
    /// processor time of 20,000 such functions with their warnings against
    /// the same with `-w`. In a debug build that took 20 times as long with
    /// the quadratic count (26.6 s against 1.3 s) and 1.4 times as long now
    /// (1.95 s against 1.39 s), the warnings taking their printing; the
    /// bound is six times, in either of two tries.
    #[test]
    fn many_warnings_stay_linear() {
        let count = 20_000;
        let mut source = String::new();
        for index in 0..count {
            writeln!(source, "void f{index}(int n) {{ switch (n); }}").unwrap();
        }
        let budget = Budget {
            megabytes: 1000,
            seconds:   HANG_GUARD,
        };
        let warned = ["--compiler-identity=clang", "-fsyntax-only"];
        let quiet = ["--compiler-identity=clang", "-fsyntax-only", "-w"];
        let mut times = Vec::new();
        for _ in 0..2 {
            let reference = run_within(&source, &quiet, false, budget);
            let measured = run_within(&source, &warned, false, budget);
            if measured < reference * 6 {
                break;
            }
            times.push((measured, reference));
        }
        assert!(
            times.len() < 2,
            "{count} functions with a warning each against the same with -w took {times:?}"
        );
    }

    /// Rendering a diagnostic whose label spans the lines the parser skips
    /// rescanned every mark for each rendered line: about 15 s for 60,000
    /// lines. The check is relative, as for the switch lookup: the
    /// processor time of 60,000 lines against 15,000, which may be eight
    /// times, in either of two tries; the square would be sixteen.
    #[test]
    fn a_label_spanning_many_lines_renders_in_linear_time() {
        let budget = Budget {
            megabytes: 1000,
            seconds:   HANG_GUARD,
        };
        let render = |lines: usize| {
            let source = format!("int a = 1 2\n{}{}", "x\n".repeat(lines), ";\nint b;\n");
            let run = run_child(&source, &[], false, budget);
            assert!(
                libc::WIFEXITED(run.status) && libc::WEXITSTATUS(run.status) == 1,
                "status {:#x}\n{}",
                run.status,
                run.messages
            );
            assert!(
                run.messages.contains("1 error generated."),
                "{}",
                run.messages
            );
            run.processor
        };
        let mut times = Vec::new();
        for _ in 0..2 {
            let reference = render(15_000);
            let measured = render(60_000);
            eprintln!("60,000 skipped lines: {measured:?}; 15,000: {reference:?}");
            if measured < reference * 8 {
                break;
            }
            times.push((measured, reference));
        }
        assert!(
            times.len() < 2,
            "60,000 skipped lines against 15,000 took {times:?}"
        );
    }

    /// Each comment GCC takes for a `fallthrough` statement looked for the
    /// next token from where it is, so a run of them cost the square of
    /// its length: 2 s for 40,000 lines of `/* FALLTHRU */`, so 200 s for
    /// these 400,000.
    #[test]
    fn fallthrough_comments_stay_linear() {
        assert_linear_within(
            400_000,
            |count| {
                let mut source =
                    String::from("void g(void);\nvoid f(int n) {\n switch (n) {\n case 0: g();\n");
                for _ in 0..count {
                    source.push_str("/* FALLTHRU */\n");
                }
                source.push_str(" case 1: g();\n }\n}\n");
                source
            },
            &["--compiler-identity=gcc", "-Wextra"],
            true,
            Budget {
                megabytes: 1500,
                seconds:   HANG_GUARD,
            },
        );
    }

    /// The `-O0` walk that expands `always_inline` calls for the native back
    /// end split a block at each call by copying what followed it, and
    /// looked for each call from the top of the function, so a function of
    /// `n` calls, as code written with the x86 intrinsics is, cost `n`
    /// squared: 4,096 `_mm_add_epi32` calls took 4.9 s and 498 MiB where
    /// keeping the calls took 1.5 s and 285 MiB. The optimizer's inliner
    /// split blocks the same way: 32,768 calls took 52 s and 2.4 GiB with
    /// `--opt=bcc`. `-g` describes each copy's frame from the runs of its
    /// code, once per run. Each of these takes about 500 MiB or less and
    /// under 5 s in a debug build.
    ///
    /// The walk also read the whole caller again for each `always_inline`
    /// body it had calls of, so one function calling `n` different bodies
    /// cost `n` squared too: 16,000 one-line helpers took 25 s where
    /// keeping the calls took 5 s, and 32,768 take about 8 s now.
    #[test]
    fn always_inline_calls_stay_linear() {
        let budget = Budget {
            megabytes: 1200,
            seconds:   HANG_GUARD,
        };
        let calls = |count: usize| {
            let mut source = String::from(
                "static inline __attribute__((always_inline)) int add(int a, int b) { int sum = a \
                 + b; return sum; }\nint f(int a, int b) {\n",
            );
            for _ in 0..count {
                source.push_str(" a = add(a, b);\n");
            }
            source.push_str(" return a;\n}\n");
            source
        };
        for more in [&[][..], &["-g"], &["--opt=bcc"]] {
            let mut args = vec!["-O0", "--backend=native"];
            args.extend_from_slice(more);
            assert_linear_within(16_384, calls, &args, true, budget);
        }
        let distinct = |count: usize| {
            let mut distinct = String::new();
            for helper in 0..count {
                writeln!(
                    distinct,
                    "static inline __attribute__((always_inline)) unsigned f{helper}(unsigned x) \
                     {{ return x + {}u; }}",
                    helper + 1
                )
                .unwrap();
            }
            distinct.push_str("unsigned f(unsigned x) {\n");
            for helper in 0..count {
                writeln!(distinct, " x = f{helper}(x);").unwrap();
            }
            distinct.push_str(" return x;\n}\n");
            distinct
        };
        assert_linear_within(16_384, distinct, &["-O0", "--backend=native"], true, budget);
    }

    /// Each block asked whether the blocks nested in it may fall through,
    /// and each scope that ends in a `finally` walked into the scopes in it
    /// for its last statement, so nested blocks cost the square of their
    /// depth: 15 s for 32,000 blocks under `-Wextra`, against 0.8 s for
    /// 100,000 with the warning off. Each block here declares an array, so
    /// that its scope ends in a `finally`.
    #[test]
    fn nested_blocks_stay_linear() {
        for block in ["{ ", "{ int a[2]; (void)a; "] {
            assert_linear_within(
                50_000,
                |depth| {
                    format!(
                        "void f(int x) {{ switch (x) {{ case 0: {}return;{} case 1: break; }} }}\n",
                        block.repeat(depth),
                        "}".repeat(depth)
                    )
                },
                &[
                    "--compiler-identity=gcc",
                    "-Wextra",
                    "-Werror",
                    "--semantic-types",
                ],
                false,
                Budget {
                    megabytes: 2500,
                    seconds:   HANG_GUARD,
                },
            );
        }
    }

    /// GCC's check compared the operands of a conditional expression
    /// statement for equality, which asked each operation of an operand
    /// whether the rest of it had a side effect: 9.9 s for operands of
    /// 8,000 additions, against 0.31 s with the warning off. Conditional
    /// expressions nested in an operand are the other long shape.
    #[test]
    fn conditional_operands_stay_linear() {
        for shape in 0..3 {
            assert_linear_within(
                50_000,
                |count| {
                    let sum = vec!["v"; count].join(" + ");
                    let body = match shape {
                        | 0 => format!("(void)(die() ? ({sum}) : ({sum}));"),
                        | 1 => format!("(void)(c ? ({sum}) : ({sum}));"),
                        | _ => format!("{}g();", "c ? g() : ".repeat(count)),
                    };
                    format!(
                        "_Noreturn int die(void); void g(void); extern int c;
void f(int x, unsigned v)                  {{
 switch (x) {{
 case 0: {body}
 break;
 case 1: g();
 }}
}}
"
                    )
                },
                &["--compiler-identity=gcc", "-Wextra", "--semantic-types"],
                false,
                Budget {
                    megabytes: 2500,
                    seconds:   HANG_GUARD,
                },
            );
        }
    }

    /// GCC's condition folding asked each `&&` of a chain about the whole
    /// chain on its left, and an unrelated diagnostic pragma turned the
    /// check on: 9 s for 10,000 operands under `-Wall`. The semantic view
    /// runs the check (`-fsyntax-only` does not) without generating code,
    /// which takes more than linear time for such a chain on `main` too.
    #[test]
    fn long_conditions_stay_linear() {
        let source = |count: usize| {
            let mut source = String::from(
                "#pragma GCC diagnostic ignored \"-Wunused-variable\"\nextern int x;\nvoid f(int \
                 y) {\n switch (y) {\n case 0: if (x",
            );
            for _ in 1..count {
                source.push_str(" && x");
            }
            source.push_str(") break;\n case 1: ;\n }\n}\n");
            source
        };
        for warning in ["-Wall", "-Wextra"] {
            assert_linear_within(
                100_000,
                source,
                &["--compiler-identity=gcc", warning, "--semantic-types"],
                false,
                Budget {
                    megabytes: 2500,
                    seconds:   HANG_GUARD,
                },
            );
        }
    }

    /// A discarded value asks whether a call in it was declared
    /// `nodiscard`, and a deprecated name is asked about at each use: each
    /// must look at each expression once. A comma chain of 50,000 calls, a
    /// conditional nest of as many and a nest of as many casts, with the
    /// called function marked `nodiscard` and `deprecated` and its uses
    /// warned about, against the same unmarked, in processor time, which
    /// waiting for a loaded machine does not inflate; the bound is three
    /// times (the marked unit prints a few thousand warnings), in either of
    /// two tries.
    #[test]
    fn discarded_results_stay_linear() {
        let count = 50_000;
        let body = |marked: &str| {
            let mut source =
                format!("{marked} int f(void); int g(void); extern int c;\nvoid h(void) {{\n");
            source.push_str(&"g(), ".repeat(count));
            source.push_str("f();\n");
            source.push_str(&"c ? g() : ".repeat(count));
            source.push_str("f();\n");
            source.push_str(&"(int)".repeat(count));
            source.push_str("f();\n}\n");
            source
        };
        let marked = body("[[nodiscard, deprecated]]");
        let unmarked = body("");
        let budget = Budget {
            megabytes: 2500,
            seconds:   120,
        };
        for identity in ["--compiler-identity=gcc", "--compiler-identity=clang"] {
            let args = [identity, "-std=gnu23", "-fsyntax-only"];
            let mut times = Vec::new();
            for _ in 0..2 {
                let reference = run_within(&unmarked, &args, false, budget);
                let measured = run_within(&marked, &args, false, budget);
                if measured < reference * 3 {
                    break;
                }
                times.push((measured, reference));
            }
            assert!(
                times.len() < 2,
                "{identity}: marked chains and nests against unmarked ones took {times:?}"
            );
        }
    }

    /// Each object-size query's walk looked for a join's incoming edges in
    /// every block, and each run-time answer was inserted into its block's
    /// list one instruction at a time, so a function of `n` queries cost
    /// `n` squared: 8,000 took 60 s against 6 s for the same code reading
    /// its pointers instead. The check is relative, as for the switch
    /// lookup: the processor time of 4,000 blocks that each ask a static
    /// and a dynamic query of a pointer chosen between two members, against
    /// as many that read the pointers. In a debug build that took 7.3 times
    /// as long with the quadratic insertion (16.6 s against 2.3 s) and 1.6
    /// times as long now (3.75 s against 2.28 s); the bound is three times,
    /// in either of two tries.
    #[test]
    fn object_size_queries_stay_linear() {
        let count = 4_000;
        let head = "#include <stddef.h>\nstruct S { char a[4]; char b[12]; int n; };\nstruct S \
                    arr[64];\nsize_t sink;\nint main(int argc, char **argv) {\n int k = argc;\n";
        let mut queries = String::from(head);
        let mut reads = String::from(head);
        for index in 0..count {
            let pointer = format!(
                "(k & {}) ? arr[{}].b + {} : arr[k].a",
                index % 7,
                index % 64,
                index % 11
            );
            writeln!(
                queries,
                " {{ char *p = {pointer}; sink += __builtin_object_size(p, {}) + \
                 __builtin_dynamic_object_size(p + k, {}); }}",
                index % 4,
                (index + 1) % 4
            )
            .unwrap();
            writeln!(
                reads,
                " {{ char *p = {pointer}; sink += (size_t) p + (size_t) (p + k); }}"
            )
            .unwrap();
        }
        for source in [&mut queries, &mut reads] {
            source.push_str(" return 0;\n}\n");
        }
        let budget = Budget {
            megabytes: 1500,
            seconds:   120,
        };
        let args = ["--compiler-identity=gcc", "--opt=bcc", "--emit=ir"];
        let mut times = Vec::new();
        for _ in 0..2 {
            let reference = run_within(&reads, &args, false, budget);
            let measured = run_within(&queries, &args, false, budget);
            if measured < reference * 3 {
                break;
            }
            times.push((measured, reference));
        }
        assert!(
            times.len() < 2,
            "{count} blocks of object-size queries against as many reads took {times:?}"
        );
    }

    /// `alloc_size` calls add an `allocated` hint each, which every query
    /// reads like any other object: 4,000 blocks that each call such an
    /// allocator and ask a static and a dynamic query of its result,
    /// against as many that call it and read the pointer, take less than
    /// three times as long (bounded as [`object_size_queries_stay_linear`]).
    #[test]
    fn alloc_size_queries_stay_linear() {
        let count = 4_000;
        let head = "#include <stddef.h>\n__attribute__((alloc_size(1, 2))) void *grab(size_t, \
                    size_t);\nsize_t sink;\nint main(int argc, char **argv) {\n size_t k = argc;\n";
        let mut queries = String::from(head);
        let mut reads = String::from(head);
        for index in 0..count {
            let pointer = format!(
                "(char *) grab(k + {}, {}) + (k & {})",
                index % 13,
                index % 5 + 1,
                index % 3
            );
            writeln!(
                queries,
                " {{ char *p = {pointer}; sink += __builtin_object_size(p, {}) + \
                 __builtin_dynamic_object_size(p, {}); }}",
                index % 4,
                (index + 1) % 4
            )
            .unwrap();
            writeln!(reads, " {{ char *p = {pointer}; sink += (size_t) p; }}").unwrap();
        }
        for source in [&mut queries, &mut reads] {
            source.push_str(" return 0;\n}\n");
        }
        let budget = Budget {
            megabytes: 1500,
            seconds:   120,
        };
        let args = ["--compiler-identity=gcc", "--opt=bcc", "--emit=ir"];
        let mut times = Vec::new();
        for _ in 0..2 {
            let reference = run_within(&reads, &args, false, budget);
            let measured = run_within(&queries, &args, false, budget);
            if measured < reference * 3 {
                break;
            }
            times.push((measured, reference));
        }
        assert!(
            times.len() < 2,
            "{count} blocks of alloc_size queries against as many reads took {times:?}"
        );
    }

    /// `int p(void)(void)...` declares a function returning a function at
    /// each level: semantic analysis reported every level again, each
    /// diagnostic quoting the whole line, so 4,096 levels took 10 s and
    /// 1 GiB (found by the malformed-input sweep at 2^18 levels, past any
    /// cap). The suffixes are a loop, not nesting, so `--max-nesting-depth`
    /// does not bound them; one error per declarator is reported, as Clang
    /// reports, also where arrays alternate with the functions. The cost is
    /// linear in time and memory ([`assert_growth_linear`]): in a debug
    /// build, 32,768 levels peak at 104 MiB (81 MiB over an empty unit,
    /// against 22 MiB for 8,192), and 16,384 took over 3 GiB before; 65,536
    /// keep the quarter's run (37 ms) well above the compiler's start. The
    /// budget only stops a runaway.
    #[test]
    fn functions_returning_functions_report_once_in_linear_time() {
        // Functions returning functions, and functions and arrays of them
        // alternating.
        let source = |levels: usize| {
            format!(
                "int p{};\nint q{};\nint r{};\n",
                "(void)".repeat(levels),
                "(void)[1]".repeat(levels / 2),
                "[1](void)".repeat(levels / 2)
            )
        };
        let budget = Budget {
            megabytes: 1000,
            seconds:   HANG_GUARD,
        };
        let (status, messages) = assert_growth_linear(65_536, source, &["-fsyntax-only"], budget);
        assert!(
            libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 1,
            "{messages}"
        );
        assert_eq!(messages.matches("error:").count(), 3, "{messages}");
    }

    /// A `#pragma STDC FENV_ACCESS` or `#pragma pack` deep inside nested
    /// blocks or parentheses kept its place among the output tokens'
    /// provenance, which broke the order that lets each enclosing construct
    /// merge its tokens' ranges into one, so each copied its pieces: 8,000
    /// levels took 1.3 GiB (found by the malformed-input sweep in a program
    /// that includes itself from inside a block). The pragmas' places are
    /// now kept apart, and the cost is linear in time and memory
    /// ([`assert_growth_linear`]): in a debug build 16,000 levels peak at
    /// 195 MiB with the `FENV_ACCESS` pragma (303 MiB on CI's runner) and
    /// 93 MiB with `pack`, where 4,000 levels took 370 and 350 MiB before
    /// and 16,000 over 3 GiB. The sizes keep each quarter's run above 45 ms
    /// of processor time, and `pack`'s 128,000 parentheses stay below the
    /// default nesting limit (2^18). The budget only stops a runaway.
    #[test]
    fn pragmas_deep_in_nested_constructs_stay_linear() {
        let fenv = |levels: usize| {
            format!(
                "void f(void) {}\n#pragma STDC FENV_ACCESS ON\n{}\n",
                "{ ".repeat(levels),
                "}".repeat(levels)
            )
        };
        let pack = |levels: usize| {
            format!(
                "int x = {}\n#pragma pack(1)\n1{};\n",
                "(".repeat(levels),
                ")".repeat(levels)
            )
        };
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        let shapes: [(usize, &dyn Fn(usize) -> String); 2] = [(64_000, &fenv), (128_000, &pack)];
        for (size, source) in shapes {
            drop(assert_growth_linear(
                size,
                source,
                &["-fsyntax-only"],
                budget,
            ));
        }
    }

    /// A stray operand recovery skips, as `1` in `((x) 1)`, was left out of
    /// the source of the group, index or statement expression around it,
    /// whose tokens then no longer formed one range: its source was copied
    /// in pieces, and each enclosing construct copied that again, so 8,000
    /// nested parentheses took 660 MiB (found by the malformed-input sweep in
    /// a 50,000-parenthesis line). The recovered construct's source is now
    /// every token it read, and the cost is linear in time and memory
    /// ([`assert_growth_linear`]): in a debug build 16,000 levels peak at
    /// 109 MiB for `(` and `a[` (2.5 GiB and over 3 GiB before) and
    /// 351 MiB for `({`, whose statement expressions cost as much before.
    /// The sizes keep each quarter's run above 50 ms of processor time. The
    /// budget only stops a runaway.
    #[test]
    fn stray_operands_deep_in_nested_operands_stay_linear() {
        let shape = |open: &'static str, close: &'static str| {
            move |levels: usize| {
                format!(
                    "void g(void) {{ y = {}x{} 1{}; }}\n",
                    open.repeat(levels),
                    close,
                    close
                )
            }
        };
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        for (size, open, close) in [
            (128_000, "(", ")"),
            (64_000, "a[", "]"),
            (32_000, "({", ";})"),
        ] {
            drop(assert_growth_linear(
                size,
                shape(open, close),
                &["-fsyntax-only"],
                budget,
            ));
        }
    }

    /// A conditional whose second operand recovery cut short, as `(b`
    /// before a missing `:` in `(1 ? (b : ...))`, merged its operands'
    /// sources, which no longer formed one range: it copied its third
    /// operand, and the conditional nested in that operand had copied its
    /// own, so 1,000 levels took 114 MB, 2,000 336 MB and 4,000 1.2 GB; a
    /// call around each level (`g(1 ? a(b : ...))`) took 2.6 GB at 4,000.
    /// A recovered conditional's source is now its condition's and every
    /// token read since the `?`, and the cost is linear in time and memory
    /// ([`assert_growth_linear`]): in a debug build 16,000 levels peak at
    /// 317 MiB and 375 MiB, 4,000 at 103 MiB and 117 MiB. The budget only
    /// stops a runaway, which the quadratic version passed at 4,000 levels.
    #[test]
    fn recovered_conditionals_deep_in_nested_operands_stay_linear() {
        let shape = |open: &'static str| {
            move |levels: usize| {
                format!(
                    "void f(void) {{ x = {}c{}; }}\n",
                    open.repeat(levels),
                    ")".repeat(2 * levels)
                )
            }
        };
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        for open in ["(1 ? (b : ", "g(1 ? a(b : "] {
            let (status, messages) =
                assert_growth_linear(16_000, shape(open), &["-fsyntax-only"], budget);
            assert!(
                libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 1,
                "{open}: status {status:#x}"
            );
            assert!(messages.contains("errors generated."), "{open}");
        }
    }

    /// Clang's implicit conversion walk ranged each converted operand over
    /// its whole subtree, so nested assignments cost the square of their
    /// depth or worse: `i = (i = l + (i = l + ...))` took 0.75 s at 500
    /// levels and 115 s at 4,000 under the Clang identity's default flags,
    /// and a chain of assignments of mixed types 10.2 s at 4,000. Each
    /// operand's range and value are now computed once per full expression,
    /// and the cost is linear in time and memory ([`assert_growth_linear`]),
    /// with the family on and off.
    #[test]
    fn implicit_conversion_walks_stay_linear() {
        let nested = |levels: usize| {
            format!(
                "long l; int i;\nvoid f(void) {{ i = {}0{}; }}\n",
                "(i = l + ".repeat(levels),
                ")".repeat(levels)
            )
        };
        let chain = |count: usize| {
            let names = ["c", "s", "i", "l", "u", "f", "d"];
            let mut body = String::new();
            for index in 0..count {
                body.push_str(names[index % names.len()]);
                body.push_str(" = ");
            }
            format!(
                "char c; short s; int i; long l; unsigned u; float f; double d;\nvoid g(void) {{ \
                 {body}0; }}\n"
            )
        };
        let mixed = |levels: usize| {
            let operators = [" + (s * (", " - (u + (", " / (l - (", " & (c | ("];
            let mut open = String::new();
            for index in 0..levels {
                open.push('i');
                open.push_str(operators[index % operators.len()]);
            }
            format!(
                "char c; short s; int i; long l; unsigned u;\nvoid h(void) {{ s = {open}1{}; }}\n",
                "))".repeat(levels)
            )
        };
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        let shapes: [(usize, Shape<'_>); 3] =
            [(16_000, &nested), (64_000, &chain), (16_000, &mixed)];
        for (size, source) in shapes {
            for flags in [
                &[
                    "--compiler-identity=clang",
                    "--target=x86_64-unknown-linux-gnu",
                    "-fsyntax-only",
                ][..],
                &[
                    "--compiler-identity=clang",
                    "--target=x86_64-unknown-linux-gnu",
                    "-fsyntax-only",
                    "-Wconversion",
                ],
            ] {
                drop(assert_growth_linear(size, source, flags, budget));
            }
        }
    }

    /// A source of a given size.
    type Shape<'s> = &'s dyn Fn(usize) -> String;

    /// One huge function through the native back end, at `--opt=none` and
    /// `--opt=bcc`, with the in-process object writer, so no assembler runs.
    /// Three shapes once cost the square of their size there (debug build,
    /// `-S` at 16,000 statements against 4,000):
    ///
    /// - A `switch` whose cases each compute from the operand: coalescing
    ///   joined a copy in every case to the operand's interval and rebuilt the
    ///   rest of its range and use lists at each join (11.4 s against 1.4 s).
    /// - As many `case` labels on one statement: each label's block only jumps
    ///   to the next, and threading the jumps followed the chain from every
    ///   branch to it (5.4 s against 0.64 s).
    /// - Calls in one block: the peephole pass shifted the rest of the block
    ///   for every copy it combined into a `lea` (49 s for 64,000 against 4.5 s
    ///   for 16,000).
    ///
    /// Four times the size may cost four times as much, and the bound is
    /// eight times.
    #[test]
    fn huge_switches_stay_linear_in_the_native_back_end() {
        native_back_end_stays_linear(32_768, &["--opt=none", "--opt=bcc"], |count| {
            let mut source = String::from("int f(int a) {\n  int r = 0;\n  switch (a) {\n");
            for case in 0..count {
                writeln!(
                    source,
                    "  case {}: r = a * {}; break;",
                    case * 3,
                    case % 13 + 1
                )
                .unwrap();
            }
            source.push_str("  default: r = -1;\n  }\n  return r;\n}\n");
            source
        });
    }

    /// Many `case` labels on one statement in the native back end, as
    /// [`huge_switches_stay_linear_in_the_native_back_end`] describes.
    #[test]
    fn many_case_labels_stay_linear_in_the_native_back_end() {
        native_back_end_stays_linear(32_768, &["--opt=none", "--opt=bcc"], |count| {
            let mut source = String::from("int f(int x) {\n  switch (x) {\n");
            for case in 0..count {
                write!(source, "case {case}: ").unwrap();
            }
            source.push_str("return 1;\n  }\n  return 0;\n}\n");
            source
        });
    }

    /// Calls in one block in the native back end, as
    /// [`huge_switches_stay_linear_in_the_native_back_end`] describes. The
    /// optimizer leaves the block as it is, so one setting is enough for
    /// the largest input.
    #[test]
    fn many_calls_in_a_block_stay_linear_in_the_native_back_end() {
        native_back_end_stays_linear(65_536, &["--opt=none"], |count| {
            let mut source = String::from("int g(int);\nint f(int a) {\n");
            for call in 0..count {
                writeln!(source, "  a = g(a + {call}) ^ (a >> 3);").unwrap();
            }
            source.push_str("  return a;\n}\n");
            source
        });
    }

    /// Compiles `shape` at `size` through the native back end with the
    /// in-process object writer and each of `opts`, within
    /// [`assert_linear_within`]'s bound.
    fn native_back_end_stays_linear(size: usize, opts: &[&str], shape: impl Fn(usize) -> String) {
        let budget = Budget {
            megabytes: 2000,
            seconds:   HANG_GUARD,
        };
        for &opt in opts {
            let args = [
                "--target=x86_64-unknown-linux-gnu",
                "-nostdlibinc",
                "--backend=native",
                "--native-object",
                opt,
            ];
            assert_linear_within(size, &shape, &args, true, budget);
        }
    }

    /// A `switch` with many cases in the WebAssembly back end: each case
    /// looked for its edge among every distinct edge twice, once to list
    /// the edges and once to emit the selection, and a dense table looked
    /// for each value among every case. In a debug build 16,384 cases took
    /// 10 s against 0.9 s for 4,096
    /// (`docs/research/wasm-arm-triage-2026-12-19.md`).
    #[test]
    fn huge_switches_stay_linear_in_the_webassembly_back_end() {
        let budget = Budget {
            megabytes: 2000,
            seconds:   HANG_GUARD,
        };
        let switch = |count: usize| {
            let mut source = String::from("int f(int a) {\n  int r = 0;\n  switch (a) {\n");
            for case in 0..count {
                writeln!(
                    source,
                    "  case {}: r = a * {}; break;",
                    case * 3,
                    case % 13 + 1
                )
                .unwrap();
            }
            source.push_str("  default: r = -1;\n  }\n  return r;\n}\n");
            source
        };
        let labels = |count: usize| {
            let mut source = String::from("int f(int x) {\n  switch (x) {\n");
            for case in 0..count {
                write!(source, "case {case}: ").unwrap();
            }
            source.push_str("return 1;\n  }\n  return 0;\n}\n");
            source
        };
        let shapes: [(&str, Shape<'_>); 2] = [("switch", &switch), ("case labels", &labels)];
        for (name, shape) in shapes {
            for opt in ["--opt=none", "--opt=bcc"] {
                let args = [
                    "--target=wasm32-unknown-unknown",
                    "-nostdlibinc",
                    "--emit=wasm",
                    opt,
                ];
                eprintln!("{name}:");
                assert_linear_within(16_384, shape, &args, false, budget);
            }
        }
    }

    /// Attributes nested in each other's operands, as in
    /// `__attribute__((aligned(sizeof(int __attribute__((aligned(...)))))))`,
    /// cost the square of their depth three times over: semantic analysis
    /// read each attribute list's tokens, which hold every list nested in
    /// it, once per pass, and copied each list's arguments into its scratch
    /// arena; and the parser read each `sizeof (type-name)` to its end to
    /// tell it from a compound literal. In a debug build 1,024 levels took
    /// 3.4 s and 220 MiB against 0.24 s and 35 MiB for 256, and 4,096 levels
    /// more than 3 GiB. Many attributes in one list cost the square of
    /// their number too: each operand looked for its attribute from the
    /// start of the list (35 s for 10,000 attributes against 2.4 s for
    /// 2,500), and the alignment of each `aligned` was then looked up from
    /// the start of the list's operands: 128,000 attributes took 9.4 times
    /// the processor time of 32,000 (2.87 s against 0.31 s), and take 3.3
    /// times now. The time and peak are bounded by [`assert_growth_linear`].
    #[test]
    fn nested_and_listed_attributes_stay_linear() {
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        let args = [
            "--target=x86_64-unknown-linux-gnu",
            "-nostdlibinc",
            "-fsyntax-only",
        ];
        let nested_around = |leaf: &'static str| {
            move |depth: usize| {
                let mut source = String::from("int value __attribute__((aligned(");
                source.push_str(&"sizeof(int __attribute__((aligned(".repeat(depth));
                source.push_str(leaf);
                source.push_str(&"))))".repeat(depth));
                source.push_str("))); int following;\n");
                source
            }
        };
        let nested = nested_around("8");
        // The parser's scan for the end of each type name once read the
        // whole of a group holding a brace again at every level.
        let compound = nested_around("sizeof((int){8})");
        let listed = |count: usize| {
            let mut source = String::from("int value __attribute__((");
            for index in 0..count {
                if index > 0 {
                    source.push_str(", ");
                }
                source.push_str(if index % 2 == 0 {
                    "aligned(8)"
                } else {
                    "unused"
                });
            }
            source.push_str("));\n");
            source
        };
        let shapes: [(&str, usize, Shape<'_>); 3] = [
            ("nested", 16_384, &nested),
            ("nested around a compound literal", 16_384, &compound),
            ("listed", 192_000, &listed),
        ];
        for (name, size, shape) in shapes {
            eprintln!("{name}:");
            // The quarter is the reference: it must compile too.
            _ = run_within(&shape(size / 4), &args, false, budget);
            let (status, messages) = assert_growth_linear(size, shape, &args, budget);
            assert!(
                libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0 && messages.is_empty(),
                "{name}: status {status:#x}\n{messages}"
            );
        }
    }

    /// The interpreter kept each byte of a program's data as a 12-byte
    /// cell (the byte, its tag and an 8-byte pointer provenance), so 16 MiB
    /// of static data peaked 192 MiB above a program with none, 12.0 bytes
    /// per byte in a debug build. The byte and its tag are now arrays of
    /// their own and an object gets a provenance array only once it holds
    /// a pointer, so the same data commits 2.24 bytes per byte. The bound
    /// is four; the committed peak repeats exactly, so one run of each
    /// tells it.
    #[test]
    fn interpreted_data_costs_few_bytes_per_byte() {
        let budget = Budget {
            megabytes: 1500,
            seconds:   HANG_GUARD,
        };
        let program = |bytes: u64| {
            format!(
                "static unsigned char buffer[{bytes}u];\nint main(void) {{\n  unsigned long sum = \
                 0;\n  for (unsigned long i = 0; i < sizeof buffer; i += 4096) {{\n    buffer[i] \
                 = (unsigned char)i;\n    sum += buffer[i];\n  }}\n  return sum != 0;\n}}\n"
            )
        };
        let args = [
            "--target=x86_64-unknown-linux-gnu",
            "-nostdlibinc",
            "--interpret",
        ];
        let data = 16_u64 << 20;
        // A program the interpreter refuses would commit little too, so
        // both must run to their end.
        let [empty, full] = [program(4096), program(data)].map(|source| {
            let run = run_child(&source, &args, false, budget);
            assert!(
                libc::WIFEXITED(run.status) && libc::WEXITSTATUS(run.status) == 0,
                "status {:#x}\n{}",
                run.status,
                run.messages
            );
            run.committed
        });
        let per_byte = full.saturating_sub(empty) * 100 / data;
        eprintln!(
            "{}.{:02} committed bytes per byte of data",
            per_byte / 100,
            per_byte % 100
        );
        assert!(
            per_byte <= 400,
            "the interpreter committed {}.{:02} bytes above an empty program per byte of data",
            per_byte / 100,
            per_byte % 100
        );
    }

    /// The test binaries keep transparent huge pages out of their processes
    /// (`tests/support/huge_pages.rs`), so this test and
    /// [`small_compilations_ask_for_no_huge_pages`] run the compiler as
    /// users do, with them allowed. An arena region asks for huge pages
    /// only once it needs more than 8 MiB (`vm::HUGE_PAGES_AFTER`):
    /// the region holding a 4 MiB source is not advised, the one holding a
    /// 12 MiB source is, and is eligible for them; the same with them
    /// refused is the control. The compiler reads its source from a pipe
    /// this test keeps open, which holds it after the region's commits for
    /// `/proc/<pid>/smaps` to be read. Whether the kernel then backs the
    /// region with huge pages depends on its free memory, so that is only
    /// reported. A host whose kernel offers no huge pages skips, and says so.
    #[test]
    fn arena_regions_are_eligible_for_huge_pages() {
        if !huge_pages_offered() {
            return;
        }
        // A comment lexes fast in any build, so the sources are large but
        // their compilations short.
        let source = |bytes: usize| {
            let mut source = String::from("int v;\n/*");
            source.extend(std::iter::repeat_n(' ', bytes));
            source.push_str("*/\n");
            source
        };
        let small = held_source_region(&source(4 << 20), true);
        let allowed = held_source_region(&source(12 << 20), true);
        let refused = held_source_region(&source(12 << 20), false);
        eprintln!("4 MiB: {small:?}; 12 MiB allowed: {allowed:?}; refused: {refused:?}");
        assert!(
            !small.advised,
            "the region holding a 4 MiB source asked for huge pages: {small:?}"
        );
        if allowed.eligible.is_none() {
            eprintln!("skipping: this kernel's smaps report no THPeligible field");
            return;
        }
        assert!(
            allowed.advised && allowed.eligible == Some(true),
            "with huge pages allowed the source's region was not eligible: {allowed:?}"
        );
        eprintln!(
            "the kernel backed {} KiB of the region with huge pages",
            allowed.huge_kibs
        );
        assert!(
            refused.eligible == Some(false),
            "with huge pages refused the source's region stayed eligible: {refused:?}"
        );
    }

    /// A small compilation asks for no huge pages in any phase. Stopped as
    /// it writes the preprocessed text, the IR, or the assembly of either
    /// back end, with the regions of the phases before live, the compiler
    /// has advised no mapping as huge pages (the `hg` flag in smaps): a
    /// region asking for them as soon as it was reserved made each
    /// compilation of a small file fault in a 2 MiB page per region. The
    /// huge pages it holds are only reported, since the kernel decides them.
    #[test]
    fn small_compilations_ask_for_no_huge_pages() {
        if !huge_pages_offered() {
            return;
        }
        let scratch = Scratch::new();
        let input = scratch.0.join("input.c");
        let mut source = String::from(concat!(
            "#include <stddef.h>\n",
            "static int square(int x) { return x * x; }\n",
            "int sum_squares(const int *values, size_t count)\n",
            "{\n",
            "    int total = 0;\n",
            "    for (size_t i = 0; i < count; i++)\n",
            "        if (values[i] > 0)\n",
            "            total += square(values[i]);\n",
            "    return total;\n",
            "}\n",
        ));
        // Enough definitions that every mode writes more than the output
        // pipe holds (`stopped_at_output`).
        for index in 0..400 {
            writeln!(source, "int defined_{index} = {index};").unwrap();
        }
        fs::write(&input, source).unwrap();
        for args in [
            &["-E"][..],
            &["--emit=ir"],
            &["-S", "-o", "-"],
            &["-S", "--backend=native", "-o", "-"],
        ] {
            let Some((advised, huge_kibs)) = stopped_at_output(&input, args) else {
                continue;
            };
            // Only the advice is bcc's: a kernel that backs memory with
            // huge pages unasked (`enabled=always`) may give some to
            // mappings bcc never advised, such as the C library's heap.
            eprintln!("{args:?}: {advised} mappings advised, {huge_kibs} KiB in huge pages");
            assert_eq!(
                advised, 0,
                "{args:?}: a small compilation advised mappings as huge pages"
            );
        }
    }

    /// Whether this kernel offers transparent huge pages to a process that
    /// asks and shows the advice in `/proc/<pid>/smaps` (`VmFlags`); a test
    /// on a host where it does not says so and passes.
    fn huge_pages_offered() -> bool {
        let setting =
            fs::read_to_string("/sys/kernel/mm/transparent_hugepage/enabled").unwrap_or_default();
        if !setting.contains("[always]") && !setting.contains("[madvise]") {
            eprintln!("skipping: transparent huge pages are off on this host ({setting:?})");
            return false;
        }
        let smaps = fs::read_to_string("/proc/self/smaps").unwrap_or_default();
        if !smaps.lines().any(|line| line.starts_with("VmFlags:")) {
            eprintln!("skipping: this kernel's smaps report no VmFlags");
            return false;
        }
        true
    }

    /// How long a huge-page test waits for the compiler to reach the point
    /// it stops it at, a small compilation or the reading of a source: far
    /// more than either takes, and far less than the suite's time limit.
    const PAUSE_GUARD: Duration = Duration::from_secs(30);

    /// Sets the child's transparent huge pages to `allowed` before it
    /// executes the compiler; a kernel that refuses fails the spawn.
    fn allow_huge_pages(command: &mut Command, allowed: bool) {
        let disable = libc::c_ulong::from(!allowed);
        let switch = move || {
            // SAFETY: `PR_SET_THP_DISABLE` takes integer arguments only.
            if unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, disable, 0, 0, 0) } == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        };
        // SAFETY: the hook calls only `prctl`, which is async-signal-safe
        // and touches no memory of the forked child.
        unsafe {
            _ = command.pre_exec(switch);
        }
    }

    /// Runs the compiler on `input` with `args` and huge pages allowed, its
    /// standard output a pipe of one page that this test does not read
    /// until it has looked: the compiler writes more than a page, so once
    /// its first bytes arrive it is writing its output and cannot finish,
    /// with every region of the phases before it live. Returns how many of
    /// its mappings were advised as huge pages (`hg`) and the KiB it held in
    /// them then, or `None`, and says so, where the kernel keeps a larger
    /// pipe or the compiler writes nothing within [`PAUSE_GUARD`]. The
    /// compilation must succeed.
    fn stopped_at_output(input: &std::path::Path, args: &[&str]) -> Option<(usize, u64)> {
        use std::{
            io::Read as _,
            os::fd::AsRawFd as _,
        };

        let (read, write) = one_page_pipe()?;
        let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
        _ = command
            .args(args)
            .arg(input)
            .stdout(Stdio::from(write))
            .stderr(Stdio::piped());
        allow_huge_pages(&mut command, true);
        let mut child = command.spawn().unwrap();
        // The command's copy of the write end goes with it, so the pipe
        // ends when the child exits.
        drop(command);
        let start = Instant::now();
        while pipe_bytes(read.as_raw_fd()) == 0 {
            if let Some(status) = child.try_wait().unwrap() {
                panic!("{args:?}: the compiler exited ({status:?}) before writing its output");
            }
            if start.elapsed() > PAUSE_GUARD {
                drop(child.kill());
                drop(child.wait());
                eprintln!(
                    "skipping {args:?}: the compiler wrote nothing to its output pipe in \
                     {PAUSE_GUARD:?}"
                );
                return None;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let smaps = fs::read_to_string(format!("/proc/{}/smaps", child.id())).unwrap();
        assert!(
            child.try_wait().unwrap().is_none(),
            "{args:?}: the compiler finished with its output unread"
        );
        let mut advised = 0;
        let mut huge_kibs = 0;
        for line in smaps.lines() {
            if let Some(flags) = line.strip_prefix("VmFlags:") {
                advised += usize::from(flags.split_whitespace().any(|flag| flag == "hg"));
            } else if let Some(kibs) = line.strip_prefix("AnonHugePages:") {
                huge_kibs += kibs
                    .split_whitespace()
                    .next()
                    .and_then(|kibs| kibs.parse::<u64>().ok())
                    .unwrap_or(0);
            }
        }
        let mut output = Vec::new();
        _ = fs::File::from(read).read_to_end(&mut output).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(
            result.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            output.len() > 4096,
            "{args:?}: the compiler wrote only {} bytes, which the pipe holds",
            output.len()
        );
        Some((advised, huge_kibs))
    }

    /// An empty pipe that holds one page of 4 KiB, its read and write ends;
    /// `None`, and says so, where the kernel keeps a larger buffer.
    fn one_page_pipe() -> Option<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
        use std::os::fd::{
            AsRawFd as _,
            FromRawFd as _,
            OwnedFd,
        };

        let mut fds = [0; 2];
        // SAFETY: `fds` has room for the two descriptors pipe2 writes.
        let piped = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
        assert_eq!(piped, 0, "{}", std::io::Error::last_os_error());
        let [read, write] = fds.map(|fd| {
            // SAFETY: pipe2 succeeded, so both are open descriptors that
            // only this function owns, and each is taken once.
            unsafe { OwnedFd::from_raw_fd(fd) }
        });
        // SAFETY: F_SETPIPE_SZ takes an integer argument.
        let capacity = unsafe { libc::fcntl(write.as_raw_fd(), libc::F_SETPIPE_SZ, 4096) };
        if capacity != 4096 {
            eprintln!("skipping: the kernel keeps a pipe of {capacity} bytes, not one page");
            return None;
        }
        Some((read, write))
    }

    /// The bytes waiting in the pipe whose read end is `fd` (`FIONREAD`).
    fn pipe_bytes(fd: std::os::fd::RawFd) -> usize {
        let mut bytes: libc::c_int = 0;
        // SAFETY: FIONREAD writes one int through the pointer.
        let status = unsafe { libc::ioctl(fd, libc::FIONREAD, &raw mut bytes) };
        assert_eq!(status, 0, "{}", std::io::Error::last_os_error());
        usize::try_from(bytes).unwrap()
    }

    /// What `/proc/<pid>/smaps` says of the arena region holding the
    /// source: whether bcc advised any of it as huge pages (`hg`), whether
    /// the advised part may take them (`None` where smaps has no
    /// `THPeligible` field), the KiB it holds in them, and the bytes of its
    /// largest mapping.
    #[derive(Debug, Clone, Copy)]
    struct HugePages {
        advised:        bool,
        eligible:       Option<bool>,
        huge_kibs:      u64,
        resident_bytes: u64,
    }

    /// Runs the compiler on `source` from a pipe, with transparent huge
    /// pages allowed or not, and returns what smaps says of the arena region
    /// holding the source while the compiler still waits for the end of its
    /// input. The compilation must succeed.
    fn held_source_region(source: &str, allowed: bool) -> HugePages {
        use std::io::Write as _;

        let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
        _ = command
            .args(["-fsyntax-only", "-w", "-x", "c", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        allow_huge_pages(&mut command, allowed);
        let mut child = command.spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(source.as_bytes()).unwrap();
        let smaps = format!("/proc/{}/smaps", child.id());
        let start = Instant::now();
        // The compiler has read all but what the pipe still buffers.
        let read = u64::try_from(source.len().saturating_sub(256 << 10)).unwrap();
        let region = loop {
            let text = fs::read_to_string(&smaps).unwrap_or_default();
            if let Some(region) = arena_region(&text, read)
                && (region.advised || region.resident_bytes >= read)
            {
                break region;
            }
            if let Some(status) = child.try_wait().unwrap() {
                panic!("the compiler exited with {status:?} before reading its input");
            }
            assert!(
                start.elapsed() < PAUSE_GUARD,
                "no arena region holding the source appeared in {smaps} within {PAUSE_GUARD:?}"
            );
            thread::sleep(Duration::from_millis(10));
        };
        drop(input);
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        region
    }

    /// The arena regions in `smaps`: its mappings reserved without commit
    /// charge (`nr`), as bcc reserves its regions. A region that has asked
    /// for huge pages is two writable mappings, its ordinary first pages and
    /// the advised rest; what this reports of advice and eligibility comes
    /// from the advised mappings, and its size from the largest mapping.
    /// `None` until some region holds at least 2 MiB, or `bytes` if less.
    fn arena_region(smaps: &str, bytes: u64) -> Option<HugePages> {
        let field = |lines: &[&str], name: &str| {
            lines.iter().find_map(|line| {
                line.strip_prefix(name)?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        };
        let flags = |lines: &[&str], flag: &str| {
            lines
                .last()
                .and_then(|line| line.strip_prefix("VmFlags:"))
                .is_some_and(|flags| flags.split_whitespace().any(|name| name == flag))
        };
        let lines: Vec<&str> = smaps.lines().collect();
        let regions: Vec<&[&str]> = lines
            .split_inclusive(|line| line.starts_with("VmFlags:"))
            .filter(|mapping| flags(mapping, "nr"))
            .collect();
        let resident_bytes = regions
            .iter()
            .map(|mapping| field(mapping, "Rss:").unwrap_or(0) * 1024)
            .max()?;
        if resident_bytes < bytes.min(2 << 20) {
            return None;
        }
        let advised: Vec<&&[&str]> = regions
            .iter()
            .filter(|mapping| flags(mapping, "hg"))
            .collect();
        Some(HugePages {
            advised: !advised.is_empty(),
            eligible: advised
                .iter()
                .map(|mapping| field(mapping, "THPeligible:").map(|eligible| eligible == 1))
                .reduce(|all, each| all.zip(each).map(|(all, each)| all && each))
                .unwrap_or(Some(false)),
            huge_kibs: regions
                .iter()
                .map(|mapping| field(mapping, "AnonHugePages:").unwrap_or(0))
                .sum(),
            resident_bytes,
        })
    }
}
