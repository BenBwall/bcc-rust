//! Lowering translates the analyzed syntax tree into the bcc IR. It reads
//! the syntax, the expression records and conversion runs semantic analysis
//! retained, and the target's data model, and makes every C rule explicit:
//! each conversion becomes an instruction, each lvalue a load or an SSA
//! read, each control structure blocks and branches.
//!
//! [`lower_with_sources`] refuses a unit with errors, declares every
//! defined function and file-scope object, and then lowers one function at a
//! time with [`FunctionLowerer::run`]. That loop pops [`Task`]s from an
//! explicit work stack, never recursing over syntax: a statement pushes its
//! parts, an expression pushes a continuation and then its operands, and
//! each evaluated operand leaves an [`Item`] on an operand stack. Scalar
//! locals whose address is never taken are SSA variables built with Braun et
//! al.'s algorithm; the others, and every array and structure, live in stack
//! slots. A structure or union passed or returned by value travels through a
//! `ptr` that the pre-ABI signature describes: the caller passes a fresh copy
//! of each such argument and a fresh object for such a result, and ABI
//! lowering later decides how the target passes them. A construct outside
//! the prototype subset stops its function with a
//! [`LoweringError`] at that syntax, never with a panic or wrong code.
//!
//! For `int f(int a) { return a + 1; }`, the entry block's parameter defines
//! the variable `a`. The return statement evaluates `a + 1`: reading `a`
//! applies its lvalue conversion, a read of the variable, then the addition
//! emits `iadd.i32 nsw` because signed overflow is undefined. The `return`
//! applies the conversion to the result type and ends the block.
//!
//! Read [`lower_with_sources`], [`FunctionLowerer::run`] and
//! [`FunctionLowerer::step`], then `work.rs` for the task vocabulary,
//! `ssa.rs` for the function under construction and `emit.rs` for how it
//! becomes IR.
//!
//! Files by role:
//! - Translation unit: `module_items.rs` declares functions and globals and
//!   lays out static initializers; `address_taken.rs` finds the locals that
//!   need memory; `extensions.rs` reports retained attribute refusals and
//!   queries decoded symbol requests; `symbols.rs` maps retained entity
//!   attributes to weak linkage, aliases, sections and constructor/destructor
//!   lists; `tcc_runtime.rs` gives a `--tcc-mode` unit the bodies of the
//!   `libtcc1.a` functions it references.
//! - Function bodies: `work.rs` defines tasks and operands; `statements.rs`
//!   lowers statements and declarations; `expressions.rs` operators, calls and
//!   conversions, including the floating ones; `saturation.rs` GCC's folds of
//!   floating constants converted out of an integer's range; `half.rs` the
//!   `_Float16` values evaluated in `float`; `argument_pack.rs` the copies of a
//!   function using GNU `__builtin_va_arg_pack ()` made for its calls;
//!   `places.rs` lvalues, loads and stores; `alignment.rs` owns backing-place
//!   guarantees and all memory and allocation alignment; `bit_fields.rs`
//!   bit-field reads and writes; `bit_int.rs` the bit-precise integers calls
//!   pass in memory; `wide_bit_int.rs` those of more than 128 bits, which live
//!   in memory and compute in the C runtime beside it; `vectors.rs` GNU
//!   vectors, which live in memory and compute lane by lane; `initializers.rs`
//!   walks braced initializers; `assembly.rs` lowers GNU `asm` statements;
//!   `instrumentation.rs` the calls `-finstrument-functions` adds at entry and
//!   before each return; `vla.rs` evaluates saved array extents and runs the
//!   cleanups of the regions an exit leaves: dynamic stack restores, and GNU
//!   cleanup calls from `cleanup.rs`; `target_features.rs` refuses what an x86
//!   `target` attribute asks that bcc cannot compile, and calls both compilers
//!   refuse across features; `runtime_calls.rs` calls the runtime functions
//!   lowering names on its own, such as `pow` for a Windows `__builtin_powi`.
//! - Construction: `ssa.rs` holds the draft function and its SSA variables;
//!   `debug_locations.rs` and `debug_types.rs` what `-g` records beside it;
//!   `emit.rs` copies a finished draft into the module; `types.rs` maps C types
//!   to IR types; shared `crate::float_parsing::bits` turns folded floating
//!   constants into IR bits.
//! - Errors: `errors.rs`. Tests: `tests.rs` and `tests/`.
//!
//! C99: §5.1.2.3, pp. 13-15; PDF pp. 25-27 (program execution: lowering
//! keeps the abstract machine's side effects and sequence points).
//! C99: §6.3, pp. 42-48; PDF pp. 54-60 (conversions); §6.5, pp. 67-94;
//! PDF pp. 79-106 (expressions); §6.8, pp. 131-139; PDF pp. 143-151
//! (statements); §6.9, pp. 140-143; PDF pp. 152-155 (external definitions).

// Translation unit
mod address_taken;
mod extensions;
mod module_items;
mod symbols;
pub(crate) mod tcc_runtime;

// Function bodies
mod alignment;
mod argument_pack;
mod assembly;
mod bit_fields;
mod bit_int;
mod builtin_effects;
mod builtins;
mod cleanup;
mod complex;
mod decimal;
#[cfg(test)]
pub(crate) use decimal::routines as decimal_routines;
mod elementwise;
mod exceptions;
mod expressions;
mod general_regs;
mod global_registers;
mod gnu;
mod half;
mod hardbool;
mod initializers;
mod instrumentation;
mod multiversion;
mod nested;
mod places;
#[cfg(feature = "recursive-lowering-study")]
mod recursive;
mod runtime_calls;
mod sanitizer;
mod saturation;
mod stack_protection;
mod statements;
mod static_rounding;
mod storage_order;
mod target_features;
mod target_versions;
mod vectors;
mod vla;
mod wide_bit_int;
mod wide_vectors;
mod work;
mod x86;

// Construction
mod debug_locations;
mod debug_types;
mod emit;
mod ssa;
mod types;

// Diagnostics
mod call_diagnostics;
mod errors;
mod psabi;

use std::fmt;

pub(crate) use call_diagnostics::{
    CallDiagnostic,
    retained_call_diagnostics,
};
pub(crate) use errors::{
    Construct,
    LoweringError,
    LoweringErrorKind,
    LoweringErrors,
};
use module_items::Unit;
pub(crate) use psabi::{
    AbiWarning,
    report_abi_warnings,
};
use ssa::Draft;
pub(crate) use wide_bit_int::runtime as wide_bit_int_runtime;
use work::{
    Item,
    JumpTargets,
    Local,
    Operand,
    Place,
    StatementMode,
    Task,
};

use crate::{
    float_parsing::bits as floats,
    ir::{
        Block,
        FuncId,
        InstData,
        Module,
        Profile,
        Type,
        verify_function,
    },
    target::Target,
    translation_phases::{
        Context,
        SourceVector,
        SourceVectors,
        parsing::{
            ParsedTranslationUnit,
            syntax::ExpressionType,
        },
        semantic_analysis::{
            FunctionRecord,
            LabelId,
            RegionId,
            SemanticTranslationUnit,
            StatementId,
            TypeId,
        },
    },
    util::bump::{
        ArenaMap,
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

/// Panic message for entity queries that cannot miss. `Unit::new` refuses a
/// unit whose policy-bearing bindings (functions and linked or static
/// objects) lack entity facts, and lowering only queries those bindings.
const ENTITY_FACTS: &str = "entity facts checked by Unit::new: every function and linked or \
                            static object binding has retained entity facts";

/// Lowers a translation unit to an IR module for `target`, allocated in
/// `arena`. `scratch` holds each function's working state and is reset
/// between functions. A unit that any phase reported an error in is
/// refused; any construct outside the supported subset is reported with its
/// provenance, after every function has been attempted. With
/// `plain_inline`, plain inline-only bodies are lowered as copies for LLVM's
/// optimizing pipelines ([`Unit::lower_plain_inline_bodies`]).
/// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
#[cfg(test)]
pub(crate) fn lower_with_sources<'tu, 'ir>(
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    target: Target,
    arena: &'ir Bump,
    scratch: &mut Bump,
    plain_inline: bool,
) -> Result<LoweredUnit<'ir>, LoweringErrors<'ir>> {
    crate::pipeline::with_optional_retention(true, |retain_locals| {
        let mut options = LoweringOptions::default_for_build(plain_inline);
        options.retain_locals = retain_locals;
        lower_with_options(context, syntax, sema, target, arena, scratch, &mut options)
    })
}

/// Shared construction seam for task-based and experimental recursive
/// traversal. Optional O0 local storage follows `options.retain_locals`;
/// the caller retries without it after a backend support refusal. Required
/// and used storage stay. C99: §5.1.1.3p1, p. 11; PDF p. 23.
pub(crate) fn lower_with_options<'tu, 'ir>(
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    target: Target,
    arena: &'ir Bump,
    scratch: &mut Bump,
    options: &mut LoweringOptions,
) -> Result<LoweredUnit<'ir>, LoweringErrors<'ir>> {
    let mut errors = ArenaVec::new_in(arena);
    if !sema.lowerable(context) {
        errors.push(LoweringError {
            kind:   LoweringErrorKind::UnitHasErrors,
            source: None,
        });
        return Err(LoweringErrors {
            errors: arena.alloc_slice_copy(&errors),
        });
    }
    let (mut result, copied) = lower_unit(context, syntax, sema, target, arena, scratch, options);
    // Optional inline bodies cannot refuse an otherwise supported unit.
    if result.is_err() && copied {
        options.plain_inline = false;
        result = lower_unit(context, syntax, sema, target, arena, scratch, options).0;
    }
    result
}

/// [`lower_with_sources`], with the plain inline-only bodies when
/// `plain_inline` is set; also returns whether there was any.
fn lower_unit<'tu, 'ir>(
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    target: Target,
    arena: &'ir Bump,
    scratch: &mut Bump,
    options: &mut LoweringOptions,
) -> (Result<LoweredUnit<'ir>, LoweringErrors<'ir>>, bool) {
    let mut errors = ArenaVec::new_in(arena);
    let tables = Bump::new();
    let mut unit = match Unit::new(context, sema, target, arena, &tables) {
        | Ok(unit) => unit,
        | Err(error) => {
            let errors = arena.alloc_slice_copy(&[error]);
            return (Err(LoweringErrors { errors }), false);
        },
    };
    unit.retain_local_statics = options.retain_locals;
    // Checked arithmetic (`-fsanitize`) calls its handlers, which a
    // query's unevaluated operand must not.
    unit.late_constant_queries =
        options.late_constant_queries && unit.sanitizer.options.checks.is_empty();
    unit.stack_locals = context.configuration.stack_locals();
    unit.begin_debug_info(syntax);
    // A freestanding program supplies its own library, so no library
    // function is a builtin there, as Clang's -ffreestanding implies
    // -fno-builtin. C99: §5.1.2.1, p. 11; PDF p. 23.
    unit.module
        .set_library_builtins(if context.configuration.hosted() {
            context.library_builtins
        } else {
            crate::configuration::LibraryBuiltins::None
        });
    unit.module
        .set_null_pointer_is_valid(context.code_assumptions.null_pointer_is_valid);
    unit.module
        .set_signaling_nans(context.configuration.signaling_nans());
    // Clang's `-ftrapping-math` is strict exception behavior, and GCC
    // documents the option as keeping user-visible traps and flags.
    let trapping_math = {
        use crate::configuration::RelaxedFloatingPoint::NoTrappingMath;
        context.configuration.gives_floating_point(NoTrappingMath)
            && !context.configuration.relaxes_floating_point(NoTrappingMath)
    };
    unit.module.set_floating_environment_access(
        context.fenv_access || context.fenv_round || trapping_math,
    );
    // GCC compiles a relational operator to a signaling comparison
    // (`comisd`, `fcomi`, `__lttf2`) at every level; Clang to a quiet one,
    // unless exceptions are strict, where it emits LLVM's signaling
    // `constrained.fcmps`. The other identities keep the quiet form.
    unit.signaling_compares = context.configuration.compiler_identity()
        == crate::configuration::CompilerIdentity::Gcc
        || unit.module.floating_environment_access();
    // `-frounding-math` alone keeps Clang's exceptions ignored, so its
    // comparisons stay quiet, but the optimizer still keeps each operation
    // where the program runs it, as for the flags.
    unit.module.set_dynamic_rounding(
        context.fenv_access || context.fenv_round || context.configuration.rounding_math(),
    );
    unit.module.set_preemptible_definitions(
        context
            .configuration
            .code_options()
            .interposable_definitions(context.configuration.target()),
    );
    unit.module
        .set_fast_math(context.configuration.contract_flags(context.fp_pragmas));
    unit.module
        .set_general_regs_only(context.configuration.general_regs_only());
    unit.module
        .set_non_call_exceptions(context.configuration.non_call_exceptions());
    unit.module
        .set_user_interrupts(context.configuration.user_interrupts());
    let plain_inline = options.plain_inline && unit.lower_plain_inline_bodies();
    let functions = unit.declare_items(syntax, &mut errors);
    let functions = nested::definition_order(&unit, &functions, arena);
    let mut function_sources = ArenaVec::new_in(arena);
    for record in functions {
        scratch.reset();
        let Some(func) = record.1 else {
            continue;
        };
        // Record the binding-to-emitted-symbol association at its owner,
        // including assembler aliases. ABI diagnostics need no syntax walk
        // or spelling-based reconstruction. C99 §5.1.1.3p1, p. 11; PDF p. 23.
        if let Some(binding) = record.0.binding {
            function_sources.push((
                unit.module.function(func).name,
                sema.bindings[binding].name.source_vectors,
            ));
            unit.enter_clone(Some(func));
            if let Err(error) = unit.check_function_target(binding) {
                errors.push(error);
                unit.enter_clone(None);
                continue;
            }
        }
        let lowered = FunctionLowerer::lower(&mut unit, record.0, func, None, scratch, options);
        unit.enter_clone(None);
        if let Err(error) = lowered {
            // A plain inline-only body is optional: one that lowering
            // refuses is not emitted, and calls keep reaching the external
            // definition (C99 §6.7.4p6). Its copy stays bodiless.
            // The module planner already reports a local static it could not
            // define; the body declaring it refuses with the same error.
            if !record
                .0
                .binding
                .is_some_and(|binding| unit.optional_inline_body(binding))
                && !errors.contains(&error)
            {
                errors.push(error);
            }
        }
    }
    argument_pack::lower_live_copies(
        &mut unit,
        scratch,
        options,
        &mut errors,
        &mut function_sources,
    );
    unit.lend_through_inlining(&mut errors);
    general_regs::check(
        &unit.module,
        target,
        &function_sources,
        scratch,
        &mut errors,
    );
    let result = if errors.is_empty() {
        let call_diagnostics = arena.alloc_slice_copy(&unit.call_diagnostics);
        let abi_warnings = arena.alloc_slice_copy(&unit.abi_warnings);
        Ok(LoweredUnit {
            call_diagnostics,
            abi_warnings,
            module: unit.into_module(),
            function_sources: arena.alloc_slice_copy(&function_sources),
        })
    } else {
        Err(LoweringErrors {
            errors: arena.alloc_slice_copy(&errors),
        })
    };
    (result, plain_inline)
}

/// IR and the source owners recorded while its function definitions are
/// projected from semantic bindings. Raw textual IR remains source-free.
/// C99: §5.1.1.3p1, p. 11; PDF p. 23.
pub(crate) struct LoweredUnit<'ir> {
    pub(crate) module:           Module<'ir>,
    pub(crate) call_diagnostics: &'ir [CallDiagnostic],
    /// `-Wpsabi`'s warnings, which code generation reports.
    pub(crate) abi_warnings:     &'ir [AbiWarning<'ir>],
    pub(crate) function_sources: &'ir [(&'ir str, SourceVectors)],
}

/// Test adapter for the pre-ABI module seam.
#[cfg(test)]
pub(crate) fn lower_translation_unit<'tu, 'ir>(
    context: &Context<'tu>,
    syntax: &ParsedTranslationUnit<'tu>,
    sema: &SemanticTranslationUnit<'tu>,
    target: Target,
    arena: &'ir Bump,
    scratch: &mut Bump,
) -> Result<Module<'ir>, LoweringErrors<'ir>> {
    lower_with_sources(context, syntax, sema, target, arena, scratch, true).map(|unit| unit.module)
}

impl<'u, 'a, 'tu, 'ir, 's> FunctionLowerer<'u, 'a, 'tu, 'ir, 's> {
    /// Lowers one function definition and installs its body; `copy` makes
    /// it the copy of a function using the argument pack for one call's
    /// anonymous arguments (`argument_pack.rs`).
    fn lower(
        unit: &'u mut Unit<'a, 'tu, 'ir>,
        record: &'tu FunctionRecord<'tu>,
        func: FuncId,
        copy: Option<argument_pack::PackCopy<'a, 'tu>>,
        scratch: &'s Bump,
        options: &mut LoweringOptions,
    ) -> Result<(), LoweringError> {
        // A copy for one call's argument pack is not a definition of its own.
        if copy.is_none() {
            unit.warn_definition(record);
        }
        let mut lowerer = Self::new(unit, record, func, copy, scratch)?;
        #[cfg(feature = "recursive-lowering-study")]
        {
            lowerer.recursion = recursive::State::new(options.recursive, options.sample_stack);
        }
        let result = lowerer.run();
        #[cfg(feature = "recursive-lowering-study")]
        options.stats.merge(lowerer.recursion.stats);
        #[cfg(not(feature = "recursive-lowering-study"))]
        let _ = options;
        result?;
        lowerer.finish_body()?;
        lowerer.seal_landings();
        let FunctionLowerer {
            unit,
            draft,
            borrowed,
            inlined_calls,
            ..
        } = lowerer;
        emit::emit(draft, &mut unit.module, func, &mut unit.call_diagnostics)?;
        // An `apply_args` of a definition without a prototype may hold
        // arguments the signature does not name, which the LLVM back end
        // cannot save (`Function::unprototyped`).
        // C99: §6.5.2.2 paragraph 6, p. 71; PDF p. 83.
        let function = unit.module.function(func);
        if record.binding.is_some_and(|binding| {
            matches!(
                unit.sema.types.kind(unit.sema.bindings[binding].ty),
                crate::translation_phases::semantic_analysis::TypeKind::Function {
                    prototype: false,
                    ..
                }
            )
        }) && function
            .body
            .as_ref()
            .is_some_and(|body| body.uses_opcode(&[crate::ir::Opcode::ApplyArgs]))
        {
            unit.module.function_mut(func).unprototyped = true;
        }
        unit.lend_features(func, borrowed);
        let calling = record.binding;
        unit.inlined_calls
            .extend(inlined_calls.iter().map(|&call| (func, calling, call)));
        unit.defines_symbol(crate::ir::Symbol::Function(func));
        if cfg!(debug_assertions) {
            let errors = verify_function(&unit.module, func, Profile::PreAbi, scratch);
            assert!(
                errors.is_empty(),
                "lowering produced invalid IR:\n{}\n{}",
                fmt::from_fn(|f| errors.iter().try_for_each(|error| writeln!(f, "{error}"))),
                unit.module.display_function(func),
            );
        }
        Ok(())
    }

    /// Pops and performs tasks until the body is lowered.
    fn run(&mut self) -> Result<(), LoweringError> {
        #[cfg(feature = "recursive-lowering-study")]
        if self.recursion.enabled {
            return self.run_recursive();
        }
        while let Some(task) = self.tasks.pop() {
            self.step(task)?;
        }
        debug_assert!(self.operands.is_empty(), "every operand is consumed");
        Ok(())
    }

    /// Performs one task, pushing any that follow from it.
    fn step(&mut self, task: Task<'tu>) -> Result<(), LoweringError> {
        if self.unit.source_lines || self.draft.locating {
            self.track_line(task);
        }
        match task {
            | Task::Statement(statement)
            | Task::StatementValue(statement)
            | Task::StatementEffects(statement) =>
                self.ub.statement = Some(statement.source_vectors),
            | Task::Declaration(declaration) =>
                self.ub.statement = Some(declaration.source_vectors),
            | _ => {},
        }
        match task {
            | Task::Statement(statement) => self.statement(statement, StatementMode::Discard),
            | Task::StatementValue(statement) => self.statement(statement, StatementMode::Value),
            | Task::StatementEffects(statement) =>
                self.statement(statement, StatementMode::Effects),
            | Task::Declaration(declaration) => self.declaration(declaration),
            | Task::DeclareBinding(binding, initializer, source) =>
                self.declare_binding(binding, initializer, source),
            | Task::FinishBound(index) => self.finish_bound(index),
            | Task::Sizeof(object, result, source) => {
                let size = self.emit_size_formula(object, source)?;
                let ty = self.value_type(result, source)?;
                let size = self.extend(size, false, ty);
                self.push_item(Operand::Value(size), result);
                Ok(())
            },
            | Task::CleanupNormal(statement) => self.cleanup_normal(statement, false),
            | Task::CleanupKeepStack(statement) => self.cleanup_normal(statement, true),
            | Task::RestoreDebugScope(scope) => {
                self.debug_scope = Some(scope);
                Ok(())
            },
            | Task::RestoreStaticRounding(direction) => {
                self.static_rounding = direction;
                Ok(())
            },
            | Task::CloseSlotScope(parent) => {
                self.draft.close_scope(parent);
                Ok(())
            },
            | Task::Enter { block, seal } => {
                if seal {
                    self.draft.seal(block);
                }
                self.draft.switch_to(block);
                Ok(())
            },
            | Task::JumpTo { block, seal } => {
                self.draft.jump(block, &[]);
                if seal {
                    self.draft.seal(block);
                }
                Ok(())
            },
            | Task::Seal(block) => {
                self.draft.seal(block);
                Ok(())
            },
            | Task::Return(statement) => self.return_value(statement),
            | Task::IndirectJump(statement) => self.indirect_jump(statement),
            | Task::Switch { statement, exit } => self.switch(statement, exit),
            | Task::EndSwitch { statement, exit } => {
                self.end_switch(statement, exit);
                Ok(())
            },
            | Task::Initialize {
                object,
                offset,
                ty,
                bit_field,
                reverse,
            } => self.initialize(object, offset, ty, bit_field, reverse),
            | Task::InitializeZero {
                object,
                offset,
                size,
                ty,
                mask,
            } => self.initialize_zero(object, offset, size, ty, mask),
            | Task::InitializeBits {
                object,
                offset,
                ty,
                significand,
                exponent,
            } => self.initialize_bits(object, offset, ty, significand, exponent),
            | Task::InitializeCopies {
                object,
                offset,
                size,
                stride,
                count,
                zero,
            } => self.initialize_copies(object, offset, size, stride, count, zero),
            | Task::InitializeString {
                object,
                offset,
                size,
                literal,
                ty,
            } => self.initialize_string(object, offset, size, literal, ty),
            | Task::InitializeAggregate {
                object,
                ty,
                initializer,
            } => self.initialize_aggregate(object, ty, initializer),
            | Task::RememberInitializer(index) => {
                self.initializer_values[index] = *self
                    .operands
                    .last()
                    .expect("an initializer value is on the stack");
                Ok(())
            },
            | Task::ReuseInitializer(index) => {
                self.operands.push(self.initializer_values[index]);
                Ok(())
            },
            | Task::PushSlot { slot, ty } => {
                let address = self.inst(InstData::StackAddr { slot }, Type::Ptr);
                self.operands.push(Item {
                    operand: Operand::Place(Place::Memory(address)),
                    ty,
                });
                Ok(())
            },
            | Task::Evaluate(expression) => {
                // A compound assignment's first conversion is its own store
                // back to the left operand's type.
                let skip = match expression.kind {
                    | ExpressionType::Binary { operator, .. }
                        if expressions::compound_operator(operator).is_some() =>
                        1,
                    | _ => 0,
                };
                self.tasks.push(Task::Convert { expression, skip });
                self.evaluate_raw(expression)
            },
            | Task::EvaluateRaw(expression) => self.evaluate_raw(expression),
            | Task::BuiltinEffects(expression, context) =>
                self.builtin_effects(expression, context),
            | Task::SnapshotArgument(expression) => self.snapshot_argument(expression),
            | Task::ForwardPack(expression) => self.forward_pack(expression),
            | Task::Convert { expression, skip } => {
                self.ub.site = Some(expression);
                self.convert_recorded(expression, skip)
            },
            | Task::Finish(expression) => {
                self.ub.site = Some(expression);
                self.finish(expression)
            },
            | Task::FinishBuiltin(expression, builtin) => {
                self.ub.site = Some(expression);
                self.finish_builtin(expression, builtin)
            },
            | Task::StaticChain(call) => {
                let item = self.pop();
                let chain = self.value(item, call.source_vectors)?;
                self.static_chains.push((call, chain));
                Ok(())
            },
            | Task::FinishVectorBuiltin(expression) => self.finish_vector_builtin(expression),
            | Task::FinishTargetBuiltin(expression) => self.finish_target_builtin(expression),
            | Task::OmittedConditional {
                expression,
                conditional,
                otherwise,
                merge,
            } => self.omitted_conditional(expression, conditional, otherwise, merge),
            | Task::Assembly(statement) => self.finish_assembly(statement),
            | Task::ReadForUpdate(expression) => {
                self.ub.site = Some(expression);
                let place = *self.operands.last().expect("the place is on the stack");
                self.operands.push(place);
                self.read_for_update(expression)
            },
            | Task::Discard => {
                _ = self.pop_excess();
                Ok(())
            },
            | Task::Settle => {
                let item = self.pop();
                self.operands.push(item);
                Ok(())
            },
            | Task::Condition {
                expression,
                then,
                otherwise,
            } => self.condition(expression, then, otherwise),
            | Task::DeclaredValue {
                binding,
                to,
                source,
            } => self.declared_value(binding, to, source),
            | Task::Branch { then, otherwise } => self.branch(then, otherwise),
            | Task::Logical { and, right, merge } => self.logical(and, right, merge),
            | Task::JumpWithValue { merge, truth } => self.jump_with_value(merge, truth),
            | Task::Merge { merge, ty, truth } => {
                self.merge(merge, ty, truth);
                Ok(())
            },
            | Task::ConditionalArms {
                conditional,
                then,
                otherwise,
                merge,
                ty,
                distribution,
            } => self.conditional_arms(conditional, then, otherwise, merge, ty, distribution),
            | Task::ConvertArm(index) => self.convert_arm(index),
        }
    }
}

/// The state of lowering one function body.
struct FunctionLowerer<'u, 'a, 'tu, 'ir, 's> {
    unit:                &'u mut Unit<'a, 'tu, 'ir>,
    /// The constant rounding mode `#pragma STDC FENV_ROUND` names where
    /// lowering stands (`static_rounding.rs`).
    static_rounding:     Option<crate::translation_phases::pragma_fenv::RoundingDirection>,
    record:              &'tu FunctionRecord<'tu>,
    /// The function's name, for naming its static locals.
    name:                &'a str,
    /// The function's debug scope, when the module has debug information.
    debug_scope:         Option<crate::ir::DebugScope>,
    draft:               Draft<'s>,
    scratch:             &'s Bump,
    #[cfg(feature = "recursive-lowering-study")]
    recursion:           recursive::State,
    tasks:               ArenaVec<'s, Task<'tu>>,
    operands:            ArenaVec<'s, Item>,
    complex_values:      ArenaVec<'s, [crate::ir::Value; 2]>,
    /// In debug builds, the values of decimal operands pushed so far,
    /// whose carriers no binary floating instruction may read
    /// (`decimal.rs`).
    decimal_carriers:    ArenaSet<'s, crate::ir::Value>,
    /// The casts, by address, whose conversion GCC's folder drops between
    /// a binary and a decimal floating type (`decimal.rs`).
    dropped_casts:       ArenaSet<'s, usize>,
    /// The operands of those casts, by address, which semantic analysis
    /// records the casts' conversions on, with each cast's type.
    dropped_conversions: ArenaMap<'s, usize, TypeId>,
    /// The `f32` values GCC carries for a plain half converted to the
    /// other half type, which a cast leaves unrounded (`half.rs`).
    widened:             ArenaVec<'s, crate::ir::Value>,
    /// The constants among them, which GCC rounds as `?:` arms.
    widened_constants:   ArenaVec<'s, crate::ir::Value>,
    /// Folded half constants GCC does not fold as it parses, which it
    /// converts as run-time values.
    runtime_constants:   ArenaVec<'s, crate::ir::Value>,
    /// Where each late constant query whose operand is being lowered
    /// began: the block and its instruction count, which
    /// `finish_constant_query` checks the operand's code against.
    query_starts:        ArenaVec<'s, (Block, usize)>,
    /// The arms of GCC's conditionals, by address, and whether either arm
    /// of each is evaluated with excess precision (`half.rs`).
    conditional_arms:    ArenaVec<'s, (usize, bool)>,
    /// GNU: each hardbool pattern this function selected, and the truth it
    /// selected it by, whose conversion back needs no check (`hardbool.rs`).
    hardbool_selects:    ArenaMap<'s, crate::ir::Value, crate::ir::Value>,
    /// Whether the conversions being applied belong to an arm of a GCC
    /// conditional neither of whose arms keeps excess precision.
    plain_arm:           bool,
    /// The latest conversion of a floating constant to an integer under
    /// GCC's rules, with the constant's bits and type, until the next
    /// conversions or store (`saturation.rs`).
    floating_conversion: Option<(crate::ir::Value, u128, Type)>,
    /// The expressions whose integer conversion GCC folds into the arms of
    /// a floating `?:` (`saturation.rs`).
    distributions:       ArenaVec<'s, saturation::Distribution<'s>>,
    initializer_values:  ArenaVec<'s, Item>,
    /// The guaranteed alignment of each known backing address.
    alignments:          ArenaMap<'s, crate::ir::Value, crate::ir::Align>,
    /// The storage of each automatic object, by binding.
    locals:              ArenaMap<'s, usize, Local>,
    incoming_sizes:      ArenaMap<'s, usize, crate::ir::Value>,
    /// The block of each label, created at its first `goto` or definition.
    labels:              ArenaMap<'s, LabelId, Block>,
    targets:             ArenaMap<'s, StatementId, JumpTargets>,
    /// The case blocks of the open switches, sealed when each ends.
    switch_blocks:       ArenaVec<'s, Block>,
    /// Where each open switch's blocks start in `switch_blocks`.
    switch_starts:       ArenaVec<'s, usize>,
    /// The stack slots of wide `_BitInt` results, and the address of the
    /// live value each holds (`wide_bit_int.rs`).
    wide_temporaries:    ArenaVec<'s, wide_bit_int::Temporary>,
    /// While positive, a consumed wide result keeps its slot: the code
    /// being lowered runs more than once (an atomic update's retry loop).
    wide_holds:          u32,
    /// The complex value an atomic read last took from the bytes it loaded
    /// into an object, and that object: a compound update of the value
    /// starts its retry loop from those bytes, padding included, rather
    /// than reading the atomic object again.
    atomic_snapshot:     Option<(u32, crate::ir::Value)>,
    /// The unqualified result type that `return` converts to.
    result:              TypeId,
    bounds:              ArenaMap<'s, usize, ssa::Var>,
    vla_tokens:          ArenaMap<'s, RegionId, ssa::Var>,
    /// Each cleanup scope's unwinding path, made when a call in it first
    /// needs one (`exceptions.rs`).
    landings:            ArenaMap<'s, RegionId, exceptions::Landing>,
    /// The landing blocks made so far, sealed when the body is done.
    landing_blocks:      ArenaVec<'s, Block>,
    /// The landing block that calls `abort`, once one exists.
    terminate:           Option<Block>,
    /// The block computed gotos branch through, once one exists.
    indirect:            Option<Block>,
    /// The latest call a `musttail` attribute marks, until its `return`:
    /// its block, its position there and its result
    /// ([`FunctionLowerer::musttail_return`]).
    musttail:            Option<(Block, usize, Option<crate::ir::Value>)>,
    /// What each exit passes to `-finstrument-functions`' exit routine,
    /// once the entry has called the entry routine (`instrumentation.rs`).
    instrumentation:     Option<instrumentation::Instrumentation>,
    /// The call a `return` statement returns as it is, by its expression's
    /// address, when the function returns a structure or union of the
    /// call's type: the call fills the function's own result object
    /// ([`FunctionLowerer::returned_call`]).
    returned_call:       Option<usize>,
    /// In a copy made for a call (`argument_pack.rs`), the anonymous
    /// arguments it received.
    pack:                Option<&'s [Item]>,
    /// A nested function's static chain: its definer's record
    /// (`nested.rs`).
    chain_in:            Option<crate::ir::Value>,
    /// This function's own chain record, if it defines nested functions.
    chain_record:        Option<crate::ir::Value>,
    /// Each call a `__builtin_call_with_static_chain` around it makes,
    /// with the chain it passes, until that call is lowered (`builtins.rs`).
    /// The builtins nest, in an argument, the chain, the callee or anywhere
    /// in the call, so each chain belongs to its own call expression, which
    /// takes it, and never to whichever call comes next.
    static_chains: ArenaVec<
        's,
        (
            &'tu crate::translation_phases::parsing::syntax::Expression<'tu>,
            crate::ir::Value,
        ),
    >,
    /// The trampoline slot of each nested function whose address this
    /// function takes.
    trampolines:         ArenaMap<'s, FuncId, crate::ir::StackSlot>,
    /// This function's non-local goto receiver, if a nested function jumps
    /// to one of its labels.
    receiver:            Option<Receiver>,
    /// What `UndefinedBehaviorSanitizer`'s checks remember (`sanitizer.rs`).
    ub:                  sanitizer::FunctionSanitizer<'s, 'tu>,
    /// The features the body's intrinsics and builtins borrowed from the
    /// command line (`target_features.rs`).
    borrowed:            crate::target::LentFeatures,
    /// The body's direct calls of `always_inline` functions, kept when the
    /// command line lends features (`target_features.rs`).
    inlined_calls:       ArenaVec<'s, target_features::InlinedCall>,
}

/// Where a nested function's jump to a label of a function around it
/// arrives (`nested.rs`).
#[derive(Clone, Copy)]
struct Receiver {
    /// The label index, then the `jmp_buf` saved before each call.
    buffer:   crate::ir::Value,
    /// The block that continues at the label the index names.
    dispatch: Block,
}

/// Traversal controls kept outside the AST and retained IR.
#[cfg_attr(
    feature = "recursive-lowering-study",
    expect(
        clippy::struct_excessive_bools,
        reason = "Independent emission and study switches, each set by its own caller."
    )
)]
pub(crate) struct LoweringOptions {
    pub(crate) plain_inline:          bool,
    /// Optional O0 local static storage; see [`lower_with_options`].
    pub(crate) retain_locals:         bool,
    /// The optimizer will run on the module: `__builtin_constant_p` of an
    /// operand that is no constant yet becomes an `is_constant` for it to
    /// answer. Without it the answer is zero, as GCC's and Clang's are
    /// without optimization.
    pub(crate) late_constant_queries: bool,
    #[cfg(feature = "recursive-lowering-study")]
    pub(crate) recursive:             bool,
    #[cfg(feature = "recursive-lowering-study")]
    pub(crate) sample_stack:          bool,
    #[cfg(feature = "recursive-lowering-study")]
    pub(crate) stats:                 recursive::Stats,
}

impl LoweringOptions {
    pub(crate) fn default_for_build(plain_inline: bool) -> Self {
        Self {
            plain_inline,
            retain_locals: true,
            late_constant_queries: false,
            #[cfg(feature = "recursive-lowering-study")]
            recursive: false,
            #[cfg(feature = "recursive-lowering-study")]
            sample_stack: false,
            #[cfg(feature = "recursive-lowering-study")]
            stats: recursive::Stats::default(),
        }
    }
}

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Gives the instructions `task` emits the physical source line of the
    /// statement or expression it lowers, for the WebAssembly back end's
    /// source map and the site's IR views, and its debug location for `-g`.
    /// A task without syntax keeps the line before it. Inside a macro expansion
    /// that is the file location of the first token (`Context::file_vector`):
    /// the outermost invocation's line, never the definition's, as in Clang's
    /// and GCC's line tables.
    fn track_line(&mut self, task: Task<'tu>) {
        let source = match task {
            | Task::Statement(statement)
            | Task::StatementValue(statement)
            | Task::StatementEffects(statement)
            | Task::Return(statement) => statement.source_vectors,
            | Task::Evaluate(expression)
            | Task::EvaluateRaw(expression)
            | Task::Finish(expression) => expression.source_vectors,
            | _ => return,
        };
        if source.length() == 0 {
            return;
        }
        let vector = self.unit.context.file_vector(source);
        if self.unit.source_lines
            && let Some(line) = self.home_line(vector)
        {
            self.draft.line = line;
        }
        if self.draft.locating {
            self.draft.location = self.debug_location(vector);
        }
    }

    /// The physical line of `vector` in the file that defines this
    /// function, or 0 when `vector` is in another file (a header that a
    /// `#include` inside the body brings in), whose lines are not the
    /// function's. `None` when the file's text was not recorded.
    pub(super) fn home_line(&self, vector: &SourceVector) -> Option<u32> {
        let context = self.unit.context;
        let home = context.file_vector(self.record.syntax.source_vectors);
        if context.physical_source_file(vector.source_file_index)
            != context.physical_source_file(home.source_file_index)
        {
            return Some(0);
        }
        context
            .physical_line(vector.source_file_index, vector.index as usize)
            .filter(|&line| line != 0)
    }
}

// Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
pub(crate) mod tests;
