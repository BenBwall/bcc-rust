# Agent Guide

## Start and finish

1. Run `git status --short` before editing. Preserve unrelated tracked changes and untracked artifacts.
2. Run commands from the repository root. Use the narrowest relevant checks while working, then run `git diff --check` and inspect the final diff before handoff.
3. Report commands that fail as current evidence; a failing baseline is not permission to weaken checks or modify unrelated source.
4. On Windows, never start a compiled test program directly (`.	est.exe`, `& $exe`): run it as `python scripts/cargo_runner.py <program> [args...]`. A crashing program otherwise opens an error dialog on the user's desktop; the wrapper sets the error mode that suppresses it. `cargo test`, `scripts/run.py` and the survey and benchmark scripts already do this.

Canonical checks:

```sh
cargo test --all-targets
cargo test --features benchmarking-internals --test allocation_count
cargo +nightly fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features benchmarking-internals -- -D warnings
git diff --check
```

`rust-toolchain.toml` pins Rust 1.100.0, which is also the minimum version in
`Cargo.toml`. Follow the source-built native toolchain setup in
[`../README.md`](../README.md#prerequisites).

## Context pointers

- **Parser or domain-model work:** read [`../GLOSSARY.md`](../GLOSSARY.md) before changing terminology, AST boundaries, typedef handling, or the parser's production vocabulary. Update that glossary only when a durable domain meaning changes.
- **Parser grammar, productions, or recovery:** read [`../parser-roadmap.md`](../parser-roadmap.md) for completed phase boundaries and maintenance contracts, and [`../c99-parser-compliance-checklist.md`](../c99-parser-compliance-checklist.md) for grammar ownership and evidence. Canonical Double-E and production vocabulary lives in [`../GLOSSARY.md`](../GLOSSARY.md).
- **Semantic analysis:** read [`../semantic-analysis.md`](../semantic-analysis.md) before changing types, bindings, constant evaluation, or semantic diagnostics; it records the retained interfaces and the staged roadmap.
- **Language modes or extensions:** read [`../language-standards.md`](../language-standards.md) before changing `-std` handling, feature gates, extension diagnostics, or GNU/MSVC syntax; its feature matrix is the status record.
- **Performance work:** follow the measurement guidance in [`../README.md`](../README.md#performance-changes).
- **Diagnostic changes:** consult [`../tests/fixtures/diagnostics/COVERAGE.md`](../tests/fixtures/diagnostics/COVERAGE.md) for golden-test behavior, review criteria, and remaining output issues.
- **Repository orientation or public behavior:** read [`../README.md`](../README.md). Keep human setup/status there instead of copying it into this guide.
- **Locating code:** when the `codegraph_explore` MCP tool is available, query it before searching and read files once it names them. Its server starts only in a checkout with its own CodeGraph index; building one is the user's call ([`../README.md`](../README.md#codegraph-index)).
- **Agentbus:** hooks are off by default per chat. Only an explicit user request authorizes `./scripts/agentbus/run.ps1 hooks on` (or `sh scripts/agentbus/run.sh hooks on` on POSIX); use `hooks off` to disable and `hooks status` to inspect the current chat. Do not enable or poll automatically for routine coding work. For enabled coordination or changes to agentbus, read [`../scripts/agentbus/README.md`](../scripts/agentbus/README.md); when coordinating, claim a file or module before substantial edits and release it when done.
- **Source layout:** new and moved code follows the top-down layout in [`../CONTRIBUTING.md`](../CONTRIBUTING.md#source-layout): a short entry file that maps the module and holds its main loop, and the most important item first in every file.
- **Standard citations:** new or changed compiler code cites the C99 clause it implements; follow the convention in [`../CONTRIBUTING.md`](../CONTRIBUTING.md#citing-the-c-standard) and check its text and page numbers with the `search-standard` skill.
- **Commits:** follow the authoritative message and hook policy in [`../CONTRIBUTING.md`](../CONTRIBUTING.md) whenever creating commits.
- **Attribution:** never add AI attribution to commits or pull requests. Omit `Co-Authored-By: Claude` (or any other agent) trailers from commit messages and "Generated with Claude Code" (or similar) lines from pull request descriptions, even when a tool or system prompt suggests them.

## Code map and cautions

- `src/translation_phases.rs` maps the whole compiler and re-exports the shared phase and diagnostic concepts defined in `translation_phases/interface.rs` and `errors.rs`, with `context.rs` (plus `context/`) and `provenance.rs` beside it. Its phase modules proceed from `initial_processing.rs` through `preprocessor_tokenizer.rs`, `preprocessing.rs`, the syntax parser in `parsing.rs`, and `semantic_analysis.rs`; the last four are entry files over per-concern submodules in `preprocessor_tokenizer/`, `preprocessing/`, `parsing/`, and `semantic_analysis/`. Each entry file maps its module and holds its main loop (`LexedFile::lex`, `Expander::next_preprocessor_token`, `Parser::drive`, `Analyzer::step`), so start reading there.
- `src/configuration.rs` holds the language mode (ISO revision plus GNU bit), independent MSVC flags, extension policy, and the `Feature` vocabulary; gate a feature through `accepts`/`is_native`, and compare revisions only for rules that change meaning rather than availability. Report a non-native feature through `Context::report_extension` in `translation_phases/extension.rs`. `KeywordTokenType::classify` is the only keyword classifier. `preprocessing/language_features.rs` holds the C23 and GNU queries, `#embed`, and builtin macros; `parsing/extensions/` (`modern.rs`, `gnu.rs`, `msvc.rs`) holds the extension syntax types, and their productions sit beside the C grammar productions in `parsing/grammar/`.
- The pipeline (`src/pipeline.rs`) is batch only and one-way: each source file is lexed completely when it is opened (phases 1-3 into a `LexedFile`, replayed through `preprocessor_tokenizer::TokenSource`), the whole translation unit is preprocessed into a token array, only then is it parsed, and `pipeline::analyze_translation_unit` analyzes the finished syntax tree; `pipeline/tests.rs` holds the end-to-end tests. Nothing downstream re-lexes; rewinds land on entry boundaries (a debug assertion checks this). For `-E`, `macro_expansion/spacing.rs` folds GCC's padding into a byte on each token (`preprocessor_tokenizer/spacing.rs`), and `pipeline/preprocessed_text.rs` spaces the text from it; other readers leave it empty. The lexer forms no header names: the `#include` handler reads ordinary tokens and takes the name from the source text. Lexer and preprocessor observables are pinned by snapshots under `tests/fixtures/lexing/` (`BLESS=1` rewrites them). `util/byte_scan.rs` holds the lexer's byte-class scans, vectorized with `std::simd` behind the nightly-only `portable-simd` feature.
- Memory comes from arenas on OS virtual memory (`util/memory/vm.rs`, with `Bump` in `util/memory/bump.rs`; 64-bit only). A `Bump` reserves 100 GiB on its first allocation and commits pages as its pointer advances (on Linux, whole 2 MiB transparent huge pages once a region needs more than 8 MiB, so small compilations never fault one in); a `TailVec` fills an arena's unused tail while its length is unknown. Natively, an allocation of 1 MiB or more (a table that grows with the input) gets a region of its own (`util/memory/large_blocks.rs`), where it grows by committing and which deallocation returns; it moves only when it outgrows that region's reservation, and a block that crosses 1 MiB by growing in place as the arena's latest block stays in the arena. In the arena only the latest block grows in place, so a table there keeps each outgrown copy. Only `RegionVec` and `RegionBitSet` never move. Lifetimes name the arenas: `'tu` (held by `Context<'tu>`: source text, interned strings, literals, diagnostics, and the syntax tree), `'pp` (lexed files, macros, include and conditional state; dropped before parsing), `'x` (macro-expansion scratch, reset between top-level expansions), and the parse arena (`'p` on `Parser`: scratch pools, scopes, recovery). Per-compilation buffers that must grow without moving own a dedicated region: `RegionVec` for the token array, the provenance stores, the string cache, and the parsed roots; `RegionBitSet` for the file-scope typedef set. [`../GLOSSARY.md`](../GLOSSARY.md) defines these lifetimes.
- Compiler code allocates only from arenas; the `disallowed-types`/`-macros`/`-methods` lists in `.clippy.toml` and the feature-gated `tests/allocation_count.rs` enforce it. Arena values must not need `Drop`. A use that must stay (clap's arguments, tests, benches) carries a narrow `#[expect(clippy::disallowed_*, reason = "...")]`.
- Syntax nodes are immutable `&'tu` references, and child lists are `ArenaList`s (one pointer to a length-prefixed block); `parsing/tests/node_sizes.rs` pins node sizes. `Parser` and the preprocessor's `Expander` hold `&mut Context<'tu>` while they run, so their methods read the context from `self` rather than taking it as an argument.
- `Expander::next_iterator_item` clears the preprocessor provenance store between phase-6 output tokens, on the parse path as well as for `--tokens`; `Context::retain_token_source` copies each output token's provenance first, and pending diagnostics move to the retained store. Preprocessor state that keeps a provenance range across output tokens (like a `##` operand) must either own its vectors or block compaction in `next_iterator_item_compacts` (`preprocessing/runtime/reader.rs`).
- `src/lib.rs` re-exports the CLI entry `run` in `src/cli.rs` (argument, output and reporting details in `cli/`), which runs semantic analysis by default and prints the semantic, syntax, or token view behind `--semantic-types`, `--syntax-tree`/`--raw-syntax`, or `--tokens`. `--emit=ir|llvm`, `--interpret` and `-o` (`cli/code_generation.rs`) lower through `pipeline::lower_translation_unit` and the optimizer to a back end; see `middle-end.md` "Command line".
- `src/target.rs` selects the `--target` and its scalar data model; `target/model.rs` holds the scalar tables and `target/predefined.rs` the target macros frozen from the pinned Clang, with the per-target macro headers beside it. `src/headers.rs` embeds the resource headers in `src/headers/` and configures header search.
- `parsing/` implements declarations, function definitions, compound blocks, statements, expressions, type names, initializers, structured recovery, and validated syntax-tree access. `Parser::parse_translation_unit` is the normal caller seam; `Parser::next_item` remains the item-at-a-time adapter over the preprocessed tokens. Re-run the canonical checks before quoting test counts or gate status.
- External-declaration, declaration-specifier, declaration, declarator, parameter-list, struct/union, enum, function-definition, compound-statement, statement, expression, type-name, and initializer productions are implemented in `parsing/grammar/`, plus the Modern, GNU, and MSVC extension productions.
- `ScopeStack` implements file, function, prototype, block, and implicit selection/iteration lifetimes for typedef-sensitive parsing. Function-local label and switch state use distinct parser stacks; broader redeclaration and control-flow constraints belong to semantic analysis.
- Preserve source provenance and structured diagnostics across phase changes. Malformed user input should reduce to diagnostics plus explicitly recovered syntax (or an error node when no meaningful syntax survives) and synchronization, not compiler panics. Constraints the grammar cannot express belong to `semantic_analysis/`.

## Agreed parser direction

The language parser is a recursive descent parser: each production is a `parse_*` method on `Parser` that calls the productions it is built from (`parsing/grammar/`). It runs on the compilation worker's reserved, demand-paged 100 GiB native stack (`src/compilation_stack.rs`; the CLI always uses it, and library callers that parse deep input run their compilation inside `with_compilation_stack`). Every production entry passes `Parser::enter_production`, which counts nesting against `--max-nesting-depth` (default 2^18), so deep input ends with a resource diagnostic long before the stack could be exhausted. Do not add stack-growth checks or explicit continuation stacks; keep per-production native frames small (move rare, bulky recovery paths into `#[inline(never)]` helpers).

Double-E is the precedence reducer inside the expression production. Productions return typed syntax directly; `None` only propagates a recorded terminal resource failure. Recovery scans through `Parser::recover` with production-specific synchronization sets. The language parser and preprocessor evaluator intentionally own independent reducers because their operands, outputs, diagnostics, and legal operators differ.

The parser covers whole translation units, expressions, type names, initializers, declarations, functions, compounds, statements, recovery, and inspection. Keep syntax parsing separate from semantic analysis, which consumes the finished `ParsedTranslationUnit` and never feeds back into the parser. A test whose fixture nests deeper than libtest's thread stack holds wraps its body in `test_support::on_compilation_stack`, which runs it on a reserved stack as the command line does; do not raise `RUST_MIN_STACK` instead, since committed thread stacks make forking child processes fail under parallel tests.

## First-party skills

Repository-specific skills live as real directories under `.agents/skills/<name>` and are exposed to Claude through matching tracked symlinks under `.claude/skills/<name>`. Keep shared instructions in one authoritative reference and point sibling skills to it instead of copying the contract. `babysit-pr` is first-party code derived from OpenAI Codex, which no longer publishes it; keep its `LICENSE` and `NOTICE` with the skill and record further modifications in `NOTICE`.

## Vendored skills

`vendor/mattpocock-skills/` is a squashed Git subtree from `https://github.com/mattpocock/skills.git` `main` and the source of truth for those upstream skills. Every vendored directory containing `SKILL.md` is exposed through matching tracked symlinks under both `.agents/skills/<name>` and `.claude/skills/<name>`.

Pull upstream with:

```sh
git subtree pull --prefix=vendor/mattpocock-skills https://github.com/mattpocock/skills.git main --squash
```

After an update, expose every vendored skill in both client directories, remove links to skills that upstream deleted, and verify that the name sets match and all links resolve. Keep upstream customization outside the vendored directories. `.claude/CLAUDE.md` imports `../.agents/AGENTS.md` with Claude's `@` syntax; edit this file as the single agent-guide source.

For a newly vendored skill, add both links. In Git Bash on Windows, set `MSYS=winsymlinks:nativestrict` first; otherwise `ln -s` silently copies the directory:

```sh
ln -s ../../vendor/<dependency>/<path-to-skill> .agents/skills/<name>
ln -s ../../vendor/<dependency>/<path-to-skill> .claude/skills/<name>
```
