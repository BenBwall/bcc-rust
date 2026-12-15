//! Cleanups that run while an exception or forced unwind passes through the
//! frame, under `-fexceptions`. A call that may unwind, made in the scope
//! of a variable whose `cleanup` attribute calls a function, ends its block
//! with `try`: the normal edge continues with the call's result, and the
//! unwind edge goes to the landing block of the innermost such scope.
//!
//! Each scope with a cleanup has one landing block, made when the first call
//! in it needs one, and one cleanup block after it:
//!
//! ```text
//! landing(k):            cleanup(k)(e: ptr):
//!     e = landing_pad        call f_k(&x_k)       ; guarded, see below
//!     jump cleanup(k)(e)     jump cleanup(k-1)(e) ; or `resume e` for the
//!                                                 ; outermost scope
//! ```
//!
//! so a call in scope `k` runs the cleanups of `k` and of every scope around
//! it, innermost first, as leaving the scopes normally does, and then lets
//! the unwinding go on. The stack of variable length arrays and `alloca`
//! needs no code: the unwinder restores the stack pointer from the frame's
//! call-frame information.
//!
//! A cleanup function that itself unwinds while unwinding is where the two
//! compilers part: GCC covers the call with the landing block of the scopes
//! around it, so their cleanups run and the new unwinding goes on, and
//! Clang with a landing block that calls `abort`, as it does for a C++
//! destructor that throws while unwinding. A cleanup function called on a
//! normal exit is guarded by the scopes around it under both.
//!
//! Which calls may unwind: every call, except of a function declared
//! `nothrow` (glibc's `__THROW`), and, under Clang's rules, `const` or
//! `pure`, which Clang marks `nounwind` and GCC does not. `leaf` and
//! `returns_twice` functions may unwind under both. Library calls lowering
//! makes for its own operations (`memcpy` for a copy, the helpers of wide
//! arithmetic) never unwind. A `musttail` call in a cleanup's scope is
//! refused before it gets here (`statements.rs`).
//!
//! GNU extension: GCC manual, "Common Variable Attributes", `cleanup` ("If
//! `-fexceptions` is enabled, then `cleanup_function` is run during the stack
//! unwinding that happens during the processing of the exception"), and
//! "Code Gen Options", `-fexceptions`; Itanium C++ ABI, "Exception
//! Handling", level I (a landing pad runs a frame's cleanups and resumes
//! with `_Unwind_Resume`).

use super::{
    FunctionLowerer,
    LoweringError,
    errors::{
        Construct,
        RuntimeCaller,
    },
    ssa::{
        Op,
        Terminator,
    },
    types::{
        Repr,
        repr,
    },
};
use crate::{
    builtins::BuiltinOperation,
    configuration::CompilerIdentity,
    ir::{
        Block,
        InstData,
        Signature,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            BinaryOperator,
            Expression,
            ExpressionType,
            UnaryOperator,
        },
        preprocessing::KeywordTokenType,
        semantic_analysis::{
            ArrayBound,
            Callee,
            CleanupKind,
            ConversionKind,
            ExpressionInfo,
            RegionId,
            TypeId,
            TypeKind,
        },
    },
    util::bump::ArenaVec,
};

/// The blocks of one cleanup scope's unwinding path.
#[derive(Clone, Copy, Debug)]
pub(super) struct Landing {
    /// The landing block calls in the scope unwind to.
    pad:     Block,
    /// The block that runs the scope's cleanup with the exception object
    /// it takes, then those of the scopes around it.
    cleanup: Block,
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// Ends the block after a call just pushed, the call expression
    /// `expression` to the function `callee` names (if it names one), with
    /// `try` when the call may unwind in the scope of a cleanup; returns
    /// the call's result where the code goes on.
    pub(super) fn unwind_call(
        &mut self,
        result: Option<Value>,
        expression: &Expression<'_>,
        callee: Option<usize>,
    ) -> Result<Option<Value>, LoweringError> {
        if !self.unit.context.configuration.exceptions()
            || callee.is_some_and(|binding| !self.may_unwind(expression, binding))
        {
            return Ok(result);
        }
        let region = self
            .unit
            .sema
            .control
            .expression_point(expression)
            .map(|point| point.region);
        match self.unwind_target(region, expression.source_vectors)? {
            | Some(landing) => Ok(self.guard_call(result, landing)),
            | None => Ok(result),
        }
    }

    /// Whether the call `call` of the function `binding` may unwind:
    /// whether, where the call is made, the function is declared neither
    /// `nothrow` nor, under Clang's rules, `const` or `pure`. A declaration
    /// after the call does not change it, as Clang still guards the call.
    pub(super) fn may_unwind(&self, call: &Expression<'_>, binding: usize) -> bool {
        let clang = self.unit.context.configuration.compiler_identity() != CompilerIdentity::Gcc;
        if let Some(pure) = self.unit.sema.unwinding_call(call) {
            return !(clang && pure);
        }
        self.function_may_unwind(binding)
    }

    /// Whether the function `binding` may unwind as its declarations say:
    /// none says `nothrow` nor, under Clang's rules, `const` or `pure`.
    pub(super) fn function_may_unwind(&self, binding: usize) -> bool {
        let clang = self.unit.context.configuration.compiler_identity() != CompilerIdentity::Gcc;
        !self
            .unit
            .sema
            .entity_attributes(binding)
            .is_some_and(|attributes| attributes.nothrow || (clang && attributes.pure))
    }

    /// Ends the current block, whose last instruction is a call with
    /// `result`, with `try` to a new block and to `landing`, and continues
    /// in the new block, where the result is its parameter.
    pub(super) fn guard_call(&mut self, result: Option<Value>, landing: Block) -> Option<Value> {
        let types: &[Type] = match result {
            | Some(value) => &[self.draft.value_type(value)],
            | None => &[],
        };
        let next = self.draft.create_block(types);
        let normal = self.draft.edge(next, result.as_slice());
        let unwind = self.draft.edge(landing, &[]);
        self.draft.terminate(Terminator::Try([normal, unwind]));
        self.draft.seal(next);
        self.draft.switch_to(next);
        self.draft.block_params(next).first().copied()
    }

    /// The landing block a call that may unwind in `region` goes to: that
    /// of the innermost scope around it whose cleanup calls a function, or
    /// none outside every such scope.
    pub(super) fn unwind_target(
        &mut self,
        region: Option<RegionId>,
        source: SourceVectors,
    ) -> Result<Option<Block>, LoweringError> {
        Ok(self
            .cleanup_scope(region)
            .map(|scope| self.landing(scope, source))
            .transpose()?
            .map(|landing| landing.pad))
    }

    /// The innermost region around `region`, itself included, whose cleanup
    /// calls a function.
    fn cleanup_scope(&self, region: Option<RegionId>) -> Option<RegionId> {
        let regions = self.unit.sema.control.regions;
        let mut cleanup = regions[region?.0].nearest_cleanup;
        while let Some(scope) = cleanup {
            let fact = regions[scope.0];
            if matches!(fact.cleanup, CleanupKind::Call { .. }) {
                return Some(scope);
            }
            cleanup = regions[fact.parent?.0].nearest_cleanup;
        }
        None
    }

    /// The innermost cleanup scope around `scope`, not itself: the scope a
    /// call of `scope`'s cleanup function is made in.
    pub(super) fn outer_cleanup_scope(&self, scope: RegionId) -> Option<RegionId> {
        let parent = self.unit.sema.control.regions[scope.0].parent?;
        self.cleanup_scope(Some(parent))
    }

    /// The unwinding path of the cleanup scope `scope`, made on first use,
    /// with those of the scopes around it (see the module docs). The paths
    /// are made outermost first, in a loop rather than by recursion, since
    /// scopes nest as deep as blocks do.
    fn landing(
        &mut self,
        scope: RegionId,
        source: SourceVectors,
    ) -> Result<Landing, LoweringError> {
        let mut missing = ArenaVec::new_in(self.scratch);
        let mut next = Some(scope);
        while let Some(scope) = next
            && !self.landings.contains_key(&scope)
        {
            missing.push(scope);
            next = self.outer_cleanup_scope(scope);
        }
        while let Some(scope) = missing.pop() {
            let outer = self
                .outer_cleanup_scope(scope)
                .and_then(|outer| self.landings.get(&outer).copied());
            self.make_landing(scope, outer, source)?;
        }
        self.landings
            .get(&scope)
            .copied()
            .ok_or_else(|| LoweringError::missing("a cleanup scope has no landing block", source))
    }

    /// Makes the unwinding path of `scope`, whose cleanup's path goes on
    /// to `outer`'s.
    fn make_landing(
        &mut self,
        scope: RegionId,
        outer: Option<Landing>,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let CleanupKind::Call { variable, function } =
            self.unit.sema.control.regions[scope.0].cleanup
        else {
            return Err(LoweringError::missing(
                "a cleanup scope calls no function",
                source,
            ));
        };
        let current = self.draft.current();
        let pad = self.draft.create_block(&[]);
        let cleanup = self.draft.create_block(&[Type::Ptr]);
        _ = self.landings.insert(scope, Landing { pad, cleanup });
        // The cleanup blocks of the scopes inside gain edges as calls there
        // need theirs.
        self.landing_blocks.push(pad);
        self.landing_blocks.push(cleanup);

        self.draft.switch_to(pad);
        let exception = self
            .draft
            .push(Op::Inst(InstData::LandingPad), Some(Type::Ptr))
            .expect("`landing_pad` has a result");
        self.draft.jump(cleanup, &[exception]);

        self.draft.switch_to(cleanup);
        let exception = self.draft.block_params(cleanup)[0];
        // A cleanup function that unwinds: see the module docs.
        let unwind = match self.unit.context.configuration.compiler_identity() {
            | CompilerIdentity::Gcc => Unwind::Into(outer.map(|outer| outer.pad)),
            | _ => Unwind::Terminate,
        };
        self.call_cleanup(variable.0, function.0, unwind, source)?;
        match outer {
            | Some(outer) => self.draft.jump(outer.cleanup, &[exception]),
            | None => self.draft.terminate(Terminator::Resume(exception)),
        }
        self.draft.switch_to(current);
        Ok(())
    }

    /// The landing block Clang's rules send a cleanup function that unwinds
    /// while unwinding to: it calls `abort`, as Clang's terminate landing
    /// pad does in C.
    fn terminate_landing(&mut self, source: SourceVectors) -> Result<Block, LoweringError> {
        if let Some(block) = self.terminate {
            return Ok(block);
        }
        let abort = self.unit.runtime_function(
            "abort",
            Signature {
                params:           &[],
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
            },
            RuntimeCaller::Operation("a cleanup that unwinds while unwinding"),
            source,
        )?;
        let current = self.draft.current();
        let block = self.draft.create_block(&[]);
        self.terminate = Some(block);
        self.landing_blocks.push(block);
        self.draft.switch_to(block);
        _ = self
            .draft
            .push(Op::Inst(InstData::LandingPad), Some(Type::Ptr));
        _ = self.call_runtime(abort, &[], None);
        self.draft.terminate(Terminator::Unreachable);
        self.draft.switch_to(current);
        Ok(block)
    }

    /// Guards a cleanup function's call just pushed, of the function
    /// `function`, as `unwind` says.
    pub(super) fn unwind_cleanup_call(
        &mut self,
        function: usize,
        unwind: Unwind,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        if !self.unit.context.configuration.exceptions() || !self.function_may_unwind(function) {
            return Ok(());
        }
        let landing = match unwind {
            | Unwind::Into(landing) => landing,
            | Unwind::Terminate => Some(self.terminate_landing(source)?),
        };
        if let Some(landing) = landing {
            _ = self.guard_call(None, landing);
        }
        Ok(())
    }

    /// Seals the landing and cleanup blocks, whose predecessors are all
    /// known once the body is lowered.
    pub(super) fn seal_landings(&mut self) {
        for index in 0..self.landing_blocks.len() {
            let block = self.landing_blocks[index];
            self.draft.seal(block);
        }
    }
}

/// Where a cleanup function's call unwinds to.
#[derive(Clone, Copy, Debug)]
pub(super) enum Unwind {
    /// The landing block of the scopes around it, if any.
    Into(Option<Block>),
    /// A landing block that calls `abort` (Clang's rule while unwinding).
    Terminate,
}

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Under `-fnon-call-exceptions`, refuses an operation of `expression`
    /// that may trap, in the scope of a cleanup. GCC gives such an operation
    /// an exception edge to the scope's landing pad, so that a signal
    /// handler that unwinds from the trap runs the cleanup; bcc refuses it by
    /// name instead, so its landing pads are only ever entered from calls,
    /// and a trap outside every cleanup's scope needs nothing but the exact
    /// call-frame information every function already has. What may trap
    /// follows GCC 14's `tree_could_trap_p` and `operation_could_trap_p`, as
    /// its `-fdump-tree-cfg-eh` shows the edges ([`Self::may_trap`]).
    /// GNU extension: GCC manual, "Code Gen Options", `-fnon-call-exceptions`.
    pub(super) fn check_trap_in_cleanup_scope(
        &mut self,
        expression: &'tu Expression<'tu>,
        info: &ExpressionInfo<'tu>,
    ) -> Result<(), LoweringError> {
        let configuration = self.unit.context.configuration;
        if !configuration.non_call_exceptions() || !self.may_trap(expression, info)? {
            return Ok(());
        }
        let region = self
            .unit
            .sema
            .control
            .expression_point(expression)
            .map(|point| point.region);
        if self.cleanup_scope(region).is_some() {
            return Err(LoweringError::unsupported(
                Construct::TrappingInCleanupScope,
                expression.source_vectors,
            ));
        }
        Ok(())
    }

    /// Whether evaluating `expression` itself, not its operands, may trap
    /// ([`Self::check_trap_in_cleanup_scope`]), as GCC 14 decides it:
    ///
    /// - an access through a pointer (`*p`, `p->m`), or a subscript unless its
    ///   base is an array object and its index a constant within the array
    ///   (`a[1]` of `int a[4]` does not trap; `a[i]` and `a[5]` may);
    /// - an integer division or remainder by anything but a constant other than
    ///   0, and here also by -1, whose quotient of the least integer traps on
    ///   x86 (GCC gives that no edge);
    /// - under `-ftrapping-math` (the default), floating `+`, `-`, `*`, `/` and
    ///   increments, and conversions to, from or between floating types,
    ///   explicit or implicit, but not negation, a constant, or a move; here
    ///   also a conversion from floating to integer, which raises invalid for a
    ///   NaN (GCC gives that no edge);
    /// - `<`, `<=`, `>` and `>=` of floating values unless
    ///   `-ffinite-math-only`, and `==`, `!=` and truth tests only under
    ///   `-fsignaling-nans`;
    /// - a builtin given a pointer, which lowering may expand without a call
    ///   (`__builtin_memcpy`, an atomic), an outer frame's or return address,
    ///   which reads up the frame chain, and the `va_list` operations.
    fn may_trap(
        &self,
        expression: &'tu Expression<'tu>,
        info: &ExpressionInfo<'tu>,
    ) -> Result<bool, LoweringError> {
        use BinaryOperator as B;
        use ExpressionType as E;
        let types = &self.unit.sema.types;
        let floating = |ty| match repr(types, ty) {
            | Ok(Repr::Float { .. }) => true,
            | Ok(Repr::Complex { component }) => component.is_float(),
            | _ => false,
        };
        let configuration = self.unit.context.configuration;
        let trapping_math = !configuration.no_trapping_math();
        let ordered = trapping_math && !configuration.finite_math_only();
        let signaling = configuration.signaling_nans();
        // A run-time conversion between different arithmetic types of which
        // one is floating (a cast to `void` computes nothing); a constant is
        // converted at compile time.
        let arithmetic = |ty| {
            matches!(
                repr(types, ty),
                Ok(Repr::Int { .. } | Repr::Bool | Repr::Float { .. } | Repr::Complex { .. })
            )
        };
        let converts = |from: TypeId, to: TypeId| {
            trapping_math
                && (floating(from) || floating(to))
                && arithmetic(from)
                && arithmetic(to)
                && repr(types, from).ok() != repr(types, to).ok()
        };
        let mut from = info.ty;
        for conversion in self.conversions(expression) {
            if matches!(
                conversion.kind,
                ConversionKind::Arithmetic
                    | ConversionKind::Assignment
                    | ConversionKind::DefaultArgument
            ) && converts(from, conversion.ty)
            {
                return Ok(true);
            }
            from = conversion.ty;
        }
        let operand = |e: &'tu Expression<'tu>| self.info(e).map(|info| floating(info.ty));
        Ok(match expression.kind {
            | E::Unary {
                operator: UnaryOperator::Indirection,
                ..
            }
            | E::IndirectMember { .. } => true,
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                right_expression,
            } =>
                !self.in_bounds(left_expression, right_expression)?
                    && !self.in_bounds(right_expression, left_expression)?,
            | E::Binary {
                operator: B::Division | B::Modulo | B::DivisionAssignment | B::ModuloAssignment,
                left_expression,
                right_expression,
            } => {
                let divisor = self.info(right_expression)?;
                if floating(divisor.ty) || operand(left_expression)? {
                    trapping_math
                } else {
                    !divisor
                        .integer
                        .is_some_and(|value| !value.is_zero() && value.value != -1)
                }
            },
            | E::Binary {
                operator:
                    B::Addition
                    | B::Subtraction
                    | B::Multiplication
                    | B::AdditionAssignment
                    | B::SubtractionAssignment
                    | B::MultiplicationAssignment,
                left_expression,
                right_expression,
            } =>
                trapping_math
                    && (floating(info.ty)
                        || operand(left_expression)?
                        || operand(right_expression)?),
            | E::Binary {
                operator: B::LessThan | B::GreaterThan | B::LessThanOrEqual | B::GreaterThanOrEqual,
                left_expression,
                right_expression,
            } => ordered && (operand(left_expression)? || operand(right_expression)?),
            | E::Binary {
                operator: B::Equal | B::NotEqual,
                left_expression,
                right_expression,
            } => signaling && (operand(left_expression)? || operand(right_expression)?),
            | E::Unary {
                operator:
                    UnaryOperator::PreIncrement
                    | UnaryOperator::PreDecrement
                    | UnaryOperator::PostIncrement
                    | UnaryOperator::PostDecrement,
                operand_expression,
            } => trapping_math && operand(operand_expression)?,
            | E::Unary {
                operator: UnaryOperator::LogicalNot,
                operand_expression,
            } => signaling && operand(operand_expression)?,
            | E::Cast {
                operand_expression, ..
            } => converts(self.info(operand_expression)?.ty, info.ty),
            // An outer frame's address reads up the chain of saved frame
            // pointers, which may end anywhere.
            | E::Call { .. }
                if let Some(Callee::Builtin {
                    instance: Some(instance),
                    ..
                }) = self
                    .unit
                    .sema
                    .call_facts(expression)
                    .map(|call| call.callee)
                    && matches!(instance.operation, BuiltinOperation::Address(_)) =>
            {
                let level = match instance
                    .operands
                    .first()
                    .and_then(|operand| operand.expression)
                {
                    | Some(level) => self.info(level)?.integer.map(|level| level.value),
                    | None => None,
                };
                level != Some(0)
            },
            // A builtin lowering expands, such as `__builtin_memcpy` or an
            // atomic, reads and writes through its pointer arguments with no
            // call to guard; an ordinary call is guarded, and a trap in its
            // callee unwinds to the call.
            | E::Call { arguments, .. }
                if matches!(
                    self.unit
                        .sema
                        .call_facts(expression)
                        .map(|call| call.callee),
                    Some(Callee::Builtin { .. })
                ) =>
            {
                let mut pointer = false;
                for &argument in &arguments {
                    pointer |= matches!(repr(types, self.info(argument)?.ty), Ok(Repr::Pointer));
                }
                pointer
            },
            // The `va_list` operations read and write through the list.
            | E::Builtin(builtin) => matches!(
                builtin.keyword,
                KeywordTokenType::BuiltinVaArg
                    | KeywordTokenType::BuiltinVaCopy
                    | KeywordTokenType::BuiltinVaStart
                    | KeywordTokenType::BuiltinVaEnd
            ),
            | _ => false,
        })
    }

    /// Whether `base[index]` reads an array object at a constant index
    /// within it, which cannot fault (GCC's `in_array_bounds_p`). The base's
    /// own evaluation is checked on its own: `p->a[1]` traps at `->`.
    fn in_bounds(
        &self,
        base: &'tu Expression<'tu>,
        index: &'tu Expression<'tu>,
    ) -> Result<bool, LoweringError> {
        let types = &self.unit.sema.types;
        let base_type = types.non_atomic(self.info(base)?.ty.unqualified());
        let TypeKind::Array(_, ArrayBound::Constant(length)) = types.kind(base_type) else {
            return Ok(false);
        };
        Ok(self.info(index)?.integer.is_some_and(|value| {
            value.wide.is_none() && (0..i128::from(length)).contains(&value.value)
        }))
    }
}
