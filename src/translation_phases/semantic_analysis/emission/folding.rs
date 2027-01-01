//! The values Clang's code generation folds without optimizing: the
//! condition of an `if`, a `switch`, a scalar `?:`, `&&` and `||` folds when
//! `CodeGenFunction::ConstantFoldsToSimpleInteger` succeeds, which is
//! `Expr::EvaluateAsInt` without side effects, refused when the condition
//! holds a label. A scalar `?:` whose operands are `Expr::isEvaluatable`
//! becomes a `select`, with no blocks. This is the one folding rule of the
//! dead flag; loops instead test the value IR emission produces, which
//! `functions.rs` models on its own (`EmitWhileStmt`).
//!
//! The evaluator starts from the constants semantic analysis already
//! computed, except where Clang's evaluator differs (`__builtin_constant_p`,
//! weak entities and floating arithmetic with a NaN result, which it
//! refuses as undefined), and extends them as Clang's evaluator does in C: a
//! comma whose left operand evaluates, a conditional, `&&` and `||` that
//! skip what they do not take, a statement expression of null and
//! side-effect-free expression statements, a `const` non-volatile object
//! that is not weak with a constant initializer (a scalar converted to its
//! type, or an element or member of an array or structure through its
//! initializer plan), the elements of a string literal, the address of an
//! object or function that is not weak (non-null, and comparable within one
//! object in bytes), `__builtin_expect`, `__builtin_constant_p`,
//! `__builtin_choose_expr`, `__builtin_abs`, the count-bit and byte-swap
//! builtins, and `strlen` of a string. Any other call, an assignment, an
//! increment, a volatile or other object read, a declaration in a statement
//! expression and anything this model does not know do not fold. An entity
//! is weak when `#pragma weak` or a declaration before its definition makes
//! it so, before the end of the body for a function Clang emits where it is
//! defined, and anywhere for one it emits after the whole unit. A value
//! that is a whole result (`?:` operands, initializers) holds no address of
//! an automatic, thread-local or `dllimport` object, which
//! `CheckLValueConstantExpression` refuses, and a literal and an object
//! compare distinct only where Clang's evaluator can tell.
//! C99: §6.6 paragraphs 2-3, 6 and 10, pp. 95-96; PDF pp. 107-108;
//! §6.5.13-§6.5.15, pp. 89-91; PDF pp. 101-103; §6.5.17 paragraph 2, p. 94;
//! PDF p. 106.
//! GNU extension: GCC manual, "Other Builtins" and "Statement Exprs".

use rustc_hash::FxBuildHasher;

use super::super::{
    Analyzer,
    ArrayBound,
    BindingKind,
    ConstantClass,
    DllStorage,
    Duration,
    ExpressionType,
    Floating,
    InitOperation,
    Integer,
    Linkage,
    TagKind,
    TypeId,
    TypeKind,
    WideIntegers,
    types::Scalar,
};
use crate::{
    builtins::{
        BitOperation,
        BuiltinId,
        BuiltinOperation,
        GenericBitResult,
    },
    float_parsing::LongDouble,
    translation_phases::{
        parsing::{
            declaration_syntax::{
                Declaration,
                DeclarationSpecifiers,
                Declarator,
                DesignatorType,
                Initializer,
                InitializerType,
                TypeQualifiers,
            },
            syntax::{
                BinaryOperator,
                BlockItem,
                Expression,
                ExpressionSlot,
                ExternalDeclaration,
                StatementType,
                UnaryOperator,
            },
        },
        preprocessing::{
            KeywordTokenType,
            LiteralEncoding,
            StringTokenType,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
        },
        interval_cover::last_writes,
        string_cache::StringCacheId,
    },
};

/// How deep the evaluator follows operands that semantic analysis did not
/// fold itself, counting an operand and a read of an object's initializer
/// each as a level. Deeper conditions are left unfolded, as without the
/// evaluator, so code after them stays emitted; Clang folds them. The bound
/// keeps the evaluator, which recurses, well within a 1 MiB stack in an
/// unoptimized build.
const DEPTH: u32 = 64;

/// Which compiler's rules `Analyzer::side_effects` follows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectRules {
    /// Every call and statement expression has side effects.
    Syntactic,
    /// The folding queries': a call of a function declared `const` or
    /// `pure` has its operands' alone, and a statement expression its
    /// contents', any `asm` or SEH statement included.
    Folding,
    /// Clang's `Expr::HasSideEffects` (`Analyzer::clang_has_side_effects`).
    Clang { evaluation: bool },
}

/// The constant evaluator and the emitted `llvm.is.constant` need different
/// answers for a discarded comma. GNU extension: `__builtin_constant_p`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum QueryContext {
    Constant,
    Control,
    Runtime,
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Clang's `ConstantFoldsToSimpleInteger` for `condition`: its integer
    /// value, when it has an integer or enumerated type, evaluates without
    /// side effects and holds no label. `EvaluateAsInt` refuses any other
    /// type, so a null pointer condition does not fold.
    /// C99: §6.2.5 paragraph 17, p. 35; PDF p. 47.
    pub(in crate::translation_phases::semantic_analysis) fn folded_integer(
        &mut self,
        condition: &'tu Expression<'tu>,
    ) -> Option<Integer> {
        let ty = self.expression_info(condition).ty;
        _ = self.integer_type(ty)?;
        let Some(Value::Integer(value)) = self.evaluate_value(condition, 0) else {
            return None;
        };
        (!self.expression_contains_label(condition)).then_some(value)
    }

    /// The truth value code generation folds `condition` to: see
    /// [`Self::folded_integer`]. A bare floating condition does not fold,
    /// as `EvaluateAsInt` needs an integer.
    pub(in crate::translation_phases::semantic_analysis) fn folded_condition(
        &mut self,
        condition: &'tu Expression<'tu>,
    ) -> Option<bool> {
        self.folded_integer(condition).map(|value| !value.is_zero())
    }

    /// Clang's `Expr::EvaluateAsRValue`, which `EM_IgnoreSideEffects` lets
    /// pass what a constant result does not depend on: the left operand of a
    /// comma, and the left operand of `X && 0` and `X || 1`. Each such result
    /// holds only here, so none is memoized.
    /// C99: §6.5.13p3, p. 89; PDF p. 101; §6.5.14p3, p. 89; PDF p. 101;
    /// §6.5.17p2, p. 94; PDF p. 106.
    pub(in crate::translation_phases::semantic_analysis) fn evaluate_ignoring_side_effects(
        &mut self,
        expression: &'tu Expression<'tu>,
    ) -> Option<Value> {
        let outer = self.begin_memo();
        // A nested call (a `__builtin_constant_p` operand's) leaves the outer
        // evaluation's mode as it was.
        let previous = std::mem::replace(&mut self.functions.emission.ignore_side_effects, true);
        let value = self.evaluate_value(expression, 0);
        self.functions.emission.ignore_side_effects = previous;
        let emission = &mut self.functions.emission;
        emission.depth_cut = outer.0;
        emission.weak_read = outer.1;
        value
    }

    /// Clang's `Expr::EvaluateAsRValue` where C asks for a constant and the
    /// expression is none (`Sema::VerifyIntegerConstantExpression`, a
    /// folded array bound, a static initializer): side effects count, a
    /// `const` object is read through a `const` pointer to it, and floating
    /// arithmetic and comparisons are computed. Nothing found is memoized,
    /// since code generation folds less.
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(in crate::translation_phases::semantic_analysis) fn evaluate_constant_fold(
        &mut self,
        expression: &'tu Expression<'tu>,
    ) -> Option<Value> {
        let outer = self.begin_memo();
        let previous = std::mem::replace(&mut self.functions.emission.ignore_side_effects, false);
        let fold = std::mem::replace(&mut self.functions.emission.constant_fold, true);
        let undefined = std::mem::replace(&mut self.functions.emission.fold_undefined, false);
        let value = self.evaluate_value(expression, 0);
        self.functions.emission.constant_fold = fold;
        // A nested fold's note counts toward the fold holding it.
        self.functions.emission.fold_undefined |= undefined;
        self.functions.emission.ignore_side_effects = previous;
        let emission = &mut self.functions.emission;
        emission.depth_cut = outer.0;
        emission.weak_read = outer.1;
        value
    }

    /// Keeps what [`Self::evaluate_ignoring_side_effects`] finds for each
    /// expression until [`Self::forget_ignoring_side_effects`], for a walk
    /// that asks of every operand of an expression.
    pub(in crate::translation_phases::semantic_analysis) fn remember_ignoring_side_effects(
        &mut self,
    ) {
        self.functions.emission.memoize_ignoring = true;
    }

    /// Ends [`Self::remember_ignoring_side_effects`], dropping what it kept.
    pub(in crate::translation_phases::semantic_analysis) fn forget_ignoring_side_effects(
        &mut self,
    ) {
        let emission = &mut self.functions.emission;
        emission.memoize_ignoring = false;
        emission.folded_ignoring.clear();
    }

    /// Clang's `Expr::isEvaluatable`: whether `expression` evaluates to a
    /// constant of any type without side effects. A `void` expression has
    /// no value, so it is not evaluatable, nor is an address that is no
    /// constant result ([`Self::constant_result`]).
    pub(super) fn evaluatable(&mut self, expression: &'tu Expression<'tu>) -> bool {
        let ty = self.expression_info(expression).ty;
        !matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void))
            && self
                .evaluate_value(expression, 0)
                .is_some_and(|value| self.constant_result(value))
    }

    /// Whether `value` may be the whole result of a constant evaluation, as
    /// Clang's `CheckLValueConstantExpression` decides: an address must be
    /// of a function or of an object with static storage duration that is
    /// neither thread-local nor `dllimport`. Within a larger expression,
    /// such as a comparison with null, any address still evaluates.
    /// C99: §6.6 paragraph 9, p. 96; PDF p. 108.
    fn constant_result(&mut self, value: Value) -> bool {
        let Value::Address(base, _) = value else {
            return true;
        };
        let Some(&data) = self.bindings.get(base) else {
            return false;
        };
        match data.kind {
            | BindingKind::Function => true,
            | BindingKind::Object =>
                data.duration == Duration::Static
                    && self.dll_storage(base) != Some(DllStorage::Import),
            | _ => false,
        }
    }

    /// Whether `expression` evaluates to a number, which code generation
    /// emits as a constant rather than an instruction.
    pub(super) fn evaluates_to_number(&mut self, expression: &'tu Expression<'tu>) -> bool {
        matches!(
            self.evaluate_value(expression, 0),
            Some(Value::Integer(_) | Value::Floating(_) | Value::Decimal(_))
        )
    }

    /// Clang's constant-context query value: the semantic integer that
    /// integer constant expressions, case labels, static assertions and
    /// static initializer data read. An unknown query is zero, even when
    /// `EvaluateAsInt` cannot fold it as a control condition.
    /// GNU extension: GCC manual, "Other Builtins", `__builtin_constant_p`.
    pub(in crate::translation_phases::semantic_analysis) fn constant_query_integer(
        &mut self,
        operand: &'tu Expression<'tu>,
    ) -> Integer {
        Integer::int(i128::from(self.constant_query_value(
            operand,
            0,
            QueryContext::Constant,
        )))
    }

    /// Whether function code emits one for a query whose constant-context
    /// value is zero: Clang's evaluator outside a constant context reads an
    /// array compound literal, and `llvm.is.constant` sees the arithmetic
    /// result of a comma whose left operand it cannot evaluate. Control
    /// folding accepts the array read; only lowering accepts the comma. GNU
    /// extension: `__builtin_constant_p`.
    pub(in crate::translation_phases::semantic_analysis) fn constant_query_differs_at_runtime(
        &mut self,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        !self.constant_query_value(operand, 0, QueryContext::Constant)
            && self.constant_query_value(operand, 0, QueryContext::Runtime)
    }

    /// Whether Clang emits the query operand, after its ordinary constant
    /// fold fails: only a real arithmetic operand without side effects feeds
    /// `llvm.is.constant`. GNU extension: Clang `CGBuiltin` `ConstantP`.
    pub(in crate::translation_phases::semantic_analysis) fn constant_query_operand_emitted(
        &mut self,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        self.real(self.expression_info(operand).ty)
            && !self.query_has_side_effects(operand)
            && !self.constant_query_value(operand, 0, QueryContext::Control)
    }

    /// Whether an optimizing compilation answers the query late: GCC folds
    /// `__builtin_constant_p` after inlining and constant propagation when
    /// it optimizes, and Clang emits `llvm.is.constant` on the operand's
    /// value, which LLVM folds as late. Both do so only for an operand
    /// without side effects whose type is a real arithmetic one; bcc
    /// narrows that to an operand whose value is straight-line arithmetic
    /// over constants, parameters and the unit's own objects
    /// ([`Self::speculatable_query_operand`]), because lowering computes
    /// the operand for the query where the source evaluates nothing, and a
    /// call, a loop or a read through a pointer would then run. Every other
    /// operand keeps the front end's answer, where GCC and Clang may answer
    /// one (a `pure` call of constants they inline, a `?:` of constants):
    /// zero is always a valid answer. GCC
    /// documents that a pointer passed through an inlined function is never
    /// a constant, and Clang answers zero for one at once. The query must
    /// be function code whose value is zero so far, and not one that GCC's
    /// own rules answer zero for even when optimizing (a compound literal
    /// read, an overflowed floating conversion). A comma, which GCC's
    /// front end keeps and so answers zero for unoptimized, is answered
    /// late like any other operand: `gcc -O2` answers one for `(x, 5)`.
    /// Zero stays the answer in a constant expression and without the
    /// optimizer.
    /// GNU extension: GCC manual, "Other Builtins", `__builtin_constant_p`;
    /// Clang `CGBuiltin` `BI__builtin_constant_p`.
    pub(in crate::translation_phases::semantic_analysis) fn constant_query_answered_late(
        &mut self,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        if self.initializing_static()
            || !self.constant_query_operand_emitted(operand)
            || self.constant_query_value(operand, 0, QueryContext::Runtime)
            // The operand is computed for the query, which the source
            // never evaluates: only one whose computation nothing can
            // observe (`late_query.rs`).
            || !self.speculatable_query_operand(operand)
        {
            return false;
        }
        let configuration = self.context.configuration;
        let overflowed = configuration.float_conversion_rules()
            == crate::configuration::RuleSet::Gcc
            && self.expression_info(operand).folding.overflowed();
        let literal =
            !configuration.folds_compound_literals() && self.reads_compound_literal(operand);
        !overflowed && !literal
    }

    /// The value of `expression` as Clang's evaluator computes it, if it
    /// does; memoized, since conditions nest (see [`Memo`]).
    pub(in crate::translation_phases::semantic_analysis) fn evaluate_value(
        &mut self,
        expression: &'tu Expression<'tu>,
        depth: u32,
    ) -> Option<Value> {
        if self.functions.emission.constant_fold || self.functions.emission.sizes_in_code {
            return self.compute_value(expression, depth);
        }
        if self.functions.emission.ignore_side_effects {
            if !self.functions.emission.memoize_ignoring {
                return self.compute_value(expression, depth);
            }
            let key = std::ptr::from_ref(expression).addr();
            if let Some(&memo) = self.functions.emission.folded_ignoring.get(&key)
                && self.memo_holds(&memo, depth)
            {
                return memo.value;
            }
            let outer = self.begin_memo();
            let value = self.compute_value(expression, depth);
            let memo = self.end_memo(outer, value, depth);
            _ = self.functions.emission.folded_ignoring.insert(key, memo);
            return value;
        }
        let key = std::ptr::from_ref(expression).addr();
        if let Some(&memo) = self.functions.emission.folded.get(&key)
            && self.memo_holds(&memo, depth)
        {
            return memo.value;
        }
        let outer = self.begin_memo();
        let value = self.compute_value(expression, depth);
        let memo = self.end_memo(outer, value, depth);
        _ = self.functions.emission.folded.insert(key, memo);
        value
    }

    /// Whether `memo` holds for a query at `depth` here, which then depends
    /// on what it did.
    fn memo_holds<T>(&mut self, memo: &Memo<T>, depth: u32) -> bool {
        let emission = &mut self.functions.emission;
        let holds = memo.cut.is_none_or(|cut| depth >= cut)
            && memo
                .horizon
                .is_none_or(|horizon| horizon == emission.weak_horizon);
        if holds {
            emission.depth_cut |= memo.cut.is_some();
            emission.weak_read |= memo.horizon.is_some();
        }
        holds
    }

    /// Begins a computation to memoize: what the enclosing one depended on.
    fn begin_memo(&mut self) -> (bool, bool) {
        let emission = &mut self.functions.emission;
        (
            std::mem::take(&mut emission.depth_cut),
            std::mem::take(&mut emission.weak_read),
        )
    }

    /// Ends a computation of `value` at `depth` begun by
    /// [`Self::begin_memo`], whose state was `outer`: its memo, which the
    /// enclosing computation also depends on.
    fn end_memo<T>(&mut self, outer: (bool, bool), value: T, depth: u32) -> Memo<T> {
        let emission = &mut self.functions.emission;
        let memo = Memo {
            value,
            cut: emission.depth_cut.then_some(depth),
            horizon: emission.weak_read.then_some(emission.weak_horizon),
        };
        emission.depth_cut |= outer.0;
        emission.weak_read |= outer.1;
        memo
    }

    fn compute_value(&mut self, expression: &'tu Expression<'tu>, depth: u32) -> Option<Value> {
        let info = self.expression_info(expression);
        // Clang's evaluator notes an operation C leaves undefined and goes
        // on (`HandleOverflow`); an array bound then refuses the fold.
        // C99: §6.5 paragraph 5, p. 67; PDF p. 79.
        if self.functions.emission.constant_fold && info.folding.exceptional() {
            self.functions.emission.fold_undefined = true;
        }
        // An unknown constant query emits zero, but Clang's evaluator may
        // leave the control condition unfolded. Recompute around queries.
        if info.constant == ConstantClass::Arithmetic
            && !info.unfolded_binary128
            && !self.refolds(expression)
        {
            if let Some(integer) = info.integer {
                return Some(Value::Integer(integer));
            }
            if let Some(floating) = info.floating() {
                return Some(Value::Floating(floating));
            }
            if let Some(decimal) = info.decimal() {
                return Some(Value::Decimal(decimal));
            }
        }
        if depth > DEPTH {
            self.functions.emission.depth_cut = true;
            return None;
        }
        let depth = depth + 1;
        let value = match expression.kind {
            // The size of a variable length array whose bounds Clang's code
            // has as constants ([`Self::code_sized_query`]).
            | ExpressionType::SizeofExpr(_) | ExpressionType::SizeofType(_)
                if self.functions.emission.sizes_in_code && info.integer.is_none() =>
            {
                let ty = self
                    .size_query_sites
                    .get(&std::ptr::from_ref(expression).addr())?
                    .site
                    .ty;
                let size = self.code_type_size(ty)?;
                let (bits, signed) = self.integer_type(info.ty)?;
                Some(Value::Integer(self.wide.convert(
                    Integer::int(i128::from(size)),
                    bits,
                    signed,
                )))
            },
            // C23 `nullptr` is a null pointer value, as `(void *)0`.
            // C23 (N3220): §6.4.4.6 paragraph 3, p. 66; PDF p. 79.
            | ExpressionType::Nullptr => info.integer.map(Value::Integer),
            | ExpressionType::Parenthesized { expression } =>
                self.evaluate_value(expression, depth),
            | ExpressionType::Binary {
                operator: BinaryOperator::Comma,
                left_expression,
                right_expression,
            } => {
                let left = self.evaluate_value(left_expression, depth);
                if left.is_none() && !self.functions.emission.ignore_side_effects {
                    return None;
                }
                self.evaluate_value(right_expression, depth)
            },
            | ExpressionType::Binary {
                operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
                left_expression,
                right_expression,
            } => {
                let deciding = operator == BinaryOperator::LogicalOr;
                let Some(left) = self.truth_value(left_expression, depth) else {
                    if !self.functions.emission.ignore_side_effects {
                        return None;
                    }
                    let right = self.truth_value(right_expression, depth)?;
                    return (right == deciding)
                        .then(|| Value::Integer(Integer::int(i128::from(right))));
                };
                if left == deciding {
                    Some(Value::Integer(Integer::int(i128::from(left))))
                } else {
                    let right = self.truth_value(right_expression, depth)?;
                    Some(Value::Integer(Integer::int(i128::from(right))))
                }
            },
            | ExpressionType::Binary {
                operator: BinaryOperator::Subscript,
                left_expression,
                right_expression,
            } => self.object_value(expression, depth).or_else(|| {
                if self.volatile_lvalue(expression) {
                    return None;
                }
                let left = self.evaluate_value(left_expression, depth)?;
                let right = self.evaluate_value(right_expression, depth)?;
                match (left, right) {
                    | (Value::String(literal, offset), Value::Integer(index))
                    | (Value::Integer(index), Value::String(literal, offset)) =>
                        self.string_element(literal, offset.checked_add(index.to_i128()?)?),
                    | _ => None,
                }
            }),
            | ExpressionType::Binary {
                operator,
                left_expression,
                right_expression,
            } => {
                let mut left = self.evaluate_value(left_expression, depth)?;
                let mut right = self.evaluate_value(right_expression, depth)?;
                // A constant context's fold converts an integer operand of
                // a floating one, as the usual arithmetic conversions do.
                // C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57.
                if self.functions.emission.constant_fold {
                    match (left, right) {
                        | (Value::Floating(_), Value::Integer(_)) =>
                            right = self.cast_to(right, self.expression_info(left_expression).ty)?,
                        | (Value::Integer(_), Value::Floating(_)) =>
                            left = self.cast_to(left, self.expression_info(right_expression).ty)?,
                        | _ => {},
                    }
                }
                // `EvaluateAsRValue` computes floating arithmetic whose
                // operand is no constant expression, as a comma's value.
                // C99: §6.5.5-§6.5.6, pp. 82-84; PDF pp. 94-96.
                if (self.functions.emission.ignore_side_effects
                    || self.functions.emission.constant_fold)
                    && (matches!(left, Value::Floating(_)) || matches!(right, Value::Floating(_)))
                    && matches!(
                        operator,
                        BinaryOperator::Addition
                            | BinaryOperator::Subtraction
                            | BinaryOperator::Multiplication
                            | BinaryOperator::Division
                    )
                    && let ty = self.expression_info(expression).ty
                    && let TypeKind::Scalar(scalar) = self.types.nodes[ty.index]
                    && self.floating_precision(scalar).is_some()
                {
                    // An integer operand converts to the real type first.
                    let (Some(Value::Floating(l)), Some(Value::Floating(r))) =
                        (self.cast_to(left, ty), self.cast_to(right, ty))
                    else {
                        return None;
                    };
                    let types = [
                        self.expression_info(left_expression).ty,
                        self.expression_info(right_expression).ty,
                    ];
                    let value = self.floating_operation(operator, [l, r], types, ty)?;
                    return self.cast_value(Value::Floating(value), expression);
                }
                // A constant context's fold orders two addresses within one
                // object (`p < &a[3]`).
                // C99: §6.5.8 paragraph 5, p. 86; PDF p. 98.
                if self.functions.emission.constant_fold
                    && let (Value::Address(base, at), Value::Address(other, from)) = (left, right)
                    && base == other
                    && let Some(truth) = match operator {
                        | BinaryOperator::LessThan => Some(at < from),
                        | BinaryOperator::LessThanOrEqual => Some(at <= from),
                        | BinaryOperator::GreaterThan => Some(at > from),
                        | BinaryOperator::GreaterThanOrEqual => Some(at >= from),
                        | _ => None,
                    }
                {
                    return Some(Value::Integer(Integer::int(i128::from(truth))));
                }
                // A constant context's fold counts the elements between two
                // addresses within one object (`p - a`, `p` reading `&a[3]`).
                // C99: §6.5.6 paragraph 9, pp. 83-84; PDF pp. 95-96.
                if self.functions.emission.constant_fold
                    && operator == BinaryOperator::Subtraction
                    && let (Value::Address(base, at), Value::Address(other, from)) = (left, right)
                    && base == other
                {
                    let size = i128::from(self.element_size(left_expression)?);
                    let bytes = at.checked_sub(from)?;
                    if size == 0 || bytes % size != 0 {
                        return None;
                    }
                    return self.cast_value(Value::Integer(Integer::int(bytes / size)), expression);
                }
                // An address's offset counts bytes, and a step elements of
                // the pointer operand's type.
                if let (Value::Address(..), Value::Integer(step)) = (left, right)
                    && matches!(
                        operator,
                        BinaryOperator::Addition | BinaryOperator::Subtraction
                    )
                {
                    let size = self.element_size(left_expression)?;
                    right = Value::Integer(Integer::int(
                        step.to_i128()?.checked_mul(i128::from(size))?,
                    ));
                }
                self.binary_value(operator, left, right)
            },
            | ExpressionType::Conditional(conditional)
            | ExpressionType::OmittedConditional(conditional) => {
                let taken = if self.truth_value(conditional.condition_expression, depth)? {
                    conditional.then_expression
                } else {
                    conditional.else_expression
                };
                let value = self.evaluate_value(taken, depth)?;
                self.cast_value(value, expression)
            },
            | ExpressionType::Unary {
                operator,
                operand_expression,
            } => match operator {
                | UnaryOperator::LogicalNot => {
                    let truth = self.truth_value(operand_expression, depth)?;
                    Some(Value::Integer(Integer::int(i128::from(!truth))))
                },
                | UnaryOperator::AddressOf => self.address_of_value(operand_expression),
                | UnaryOperator::Indirection =>
                    self.object_value(expression, depth).or_else(|| {
                        if self.volatile_lvalue(expression) {
                            return None;
                        }
                        if let Some(target) = self.const_pointer_target(operand_expression) {
                            let value = self.evaluate_value(target, depth)?;
                            return self.cast_value(value, expression);
                        }
                        match self.evaluate_value(operand_expression, depth)? {
                            | Value::String(literal, offset) =>
                                self.string_element(literal, offset),
                            | _ => None,
                        }
                    }),
                | UnaryOperator::Extension => self.evaluate_value(operand_expression, depth),
                | UnaryOperator::Plus | UnaryOperator::Minus | UnaryOperator::BitwiseNot =>
                    match self.evaluate_value(operand_expression, depth)? {
                        | Value::Integer(value) => self
                            .wide
                            .unary(value, operator)
                            .or_else(|| {
                                // A signed minimum's negation wraps to itself
                                // in a constant fold, noted as undefined.
                                // C99: §6.5 paragraph 5, p. 67; PDF p. 79.
                                if !self.functions.emission.constant_fold
                                    || operator != UnaryOperator::Minus
                                {
                                    return None;
                                }
                                self.functions.emission.fold_undefined = true;
                                Some(value)
                            })
                            .map(|value| self.converted_value(Value::Integer(value), expression)),
                        // `EvaluateAsRValue` also negates floating arithmetic
                        // whose operand is no constant expression, as for the
                        // binary operators below.
                        // C99: §6.5.3.3 paragraphs 2-3, p. 79; PDF p. 91.
                        | Value::Floating(value)
                            if self.functions.emission.ignore_side_effects
                                && operator != UnaryOperator::BitwiseNot =>
                        {
                            let value = if operator == UnaryOperator::Minus {
                                Self::floating_negate(value)
                            } else {
                                value
                            };
                            self.cast_value(Value::Floating(value), expression)
                        },
                        | _ => None,
                    },
                | _ => None,
            },
            | ExpressionType::Cast {
                operand_expression, ..
            } => match self.evaluate_value(operand_expression, depth) {
                // An address converted to an integer is no integer Clang's
                // fold computes with (`(long)&g != 0`).
                // C99: §6.3.2.3 paragraph 6, p. 47; PDF p. 59.
                | Some(Value::Address(..) | Value::String(..) | Value::CastString(..))
                    if self.functions.emission.constant_fold
                        && self.integer_type(info.ty).is_some() =>
                    None,
                | Some(value) => self.cast_value(value, expression),
                // A binary128 operand converted to `_Bool` needs only its
                // truth (C99 §6.3.1.2p1, p. 43; PDF p. 55).
                | None if self.is_bool_type(info.ty) => self
                    .binary128_truth_value(operand_expression)
                    .map(|truth| Value::Integer(Integer::int(i128::from(truth)))),
                | None => None,
            },
            | ExpressionType::Identifier(_) => self.identifier_value(expression, depth),
            | ExpressionType::DirectMember { .. } | ExpressionType::CompoundLiteral { .. } =>
                self.object_value(expression, depth),
            | ExpressionType::StringLiteral(literal) => Some(Value::String(literal, 0)),
            | ExpressionType::StatementExpression(block) => {
                let StatementType::Compound { items } = block.kind else {
                    return None;
                };
                let (last, rest) = self.statement_expression_value_item(items.as_slice())?;
                for item in rest {
                    if self.functions.emission.ignore_side_effects {
                        if !self.item_evaluates_ignoring_side_effects(*item, depth) {
                            return None;
                        }
                        continue;
                    }
                    match *item {
                        | BlockItem::Statement(statement) => match statement.kind {
                            | StatementType::Null => {},
                            | StatementType::Expression(ExpressionSlot::Parsed(expression)) =>
                                _ = self.evaluate_value(expression, depth)?,
                            | _ => return None,
                        },
                        | _ => return None,
                    }
                }
                match *last {
                    | BlockItem::Statement(statement) => match statement.kind {
                        | StatementType::Expression(ExpressionSlot::Parsed(value)) =>
                            self.evaluate_value(value, depth),
                        | _ => None,
                    },
                    | _ => None,
                }
            },
            // The warnings' evaluation answers `__builtin_constant_p` as
            // Clang's evaluator does outside a constant context.
            | ExpressionType::Call { .. }
                if self.functions.emission.ignore_side_effects
                    && self.context.configuration.compiler_identity().rules()
                        == crate::configuration::RuleSet::Clang
                    && self.constant_query_call(expression) =>
                self.clang_query_answer(expression)
                    .map(|answer| Value::Integer(Integer::int(i128::from(answer)))),
            // The warnings' evaluation sizes the object an address designates,
            // as Clang's does. GNU extension: GCC manual, "Object Size
            // Checking".
            | ExpressionType::Call {
                function_expression,
                arguments,
            } if (self.functions.emission.ignore_side_effects
                || self.functions.emission.constant_fold)
                && self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Clang
                && matches!(
                    self.builtin_callee(function_expression),
                    Some(BuiltinId::ObjectSize | BuiltinId::DynamicObjectSize)
                ) =>
                self.object_size_value(expression, arguments.as_slice())
                    .map(Value::Integer),
            | ExpressionType::Call {
                function_expression,
                arguments,
            } => self
                .builtin_value(function_expression, arguments.as_slice(), depth)
                .or_else(|| {
                    // A builtin typing folded on constant operands (`strcmp`
                    // of literals) Clang's fold evaluates too.
                    self.functions
                        .emission
                        .constant_fold
                        .then_some(info.integer)
                        .flatten()
                        .map(Value::Integer)
                }),
            | ExpressionType::Generic(_) | ExpressionType::Builtin(_) => info
                .selected_expression
                .filter(|selected| !std::ptr::eq(*selected, expression))
                .and_then(|selected| self.evaluate_value(selected, depth)),
            | _ => None,
        };
        value.map(|value| match value {
            | Value::Integer(integer) => self.converted_value(Value::Integer(integer), expression),
            | other => other,
        })
    }

    /// The truth of `expression` as a condition: its value's, or, for a
    /// binary128 constant the evaluator does not compute with, whether the
    /// value semantic analysis folded is not zero (a NaN included).
    /// C99: §6.8.4.1 paragraph 2, p. 133; PDF p. 145.
    fn truth_value(&mut self, expression: &'tu Expression<'tu>, depth: u32) -> Option<bool> {
        match self.evaluate_value(expression, depth) {
            | Some(value) => value.truth(),
            | None => self.binary128_truth_value(expression),
        }
    }

    /// Whether the binary128 constant `expression` is not zero, from the
    /// value semantic analysis folded.
    fn binary128_truth_value(&self, expression: &'tu Expression<'tu>) -> Option<bool> {
        let value = self
            .expression_info(unparenthesized(expression))
            .binary128()?;
        Some(!value.real.is_zero() || !value.imag.is_zero())
    }

    /// The object a `const` pointer object `pointer` points to, read through
    /// `*pointer` as Clang's evaluator reads it: a pointer that is neither
    /// `volatile` nor weak, initialized with `&object`. Under GCC's rules
    /// the folder reads no pointer's initializer.
    /// C99: §6.5.3.2 paragraph 4, p. 79; PDF p. 91.
    fn const_pointer_target(
        &mut self,
        pointer: &'tu Expression<'tu>,
    ) -> Option<&'tu Expression<'tu>> {
        // Only the warnings' evaluation and a constant context's fold:
        // code generation keeps its own folds.
        if !self.functions.emission.ignore_side_effects && !self.functions.emission.constant_fold {
            return None;
        }
        self.const_pointer_initializer(pointer)
    }

    /// The object `&object` initializes the `const` pointer object
    /// `pointer` with, under Clang's rules: see
    /// [`Self::const_pointer_target`], whatever the evaluation.
    pub(in crate::translation_phases::semantic_analysis) fn const_pointer_initializer(
        &mut self,
        pointer: &'tu Expression<'tu>,
    ) -> Option<&'tu Expression<'tu>> {
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Clang
        {
            return None;
        }
        let pointer = unparenthesized(pointer);
        let ExpressionType::Identifier(_) = pointer.kind else {
            return None;
        };
        let binding = self.expression_info(pointer).binding?;
        let data = self.bindings[binding];
        if data.kind != BindingKind::Object
            || !matches!(self.types.nodes[data.ty.index], TypeKind::Pointer(_))
            || !data.ty.qualifiers.contains(TypeQualifiers::CONST)
            || data.ty.qualifiers.contains(TypeQualifiers::VOLATILE)
            || self.value_may_be_weak(binding)
        {
            return None;
        }
        let initializer = *self
            .functions
            .emission
            .constant_initializers
            .get(&binding)?;
        // A pointer whose initializer is no address constant (the address
        // of an automatic object) designates nothing Clang's evaluator
        // reads outside that object's function, whatever the pointer's own
        // storage, as measured on Clang 23; a static one's initializer is
        // refused besides (C99 §6.7.8p4, p. 125; PDF p. 137).
        if self.expression_info(initializer).constant != ConstantClass::Address {
            return None;
        }
        match unparenthesized(initializer).kind {
            | ExpressionType::Unary {
                operator: UnaryOperator::AddressOf,
                operand_expression,
            } => Some(operand_expression),
            | _ => None,
        }
    }

    /// Clang's `EvaluateStmt`, under `EM_IgnoreSideEffects`, for a statement
    /// expression's item before its last: an expression statement always
    /// passes, a declaration's initializer must evaluate, and a selection
    /// needs its condition and then what it selects.
    fn item_evaluates_ignoring_side_effects(&mut self, item: BlockItem<'tu>, depth: u32) -> bool {
        let statement = match item {
            | BlockItem::Statement(statement) => statement,
            | BlockItem::Declaration(declaration) =>
                return self.declaration_evaluates_ignoring_side_effects(declaration, depth),
            | BlockItem::FunctionDefinition(_) => return false,
        };
        match statement.kind {
            | StatementType::Null | StatementType::Expression(_) => true,
            | StatementType::Declaration(declaration) =>
                self.declaration_evaluates_ignoring_side_effects(declaration, depth),
            | StatementType::Compound { items } => items
                .iter()
                .all(|&item| self.item_evaluates_ignoring_side_effects(item, depth)),
            | StatementType::If {
                condition_expression: ExpressionSlot::Parsed(condition),
                then_statement,
                else_statement,
            } => match self.evaluate_value(condition, depth).and_then(Value::truth) {
                | Some(true) => self.item_evaluates_ignoring_side_effects(
                    BlockItem::Statement(then_statement),
                    depth,
                ),
                | Some(false) => else_statement.is_none_or(|statement| {
                    self.item_evaluates_ignoring_side_effects(
                        BlockItem::Statement(statement),
                        depth,
                    )
                }),
                | None => false,
            },
            | _ => false,
        }
    }

    fn declaration_evaluates_ignoring_side_effects(
        &mut self,
        declaration: &'tu Declaration<'tu>,
        depth: u32,
    ) -> bool {
        declaration.init_declarators.iter().all(|init| {
            init.initializer.is_none_or(|initializer| {
                matches!(
                    initializer.kind,
                    InitializerType::AssignmentExpression(expression)
                        if self.evaluate_value(expression, depth).is_some()
                )
            })
        })
    }

    /// The integer value `value` takes in `expression`'s type.
    fn converted_value(&self, value: Value, expression: &'tu Expression<'tu>) -> Value {
        let Value::Integer(integer) = value else {
            return value;
        };
        let ty = self.expression_info(expression).ty;
        if self.truth_type(ty) {
            return Value::Integer(Integer::int(i128::from(!integer.is_zero())).cast(8, false));
        }
        self.integer_type(ty).map_or(value, |(bits, signed)| {
            Value::Integer(self.wide.convert(integer, bits, signed))
        })
    }

    /// A binary operator applied to evaluated operands: integer arithmetic
    /// and comparison, and the comparison of addresses within one object
    /// or with null.
    fn binary_value(
        &mut self,
        operator: BinaryOperator,
        left: Value,
        right: Value,
    ) -> Option<Value> {
        use BinaryOperator as B;
        match (left, right) {
            // Within the literal and one past its end, as Clang's evaluator
            // requires of pointer arithmetic.
            | (Value::String(literal, offset), Value::Integer(step))
            | (Value::Integer(step), Value::String(literal, offset))
                if operator == B::Addition
                    || (operator == B::Subtraction && matches!(left, Value::String(..))) =>
            {
                let step = step.to_i128()?;
                let offset = if operator == B::Addition {
                    offset.checked_add(step)?
                } else {
                    offset.checked_sub(step)?
                };
                let length = i128::from(self.string_length(literal));
                (0..=length + 1)
                    .contains(&offset)
                    .then_some(Value::String(literal, offset))
            },
            | (Value::String(..), Value::Integer(zero))
            | (Value::Integer(zero), Value::String(..))
                if zero.is_zero() && matches!(operator, B::Equal | B::NotEqual) =>
                Some(Value::Integer(Integer::int(i128::from(
                    operator == B::NotEqual,
                )))),
            // A literal and an object are distinct, unless Clang's evaluator
            // cannot tell; two literals may share storage, so Clang does
            // not fold their comparison.
            | (
                Value::String(literal, at) | Value::CastString(literal, at),
                Value::Address(base, offset),
            )
            | (
                Value::Address(base, offset),
                Value::String(literal, at) | Value::CastString(literal, at),
            ) if matches!(operator, B::Equal | B::NotEqual) => self
                .distinct_from_string(literal, at, base, offset)
                .then(|| Value::Integer(Integer::int(i128::from(operator == B::NotEqual)))),
            | (Value::CastString(..), Value::Integer(zero))
            | (Value::Integer(zero), Value::CastString(..))
                if zero.is_zero() && matches!(operator, B::Equal | B::NotEqual) =>
                Some(Value::Integer(Integer::int(i128::from(
                    operator == B::NotEqual,
                )))),
            | (Value::Integer(left), Value::Integer(right)) => self
                .wide
                .binary(left, operator, right)
                .or_else(|| {
                    // `EvaluateAsRValue` folds a signed left shift that
                    // overflows or shifts a negative value, with a note
                    // C (before C2y) does not make an error.
                    // C99: §6.5.7p4, p. 85; PDF p. 97.
                    (self.functions.emission.ignore_side_effects && operator == B::LeftShift)
                        .then(|| left.wrapping_shift(operator, right))
                        .flatten()
                        .map(|(value, _)| value)
                })
                .or_else(|| {
                    // A constant fold goes past an undefined operation with
                    // Clang's value, noting it.
                    if !self.functions.emission.constant_fold {
                        return None;
                    }
                    let value = self.clang_undefined_binary(operator, left, right)?;
                    self.functions.emission.fold_undefined = true;
                    Some(value)
                })
                .map(Value::Integer),
            // A constant context's fold compares floating values.
            // C99: §6.5.8 paragraph 6, p. 86; PDF p. 98; §6.5.9 paragraph
            // 3, p. 86; PDF p. 98.
            | (Value::Floating(left), Value::Floating(right))
                if self.functions.emission.constant_fold
                    && matches!(
                        operator,
                        B::Equal
                            | B::NotEqual
                            | B::LessThan
                            | B::LessThanOrEqual
                            | B::GreaterThan
                            | B::GreaterThanOrEqual
                    ) =>
                Self::floating_comparison(operator, left, right).map(Value::Integer),
            | (Value::Address(a, x), Value::Address(b, y))
                if a == b && matches!(operator, B::Equal | B::NotEqual) =>
                Some(Value::Integer(Integer::int(i128::from(
                    (x == y) == (operator == B::Equal),
                )))),
            | (Value::Address(..), Value::Integer(zero))
            | (Value::Integer(zero), Value::Address(..))
                if zero.is_zero() && matches!(operator, B::Equal | B::NotEqual) =>
                Some(Value::Integer(Integer::int(i128::from(
                    operator == B::NotEqual,
                )))),
            | (Value::Address(base, offset), Value::Integer(step))
                if matches!(operator, B::Addition | B::Subtraction) =>
            {
                let step = step.to_i128()?;
                let offset = if operator == B::Addition {
                    offset.checked_add(step)?
                } else {
                    offset.checked_sub(step)?
                };
                Some(Value::Address(base, offset))
            },
            | _ => None,
        }
    }

    /// Whether Clang's evaluator decides that element `at` of string
    /// literal `literal` and byte `offset` of entity `base` are distinct
    /// addresses (`EvaluateComparisonBinaryOperator`). It cannot when one
    /// is the start of its object and the other may be one past the end of
    /// its own: a literal past its terminator, or an object of incomplete
    /// type or at its size. Nor when the object is an array of unknown or
    /// zero size (`isZeroSized`), whose type is that of its first
    /// declaration.
    /// C99: §6.5.9 paragraph 6, p. 87; PDF p. 99.
    fn distinct_from_string(
        &mut self,
        literal: StringTokenType,
        at: i128,
        base: usize,
        offset: i128,
    ) -> bool {
        let length = i128::from(self.string_length(literal));
        if offset == 0 && at == length + 1 {
            return false;
        }
        let data = self.bindings[base];
        if data.kind == BindingKind::Function {
            return true;
        }
        let ty = self.types.non_atomic(data.ty);
        let complete = self.types.complete_object(ty);
        let size = self.types.layout(ty).map(|layout| i128::from(layout.size));
        if matches!(self.types.nodes[ty.index], TypeKind::Array(..))
            && (!complete || size == Some(0))
        {
            return false;
        }
        !(at == 0 && (!complete || size.is_none_or(|size| size == offset)))
    }

    /// A cast of an evaluated operand to `expression`'s type: integers,
    /// truth values and real floating values convert to integers, a null or
    /// object address stays an address. Floating conversions use the same
    /// target rounding as semantic constant evaluation.
    fn cast_value(&self, value: Value, expression: &'tu Expression<'tu>) -> Option<Value> {
        self.cast_to(value, self.expression_info(expression).ty)
    }

    /// Whether the floating `value` becomes an integer zero when it is
    /// converted to `ty`.
    /// C99: §6.3.1.4p1, p. 43; PDF p. 55; §6.3.1.2p1, p. 43; PDF p. 55.
    pub(in crate::translation_phases::semantic_analysis) fn floating_converts_to_zero(
        &self,
        value: Floating,
        ty: TypeId,
    ) -> bool {
        matches!(
            self.cast_to(Value::Floating(value), ty),
            Some(Value::Integer(integer)) if integer.is_zero()
        )
    }

    /// [`Self::cast_value`] to type `ty`, as a conversion by assignment.
    fn cast_to(&self, value: Value, ty: TypeId) -> Option<Value> {
        let ty = self.types.non_atomic(ty);
        if self.types.hardbool(ty).is_some() {
            return value
                .truth()
                .map(|truth| Value::Integer(Integer::int(i128::from(truth)).cast(8, false)));
        }
        match self.types.nodes[ty.index] {
            | TypeKind::Scalar(Scalar::Void) => Some(Value::Other),
            | TypeKind::Scalar(Scalar::Bool) => value
                .truth()
                .map(|truth| Value::Integer(Integer::int(i128::from(truth)).cast(8, false))),
            | TypeKind::Pointer(_) => match value {
                | Value::Integer(zero) if zero.is_zero() => Some(Value::Integer(zero)),
                // An integer's address, which is no result of a constant
                // expression but has a truth and compares.
                | Value::Integer(_) if self.functions.emission.ignore_side_effects => Some(value),
                | Value::Address(..) | Value::CastString(..) => Some(value),
                // A conversion to a pointer to another type invalidates the
                // evaluator's designator: the literal is no longer read
                // through.
                | Value::String(literal, offset) => Some(if self.string_pointer(literal, ty) {
                    Value::String(literal, offset)
                } else {
                    Value::CastString(literal, offset)
                }),
                | _ => None,
            },
            | TypeKind::Scalar(s) if s.floating() => match value {
                | Value::Floating(floating) =>
                    self.round_floating(floating, ty).map(Value::Floating),
                // An integer rounds once from its exact value.
                | Value::Integer(integer) =>
                    self.integer_floating(integer, ty).map(Value::Floating),
                | Value::Other => Some(Value::Other),
                // Semantic analysis folds a decimal value's conversions.
                | Value::Address(..)
                | Value::String(..)
                | Value::CastString(..)
                | Value::Decimal(_) => None,
            },
            | _ => {
                let (bits, signed) = self.integer_type(ty)?;
                match value {
                    | Value::Integer(integer) =>
                        Some(Value::Integer(self.wide.convert(integer, bits, signed))),
                    | Value::Floating(floating) =>
                        floating_integer(&self.wide, floating, bits, signed).map(Value::Integer),
                    | _ => None,
                }
            },
        }
    }

    /// The value of a named object Clang's evaluator may read: a `const`,
    /// non-volatile scalar object that is not weak, whose initializer
    /// evaluates to a constant (see [`Self::initializer_value`]), converted
    /// to the object's type. A function or array names its address.
    /// C99: §6.7.8 paragraph 11, p. 126; PDF p. 138.
    fn identifier_value(&mut self, expression: &'tu Expression<'tu>, depth: u32) -> Option<Value> {
        let binding = self.expression_info(expression).binding?;
        let data = self.bindings[binding];
        match data.kind {
            | BindingKind::Function => self.address_of_value(expression),
            | BindingKind::Object | BindingKind::Parameter => {
                if matches!(self.types.nodes[data.ty.index], TypeKind::Array(..)) {
                    return self.address_of_value(expression);
                }
                if !data.ty.qualifiers.contains(TypeQualifiers::CONST)
                    || data.ty.qualifiers.contains(TypeQualifiers::VOLATILE)
                    || self.value_may_be_weak(binding)
                {
                    return None;
                }
                // A constant context's fold reads no automatic bit-precise
                // object, whose conversion warnings bcc does not give
                // (`main` reads none either).
                if self.functions.emission.constant_fold
                    && data.duration == Duration::Automatic
                    && matches!(self.types.nodes[data.ty.index], TypeKind::BitInt { .. })
                {
                    return None;
                }
                let initializer = self
                    .functions
                    .emission
                    .constant_initializers
                    .get(&binding)
                    .copied()?;
                let value = self.initializer_value(initializer, depth)?;
                self.cast_value(value, expression)
            },
            | _ => None,
        }
    }

    /// The value of `initializer`, the initializer of an object Clang's
    /// evaluator reads (`VarDecl::evaluateValue`), when it is a constant
    /// result there ([`Self::constant_result`]).
    /// C99: §6.6 paragraph 9, p. 96; PDF p. 108.
    fn initializer_value(
        &mut self,
        initializer: &'tu Expression<'tu>,
        depth: u32,
    ) -> Option<Value> {
        let value = self.evaluate_value(initializer, depth + 1)?;
        self.constant_result(value).then_some(value)
    }

    /// The size of the elements that pointer or array `expression` steps
    /// over in pointer arithmetic, if known.
    /// C99: §6.5.6 paragraph 8, p. 83; PDF p. 95.
    fn element_size(&self, expression: &'tu Expression<'tu>) -> Option<u64> {
        let ty = self.types.non_atomic(self.expression_info(expression).ty);
        match self.types.nodes[ty.index] {
            | TypeKind::Pointer(element) | TypeKind::Array(element, _) =>
                self.types.layout(element).map(|layout| layout.size),
            | _ => None,
        }
    }

    /// The number of elements of string literal `literal` before its null
    /// terminator.
    fn string_length(&mut self, literal: StringTokenType) -> u64 {
        self.literal_units(literal).len() as u64
    }

    /// The elements of string literal `literal` before its null terminator,
    /// decoded once for the unit.
    pub(in crate::translation_phases::semantic_analysis) fn literal_units(
        &mut self,
        literal: StringTokenType,
    ) -> &'s [u32] {
        let key = match literal {
            | StringTokenType::String(id) => (id.0, 0),
            | StringTokenType::WideString(id) => (id.0, 1),
            | StringTokenType::EncodedString(id, LiteralEncoding::Utf8) => (id.0, 2),
            | StringTokenType::EncodedString(id, LiteralEncoding::Utf16) => (id.0, 3),
            | StringTokenType::EncodedString(id, LiteralEncoding::Utf32) => (id.0, 4),
        };
        if let Some(&units) = self.functions.emission.literal_units.get(&key) {
            return units;
        }
        let mut units = ArenaVec::new_in(self.scratch);
        match literal {
            | StringTokenType::String(id) => units.extend(
                self.context
                    .encoded_literal_units(id, LiteralEncoding::Utf8),
            ),
            | StringTokenType::WideString(id) => units.extend(self.context.wide_literal_units(id)),
            | StringTokenType::EncodedString(id, encoding) =>
                units.extend(self.context.encoded_literal_units(id, encoding)),
        }
        let units: &'s [u32] = units.leak();
        _ = self.functions.emission.literal_units.insert(key, units);
        units
    }

    /// Whether `pointer` points to the element type of string literal
    /// `literal`, qualified or not, which keeps the literal readable.
    fn string_pointer(&self, literal: StringTokenType, pointer: TypeId) -> bool {
        let TypeKind::Pointer(target) = self.types.nodes[pointer.index] else {
            return false;
        };
        let element = match literal {
            | StringTokenType::String(_) => Scalar::Char,
            | StringTokenType::WideString(_) => self.types.target.wchar_t,
            | StringTokenType::EncodedString(_, encoding) => self.encoded_character_type(encoding),
        };
        matches!(self.types.nodes[target.index], TypeKind::Scalar(scalar) if scalar == element)
    }

    /// Element `index` of string literal `literal`, its terminator
    /// included, as Clang's evaluator reads it; none outside the array.
    /// C99: §6.4.5 paragraph 5, pp. 62-63; PDF pp. 74-75.
    fn string_element(&mut self, literal: StringTokenType, index: i128) -> Option<Value> {
        let index = usize::try_from(index).ok()?;
        let units = self.literal_units(literal);
        let unit = match index.cmp(&units.len()) {
            | std::cmp::Ordering::Less => units[index],
            | std::cmp::Ordering::Equal => 0,
            | std::cmp::Ordering::Greater => return None,
        };
        Some(Value::Integer(Integer::int(i128::from(unit))))
    }

    /// The value Clang's evaluator reads from scalar subobject `expression`
    /// of a fresh compound literal or a `const`, non-volatile array or
    /// structure whose initializer
    /// evaluates whole (`VarDecl::evaluateValue`): what the retained
    /// initializer plan stores there, zero where it stores nothing. A
    /// bit-field, a union, a weak object and a plan with a GNU range are
    /// left unread.
    /// C99: §6.7.8 paragraphs 10 and 19-21, pp. 126-127; PDF pp. 138-139;
    /// §6.5.2.5 paragraph 4, p. 75; PDF p. 87 (compound literal values).
    fn object_value(&mut self, expression: &'tu Expression<'tu>, depth: u32) -> Option<Value> {
        let (initializer, offset, ty) = self.object_place(expression, depth)?;
        self.place_value(initializer, offset, ty, depth)
    }

    /// The value of the scalar of type `ty` at byte `offset` supplied by
    /// `initializer`: see [`Self::object_value`]. The last operation of the
    /// plan that covers `offset` stores it ([`Self::plan_cover`]).
    fn place_value(
        &mut self,
        initializer: &'tu Initializer<'tu>,
        offset: u64,
        ty: TypeId,
        depth: u32,
    ) -> Option<Value> {
        let ty = self.types.non_atomic(ty);
        if !matches!(
            self.types.nodes[ty.index],
            TypeKind::Scalar(_) | TypeKind::Pointer(_)
        ) || ty.qualifiers.contains(TypeQualifiers::VOLATILE)
        {
            return None;
        }
        let cover = self.plan_cover(initializer, depth)?;
        let index = cover.partition_point(|&(_, end, _)| end <= offset);
        let &(_, _, operation) = cover.get(index).filter(|&&(start, ..)| start <= offset)?;
        let plan = *self.initializers.plan(initializer)?;
        let operation = *plan.operations.get(operation)?;
        let (InitOperation::Zero { destination, .. }
        | InitOperation::Store { destination, .. }
        | InitOperation::String { destination, .. }
        | InitOperation::EmptyScalar { destination, .. }) = operation
        else {
            return None;
        };
        let exact = destination.offset == offset
            && self.types.non_atomic(destination.ty).unqualified() == ty.unqualified();
        let read = match operation {
            | InitOperation::Zero { .. } => Read::Zero,
            | InitOperation::EmptyScalar { .. } if exact => Read::Zero,
            | InitOperation::Store {
                value,
                bit_field: None,
                ..
            } if exact => Read::Value(plan.values.get(value.0 as usize)?.expression),
            | InitOperation::String { literal, .. } => {
                let ExpressionType::StringLiteral(literal) = unparenthesized(literal).kind else {
                    return None;
                };
                let element = self.types.layout(ty)?.size;
                let index = (offset - destination.offset) / element;
                // Elements past the literal's are zero.
                if index > self.string_length(literal) {
                    Read::Zero
                } else {
                    Read::String(literal, i128::from(index))
                }
            },
            | _ => return None,
        };
        let value = match read {
            | Read::Zero => match self.types.nodes[ty.index] {
                | TypeKind::Scalar(s) if s.floating() => Value::Floating(Floating {
                    real: LongDouble::ZERO,
                    imag: LongDouble::ZERO,
                }),
                | _ => Value::Integer(Integer::int(0)),
            },
            | Read::String(literal, index) => self.string_element(literal, index)?,
            | Read::Value(value) => self.evaluate_value(value, depth)?,
        };
        self.cast_to(value, ty)
    }

    /// The byte ranges of the `const` aggregate or compound literal that
    /// `initializer` initializes and the plan operation that stores each
    /// last, sorted and disjoint, when Clang's evaluator reads the
    /// aggregate: every value its plan stores evaluates, and it selects no
    /// union member (but in a constant context's fold), copies no
    /// structure, repeats nothing (a GNU range) and leaves nothing
    /// unmodeled. Computed once per initializer, so a read
    /// costs a search rather than a pass over the plan; kept as
    /// [`Self::evaluate_value`] keeps a value ([`Memo`]).
    fn plan_cover(&mut self, initializer: &'tu Initializer<'tu>, depth: u32) -> Option<Cover<'s>> {
        // A constant context's fold reads a union's active member, so it
        // covers a union's selection apart from code generation's folds.
        let fold = self.functions.emission.constant_fold;
        // An `Initializer` is word-aligned, so its address leaves the low
        // bit to tell the fold's cover from code generation's.
        debug_assert_eq!(
            std::ptr::from_ref(initializer).addr() & 1,
            0,
            "an initializer is at least two-byte aligned"
        );
        let key = std::ptr::from_ref(initializer).addr() | usize::from(fold);
        if let Some(&memo) = self.functions.emission.plan_covers.get(&key)
            && self.memo_holds(&memo, depth)
        {
            return memo.value;
        }
        let plan = *self.initializers.plan(initializer)?;
        let outer = self.begin_memo();
        let mut readable = true;
        for value in plan.values {
            if self.initializer_value(value.expression, depth).is_none() {
                readable = false;
                break;
            }
        }
        let memo = self.end_memo(outer, (), depth);
        let mut ranges = ArenaVec::new_in(self.scratch);
        for operation in plan.operations {
            if !readable {
                break;
            }
            let destination = match *operation {
                | InitOperation::Zero { destination, .. }
                | InitOperation::Store { destination, .. }
                | InitOperation::String { destination, .. }
                | InitOperation::EmptyScalar { destination, .. } => destination,
                // Selecting a union's member writes no byte itself (an
                // empty range keeps the operations' indices); the union
                // step of [`Self::object_place`] reads only the member a
                // whole union's own initializer selects.
                | InitOperation::Select { destination, .. } if fold => {
                    ranges.push((destination.offset, destination.offset));
                    continue;
                },
                | InitOperation::Select { .. }
                | InitOperation::Copy { .. }
                | InitOperation::Repeat { .. }
                | InitOperation::Unmodeled { .. } => {
                    readable = false;
                    break;
                },
            };
            let Some(layout) = self.types.layout(destination.ty) else {
                readable = false;
                break;
            };
            ranges.push((
                destination.offset,
                destination.offset.saturating_add(layout.size),
            ));
        }
        let cover: Option<Cover<'s>> =
            readable.then(|| &*last_writes(&ranges, self.scratch).leak());
        _ = self.functions.emission.plan_covers.insert(
            key,
            Memo {
                value:   cover,
                cut:     memo.cut,
                horizon: memo.horizon,
            },
        );
        cover
    }

    /// The indices from `target`, an object a pointer points to, that stay
    /// within the subobject designating it: `-i..n - i` for element `i` of
    /// an array of `n` elements, else `0..1`.
    /// C99: §6.5.6 paragraph 8, p. 83; PDF p. 95.
    fn designated_elements(
        &mut self,
        target: &'tu Expression<'tu>,
        depth: u32,
    ) -> Option<(i128, i128)> {
        let ExpressionType::Binary {
            operator: BinaryOperator::Subscript,
            left_expression,
            right_expression,
        } = unparenthesized(target).kind
        else {
            return Some((0, 1));
        };
        let (array, index) = self.subscript_base(left_expression, right_expression);
        let array_ty = self.types.non_atomic(self.expression_info(array).ty);
        let TypeKind::Array(_, ArrayBound::Constant(count)) = self.types.nodes[array_ty.index]
        else {
            return Some((0, 1));
        };
        if !self.array_typed(array) {
            return Some((0, 1));
        }
        let Value::Integer(index) = self.evaluate_value(index, depth)? else {
            return None;
        };
        let index = index.to_i128()?;
        Some((index.checked_neg()?, i128::from(count).checked_sub(index)?))
    }

    /// The `const` object, byte offset and type that `expression`
    /// designates through names, subscripts with constant indices within
    /// the array, `.` members and `*` of an array or of an array plus a
    /// constant: Clang's evaluator reads such a subobject of a `const`
    /// object's value. The object must be `const` at its top level, or in
    /// its innermost element type for an array (`QualType::isConstant`),
    /// and not weak. A compound literal supplies its initializer directly:
    /// its fresh value has not been modified through an alias.
    fn object_place(
        &mut self,
        expression: &'tu Expression<'tu>,
        depth: u32,
    ) -> Option<(&'tu Initializer<'tu>, u64, TypeId)> {
        // The array expression and the element index of a subscript or an
        // indirection still to apply, innermost last.
        let mut expression = unparenthesized(expression);
        let mut steps = ArenaVec::new_in(self.scratch);
        // Whether the place starts at a whole object, named or a compound
        // literal, rather than where a pointer points.
        let (initializer, ty, base, whole) = loop {
            // A `const` pointer that `&object` initializes designates that
            // object, for the warnings' evaluation and a constant context's
            // fold ([`Self::const_pointer_target`]).
            if !self.array_typed(expression)
                && let Some(&step @ (Step::Index(_) | Step::First)) = steps.last()
                && let Some(target) = self.const_pointer_target(expression)
            {
                if depth > DEPTH {
                    return None;
                }
                let element = self.pointer_target(self.expression_info(expression).ty)?;
                let (initializer, at, target_ty) = self.object_place(target, depth + 1)?;
                if self.types.non_atomic(element).unqualified()
                    != self.types.non_atomic(target_ty).unqualified()
                {
                    return None;
                }
                _ = steps.pop();
                let index = match step {
                    | Step::Index(index) => match self.evaluate_value(index, depth)? {
                        | Value::Integer(index) => index.to_i128()?,
                        | _ => return None,
                    },
                    | _ => 0,
                };
                // Clang's evaluator reads only within the subobject the
                // pointer designates: the elements of the array `&a[i]`
                // points into, or the one object it points to
                // (`findSubobject`), as measured on Clang 23.
                // C99: §6.5.6 paragraph 8, p. 83; PDF p. 95.
                let (low, high) = self.designated_elements(target, depth)?;
                if !(low..high).contains(&index) {
                    return None;
                }
                let size = i128::from(self.types.layout(element)?.size);
                let at = i128::from(at).checked_add(index.checked_mul(size)?)?;
                break (initializer, element, u64::try_from(at).ok()?, false);
            }
            match expression.kind {
                | ExpressionType::Identifier(_) => {
                    let binding = self.expression_info(expression).binding?;
                    let data = self.bindings[binding];
                    if data.kind != BindingKind::Object
                        || !self.constant_object(data.ty)
                        || self.value_may_be_weak(binding)
                    {
                        return None;
                    }
                    let initializer = self
                        .functions
                        .emission
                        .constant_aggregates
                        .get(&binding)
                        .copied()?;
                    if self.flexible_object(data.ty) {
                        return None;
                    }
                    break (initializer, data.ty, 0, true);
                },
                | ExpressionType::CompoundLiteral { initializer, .. } => {
                    let ty = self.expression_info(expression).ty;
                    // A file-scope compound literal has static storage, which
                    // a constant context's fold reads only when `const`.
                    // C99: §6.5.2.5 paragraph 6, p. 75; PDF p. 87.
                    if self.functions.emission.constant_fold
                        && self.functions.current.is_none()
                        && !self.constant_object(ty)
                    {
                        return None;
                    }
                    if self.flexible_object(ty) {
                        return None;
                    }
                    break (initializer, ty, 0, true);
                },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    let (array, index) = self.subscript_base(left_expression, right_expression);
                    steps.push(Step::Index(index));
                    expression = unparenthesized(array);
                },
                | ExpressionType::DirectMember {
                    base_expression,
                    member,
                } => {
                    steps.push(Step::Member(member.name));
                    expression = unparenthesized(base_expression);
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    operand_expression,
                } => {
                    let operand = unparenthesized(operand_expression);
                    match operand.kind {
                        | ExpressionType::Binary {
                            operator: BinaryOperator::Addition,
                            left_expression,
                            right_expression,
                        } => {
                            let (array, index) =
                                self.subscript_base(left_expression, right_expression);
                            steps.push(Step::Index(index));
                            expression = unparenthesized(array);
                        },
                        | _ => {
                            steps.push(Step::First);
                            expression = operand;
                        },
                    }
                },
                | _ => return None,
            }
        };
        let mut offset = base;
        let mut ty = ty;
        // Whether the place is still the whole object `initializer`
        // initializes.
        let mut whole = whole;
        while let Some(step) = steps.pop() {
            let qualifiers = ty.qualifiers;
            match (step, self.types.nodes[ty.index]) {
                | (
                    Step::Index(_) | Step::First,
                    TypeKind::Array(element, ArrayBound::Constant(n)),
                ) => {
                    let index = match step {
                        | Step::Index(index) => match self.evaluate_value(index, depth)? {
                            | Value::Integer(index) => u64::try_from(index.to_i128()?).ok()?,
                            | _ => return None,
                        },
                        | _ => 0,
                    };
                    if index >= n {
                        return None;
                    }
                    offset =
                        offset.checked_add(index.checked_mul(self.types.layout(element)?.size)?)?;
                    ty = element.qualified(qualifiers);
                },
                | (Step::Member(name), TypeKind::Tag(id))
                    if self.types.tags[id].kind == TagKind::Struct =>
                {
                    let field = self.types.tags[id]
                        .fields
                        .get()
                        .iter()
                        .find(|field| field.name.name == name)?;
                    if field.width.is_some() {
                        return None;
                    }
                    offset = offset.checked_add(field.offset)?;
                    ty = field.ty.qualified(qualifiers | field.qualifiers);
                },
                // Clang's evaluator reads a union's active member only: here
                // the one its own initializer names, as measured on Clang
                // 23. C99: §6.7.8 paragraph 17, p. 127; PDF p. 139.
                | (Step::Member(name), TypeKind::Tag(id))
                    if self.types.tags[id].kind == TagKind::Union
                        && whole
                        && self.initialized_member(initializer, id) == Some(name) =>
                {
                    let field = self.types.tags[id]
                        .fields
                        .get()
                        .iter()
                        .find(|field| field.name.name == name)?;
                    if field.width.is_some() || field.path.next.is_some() {
                        return None;
                    }
                    offset = offset.checked_add(field.offset)?;
                    ty = field.ty.qualified(qualifiers | field.qualifiers);
                },
                | _ => return None,
            }
            whole = false;
        }
        Some((initializer, offset, ty))
    }

    /// The member of union `tag` that `initializer`, a braced list of one
    /// element, initializes: the one a `.member` designator names, else the
    /// first named member.
    /// C99: §6.7.8 paragraph 17, p. 127; PDF p. 139.
    fn initialized_member(
        &self,
        initializer: &'tu Initializer<'tu>,
        tag: usize,
    ) -> Option<StringCacheId> {
        let InitializerType::InitializerList(list) = initializer.kind else {
            return None;
        };
        let [element] = list.elements.as_slice() else {
            return None;
        };
        match element.designation {
            // The first member, when no anonymous member holds it.
            | None => self.types.tags[tag]
                .fields
                .get()
                .first()
                .filter(|field| field.path.next.is_none())
                .map(|field| field.name.name),
            | Some(designation) => match designation.designators.as_slice() {
                | [designator] => match designator.kind {
                    | DesignatorType::Field(name) | DesignatorType::GnuField(name) =>
                        Some(name.name),
                    | _ => None,
                },
                | _ => None,
            },
        }
    }

    /// Whether `ty` is a structure with a flexible array member, whose
    /// object a constant context's fold reads nothing of, as measured on
    /// Clang 23 (`const struct { int n; int d[]; } s; ... s.n`).
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
    fn flexible_object(&self, ty: TypeId) -> bool {
        self.functions.emission.constant_fold
            && matches!(
                self.types.nodes[self.types.non_atomic(ty).index],
                TypeKind::Tag(tag) if self.types.tags[tag].contains_flexible.get()
            )
    }

    /// Whether an object of type `ty` is `const` for Clang's evaluator: at
    /// its top level, or in the innermost element type of an array.
    pub(in crate::translation_phases::semantic_analysis) fn constant_object(
        &self,
        mut ty: TypeId,
    ) -> bool {
        loop {
            if ty.qualifiers.contains(TypeQualifiers::VOLATILE) {
                return false;
            }
            if ty.qualifiers.contains(TypeQualifiers::CONST) {
                return true;
            }
            match self.types.nodes[ty.index] {
                | TypeKind::Array(element, _) => ty = element,
                | _ => return false,
            }
        }
    }

    /// The operand of a subscript, or of an addition under `*`, that the
    /// other indexes: the array, else the pointer, else the left one.
    /// C99: §6.5.2.1 paragraph 2, p. 70; PDF p. 82.
    pub(in crate::translation_phases::semantic_analysis) fn subscript_base(
        &self,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
    ) -> (&'tu Expression<'tu>, &'tu Expression<'tu>) {
        let pointer = |e| self.pointer_target(self.expression_info(e).ty).is_some();
        if self.array_typed(left)
            || (!self.array_typed(right) && (pointer(left) || !pointer(right)))
        {
            (left, right)
        } else {
            (right, left)
        }
    }

    fn array_typed(&self, expression: &'tu Expression<'tu>) -> bool {
        let ty = self.expression_info(expression).ty;
        matches!(self.types.nodes[ty.index], TypeKind::Array(..))
    }

    /// Whether Clang's evaluator may fold `expression` differently from
    /// the constant semantic analysis computed, memoized: it calls
    /// `__builtin_constant_p`, which semantic analysis folds as GCC's front
    /// end does; it names a weak object or function, whose initializer
    /// (`evaluateVarDeclInit`) and address Clang's evaluator never trust,
    /// while GNU modes fold a weak `const` object's value; or it holds
    /// floating `+`, `-`, `*` or `/` with a NaN result, which Clang's
    /// evaluator notes as undefined (`handleFloatFloatBinOp`), so that
    /// `ConstantFoldsToSimpleInteger` and `isEvaluatable` refuse it. The
    /// operand of `sizeof`, `alignof` or `_Countof` does not count: the
    /// evaluator reads only its type.
    /// C99: §6.5.3.4 paragraph 2, p. 80; PDF p. 92.
    fn refolds(&mut self, expression: &'tu Expression<'tu>) -> bool {
        let outer = std::mem::take(&mut self.functions.emission.weak_read);
        let mut work = ArenaVec::new_in(self.scratch);
        work.push((expression, false));
        while let Some((current, children_done)) = work.pop() {
            let key = std::ptr::from_ref(current).addr();
            if self.refolds_known(key) {
                continue;
            }
            if children_done {
                self.functions.emission.weak_read = false;
                let mut refolds = match current.kind {
                    | ExpressionType::Call {
                        function_expression,
                        ..
                    } => self
                        .expression_info(function_expression)
                        .binding
                        .is_some_and(|binding| {
                            self.bindings[binding].origin
                                == super::super::BindingOrigin::Intrinsic(BuiltinId::ConstantP)
                        }),
                    | ExpressionType::Identifier(_) => self
                        .expression_info(current)
                        .binding
                        .filter(|&binding| {
                            matches!(
                                self.bindings[binding].kind,
                                BindingKind::Object | BindingKind::Function
                            )
                        })
                        .is_some_and(|binding| self.may_be_weak(binding)),
                    | ExpressionType::Binary {
                        operator:
                            BinaryOperator::Addition
                            | BinaryOperator::Subtraction
                            | BinaryOperator::Multiplication
                            | BinaryOperator::Division,
                        ..
                    } => self
                        .expression_info(current)
                        .floating()
                        .is_some_and(|value| not_a_number(value.real) || not_a_number(value.imag)),
                    | _ => false,
                };
                if !matches!(
                    current.kind,
                    ExpressionType::SizeofExpr(_)
                        | ExpressionType::AlignofExpr(_)
                        | ExpressionType::Countof(_)
                ) {
                    super::labels::expression_children(self.scratch, current, |child| {
                        let (child, horizon) = self
                            .functions
                            .emission
                            .refolds
                            .get(&std::ptr::from_ref(child).addr())
                            .copied()
                            .unwrap_or((false, None));
                        refolds |= child;
                        self.functions.emission.weak_read |= horizon.is_some();
                    });
                }
                let emission = &mut self.functions.emission;
                let horizon = emission.weak_read.then_some(emission.weak_horizon);
                _ = emission.refolds.insert(key, (refolds, horizon));
            } else {
                work.push((current, true));
                // The size or alignment of an operand comes from its type,
                // which Clang's evaluator reads whatever the operand holds.
                if !matches!(
                    current.kind,
                    ExpressionType::SizeofExpr(_)
                        | ExpressionType::AlignofExpr(_)
                        | ExpressionType::Countof(_)
                ) {
                    super::labels::expression_children(self.scratch, current, |child| {
                        work.push((child, false));
                    });
                }
            }
        }
        let (refolds, horizon) = self
            .functions
            .emission
            .refolds
            .get(&std::ptr::from_ref(expression).addr())
            .copied()
            .unwrap_or((false, None));
        self.functions.emission.weak_read = outer || horizon.is_some();
        refolds
    }

    /// Whether the memoized [`Self::refolds`] answer for the expression at
    /// address `key` holds at the current weak horizon.
    fn refolds_known(&self, key: usize) -> bool {
        let emission = &self.functions.emission;
        emission.refolds.get(&key).is_some_and(|&(_, horizon)| {
            horizon.is_none_or(|horizon| horizon == emission.weak_horizon)
        })
    }

    /// The address of `operand`, when it designates an object or function
    /// that is not weak ([`Self::may_be_weak`]): Clang's evaluator knows it
    /// is not null.
    fn address_of_value(&mut self, operand: &'tu Expression<'tu>) -> Option<Value> {
        let mut operand = operand;
        while let ExpressionType::Parenthesized { expression } = operand.kind {
            operand = expression;
        }
        if !matches!(operand.kind, ExpressionType::Identifier(_)) {
            return if self.functions.emission.constant_fold {
                self.designated_address(operand)
            } else {
                None
            };
        }
        let binding = self.expression_info(operand).binding?;
        let data = self.bindings[binding];
        if !matches!(
            data.kind,
            BindingKind::Function | BindingKind::Object | BindingKind::Parameter
        ) || self.may_be_weak(binding)
        {
            return None;
        }
        Some(Value::Address(self.entity_of(binding).0, 0))
    }

    /// The address of the element or member `place` designates in a named
    /// object, its indices constant (one past an array's end included), for
    /// a constant context's fold (`&a[3]`, `&s.m[1]`).
    /// C99: §6.5.3.2 paragraph 3, p. 79; PDF p. 91; §6.6 paragraph 9, p. 96;
    /// PDF p. 108.
    fn designated_address(&mut self, place: &'tu Expression<'tu>) -> Option<Value> {
        let mut place = place;
        let mut offset = 0_i128;
        loop {
            match place.kind {
                | ExpressionType::Parenthesized { expression } => place = expression,
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    let (array, index) = self.subscript_base(left_expression, right_expression);
                    let ty = self.types.non_atomic(self.expression_info(array).ty);
                    let TypeKind::Array(element, ArrayBound::Constant(count)) =
                        self.types.nodes[ty.index]
                    else {
                        return None;
                    };
                    let Value::Integer(index) = self.evaluate_value(index, 0)? else {
                        return None;
                    };
                    let index = index.to_i128()?;
                    if !(0..=i128::from(count)).contains(&index) {
                        return None;
                    }
                    let size = i128::from(self.types.layout(element)?.size);
                    offset = offset.checked_add(index.checked_mul(size)?)?;
                    place = array;
                },
                | ExpressionType::DirectMember {
                    base_expression,
                    member,
                } => {
                    let ty = self
                        .types
                        .non_atomic(self.expression_info(base_expression).ty);
                    let TypeKind::Tag(tag) = self.types.nodes[ty.index] else {
                        return None;
                    };
                    let field = self.types.tags[tag]
                        .fields
                        .get()
                        .iter()
                        .find(|field| field.name.name == member.name)?;
                    if field.width.is_some() {
                        return None;
                    }
                    offset = offset.checked_add(i128::from(field.offset))?;
                    place = base_expression;
                },
                | ExpressionType::Identifier(_) => {
                    let Some(Value::Address(base, 0)) = self.address_of_value(place) else {
                        return None;
                    };
                    return Some(Value::Address(base, offset));
                },
                | _ => return None,
            }
        }
    }

    /// Whether the entity of `binding` is weak for Clang's evaluator when
    /// Clang emits the code being analyzed: a declaration so far makes it
    /// weak, or a declaration or `#pragma weak` before the weak horizon
    /// names it ([`super::State::weak_horizon`]). Clang emits an external
    /// function that is not inline right after its body, and a deferred
    /// body, such as a static or inline function's, after the whole unit.
    /// GNU extension: GCC manual, "Common Function Attributes", `weak`, and
    /// "Weak Pragmas".
    pub(in crate::translation_phases::semantic_analysis) fn may_be_weak(
        &mut self,
        binding: usize,
    ) -> bool {
        self.weak_at_horizon(binding, false)
    }

    /// A defined `weak_import` object has a readable initializer even when
    /// an earlier declaration still makes its address weak.
    pub(in crate::translation_phases::semantic_analysis) fn value_may_be_weak(
        &mut self,
        binding: usize,
    ) -> bool {
        self.weak_at_horizon(binding, true)
    }

    fn weak_at_horizon(&mut self, binding: usize, value: bool) -> bool {
        let data = self.bindings[binding];
        if data.linkage == Linkage::None {
            return false;
        }
        let emission = &mut self.functions.emission;
        let names = if value {
            &emission.weak_values
        } else {
            &emission.weak_names
        };
        if let Some(&from) = names.get(&data.name.name) {
            emission.weak_read = true;
            if from < emission.weak_horizon {
                return true;
            }
        }
        self.declared_weak(binding)
    }

    /// The builtins Clang's evaluator folds that a condition may call:
    /// `__builtin_expect` takes its first operand, converted to `long`;
    /// `__builtin_constant_p` is 1 for an arithmetic operand that folds or
    /// a pointer to the start of a string literal, and 0 for one with side
    /// effects (`EvaluateBuiltinConstantP`); `__builtin_abs`, the count-bit,
    /// type-generic bit and byte-swap builtins compute their value; `strlen`
    /// and `__builtin_strlen` count a string's elements.
    fn builtin_value(
        &mut self,
        callee: &'tu Expression<'tu>,
        arguments: &[&'tu Expression<'tu>],
        depth: u32,
    ) -> Option<Value> {
        let binding = self.expression_info(callee).binding?;
        let super::super::BindingOrigin::Intrinsic(id) = self.bindings[binding].origin else {
            return self
                .library_strlen(binding)
                .then(|| self.strlen_value(*arguments.first()?, depth))
                .flatten();
        };
        match id {
            // The value converted to the `long` parameter.
            | BuiltinId::Expect | BuiltinId::ExpectWithProbability => {
                let value = self.evaluate_value(arguments.first()?, depth)?;
                let long = self.types.scalar(Scalar::Long);
                self.cast_to(value, long)
            },
            | BuiltinId::ConstantP => {
                let operand = *arguments.first()?;
                let constant = self.constant_query_value(operand, depth, QueryContext::Control);
                if constant {
                    Some(Value::Integer(Integer::int(1)))
                } else if self.query_has_side_effects(operand) {
                    Some(Value::Integer(Integer::int(0)))
                } else {
                    None
                }
            },
            // `strlen` folds like `__builtin_strlen` once it is the
            // library builtin; `abs` does not, unlike `__builtin_abs`.
            | BuiltinId::LibraryStrlen => self.strlen_value(*arguments.first()?, depth),
            | BuiltinId::LibraryAbs
            | BuiltinId::LibraryLabs
            | BuiltinId::LibraryLlabs
            | BuiltinId::LibraryImaxabs
                if self
                    .context
                    .string_cache
                    .at(self.bindings[binding].name.name)
                    == id.descriptor().spelling =>
            {
                let result = self.signature_type(id.descriptor().signature.result);
                let (bits, signed) = self.integer_type(result)?;
                let value = match self.evaluate_value(*arguments.first()?, depth)? {
                    | Value::Integer(value) => value.cast(bits, signed).value,
                    | Value::Floating(value) =>
                        floating_integer(&self.wide, value, bits, signed)?.value,
                    | _ => return None,
                };
                // The minimum overflows, which Clang does not fold and GCC
                // folds to itself (`Analyzer::fold_absolute_value`).
                (value != -(1_i128 << (bits - 1)) || self.gcc_identity())
                    .then(|| Value::Integer(Integer::int(value.wrapping_abs()).cast(bits, signed)))
            },
            | _ => match id.descriptor().operation {
                | BuiltinOperation::Bit(operation, scalar) => {
                    let Value::Integer(value) = self.evaluate_value(*arguments.first()?, depth)?
                    else {
                        return None;
                    };
                    let bits = self.types.target.integer(scalar)?.0;
                    bit_count(operation, value, bits)
                        .map(|count| Value::Integer(Integer::int(count)))
                },
                // At the width of the operand's type, as the call's
                // checker computes it.
                | BuiltinOperation::GenericBit(operation) => {
                    let operand = *arguments.first()?;
                    let ty = self.types.non_atomic(self.expression_info(operand).ty);
                    let (width, signed) = self.integer_type(ty)?;
                    let Value::Integer(value) = self.evaluate_value(operand, depth)? else {
                        return None;
                    };
                    let second = match arguments.get(1) {
                        | Some(&argument) => match self.evaluate_value(argument, depth)? {
                            | Value::Integer(second) => Some(second),
                            | _ => return None,
                        },
                        | None => None,
                    };
                    let value = self.wide.convert(value, width, signed);
                    let gcc = self.context.configuration.bit_builtin_rules()
                        == crate::configuration::RuleSet::Gcc;
                    let folded = self.generic_bit_value(operation, value, second, gcc)?;
                    let (bits, signed) = match operation.result() {
                        | GenericBitResult::Int => (32, true),
                        | GenericBitResult::UnsignedInt => (32, false),
                        | GenericBitResult::Bool => (1, false),
                        | GenericBitResult::Operand => (width, signed),
                    };
                    Some(Value::Integer(self.wide.convert(folded, bits, signed)))
                },
                | BuiltinOperation::Bswap(bits) => {
                    let Value::Integer(value) = self.evaluate_value(*arguments.first()?, depth)?
                    else {
                        return None;
                    };
                    let raw = value.cast(bits, false).value as u128;
                    let swapped = raw.swap_bytes() >> (128 - bits);
                    Some(Value::Integer(
                        Integer::int(swapped as i128).cast(bits, false),
                    ))
                },
                // The warnings' evaluation classifies a value computed at
                // translation (`0.0 / 0.0`), as Clang's evaluator does; the
                // answer needs no format.
                // C99: §7.12.3, pp. 216-217; PDF pp. 228-229.
                | BuiltinOperation::Float(
                    operation @ (crate::builtins::FloatOperation::Isnan
                    | crate::builtins::FloatOperation::Isinf
                    | crate::builtins::FloatOperation::Isfinite),
                    _,
                ) if self.functions.emission.ignore_side_effects => {
                    let Value::Floating(value) = self.evaluate_value(*arguments.first()?, depth)?
                    else {
                        return None;
                    };
                    if !value.imag.is_zero() {
                        return None;
                    }
                    let (nan, infinite) = (value.real.is_nan(), value.real.is_infinite());
                    let answer = match operation {
                        | crate::builtins::FloatOperation::Isnan => nan,
                        | crate::builtins::FloatOperation::Isinf => infinite,
                        | _ => !nan && !infinite,
                    };
                    Some(Value::Integer(Integer::int(i128::from(answer))))
                },
                | _ => None,
            },
        }
    }

    /// Whether `binding` is the hosted library's `strlen`, which Clang folds
    /// as `__builtin_strlen`: an external function declared with the
    /// builtin's type, `size_t (const char *)`. Another type makes it an
    /// ordinary function, as `unsigned long` does on the LLP64 targets.
    /// C99: §7.21.6.3 paragraph 1, p. 334; PDF p. 346.
    fn library_strlen(&self, binding: usize) -> bool {
        let data = self.bindings[binding];
        let TypeKind::Function {
            result,
            parameters: [parameter],
            prototype: true,
            variadic: false,
            ..
        } = self.types.nodes[data.ty.index]
        else {
            return false;
        };
        let TypeKind::Pointer(target) = self.types.nodes[parameter.index] else {
            return false;
        };
        data.kind == BindingKind::Function
            && data.linkage == Linkage::External
            && self.context.configuration.hosted()
            && self.context.string_cache.at(data.name.name) == "strlen"
            && self.types.nodes[result.index] == TypeKind::Scalar(self.types.target.size_t)
            && self.types.nodes[target.index] == TypeKind::Scalar(Scalar::Char)
            && target.qualifiers == TypeQualifiers::CONST
    }

    /// The length `strlen` gives for `argument`, as Clang's evaluator
    /// computes it (`EvaluateBuiltinStrLen`): of a string literal from an
    /// element, or of a `const` character array whose initializer
    /// evaluates, up to its first null element within the array.
    fn strlen_value(&mut self, argument: &'tu Expression<'tu>, depth: u32) -> Option<Value> {
        if let Some((initializer, offset, ty)) = self.object_place(argument, depth)
            && let TypeKind::Array(element, ArrayBound::Constant(count)) =
                self.types.nodes[ty.index]
        {
            let key = (std::ptr::from_ref(initializer).addr(), offset, ty);
            if let Some(&memo) = self.functions.emission.array_lengths.get(&key)
                && self.memo_holds(&memo, depth)
            {
                return memo.value;
            }
            let outer = self.begin_memo();
            let value = self.scan_array_length(initializer, offset, element, count, depth);
            let memo = self.end_memo(outer, value, depth);
            _ = self.functions.emission.array_lengths.insert(key, memo);
            return value;
        }
        match self.evaluate_value(argument, depth)? {
            | Value::String(literal, offset) => self.string_strlen(literal, offset),
            | _ => None,
        }
    }

    /// Scan a constant array once per place and memo dependency context.
    fn scan_array_length(
        &mut self,
        initializer: &'tu Initializer<'tu>,
        offset: u64,
        element: TypeId,
        count: u64,
        depth: u32,
    ) -> Option<Value> {
        let size = self.types.layout(element)?.size;
        for index in 0..count {
            let Value::Integer(unit) =
                self.place_value(initializer, offset + index * size, element, depth)?
            else {
                return None;
            };
            if unit.is_zero() {
                return Some(Value::Integer(Integer::int(i128::from(index))));
            }
        }
        None
    }

    /// The length `strlen` gives for element `offset` of string literal
    /// `literal`: the elements before the first null one.
    /// None outside the array, its terminator included. One pass over the
    /// literal's units.
    fn string_strlen(&mut self, literal: StringTokenType, offset: i128) -> Option<Value> {
        let start = usize::try_from(offset).ok()?;
        let units = self.literal_units(literal);
        let key = (units.as_ptr().addr(), start);
        let length = if let Some(&length) = self.functions.emission.literal_lengths.get(&key) {
            length
        } else {
            let length = units_to_null(units.iter().copied(), start);
            _ = self.functions.emission.literal_lengths.insert(key, length);
            length
        }?;
        Some(Value::Integer(Integer::int(i128::try_from(length).ok()?)))
    }

    /// Whether a query operand has a constant value: in Clang's evaluator in
    /// a constant context, for control folding, or in function code's value.
    /// The start of a string literal counts, while an interior pointer or
    /// another non-null object's address does not. Only at run time does an
    /// element read through a non-`const` array compound literal count, or
    /// a comma that discards an ordinary nonvolatile read
    /// before an arithmetic constant. GNU extension: `__builtin_constant_p`.
    /// C99: §6.3.2.3 paragraph 6, p. 47; PDF p. 59 (pointer-to-integer casts).
    fn constant_query_value(
        &mut self,
        operand: &'tu Expression<'tu>,
        depth: u32,
        context: QueryContext,
    ) -> bool {
        if depth >= DEPTH {
            return false;
        }
        // Only arithmetic and pointer operands may be constant; an evaluated
        // void or structure value is not a constant-query operand.
        let ty = self.types.non_atomic(self.expression_info(operand).ty);
        let scalar = match self.types.nodes[ty.index] {
            | TypeKind::Scalar(Scalar::Void) => false,
            | TypeKind::Tag(id) => self.types.tags[id].kind == TagKind::Enum,
            | _ => true,
        };
        if !scalar {
            return false;
        }
        // GCC's folder marks an out-of-range floating conversion as an
        // overflow, which is no constant to `__builtin_constant_p`, nor is
        // arithmetic on it; Clang's evaluator keeps its saturated value.
        if self.context.configuration.float_conversion_rules() == crate::configuration::RuleSet::Gcc
            && self.expression_info(operand).folding.overflowed()
        {
            return false;
        }
        // GCC's folder reads no compound literal: GCC answers zero for
        // `(int){1}`, even optimizing.
        if !self.context.configuration.folds_compound_literals()
            && self.reads_compound_literal(operand)
        {
            return false;
        }
        // GCC's fold decides `i && 0` and `(1, 7)` (`gcc_folding.rs`).
        if let Some(constant) = self.gcc_constant_query(operand) {
            return constant;
        }
        // Nested queries are integer constant expressions, including under
        // arithmetic, casts and selected wrappers. Their semantic value is
        // available here even when control evaluation deliberately stays
        // unknown. Do not use this shortcut in the control evaluator.
        // Clang's fold (`EvaluateBuiltinConstantP` under `FoldConstant`)
        // goes on past a signed overflow or an oversized shift, and takes an
        // integer constant converted to a pointer.
        let clang = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang;
        (context != QueryContext::Control
            && self.expression_info(operand).ice
            && self.expression_info(operand).integer.is_some())
            || (clang
                && self.expression_info(operand).integer.is_some()
                && self.expression_info(operand).folding.exceptional())
            || (clang && self.integer_constant_as_pointer(operand))
            || self.constant_query_string_address(operand)
            || (context == QueryContext::Runtime && self.discarded_comma_constant(operand, depth))
            || (context == QueryContext::Runtime && self.code_sized_query(operand, depth))
            || (match self.evaluate_value(operand, depth) {
                | Some(Value::Address(..)) | None => false,
                | Some(Value::String(_, offset) | Value::CastString(_, offset)) => offset == 0,
                | Some(_) =>
                    context != QueryContext::Constant || !self.reads_array_literal(operand),
            })
    }

    /// Whether function code has `operand` as a constant where it is one
    /// only through the size of a variable length array whose bounds
    /// Clang's code has as constants (`sizeof a` for `int a[n]` with
    /// `const int n = 3`): Clang emits the operand for `llvm.is.constant`,
    /// which sees the folded size, as measured on Clang 23. GNU extension:
    /// `__builtin_constant_p`; C99: §6.5.3.4 paragraph 2, p. 80; PDF p. 92.
    fn code_sized_query(&mut self, operand: &'tu Expression<'tu>, depth: u32) -> bool {
        if self.code_bounds.is_empty() || !self.clang_declarator_rules() || self.main_declarator {
            return false;
        }
        let outer = std::mem::replace(&mut self.functions.emission.sizes_in_code, true);
        let value = self.evaluate_value(operand, depth);
        self.functions.emission.sizes_in_code = outer;
        matches!(value, Some(Value::Integer(_) | Value::Floating(_)))
    }

    /// The value Clang's code has for the array bound `bound`, which its
    /// evaluator does not fold ([`Self::code_sized_query`]): an ignored
    /// operand's value is not needed, and a variable length array's size
    /// is a constant where its own bounds are.
    /// C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129.
    pub(in crate::translation_phases::semantic_analysis) fn code_bound_value(
        &mut self,
        bound: &'tu Expression<'tu>,
    ) -> Option<u64> {
        let outer = std::mem::replace(&mut self.functions.emission.sizes_in_code, true);
        let ignoring = std::mem::replace(&mut self.functions.emission.ignore_side_effects, true);
        let value = self.evaluate_value(bound, 0);
        self.functions.emission.ignore_side_effects = ignoring;
        self.functions.emission.sizes_in_code = outer;
        match value? {
            | Value::Integer(integer) => integer.to_u64(),
            | _ => None,
        }
    }

    /// The initializer of the `const` object `binding`, as the evaluator
    /// reads it, if it has one.
    pub(in crate::translation_phases::semantic_analysis) fn constant_initializer(
        &self,
        binding: usize,
    ) -> Option<&'tu Expression<'tu>> {
        self.functions
            .emission
            .constant_initializers
            .get(&binding)
            .copied()
    }

    /// Whether `operand` is an integer constant converted to a pointer type,
    /// which `__builtin_constant_p` takes for a constant.
    /// C99: §6.3.2.3 paragraph 5, p. 47; PDF p. 59.
    fn integer_constant_as_pointer(&self, operand: &'tu Expression<'tu>) -> bool {
        let ExpressionType::Cast {
            operand_expression, ..
        } = unparenthesized(operand).kind
        else {
            return false;
        };
        let target = self.types.non_atomic(self.expression_info(operand).ty);
        matches!(self.types.nodes[target.index], TypeKind::Pointer(_))
            && self.expression_info(operand_expression).integer.is_some()
    }

    /// A comma whose left operand is an ordinary nonvolatile read, before an
    /// arithmetic constant: function code emits the read, and
    /// `llvm.is.constant` sees only the constant result. A pointer result is
    /// never constant there, nor a value read from a compound literal,
    /// which function code loads. GNU extension: `__builtin_constant_p`;
    /// C99 §6.5.17p2, p. 94; PDF p. 106.
    fn discarded_comma_constant(&mut self, mut operand: &'tu Expression<'tu>, depth: u32) -> bool {
        if depth >= DEPTH {
            return false;
        }
        while let ExpressionType::Parenthesized { expression } = operand.kind {
            operand = expression;
        }
        let ExpressionType::Binary {
            operator: BinaryOperator::Comma,
            left_expression,
            right_expression,
        } = operand.kind
        else {
            return false;
        };
        self.real(self.expression_info(operand).ty)
            && !self.has_side_effects(left_expression)
            && (self.discarded_comma_constant(right_expression, depth + 1) || {
                let info = self.expression_info(right_expression);
                info.constant == ConstantClass::Arithmetic
                    && !info.folded_literal()
                    && (info.integer.is_some() || info.floating().is_some())
            })
    }

    /// Whether evaluating `operand` reads a compound literal: the operands
    /// `sizeof`, `_Alignof` and a `_Generic` controlling expression never
    /// evaluate, nor do the operand of `?:` (also without its middle
    /// operand), `&&`, `||` or `__builtin_choose_expr` that a constant
    /// condition skips, a null pointer or an address included. GNU
    /// extension: GCC manual, "Other Builtins", `__builtin_constant_p`;
    /// C99 §6.5.2.5 paragraph 4, p. 75; PDF p. 87; §6.5.13-§6.5.15,
    /// pp. 89-90; PDF pp. 101-102.
    fn reads_compound_literal(&mut self, operand: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(operand);
        while let Some(expression) = work.pop() {
            match expression.kind {
                | ExpressionType::CompoundLiteral { .. } => return true,
                | ExpressionType::SizeofExpr(_)
                | ExpressionType::SizeofType(_)
                | ExpressionType::AlignofExpr(_)
                | ExpressionType::AlignofType(_) => {},
                | ExpressionType::Generic(_) => {
                    if let Some(selected) = self.expression_info(expression).selected_expression {
                        work.push(selected);
                    }
                },
                | ExpressionType::Builtin(builtin)
                    if builtin.keyword == KeywordTokenType::BuiltinChooseExpr =>
                    if let Some(selected) = self.expression_info(expression).selected_expression {
                        work.push(selected);
                    },
                | ExpressionType::Conditional(c) => {
                    work.push(c.condition_expression);
                    match self.condition_truth(c.condition_expression) {
                        | Some(true) => work.push(c.then_expression),
                        | Some(false) => work.push(c.else_expression),
                        | None => work.extend([c.then_expression, c.else_expression]),
                    }
                },
                // GNU `c ?: e`: a true condition is the result.
                | ExpressionType::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    if self.condition_truth(c.condition_expression) != Some(true) {
                        work.push(c.else_expression);
                    }
                },
                | ExpressionType::Binary {
                    operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
                    left_expression,
                    right_expression,
                } => {
                    work.push(left_expression);
                    if self.condition_truth(left_expression)
                        != Some(operator == BinaryOperator::LogicalOr)
                    {
                        work.push(right_expression);
                    }
                },
                | _ => super::labels::expression_children(self.scratch, expression, |child| {
                    work.push(child);
                }),
            }
        }
        false
    }

    /// The truth of `condition` when it is a constant, as evaluation
    /// decides it: a number, a null pointer, or the address of an object or
    /// function that is not weak.
    /// C99: §6.5.15 paragraph 4, p. 90; PDF p. 102; §6.6 paragraph 9, p. 96;
    /// PDF p. 108.
    fn condition_truth(&mut self, condition: &'tu Expression<'tu>) -> Option<bool> {
        self.evaluate_value(condition, 0)?.truth()
    }

    /// Whether evaluating `operand` reads through a non-`const` array
    /// compound literal, outside `sizeof` and `_Alignof`.
    /// C99: §6.5.2.5 paragraph 4, p. 75; PDF p. 87.
    pub(in crate::translation_phases::semantic_analysis) fn reads_array_literal(
        &mut self,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push((operand, false));
        while let Some((expression, done)) = work.pop() {
            #[cfg(test)]
            {
                self.functions.emission.array_scan_steps += 1;
            }
            let key = std::ptr::from_ref(expression).addr();
            if self
                .functions
                .emission
                .array_literal_reads
                .contains_key(&key)
            {
                continue;
            }
            let skip = matches!(
                expression.kind,
                ExpressionType::SizeofExpr(_)
                    | ExpressionType::SizeofType(_)
                    | ExpressionType::AlignofExpr(_)
                    | ExpressionType::AlignofType(_)
            );
            if done || skip {
                let mut reads = matches!(expression.kind, ExpressionType::CompoundLiteral { .. })
                    && self.array_typed(expression)
                    && !self.constant_object(self.expression_info(expression).ty);
                if !skip {
                    super::labels::expression_children(self.scratch, expression, |child| {
                        reads |= self
                            .functions
                            .emission
                            .array_literal_reads
                            .get(&std::ptr::from_ref(child).addr())
                            .copied()
                            .unwrap_or(false);
                    });
                }
                _ = self
                    .functions
                    .emission
                    .array_literal_reads
                    .insert(key, reads);
            } else {
                work.push((expression, true));
                super::labels::expression_children(self.scratch, expression, |child| {
                    work.push((child, false));
                });
            }
        }
        self.functions
            .emission
            .array_literal_reads
            .get(&std::ptr::from_ref(operand).addr())
            .copied()
            .unwrap_or(false)
    }

    /// Clang's `Expr::HasSideEffects`, syntactically: an assignment, an
    /// increment or decrement, a call or a volatile read: a volatile lvalue
    /// that is converted to its value, which an object named or reached
    /// through `*`, `[]`, `.` or `->` is, unless it is an array or the
    /// operand of `&`, or a member's structure.
    /// C99: §6.3.2.1 paragraph 2, p. 46; PDF p. 58; §5.1.2.3 paragraph 2,
    /// p. 13; PDF p. 25.
    pub(in crate::translation_phases::semantic_analysis) fn has_side_effects(
        &self,
        expression: &'tu Expression<'tu>,
    ) -> bool {
        self.side_effects(expression, EffectRules::Syntactic)
    }

    /// Clang's `Expr::HasSideEffects` itself, which its `__assume` and
    /// `__builtin_assume` ask: as [`Self::has_side_effects`], except that
    /// a call has none of its own when Clang declares the function it names
    /// `const` or `pure` ([`Self::clang_pure_callee`]); `_Generic` and
    /// `__builtin_choose_expr` have only their selected operand's; a
    /// statement expression has its statements' expressions' and its
    /// declarations' initializers'; `va_arg`, `va_start`, `va_end` and
    /// `va_copy` have one; and `sizeof`, `_Alignof`, `__builtin_offsetof`,
    /// `__builtin_types_compatible_p` and `_Countof` have none, whatever
    /// their operands. With `evaluation`, what evaluating the expression
    /// would run counts too, which Clang's predicate passes over: an `asm`
    /// statement, the size of a variable length array type that `sizeof` or
    /// `_Alignof` names, and a call of a builtin bcc knows but does not
    /// implement ([`Self::refused_builtin`]), which lowering would refuse.
    /// GNU extension: GCC manual, "Statement Exprs"; Clang's `Expr.cpp`.
    pub(in crate::translation_phases::semantic_analysis) fn clang_has_side_effects(
        &self,
        expression: &'tu Expression<'tu>,
        evaluation: bool,
    ) -> bool {
        self.side_effects(expression, EffectRules::Clang { evaluation })
    }

    pub(in crate::translation_phases::semantic_analysis) fn query_has_side_effects(
        &self,
        expression: &'tu Expression<'tu>,
    ) -> bool {
        if self.effects_pure(expression, super::super::EffectContext::Value) {
            return false;
        }
        self.side_effects(expression, EffectRules::Folding)
    }

    /// Whether Clang declares the function the callee `callee` names
    /// `const` or `pure`, through parentheses, `*` and `&`
    /// (`Expr::getReferencedDeclOfCallee`): one declared so, or a builtin
    /// Clang's tables mark ([`crate::builtins::clang_purity`]), a math
    /// function's only under `-fno-math-errno`, or `fma` where the C library
    /// never sets `errno` from it, which Clang takes a GNU environment's
    /// and Microsoft's C runtime to be (`Sema::AddKnownFunctionAttributes`).
    /// A call through a pointer object names no function.
    fn clang_pure_callee(&self, mut callee: &'tu Expression<'tu>) -> bool {
        use crate::builtins::ClangPurity;
        while let ExpressionType::Parenthesized { expression: inner }
        | ExpressionType::Unary {
            operator: UnaryOperator::Indirection | UnaryOperator::AddressOf,
            operand_expression: inner,
        } = callee.kind
        {
            callee = inner;
        }
        let ExpressionType::Identifier(_) = callee.kind else {
            return false;
        };
        let Some(binding) = self.expression_info(callee).binding else {
            return false;
        };
        if self
            .functions
            .emission
            .pure_functions
            .contains_key(&binding)
        {
            return true;
        }
        let data = self.bindings[binding];
        let spelling = self.context.string_cache.at(data.name.name);
        if data.kind != BindingKind::Function
            || !(data.origin.is_intrinsic()
                || (data.linkage == Linkage::External && self.library_builtin_name(spelling)))
        {
            return false;
        }
        match crate::builtins::clang_purity(spelling) {
            | Some(ClangPurity::Const | ClangPurity::Pure) => true,
            | Some(ClangPurity::ConstWithoutErrno) => {
                let configuration = self.context.configuration;
                configuration
                    .relaxes_floating_point(crate::configuration::RelaxedFloatingPoint::NoMathErrno)
                    || (matches!(
                        spelling.strip_prefix("__builtin_").unwrap_or(spelling),
                        "fma" | "fmaf" | "fmal"
                    ) && configuration.target().gnu_or_microsoft_c_runtime())
            },
            | None => false,
        }
    }

    /// Whether the callee `callee` names a builtin this compiler binds
    /// but does not implement (an opaque intrinsic), which lowering
    /// refuses to call.
    fn refused_builtin(&self, mut callee: &'tu Expression<'tu>) -> bool {
        while let ExpressionType::Parenthesized { expression: inner } = callee.kind {
            callee = inner;
        }
        matches!(callee.kind, ExpressionType::Identifier(_))
            && self.expression_info(callee).binding.is_some_and(|binding| {
                self.bindings[binding].origin == super::super::BindingOrigin::OpaqueIntrinsic
            })
    }

    fn side_effects(&self, expression: &'tu Expression<'tu>, rules: EffectRules) -> bool {
        let folding = rules == EffectRules::Folding;
        let clang = matches!(rules, EffectRules::Clang { .. });
        let mut work = ArenaVec::new_in(self.scratch);
        // Each expression, with whether its value is read if it is an
        // lvalue.
        work.push((expression, true));
        while let Some((expression, read)) = work.pop() {
            #[cfg(test)]
            self.review_step(4);
            let effect = match expression.kind {
                | ExpressionType::Call { .. }
                    if folding
                        && self.effects_pure(expression, super::super::EffectContext::Value) =>
                    false,
                | ExpressionType::Call {
                    function_expression,
                    arguments,
                } if clang => {
                    if !self.clang_pure_callee(function_expression)
                        || (rules == (EffectRules::Clang { evaluation: true })
                            && self.refused_builtin(function_expression))
                    {
                        return true;
                    }
                    work.push((function_expression, true));
                    work.extend(arguments.iter().map(|&argument| (argument, true)));
                    false
                },
                | ExpressionType::Builtin(syntax) if clang => match syntax.keyword {
                    | KeywordTokenType::BuiltinVaArg
                    | KeywordTokenType::BuiltinVaStart
                    | KeywordTokenType::BuiltinVaEnd
                    | KeywordTokenType::BuiltinVaCopy => true,
                    | KeywordTokenType::BuiltinOffsetof
                    | KeywordTokenType::BuiltinTypesCompatible => false,
                    | _ => {
                        match self.expression_info(expression).selected_expression {
                            | Some(selected) => work.push((selected, read)),
                            | None => super::labels::expression_children(
                                self.scratch,
                                expression,
                                |child| work.push((child, true)),
                            ),
                        }
                        false
                    },
                },
                | ExpressionType::Countof(_) if clang => false,
                | ExpressionType::SizeofType(_) | ExpressionType::AlignofType(_)
                    if rules == (EffectRules::Clang { evaluation: false }) =>
                    false,
                | ExpressionType::Call {
                    function_expression,
                    arguments,
                } if folding => {
                    let pure = self
                        .expression_info(function_expression)
                        .binding
                        .is_some_and(|b| self.functions.emission.pure_functions.contains_key(&b));
                    if !pure {
                        return true;
                    }
                    work.push((function_expression, true));
                    work.extend(arguments.iter().map(|&argument| (argument, true)));
                    false
                },
                | ExpressionType::Generic(_) | ExpressionType::Builtin(_)
                    if rules != EffectRules::Syntactic
                        && self
                            .expression_info(expression)
                            .selected_expression
                            .is_some() =>
                {
                    work.push((
                        self.expression_info(expression)
                            .selected_expression
                            .unwrap(),
                        read,
                    ));
                    false
                },
                | ExpressionType::StatementExpression(block) if rules != EffectRules::Syntactic => {
                    let mut statements = ArenaVec::new_in(self.scratch);
                    statements.push(block);
                    while let Some(statement) = statements.pop() {
                        let effects = match statement.kind {
                            | StatementType::Asm(_) | StatementType::MsAsm(_) =>
                                rules != (EffectRules::Clang { evaluation: false }),
                            | StatementType::Seh(_) => folding,
                            | _ => false,
                        };
                        if effects {
                            return true;
                        }
                        super::labels::statement_children(
                            self.scratch,
                            statement,
                            |step| match step {
                                | super::labels::Step::Enter(child) => statements.push(child),
                                | super::labels::Step::Expression(value) =>
                                    work.push((value, true)),
                                | _ => {},
                            },
                        );
                    }
                    false
                },
                | ExpressionType::Call { .. }
                | ExpressionType::StatementExpression(_)
                | ExpressionType::Binary {
                    operator:
                        BinaryOperator::Assignment
                        | BinaryOperator::MultiplicationAssignment
                        | BinaryOperator::DivisionAssignment
                        | BinaryOperator::ModuloAssignment
                        | BinaryOperator::AdditionAssignment
                        | BinaryOperator::SubtractionAssignment
                        | BinaryOperator::LeftShiftAssignment
                        | BinaryOperator::RightShiftAssignment
                        | BinaryOperator::BitwiseAndAssignment
                        | BinaryOperator::BitwiseXorAssignment
                        | BinaryOperator::BitwiseOrAssignment,
                    ..
                }
                | ExpressionType::Unary {
                    operator:
                        UnaryOperator::PreIncrement
                        | UnaryOperator::PreDecrement
                        | UnaryOperator::PostIncrement
                        | UnaryOperator::PostDecrement,
                    ..
                } => true,
                | ExpressionType::Identifier(_) => read && self.volatile_lvalue(expression),
                | ExpressionType::Parenthesized { expression: inner } => {
                    work.push((inner, read));
                    false
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } => {
                    work.push((operand_expression, false));
                    false
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    operand_expression: base_expression,
                }
                | ExpressionType::IndirectMember {
                    base_expression, ..
                } => {
                    work.push((base_expression, true));
                    read && self.volatile_lvalue(expression)
                },
                | ExpressionType::DirectMember {
                    base_expression, ..
                } => {
                    work.push((base_expression, false));
                    read && self.volatile_lvalue(expression)
                },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    work.push((left_expression, true));
                    work.push((right_expression, true));
                    read && self.volatile_lvalue(expression)
                },
                | ExpressionType::SizeofExpr(_) | ExpressionType::AlignofExpr(_) => false,
                | _ => {
                    super::labels::expression_children(self.scratch, expression, |child| {
                        work.push((child, true));
                    });
                    false
                },
            };
            if effect {
                return true;
            }
        }
        false
    }

    /// Whether lvalue `expression` has a volatile-qualified type that is
    /// not an array, whose value a read would load.
    fn volatile_lvalue(&self, expression: &'tu Expression<'tu>) -> bool {
        let ty = self.expression_info(expression).ty;
        ty.qualifiers.contains(TypeQualifiers::VOLATILE)
            && !matches!(
                self.types.nodes[ty.index],
                TypeKind::Array(..) | TypeKind::Function { .. }
            )
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Records the names [`Self::may_be_weak`] reads before the unit is
    /// analyzed, each with the output-token ordinal from which it is weak:
    /// those of `#pragma weak`, where it appears, and those that a
    /// declaration in `roots`, at file or block scope, declares `weak` or
    /// `weak_import` before any definition of the name, from the last token
    /// of its root (`ends` holds the ordinal past each root). Clang drops
    /// such an attribute after a definition (`checkNewAttributesAfterDef`),
    /// while the pragma also applies to an entity already defined. Block
    /// scopes are read only when the unit spells such an attribute.
    pub(in crate::translation_phases::semantic_analysis) fn record_weak_names(
        &mut self,
        roots: &[ExternalDeclaration<'tu>],
        ends: &[usize],
    ) {
        let mut first_pragma = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        for index in 0..self.context.weak_pragmas.len() {
            let (position, name, _) = self.context.weak_pragmas[index];
            self.weak_from(name, position, false);
            let first = first_pragma.entry(name).or_insert(position);
            *first = (*first).min(position);
        }
        // A weak alias is weak too.
        for index in 0..self.context.weak_alias_pragmas.len() {
            let pragma = self.context.weak_alias_pragmas[index];
            self.weak_from(pragma.name, pragma.position, false);
        }
        let blocks = ["weak", "__weak__", "weak_import", "__weak_import__"]
            .iter()
            .any(|name| self.context.string_cache.get_id_from_string(name).is_some());
        let mut defined = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        let mut declarations = ArenaVec::new_in(self.scratch);
        for (&root, &end) in roots.iter().zip(ends) {
            let position = end.saturating_sub(1);
            let (spec, declarators) = match root {
                | ExternalDeclaration::Declaration(declaration)
                | ExternalDeclaration::RecoveredDeclaration(declaration) => (
                    declaration.declaration_specifiers,
                    declaration.init_declarators.as_slice(),
                ),
                | ExternalDeclaration::FunctionDefinition(definition)
                | ExternalDeclaration::RecoveredFunctionDefinition(definition) => {
                    self.record_weak_name(
                        definition.declaration_specifiers,
                        definition.declarator,
                        &defined,
                        position,
                    );
                    if let Some(name) = definition.declarator.identifier() {
                        _ = defined.insert(name.name, ());
                        self.defined_before_weak_pragma(name.name, position, &first_pragma);
                        self.declared_before_weak_pragma(name.name, position, &first_pragma);
                    }
                    if blocks {
                        super::labels::block_declarations(
                            self.scratch,
                            definition.body,
                            |declaration| declarations.push(declaration),
                        );
                        for declaration in declarations.drain(..) {
                            for init in declaration.init_declarators.as_slice() {
                                self.record_weak_name(
                                    declaration.declaration_specifiers,
                                    init.declarator,
                                    &defined,
                                    position,
                                );
                            }
                        }
                    }
                    continue;
                },
                | ExternalDeclaration::Error(_) | ExternalDeclaration::Asm(_) => continue,
            };
            for init in declarators {
                self.record_weak_name(spec, init.declarator, &defined, position);
                if let Some(name) = init.declarator.identifier() {
                    self.declared_before_weak_pragma(name.name, position, &first_pragma);
                }
                if init.initializer.is_some()
                    && let Some(name) = init.declarator.identifier()
                {
                    _ = defined.insert(name.name, ());
                    self.defined_before_weak_pragma(name.name, position, &first_pragma);
                }
            }
        }
    }

    /// Records that a file-scope declaration of `name`, in the root whose
    /// last token is at `position`, comes before the first `#pragma weak`
    /// naming it.
    fn declared_before_weak_pragma(
        &mut self,
        name: StringCacheId,
        position: usize,
        first_pragma: &ArenaMap<'_, StringCacheId, usize>,
    ) {
        if first_pragma
            .get(&name)
            .is_some_and(|&first| position < first)
        {
            _ = self
                .functions
                .emission
                .declared_before_weak_pragma
                .insert(name, ());
        }
    }

    /// Records that `name`, defined by the root whose last token is at
    /// `position`, is defined before the first `#pragma weak` naming it.
    fn defined_before_weak_pragma(
        &mut self,
        name: StringCacheId,
        position: usize,
        first_pragma: &ArenaMap<'_, StringCacheId, usize>,
    ) {
        if first_pragma
            .get(&name)
            .is_some_and(|&first| position < first)
        {
            _ = self
                .functions
                .emission
                .defined_before_weak_pragma
                .insert(name, ());
        }
    }

    /// Records that `name` is weak from output-token ordinal `position`,
    /// unless it already is from an earlier one.
    fn weak_from(&mut self, name: StringCacheId, position: usize, imported: bool) {
        if !imported {
            let from = self
                .functions
                .emission
                .weak_values
                .entry(name)
                .or_insert(position);
            *from = (*from).min(position);
        }
        let from = self
            .functions
            .emission
            .weak_names
            .entry(name)
            .or_insert(position);
        *from = (*from).min(position);
    }

    /// Records the name `declarator` declares, from `position`, when its
    /// declaration writes `weak` or `weak_import` and no declaration in
    /// `defined` defined it.
    fn record_weak_name(
        &mut self,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
        defined: &ArenaMap<'_, StringCacheId, ()>,
        position: usize,
    ) {
        if !super::super::attributes::written_on(spec.extensions, declarator) {
            return;
        }
        let Some(name) = declarator.identifier() else {
            return;
        };
        if defined.contains_key(&name.name) {
            return;
        }
        let lists = self.declaration_attribute_lists(spec.extensions, Some(declarator));
        let mut weak = false;
        let mut imported = false;
        for list in lists {
            if !super::super::attributes::weak_spelling(list, self.context) {
                continue;
            }
            for (_, attribute) in super::super::attributes::known_names(list, self.context) {
                weak |= attribute == "weak";
                imported |= attribute == "weak_import";
            }
        }
        if weak || imported {
            self.weak_from(name.name, position, !weak);
        }
    }

    /// Keeps the initializer of `binding` when it is a `const`,
    /// non-volatile object, whose value Clang's evaluator may read.
    /// C99: §6.7.3 paragraph 3, p. 108; PDF p. 120.
    /// The initializer of the `const` non-volatile array or structure
    /// `binding`, if it has one.
    pub(in crate::translation_phases::semantic_analysis) fn constant_aggregate(
        &self,
        binding: usize,
    ) -> Option<&'tu Initializer<'tu>> {
        self.functions
            .emission
            .constant_aggregates
            .get(&binding)
            .copied()
    }

    /// The initializer of the `const` non-volatile scalar object `binding`,
    /// if it has one.
    pub(in crate::translation_phases::semantic_analysis) fn constant_scalar(
        &self,
        binding: usize,
    ) -> Option<&'tu Expression<'tu>> {
        self.functions
            .emission
            .constant_initializers
            .get(&binding)
            .copied()
    }

    pub(in crate::translation_phases::semantic_analysis) fn record_constant_initializer(
        &mut self,
        binding: usize,
        initializer: &'tu Initializer<'tu>,
    ) {
        let data = self.bindings[binding];
        if data.kind != BindingKind::Object {
            return;
        }
        // An enumeration is a scalar, whose value Clang's evaluator reads as
        // an integer's.
        if match self.types.nodes[data.ty.index] {
            | TypeKind::Array(..) => true,
            | TypeKind::Tag(tag) => self.types.tags[tag].kind != TagKind::Enum,
            | _ => false,
        } {
            if self.constant_object(data.ty) {
                _ = self
                    .functions
                    .emission
                    .constant_aggregates
                    .insert(binding, initializer);
            }
        } else if data.ty.qualifiers.contains(TypeQualifiers::CONST)
            && !data.ty.qualifiers.contains(TypeQualifiers::VOLATILE)
            && let InitializerType::AssignmentExpression(expression) = initializer.kind
        {
            _ = self
                .functions
                .emission
                .constant_initializers
                .insert(binding, expression);
        }
    }
}

/// The byte ranges of a `const` aggregate or compound literal, sorted and
/// disjoint, each with the index of the plan operation that stores it last
/// ([`Analyzer::plan_cover`]).
pub(super) type Cover<'s> = &'s [(u64, u64, usize)];

/// A memoized evaluator result and what it depended on: the depth of a
/// query that [`DEPTH`] cut short, and the weak horizon of one that read a
/// weak name ([`Analyzer::may_be_weak`]). It holds for a query at least as
/// deep at the same horizon; another query computes it again, so a fold
/// does not depend on which query came first.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct Memo<T> {
    value:   T,
    cut:     Option<u32>,
    horizon: Option<usize>,
}

/// A value Clang's evaluator computed.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum Value {
    Integer(Integer),
    /// The address of an entity with a byte offset.
    Address(usize, i128),
    /// A pointer to element `offset` of a string literal.
    String(StringTokenType, i128),
    /// A pointer to element `offset` of a string literal converted to
    /// another pointer type, which the evaluator no longer reads through.
    CastString(StringTokenType, i128),
    Floating(Floating),
    /// A decimal floating value (C23 §6.2.5 paragraph 13, p. 39; PDF
    /// p. 52).
    Decimal(crate::decimal_float::Decimal),
    /// A converted floating or a void value, which only matters as
    /// evaluated.
    Other,
}

impl Value {
    /// The truth of a scalar value, if known.
    pub(in crate::translation_phases::semantic_analysis) fn truth(self) -> Option<bool> {
        match self {
            | Self::Integer(integer) => Some(!integer.is_zero()),
            | Self::Address(..) | Self::String(..) | Self::CastString(..) => Some(true),
            | Self::Floating(floating) => Some(floating.truth()),
            // A NaN is nonzero (C23 §6.3.1.2 paragraph 1, p. 47; PDF p. 60).
            | Self::Decimal(decimal) => Some(!decimal.is_zero()),
            | Self::Other => None,
        }
    }
}

/// Whether `value` is a NaN.
fn not_a_number(value: LongDouble) -> bool {
    value
        .x87_parts()
        .is_some_and(|(_, exponent, mantissa)| exponent == 0x7FFF && mantissa & !(1 << 63) != 0)
}

/// The integer a real floating value converts to, truncated toward zero:
/// none when it does not fit, which is undefined.
/// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
pub(in crate::translation_phases::semantic_analysis) fn floating_integer(
    wide: &WideIntegers<'_>,
    value: Floating,
    bits: u32,
    signed: bool,
) -> Option<Integer> {
    let (negative, exponent, mantissa) = value.real.x87_parts()?;
    if exponent == 0x7FFF {
        return None;
    }
    // The x87 significand holds its integer bit: value = m * 2^(e - 16383 -
    // 63).
    let shift = i32::from(exponent) - 16383 - 63;
    if bits > 128 {
        return wide.truncated(negative, u128::from(mantissa), shift, bits, signed);
    }
    let magnitude = if mantissa == 0 || shift <= -64 {
        0
    } else if shift < 0 {
        u128::from(mantissa >> (-shift))
    } else if shift <= 64 {
        u128::from(mantissa) << shift
    } else {
        return None;
    };
    let limit = if signed {
        (1_u128 << (bits - 1)) - u128::from(!negative)
    } else if negative {
        0
    } else {
        u128::MAX >> (128 - bits)
    };
    if magnitude > limit {
        return None;
    }
    let magnitude = i128::try_from(magnitude).ok()?;
    Some(Integer::int(if negative { -magnitude } else { magnitude }).cast(bits, signed))
}

/// One step from a named object to the subobject an expression designates,
/// in [`Analyzer::object_place`].
#[derive(Clone, Copy)]
enum Step<'tu> {
    /// An array element at the index this expression evaluates to.
    Index(&'tu Expression<'tu>),
    /// The first element of an array (`*array`).
    First,
    Member(StringCacheId),
}

/// What the last operation of an initializer plan covering a subobject
/// put there, in [`Analyzer::object_value`].
#[derive(Clone, Copy)]
#[cfg_attr(
    target_pointer_width = "32",
    expect(
        variant_size_differences,
        reason = "A string element's value is wide; with 32-bit pointers the others are small."
    )
)]
enum Read<'tu> {
    Zero,
    Value(&'tu Expression<'tu>),
    /// An element of a string literal.
    String(StringTokenType, i128),
}

/// The number of `units` from index `start` before the first null one or
/// the terminator after them: none when `start` is past the terminator.
fn units_to_null(units: impl Iterator<Item = u32>, start: usize) -> Option<usize> {
    let mut count = 0;
    for (index, unit) in units.enumerate() {
        if index >= start && unit == 0 {
            return Some(index - start);
        }
        count = index + 1;
    }
    count.checked_sub(start)
}

fn unparenthesized<'tu>(mut expression: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
    while let ExpressionType::Parenthesized { expression: inner } = expression.kind {
        expression = inner;
    }
    expression
}

/// The count bit builtin `operation` gives for `value` converted to its
/// `bits`-wide operand type, as Clang's evaluator computes it: none for
/// `__builtin_clz` and `__builtin_ctz` of zero, which are undefined.
/// GNU extension: GCC manual, "Other Builtins".
fn bit_count(operation: BitOperation, value: Integer, bits: u32) -> Option<i128> {
    let mask = if bits >= 128 {
        u128::MAX
    } else {
        (1_u128 << bits) - 1
    };
    let raw = (value.value as u128) & mask;
    let leading = |pattern: u128| i128::from(pattern.leading_zeros()) - i128::from(128 - bits);
    Some(match operation {
        | BitOperation::Clz if raw != 0 => leading(raw),
        | BitOperation::Ctz if raw != 0 => i128::from(raw.trailing_zeros()),
        | BitOperation::Clz | BitOperation::Ctz => return None,
        | BitOperation::Popcount => i128::from(raw.count_ones()),
        | BitOperation::Parity => i128::from(raw.count_ones() % 2),
        | BitOperation::Ffs if raw == 0 => 0,
        | BitOperation::Ffs => i128::from(raw.trailing_zeros()) + 1,
        | BitOperation::Clrsb => {
            let negative = (raw >> (bits - 1)) & 1 == 1;
            leading(if negative { !raw & mask } else { raw }) - 1
        },
    })
}
