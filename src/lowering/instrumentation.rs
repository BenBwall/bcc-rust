//! `-finstrument-functions`: each function a unit defines calls
//! `__cyg_profile_func_enter (this_fn, call_site)` as it starts and
//! `__cyg_profile_func_exit (this_fn, call_site)` before each return, with
//! its own address and the address it returns to
//!
//! ```text
//! v0 = func_addr @f
//! v1 = return_address
//! call @__cyg_profile_func_enter(v0, v1)
//! ...
//! call @__cyg_profile_func_exit(v0, v1)
//! ret v2
//! ```
//!
//! Lowering writes the calls, as GCC does before it inlines, so a body the
//! optimizer later inlines still reports its own entry and exit, and every
//! back end and the interpreter run the same calls. The exit call comes
//! after the cleanups a `return` runs, and before a `musttail` call, after
//! its arguments, as Clang places it; an exit by `longjmp`, by a call that
//! does not return or by an exception unwinding the frame calls nothing, as
//! in Clang (GCC's finally clause calls it while an exception unwinds). A
//! function with `no_instrument_function` is left alone, as is a naked one,
//! whose body may hold nothing but assembly, and an inline definition that
//! supplies no external definition (C99's inline-only definition, GNU
//! `extern inline`), as GCC and Clang leave it: such a body is never the
//! function's own, so it reports nothing where it is expanded and adds no
//! reference to the external symbol. A static function is instrumented
//! wherever its body is expanded, with its own address, except, under
//! GCC's rules, the `always_inline` functions of bcc's resource headers,
//! whose GCC counterparts are GNU `extern inline`. An interrupt
//! handler, and any
//! function on WebAssembly, whose code has no return addresses, are refused
//! by name. The routines are the program's: the unit may define them, with
//! `no_instrument_function`, or link a library that does
//! (`runtime_calls.rs` calls them by name).
//! GNU extension: GCC manual, "Instrumentation Options",
//! `-finstrument-functions`.

use super::{
    FunctionLowerer,
    LoweringError,
    errors::{
        Construct,
        RuntimeCaller,
    },
    runtime_calls::RuntimeFunction,
};
use crate::{
    configuration::RuleSet,
    ir::{
        EntryConvention,
        FuncId,
        InstData,
        Opcode,
        Signature,
        Symbol,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            BodyEmission,
            DefinitionKind,
            Inlining,
        },
    },
};

/// What an instrumented function's exits pass on: the exit routine and the
/// two arguments its entry computed, which the entry block makes available
/// to every return.
#[derive(Clone, Copy)]
pub(super) struct Instrumentation {
    exit:      RuntimeFunction,
    this_fn:   Value,
    call_site: Value,
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// Calls the entry routine at the start of the function `func` being
    /// lowered, when the options ask for it and the function takes it. A
    /// copy made for one call (`argument_pack.rs`) reports the function it
    /// copies, as GCC's inlined body does.
    pub(super) fn instrument_entry(
        &mut self,
        func: FuncId,
        copy: bool,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        if !self
            .unit
            .context
            .configuration
            .code_options()
            .hardening
            .instrument_functions
        {
            return Ok(());
        }
        let Some(binding) = self.record.binding else {
            return Ok(());
        };
        // An inline definition that supplies no external definition (C99's
        // inline-only one, GNU `extern inline`) gets no calls, wherever its
        // body is expanded or kept as a private copy, as in GCC and Clang:
        // only an external or internal definition is instrumented.
        let inline_only = self
            .unit
            .sema
            .function_policy(binding)
            .is_some_and(|policy| {
                matches!(
                    policy.body,
                    BodyEmission::InlineOnly | BodyEmission::PrivateInline
                )
            });
        let attributes = self.unit.sema.entity_attributes(binding);
        let excluded = inline_only
            || attributes.is_some_and(|attributes| attributes.no_instrument)
            || self.weak_inline_gcc_leaves(binding)
            || self.gcc_header_intrinsic(binding, source);
        let entry = self.unit.module.function(func).entry;
        if excluded || entry == EntryConvention::Naked {
            return Ok(());
        }
        if entry == EntryConvention::Interrupt {
            return Err(LoweringError::unsupported(
                Construct::InstrumentedHandler,
                source,
            ));
        }
        if self.unit.target.is_wasm() {
            return Err(LoweringError::unsupported(
                Construct::InstrumentationTarget,
                source,
            ));
        }
        let reported = match (copy, self.unit.module.symbol(self.name)) {
            | (true, Some(Symbol::Function(original))) => original,
            | _ => func,
        };
        let signature = Signature {
            params:           &[Type::Ptr, Type::Ptr],
            aggregates:       &[],
            noundef:          &[],
            result:           None,
            variadic:         false,
            variadic_fixed:   None,
            extensions:       &[],
            result_extension: None,
            result_noundef:   false,
            variadic_noundef: false,
            chain:            false,
        };
        let caller = RuntimeCaller::Operation("-finstrument-functions");
        let enter =
            self.unit
                .runtime_function("__cyg_profile_func_enter", signature, caller, source)?;
        let exit =
            self.unit
                .runtime_function("__cyg_profile_func_exit", signature, caller, source)?;
        let this_fn = self.inst(InstData::FuncAddr { func: reported }, Type::Ptr);
        let call_site = self.nullary(Opcode::ReturnAddress);
        _ = self.call_runtime(enter, &[this_fn, call_site], None);
        self.instrumentation = Some(Instrumentation {
            exit,
            this_fn,
            call_site,
        });
        Ok(())
    }

    /// Under GCC's rules, whether `binding` is a weak inline definition that
    /// supplies no external definition and GCC leaves without calls: a GNU
    /// `extern inline` one, which GCC never compiles on its own, or an
    /// `always_inline` one, which GCC's instrumentation skips. bcc emits a
    /// weak inline definition as a weak definition, which Clang instruments
    /// as any other; GCC instruments only a plain C99 one.
    /// GNU extension: GCC manual, "Instrumentation Options"; "Common
    /// Function Attributes", `weak`.
    fn weak_inline_gcc_leaves(&self, binding: usize) -> bool {
        let Some(attributes) = self.unit.sema.entity_attributes(binding) else {
            return false;
        };
        attributes.weak
            && self.unit.context.configuration.compiler_identity().rules() == RuleSet::Gcc
            && self.unit.sema.definitions.iter().any(|definition| {
                definition.binding == binding && definition.kind == DefinitionKind::Inline
            })
            && (attributes.inlining == Inlining::Always || self.record.gnu_inline)
    }

    /// Under GCC's rules, whether `binding`, defined at `source`, is an
    /// `always_inline` function of one of bcc's embedded headers (as header
    /// search found it, not a file whose path looks like one), which GCC
    /// has no instrumented counterpart of. The headers that define such
    /// functions are the intrinsic headers, which stand in for GCC's, whose
    /// functions are all GNU `extern inline` (`__gnu_inline__`,
    /// `__always_inline__`, `__artificial__`), a definition GCC never
    /// instruments, inlined or not; and `<tgmath.h>`, whose overloaded
    /// wrappers GCC's own `<tgmath.h>` does not have (it selects the
    /// library function with `__builtin_tgmath`), so a GCC program calls
    /// no hook there either. bcc's are `static`, as Clang's are, and Clang
    /// instruments them as any other. A user's `always_inline` function,
    /// in a system header or not, is instrumented under both.
    /// GNU extension: GCC manual, "Instrumentation Options",
    /// `-finstrument-functions`.
    fn gcc_header_intrinsic(&self, binding: usize, source: SourceVectors) -> bool {
        let context = &self.unit.context;
        context.configuration.compiler_identity().rules() == RuleSet::Gcc
            && self
                .unit
                .sema
                .entity_attributes(binding)
                .is_some_and(|attributes| attributes.inlining == Inlining::Always)
            && context
                .get_source_vectors(source)
                .first()
                .is_some_and(|vector| {
                    context
                        .is_builtin_header(context.physical_source_file(vector.source_file_index))
                })
    }

    /// Calls the exit routine where the function is about to return, or to
    /// end with a `musttail` call, when its entry called the entry routine.
    pub(super) fn instrument_exit(&mut self) {
        if let Some(Instrumentation {
            exit,
            this_fn,
            call_site,
        }) = self.instrumentation
        {
            _ = self.call_runtime(exit, &[this_fn, call_site], None);
        }
    }
}
