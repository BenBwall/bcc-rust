//! The GCC and Clang personalities. bcc's own command line already takes
//! most GCC options in GCC's spelling, so these pass those through, answer
//! the driver queries, drop the options the compiler knows that cannot
//! change the program, refuse those that would (`unimplemented.rs`),
//! diagnose unknown ones as the compiler does, and add the
//! compiler's defaults: its identity and diagnostic format, the host's
//! target and system headers, and `-o a.out` when the command links.
//! `@FILE` arguments are read first (`gnu/response_files.rs`).

mod response_files;

use std::{
    ffi::{
        OsStr,
        OsString,
    },
    fmt::Write as _,
    path::{
        Path,
        PathBuf,
    },
};

use self::response_files::ResponseFileError;
use super::{
    Invocation,
    MainError,
    Personality,
    Plan,
    Step,
    TemporaryDirectory,
    host_target,
    icx,
    inlining::ClangInlining,
    known::{
        self,
        ClangIgnored,
        Compiler,
        clang_ignored,
        knows,
        knows_exactly,
    },
    target_named,
    unimplemented::{
        Treatment,
        treatment,
    },
    unwind_tables::{
        Driver,
        UnwindTables,
    },
    version,
    zig,
};
use crate::{
    cli::{
        arguments::{
            implements_language_option,
            is_diagnostic_presentation,
            is_hardening_option,
            is_protection_option,
            is_sanitizer_option,
        },
        driver::{
            InputKind,
            kind,
            kind_of_language,
        },
    },
    target::{
        Target,
        UNKNOWN_VECTOR_ABI,
        X86Features,
        sanitizers::{
            ListKind,
            Named,
            SanitizerOption,
            UbChecks,
            UndefinedSanitizer,
        },
    },
};

/// Translates a GCC or Clang command line.
pub(super) fn plan(invocation: &Invocation) -> Result<Plan, MainError> {
    let compiler = if invocation.personality == Personality::Gcc {
        Compiler::Gcc
    } else {
        Compiler::Clang
    };
    let expanded = expand_response_files(invocation, &invocation.arguments, compiler)?;
    plan_translated(invocation, &expanded, Front::None)
}

/// The driver in front of the Clang personality, which reads its own
/// options first and gives Clang its defaults.
#[derive(Clone, Copy)]
pub(super) enum Front<'a> {
    /// None: GCC's or Clang's own command line.
    None,
    /// zig cc, with what zig gives Clang.
    Zig(&'a zig::Defaults),
    /// Intel's icx, with what its driver gives Clang.
    Icx(&'a icx::Defaults),
}

/// `arguments` with each `@FILE` replaced by the arguments it holds, or the
/// driver's error.
pub(super) fn expand_response_files(
    invocation: &Invocation,
    arguments: &[OsString],
    compiler: Compiler,
) -> Result<Vec<OsString>, MainError> {
    match response_files::expand(arguments, compiler) {
        | Ok(arguments) => Ok(arguments),
        | Err(ResponseFileError::TooMany) => {
            invocation.error(format_args!("too many @-files encountered"));
            Err(MainError::Reported(1))
        },
        | Err(ResponseFileError::GccDirectory) => {
            invocation.error(format_args!("@-file refers to a directory"));
            Err(MainError::Reported(1))
        },
        | Err(ResponseFileError::ClangDirectory(file)) => {
            // LLVM's own words, misprint included.
            super::print(
                &format!(
                    "cannot not open file '{}': Is a directory\n",
                    file.display()
                ),
                true,
            );
            Err(MainError::Reported(1))
        },
        | Err(ResponseFileError::Recursive(file)) => {
            // LLVM's own words, before the driver exists to name itself.
            super::print(
                &format!("recursive expansion of: '{}'\n", file.display()),
                true,
            );
            Err(MainError::Reported(1))
        },
    }
}

/// Translates the expanded GCC or Clang command line `expanded`. Under
/// zig cc and icx, `front` holds what the driver in front gives Clang
/// beside the options it passed on, which are `expanded`.
pub(super) fn plan_translated(
    invocation: &Invocation,
    expanded: &[OsString],
    front: Front<'_>,
) -> Result<Plan, MainError> {
    let (zig, icx) = match front {
        | Front::None => (None, None),
        | Front::Zig(zig) => (Some(zig), None),
        | Front::Icx(icx) => (None, Some(icx)),
    };
    let personality = invocation.personality;
    let compiler = if personality == Personality::Gcc {
        Compiler::Gcc
    } else {
        Compiler::Clang
    };
    let mut state = State {
        invocation,
        compiler,
        zig,
        icx,
        out: Vec::new(),
        errors: icx.map_or(0, |icx| icx.reported),
        target: zig.map_or(invocation.target, |zig| Some(zig.target)),
        sysroot: None,
        stages: Vec::new(),
        syntax_only: false,
        emit_llvm: false,
        outputs: Vec::new(),
        inputs: Vec::new(),
        language: None,
        warning_options: Vec::new(),
        verbose: false,
        dry_run: false,
        machine: Vec::new(),
        x86_options: Vec::new(),
        position: 0,
        ofast: Ofast::Absent,
        ofast_at: Vec::new(),
        eval_method: false,
        fp_model: None,
        basic_complex: None,
        inlining: ClangInlining::default(),
        overrides: Vec::new(),
        ofast_models: Vec::new(),
        positions: Vec::new(),
        pie_overridden: false,
        pie_unused: false,
        linker_words: Vec::new(),
        queries: Vec::new(),
        save_temps: None,
        dependency_mode: None,
        dependency_file: None,
        preprocessor_dependency_file: false,
        unrecognized: Vec::new(),
        compiler_option_errors: Vec::new(),
        bad_standard: None,
        exceptions: false,
        non_call_exceptions: false,
        linker: None,
        other_languages: Vec::new(),
        ignored: Vec::new(),
    };
    let mut arguments = expanded.iter().map(OsString::as_os_str);
    while let Some(argument) = arguments.next() {
        state.position += 1;
        if let Some(query) = state.argument(argument, &mut arguments) {
            return Ok(query);
        }
    }
    if let Some(mode) = state.dependency_mode.take() {
        state.out.push(mode);
    }
    if let Some(file) = state.dependency_file.take() {
        state.out.extend(["-MF".into(), file]);
    }
    if let Some(option) = state.inlining.option() {
        state.out.push(option.into());
    }
    // GCC reports the options it does not recognize once it has read the
    // whole command line, after its other complaints.
    for option in std::mem::take(&mut state.unrecognized) {
        state.error(format_args!("unrecognized command-line option '{option}'"));
    }
    // Intel's driver remarks on a debug option that turns optimization off,
    // even before answering a query, and then checks its own options'
    // values.
    if let Some(icx) = icx {
        if let Some(option) = &icx.remark {
            super::print(
                &format!(
                    "{}: remark: {}\n",
                    invocation.name,
                    icx::Defaults::remark_text(option, "-O0")
                ),
                true,
            );
        }
        for message in &icx.errors {
            state.error(format_args!("{message}"));
        }
    }
    // Either compiler answers the query that ranks first in its own order,
    // the last of equals, wherever it stands, and leaves the inputs alone.
    // Clang's status counts its driver's errors; GCC's counts none.
    if let Some(query) = state
        .queries
        .iter()
        .rev()
        .min_by_key(|query| query.rank(compiler))
    {
        // Clang's driver refuses the version zig's query gives glibc, and
        // still answers.
        if let Some(zig) = zig
            && matches!(query, Query::DumpMachine | Query::Triple)
            && let Some(message) = zig.machine_error()
        {
            state.errors += 1;
            invocation.error(format_args!("{message}"));
        }
        let text = state.answer(query);
        if compiler == Compiler::Clang && state.errors != 0 {
            super::print(&text, false);
            return Err(MainError::Reported(1));
        }
        return Ok(Plan::print(text));
    }
    // Clang reads every `-Ofast` as `-ffast-math` where it stands when the
    // last `-O` option is an `-Ofast`, and every `-ffp-model=` but
    // `aggressive` then as its default semantics (`-fno-fast-math`), wherever
    // it stands; otherwise an `-Ofast` is a level alone, and the models
    // stand. `-O3` fills a slot that changes nothing.
    if state.ofast == Ofast::Last {
        for index in std::mem::take(&mut state.ofast_models) {
            state.out[index] = "-fno-fast-math".into();
            state.out[index + 1] = "-O3".into();
        }
    } else {
        for index in std::mem::take(&mut state.ofast_at) {
            state.out[index] = "-O3".into();
        }
    }
    // Clang refuses an evaluation method beside the options that let the
    // operations be rearranged, in its own words and order.
    if state.eval_method {
        let options: Vec<&str> = state
            .out
            .iter()
            .filter_map(|option| option.to_str())
            .collect();
        let [reassociate, reciprocal, approximate] =
            crate::cli::arguments::eval_method_conflicts(options);
        for (conflict, name) in [
            (approximate, "fapprox-func"),
            (reassociate, "mreassociate"),
            (reciprocal, "freciprocal"),
        ] {
            if conflict {
                state.errors += 1;
                super::frontend_error(format_args!(
                    "option 'ffp-eval-method' cannot be used with option '{name}'"
                ));
            }
        }
    }
    if state.ofast != Ofast::Absent {
        state.clang_warning(
            "deprecated-ofast",
            format_args!(
                "argument '-Ofast' is deprecated; use '-O3' to enable only conforming \
                 optimizations, or consult the documentation for the same behavior"
            ),
        );
        // Intel's Clang reports the complex range its default model
        // implied.
        if icx.is_some() && state.fp_model.is_none() {
            state.clang_warning(
                "overriding-complex-range",
                format_args!(
                    "'-Ofast' sets complex range to \"basic\" overriding the setting of \
                     \"promoted\" that was implied by '-ffp-model=fast'"
                ),
            );
        }
    }
    // Clang's driver reports the floating-point models a later option
    // overrides, after `-Ofast`'s deprecation; a final `-Ofast` overrides
    // every model but `aggressive`.
    if state.ofast == Ofast::Last
        && let Some(model) = state.fp_model
        && model != "aggressive"
    {
        state.overrides.push((
            "overriding-option",
            format!("overriding '-ffp-model={model}' option with '-Ofast'"),
        ));
    }
    for (group, message) in std::mem::take(&mut state.overrides) {
        state.clang_warning(group, format_args!("{message}"));
    }
    state.read_emit_llvm();
    let target = state.target.unwrap_or_else(|| host_target(personality));
    let machine = state.machine_options(target, personality);
    state.check_inputs();
    state.warn_ignored();
    let jobs = state.jobs();
    // Clang's compiler validates the last `-std=` for each C source, so a
    // driver error that stops the compilation, or `-###`, hides it.
    if let Some(option) = &state.bad_standard
        && state.errors == 0
        && !state.dry_run
    {
        let value = &option["-std=".len()..];
        let message = format!(
            "error: invalid value '{value}' in '{option}'\n{}\n",
            crate::cli::arguments::STANDARD_NOTES.trim_end()
        );
        for input in &state.inputs {
            if !input.dropped && input.kind == InputKind::C {
                state.errors += 1;
                super::print(&message, true);
            }
        }
    }
    state.warn_other_languages();
    state.report_compiler_option_errors();
    // GCC's `-v` or `-###` without inputs reports the driver and succeeds,
    // even after complaining about an option.
    let has_inputs = state.has_inputs();
    let gcc_reports_only =
        personality == Personality::Gcc && (state.verbose || state.dry_run) && !has_inputs;
    if state.errors != 0 && !gcc_reports_only {
        // GCC still finds no inputs after rejecting an option.
        if personality == Personality::Gcc && !has_inputs {
            invocation.fatal(format_args!("no input files"));
        }
        return Err(MainError::Reported(1));
    }
    let mut common = vec![invocation.program.clone()];
    common.push("--compiler-extensions".into());
    common.push(
        match personality {
            | Personality::Gcc => "--compiler-identity=gcc",
            | _ => "--compiler-identity=clang",
        }
        .into(),
    );
    common.push(
        match personality {
            | Personality::Gcc => "--diagnostic-format=gcc",
            | _ => "--diagnostic-format=clang",
        }
        .into(),
    );
    common.push(format!("--target={}", target.triple()).into());
    common.push(format!("--driver-name={}", invocation.name).into());
    // Clang's driver turns Microsoft extensions on for the MSVC target
    // (`-fms-extensions -fms-compatibility`, so `_MSC_VER` 1933), as do
    // zig's and Intel's, which are Clang's; a later `-fno-ms-extensions`
    // turns them off again. bcc's own command line leaves them to the flag.
    if target == Target::WindowsMsvc
        && matches!(
            personality,
            Personality::Clang | Personality::Icx | Personality::ZigCc
        )
    {
        common.push("-fms-extensions".into());
    }
    // What zig or Intel's driver gives Clang before the options it passes
    // on.
    if let Some(zig) = zig {
        common.extend(zig.compile.iter().cloned());
    }
    if let Some(icx) = icx {
        common.extend(icx.compile.iter().cloned());
    }
    // GCC's driver assembles with the system's `as` (GCC manual, "Overall
    // Options"), so its `-Wa,` options and directives reach that.
    if personality == Personality::Gcc {
        common.push("--assembler=auto".into());
    }
    // Before the command line's `-D` and `-U`, as the compilers' own
    // macros come before them.
    if !machine.mmx {
        common.push("-U__MMX__".into());
    }
    if machine.general_regs_only {
        // What GCC stops defining and starts defining without the baseline's
        // MMX, SSE and x87 instructions.
        for name in [
            "__MMX__",
            "__MMX_WITH_SSE__",
            "__SSE__",
            "__SSE2__",
            "__SSE_MATH__",
            "__SSE2_MATH__",
        ] {
            common.push(format!("-U{name}").into());
        }
        common.push("-D_SOFT_FLOAT=1".into());
        common.push("--general-regs-only".into());
    }
    if machine.user_interrupts {
        common.push("-D__UINTR__=1".into());
        common.push("--user-interrupts".into());
    }
    let x86 = X86Features::from_options(
        &state.x86_options.iter().map(String::as_str),
        compiler == Compiler::Clang,
    );
    if x86.unknown_vector_abi() == Some(32) {
        common.push(UNKNOWN_VECTOR_ABI.into());
    }
    // The intrinsics of an ignored `-march=`'s features up to SSE4.2.
    if let Some(option) = x86.lent_features_option() {
        common.push(option.to_string().into());
    }
    // GCC applies a final `-Ofast`'s `-ffast-math` before every other
    // option, so any floating-point option overrides it; Clang applies it
    // where the `-Ofast` stands (`State::flag`). GCC's level also limits
    // complex arithmetic's range as an option of its own, which
    // `-fno-fast-math` leaves and only `-fno-cx-limited-range` takes back.
    // Both drivers then link `crtfastmath.o` whatever came after.
    if state.ofast == Ofast::Last {
        if compiler == Compiler::Gcc {
            common.push("-ffast-math".into());
            common.push("-fcx-limited-range".into());
        }
        common.push("--link-fast-math-runtime".into());
    }
    if invocation.name.ends_with("c89") {
        common.push("-std=c89".into());
    } else if invocation.name.ends_with("c99") {
        common.push("-std=c99".into());
    }
    // bcc searches the host's C library when it compiles for the host, as
    // these compilers do, and the selected root's otherwise, also for the
    // link; `-nostdinc` keeps the root for the link alone.
    if let Some(sysroot) = &state.sysroot {
        let mut option = OsString::from("--sysroot=");
        option.push(sysroot);
        common.push(option);
    }
    let links = state.stages.is_empty() && !state.syntax_only;
    // Neither driver links `libm` unless `-lm` asks for it, which Autoconf's
    // `AC_SEARCH_LIBS([sqrt], [m])` tells apart; Intel's always links it.
    if links {
        if let Some(icx) = icx {
            // Intel's executables sit at a fixed address unless the
            // command line links something else.
            let other = state
                .out
                .iter()
                .any(|option| matches!(option.to_str(), Some("-shared" | "-r" | "-pie")));
            if !other {
                common.extend(icx.link.iter().cloned());
            }
        } else {
            common.push("--no-default-libm".into());
        }
        if let Some(zig) = zig {
            common.extend(zig.link.iter().cloned());
        }
    }
    let mut steps = Vec::new();
    let mut temporary = None;
    for job in jobs {
        if job.outputs == Outputs::Discarded {
            let directory = match &temporary {
                | Some(TemporaryDirectory(directory)) => directory.clone(),
                | None => {
                    let created = TemporaryDirectory::create().map_err(|source| {
                        MainError::WriteOutputFileError {
                            path: std::env::temp_dir(),
                            source,
                        }
                    })?;
                    let path = created.0.clone();
                    temporary = Some(created);
                    path
                },
            };
            for (index, input) in state.inputs.iter().enumerate() {
                if input.dropped || !job.inputs.take(input) {
                    continue;
                }
                let mut bcc = common.clone();
                bcc.extend(state.arguments(Inputs::One(input.at), links));
                bcc.extend(job.stages.iter().map(OsString::from));
                let mut option = OsString::from("--output=");
                option.push(directory.join(format!("{index}.o")));
                bcc.push(option);
                steps.push(bcc);
            }
            continue;
        }
        let mut bcc = common.clone();
        bcc.extend(state.arguments(job.inputs, links));
        if links && let Some(zig) = zig {
            bcc.extend(zig.link_after.iter().cloned());
        }
        bcc.extend(job.stages.iter().map(OsString::from));
        if job.outputs == Outputs::Named {
            // `--output=` keeps a name such as `-.o` from reading as an
            // option.
            for output in &state.outputs {
                let mut option = OsString::from("--output=");
                option.push(output);
                bcc.push(option);
            }
        }
        // A linker input alone is an input that links, as in both drivers
        // (`gcc -Wl,--version`, which Meson runs to name the linker).
        if links && state.inputs.is_empty() {
            bcc.push("--link-only".into());
        }
        if links && state.outputs.is_empty() && has_inputs {
            bcc.push("--default-output".into());
            bcc.push("-o".into());
            bcc.push(
                if matches!(target, Target::WindowsGnu | Target::WindowsMsvc) {
                    "a.exe"
                } else {
                    "a.out"
                }
                .into(),
            );
        }
        steps.push(bcc);
    }
    let saved_temporaries = state.saved_temporaries(&common, links);
    // Under `-fsyntax-only` the C and assembly inputs form separate jobs,
    // and each runs whether the other fails, as in the compilers.
    let mut plan = Plan {
        keep_going: true,
        temporary,
        ..Plan::default()
    };
    // GCC quotes `-###`'s words only where the shell needs it and `-v`'s
    // not at all; Clang quotes every word of `-###` and, for `-v`, the
    // program and the words with a space, `"`, `\` or `$`.
    let style = |dry_run: bool| {
        use crate::backend::llvm::CommandStyle;
        match (personality, dry_run) {
            | (Personality::Gcc, true) => CommandStyle::GccDryRun,
            | (Personality::Gcc, false) => CommandStyle::GccVerbose,
            | (_, true) => CommandStyle::Clang,
            | (_, false) => CommandStyle::ClangVerbose,
        }
    };
    // `-v` prints each step before running it, and bcc's driver then
    // prints the commands it runs and its header search, as GCC's and
    // Clang's subprocesses do; `-###` prints the steps alone.
    if state.verbose || state.dry_run {
        let mut text = match zig {
            // Clang's own driver prints `-v` and `-###` without inputs, for
            // what it makes of the `-target` operand.
            | Some(zig) if !has_inputs => zig::Defaults::banner(&zig.machine),
            | Some(zig) => zig::Defaults::banner(&zig.triple),
            | None if icx.is_some() => icx::banner(target),
            | None => version::verbose(personality, target),
        };
        // Without inputs, neither compiler has a step to show.
        if state.dry_run && has_inputs {
            for bcc in &steps {
                text.push_str(&super::command_line(bcc, style(true)));
            }
        }
        plan.steps.push(Step::Print { text, stderr: true });
        if state.dry_run || !has_inputs {
            return Ok(plan);
        }
    }
    if !has_inputs {
        if personality == Personality::Gcc {
            invocation.fatal(format_args!("no input files"));
        } else {
            invocation.error(format_args!("no input files"));
        }
        return Err(MainError::Reported(1));
    }
    // Linker inputs alone leave a stage before the link nothing to do: GCC
    // succeeds silently, and Clang after its unused-input warnings.
    if state.inputs.is_empty() && !links {
        return Ok(plan);
    }
    for mut bcc in steps {
        if state.verbose {
            bcc.insert(1, "-v".into());
            plan.steps.push(Step::Print {
                text:   super::command_line(&bcc, style(false)),
                stderr: true,
            });
        }
        plan.steps.push(Step::Bcc(bcc));
    }
    // Only once the program has compiled, so that no diagnostic prints twice.
    plan.steps
        .extend(saved_temporaries.into_iter().map(Step::Link));
    Ok(plan)
}

/// One bcc command line of a plan: the inputs it takes, and the stage
/// options and `-o` it adds to the other options.
struct Job {
    inputs:  Inputs,
    stages:  Vec<&'static str>,
    outputs: Outputs,
}

/// Where a [`Job`] writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outputs {
    /// Where the stage writes, without `-o`.
    Default,
    /// To the `-o` operands.
    Named,
    /// Each input to its own object in a temporary directory, which is
    /// removed: GCC's `-fsyntax-only` still assembles assembly inputs when
    /// it does not stop before, and keeps nothing.
    Discarded,
}

/// Which of the command line's inputs a [`Job`] takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Inputs {
    /// Every input.
    All,
    /// The C sources and the files for the linker.
    CAndLink,
    /// The assembly inputs.
    Assembly,
    /// The one input at this index in [`State::out`].
    One(usize),
}

impl Inputs {
    fn take(self, input: &Input) -> bool {
        match self {
            | Self::All => true,
            | Self::CAndLink => matches!(input.kind, InputKind::C | InputKind::Link),
            | Self::Assembly => matches!(input.kind, InputKind::Assembly { .. }),
            | Self::One(at) => input.at == at,
        }
    }
}

/// An input file on the command line.
struct Input {
    path:    OsString,
    kind:    InputKind,
    /// Its index in [`State::out`].
    at:      usize,
    /// Whether no job takes it: Clang refused it as missing, or left it
    /// unused.
    dropped: bool,
}

/// What the deferred `-m` options ask of the compilation.
struct MachineOptions {
    mmx:               bool,
    general_regs_only: bool,
    user_interrupts:   bool,
}

/// The translation so far.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent switches of the command line being translated."
)]
struct State<'a> {
    invocation: &'a Invocation,
    compiler: Compiler,
    /// What zig gives Clang, under zig cc.
    zig: Option<&'a zig::Defaults>,
    /// What Intel's driver gives Clang, under icx.
    icx: Option<&'a icx::Defaults>,
    /// `-save-temps`.
    save_temps: Option<SaveTemps>,
    /// bcc's options and inputs, in order.
    out: Vec<OsString>,
    errors: usize,
    target: Option<Target>,
    sysroot: Option<OsString>,
    /// The options that stop before linking, in order: `-c`, `-S`, `-E`,
    /// `-M` and `-MM`.
    stages: Vec<&'static str>,
    /// `-fsyntax-only`, which the preprocessing stages override and which
    /// overrides the others.
    syntax_only: bool,
    /// Clang's `-emit-llvm`: `-S` writes LLVM IR and `-c` bitcode.
    emit_llvm: bool,
    /// The `-o` operands.
    outputs: Vec<OsString>,
    /// The input files.
    inputs: Vec<Input>,
    /// The kind of input the `-x` language in effect makes a file, or
    /// `None` to decide by its extension.
    language: Option<InputKind>,
    /// The `-w`, `-W` and `-Qunused-arguments` options, in order, which
    /// decide how Clang reports an argument it leaves unused.
    warning_options: Vec<String>,
    verbose: bool,
    dry_run: bool,
    /// The known `-m` options bcc does not implement, judged once the
    /// target is known, since `--target` may come after them.
    machine: Vec<String>,
    /// The `-m` and `-march=` options in order, for how vectors travel.
    x86_options: Vec<String>,
    /// The position on the command line of the argument being read.
    position: usize,
    /// Where `-Ofast` stands among the `-O` options.
    ofast: Ofast,
    /// The indices in [`State::out`] of the `-ffast-math` each Clang
    /// `-Ofast` stands for, which hold only if the last `-O` option is an
    /// `-Ofast`.
    ofast_at: Vec<usize>,
    /// The indices in [`State::out`] of each `-ffp-model=fast`'s two
    /// options, which become `-fno-fast-math` and `-O3` if the last `-O`
    /// option is an `-Ofast`.
    ofast_models: Vec<usize>,
    /// Clang's `-ffp-eval-method=` was given, which it refuses beside
    /// reassociation, reciprocals and approximate functions.
    eval_method: bool,
    /// The last Clang `-ffp-model=`.
    fp_model: Option<&'static str>,
    /// The option that last set Clang's complex range to "basic"
    /// (`-ffast-math`), which a later model overrides with a warning.
    basic_complex: Option<&'static str>,
    /// Clang's inlining options, which its driver reads together.
    inlining: ClangInlining,
    /// Clang's warnings about overridden floating-point options, with
    /// their groups, reported once the warning options are known.
    overrides: Vec<(&'static str, String)>,
    /// The arguments Clang may report as unused, with their positions and
    /// as Clang spells them: the stage options, `-fsyntax-only`, and the
    /// options that only the link uses (`-L/usr/lib`, `-T x.ld`, `-s`).
    positions: Vec<(usize, Unused)>,
    /// Whether the command line names `-shared`, `-static` or `-r`, beside
    /// which Clang's link ignores `-pie` and `-no-pie`.
    pie_overridden: bool,
    /// Whether Clang's link leaves `-pie` and `-no-pie` unused, which bcc
    /// then drops from the link.
    pie_unused: bool,
    /// The linker inputs that are options (`-lm`, `-Wl,...`,
    /// `-Xlinker ARG`, `-z now`), as Clang spells them, each with its index
    /// in [`State::out`], which orders them among the input files.
    linker_words: Vec<(usize, String)>,
    /// The queries asked, in order, answered once the whole command line
    /// has been read.
    queries: Vec<Query>,
    /// `-MD` or `-MMD`, which may each repeat; `-MMD` wins in either order,
    /// in both compilers.
    dependency_mode: Option<OsString>,
    /// Where the dependency output goes, once the command line has decided.
    dependency_file: Option<OsString>,
    /// Whether `-Wp,-MD,FILE` or `-Wp,-MMD,FILE` chose it.
    preprocessor_dependency_file: bool,
    /// The options GCC does not recognize, which it reports once it has
    /// read the whole command line, and not at all if a `-dump` query ends
    /// it first.
    unrecognized: Vec<String>,
    /// GCC's compiler refuses each of these before it compiles a C source:
    /// a `-Werror=` or `-Wno-error=` naming no warning, with the option it
    /// looked for, and an empty operand of `-Wp,`, which it takes for a
    /// second input file (`None`).
    compiler_option_errors: Vec<Option<(String, String)>>,
    /// Clang's last `-std=`, when its value is unknown: its compiler, not
    /// its driver, refuses it, so an earlier one and a query go unreported.
    bad_standard: Option<String>,
    /// The last of `-fexceptions` and `-fno-exceptions` (or GCC's
    /// `-f[no-]handle-exceptions`) is `-fexceptions`, under which GCC and
    /// Clang keep the unwind tables whatever the unwind-table options say
    /// ([`UnwindTables`]), and which bcc's command line gets.
    exceptions: bool,
    /// The last of GCC's `-fnon-call-exceptions` and
    /// `-fno-non-call-exceptions` is `-fnon-call-exceptions`, which implies
    /// `-fexceptions` and which bcc's command line gets. Clang's driver
    /// ignores both (`clang-ignored.list`), and so does its personality.
    non_call_exceptions: bool,
    /// The last `-fuse-ld=` value, which GCC's `-print-prog-name=ld` names
    /// (`ld.bfd`) and bcc's `--linker` runs.
    linker: Option<String>,
    /// The options of other languages GCC's C compiler warns about, with
    /// the languages it names.
    other_languages: Vec<(String, &'static str)>,
    /// The options Clang ignores with a warning for each source it
    /// compiles: GCC optimization flags and retired flags, in order.
    ignored: Vec<(ClangIgnored, String)>,
}

/// A driver query: an option that prints something about the compiler
/// instead of compiling.
#[derive(Clone, PartialEq, Eq)]
enum Query {
    /// `-dumpmachine`.
    DumpMachine,
    /// `-dumpversion`.
    DumpVersion,
    /// GCC's `-dumpfullversion`.
    DumpFullVersion,
    /// `--help`.
    Help,
    /// `--version`.
    Version,
    /// `-print-search-dirs`.
    SearchDirectories,
    /// `-print-file-name=NAME`.
    FileName(String),
    /// `-print-libgcc-file-name`, which is GCC's `-print-file-name=libgcc.a`.
    LibgccFileName,
    /// `-print-prog-name=NAME`.
    ProgramName(String),
    /// Clang's `-print-target-triple` and `-print-effective-triple`.
    Triple,
    /// GCC's `-print-multiarch`.
    Multiarch,
    /// GCC's `-print-sysroot`.
    Sysroot,
    /// `-print-multi-lib`: bcc builds one library layout.
    MultiLib,
    /// `-print-multi-directory`.
    MultiDirectory,
    /// GCC's `-print-multi-os-directory`.
    MultiOsDirectory,
    /// Clang's `-print-resource-dir`, answered by the bundled clang.
    ResourceDirectory,
    /// Clang's `-print-runtime-dir`, answered by the bundled clang.
    RuntimeDirectory,
}

impl Query {
    /// The query's rank among a command line's queries in `compiler`'s
    /// order, the first answering: GCC's `maybe_print_and_exit` and
    /// Clang's `Driver::HandleImmediateArgs`. GCC's `-dump` options answer
    /// where they stand, before it reads on.
    const fn rank(&self, compiler: Compiler) -> u8 {
        match compiler {
            | Compiler::Gcc => match self {
                | Self::SearchDirectories => 0,
                | Self::FileName(_) | Self::LibgccFileName => 1,
                | Self::ProgramName(_) => 2,
                | Self::MultiLib => 3,
                | Self::MultiDirectory => 4,
                | Self::Multiarch => 5,
                | Self::Sysroot => 6,
                | Self::MultiOsDirectory => 7,
                | Self::Help => 8,
                | Self::Version => 9,
                | _ => 10,
            },
            | Compiler::Clang => match self {
                | Self::DumpMachine => 0,
                | Self::DumpVersion => 1,
                | Self::Help => 2,
                | Self::Version => 3,
                | Self::ResourceDirectory => 4,
                | Self::SearchDirectories => 5,
                | Self::RuntimeDirectory => 6,
                | Self::FileName(_) => 7,
                | Self::ProgramName(_) => 8,
                | Self::LibgccFileName => 9,
                | Self::MultiLib => 10,
                | Self::MultiDirectory => 11,
                | Self::Triple => 12,
                | _ => 13,
            },
        }
    }
}

/// Where `-Ofast` stands among the `-O` options. Both compilers read a
/// last `-Ofast` as `-O3` with `-ffast-math`: GCC's before every other
/// option, so that any floating-point option overrides it wherever it
/// appears, Clang's where the `-Ofast` stands. Clang reports any `-Ofast`
/// as deprecated.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ofast {
    /// No `-Ofast`.
    Absent,
    /// An `-Ofast` that a later `-O` option overrides.
    Earlier,
    /// The last `-O` option is `-Ofast`.
    Last,
}

/// An argument Clang reports as unused when the command line does not use
/// it.
enum Unused {
    /// A stage option (`-c`), unused under `-fsyntax-only`.
    Stage(&'static str),
    /// `-fsyntax-only`, unused under `-E`, `-M` or `-MM`.
    SyntaxOnly,
    /// An option only the link uses.
    Link(String),
    /// An option Clang ignores, unused by every command line.
    Argument(&'static str),
    /// The same, spelled with its joined value.
    Joined(String),
}

/// Options bcc reads in GCC's spelling, which take their operand as the next
/// argument when it is not joined.
const OPERAND_OPTIONS: [&str; 15] = [
    "-o",
    "-I",
    "-D",
    "-U",
    "-include",
    "-isystem",
    "-iquote",
    "-idirafter",
    "-x",
    "-l",
    "-L",
    "-MF",
    "-MT",
    "-MQ",
    "-Xlinker",
];

/// Options bcc reads in GCC's spelling and that take no operand.
const PLAIN_OPTIONS: [&str; 31] = [
    "-r",
    "-w",
    "-pedantic",
    "-pedantic-errors",
    "-Wpedantic",
    "-shared",
    "-pie",
    "-no-pie",
    "-static",
    "-static-pie",
    "-rdynamic",
    "-pthread",
    "-nostdlib",
    "-nostartfiles",
    "-nodefaultlibs",
    "-static-libgcc",
    "-shared-libgcc",
    "-dM",
    "-P",
    "-MD",
    "-MMD",
    "-MP",
    "-MG",
    "-H",
    "-nostdlibinc",
    "-nobuiltininc",
    "-ffreestanding",
    "-fhosted",
    "-fgnu89-inline",
    "-fno-gnu89-inline",
    "-fms-extensions",
];

/// The [`PLAIN_OPTIONS`] only the link uses, which Clang reports as unused
/// when the command line does not link. It uses `-static`, `-pthread`,
/// `-nostdlib` and `-nodefaultlibs` in every stage.
const LINK_ONLY_OPTIONS: [&str; 9] = [
    "-r",
    "-shared",
    "-pie",
    "-no-pie",
    "-static-pie",
    "-rdynamic",
    "-nostartfiles",
    "-static-libgcc",
    "-shared-libgcc",
];

/// GCC options that need no translation and cannot change the program bcc
/// builds: driver conveniences and reports.
/// The `-f` and `-m` options in `unimplemented.rs` are ignored too, and so are
/// the `-g` options that [`State::debug_option`] does not act on.
const IGNORED_OPTIONS: [&str; 3] = ["-pipe", "-Q", "-time"];

/// Which `-save-temps` the command line gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveTemps {
    /// `-save-temps`: beside the output for GCC, the working directory for
    /// Clang.
    Plain,
    /// `-save-temps=cwd`: the working directory.
    WorkingDirectory,
    /// `-save-temps=obj`: beside the output.
    OutputDirectory,
}

impl State<'_> {
    /// The bcc command lines that write what `-save-temps` keeps of each C
    /// source: its preprocessed text, its assembly unless `-S` already asks
    /// for that, and its object when the command links, so that the program
    /// is otherwise built as without the option. As in the compilers, each
    /// stage reads the text the first one saved, not the source, whose headers
    /// that text may just have overwritten. A file the command's output is
    /// named after is never overwritten. These runs only repeat what the real
    /// compile did, so they report no warnings, and leave dependency files to
    /// it. Standard input names no file to save after.
    fn saved_temporaries(&self, common: &[OsString], links: bool) -> Vec<Vec<OsString>> {
        let Some(save_temps) = self.save_temps else {
            return Vec::new();
        };
        let compiles = links
            || self
                .stages
                .iter()
                .any(|stage| matches!(*stage, "-c" | "-S"));
        if !compiles || self.syntax_only {
            return Vec::new();
        }
        let stops_at_assembly = self.stages.contains(&"-S");
        let mut steps = Vec::new();
        for input in &self.inputs {
            if input.dropped || input.kind != InputKind::C || input.path == "-" {
                continue;
            }
            let path = Path::new(&input.path);
            let base = self.saved_temporary_base(path, save_temps, links);
            let named = |extension: &str| {
                let mut name = base.clone();
                name.push(".");
                name.push(extension);
                name
            };
            let kept = |name: &OsString| {
                let name = resolved_output(Path::new(name));
                // Only the last `-o` is an output; an earlier one names
                // nothing.
                !self
                    .outputs
                    .last()
                    .map(Path::new)
                    .into_iter()
                    .chain(self.inputs.iter().map(|input| Path::new(&input.path)))
                    .any(|taken| resolved_output(taken) == name)
            };
            let text = named("i");
            let mut read = input.path.clone();
            let arguments = |read: &OsStr| {
                let mut step = common.to_vec();
                for argument in
                    without_dependency_options(self.arguments(Inputs::One(input.at), false))
                {
                    if argument == input.path {
                        // A later `-x c` must not preprocess the saved text
                        // again, which would apply `-include` twice.
                        if read != input.path {
                            step.extend(["-x".into(), "cpp-output".into()]);
                        }
                        step.push(read.to_owned());
                    } else {
                        step.push(argument);
                    }
                }
                step.push("-w".into());
                step
            };
            let output = |name: &OsString| {
                let mut option = OsString::from("--output=");
                option.push(name);
                option
            };
            let preprocessed = path.extension().is_some_and(|extension| extension == "i");
            if !preprocessed && kept(&text) {
                let mut step = arguments(&read);
                step.push("-E".into());
                step.push(output(&text));
                steps.push(step);
                read = text;
            }
            let mut stages = Vec::new();
            if !stops_at_assembly {
                stages.push(("-S", named("s")));
            }
            if links {
                stages.push(("-c", named("o")));
            }
            for (stage, name) in stages {
                if kept(&name) {
                    let mut step = arguments(&read);
                    step.push(stage.into());
                    step.push(output(&name));
                    steps.push(step);
                }
            }
        }
        steps
    }

    /// The name, without its extension, `-save-temps` gives what it keeps of
    /// `input`. GCC follows the output: `o/x.i` for `-c g.c -o o/x.o`, and
    /// `o/p.v1-g.i` for a program `o/p.v1`, or `a-g.i` when it has no name, and
    /// `-save-temps=cwd` leaves the directory out. Clang follows the input:
    /// `g.i`, in the output's directory under `-save-temps=obj`.
    fn saved_temporary_base(&self, input: &Path, save_temps: SaveTemps, links: bool) -> OsString {
        let stem = input.file_stem().unwrap_or(input.as_os_str());
        // The last `-o` names the output, so it names the saved files too.
        let output = self
            .outputs
            .last()
            .map(Path::new)
            .filter(|output| *output != Path::new("-"));
        if self.compiler == Compiler::Clang {
            return match (save_temps, output.and_then(Path::parent)) {
                | (SaveTemps::OutputDirectory, Some(directory)) =>
                    directory.join(stem).into_os_string(),
                | _ => stem.to_owned(),
            };
        }
        let base = match (links, output) {
            | (false, Some(output)) => output.with_extension(""),
            | (false, None) => PathBuf::from(stem),
            | (true, output) => {
                let program = output.unwrap_or(Path::new("a"));
                let mut name = program.file_name().unwrap_or_default().to_owned();
                name.push("-");
                name.push(stem);
                program.with_file_name(name)
            },
        };
        if save_temps == SaveTemps::WorkingDirectory {
            base.file_name().unwrap_or_default().to_owned()
        } else {
            base.into_os_string()
        }
    }

    /// Translates one argument, reading its operand from `rest`. Returns
    /// the plan of a query that ends the command line, such as
    /// `--version`.
    fn argument<'r>(
        &mut self,
        argument: &'r OsStr,
        rest: &mut impl Iterator<Item = &'r OsStr>,
    ) -> Option<Plan> {
        let Some(text) = argument.to_str() else {
            self.input(argument);
            return None;
        };
        if text == "-" || !text.starts_with('-') {
            self.input(argument);
            return None;
        }
        // The old spelling of `-Wextra`, which both compilers still take.
        if text == "-W" {
            return self.argument(OsStr::new("-Wextra"), rest);
        }
        let clang = self.compiler == Compiler::Clang;
        // Both compilers take `--print-` for `-print-`.
        let queried = text
            .strip_prefix('-')
            .filter(|rest| rest.starts_with("-print-"))
            .unwrap_or(text);
        // `-print-file-name=NAME`: the library or start file the link would
        // use. `-print-prog-name=NAME`: the bundled tool bcc would run.
        if let Some(name) = queried.strip_prefix("-print-file-name=") {
            self.queries.push(Query::FileName(name.into()));
            return None;
        }
        if let Some(name) = queried.strip_prefix("-print-prog-name=") {
            self.queries.push(Query::ProgramName(name.into()));
            return None;
        }
        let query = match queried {
            | "-dumpmachine" => Some(Query::DumpMachine),
            | "-dumpversion" => Some(Query::DumpVersion),
            | "-dumpfullversion" if !clang => Some(Query::DumpFullVersion),
            | "--help" | "-help" => Some(Query::Help),
            | "--version" => Some(Query::Version),
            | "-print-search-dirs" => Some(Query::SearchDirectories),
            | "-print-libgcc-file-name" => Some(Query::LibgccFileName),
            | "-print-target-triple" | "-print-effective-triple" if clang => Some(Query::Triple),
            | "-print-multiarch" if !clang => Some(Query::Multiarch),
            | "-print-sysroot" if !clang => Some(Query::Sysroot),
            | "-print-multi-lib" => Some(Query::MultiLib),
            | "-print-multi-directory" => Some(Query::MultiDirectory),
            | "-print-multi-os-directory" if !clang => Some(Query::MultiOsDirectory),
            | "-print-resource-dir" if clang => Some(Query::ResourceDirectory),
            | "-print-runtime-dir" if clang => Some(Query::RuntimeDirectory),
            | _ => None,
        };
        if let Some(query) = query {
            // GCC answers a `-dump` option at once and reads no further.
            if !clang
                && matches!(
                    query,
                    Query::DumpMachine | Query::DumpVersion | Query::DumpFullVersion
                )
            {
                return Some(Plan::print(self.answer(&query)));
            }
            self.queries.push(query);
            return None;
        }
        match queried {
            // Clang knows GCC's query and refuses it; it does not know
            // `-print-sysroot` at all.
            | "-print-multiarch" | "-print-multi-os-directory" =>
                self.error(format_args!("unsupported option '{text}'")),
            // Clang ignores GCC's full version, unused.
            | "-dumpfullversion" => self
                .positions
                .push((self.position, Unused::Argument("-dumpfullversion"))),
            | "-v" => self.verbose = true,
            | "-###" => self.dry_run = true,
            | "-c" | "-S" | "-E" | "-M" | "-MM" => {
                let stage = match text {
                    | "-c" => "-c",
                    | "-S" => "-S",
                    | "-E" => "-E",
                    | "-M" => "-M",
                    | _ => "-MM",
                };
                self.stages.push(stage);
                self.positions.push((self.position, Unused::Stage(stage)));
            },
            // Clang's `-Qunused-arguments` reports no argument or input as
            // unused, whatever the warning options say.
            | "-Qunused-arguments" if self.compiler == Compiler::Clang =>
                self.warning_options.push(text.into()),
            | "-fsyntax-only" => {
                self.syntax_only = true;
                self.positions.push((self.position, Unused::SyntaxOnly));
            },
            // Either compiler reads the last of `-std=` and `-ansi`, so a
            // later `-ansi` replaces a value Clang would refuse.
            | "-ansi" => {
                self.bad_standard = None;
                self.out.push("-std=c89".into());
            },
            | "-nostdinc" => self.out.push("--nostdinc".into()),
            | "-s" => {
                self.link_only(text.into());
                self.out.push("-Wl,-s".into());
            },
            | "-Ofast" => {
                self.ofast = Ofast::Last;
                self.out.push("-O3".into());
                if self.compiler == Compiler::Clang {
                    self.ofast_at.push(self.out.len());
                    self.out.push("-ffast-math".into());
                }
            },
            | "-C" | "-CC" => self.invocation.warning(format_args!(
                "'{text}' is not supported: bcc does not keep comments in preprocessed output"
            )),
            | "-p" => self.invocation.warning(format_args!(
                "'{text}' is not supported: bcc does not instrument programs for profiling"
            )),
            | "-m32" | "-mx32" | "-m16" => self.unsupported(text, "bcc compiles for x86-64 only"),
            | "-traditional" | "-traditional-cpp" =>
                self.unsupported(text, "bcc has no traditional preprocessor"),
            | _ if self.long_option(text, rest) => {},
            | _ => match self.operand(text, rest) {
                | Some((option, Some(operand))) => self.with_operand(option, operand),
                | Some((_, None)) => {},
                | None => self.flag(text),
            },
        }
        None
    }

    /// An input file, or `-` for stdin.
    fn input(&mut self, argument: &OsStr) {
        self.inputs.push(Input {
            path:    argument.into(),
            kind:    self.language.unwrap_or_else(|| kind(Path::new(argument))),
            at:      self.out.len(),
            dropped: false,
        });
        self.out.push(argument.into());
    }

    /// bcc's options and the inputs `inputs` takes, in order, without the
    /// link options when the command line does not link.
    fn arguments(&self, inputs: Inputs, links: bool) -> Vec<OsString> {
        // GCC's `-shared` and `-static-pie` each cancel the other
        // (`Negative` in `common.opt`): the last one links. Clang passes
        // both on, which LLD refuses, as it refuses them from Clang.
        let linkage =
            |argument: &OsString| matches!(argument.to_str(), Some("-shared" | "-static-pie"));
        let last_linkage = self.out.iter().rposition(linkage);
        // GCC's link makes what the last of `-shared`, `-pie` and `-no-pie`
        // asks for (`gcc -shared -pie` a position-independent executable,
        // `gcc -pie -shared` a shared library); whether `-shared` is last.
        let shared_last = (self.compiler == Compiler::Gcc)
            .then(|| {
                self.out
                    .iter()
                    .rev()
                    .find_map(|argument| match argument.to_str() {
                        | Some("-shared") => Some(true),
                        | Some("-pie" | "-no-pie") => Some(false),
                        | _ => None,
                    })
            })
            .flatten();
        self.out
            .iter()
            .enumerate()
            .filter(|&(at, argument)| {
                self.compiler == Compiler::Clang || !linkage(argument) || Some(at) == last_linkage
            })
            .filter(|(at, argument)| {
                let input = self.inputs.iter().find(|input| input.at == *at);
                match input {
                    | Some(input) => !input.dropped && inputs.take(input),
                    // GCC ignores what links when it stops before linking;
                    // Clang's link may leave `-pie` and `-no-pie` unused.
                    | None => {
                        let pie = matches!(argument.to_str(), Some("-pie" | "-no-pie"));
                        let shared = *argument == "-shared";
                        let static_pie = *argument == "-static-pie";
                        let overridden = match shared_last {
                            | Some(true) => pie,
                            | Some(false) => shared,
                            | None => false,
                        };
                        (links || !(pie || shared || static_pie))
                            && !(pie && self.pie_unused)
                            && !overridden
                    },
                }
            })
            .map(|(_, argument)| argument.clone())
            .collect()
    }

    /// Diagnoses the inputs as the driver does before it runs anything:
    /// Clang's refuses a missing file and runs no job, and both refuse `-o`
    /// for several outputs. GCC leaves a missing file to its compiler,
    /// which reports it and goes on with the others, as bcc's driver does.
    fn check_inputs(&mut self) {
        let clang = self.compiler == Compiler::Clang;
        // `-MG` lists missing headers only in the rules `-M` and `-MM`
        // write instead of the output.
        // GCC's compiler checks `-MG` for each input it compiles.
        if self.out.iter().any(|option| option == "-MG")
            && (clang || !self.inputs.is_empty())
            && !self
                .stages
                .iter()
                .any(|stage| matches!(*stage, "-M" | "-MM"))
        {
            if clang {
                self.error(format_args!("option '-MG' requires '-M' or '-MM'"));
            } else {
                self.error(format_args!("'-MG' may only be used with '-M' or '-MM'"));
            }
        }
        if self.zig.is_some() {
            self.check_zig_inputs();
        } else if clang {
            for input in &mut self.inputs {
                if input.path != "-" && std::fs::metadata(&input.path).is_err() {
                    input.dropped = true;
                    self.errors += 1;
                    self.invocation.error(format_args!(
                        "no such file or directory: '{}'",
                        input.path.to_string_lossy()
                    ));
                }
            }
            if self.inputs.iter().all(|input| input.dropped) && !self.inputs.is_empty() {
                self.error(format_args!("no input files"));
            }
        }
        // Clang counts the outputs of the inputs it kept.
        let compiled = self
            .inputs
            .iter()
            .filter(|input| input.kind != InputKind::Link && !input.dropped)
            .count();
        let several = !self.outputs.is_empty() && compiled > 1;
        // GCC refuses `-o` with `-c`, `-S` or `-E` given, even when
        // `-fsyntax-only` leaves nothing to write, but lets each unit's `-M`
        // rules replace the one before; Clang refuses any stage that writes
        // a file per input.
        if clang {
            let preprocesses = self.preprocesses();
            if several && (preprocesses || (!self.syntax_only && !self.stages.is_empty())) {
                self.error(format_args!(
                    "cannot specify -o when generating multiple output files"
                ));
            }
        } else if several
            && self
                .stages
                .iter()
                .any(|stage| matches!(*stage, "-c" | "-S" | "-E"))
        {
            self.errors += 1;
            self.invocation.fatal(format_args!(
                "cannot specify '-o' with '-c', '-S' or '-E' with multiple files"
            ));
        } else if self.outputs.len() > 1 {
            self.check_repeated_outputs();
        }
    }

    /// Diagnoses missing inputs as zig does once it has read the command
    /// line: each missing source when it checks its cache, in the source's
    /// own location format, or else the first missing object when it opens
    /// the linker's inputs. Nothing runs after either.
    fn check_zig_inputs(&mut self) {
        let mut missing_source = false;
        for input in &mut self.inputs {
            if input.path == "-" || std::fs::metadata(&input.path).is_ok() {
                continue;
            }
            input.dropped = true;
            if input.kind != InputKind::Link {
                missing_source = true;
                self.errors += 1;
                let path = Path::new(&input.path);
                let full = std::env::current_dir()
                    .map_or_else(|_| path.to_path_buf(), |directory| directory.join(path));
                super::print(
                    &format!(
                        "{}:1:1: error: checking cache failed: file_open FileNotFound {}\n",
                        path.display(),
                        full.display()
                    ),
                    true,
                );
            }
        }
        if missing_source {
            return;
        }
        if let Some(input) = self
            .inputs
            .iter()
            .find(|input| input.dropped && input.kind == InputKind::Link)
        {
            self.errors += 1;
            super::print(
                &format!(
                    "error: failed to open object {}: FileNotFound\n",
                    Path::new(&input.path).display()
                ),
                true,
            );
        }
    }

    /// Reports what GCC's compiler, `cc1`, says about a second `-o`, once
    /// for each C input it compiles. The driver hands it every `-o` when
    /// it writes the output: under `-E`, `-M` or `-MM`, or under `-S`
    /// unless `-fsyntax-only` writes nothing. `cc1` refuses a second one
    /// (`c_common_handle_option`, `OPT_o`). Under `-MD` or `-MMD` the
    /// driver also names a dependency file after each `-o` (`%{o*:%.d%*}`
    /// in `cpp_unique_options`), and `cc1` takes the names after the first
    /// for inputs: it refuses them and fails to open the first. For `-c`,
    /// `-fsyntax-only` and a link without those the driver keeps the last
    /// `-o`, as Clang always does.
    fn check_repeated_outputs(&mut self) {
        let writes = self.preprocesses() || (!self.syntax_only && self.stages.contains(&"-S"));
        let dependencies = self
            .out
            .iter()
            .any(|option| option == "-MD" || option == "-MMD");
        let mut report = String::new();
        if writes {
            for _ in 1..self.outputs.len() {
                report.push_str("cc1: error: output filename specified twice\n");
            }
        }
        if dependencies {
            let file = Path::new(&self.outputs[1]).with_extension("d");
            report.push_str(
                "cc1: error: too many filenames given; type 'cc1 --help' for usage\ncc1: fatal \
                 error: ",
            );
            report.push_str(&file.to_string_lossy());
            report.push_str(": No such file or directory\ncompilation terminated.\n");
        }
        let sources = self
            .inputs
            .iter()
            .filter(|input| input.kind == InputKind::C && !input.dropped)
            .count();
        if report.is_empty() || sources == 0 {
            return;
        }
        self.errors += 1;
        for _ in 0..sources {
            super::print(&report, true);
        }
    }

    /// Whether `-E`, `-M` or `-MM` stops the command line after
    /// preprocessing.
    fn preprocesses(&self) -> bool {
        self.stages
            .iter()
            .any(|stage| matches!(*stage, "-E" | "-M" | "-MM"))
    }

    /// The bcc command lines the stages and inputs need. `-fsyntax-only`
    /// checks the C sources and writes nothing for them, overriding `-c`,
    /// `-S` and `-o` there, while `-E`, `-M` and `-MM` override it. It
    /// leaves assembly to the assembler: GCC still assembles each `-c`
    /// input unless `-S` is given, keeping the objects only for `-c`, and
    /// Clang leaves `.s` files unused (it preprocesses `.S`
    /// files, which bcc's `-E` does not). Clang warns about what it leaves
    /// unused, and so about the linker's inputs whenever it does not link.
    fn jobs(&mut self) -> Vec<Job> {
        let clang = self.compiler == Compiler::Clang;
        let preprocesses = self.preprocesses();
        let syntax_only_unused = self.syntax_only && preprocesses;
        if syntax_only_unused {
            self.syntax_only = false;
        }
        // zig hands each source to Clang's compiler itself, so Clang's
        // driver reports no argument as unused.
        if clang && self.zig.is_none() {
            self.warn_unused(syntax_only_unused);
        }
        if !self.syntax_only {
            // Clang runs nothing when it left every input unused.
            if !self.inputs.is_empty() && !self.has(Inputs::All) {
                return Vec::new();
            }
            return vec![Job {
                inputs:  Inputs::All,
                stages:  self.stages.clone(),
                outputs: Outputs::Named,
            }];
        }
        let mut jobs = Vec::new();
        if self.has(Inputs::CAndLink) {
            jobs.push(Job {
                inputs:  Inputs::CAndLink,
                stages:  vec!["--syntax-only"],
                outputs: Outputs::Default,
            });
        }
        if !clang && !self.stages.contains(&"-S") && self.has(Inputs::Assembly) {
            // GCC assembles them unless `-S` stops before the assembler,
            // keeping the objects only for `-c`.
            jobs.push(Job {
                inputs:  Inputs::Assembly,
                stages:  vec!["-c"],
                outputs: if self.stages.contains(&"-c") {
                    Outputs::Named
                } else {
                    Outputs::Discarded
                },
            });
        }
        jobs
    }

    /// Whether any input that is not dropped is one `inputs` takes.
    fn has(&self, inputs: Inputs) -> bool {
        self.inputs
            .iter()
            .any(|input| !input.dropped && inputs.take(input))
    }

    /// Warns as Clang does about the arguments a command line that does not
    /// link leaves unused: first, in order, the inputs and linker options
    /// it does not use (`a.o: 'linker' input unused`, `-lm: 'linker' input
    /// unused`), which it drops; then, in order, the other arguments
    /// (`argument unused during compilation: '-c'`): the stage options
    /// under `-fsyntax-only`, `-fsyntax-only` itself when `syntax_only`
    /// (a preprocessing stage overrides it), and the options of the link.
    fn warn_unused(&mut self, syntax_only: bool) {
        let links = self.stages.is_empty() && !self.syntax_only;
        if !links {
            let assembly_unused = self.syntax_only;
            self.warn_unused_inputs(links, |kind| match kind {
                | InputKind::Link => Some("linker"),
                | InputKind::Assembly {
                    preprocessed: false,
                } if assembly_unused => Some("assembler"),
                | _ => None,
            });
        }
        let stages_unused = self.syntax_only;
        // Clang's link makes no position-independent executable beside
        // `-shared`, `-static` or `-r` and reads neither `-pie` nor
        // `-no-pie` there (`getPIE` in `clang/lib/Driver/ToolChains/Gnu.cpp`).
        self.pie_unused = links && self.pie_overridden;
        let pie_unused = self.pie_unused;
        let messages: Vec<String> = self
            .positions
            .iter()
            .filter_map(|(_, unused)| match unused {
                | Unused::Stage(stage) if stages_unused => Some((*stage).to_owned()),
                | Unused::SyntaxOnly if syntax_only => Some("-fsyntax-only".to_owned()),
                | Unused::Link(option) if !links => Some(option.clone()),
                | Unused::Link(option) if pie_unused && matches!(&**option, "-pie" | "-no-pie") =>
                    Some(option.clone()),
                | Unused::Argument(option) => Some((*option).to_owned()),
                | Unused::Joined(option) => Some(option.clone()),
                | _ => None,
            })
            .collect();
        // Clang reports the arguments it leaves unused only when no error
        // has occurred, a `-Werror` one about an unused input included.
        if self.errors != 0 {
            return;
        }
        for message in messages {
            self.unused(format_args!(
                "argument unused during compilation: '{message}'"
            ));
        }
    }

    /// Warns, in order, as Clang does, that the inputs of the kinds `unused`
    /// names are unused (`a.o: 'linker' input unused`), and drops them, and
    /// unless the command line `links`, that its linker options are.
    fn warn_unused_inputs(
        &mut self,
        links: bool,
        unused: impl Fn(InputKind) -> Option<&'static str>,
    ) {
        let mut names: Vec<(usize, String, &str)> = self
            .inputs
            .iter_mut()
            .filter(|input| !input.dropped)
            .filter_map(|input| {
                let what = unused(input.kind)?;
                input.dropped = true;
                Some((input.at, input.path.to_string_lossy().into_owned(), what))
            })
            .collect();
        if !links {
            names.extend(
                self.linker_words
                    .iter()
                    .map(|(at, word)| (*at, word.clone(), "linker")),
            );
            names.sort_by_key(|(at, ..)| *at);
        }
        for (_, name, what) in names {
            self.unused(format_args!("{name}: '{what}' input unused"));
        }
    }

    /// Reports an argument Clang leaves unused, as its
    /// `-Wunused-command-line-argument` warning: suppressed by `-w`,
    /// `-Qunused-arguments` or `-Wno-unused-command-line-argument`, an
    /// error under `-Werror` or
    /// `-Werror=unused-command-line-argument`.
    fn unused(&mut self, message: std::fmt::Arguments<'_>) {
        if self
            .warning_options
            .iter()
            .any(|option| option == "-Qunused-arguments")
        {
            return;
        }
        self.clang_warning("unused-command-line-argument", message);
    }

    /// Clang's `-ffp-model=MODEL`: `precise` is its default semantics,
    /// `fast` gives up all but NaNs and infinities, and `aggressive` is
    /// `-ffast-math`. A model after a live `-Ofast` loses to it, and `fast`
    /// then leaves the default semantics (Clang 23 keeps only contraction
    /// there). A model after another, or after `-ffast-math`'s "basic"
    /// complex range, draws Clang's override warnings.
    fn fp_model_option(&mut self, model: &'static str) {
        if let Some(previous) = self.fp_model
            && previous != model
        {
            self.overrides.push((
                "overriding-option",
                format!("overriding '-ffp-model={previous}' option with '-ffp-model={model}'"),
            ));
        }
        if let Some(by) = self.basic_complex
            && model != "aggressive"
        {
            let range = if model == "fast" { "promoted" } else { "full" };
            self.overrides.push((
                "overriding-complex-range",
                format!(
                    "'-ffp-model={model}' sets complex range to \"{range}\" overriding the \
                     setting of \"basic\" that was implied by '{by}'"
                ),
            ));
            self.basic_complex = None;
        }
        self.fp_model = Some(model);
        let options: &[&str] = match model {
            | "fast" => &["-ffast-math", "-fno-finite-math-only"],
            | "aggressive" => &["-ffast-math"],
            // Clang's strict exception behavior is what bcc's
            // `-ftrapping-math` gives; `precise` leaves rounding math as
            // `strict` set it, as Clang does.
            | "strict" => &["-fno-fast-math", "-frounding-math", "-ftrapping-math"],
            | _ => &["-fno-fast-math"],
        };
        if model == "fast" {
            self.ofast_models.push(self.out.len());
        }
        self.out.extend(options.iter().map(Into::into));
    }

    /// Reads the warning option `text` as GCC's driver and compiler, or
    /// Clang's front end, do, and returns whether that is all there is to
    /// it; a warning the compiler knows goes on to be passed or ignored.
    /// Clang's front end warns about one it does not take, as bcc does with
    /// the option passed apart. GCC
    /// refuses an empty `-Wno-`, a joined option's missing or bad value,
    /// and a name it does not know, Clang's included, except that it
    /// ignores an unknown `-Wno-` option, which bcc notes after the
    /// diagnostics as GCC does, and its compiler refuses an unknown
    /// `-Werror=` group (`report_compiler_option_errors`). GCC 14,
    /// `gcc/opts-common.cc` (`cmdline_handle_error`) and `gcc/opts.cc`
    /// (`enable_warning_as_error`).
    fn read_warning_option(&mut self, text: &str) -> bool {
        if ["-Wl,", "-Wa,", "-Wp,"]
            .iter()
            .any(|prefix| text.starts_with(prefix))
        {
            return false;
        }
        // Clang's front end reads the warning options: bcc warns as it does
        // about those it does not take, and applies those it takes and bcc
        // implements.
        if self.compiler == Compiler::Clang {
            if !crate::cli::warning_options::clang_takes(text) {
                self.out
                    .push(format!("--unknown-warning-option={text}").into());
                return true;
            }
            return !implements_language_option(text);
        }
        if text == "-Wno-" {
            self.unrecognized.push(text.into());
            return true;
        }
        // GCC's name for the group bcc knows by Clang's.
        if let Some(prefix) = text.strip_suffix("discarded-qualifiers")
            && matches!(prefix, "-W" | "-Wno-" | "-Werror=" | "-Wno-error=")
        {
            self.out
                .push(format!("{prefix}incompatible-pointer-types-discards-qualifiers").into());
            return true;
        }
        if text.ends_with('=')
            && (text == "-Wno-error=" || !text.starts_with("-Wno-"))
            && knows(Compiler::Gcc, text)
        {
            self.error(format_args!("missing argument to '{text}'"));
            return true;
        }
        if let Some((option, value)) = text.split_once('=')
            && let Some(check) = gcc_value(option, value)
        {
            match check {
                | Err(message) => {
                    self.error(format_args!("{message}"));
                    if option == "-Wnormalized" {
                        super::print(
                            &format!(
                                "{}: note: valid arguments to '-Wnormalized=' are: id nfc nfkc \
                                 none\n",
                                self.invocation.name
                            ),
                            true,
                        );
                    }
                },
                | Ok(level) => self.out.push(format!("{option}={level}").into()),
            }
            return true;
        }
        let group = text
            .strip_prefix("-Werror=")
            .or_else(|| text.strip_prefix("-Wno-error="));
        if let Some(group) = group {
            let looked_for = format!("-W{group}");
            if !knows_exactly(Compiler::Gcc, &looked_for) {
                self.compiler_option_errors
                    .push(Some((text.to_owned(), looked_for)));
                return true;
            }
            return false;
        }
        // GCC's joined options and its old `-Werror-implicit-function-
        // declaration` have no `no-` form (`RejectNegative`), so it refuses
        // one rather than ignore it as an unknown `-Wno-` option.
        if let Some(positive) = text.strip_prefix("-Wno-")
            && (positive.contains('=') || positive == "error-implicit-function-declaration")
            && knows(Compiler::Gcc, &format!("-W{positive}"))
        {
            self.unrecognized.push(text.into());
            return true;
        }
        if knows(Compiler::Gcc, text) {
            return false;
        }
        if text.starts_with("-Wno-") {
            self.out
                .push(format!("--unrecognized-warning-option={text}").into());
        } else {
            self.unrecognized.push(text.into());
        }
        true
    }

    /// Reports, for each C source GCC's compiler would compile, the options
    /// it refuses before compiling it (`read_warning_option`, and `-Wp,`'s
    /// empty operand), as errors that leave nothing compiled. Under `-###`
    /// no compiler runs, and after a driver error none does.
    fn report_compiler_option_errors(&mut self) {
        if self.compiler_option_errors.is_empty() || self.errors != 0 || self.dry_run {
            return;
        }
        let mut text = String::new();
        for error in &self.compiler_option_errors {
            match error {
                | Some((option, looked_for)) =>
                    _ = writeln!(text, "cc1: error: '{option}': no option '{looked_for}'"),
                | None =>
                    _ = writeln!(
                        text,
                        "cc1: error: too many filenames given; type 'cc1 --help' for usage"
                    ),
            }
        }
        let sources = self
            .inputs
            .iter()
            .filter(|input| !input.dropped && input.kind == InputKind::C)
            .count();
        for _ in 0..sources {
            self.errors += 1;
            super::print(&text, true);
        }
    }

    /// Warns, as GCC's C compiler does for each C source it compiles, about
    /// the options of other languages: `cc1: warning: command-line option
    /// '-fno-rtti' is valid for C++/D/ObjC++ but not for C`, none under
    /// `-w`, and errors under `-Werror` that stop the compilation. Under
    /// `-###` no compiler runs.
    fn warn_other_languages(&mut self) {
        if self.other_languages.is_empty()
            || self.errors != 0
            || self.dry_run
            || self.warning_options.iter().any(|option| option == "-w")
        {
            return;
        }
        let errors = self
            .warning_options
            .iter()
            .rev()
            .find(|option| matches!(option.as_str(), "-Werror" | "-Wno-error"))
            .is_some_and(|option| option == "-Werror");
        let sources = self
            .inputs
            .iter()
            .filter(|input| !input.dropped && input.kind == InputKind::C)
            .count();
        for _ in 0..sources {
            let mut text = String::new();
            for (option, languages) in &self.other_languages {
                _ = writeln!(
                    text,
                    "cc1: {}: command-line option '{option}' is valid for {languages} but not for \
                     C{}",
                    if errors { "error" } else { "warning" },
                    if errors { " [-Werror]" } else { "" }
                );
            }
            if errors {
                text.push_str("cc1: all warnings being treated as errors\n");
                self.errors += 1;
            }
            super::print(&text, true);
        }
    }

    /// Reports a warning of Clang's driver in `group`, which is on by
    /// default: suppressed by `-w` or `-Wno-GROUP`, an error under
    /// `-Werror` or `-Werror=GROUP`. The GCC personality reports none.
    fn clang_warning(&mut self, group: &str, message: std::fmt::Arguments<'_>) {
        // Clang's `-Wdeprecated` holds its `deprecated-…` groups.
        let parent = group.starts_with("deprecated-").then_some("deprecated");
        let names = |name: Option<&str>| name == Some(group) || (name.is_some() && name == parent);
        if self.compiler != Compiler::Clang
            || self.warning_options.iter().any(|option| option == "-w")
        {
            return;
        }
        // The warning is on by default, so `-Weverything`, which turns on
        // only the warnings no option has set, leaves it as it is.
        let mut enabled = true;
        let mut all_errors = false;
        let mut error = None;
        for option in &self.warning_options {
            let option = option.as_str();
            if names(option.strip_prefix("-W")) {
                enabled = true;
            } else if option == "-Wno-everything" || names(option.strip_prefix("-Wno-")) {
                enabled = false;
            } else if option == "-Werror" {
                all_errors = true;
            } else if option == "-Wno-error" {
                all_errors = false;
            } else if names(option.strip_prefix("-Werror=")) {
                enabled = true;
                error = Some(true);
            } else if names(option.strip_prefix("-Wno-error=")) {
                error = Some(false);
            }
        }
        if !enabled {
            return;
        }
        if error.unwrap_or(all_errors) {
            self.error(format_args!("{message} [-Werror,-W{group}]"));
        } else {
            self.invocation
                .warning(format_args!("{message} [-W{group}]"));
        }
    }

    /// Warns as Clang's driver does about the options it ignores, when it
    /// builds the job for each source it compiles (Clang 23.1.5,
    /// `Clang::ConstructJob`): first the GCC optimization flags, then the
    /// retired flags, each in order. Its compiler takes the C sources and
    /// the assembly it preprocesses; a link or a `.s` file draws no such
    /// warning.
    fn warn_ignored(&mut self) {
        let sources = self
            .inputs
            .iter()
            .filter(|input| {
                !input.dropped
                    && matches!(
                        input.kind,
                        InputKind::C | InputKind::Assembly { preprocessed: true }
                    )
            })
            .count();
        let ignored = std::mem::take(&mut self.ignored);
        for _ in 0..sources {
            for (kind, option) in &ignored {
                if *kind == ClangIgnored::Optimization {
                    self.clang_warning(
                        "ignored-optimization-argument",
                        format_args!("optimization flag '{option}' is not supported"),
                    );
                }
            }
            for (kind, option) in &ignored {
                if *kind == ClangIgnored::Deprecated {
                    self.clang_warning(
                        "unused-command-line-argument",
                        format_args!("the flag '{option}' has been deprecated and will be ignored"),
                    );
                }
            }
        }
    }

    /// Whether the command line names an input: a file, or a linker
    /// option the compiler counts as one. GCC counts `-l`, `-Wl,` and
    /// `-Xlinker`; Clang counts every linker input, `-z` and `-e` too.
    fn has_inputs(&self) -> bool {
        !self.inputs.is_empty()
            || self.linker_words.iter().any(|(_, word)| {
                self.compiler == Compiler::Clang
                    || word.starts_with("-l")
                    || word.starts_with("-Wl,")
                    || word.starts_with("-Xlinker ")
            })
    }

    /// Reads an option whose name is longer than a short option with a
    /// joined operand that it begins with, which each driver's option table
    /// matches first, its longest name winning (`-emit-llvm` is not `-e
    /// mit-llvm` to Clang, `-undef` not `-u ndef` to either), as measured
    /// against Clang 23's and GCC 13's drivers for every option of either
    /// beginning `-e`, `-u`, `-l`, `-L`, `-o`, `-x`, `-T`, `-z`, `-A`,
    /// `-B`, `-D`, `-U`, `-I`, `-F`, `-G` or `-R`. Options of Clang's table
    /// that its driver does not take (`-load`, `-lang-asm`,
    /// `-opt-record-file`, `-unoptimized-cfg`) stay the short options, as
    /// they do there. Returns whether `text` was such an option.
    fn long_option<'r>(&mut self, text: &str, rest: &mut impl Iterator<Item = &'r OsStr>) -> bool {
        if self.compiler == Compiler::Gcc {
            return self.gcc_long_option(text, rest);
        }
        match text {
            | "-emit-llvm" => self.emit_llvm = true,
            | "-emit-ast" | "-emit-cir" | "-emit-interface-stubs" | "-extract-api" => self
                .unsupported(
                    text,
                    "bcc writes no Clang AST, ClangIR, interface stubs or API description",
                ),
            // Clang takes these and does nothing with them in a C
            // compilation or a Linux link.
            | "-A-" | "-emit-merged-ifs" | "-emit-symbol-graph" | "-object"
            | "-use-spirv-backend" => self
                .positions
                .push((self.position, Unused::Joined(text.into()))),
            | "-undef" => self.out.push(text.into()),
            | "-I-" => self.error(format_args!(
                "'-I-' not supported, please use -iquote instead"
            )),
            // Darwin's linker options, which Clang's Linux link ignores.
            | "-exported_symbols_list"
            | "-lazy_framework"
            | "-lazy_library"
            | "-object-file-name"
            | "-umbrella"
            | "-undefined"
            | "-unexported_symbols_list" => match rest.next() {
                // Linker inputs, which Clang passes to the link in their
                // place, where a Linux linker refuses them.
                | Some(operand) if matches!(text, "-lazy_framework" | "-lazy_library") => {
                    let operand = operand.to_string_lossy();
                    self.linker_word(format!("{text} {operand}"));
                    self.out.push(format!("-Wl,{text},{operand}").into());
                },
                | Some(operand) => self.link_only(format!("{text} {}", operand.to_string_lossy())),
                | None => self.error(format_args!(
                    "argument to '{text}' is missing (expected 1 value)"
                )),
            },
            | _ if text.starts_with("-lifetime-safety-lifetimebound-macro=")
                || text.starts_with("-lifetime-safety-max-cfg-blocks=")
                || text.starts_with("-object-file-name=") =>
                self.positions
                    .push((self.position, Unused::Joined(text.into()))),
            | _ if text.starts_with("-unwindlib=") => self.unsupported(
                text,
                "bcc links with the unwinder the bundled Clang chooses",
            ),
            | _ if text.starts_with("-G") => {
                // The bare name takes the next argument as its value.
                if text == "-G" {
                    _ = rest.next();
                }
                let target = self
                    .target
                    .unwrap_or_else(|| host_target(self.invocation.personality));
                self.error(format_args!(
                    "unsupported option '-G' for target '{}'",
                    target.triple()
                ));
            },
            | _ if text.starts_with("-R") => self.remark_option(text),
            | _ if text.starts_with("-F") =>
                if text != "-F" || rest.next().is_some() {
                    self.unsupported(text, "bcc has no framework search");
                } else {
                    self.error(format_args!(
                        "argument to '-F' is missing (expected 1 value)"
                    ));
                },
            // `-e` and `-z` take their operand only as the next argument.
            | _ if text.len() > 2 && (text.starts_with("-e") || text.starts_with("-z")) =>
                self.unknown_argument(text),
            | _ => return false,
        }
        true
    }

    /// Clang's remark options: `-Rpass=` and its kin, and `-R` with a
    /// remark group or its `no-` form, which ask for remarks bcc does not
    /// write; any other `-R` is Clang's unknown remark option, in the
    /// `-Wunknown-warning-option` group.
    fn remark_option(&mut self, text: &str) {
        let driver = ["-Rpass=", "-Rpass-missed=", "-Rpass-analysis="]
            .iter()
            .any(|prefix| text.starts_with(prefix));
        let arena = crate::util::bump::Bump::new();
        if !driver
            && let Some(complaint) =
                crate::cli::warning_options::clang_remark_complaint(text, &arena)
        {
            self.clang_warning("unknown-warning-option", format_args!("{complaint}"));
        } else if !text.starts_with("-Rno-") {
            self.invocation.warning(format_args!(
                "'{text}' is ignored: bcc writes no optimization remarks"
            ));
        }
    }

    /// The GCC identity's [`State::long_option`]: GCC 13's driver passes
    /// `-export-dynamic` and the joined `-Tbss=`, `-Tdata=` and `-Ttext=` to
    /// the linker whole (`ld` sets a section's address from them), and
    /// gives `-undef` to its compiler. `-F DIR` adds a directory of Darwin
    /// frameworks, which GCC searches only on Darwin.
    fn gcc_long_option<'r>(
        &mut self,
        text: &str,
        rest: &mut impl Iterator<Item = &'r OsStr>,
    ) -> bool {
        if text.starts_with("-F") {
            if text == "-F" && rest.next().is_none() {
                self.error(format_args!("missing path after '-F'"));
            } else {
                self.invocation.warning(format_args!(
                    "'{text}' is ignored: GCC searches framework directories only on Darwin"
                ));
            }
        } else if text == "-undef" {
            self.out.push(text.into());
        } else if text == "-export-dynamic"
            || ["-Tbss=", "-Tdata=", "-Ttext="]
                .iter()
                .any(|prefix| text.starts_with(prefix))
        {
            self.link_only(text.into());
            self.out.push(format!("-Wl,{text}").into());
        } else if text == "-I-" {
            self.unsupported(
                text,
                "bcc always searches the including file's directory for quoted names; use -iquote",
            );
        } else {
            return false;
        }
        true
    }

    /// Clang's `-emit-llvm` under `-S` or `-c` asks bcc for LLVM IR or
    /// bitcode; Clang refuses it when linking, and `-E` and
    /// `-fsyntax-only` leave it unused.
    fn read_emit_llvm(&mut self) {
        if !self.emit_llvm || self.syntax_only {
            return;
        }
        if self.stages.is_empty() {
            self.error(format_args!("-emit-llvm cannot be used when linking"));
        } else if self
            .stages
            .iter()
            .all(|stage| matches!(*stage, "-S" | "-c"))
        {
            self.out.push("--emit-llvm".into());
        }
    }

    /// Records a linker option Clang reports as an unused linker input
    /// when the command line does not link, before it is added to
    /// [`State::out`].
    fn linker_word(&mut self, spelling: String) {
        self.linker_words.push((self.out.len(), spelling));
    }

    /// Records an option only the link uses, which Clang reports as unused
    /// when the command line does not link.
    fn link_only(&mut self, spelling: String) {
        self.positions.push((self.position, Unused::Link(spelling)));
    }

    /// The option and its operand, joined or the next argument, of an
    /// option that takes one: no operand when the command line ends first,
    /// which it reports as GCC's or Clang's driver does, and only that.
    fn operand<'r>(
        &mut self,
        text: &'r str,
        rest: &mut impl Iterator<Item = &'r OsStr>,
    ) -> Option<(&'static str, Option<&'r OsStr>)> {
        const OTHER: [&str; 16] = [
            "-target",
            "--target",
            "--sysroot",
            "-isysroot",
            "-Xpreprocessor",
            "-Xassembler",
            "-Xclang",
            "-Xbcc",
            "-T",
            "-u",
            "-z",
            "-e",
            "--entry",
            "--param",
            "-B",
            "-imacros",
        ];
        let option = OPERAND_OPTIONS
            .into_iter()
            .chain(OTHER)
            .filter(|option| text.starts_with(option))
            .max_by_key(|option| option.len())?;
        let joined = &text[option.len()..];
        // Only options whose operand may be joined take a longer spelling.
        let joined = match joined.strip_prefix('=') {
            | Some(value) if option.starts_with("--") => value,
            | _ if joined.is_empty() => "",
            | _ if option.len() > 2
                && !matches!(option, "-include" | "-isystem" | "-iquote" | "-idirafter")
                && !option.starts_with("-M") =>
                return None,
            | _ => joined,
        };
        if joined.is_empty() {
            let operand = rest.next();
            if operand.is_none() {
                if self.compiler == Compiler::Clang && self.zig.is_none() {
                    self.error(format_args!(
                        "argument to '{option}' is missing (expected 1 value)"
                    ));
                } else {
                    self.error(format_args!("missing argument to '{option}'"));
                }
            }
            Some((option, operand))
        } else {
            Some((option, Some(OsStr::new(joined))))
        }
    }

    /// Passes on a `-g` option that asks for debug information, which the
    /// driver reads in order (`arguments.rs`), and diagnoses a level or
    /// DWARF version the compiler refuses. Options that shape the output
    /// bcc does not write (`-gsplit-dwarf`, `-gz`, `-gstrict-dwarf`,
    /// `-gcodeview` and others) neither ask for it nor change anything, as
    /// measured against GCC 14.2 and Clang 23: alone, none writes a
    /// `.debug_info` section.
    fn debug_option(&mut self, text: &str) {
        let gcc = self.compiler == Compiler::Gcc;
        let level = text
            .strip_prefix("-ggdb")
            .or_else(|| text.strip_prefix("-g"))
            .filter(|digits| {
                !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
            });
        if let Some(level) = level {
            if level.parse::<u32>().is_ok_and(|level| level <= 3) {
                self.out.push(text.into());
            } else if gcc {
                self.error(format_args!("debug output level '{level}' is too high"));
            } else {
                self.unknown_argument(text);
            }
            return;
        }
        if let Some(version) = text.strip_prefix("-gdwarf-") {
            let last = if gcc { 5 } else { 6 };
            if version
                .parse::<u32>()
                .is_ok_and(|version| (2..=last).contains(&version))
            {
                self.out.push(text.into());
            } else if gcc {
                self.error(format_args!("dwarf version {version} is not supported"));
            } else {
                self.unknown_argument(text);
            }
            return;
        }
        let acts = match text {
            | "-g" | "-ggdb" | "-gdwarf" | "-gcolumn-info" | "-gno-column-info" => true,
            | "-gline-tables-only" | "-gmlt" => !gcc,
            | "-gtoggle" => gcc,
            | _ => false,
        };
        if acts {
            self.out.push(text.into());
        }
    }

    /// Translates an option with its operand.
    fn with_operand(&mut self, option: &'static str, operand: &OsStr) {
        let lossy = operand.to_string_lossy();
        match option {
            | "-target" | "--target" => match target_named(&lossy) {
                | Some(target) => self.target = Some(target),
                | None => self.error(format_args!(
                    "unsupported target '{lossy}'; bcc supports x86_64-unknown-linux-gnu, \
                     x86_64-unknown-linux-musl, x86_64-w64-windows-gnu and x86_64-pc-windows-msvc"
                )),
            },
            | "--sysroot" | "-isysroot" => self.sysroot = Some(operand.into()),
            // The last wins, except that GCC's `-Wp,-MD,FILE` beats any `-MF`.
            | "-MF" =>
                if self.compiler == Compiler::Clang || !self.preprocessor_dependency_file {
                    self.dependency_file = Some(operand.into());
                },
            | "-Xpreprocessor" => {
                let mut none = std::iter::empty();
                drop(self.argument(operand, &mut none));
            },
            | "-Xbcc" => {
                self.invocation.forwarded(operand.as_ref());
                self.out.push(operand.into());
            },
            | "-Xassembler" => {
                self.out.push("-Xassembler".into());
                self.out.push(operand.into());
            },
            | "-o" => self.outputs.push(operand.into()),
            // Tuning parameters of GCC's optimizers.
            | "--param" => {},
            // GCC manual, "Directory Options": where the driver finds the
            // programs it runs, of which bcc runs only the assembler.
            | "-B" => {
                self.out.push("-B".into());
                self.out.push(operand.into());
                self.invocation.warning(format_args!(
                    "'-B {lossy}' finds only the system assembler: bcc links with its bundled \
                     linker"
                ));
            },
            | "-Xclang" => self.unsupported(
                &format!("-Xclang {lossy}"),
                "bcc has no Clang frontend options",
            ),
            | "-imacros" => self.unsupported(option, "bcc does not implement -imacros"),
            | "-T" | "-u" | "-z" | "-e" | "--entry" => {
                let option = match option {
                    | "--entry" => "-e",
                    | other => other,
                };
                // Clang reads `-z` and `-e` as linker inputs, and `-T` and
                // `-u` as options of the link.
                if matches!(option, "-T" | "-u") {
                    self.link_only(format!("{option} {lossy}"));
                } else {
                    self.linker_word(format!("{option} {lossy}"));
                }
                self.out.push(format!("-Wl,{option},{lossy}").into());
            },
            | _ => {
                match option {
                    | "-x" => self.language = kind_of_language(&lossy),
                    | "-l" => self.linker_word(format!("-l{lossy}")),
                    | "-Xlinker" => self.linker_word(format!("-Xlinker {lossy}")),
                    | "-L" => self.link_only(format!("-L{lossy}")),
                    | _ => {},
                }
                self.out.push(option.into());
                self.out.push(operand.into());
            },
        }
    }

    /// Translates an option without an operand.
    fn flag(&mut self, text: &str) {
        // Clang's driver reads its inlining options together, once it has
        // them all; GCC's `-finline` and `-fno-inline` are bcc's own.
        if self.compiler == Compiler::Clang && self.inlining.read(text) {
            return;
        }
        // The options Clang takes and ignores, and the aliases it defines
        // without a name of their own.
        if self.compiler == Compiler::Clang
            && let Some(ignored) = clang_ignored(text)
        {
            match ignored {
                | ClangIgnored::Optimization | ClangIgnored::Deprecated =>
                    self.ignored.push((ignored, text.into())),
                | ClangIgnored::Silent => {},
                | ClangIgnored::Alias(option) => self.flag(option),
            }
            return;
        }
        // Each compiler knows its own `-f` flags, and the personality
        // refuses the other compiler's as its compiler does, unless bcc's
        // own command line has the flag and neither compiler does
        // (`known::bcc_own`).
        if text.starts_with("-f") && !self.knows_flag(text) && !known::bcc_own(text) {
            match self.compiler {
                | Compiler::Gcc => self.unrecognized.push(text.into()),
                | Compiler::Clang => self.unknown_argument(text),
            }
            return;
        }
        if text.starts_with("-m") {
            self.x86_options.push(text.into());
        }
        if matches!(text, "-MD" | "-MMD") {
            if self.dependency_mode.as_deref() != Some(OsStr::new("-MMD")) {
                self.dependency_mode = Some(text.into());
            }
            return;
        }
        if text == "-w"
            || (text.starts_with("-W")
                && !["-Wl,", "-Wa,", "-Wp,"]
                    .iter()
                    .any(|prefix| text.starts_with(prefix)))
        {
            self.warning_options.push(text.into());
            if text.starts_with("-W") && self.read_warning_option(text) {
                return;
            }
        }
        if matches!(text, "-shared" | "-static" | "-r") {
            self.pie_overridden = true;
        }
        if text.starts_with("-Wl,") {
            self.linker_word(text.into());
        } else if LINK_ONLY_OPTIONS.contains(&text) {
            self.link_only(text.into());
        }
        // Intel's options for which of its libraries the link takes, which
        // bcc's links never take; and its advice for OpenMP.
        if self.icx.is_some() {
            if matches!(text, "-static-intel" | "-shared-intel")
                || text == "-no-intel-lib"
                || text.starts_with("-no-intel-lib=")
            {
                self.link_only(text.into());
                return;
            }
            if text == "-fopenmp" {
                self.clang_warning(
                    "recommended-option",
                    format_args!("use of '-qopenmp' recommended over '-fopenmp'"),
                );
            }
        }
        // Clang's choice of assembler (Clang command line argument
        // reference, -fintegrated-as).
        if self.compiler == Compiler::Clang {
            let assembler = match text {
                | "-fintegrated-as" => Some("--assembler=integrated"),
                | "-fno-integrated-as" => Some("--assembler=system"),
                | _ => None,
            };
            if let Some(assembler) = assembler {
                self.out.push(assembler.into());
                return;
            }
        }
        // Each compiler has its own spellings of these.
        if is_diagnostic_presentation(text) && !knows(self.compiler, text) {
            match self.compiler {
                | Compiler::Gcc => self.unrecognized.push(text.into()),
                | Compiler::Clang => self.unknown_argument(text),
            }
            return;
        }
        // A later `-O` option takes the `-Ofast`s back, unless another
        // `-Ofast` follows it.
        if text.starts_with("-O") && text != "-Ofast" && self.ofast == Ofast::Last {
            self.ofast = Ofast::Earlier;
        }
        // Clang's floating-point models: `precise` is its default
        // semantics, `fast` gives up all but NaNs and infinities,
        // `aggressive` is `-ffast-math`, and `strict` asks for rounding
        // math and strict exception behavior.
        if self.compiler == Compiler::Clang {
            match text {
                | "-ffast-math" => self.basic_complex = Some("-ffast-math"),
                | "-fno-fast-math" => self.basic_complex = None,
                | _ => {},
            }
            let model = match text {
                | "-ffp-model=precise" => Some("precise"),
                | "-ffp-model=fast" => Some("fast"),
                | "-ffp-model=aggressive" => Some("aggressive"),
                | "-ffp-model=strict" => Some("strict"),
                | _ => None,
            };
            if let Some(value) = text.strip_prefix("-ffp-model=")
                && model.is_none()
            {
                self.error(format_args!(
                    "unsupported argument '{value}' to option '-ffp-model='"
                ));
                return;
            }
            if let Some(model) = model {
                self.fp_model_option(model);
                return;
            }
            if text.starts_with("-ffp-eval-method=") {
                self.eval_method = true;
            }
        }
        // Clang's own floating-point options, which bcc implements and GCC
        // does not know; its warning options are `read_warning_option`'s.
        let clang_only = self.compiler == Compiler::Gcc
            && matches!(
                text,
                "-fhonor-nans"
                    | "-fno-honor-nans"
                    | "-fhonor-infinities"
                    | "-fno-honor-infinities"
                    | "-fapprox-func"
                    | "-fno-approx-func"
            );
        // GCC does not recognize an unknown `-std=`, whichever follows it.
        // Clang's compiler reads only the last `-std=` and refuses an
        // unknown value there, so bcc keeps it until the compilation runs
        // (`plan`); a known one replaces it.
        if let Some(value) = text.strip_prefix("-std=") {
            let known = crate::configuration::LanguageMode::parse(value).is_some();
            if self.compiler == Compiler::Clang {
                self.bad_standard = (!known).then(|| text.to_owned());
            }
            if !known {
                if self.compiler == Compiler::Gcc {
                    self.unrecognized.push(text.into());
                }
                return;
            }
        }
        // `Plan::machine_options` warns about these off Linux, once it knows
        // the target.
        if is_hardening_option(text) && (text == "-pg" || knows(self.compiler, text)) {
            if is_sanitizer_option(text) && !self.sanitizer_names(text) {
                return;
            }
            self.machine.push(text.into());
            self.out.push(text.into());
            return;
        }
        // Clang knows GCC's `-fmax-errors=` and leaves it unused, keeping
        // its own `-ferror-limit=`, which GCC does not know.
        if self.compiler == Compiler::Clang && text.starts_with("-fmax-errors=") {
            return;
        }
        if self.compiler == Compiler::Gcc && text.starts_with("-ferror-limit=") {
            self.unrecognized.push(text.into());
            return;
        }
        let clang = self.compiler == Compiler::Clang;
        // A feature's `-mno-` option the identity's compiler lacks is
        // unknown to it, whatever the option lists of GCC 15's driver say
        // (GCC 14 has no `-mno-avx10.2`).
        if crate::target::is_feature_disable_only(text) && !known::takes_feature_option(clang, text)
        {
            match self.compiler {
                | Compiler::Gcc => self.unrecognized.push(text.into()),
                | Compiler::Clang => self.unknown_argument(text),
            }
            return;
        }
        // A `-mG` that bcc does not implement gives back, in its place among
        // the `-mno-` options bcc reads, what G and what it needs an earlier
        // one took, as both compilers read their options in order:
        // `-mno-abm -mabm` keeps the processor's LZCNT.
        if let Some(name) = crate::target::restored_feature_option(text)
            && knows(self.compiler, text)
        {
            self.out
                .push(format!("{}{name}", crate::target::RESTORED_FEATURE).into());
        }
        if !clang_only
            && (PLAIN_OPTIONS.contains(&text)
                || text.starts_with("-std=")
                || text.starts_with("-O")
                || text.starts_with("-Wl,")
                || text.starts_with("-fdiagnostics-format=")
                || (implements_language_option(text)
                    && known::takes_feature_option(clang, text)
                    // `machine_options` reads it with `-muintr`.
                    && text != "-mno-uintr"))
        {
            self.out.push(text.into());
            return;
        }
        if text == "-save-temps" {
            self.save_temps = Some(SaveTemps::Plain);
            return;
        }
        if text == "-save-temps=cwd" {
            self.save_temps = Some(SaveTemps::WorkingDirectory);
            return;
        }
        if text == "-save-temps=obj" {
            self.save_temps = Some(SaveTemps::OutputDirectory);
            return;
        }
        if text.starts_with("-g") {
            self.debug_option(text);
            return;
        }
        if IGNORED_OPTIONS.contains(&text) {
            return;
        }
        if text.starts_with("-Wa,") {
            // bcc passes assembler options to its assembly inputs.
            self.out.push(text.into());
            return;
        }
        if text.starts_with("-specs=") {
            self.invocation.warning(format_args!(
                "'{text}' is ignored: bcc does not read GCC spec files"
            ));
            return;
        }
        if let Some(options) = text.strip_prefix("-Wp,") {
            // Preprocessor options, comma-separated; `-MD` and `-MMD` take
            // their file here, as GCC passes them to its preprocessor.
            // A query there is the preprocessor's, not the driver's.
            let queries = self.queries.len();
            let mut pieces = options.split(',').map(OsStr::new);
            while let Some(piece) = pieces.next() {
                // GCC passes an empty one on to its compiler as a file name,
                // which Clang leaves out.
                if piece.is_empty() {
                    if self.compiler == Compiler::Gcc
                        && !self.compiler_option_errors.contains(&None)
                    {
                        self.compiler_option_errors.push(None);
                    }
                    continue;
                }
                if let Some(plan) = self.argument(piece, &mut pieces) {
                    drop(plan);
                }
                if matches!(piece.to_str(), Some("-MD" | "-MMD")) {
                    match pieces.next() {
                        | Some(file) => {
                            self.dependency_file = Some(file.into());
                            self.preprocessor_dependency_file = true;
                        },
                        | None => self.error(format_args!("missing argument to '-MF'")),
                    }
                }
            }
            self.queries.truncate(queries);
            return;
        }
        // GCC's loop distribution into library calls, which LLVM's loop
        // idioms are; bcc stops them by not treating those functions as
        // builtins. Clang knows no such option, and musl's configure tells
        // the compilers apart by it.
        if text == "-fno-tree-loop-distribute-patterns" && self.compiler == Compiler::Gcc {
            for name in ["memset", "memcpy", "memmove"] {
                self.out.push(format!("-fno-builtin-{name}").into());
            }
            return;
        }
        // The linker: Clang runs any `ld.NAME` it finds, or a path; GCC
        // knows only these four (GCC 14, `common.opt`), and refuses the rest
        // as unrecognized options.
        if let Some(linker) = text.strip_prefix("-fuse-ld=") {
            if self.compiler == Compiler::Gcc && !matches!(linker, "bfd" | "gold" | "lld" | "mold")
            {
                self.unrecognized.push(text.into());
            } else {
                self.out.push(format!("--linker={linker}").into());
                self.linker = Some(linker.into());
            }
            return;
        }
        // MinGW-w64's driver options, which the lists of a Linux GCC lack.
        if matches!(
            text,
            "-mwindows" | "-mconsole" | "-mthreads" | "-municode" | "-mdll"
        ) {
            self.machine.push(text.into());
            return;
        }
        // `-Werror=NAME` and `-Wno-error=NAME` name the warning `-WNAME`.
        let known = knows(self.compiler, text)
            || text
                .strip_prefix("-Werror=")
                .or_else(|| text.strip_prefix("-Wno-error="))
                .is_some_and(|name| knows(self.compiler, &format!("-W{name}")));
        if text.starts_with("-W") {
            // GCC ignores an unknown `-Wno-` option; Clang warns about an
            // unknown warning option, which bcc's own parser does.
            if known || (self.compiler == Compiler::Gcc && text.starts_with("-Wno-")) {
                return;
            }
            if self.compiler == Compiler::Clang {
                self.out.push(text.into());
                return;
            }
        } else if known && text.starts_with("-m") {
            self.machine.push(text.into());
            return;
        } else if known && text.starts_with("-f") {
            // GCC's old name for `-fexceptions`, which it takes with a
            // warning: GCC 14, `gcc/c-family/c.opt`.
            let text = match text {
                | "-fhandle-exceptions" | "-fno-handle-exceptions"
                    if self.compiler == Compiler::Gcc =>
                {
                    self.invocation.warning(format_args!(
                        "'-fhandle-exceptions' has been renamed '-fexceptions' (and is now on by \
                         default)"
                    ));
                    if text == "-fhandle-exceptions" {
                        "-fexceptions"
                    } else {
                        "-fno-exceptions"
                    }
                },
                | _ => text,
            };
            // bcc's own `-fexceptions`, which the last of the pair decides
            // (`finish`).
            if let "-fexceptions" | "-fno-exceptions" = text {
                self.exceptions = text == "-fexceptions";
                return;
            }
            if let "-fnon-call-exceptions" | "-fno-non-call-exceptions" = text {
                if self.compiler == Compiler::Gcc {
                    self.non_call_exceptions = text == "-fnon-call-exceptions";
                }
                return;
            }
            let target = self
                .target
                .unwrap_or_else(|| host_target(self.invocation.personality));
            self.treat(text, target);
            return;
        }
        match self.compiler {
            | Compiler::Gcc => self.unrecognized.push(text.into()),
            | Compiler::Clang => self.unknown_argument(text),
        }
    }

    /// Applies [`treatment`] to the deferred `-m` options for `target`.
    /// `-mwindows` on MinGW-w64 links a GUI program, as GCC's driver does.
    /// Returns what they ask of the compilation: the last of `-mmmx` and
    /// `-mno-mmx` decides whether `__MMX__` stays defined, and the last of
    /// `-muintr` and `-mno-uintr` whether the processor has user interrupts,
    /// as in both compilers. GCC's `-mgeneral-regs-only` holds on System V
    /// targets, where handlers need it; other uses stay refused.
    fn machine_options(&mut self, target: Target, personality: Personality) -> MachineOptions {
        let linux = matches!(target, Target::LinuxGnu | Target::LinuxMusl);
        let mut machine = MachineOptions {
            mmx:               true,
            general_regs_only: false,
            user_interrupts:   false,
        };
        self.incompatible_sanitizers();
        let mut no_user_interrupts = false;
        for option in std::mem::take(&mut self.machine) {
            if option == "-mwindows" && target == Target::WindowsGnu {
                self.out.push("-Wl,--subsystem,windows".into());
            } else if option == "-mgeneral-regs-only" && linux && personality == Personality::Gcc {
                machine.general_regs_only = true;
            } else if target == Target::LinuxMusl && is_sanitizer_option(&option) {
                // The bundled run-time libraries are glibc's.
                self.treat(&option, target);
            } else if linux && is_hardening_option(&option) {
                // `Cli::code_options` gives Linux these.
            } else if let "-muintr" | "-mno-uintr" = option.as_str()
                && (linux || option == "-mno-uintr")
            {
                machine.user_interrupts = option == "-muintr";
                no_user_interrupts = option == "-mno-uintr";
            } else {
                no_user_interrupts &= option != "-muintr";
                if let "-mmmx" | "-mno-mmx" = option.as_str() {
                    machine.mmx = option == "-mmmx";
                }
                // Ignored with the warning below, as build systems pass
                // them by default: bcc's own command line would refuse them.
                if is_protection_option(&option) {
                    self.out.retain(|kept| *kept != *option.as_str());
                }
                self.treat(&option, target);
            }
        }
        // A processor's UINTR goes, as in both compilers.
        if no_user_interrupts {
            self.out.push("-mno-uintr".into());
        }
        if self.exceptions {
            self.out.push("-fexceptions".into());
        }
        if self.non_call_exceptions {
            self.out.push("-fnon-call-exceptions".into());
        }
        // Each driver's own decision about the unwind tables, which
        // bcc's command line then follows (`unwind_tables`).
        let driver = match self.compiler {
            | Compiler::Gcc => Driver::Gcc,
            | Compiler::Clang => Driver::Clang,
        };
        let tables = UnwindTables::of(
            self.out.iter().filter_map(|option| option.to_str()),
            self.exceptions || self.non_call_exceptions,
        );
        if let Some(option) = tables.correction(driver, target) {
            self.out.push(option.into());
        }
        machine
    }

    /// Whether bcc can do what each name in the sanitizer option `text` asks,
    /// reporting the compiler's error for a name it does not take there and
    /// bcc's for a sanitizer bcc does not have. Turning a sanitizer off, or
    /// saying how one it lacks would report, changes nothing, so any name the
    /// compiler knows is accepted there; a group whose checks bcc writes only
    /// some of (Clang's `undefined` holds `function`) is accepted for those.
    /// GCC manual, "Instrumentation Options"; Clang,
    /// "`UndefinedBehaviorSanitizer`".
    fn sanitizer_names(&mut self, text: &str) -> bool {
        let Some(
            option @ SanitizerOption {
                kind,
                enable,
                names: Some(names),
            },
        ) = SanitizerOption::parse(text)
        else {
            return true;
        };
        let clang = self.compiler == Compiler::Clang;
        let spelling = option.spelling();
        for name in names.split(',') {
            let named = Named::of(name, clang);
            let not_taken = match named {
                | None => true,
                | Some(Named::All) => kind == ListKind::Sanitize && enable,
                | Some(Named::Checks(_)) =>
                    kind == ListKind::Recover && enable && matches!(name, "unreachable" | "return"),
                | Some(Named::Address | Named::Thread | Named::Other) =>
                    kind == ListKind::Trap && enable,
            };
            if not_taken {
                match (self.compiler, named) {
                    | (Compiler::Gcc, None) => self.error(format_args!(
                        "unrecognized argument to '{spelling}' option: '{name}'"
                    )),
                    | (Compiler::Gcc, Some(Named::All)) =>
                        self.error(format_args!("'-fsanitize=all' option is not valid")),
                    | (Compiler::Gcc, _) =>
                        self.error(format_args!("'{spelling}{name}' is not supported")),
                    | (Compiler::Clang, _) => self.error(format_args!(
                        "unsupported argument '{name}' to option '{spelling}'"
                    )),
                }
                return false;
            }
            let missing = match named {
                | Some(Named::Checks(checks)) =>
                    kind == ListKind::Sanitize && !checks.intersects(UbChecks::IMPLEMENTED),
                | Some(Named::Other) => kind == ListKind::Sanitize,
                | Some(Named::Address) => kind == ListKind::Recover,
                | _ => false,
            };
            if enable && missing {
                self.unsupported(text, super::unimplemented::SANITIZERS);
                return false;
            }
        }
        true
    }

    /// `AddressSanitizer` and `ThreadSanitizer` lay out memory differently, so
    /// each compiler refuses the two together, in its own words.
    fn incompatible_sanitizers(&mut self) {
        let gcc = self.compiler == Compiler::Gcc;
        let mut undefined = UndefinedSanitizer::initial(gcc);
        let (mut address, mut thread) = (false, false);
        for option in &self.machine {
            if let Some(option) = SanitizerOption::parse(option) {
                undefined.apply(option, &mut address, &mut thread);
            }
        }
        let frameless = self
            .out
            .iter()
            .rfind(|option| {
                *option == "-fomit-frame-pointer" || *option == "-fno-omit-frame-pointer"
            })
            .is_some_and(|option| option == "-fomit-frame-pointer");
        if frameless && self.machine.iter().any(|option| option == "-pg") {
            match self.compiler {
                | Compiler::Gcc => self.error(format_args!(
                    "-pg and -fomit-frame-pointer are incompatible"
                )),
                | Compiler::Clang => self.error(format_args!(
                    "invalid argument '-fomit-frame-pointer' not allowed with '-pg'"
                )),
            }
        }
        if address && thread {
            match self.compiler {
                | Compiler::Gcc => self.error(format_args!(
                    "'-fsanitize=thread' is incompatible with '-fsanitize=address'"
                )),
                | Compiler::Clang => self.error(format_args!(
                    "invalid argument '-fsanitize=address' not allowed with '-fsanitize=thread'"
                )),
            }
        }
    }

    /// Ignores, warns about or refuses a known option bcc does not
    /// implement, as [`treatment`] decides.
    fn treat(&mut self, option: &str, target: Target) {
        // GCC's C compiler warns about C++'s `-frtti`, which libtool's
        // `-fno-rtti -fno-exceptions` check looks for.
        if self.compiler == Compiler::Gcc && matches!(option, "-frtti" | "-fno-rtti") {
            self.other_languages
                .push((option.to_owned(), "C++/D/ObjC++"));
            return;
        }
        match treatment(option, target) {
            | Treatment::Ignore => {},
            | Treatment::Warn(why) => self
                .invocation
                .warning(format_args!("'{option}' is ignored: {why}")),
            | Treatment::Reject(why) => self.unsupported(option, why),
            | Treatment::WrongTarget => match self.compiler {
                | Compiler::Gcc => match option.strip_prefix("-march=") {
                    | Some(architecture) => self.error(format_args!(
                        "bad value '{architecture}' for '-march=' switch"
                    )),
                    | None =>
                        self.error(format_args!("unrecognized command-line option '{option}'")),
                },
                | Compiler::Clang => {
                    let option = if option.starts_with("-march=") {
                        "-march="
                    } else {
                        option
                    };
                    self.error(format_args!(
                        "unsupported option '{option}' for target '{}'",
                        target.triple()
                    ));
                },
            },
        }
    }

    /// An option the compiler knows that would change the program in a way
    /// bcc cannot follow.
    fn unsupported(&mut self, option: &str, why: &str) {
        self.error(format_args!("'{option}' is not supported: {why}"));
    }

    /// The text that answers `query` for the whole command line, under
    /// its `--target` and `--sysroot`.
    fn answer(&self, query: &Query) -> String {
        let personality = self.invocation.personality;
        let target = self.target.unwrap_or_else(|| host_target(personality));
        if let Some(zig) = self.zig {
            match query {
                | Query::DumpMachine | Query::Triple => return format!("{}\n", zig.machine),
                | Query::DumpVersion => return format!("{}\n", zig::CLANG_VERSION),
                | Query::Version => return zig::Defaults::banner(&zig.triple),
                | _ => {},
            }
        }
        if self.icx.is_some() {
            match query {
                | Query::DumpVersion => return format!("{}\n", icx::CLANG_VERSION),
                | Query::Version => return icx::banner(target),
                | _ => {},
            }
        }
        match query {
            | Query::DumpMachine | Query::Triple =>
                if personality == Personality::Gcc {
                    format!("{}\n", version::gcc_machine(target))
                } else {
                    format!("{}\n", target.triple())
                },
            | Query::DumpVersion => format!("{}\n", version::dump_version(personality)),
            | Query::DumpFullVersion => format!("{}\n", version::GCC_VERSION),
            | Query::Help => help(personality, &self.invocation.name),
            | Query::Version => version::banner(personality, &self.invocation.name, target),
            | Query::SearchDirectories => self.search_directories(personality, target),
            // GCC and Clang print a file they do not find as named.
            | Query::FileName(name) => format!("{}\n", self.library_file(name, target)),
            | Query::LibgccFileName => format!("{}\n", self.library_file("libgcc.a", target)),
            // GCC's `-print-prog-name=ld` names the linker `-fuse-ld=` chose,
            // `ld.bfd` or `ld.gold`, as its collect2 runs it; `lld` and the
            // default are the bundled LLD bcc runs. Clang's ignores the
            // option and names its default linker.
            | Query::ProgramName(name)
                if name == "ld"
                    && personality == Personality::Gcc
                    && let Some(linker) =
                        self.linker.as_deref().filter(|&linker| linker != "lld") =>
                format!("ld.{linker}\n"),
            | Query::ProgramName(name) => format!("{}\n", version::program_name(name)),
            | Query::Multiarch => format!("{}\n", version::gcc_machine(target)),
            | Query::MultiLib if personality == Personality::Gcc => ".;\n".into(),
            | Query::MultiLib => ".;@m64\n".into(),
            | Query::MultiDirectory => ".\n".into(),
            | Query::MultiOsDirectory => "../lib\n".into(),
            | Query::ResourceDirectory => format!(
                "{}\n",
                bundled_clang_answer("-print-resource-dir", target).unwrap_or_default()
            ),
            | Query::RuntimeDirectory => format!(
                "{}\n",
                bundled_clang_answer("-print-runtime-dir", target).unwrap_or_default()
            ),
            // GCC prints nothing when no root is selected.
            | Query::Sysroot => self
                .sysroot
                .as_deref()
                .map_or_default(|sysroot| format!("{}\n", sysroot.to_string_lossy())),
        }
    }

    /// What `-print-search-dirs` prints: GCC's `install:` line, which Clang
    /// has not, then where the programs are found and the directories the
    /// bundled clang links from, or, without one, the directory holding
    /// libgcc when the system has one and the target's library directories.
    fn search_directories(&self, personality: Personality, target: Target) -> String {
        let directory_of = |file: &str| {
            Path::new(file)
                .parent()
                .map_or_default(|directory| directory.to_string_lossy().into_owned())
        };
        let install = (personality == Personality::Gcc).then(|| {
            let directory = std::env::current_exe()
                .ok()
                .and_then(|program| program.parent().map(Path::to_path_buf))
                .map_or_default(|directory| directory.to_string_lossy().into_owned());
            format!("install: {directory}/\n")
        });
        // The directories the link searches are the bundled clang's, which
        // libtool reads as the system's (`sys_lib_search_path_spec`) and so
        // gives no run path.
        let libraries = self
            .clang_search_line("libraries: =", target)
            .unwrap_or_else(|| {
                let libgcc = self.library_file("libgcc.a", target);
                let libgcc = if libgcc == "libgcc.a" {
                    String::new()
                } else {
                    format!("{}:", directory_of(&libgcc))
                };
                format!("{libgcc}/usr/lib/{}:/usr/lib", version::gcc_machine(target))
            });
        format!(
            "{}programs: ={}\nlibraries: ={libraries}\n",
            install.unwrap_or_default(),
            directory_of(&version::program_name("ld")),
        )
    }

    /// The rest of the line of the bundled clang's `-print-search-dirs`
    /// for `target` that starts with `prefix`.
    fn clang_search_line(&self, prefix: &str, target: Target) -> Option<String> {
        let mut command = std::process::Command::new(version::program_name("clang"));
        _ = command
            .arg(format!("--target={}", target.triple()))
            .arg("-print-search-dirs");
        if let Some(sysroot) = &self.sysroot {
            _ = command.arg("--sysroot").arg(sysroot);
        }
        let output = command
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(str::to_owned)
    }

    /// The path the bundled clang finds for the library or start file
    /// `name` on `target`, under `--sysroot` if given, or `name` itself.
    fn library_file(&self, name: &str, target: Target) -> String {
        let mut command = std::process::Command::new(version::program_name("clang"));
        _ = command
            .arg(format!("--target={}", target.triple()))
            .arg(format!("-print-file-name={name}"));
        if let Some(sysroot) = &self.sysroot {
            _ = command.arg("--sysroot").arg(sysroot);
        }
        command
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .trim_end()
                    .to_owned()
            })
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| name.to_owned())
    }

    fn error(&mut self, message: std::fmt::Arguments<'_>) {
        self.errors += 1;
        // zig stops at its first error, which Clang's driver reports.
        if self.zig.is_none() || self.errors == 1 {
            self.invocation.error(message);
        }
    }

    /// Whether this personality's compiler knows the `-f` flag `text`:
    /// GCC's `--help` lists, where `-fno-` negates any flag, or Clang's own
    /// spelling ([`known::clang_knows_flag`]).
    fn knows_flag(&self, text: &str) -> bool {
        match self.compiler {
            | Compiler::Gcc => knows(Compiler::Gcc, text),
            | Compiler::Clang => known::clang_knows_flag(text),
        }
    }

    /// An option Clang does not know: `clang: error: unknown argument:
    /// '-ffoo'`, or zig's `error: unknown clang option: "-ffoo"`, which
    /// stops it.
    fn unknown_argument(&mut self, text: &str) {
        if self.zig.is_some() {
            self.errors += 1;
            if self.errors == 1 {
                super::print(&format!("error: unknown clang option: \"{text}\"\n"), true);
            }
        } else {
            self.error(format_args!("unknown argument: '{text}'"));
        }
    }
}

/// The value of GCC's joined warning option `option=value`, among those bcc
/// reads: the level of `-Wformat=` or `-Wunused-const-variable=`, which GCC
/// takes from 0 to 2 in any decimal or hexadecimal spelling, that of
/// `-Wimplicit-fallthrough=`, from 0 to 5, or the form `-Wnormalized=`
/// names; with GCC's error for any other. `None` for other options.
/// GCC 14, `gcc/opts-common.cc`: `integral_argument` and
/// `cmdline_handle_error`.
fn gcc_value(option: &str, value: &str) -> Option<Result<String, String>> {
    let highest = match option {
        | "-Wformat" | "-Wunused-const-variable" => 2,
        | "-Wimplicit-fallthrough" => 5,
        | _ => 0,
    };
    match option {
        | "-Wformat" | "-Wunused-const-variable" | "-Wimplicit-fallthrough" =>
            Some(match crate::configuration::gcc_integral_argument(value) {
                | None => Err(format!(
                    "argument to '{option}=' should be a non-negative integer"
                )),
                | Some(level) if (0..=highest).contains(&level) => Ok(format!("{level}")),
                | Some(_) => Err(format!(
                    "argument to '{option}=' is not between 0 and {highest}"
                )),
            }),
        | "-Wnormalized" => Some(match value {
            | "id" | "nfc" | "nfkc" | "none" => Ok(value.into()),
            | _ => Err(format!(
                "argument '{value}' to '-Wnormalized' not recognized"
            )),
        }),
        | _ => None,
    }
}

/// What the bundled Clang prints for `query`, when it runs and succeeds.
pub(super) fn bundled_clang_answer(query: &str, target: Target) -> Option<String> {
    let output = std::process::Command::new(version::program_name("clang"))
        .arg(format!("--target={}", target.triple()))
        .arg(query)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(
        String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned(),
    )
}

/// `path` as the file it names, however it is spelled: from the root, through
/// its directory when the file does not exist yet.
fn resolved_output(path: &Path) -> PathBuf {
    if let Ok(full) = std::fs::canonicalize(path) {
        return full;
    }
    let directory = match path.parent() {
        | Some(parent) if !parent.as_os_str().is_empty() => parent,
        | _ => Path::new("."),
    };
    match (std::fs::canonicalize(directory), path.file_name()) {
        | (Ok(directory), Some(name)) => directory.join(name),
        | _ => path.to_path_buf(),
    }
}

/// `arguments` without the options that write a dependency file.
fn without_dependency_options(arguments: Vec<OsString>) -> Vec<OsString> {
    let mut kept = Vec::with_capacity(arguments.len());
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            | Some("-MD" | "-MMD") => (),
            | Some("-MF" | "-MT" | "-MQ") => drop(arguments.next()),
            | _ => kept.push(argument),
        }
    }
    kept
}

/// `--help`.
fn help(personality: Personality, name: &str) -> String {
    let compiler = match personality {
        | Personality::Gcc => "GCC",
        | Personality::ZigCc => "zig cc",
        | Personality::Icx => "icx",
        | _ => "Clang",
    };
    format!(
        "Usage: {name} [options] file...\nbcc's {compiler}-compatible driver: it reads \
         {compiler}'s command line and runs bcc.\n  -c, -S, -E, -o FILE, -x LANGUAGE   stages and \
         output\n  -I, -isystem, -iquote, -idirafter DIR, -D, -U, -include   preprocessing\n  \
         -std=STD, -ansi, -pedantic, -O*, -W*, -w, -f*   language, optimization and warnings\n  \
         -l, -L, -Wl, -Xlinker, -shared, -static, -pie   linking\n  -M, -MM, -MD, -MMD, -MF, -MT, \
         -MQ, -MP   dependencies\n  -Xbcc OPTION   pass OPTION to bcc itself\nOptions {compiler} \
         knows that bcc does not implement are ignored when they cannot change the program and \
         refused otherwise; see docs/design/driver-modes.md.\n"
    )
}
