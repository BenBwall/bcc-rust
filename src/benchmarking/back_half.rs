//! Times the back half of the pipeline, stage by stage, on the
//! self-checking programs of `benches/c`: lowering to bcc IR, the bcc
//! optimizer and its passes, the IR verifier, ABI lowering, the native back
//! end's listing and object, and the LLVM back end's module construction.
//!
//! Each program is its own translation unit. Its front end runs once per
//! measurement, untimed; every stage then runs on the module the command
//! line would hand it (`--backend=native -S`, without `--opt=bcc` unless
//! the stage is the optimizer), prepared untimed, with the arenas created
//! before the clock starts and dropped after it stops.
//!
//! Read [`time_back_half`], then [`BackHalfStage`]; [`back_half_arena_usage`]
//! reports the arenas' high-water marks over the same pipeline.

use std::{
    path::Path,
    time::{
        Duration,
        Instant,
    },
};

use super::input::benchmark_context;
use crate::{
    abi::lower_abi,
    backend::{
        llvm,
        native,
    },
    headers::HeaderSearch,
    ir::{
        Module,
        Profile,
        verify_module,
    },
    lowering::{
        LoweringOptions,
        lower_with_options,
    },
    optimizer::{
        OptimizerOptions,
        Pass,
        PassList,
        optimize,
    },
    pipeline::{
        InlineCopies,
        analyze_translation_unit,
        lower_translation_unit_with_locals,
        parse_translation_unit,
    },
    translation_phases::{
        Context,
        parsing::ParsedTranslationUnit,
        semantic_analysis::SemanticTranslationUnit,
    },
    util::{
        bump::{
            ArenaString,
            Bump,
        },
        vm::accounting,
    },
};

/// Runs `stage` `iterations` times on every program of the corpus and
/// returns the time spent in the stage alone.
///
/// # Panics
///
/// If a program does not compile cleanly through the stage, which would
/// make the measurement meaningless.
#[doc(hidden)]
#[must_use]
pub fn time_back_half(stage: BackHalfStage, iterations: u64) -> Duration {
    let mut elapsed = Duration::ZERO;
    for &(name, source) in &CORPUS {
        with_front_end(name, source, |context, syntax, sema| {
            elapsed += time_stage(stage, context, syntax, sema, iterations);
        });
    }
    elapsed
}

/// A stage of the back half that [`time_back_half`] times.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackHalfStage {
    /// Lowering the analyzed unit to bcc IR.
    Lowering,
    /// The bcc optimizer's default pipeline on the lowered module
    /// (`--opt=bcc`), without per-pass verification in an optimized build.
    Optimizer,
    /// One optimizer pass alone (`--passes=<pass>`), on the module the
    /// passes before it in the default pipeline's order left, run once each.
    Pass(OptimizerPass),
    /// The IR verifier on the module a back end receives, which every build
    /// runs once before printing or generating code.
    Verification,
    /// ABI lowering of the module the rest of the middle end left.
    AbiLowering,
    /// The native back end's assembly listing (`--backend=native -S`).
    NativeAssembly,
    /// Encoding the native listing as a direct object (`--native-object`),
    /// without writing it.
    NativeObject,
    /// The LLVM back end's construction of its module through LLVM-C,
    /// without LLVM's passes, code generator or printer.
    LlvmModule,
}

/// A pass of the bcc optimizer, for [`BackHalfStage::Pass`].
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptimizerPass(Pass);

impl OptimizerPass {
    /// Every pass, in the default pipeline's order.
    pub fn all() -> impl Iterator<Item = Self> {
        Pass::ALL.into_iter().map(Self)
    }

    /// The name `--passes` uses.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.0.name()
    }
}

/// The corpus's lines and bytes, for throughput.
#[doc(hidden)]
#[must_use]
pub fn back_half_corpus_size() -> (u64, u64) {
    let lines = CORPUS
        .iter()
        .map(|(_, source)| source.lines().count())
        .sum();
    let bytes = CORPUS.iter().map(|(_, source)| source.len()).sum();
    let size = |count: usize| u64::try_from(count).expect("the corpus's size fits in u64");
    (size(lines), size(bytes))
}

/// The self-checking performance programs of `benches/c`.
const CORPUS: [(&str, &str); 17] = [
    ("bits.c", include_str!("../../benches/c/bits.c")),
    ("bytecode.c", include_str!("../../benches/c/bytecode.c")),
    ("collatz.c", include_str!("../../benches/c/collatz.c")),
    ("crc32.c", include_str!("../../benches/c/crc32.c")),
    ("fannkuch.c", include_str!("../../benches/c/fannkuch.c")),
    ("hashtable.c", include_str!("../../benches/c/hashtable.c")),
    (
        "levenshtein.c",
        include_str!("../../benches/c/levenshtein.c"),
    ),
    ("linkedlist.c", include_str!("../../benches/c/linkedlist.c")),
    ("mandel.c", include_str!("../../benches/c/mandel.c")),
    ("matmul.c", include_str!("../../benches/c/matmul.c")),
    ("nqueens.c", include_str!("../../benches/c/nqueens.c")),
    ("particles.c", include_str!("../../benches/c/particles.c")),
    ("sieve.c", include_str!("../../benches/c/sieve.c")),
    ("sorts.c", include_str!("../../benches/c/sorts.c")),
    ("stencil.c", include_str!("../../benches/c/stencil.c")),
    ("strings.c", include_str!("../../benches/c/strings.c")),
    ("switchvm.c", include_str!("../../benches/c/switchvm.c")),
];

/// Parses and analyzes one program, then hands its syntax and semantic
/// unit to `body` while their arena lives.
fn with_front_end(
    name: &str,
    source: &str,
    body: impl for<'tu> FnOnce(
        &Context<'tu>,
        &ParsedTranslationUnit<'tu>,
        &SemanticTranslationUnit<'tu>,
    ),
) {
    let tu = Bump::new();
    let source = tu.alloc_str(source);
    let mut context = benchmark_context(&tu);
    let syntax = parse_translation_unit(
        &mut context,
        Path::new(name),
        source,
        HeaderSearch::default(),
    );
    let sema = analyze_translation_unit(&mut context, &syntax);
    assert!(
        sema.lowerable(&context) && context.pending_error_count() == 0,
        "{name} must analyze cleanly"
    );
    body(&context, &syntax, &sema);
}

/// Times `iterations` runs of `stage` on one analyzed program.
fn time_stage<'tu>(
    stage: BackHalfStage,
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    iterations: u64,
) -> Duration {
    let target = context.configuration.target();
    let code = context.configuration.code_options();
    let mut elapsed = Duration::ZERO;
    match stage {
        | BackHalfStage::Lowering =>
            for _ in 0..iterations {
                let ir = Bump::new();
                let mut scratch = Bump::new();
                let mut options = lowering_options(false);
                let start = Instant::now();
                let lowered = lower_with_options(
                    context,
                    syntax,
                    sema,
                    target,
                    &ir,
                    &mut scratch,
                    &mut options,
                );
                elapsed += start.elapsed();
                assert!(lowered.is_ok(), "the corpus lowers");
            },
        | BackHalfStage::Optimizer =>
            for _ in 0..iterations {
                let ir = Bump::new();
                let mut module = lowered(context, syntax, sema, &ir, true);
                let scratch = Bump::new();
                let options = optimizer_options(None);
                let start = Instant::now();
                _ = optimize(&mut module, &options, &scratch);
                elapsed += start.elapsed();
            },
        | BackHalfStage::Pass(OptimizerPass(pass)) => {
            let position = Pass::ALL
                .iter()
                .position(|&other| other == pass)
                .expect("the pass is in the default pipeline");
            let before = (position > 0)
                .then(|| PassList::new(&Pass::ALL[..position]).expect("the pipeline fits a list"));
            let alone = PassList::new(&[pass]).expect("one pass fits a list");
            for _ in 0..iterations {
                let ir = Bump::new();
                let mut module = lowered(context, syntax, sema, &ir, true);
                let scratch = Bump::new();
                if before.is_some() {
                    _ = optimize(&mut module, &optimizer_options(before), &scratch);
                }
                let scratch = Bump::new();
                let options = optimizer_options(Some(alone));
                let start = Instant::now();
                _ = optimize(&mut module, &options, &scratch);
                elapsed += start.elapsed();
            }
        },
        | BackHalfStage::AbiLowering =>
            for _ in 0..iterations {
                let ir = Bump::new();
                let mut module = middle_end(context, syntax, sema, &ir, Profile::PreAbi);
                let scratch = Bump::new();
                let start = Instant::now();
                let lowered = lower_abi(&mut module, target, &scratch);
                elapsed += start.elapsed();
                assert!(lowered.is_ok(), "the corpus lowers for the ABI");
            },
        | BackHalfStage::Verification => {
            let ir = Bump::new();
            let module = middle_end(context, syntax, sema, &ir, Profile::PostAbi);
            for _ in 0..iterations {
                let scratch = Bump::new();
                let start = Instant::now();
                let errors = verify_module(&module, Profile::PostAbi, &scratch);
                elapsed += start.elapsed();
                assert!(errors.is_empty(), "the corpus verifies");
            }
        },
        | BackHalfStage::NativeAssembly => {
            let ir = Bump::new();
            let module = middle_end(context, syntax, sema, &ir, Profile::PostAbi);
            for _ in 0..iterations {
                let text = Bump::new();
                let mut listing = ArenaString::new_in(&text);
                let start = Instant::now();
                let emitted = native::emit_assembly_with(&module, target, code, &mut listing);
                elapsed += start.elapsed();
                assert!(emitted.is_ok(), "the native back end compiles the corpus");
            }
        },
        | BackHalfStage::NativeObject => {
            let ir = Bump::new();
            let module = middle_end(context, syntax, sema, &ir, Profile::PostAbi);
            let mut listing = ArenaString::new_in(&ir);
            native::emit_assembly_with(&module, target, code, &mut listing)
                .expect("the native back end compiles the corpus");
            let listing = listing.into_str();
            for _ in 0..iterations {
                let object = Bump::new();
                let start = Instant::now();
                let encoded = native::encode_object(listing, target, &object);
                elapsed += start.elapsed();
                assert!(encoded.is_ok(), "the native listing encodes");
            }
        },
        | BackHalfStage::LlvmModule => {
            let ir = Bump::new();
            let module = middle_end(context, syntax, sema, &ir, Profile::PostAbi);
            for _ in 0..iterations {
                let start = Instant::now();
                let built = llvm::build_module_only(&module, target, code);
                elapsed += start.elapsed();
                assert!(built.is_ok(), "the LLVM back end builds the corpus");
            }
        },
    }
    elapsed
}

/// The lowering options of the native back end's command line, as the
/// middle end sets them, with or without the bcc optimizer to follow.
fn lowering_options(optimized: bool) -> LoweringOptions {
    let mut options = LoweringOptions::default_for_build(false);
    options.late_constant_queries = optimized;
    options
}

/// The optimizer options of `--opt=bcc --backend=native`, running `passes`
/// once each instead of the default pipeline when given.
#[cfg_attr(
    not(test),
    expect(
        clippy::field_reassign_with_default,
        reason = "Test builds give the options a private field, which rules out functional update \
                  syntax."
    )
)]
fn optimizer_options(passes: Option<PassList>) -> OptimizerOptions<'static> {
    let mut options = OptimizerOptions::default();
    options.passes = passes;
    // Only LLVM's back end reads an assumption.
    options.drop_assumptions = true;
    options
}

/// The program lowered into `ir` and nothing more, as the optimizer receives
/// it (`optimized`) or as the rest of the middle end would.
fn lowered<'tu, 'ir>(
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    ir: &'ir Bump,
    optimized: bool,
) -> Module<'ir> {
    let mut scratch = Bump::new();
    let mut options = lowering_options(optimized);
    lower_with_options(
        context,
        syntax,
        sema,
        context.configuration.target(),
        ir,
        &mut scratch,
        &mut options,
    )
    .expect("the corpus lowers")
    .module
}

/// The program through the whole middle end of `--backend=native` without
/// the optimizer, before or after ABI lowering.
fn middle_end<'tu, 'ir>(
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    ir: &'ir Bump,
    profile: Profile,
) -> Module<'ir> {
    let Ok(diagnosed) = lower_translation_unit_with_locals(
        context,
        syntax,
        sema,
        ir,
        None,
        profile,
        (InlineCopies::Resolve, true),
    ) else {
        panic!("the corpus goes through the middle end");
    };
    diagnosed.module
}

/// Compiles every program of the corpus as `--opt=bcc --backend=native -S`
/// does and reports the most each arena of the back half held for one
/// program.
///
/// # Panics
///
/// If a program does not compile cleanly.
#[doc(hidden)]
#[must_use]
pub fn back_half_arena_usage() -> BackHalfArenaUsage {
    let mut usage = BackHalfArenaUsage::default();
    for &(name, source) in &CORPUS {
        with_front_end(name, source, |context, syntax, sema| {
            let target = context.configuration.target();
            let ir = Bump::new();
            let mut scratch = Bump::new();
            let mut options = lowering_options(true);
            let mut module = lower_with_options(
                context,
                syntax,
                sema,
                target,
                &ir,
                &mut scratch,
                &mut options,
            )
            .expect("the corpus lowers")
            .module;
            usage.lowering_scratch = usage.lowering_scratch.max(scratch.high_water());
            let module_scratch = Bump::new();
            let mut function_scratch = Bump::new();
            _ = crate::optimizer::optimize_with_function_scratch(
                &mut module,
                &optimizer_options(None),
                &module_scratch,
                &mut function_scratch,
            );
            usage.optimizer_scratch = usage.optimizer_scratch.max(module_scratch.high_water());
            usage.optimizer_function_scratch = usage
                .optimizer_function_scratch
                .max(function_scratch.high_water());
            let abi_scratch = Bump::new();
            let mut abi_function_scratch = Bump::new();
            crate::abi::lower_abi_with_function_scratch(
                &mut module,
                target,
                &abi_scratch,
                &mut abi_function_scratch,
            )
            .expect("the corpus lowers for the ABI");
            usage.abi_scratch = usage.abi_scratch.max(abi_scratch.high_water());
            usage.abi_function_scratch = usage
                .abi_function_scratch
                .max(abi_function_scratch.high_water());
            usage.ir = usage.ir.max(ir.high_water());
            let text = Bump::new();
            let mut listing = ArenaString::new_in(&text);
            let live = accounting::live();
            accounting::reset_peak();
            native::emit_assembly_with(
                &module,
                target,
                context.configuration.code_options(),
                &mut listing,
            )
            .expect("the native back end compiles the corpus");
            let peak = accounting::peak();
            usage.native_commit = usage
                .native_commit
                .max(peak.committed.saturating_sub(live.committed));
            usage.listing = usage.listing.max(text.high_water());
        });
    }
    usage
}

/// The most bytes each arena of the back half held for one program of the
/// corpus, from [`back_half_arena_usage`].
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackHalfArenaUsage {
    /// The IR arena (`'ir`): the module through the optimizer and ABI
    /// lowering.
    pub ir: usize,
    /// Lowering's scratch arena.
    pub lowering_scratch: usize,
    /// The optimizer's module scratch: call graph and ordering.
    pub optimizer_scratch: usize,
    /// The optimizer's function scratch, reset after every function.
    pub optimizer_function_scratch: usize,
    /// ABI lowering's module scratch.
    pub abi_scratch: usize,
    /// ABI lowering's function scratch, reset after every function.
    pub abi_function_scratch: usize,
    /// The native back end's peak commit over every region it creates.
    pub native_commit: usize,
    /// The arena holding the native listing.
    pub listing: usize,
}
