#![expect(
    missing_docs,
    reason = "We don't have a doc string here because it's obvious what our benchmarking module \
              does."
)]

use std::time::Duration;

use bcc_rust::{
    BackHalfStage,
    BenchmarkInput,
    OptimizerPass,
};
use criterion::{
    BenchmarkId,
    Criterion,
    SamplingMode,
    Throughput,
    criterion_group,
    criterion_main,
};

/// The benchmark identifier's function name. The pipeline once had several
/// scheduling strategies; keeping the batch name keeps results comparable.
const PIPELINE: &str = "batch";

fn throughput(input: BenchmarkInput) -> Throughput {
    Throughput::ElementsAndBytes {
        elements: input.lines(),
        bytes:    input.bytes(),
    }
}

/// Translation phases 1-3.
fn bench_lexer(c: &mut Criterion) {
    let mut group = c.benchmark_group("Lexer");
    for input in BenchmarkInput::ALL {
        _ = group.throughput(throughput(input));
        _ = group.bench_with_input(
            BenchmarkId::new(PIPELINE, input.name()),
            &input,
            |b, &input| {
                b.iter(|| bcc_rust::lex(input));
            },
        );
    }
    group.finish();
}

/// Translation phases 1-6.
fn bench_preprocessor(c: &mut Criterion) {
    let mut group = c.benchmark_group("Preprocessor");
    _ = group.sample_size(20);
    for input in BenchmarkInput::ALL {
        _ = group.throughput(throughput(input));
        _ = group.bench_with_input(
            BenchmarkId::new(PIPELINE, input.name()),
            &input,
            |b, &input| {
                b.iter(|| bcc_rust::preprocess(input));
            },
        );
    }
    group.finish();
}

/// Translation phases 1-7.
fn bench_parser(c: &mut Criterion) {
    let mut group = c.benchmark_group("Parser");
    _ = group.sample_size(20);
    for input in BenchmarkInput::ALL {
        _ = group.throughput(throughput(input));
        let summary = bcc_rust::parse(input);
        assert_eq!(
            summary.diagnostics,
            0,
            "{} must parse cleanly",
            input.name()
        );
        _ = group.bench_with_input(
            BenchmarkId::new(PIPELINE, input.name()),
            &input,
            |b, &input| {
                b.iter(|| bcc_rust::parse(input));
            },
        );
    }
    group.finish();
}

/// Translation phase 7 alone: each input is preprocessed in untimed setup.
fn bench_parser_only(c: &mut Criterion) {
    let mut group = c.benchmark_group("Parser only");
    _ = group.sample_size(20);
    for input in BenchmarkInput::ALL
        .into_iter()
        .chain(BenchmarkInput::PARSER_STRESS)
    {
        _ = group.throughput(throughput(input));
        let summary = bcc_rust::parse(input);
        assert_eq!(
            summary.diagnostics,
            0,
            "{} must parse cleanly",
            input.name()
        );
        _ = group.bench_with_input(
            BenchmarkId::new(PIPELINE, input.name()),
            &input,
            |b, &input| {
                b.iter_custom(|iterations| {
                    let mut elapsed = Duration::ZERO;
                    for _ in 0..iterations {
                        bcc_rust::with_prepared_parse(input, |prepared| {
                            let start = std::time::Instant::now();
                            _ = std::hint::black_box(prepared.parse());
                            elapsed += start.elapsed();
                        });
                    }
                    elapsed
                });
            },
        );
    }
    group.finish();
}

/// Translation phases 1-7 followed by semantic analysis; compare
/// with the `Parser` group for the cost of analysis.
fn bench_semantic_analysis(c: &mut Criterion) {
    let mut group = c.benchmark_group("Semantic analysis");
    _ = group.sample_size(20);
    for input in BenchmarkInput::ALL
        .into_iter()
        .chain(BenchmarkInput::PARSER_STRESS)
    {
        _ = group.throughput(throughput(input));
        let summary = bcc_rust::sema(input);
        assert_eq!(
            summary.diagnostics,
            0,
            "{} must analyze cleanly",
            input.name()
        );
        _ = group.bench_with_input(
            BenchmarkId::new(PIPELINE, input.name()),
            &input,
            |b, &input| {
                b.iter(|| bcc_rust::sema(input));
            },
        );
    }
    group.finish();
}

fn bench_preprocessor_allocations(c: &mut Criterion) {
    let mut group = c.benchmark_group("Preprocessor allocations");
    _ = group.sample_size(30);
    for input in BenchmarkInput::PREPROCESSOR_STRESS {
        _ = group.throughput(throughput(input));
        _ = group.bench_with_input(
            BenchmarkId::new(PIPELINE, input.name()),
            &input,
            |b, &input| b.iter(|| bcc_rust::preprocess(input)),
        );
    }
    group.finish();
}

/// The input name of the back half's benchmarks: the programs of
/// `benches/c`, each compiled as its own translation unit.
const CORPUS: &str = "benches/c programs";

fn corpus_throughput() -> Throughput {
    let (lines, bytes) = bcc_rust::back_half_corpus_size();
    Throughput::ElementsAndBytes {
        elements: lines,
        bytes,
    }
}

/// Lowering, the bcc optimizer, the IR verifier, ABI lowering and the back
/// ends, each timed alone on the module the command line hands it; the
/// front end and the stages before each one run untimed.
fn bench_back_half(c: &mut Criterion) {
    for (group, stage) in [
        ("Lowering", BackHalfStage::Lowering),
        ("bcc optimizer", BackHalfStage::Optimizer),
        ("IR verification", BackHalfStage::Verification),
        ("ABI lowering", BackHalfStage::AbiLowering),
        ("Native assembly", BackHalfStage::NativeAssembly),
        ("Native object", BackHalfStage::NativeObject),
        ("LLVM module construction", BackHalfStage::LlvmModule),
    ] {
        let mut group = c.benchmark_group(group);
        // The untimed preparation of a stage that changes its module repeats
        // every iteration; equal samples keep its share of the run bounded.
        _ = group
            .sample_size(20)
            .sampling_mode(SamplingMode::Flat)
            .throughput(corpus_throughput());
        _ = group.bench_function(BenchmarkId::new(PIPELINE, CORPUS), |b| {
            b.iter_custom(|iterations| bcc_rust::time_back_half(stage, iterations));
        });
        group.finish();
    }
}

/// Each pass of the bcc optimizer alone, on the module the passes before it
/// in the default pipeline's order leave. Lowering and those passes run
/// untimed for every iteration, so the measurement is kept short.
fn bench_optimizer_passes(c: &mut Criterion) {
    let mut group = c.benchmark_group("bcc optimizer pass");
    _ = group
        .sample_size(10)
        .sampling_mode(SamplingMode::Flat)
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(1))
        .throughput(corpus_throughput());
    for pass in OptimizerPass::all() {
        _ = group.bench_function(BenchmarkId::new(pass.name(), CORPUS), |b| {
            b.iter_custom(|iterations| {
                bcc_rust::time_back_half(BackHalfStage::Pass(pass), iterations)
            });
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_lexer,
    bench_preprocessor,
    bench_parser,
    bench_parser_only,
    bench_semantic_analysis,
    bench_preprocessor_allocations,
    bench_back_half,
    bench_optimizer_passes
);
criterion_main!(benches);
