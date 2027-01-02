//! What Clang's constant evaluation makes of an integer expression in C,
//! asked by every check whose warning depends on a value: one answer
//! ([`ClangConstant`]) for each of the two ways Clang asks.
//!
//! - [`Analyzer::clang_integer_constant`] is `Expr::getIntegerConstantExpr`:
//!   `CheckICE` decides from the syntax whether the expression is an integer
//!   constant expression, evaluating only the builtin calls and the `?:` whose
//!   condition is `__builtin_constant_p(...)` that it takes by value
//!   (`CheckEvalInICE`); the value is then evaluated in a constant context. The
//!   int-to-floating constant check, a shift count, a divisor and the constant
//!   of a tautological comparison ask this.
//! - [`Analyzer::clang_folded`] is `Expr::EvaluateAsRValue` outside a constant
//!   context, ignoring side effects, as `TryGetExprRange` and the implicit
//!   conversion walk evaluate an operand.
//!
//! Each answer is a value bcc has established, a value Clang finds that bcc
//! cannot ([`ClangConstant::Unknown`]: a check then stays silent), or no
//! constant at all. The checks ask through two questions:
//! [`Analyzer::value_unknown`] for a check that needs a value to warn, and
//! [`Analyzer::known_value`] for one that needs a value to stay quiet.
//!
//! C99: §6.6, pp. 95-96; PDF pp. 107-108. GNU extension: GCC manual, "Other
//! Builtins", `__builtin_constant_p`.

use super::{
    Analyzer,
    ArrayBound,
    BindingKind,
    BindingOrigin,
    ExpressionInfo,
    Integer,
    emission::Value,
    expressions::ConstantFolding,
    types::{
        TypeId,
        TypeKind,
    },
};
use crate::{
    builtins::BuiltinId,
    configuration::CStandard,
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::{
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
            },
            syntax::{
                BinaryOperator as B,
                Expression,
                ExpressionType as E,
                StorageClass,
                UnaryOperator as U,
            },
        },
        preprocessing::KeywordTokenType,
    },
    util::bump::ArenaVec,
};

/// The deepest derivation chain (pointers, arrays, functions) on which
/// Clang's fold of a variably modified type is measured (the declarator
/// table of `scripts/clang_constant_table.py`); a deeper declarator keeps
/// `main`'s rules ([`Analyzer::unmeasured_declarator`]).
const FOLDED_DEPTH: usize = 4;

/// What Clang's evaluation finds for an integer expression.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ClangConstant {
    /// The value Clang finds, which bcc has established.
    Value(Integer),
    /// A value Clang finds that bcc cannot establish (a builtin bcc does not
    /// fold, as `__builtin_object_size`): a check asking for it stays
    /// silent.
    Unknown,
    /// No value: Clang's evaluation fails or `CheckICE` refuses it.
    None,
}

impl ClangConstant {
    /// The value, when bcc knows it.
    pub(super) const fn value(self) -> Option<Integer> {
        match self {
            | Self::Value(value) => Some(value),
            | Self::Unknown | Self::None => None,
        }
    }

    /// Whether Clang finds a value, known to bcc or not.
    pub(super) const fn is_constant(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// `CheckICE`'s verdict (`ICEKind`), and whether bcc can tell it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Ice {
    /// `IK_ICE`.
    Constant,
    /// `IK_ICEIfUnevaluated`: a constant only where it is not evaluated, as
    /// a comma or a quotient by zero.
    IfUnevaluated,
    /// `IK_NotICE`.
    Not,
    /// An evaluation `CheckEvalInICE` makes succeeds to Clang, but bcc does
    /// not find its value.
    Unknown,
}

impl Ice {
    /// `Worst` of two operands' verdicts: an unknown one beats only a
    /// constant, since a refusal decides whatever the unknown value is.
    fn worst(self, other: Self) -> Self {
        let rank = |ice| match ice {
            | Self::Constant => 0,
            | Self::Unknown => 1,
            | Self::IfUnevaluated => 2,
            | Self::Not => 3,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Clang's `Expr::getIntegerConstantExpr` of `e` in C: `CheckICE`, then
    /// the value evaluated in a constant context, where
    /// `__builtin_constant_p` of an operand that does not fold is 0, as bcc's
    /// semantic value has it. A signed overflow or an oversized shift stays
    /// an integer constant expression, with the value Clang folds; a
    /// quotient by zero, a comma or a read of an object that is not an
    /// enumerator or a C23 `constexpr` one is none.
    /// C99: §6.6 paragraphs 3, 4 and 6, p. 95; PDF p. 107.
    pub(super) fn clang_integer_constant(&mut self, e: &'tu Expression<'tu>) -> ClangConstant {
        match self.clang_ice(e) {
            | Ice::Constant => match self
                .constant_context_value(e)
                .or_else(|| self.clang_constant_fold(e))
            {
                | Some(value) => ClangConstant::Value(value),
                | None => ClangConstant::Unknown,
            },
            | Ice::Unknown => ClangConstant::Unknown,
            | Ice::IfUnevaluated | Ice::Not => ClangConstant::None,
        }
    }

    /// Clang's `EvaluateAsRValue` of the integer operand `info` outside a
    /// constant context, ignoring side effects (a comma's left operand), as
    /// `TryGetExprRange` and the implicit conversion walk evaluate: bcc's
    /// folded value, else its evaluation. A `__builtin_constant_p` answer
    /// bcc folds is no value to Clang's evaluator here, nor is an operation
    /// bcc finds undefined (`__builtin_abs(INT_MIN)`), which fails Clang's
    /// evaluation too. An operand Clang may fold that bcc cannot is
    /// unknown.
    pub(super) fn clang_folded(&mut self, info: ExpressionInfo<'tu>) -> ClangConstant {
        // Only a value bcc folded is asked whether it rests on a query, so a
        // deep operand without one stays linear.
        if let Some(value) = info.integer
            && !info.runtime_query
            && !info.late_query
            && !self.unfolded_query(info.expression)
        {
            return ClangConstant::Value(value);
        }
        if !self.may_fold(info.expression) {
            return ClangConstant::None;
        }
        match self.evaluate_ignoring_side_effects(info.expression) {
            | Some(Value::Integer(value)) => ClangConstant::Value(value),
            | Some(_) => ClangConstant::None,
            | None if self.evaluation_refused(info.expression, false) => ClangConstant::None,
            | None => ClangConstant::Unknown,
        }
    }

    /// Clang's fold of `e` where C asks for an integer constant expression
    /// and `e` is none (`Sema::VerifyIntegerConstantExpression`): its value
    /// as `EvaluateAsRValue` computes it, which reads a `const` object that
    /// is not `volatile` and whose initializer is constant, but not one
    /// whose evaluation has a side effect. Under GCC's rules, and outside
    /// the compiler identities, nothing is folded.
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(super) fn clang_constant_fold(&mut self, e: &'tu Expression<'tu>) -> Option<Integer> {
        _ = self.integer_type(self.expression_info(e).ty)?;
        match self.clang_constant_fold_value(e)? {
            | Value::Integer(value) => Some(value),
            | _ => None,
        }
    }

    /// Whether Clang takes `e` for an integer constant expression
    /// ([`Self::clang_ice`]): a builtin call reading `const`
    /// objects is one (`CheckEvalInICE`), which Clang folds with no report.
    pub(super) fn clang_ice_value(&mut self, e: &'tu Expression<'tu>) -> bool {
        self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
            && self.context.configuration.folds_exceptional_constants()
            && self.clang_ice(e) == Ice::Constant
    }

    /// [`Self::clang_constant_fold`] of an expression of any type: its
    /// value as Clang's evaluator computes it in a constant context.
    /// [`Self::clang_constant_fold`] where Clang folds an array bound: an
    /// evaluation that met an operation C leaves undefined is refused
    /// (`1 << 32`, a minimum over -1 read from `const` objects), as Clang's
    /// bound keeps a variable length array, measured on Clang 23.
    /// C99: §6.5 paragraph 5, p. 67; PDF p. 79.
    pub(super) fn clang_bound_fold(&mut self, e: &'tu Expression<'tu>) -> Option<Integer> {
        let outer = std::mem::replace(&mut self.functions.emission.fold_undefined, false);
        let value = self.clang_constant_fold(e);
        let undefined = std::mem::replace(&mut self.functions.emission.fold_undefined, outer);
        value.filter(|_| !undefined)
    }

    /// [`Self::clang_constant_fold_value`], refused where the evaluation
    /// reads an automatic object and meets an operation C leaves undefined,
    /// which Clang reports (`-Winteger-overflow`) and bcc does not, as
    /// measured on Clang 23. C99: §6.5 paragraph 5, p. 67; PDF p. 79.
    pub(super) fn clang_defined_fold_value(&mut self, e: &'tu Expression<'tu>) -> Option<Value> {
        if !self.reads_automatic_object(e) {
            return self.clang_constant_fold_value(e);
        }
        let outer = std::mem::replace(&mut self.functions.emission.fold_undefined, false);
        let value = self.clang_constant_fold_value(e);
        let undefined = std::mem::replace(&mut self.functions.emission.fold_undefined, outer);
        value.filter(|_| !undefined)
    }

    pub(super) fn clang_constant_fold_value(&mut self, e: &'tu Expression<'tu>) -> Option<Value> {
        if !self.context.configuration.folds_exceptional_constants()
            || self.context.configuration.compiler_identity().rules()
                != crate::configuration::RuleSet::Clang
        {
            return None;
        }
        self.evaluate_constant_fold(e)
    }

    /// Where Clang reports folding `e`, no integer constant expression, to a
    /// constant: the first read its evaluation notes (an object of a type
    /// other than an integer or enumeration, or a member or element), in
    /// evaluation order, else `e` itself
    /// (`Sema::VerifyIntegerConstantExpression` takes a single
    /// `note_invalid_subexpr_in_const_expr` as the location).
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(super) fn clang_fold_site(&self, e: &'tu Expression<'tu>) -> SourceVectors {
        self.clang_fold_note(e).unwrap_or(e.source_vectors)
    }

    /// The first read Clang's evaluation of `e` notes, if any: an object
    /// of a type other than an integer or enumeration, or a member or an
    /// element ([`Self::clang_fold_site`]). Clang reports a fold where its
    /// evaluation notes one, even of an integer constant expression.
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(super) fn clang_fold_note(&self, e: &'tu Expression<'tu>) -> Option<SourceVectors> {
        let mut work = ArenaVec::new_in(self.scratch);
        // The root's own read of an object, an element or a member notes
        // nothing, as measured on Clang 23 (`(s[1])` is reported where the
        // root begins, `(s[1] + s[2])` at the element); the reads inside it
        // may. An atomic object's read notes as a non-integer one's.
        let mut root = e;
        while let E::Parenthesized { expression } = root.kind {
            root = expression;
        }
        if matches!(
            root.kind,
            E::DirectMember { .. }
                | E::IndirectMember { .. }
                | E::Binary {
                    operator: B::Subscript,
                    ..
                }
        ) {
            let mut parts = ArenaVec::new_in(self.scratch);
            self.place_reads(root, &mut parts);
            work.extend(parts.iter().map(|&part| (part, None)));
        } else if !matches!(root.kind, E::Identifier(_)) {
            work.push((e, None));
        }
        self.notes_in(work)
    }

    /// The first read [`Self::clang_fold_note`] finds in `work`, each item an
    /// operand and where the parentheses around it begin: Clang converts the
    /// parenthesized operand, so a read is noted there.
    fn notes_in(
        &self,
        mut work: ArenaVec<'_, (&'tu Expression<'tu>, Option<SourceVectors>)>,
    ) -> Option<SourceVectors> {
        while let Some((e, paren)) = work.pop() {
            let site = paren.unwrap_or(e.source_vectors);
            // A query, and a `?:` on one, is evaluated apart, noting nothing
            // (`FoldConstant`).
            if self.constant_query_call(e) {
                continue;
            }
            match e.kind {
                | E::Conditional(c) if self.constant_query_condition(c.condition_expression) => {},
                | E::Parenthesized { expression } => work.push((expression, Some(site))),
                | E::Identifier(_) => {
                    let info = self.expression_info(e);
                    if info
                        .binding
                        .is_some_and(|binding| self.bindings[binding].kind == BindingKind::Object)
                        && !matches!(
                            self.types.nodes[self.types.non_atomic(info.ty).index],
                            TypeKind::Array(..)
                        )
                        && (self.integer_type(info.ty).is_none()
                            || matches!(self.types.nodes[info.ty.index], TypeKind::Atomic(_)))
                    {
                        return Some(site);
                    }
                },
                // Designating the place reads first (a pointer, an index);
                // then reading it notes a declared object's element or
                // member, but not a compound literal's or a string's.
                | E::DirectMember { .. }
                | E::IndirectMember { .. }
                | E::Binary {
                    operator: B::Subscript,
                    ..
                } => {
                    let mut parts = ArenaVec::new_in(self.scratch);
                    self.place_reads(e, &mut parts);
                    for &part in parts.iter().rev() {
                        let mut inner = ArenaVec::new_in(self.scratch);
                        inner.push((part, None));
                        if let Some(note) = self.notes_in(inner) {
                            return Some(note);
                        }
                    }
                    if self.declared_place(e) {
                        return Some(site);
                    }
                },
                // An address, or an operand not evaluated, reads nothing.
                | E::Unary {
                    operator: U::AddressOf,
                    ..
                }
                | E::SizeofExpr(_)
                | E::AlignofExpr(_) => {},
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push((operand_expression, None)),
                | E::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } => {
                    // A comparison of real floating values evaluates its
                    // right operand first (`EvaluateComparisonBinaryOperator`).
                    if matches!(
                        operator,
                        B::Equal
                            | B::NotEqual
                            | B::LessThan
                            | B::LessThanOrEqual
                            | B::GreaterThan
                            | B::GreaterThanOrEqual
                    ) && self
                        .float_semantics(self.expression_info(left_expression).ty)
                        .is_some()
                        && self
                            .float_semantics(self.expression_info(right_expression).ty)
                            .is_some()
                    {
                        work.push((left_expression, None));
                        work.push((right_expression, None));
                    } else {
                        work.push((right_expression, None));
                        work.push((left_expression, None));
                    }
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push((c.else_expression, None));
                    work.push((c.then_expression, None));
                    work.push((c.condition_expression, None));
                },
                // `strlen` reads the string its argument points to: a
                // literal's characters are no object, any other's are.
                | E::Call {
                    function_expression,
                    arguments,
                } if self.builtin_callee(function_expression) == Some(BuiltinId::LibraryStrlen) =>
                    if let Some(&argument) = arguments.first()
                        && !matches!(
                            Self::without_parentheses(argument).kind,
                            E::StringLiteral(_)
                        )
                    {
                        return Some(argument.source_vectors);
                    },
                | E::Call { arguments, .. } =>
                    work.extend(arguments.iter().rev().map(|&argument| (argument, None))),
                | _ => {},
            }
        }
        None
    }

    /// The type `ty`, a variably modified type that a declaration at `site`
    /// declares, as Clang leaves it: where Clang folds such a type
    /// (`Sema::tryToFixVariablyModifiedVarType`), folded whole with a warning
    /// at `site`, or unchanged, variable length; `attempt` says whether the
    /// declaration is such a place. A declarator deeper than the measured
    /// shapes deferred no bound ([`Self::main_array_bound`]), so its type
    /// stays as `main` left it.
    /// C99: §6.7.5.2 paragraphs 2 and 4, pp. 116-117; PDF pp. 128-129;
    /// §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(super) fn clang_fix_type(
        &mut self,
        ty: TypeId,
        attempt: bool,
        site: SourceVectors,
    ) -> TypeId {
        if self.deferred_bounds.is_empty() || !self.types.variably_modified(ty) {
            return ty;
        }
        if !attempt {
            return ty;
        }
        match self.clang_fixed_type(ty, site) {
            | Some(fixed) => {
                self.error(super::SemanticErrorKind::FoldedArrayBound, site, None, None);
                fixed
            },
            | None => ty,
        }
    }

    /// [`Self::clang_fix_type`] of the type `ty` that declarator `d` declares
    /// with specifiers `s`, `initialized` or not: Clang folds the variably
    /// modified type of an object with linkage, and a variable length array
    /// of static storage or with an initializer (`CheckVariableDeclarationType`
    /// and the initialization of an array), and a file-scope typedef's;
    /// never a function's.
    /// C99: §6.7.5.2 paragraph 2, p. 116; PDF p. 128; §6.7.8 paragraph 3,
    /// p. 125; PDF p. 137.
    pub(super) fn declared_fold(
        &mut self,
        d: Declarator<'tu>,
        s: DeclarationSpecifiers<'tu>,
        initialized: bool,
        ty: TypeId,
    ) -> TypeId {
        if self.deferred_bounds.is_empty()
            || super::functions::function_derivation(d, self.scratch).is_some()
        {
            return ty;
        }
        let storage = s.storage_class;
        let attempt = if storage == Some(StorageClass::Typedef) {
            self.scope == 0
        } else {
            let linkage = self.scope == 0 || storage == Some(StorageClass::Extern);
            let global = linkage || storage == Some(StorageClass::Static);
            linkage || (self.clang_variable_array(ty) && (global || initialized))
        };
        let site = d
            .identifier()
            .map_or(d.source_vectors, |name| name.source_vectors);
        let attempt = attempt && self.declarator_writes_bounds(Some(d), ty);
        self.clang_fix_type(ty, attempt, site)
    }

    /// Clang's `TryToFixInvalidVariablyModifiedType`: through pointers, each
    /// variable length array's bound folded, its element's too where that is
    /// variably modified; any other derivation (an array of constant size, a
    /// function) leaves no value. A negative or unevaluated bound has none
    /// ([`Self::deferred_bounds`]).
    fn clang_fixed_type(&mut self, ty: TypeId, site: SourceVectors) -> Option<TypeId> {
        let kind = match self.types.nodes[ty.index] {
            | TypeKind::Pointer(pointee) =>
                TypeKind::Pointer(self.clang_fixed_type(pointee, site)?),
            // An array whose element has no constant size is variable
            // length to Clang too (`BuildArrayType`), its own size constant.
            | TypeKind::Array(element, bound @ ArrayBound::Constant(_))
                if self.clang_variable_array(element) =>
                TypeKind::Array(self.clang_fixed_type(element, site)?, bound),
            | TypeKind::Array(element, ArrayBound::Variable(index)) => {
                let bound = self.types.runtime_bounds[index];
                let deferred = *self
                    .deferred_bounds
                    .get(&std::ptr::from_ref(bound).addr())?;
                let element = if self.types.variably_modified(element) {
                    self.clang_fixed_type(element, site)?
                } else {
                    element
                };
                if !self.validate_array_size(element, i128::from(deferred.size), site) {
                    return None;
                }
                TypeKind::Array(element, ArrayBound::Constant(deferred.size))
            },
            | _ => return None,
        };
        Some(TypeId {
            index: self.types.intern(kind).index,
            ..ty
        })
    }

    /// Whether Clang's rules with compiler extensions decide declarators:
    /// a bound reading a `const` object stays variable length until its
    /// declaration folds its type ([`Self::clang_fix_type`]).
    pub(super) fn clang_declarator_rules(&self) -> bool {
        self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
            && self.context.configuration.folds_exceptional_constants()
    }

    /// Whether declarator `d` over `base` lies outside the shapes Clang's
    /// fold of a variably modified type is measured on: more than
    /// [`FOLDED_DEPTH`] pointer, array and function derivations, the base
    /// type's own counted (a typedef name for a pointer to a function
    /// counts two). Such a declarator keeps `main`'s rules unchanged
    /// ([`Self::main_array_bound`]).
    /// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
    pub(super) fn unmeasured_declarator(&mut self, d: Declarator<'tu>, base: TypeId) -> bool {
        if !self.clang_declarator_rules() {
            return false;
        }
        // A declarator with no array has no bound to analyze.
        let DeclaratorSuffix { array, depth } = self.declarator_suffix(d);
        array
            && (depth > FOLDED_DEPTH
                || depth + self.derivation_depth_up_to(base, FOLDED_DEPTH + 1) > FOLDED_DEPTH)
    }

    /// The derivations of `d` and of the declarators nested in its
    /// parentheses. Each nesting level asks again as the analyzer reaches
    /// it, so what lies inside each `( declarator )` is kept
    /// ([`Analyzer::declarator_suffixes`]) and the levels of one
    /// declarator are walked once in all.
    fn declarator_suffix(&mut self, d: Declarator<'tu>) -> DeclaratorSuffix {
        let mut levels = ArenaVec::new_in(self.scratch);
        let mut inside = DeclaratorSuffix::default();
        let mut declarator = Some(d);
        while let Some(d) = declarator {
            declarator = None;
            let mut own = DeclaratorSuffix {
                array: false,
                depth: d.pointer.levels.as_slice().len(),
            };
            let mut nested = None;
            for direct in d.kind {
                match direct {
                    | DirectDeclarator::Array { .. } => {
                        own.array = true;
                        own.depth += 1;
                    },
                    | DirectDeclarator::Function { .. }
                    | DirectDeclarator::KAndRStyleFunction { .. } => own.depth += 1,
                    | DirectDeclarator::Parenthesized(inner) => nested = Some(*inner),
                    | _ => {},
                }
            }
            levels.push((own, nested));
            if let Some(inner) = nested {
                match self
                    .declarator_suffixes
                    .get(&std::ptr::from_ref(inner).addr())
                {
                    | Some(&known) => inside = known,
                    | None => declarator = Some(inner.declarator),
                }
            }
        }
        for (own, nested) in levels.into_iter().rev() {
            if let Some(inner) = nested {
                _ = self
                    .declarator_suffixes
                    .entry(std::ptr::from_ref(inner).addr())
                    .or_insert(inside);
            }
            inside = DeclaratorSuffix {
                array: own.array || inside.array,
                depth: own.depth + inside.depth,
            };
        }
        inside
    }

    /// `main`'s decision for the bound `expression` of value `value`
    /// written in declarator `source`, kept unchanged for a declarator
    /// outside the measured shapes ([`Self::unmeasured_declarator`]): Clang
    /// rules fold an exceptional value, or one with no integer, in every
    /// scope with a warning; a folded address or comma folds where the
    /// declaration asks (`fold_bounds`), else the array is variable length.
    /// C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129; §6.6
    /// paragraph 10, p. 96; PDF p. 108.
    pub(super) fn main_array_bound(
        &mut self,
        mut value: Option<Integer>,
        info: ExpressionInfo<'tu>,
        expression: &'tu Expression<'tu>,
        source: SourceVectors,
        fold_bounds: bool,
    ) -> Option<Integer> {
        if value.is_some()
            && (info.folding.exceptional()
                || (info.integer.is_none()
                    && self.context.configuration.folds_exceptional_constants()))
            && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang
        {
            // Clang folds these in every scope, as a warning says.
            self.error(
                super::SemanticErrorKind::FoldedArrayBound,
                source,
                None,
                None,
            );
        } else if value.is_some()
            && !info.ice
            && (info.folded_address() || self.clang_folds_comma(expression))
        {
            if fold_bounds {
                self.error(
                    super::SemanticErrorKind::FoldedArrayBound,
                    source,
                    None,
                    None,
                );
            } else {
                value = None;
            }
        }
        value
    }

    /// Whether `e` reads an object of automatic storage duration.
    pub(super) fn reads_automatic_object(&self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Identifier(_) => {
                    if self.expression_info(e).binding.is_some_and(|binding| {
                        self.bindings[binding].kind == BindingKind::Object
                            && self.bindings[binding].duration == super::Duration::Automatic
                    }) {
                        return true;
                    }
                },
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::DirectMember {
                    base_expression, ..
                }
                | E::IndirectMember {
                    base_expression, ..
                } => work.push(base_expression),
                | E::Call { arguments, .. } => work.extend(arguments.iter().copied()),
                | _ => {},
            }
        }
        false
    }

    /// Whether `e` reads an object whose declaration reported an error
    /// ([`Self::erred_bindings`]).
    pub(super) fn reads_erred_binding(&self, e: &'tu Expression<'tu>) -> bool {
        if self.erred_bindings.is_empty() {
            return false;
        }
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Identifier(_) => {
                    if self
                        .expression_info(e)
                        .binding
                        .is_some_and(|binding| self.erred_bindings.contains(&binding))
                    {
                        return true;
                    }
                },
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::DirectMember {
                    base_expression, ..
                }
                | E::IndirectMember {
                    base_expression, ..
                } => work.push(base_expression),
                | E::Call { arguments, .. } => work.extend(arguments.iter().copied()),
                | _ => {},
            }
        }
        false
    }

    /// Whether `ty` is an array of no constant size, Clang's variable length
    /// array: its bound is no constant, or its element is such an array.
    /// C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129.
    pub(super) fn clang_variable_array(&self, mut ty: TypeId) -> bool {
        loop {
            match self.types.nodes[ty.index] {
                | TypeKind::Array(_, ArrayBound::Variable(_)) => return true,
                | TypeKind::Array(element, _) => ty = element,
                | _ => return false,
            }
        }
    }

    /// Whether the variably modified part of `ty`, which declarator `d`
    /// derives from its specifiers' type, is the declarator's own: Clang's
    /// fold does not look through a typedef name or `typeof` (type sugar),
    /// so a variable length array they name stays one, as measured on Clang
    /// 23.
    /// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
    pub(super) fn declarator_writes_bounds(&self, d: Option<Declarator<'tu>>, ty: TypeId) -> bool {
        let mut depth = 0;
        let mut level = d;
        while let Some(declarator) = level {
            depth += declarator.pointer.levels.len();
            level = None;
            for direct in declarator.kind {
                match *direct {
                    | DirectDeclarator::Array { .. }
                    | DirectDeclarator::Function { .. }
                    | DirectDeclarator::KAndRStyleFunction { .. } => depth += 1,
                    | DirectDeclarator::Parenthesized(p) => level = Some(p.declarator),
                    | _ => {},
                }
            }
        }
        let mut base = ty;
        for _ in 0..depth {
            base = match self.types.nodes[base.index] {
                | TypeKind::Pointer(next) | TypeKind::Array(next, _) => next,
                | TypeKind::Function { result, .. } => result,
                | _ => return false,
            };
        }
        !self.types.variably_modified(base)
    }

    /// Whether Clang's generated code has the value of the array bound
    /// `e`, which its evaluator folds, as a constant, so that the array's
    /// size is one: optimizing, LLVM folds the reads of `const` objects;
    /// at `-O0`, Clang's code generation emits a `const` object's name as
    /// its value (`CodeGenFunction::tryEmitAsConstant`) and folds a member
    /// of integer type whole (`ScalarExprEmitter::VisitMemberExpr`), and
    /// the operators over such operands fold as they are built, while a
    /// subscript, an indirection, a compound literal or a string's element
    /// stays a load, as measured on Clang 23. A member is folded only where
    /// Clang's evaluator folds the bound (`folded`), which the member's own
    /// fold then is.
    /// C99: §6.7.5.2 paragraph 4, pp. 116-117; PDF pp. 128-129.
    pub(super) fn clang_code_constant(&mut self, e: &'tu Expression<'tu>, folded: bool) -> bool {
        if self.context.configuration.optimization().0 {
            return true;
        }
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            let info = self.expression_info(e);
            if info.ice && info.integer.is_some() {
                continue;
            }
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Identifier(_) => {
                    // A `const` object Clang emits as its value only where
                    // its initializer is a constant: one of static storage
                    // must be, and an automatic one is where Clang's
                    // evaluator folds it, without side effects (not `const
                    // int q = (argc, 3);`).
                    let Some(binding) = info.binding else {
                        return false;
                    };
                    let data = self.bindings[binding];
                    let constant = data.kind == BindingKind::Object
                        && self.constant_object(data.ty)
                        && match data.duration {
                            | super::Duration::Static => true,
                            | super::Duration::Automatic => self
                                .constant_initializer(binding)
                                .is_some_and(|init| self.clang_constant_fold_value(init).is_some()),
                            | _ => false,
                        };
                    if !constant {
                        return false;
                    }
                },
                | E::DirectMember { .. } | E::IndirectMember { .. } =>
                    if !folded || self.integer_type(info.ty).is_none() {
                        return false;
                    },
                | E::Unary {
                    operator: U::AddressOf,
                    ..
                }
                | E::SizeofExpr(_)
                | E::SizeofType(_)
                | E::AlignofExpr(_)
                | E::AlignofType(_)
                | E::Constant(_)
                | E::Boolean(_) => {},
                | E::Unary {
                    operator: U::Plus | U::Minus | U::BitwiseNot | U::LogicalNot | U::Extension,
                    operand_expression,
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    operator: B::Comma,
                    right_expression,
                    ..
                } => work.push(right_expression),
                | E::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } if operator != B::Subscript => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Conditional(c) => {
                    work.push(c.condition_expression);
                    match self.expression_info(c.condition_expression).integer {
                        | Some(truth) if truth.is_zero() => work.push(c.else_expression),
                        | Some(_) => work.push(c.then_expression),
                        | None => {
                            work.push(c.then_expression);
                            work.push(c.else_expression);
                        },
                    }
                },
                | _ => return false,
            }
        }
        true
    }

    /// The size of `ty` as Clang's generated code has it, where its
    /// variable length arrays' bounds are constants there
    /// ([`Self::code_bounds`]).
    /// C99: §6.5.3.4 paragraph 2, p. 80; PDF p. 92.
    pub(super) fn code_type_size(&self, ty: TypeId) -> Option<u64> {
        match self.types.nodes[ty.index] {
            | TypeKind::Array(element, ArrayBound::Variable(index)) => {
                let bound = self.types.runtime_bounds[index];
                let count = *self.code_bounds.get(&std::ptr::from_ref(bound).addr())?;
                count.checked_mul(self.code_type_size(element)?)
            },
            | TypeKind::Array(element, ArrayBound::Constant(count))
                if self.types.variably_modified(element) =>
                count.checked_mul(self.code_type_size(element)?),
            | _ => Some(self.types.layout(ty)?.size),
        }
    }

    /// Whether the type `ty` lies outside the shapes Clang's fold of a
    /// variably modified type is measured on, as a declarator of it would
    /// ([`Self::unmeasured_declarator`]).
    /// C99: §6.7.5 paragraphs 4-6, p. 115; PDF p. 127.
    pub(super) fn unmeasured_type(&self, ty: TypeId) -> bool {
        self.derivation_depth_up_to(ty, FOLDED_DEPTH + 1) > FOLDED_DEPTH
    }

    /// How many pointer, array and function derivations `ty` has, the
    /// derived types of C99: §6.2.5 paragraph 20, pp. 35-36; PDF pp. 47-48.
    /// Counted up to `limit`, which is all a comparison with
    /// [`FOLDED_DEPTH`] reads, so a deep type is not walked whole.
    fn derivation_depth_up_to(&self, mut ty: TypeId, limit: usize) -> usize {
        let mut depth = 0;
        while depth < limit {
            ty = match self.types.nodes[ty.index] {
                | TypeKind::Pointer(next) | TypeKind::Array(next, _) => next,
                | TypeKind::Function { result, .. } => result,
                | _ => break,
            };
            depth += 1;
        }
        depth
    }

    /// Pushes on `work` what designating the place `e` reads: its indices,
    /// and the pointer it reads through, if any.
    /// C99: §6.5.2.1 paragraph 2, p. 70; PDF p. 82.
    fn place_reads(
        &self,
        mut e: &'tu Expression<'tu>,
        work: &mut ArenaVec<'_, &'tu Expression<'tu>>,
    ) {
        loop {
            match e.kind {
                | E::Parenthesized { expression } => e = expression,
                | E::DirectMember {
                    base_expression, ..
                } => e = base_expression,
                | E::Binary {
                    operator: B::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    let (array, index) = self.subscript_base(left_expression, right_expression);
                    work.push(index);
                    if !matches!(
                        self.types.nodes
                            [self.types.non_atomic(self.expression_info(array).ty).index],
                        TypeKind::Array(..)
                    ) {
                        work.push(array);
                        return;
                    }
                    e = array;
                },
                | E::Unary {
                    operator: U::Indirection,
                    operand_expression,
                } => {
                    work.push(operand_expression);
                    return;
                },
                | E::IndirectMember {
                    base_expression, ..
                } => {
                    work.push(base_expression);
                    return;
                },
                | _ => return,
            }
        }
    }

    /// Whether the element or member place `e` lies in a declared object
    /// (not in a compound literal or a string literal), or is read through
    /// a pointer.
    /// C99: §6.5.2.5 paragraph 5, p. 75; PDF p. 87.
    fn declared_place(&self, mut e: &'tu Expression<'tu>) -> bool {
        loop {
            match e.kind {
                | E::Parenthesized { expression } => e = expression,
                | E::DirectMember {
                    base_expression, ..
                } => e = base_expression,
                | E::Binary {
                    operator: B::Subscript,
                    left_expression,
                    right_expression,
                } => e = self.subscript_base(left_expression, right_expression).0,
                | E::CompoundLiteral { .. } | E::StringLiteral(_) => return false,
                | _ => return true,
            }
        }
    }

    /// `CheckICE` of `e` in C, kept per expression.
    /// C99: §6.6 paragraph 6, p. 95; PDF p. 107.
    pub(super) fn clang_ice(&mut self, e: &'tu Expression<'tu>) -> Ice {
        let key = std::ptr::from_ref(e).addr();
        if let Some(&ice) = self.implicit_conversions.ices.get(&key) {
            return ice;
        }
        let ice = self.computed_clang_ice(e);
        _ = self.implicit_conversions.ices.insert(key, ice);
        ice
    }

    fn computed_clang_ice(&mut self, e: &'tu Expression<'tu>) -> Ice {
        let info = self.expression_info(e);
        // `CheckICE` refuses an expression that is not of integer type.
        if self.integer_type(info.ty).is_none() {
            return Ice::Not;
        }
        match e.kind {
            | E::Parenthesized { expression } => self.clang_ice(expression),
            | E::Constant(_) | E::Boolean(_) => Ice::Constant,
            // The size of a variable length array is no constant.
            | E::SizeofExpr(_)
            | E::SizeofType(_)
            | E::AlignofExpr(_)
            | E::AlignofType(_)
            | E::Countof(_) =>
                if info.integer.is_some() {
                    Ice::Constant
                } else {
                    Ice::Not
                },
            // An enumerator, or a C23 named constant; any other object is
            // no operand of an integer constant expression in C, `const`
            // or not.
            // C23 (N3220): §6.6 paragraph 8, p. 95; PDF p. 108.
            | E::Identifier(_) => match info.binding {
                | Some(binding)
                    if matches!(self.bindings[binding].kind, BindingKind::Enumerator)
                        || self.named_objects.contains_key(&binding) =>
                    Ice::Constant,
                | _ => Ice::Not,
            },
            | E::Unary {
                operator: U::Plus | U::Minus | U::BitwiseNot | U::LogicalNot | U::Extension,
                operand_expression,
            } => self.clang_ice(operand_expression),
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => self.binary_clang_ice(e, operator, left_expression, right_expression),
            | E::Cast {
                operand_expression, ..
            } => self.cast_clang_ice(e, operand_expression),
            // `__builtin_constant_p(...) ? a : b` is evaluated whole, which
            // takes `b` when the query's operand does not fold (GCC PR38377).
            | E::Conditional(c) if self.constant_query_condition(c.condition_expression) =>
                self.evaluated_in_ice(e),
            | E::Conditional(c) => {
                let condition = self.clang_ice(c.condition_expression);
                if condition == Ice::Not {
                    return Ice::Not;
                }
                let then = self.clang_ice(c.then_expression);
                let other = self.clang_ice(c.else_expression);
                if then == Ice::Not || other == Ice::Not {
                    return Ice::Not;
                }
                if matches!(condition, Ice::IfUnevaluated | Ice::Unknown) {
                    return condition;
                }
                if then == Ice::Constant && other == Ice::Constant {
                    return Ice::Constant;
                }
                // Which arm runs decides.
                match self.expression_info(c.condition_expression).integer {
                    | Some(value) if !value.is_zero() => then,
                    | Some(_) => other,
                    | None => Ice::Unknown,
                }
            },
            // GNU `a ?: b` (`BinaryConditionalOperator`).
            // GNU extension: GCC manual, "Conditionals".
            | E::OmittedConditional(c) => {
                let common = self.clang_ice(c.condition_expression);
                if common == Ice::Not {
                    return Ice::Not;
                }
                let other = self.clang_ice(c.else_expression);
                if other == Ice::Not {
                    return Ice::Not;
                }
                if matches!(common, Ice::IfUnevaluated | Ice::Unknown) {
                    return common;
                }
                if other == Ice::IfUnevaluated
                    && self
                        .expression_info(c.condition_expression)
                        .integer
                        .is_some_and(|value| !value.is_zero())
                {
                    return Ice::Constant;
                }
                other
            },
            // The association a generic selection selects, as the operand
            // `__builtin_choose_expr` does.
            | E::Generic(_) => match info.selected_expression {
                | Some(selected) if !std::ptr::eq(selected, e) => self.clang_ice(selected),
                | _ => Ice::Not,
            },
            | E::Builtin(builtin) => match builtin.keyword {
                | KeywordTokenType::BuiltinChooseExpr => match info.selected_expression {
                    | Some(selected) if !std::ptr::eq(selected, e) => self.clang_ice(selected),
                    | _ => Ice::Not,
                },
                | KeywordTokenType::BuiltinTypesCompatible => Ice::Constant,
                // `OffsetOfExpr` is evaluated (`CheckEvalInICE`).
                | KeywordTokenType::BuiltinOffsetof => self.evaluated_in_ice(e),
                | _ => Ice::Not,
            },
            // A builtin's call is evaluated (`CheckEvalInICE`); any other
            // function's is no constant.
            | E::Call {
                function_expression,
                ..
            } if self.builtin_callee(function_expression).is_some() => self.evaluated_in_ice(e),
            | _ => Ice::Not,
        }
    }

    /// [`Self::clang_ice`] of a binary operation `e`.
    fn binary_clang_ice(
        &mut self,
        e: &'tu Expression<'tu>,
        operator: B,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
    ) -> Ice {
        match operator {
            | B::Subscript => Ice::Not,
            | _ if super::implicit_conversions::is_assignment_operator(operator) => Ice::Not,
            // A comma is an integer constant expression only where it is
            // not evaluated, since C99; never before.
            // C99: §6.6 paragraph 3, p. 95; PDF p. 107.
            | B::Comma => {
                let both = self.clang_ice(left).worst(self.clang_ice(right));
                if self.context.configuration.standard() < CStandard::C99 {
                    Ice::Not
                } else if both == Ice::Constant {
                    Ice::IfUnevaluated
                } else {
                    both
                }
            },
            // The right operand must be one even where it is not evaluated,
            // which then decides only what is left of a comma in it.
            | B::LogicalAnd | B::LogicalOr => {
                let left_ice = self.clang_ice(left);
                let right_ice = self.clang_ice(right);
                if left_ice == Ice::Constant && right_ice == Ice::IfUnevaluated {
                    let Some(value) = self.expression_info(left).integer else {
                        return Ice::Unknown;
                    };
                    return if (operator == B::LogicalAnd) == value.is_zero() {
                        Ice::Constant
                    } else {
                        right_ice
                    };
                }
                left_ice.worst(right_ice)
            },
            | _ => {
                let both = self.clang_ice(left).worst(self.clang_ice(right));
                // A quotient by zero, or of a type's minimum over -1.
                if both == Ice::Constant
                    && matches!(operator, B::Division | B::Modulo)
                    && (self.expression_info(e).folding == ConstantFolding::UndefinedQuotient
                        || self.undefined_quotient(left, right))
                {
                    return Ice::IfUnevaluated;
                }
                both
            },
        }
    }

    /// Whether dividing `left` by `right` is undefined: by zero, or a signed
    /// type's minimum by -1.
    /// C99: §6.5.5 paragraphs 5-6, p. 82; PDF p. 94.
    fn undefined_quotient(&self, left: &'tu Expression<'tu>, right: &'tu Expression<'tu>) -> bool {
        let Some(divisor) = self.expression_info(right).integer else {
            return false;
        };
        if divisor.is_zero() {
            return true;
        }
        let Some(dividend) = self.expression_info(left).integer else {
            return false;
        };
        let (Some(divisor), Some(dividend)) = (divisor.to_i128(), dividend.to_i128()) else {
            return false;
        };
        let Some((bits, signed)) = self.integer_type(self.expression_info(left).ty) else {
            return false;
        };
        signed && divisor == -1 && bits <= 128 && dividend == i128::MIN >> (128 - bits)
    }

    /// [`Self::clang_ice`] of a cast `e`: an explicit cast of a floating
    /// constant is one when the value converts, an integer operand's
    /// converts as it is, and any other is none.
    /// C99: §6.6 paragraph 6, p. 95; PDF p. 107.
    fn cast_clang_ice(&mut self, e: &'tu Expression<'tu>, operand: &'tu Expression<'tu>) -> Ice {
        let operand = self.selected_operand(operand);
        if let E::Constant(_) = operand.kind
            && self
                .float_semantics(self.expression_info(operand).ty)
                .is_some()
        {
            let Some((bits, signed)) = self.integer_type(self.expression_info(e).ty) else {
                return Ice::Not;
            };
            return match self.floating_constant_to_integer(operand, bits, signed) {
                | Some(super::implicit_conversions::ConvertedConstant::Fits(_)) => Ice::Constant,
                | Some(super::implicit_conversions::ConvertedConstant::OutOfRange) => Ice::Not,
                | None => Ice::Unknown,
            };
        }
        if self
            .integer_type(self.expression_info(operand).ty)
            .is_none()
        {
            return Ice::Not;
        }
        self.clang_ice(operand)
    }

    /// `CheckEvalInICE`: `e` is one when Clang's evaluator, in a constant
    /// context, finds it an integer without a side effect or an undefined
    /// operation. bcc's value decides; without one, an operand Clang may
    /// fold is unknown.
    fn evaluated_in_ice(&mut self, e: &'tu Expression<'tu>) -> Ice {
        let e = self.selected_operand(e);
        // The arm a `__builtin_constant_p` condition takes in a constant
        // context, where the query of an operand that does not fold is 0.
        // Clang folds it (`FoldConstant`), going on past an undefined
        // operation with the value its evaluator computes.
        if let E::Conditional(c) = e.kind
            && self.constant_query_condition(c.condition_expression)
        {
            let Some(taken) = self.constant_context_truth(c.condition_expression) else {
                return Ice::Unknown;
            };
            let arm = if taken {
                c.then_expression
            } else {
                c.else_expression
            };
            return if self.constant_context_value(arm).is_some() {
                Ice::Constant
            } else if self.may_fold(arm) {
                Ice::Unknown
            } else {
                Ice::Not
            };
        }
        if self.evaluation_refused(e, true) {
            return Ice::Not;
        }
        if let E::Call {
            function_expression,
            arguments,
        } = e.kind
            && matches!(
                self.builtin_callee(function_expression),
                Some(BuiltinId::ObjectSize | BuiltinId::DynamicObjectSize)
            )
        {
            return self.object_size_in_ice(arguments.as_slice());
        }
        // `CheckEvalInICE` evaluates the call, reading `const` objects.
        if self.constant_context_value(e).is_some()
            || (matches!(e.kind, E::Call { .. }) && self.clang_constant_fold(e).is_some())
        {
            return Ice::Constant;
        }
        if self.may_fold(e) {
            Ice::Unknown
        } else {
            Ice::Not
        }
    }

    /// `CheckEvalInICE` of `__builtin_object_size(arguments)`: Clang's
    /// evaluator sizes the object an address designates, which bcc sizes as
    /// well where it is a declared object's; it gives up on a pointer
    /// object's value, and an operand with a side effect it does not
    /// evaluate. GNU extension: GCC manual, "Object Size Checking".
    fn object_size_in_ice(&mut self, arguments: &[&'tu Expression<'tu>]) -> Ice {
        let [pointer, mode] = arguments else {
            return Ice::Not;
        };
        let Some(mode) = self
            .expression_info(mode)
            .integer
            .and_then(Integer::to_i128)
            .and_then(|mode| u8::try_from(mode).ok())
            .filter(|&mode| mode <= 3)
        else {
            return Ice::Not;
        };
        if let super::ObjectSize::Constant(_) = self.infer_object_size(pointer, mode, false) {
            return Ice::Constant;
        }
        if self.element_address_size(pointer).is_some() {
            return Ice::Constant;
        }
        if self.clang_has_side_effects(pointer, false) {
            return Ice::Constant;
        }
        // A pointer object's value is no constant to Clang's evaluator.
        let operand = self.selected_operand(pointer);
        if let E::Identifier(_) = operand.kind
            && matches!(
                self.types.nodes[self.expression_info(operand).ty.index],
                TypeKind::Pointer(_)
            )
            && !self.may_fold(operand)
        {
            return Ice::Not;
        }
        Ice::Unknown
    }

    /// Whether `e` reads an object through `*`, `->` or a pointer's
    /// subscript, outside `sizeof` and `_Alignof`.
    fn reads_through_pointer(&self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Unary {
                    operator: U::Indirection,
                    ..
                }
                | E::IndirectMember { .. } => return true,
                | E::Binary {
                    operator: B::Subscript,
                    left_expression,
                    right_expression,
                } => {
                    if self.pointer_typed(left_expression) || self.pointer_typed(right_expression) {
                        return true;
                    }
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::DirectMember {
                    base_expression, ..
                } => work.push(base_expression),
                | _ => {},
            }
        }
        false
    }

    /// Whether `e` has a pointer type, an array's decayed value excluded.
    fn pointer_typed(&self, e: &'tu Expression<'tu>) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(self.expression_info(e).ty).index],
            TypeKind::Pointer(_)
        )
    }

    /// Whether typing gives `__builtin_object_size(&array[i])` the size
    /// [`Self::element_address_size`] finds: where C asks for a constant, or
    /// outside a function. In a function's code Clang's control-flow graph
    /// folds no condition on it, as measured on Clang 23.
    pub(super) const fn sizes_element_addresses(&self) -> bool {
        self.constant_contexts != 0 || self.functions.current.is_none()
    }

    /// The bytes from `&array[index]` to the end of `array`, a declared
    /// array of known size, when the index folds (a `const` object's
    /// included) but bcc's object sizes do not read it: Clang's evaluator
    /// sizes it as for a constant index, whatever the mode, the array being
    /// the closest subobject.
    /// GNU extension: GCC manual, "Object Size Checking".
    pub(super) fn element_address_size(&mut self, pointer: &'tu Expression<'tu>) -> Option<i128> {
        let E::Unary {
            operator: U::AddressOf,
            operand_expression,
        } = Self::without_parentheses(pointer).kind
        else {
            return None;
        };
        let E::Binary {
            operator: B::Subscript,
            left_expression,
            right_expression,
        } = Self::without_parentheses(operand_expression).kind
        else {
            return None;
        };
        let array = Self::without_parentheses(left_expression);
        let E::Identifier(_) = array.kind else {
            return None;
        };
        let binding = self.expression_info(array).binding?;
        if !matches!(self.bindings[binding].kind, BindingKind::Object) {
            return None;
        }
        let ty = self.expression_info(array).ty;
        let TypeKind::Array(element, ArrayBound::Constant(_)) = self.types.nodes[ty.index] else {
            return None;
        };
        let size = i128::from(self.types.layout(ty)?.size);
        let element = i128::from(self.types.layout(element)?.size);
        // In a function's code Clang's evaluator reads no index through a
        // pointer, as measured on Clang 23.
        if !self.sizes_element_addresses() && self.reads_through_pointer(right_expression) {
            return None;
        }
        // Clang's evaluator reads a `const` object's element for the index.
        let index = self
            .folded_integer(right_expression)
            .or_else(|| self.clang_constant_fold(right_expression))?
            .to_i128()?;
        let offset = index.checked_mul(element)?;
        (0..=size).contains(&offset).then_some(size - offset)
    }

    /// The value of `__builtin_object_size(arguments)` in a constant
    /// context, where [`Self::object_size_in_ice`] finds one: the size bcc
    /// finds, or the answer for an object Clang does not evaluate (-1 for
    /// modes 0 and 1, 0 for 2 and 3).
    pub(super) fn object_size_value(
        &mut self,
        e: &'tu Expression<'tu>,
        arguments: &[&'tu Expression<'tu>],
    ) -> Option<Integer> {
        let [pointer, mode] = arguments else {
            return None;
        };
        let mode = u8::try_from(self.expression_info(mode).integer?.to_i128()?).ok()?;
        let size = match self.infer_object_size(pointer, mode, false) {
            | super::ObjectSize::Constant(size) => i128::from(size),
            | _ if let Some(size) = self.element_address_size(pointer) => size,
            | _ if self.clang_has_side_effects(pointer, false) =>
                if mode & 2 == 0 {
                    -1
                } else {
                    0
                },
            | _ => return None,
        };
        let (bits, signed) = self.integer_type(self.expression_info(e).ty)?;
        Some(self.wide.convert(Integer::int(size), bits, signed))
    }

    /// The value of `e` evaluated in a constant context, as
    /// `getIntegerConstantExpr` evaluates it: bcc's semantic value, whose
    /// `__builtin_constant_p` answers are a constant context's, else its
    /// evaluation; a `?:` on such a query takes the arm its answer selects.
    fn constant_context_value(&mut self, e: &'tu Expression<'tu>) -> Option<Integer> {
        let e = self.selected_operand(e);
        // A query's answer as Clang folds it, which may differ from
        // typing's ([`Self::clang_query_folds`]).
        if self.constant_query_call(e) {
            let (bits, signed) = self.integer_type(self.expression_info(e).ty)?;
            let answer = Integer::int(i128::from(self.clang_query_folds(e)));
            return Some(self.wide.convert(answer, bits, signed));
        }
        if let E::Conditional(c) = e.kind
            && self.constant_query_condition(c.condition_expression)
        {
            let arm = if self.constant_context_truth(c.condition_expression)? {
                c.then_expression
            } else {
                c.else_expression
            };
            let value = self.constant_context_value(arm)?;
            let (bits, signed) = self.integer_type(self.expression_info(e).ty)?;
            return Some(self.wide.convert(value, bits, signed));
        }
        if let Some(value) = self.expression_info(e).integer
            && !self.query_answers_differ(e)
        {
            return Some(value);
        }
        if let E::Call {
            function_expression,
            arguments,
        } = e.kind
            && matches!(
                self.builtin_callee(function_expression),
                Some(BuiltinId::ObjectSize | BuiltinId::DynamicObjectSize)
            )
        {
            return self.object_size_value(e, arguments.as_slice());
        }
        if let Some(value) = self.folded_integer(e) {
            return Some(value);
        }
        // A read through a `const` pointer, which only the warnings'
        // evaluation folds.
        if self.reads_through_const_pointer(e)
            && let Some(Value::Integer(value)) = self.evaluate_ignoring_side_effects(e)
        {
            return Some(value);
        }
        self.wrapped_value(e)
    }

    /// The value Clang's evaluator gives an operation on integer constants
    /// that bcc's leaves without one because it is undefined: a signed
    /// overflow wraps, a quotient of a type's minimum over -1 is the minimum,
    /// and a shift by a count not below the width shifts by one less, as
    /// Clang's evaluator goes on past each (C99 §6.5p5, printed p. 67, PDF
    /// p. 79, makes them undefined). A division by zero or a negative count
    /// has none.
    pub(super) fn wrapped_value(&mut self, e: &'tu Expression<'tu>) -> Option<Integer> {
        let key = std::ptr::from_ref(e).addr();
        if let Some(&value) = self.implicit_conversions.wrapped.get(&key) {
            return value;
        }
        // Only an operand that may be a constant; kept per expression, so a
        // deep operand stays linear.
        let value = if self.may_fold(e) {
            self.computed_wrapped_value(e)
        } else {
            None
        };
        _ = self.implicit_conversions.wrapped.insert(key, value);
        value
    }

    fn computed_wrapped_value(&mut self, e: &'tu Expression<'tu>) -> Option<Integer> {
        let (bits, signed) = self.integer_type(self.expression_info(e).ty)?;
        if bits > 128 {
            return None;
        }
        let value = match e.kind {
            | E::Unary {
                operator: operator @ (U::Minus | U::BitwiseNot),
                operand_expression,
            } => {
                let operand = self.constant_context_value(operand_expression)?.to_i128()?;
                if operator == U::Minus {
                    operand.wrapping_neg()
                } else {
                    !operand
                }
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => {
                let left = self.constant_context_value(left_expression)?;
                let right = self.constant_context_value(right_expression)?;
                if let Some(value) = self.wide.binary(left, operator, right) {
                    return Some(self.wide.convert(value, bits, signed));
                }
                let (left, right) = (left.to_i128()?, right.to_i128()?);
                match operator {
                    | B::Addition => left.wrapping_add(right),
                    | B::Subtraction => left.wrapping_sub(right),
                    | B::Multiplication => left.wrapping_mul(right),
                    | B::Division if right != 0 => left.wrapping_div(right),
                    | B::Modulo if right != 0 => left.wrapping_rem(right),
                    | B::LeftShift | B::RightShift if right >= 0 => {
                        let count = u32::try_from(right).unwrap_or(u32::MAX).min(bits - 1);
                        if operator == B::LeftShift {
                            left.wrapping_shl(count)
                        } else {
                            left.wrapping_shr(count)
                        }
                    },
                    | _ => return None,
                }
            },
            | E::Cast {
                operand_expression, ..
            } => self.constant_context_value(operand_expression)?.to_i128()?,
            | _ => return None,
        };
        Some(self.wide.convert(Integer::int(value), bits, signed))
    }

    /// Whether Clang's evaluation of `e` fails where bcc's folds or refuses
    /// it: a call of a builtin bcc folds whose operands fold but which gives
    /// no value (`__builtin_abs(INT_MIN)`, `__builtin_clz(0)`) or a division
    /// by zero fails any; in a constant context (`strict`, as
    /// `CheckEvalInICE` evaluates) so does any operation bcc folds as
    /// undefined (a signed overflow, an oversized shift), which outside one
    /// Clang's evaluator goes on past. Operands a constant condition does
    /// not take, and the operand of `__builtin_constant_p`, are not
    /// evaluated. Kept per expression.
    fn evaluation_refused(&mut self, e: &'tu Expression<'tu>, strict: bool) -> bool {
        let key = (std::ptr::from_ref(e).addr(), strict);
        if let Some(&answer) = self.implicit_conversions.refusals.get(&key) {
            return answer;
        }
        let answer = self.computed_refusal(e, strict);
        _ = self.implicit_conversions.refusals.insert(key, answer);
        answer
    }

    fn computed_refusal(&mut self, e: &'tu Expression<'tu>, strict: bool) -> bool {
        let info = self.expression_info(e);
        if strict && info.folding.exceptional() {
            return true;
        }
        if self.constant_query_call(e) {
            return false;
        }
        match e.kind {
            | E::Parenthesized { expression } => self.evaluation_refused(expression, strict),
            | E::Unary {
                operand_expression, ..
            }
            | E::Cast {
                operand_expression, ..
            } => self.evaluation_refused(operand_expression, strict),
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } =>
                matches!(operator, B::Division | B::Modulo)
                    && self
                        .expression_info(right_expression)
                        .integer
                        .is_some_and(Integer::is_zero)
                    || self.evaluation_refused(left_expression, strict)
                    || self.evaluation_refused(right_expression, strict),
            | E::Conditional(c) | E::OmittedConditional(c) => {
                if self.evaluation_refused(c.condition_expression, strict) {
                    return true;
                }
                match self.expression_info(c.condition_expression).integer {
                    | Some(value) if value.is_zero() =>
                        self.evaluation_refused(c.else_expression, strict),
                    | Some(_) => self.evaluation_refused(c.then_expression, strict),
                    | None => false,
                }
            },
            | E::Call {
                function_expression,
                arguments,
            } => {
                if arguments
                    .iter()
                    .any(|&argument| self.evaluation_refused(argument, strict))
                {
                    return true;
                }
                self.builtin_callee(function_expression)
                    .is_some_and(Self::folded_builtin)
                    && arguments
                        .iter()
                        .all(|&argument| self.folded_integer(argument).is_some())
                    && self.folded_integer(e).is_none()
            },
            | _ => false,
        }
    }

    /// Whether bcc's evaluator folds every call of builtin `id` whose
    /// operands it folds, as Clang's does, failing only where Clang's
    /// fails.
    fn folded_builtin(id: BuiltinId) -> bool {
        use crate::builtins::BuiltinOperation as O;
        matches!(
            id,
            BuiltinId::Expect
                | BuiltinId::ExpectWithProbability
                | BuiltinId::LibraryAbs
                | BuiltinId::LibraryLabs
                | BuiltinId::LibraryLlabs
                | BuiltinId::LibraryImaxabs
        ) || matches!(
            id.descriptor().operation,
            O::Bit(..) | O::GenericBit(_) | O::Bswap(_)
        )
    }

    /// Clang's answer for the `__builtin_constant_p` call `call` outside a
    /// constant context, where the conversion warnings evaluate: 1 for an
    /// operand that folds, which is its answer in a constant context unless
    /// a query in it is itself unanswered here; else 0 at once for an
    /// operand with a side effect (`Expr::HasSideEffects`: an assignment, an
    /// increment, a `volatile` read, a call of a function not declared
    /// `const`); else none (the evaluation fails), which leaves a check to
    /// the ranges.
    /// GNU extension: GCC manual, "Other Builtins".
    pub(super) fn clang_query_answer(&mut self, call: &'tu Expression<'tu>) -> Option<bool> {
        let E::Call { arguments, .. } = call.kind else {
            return None;
        };
        let [operand] = arguments.as_slice() else {
            return None;
        };
        if self.clang_query_folds(call) && !self.holds_deferred_query(operand) {
            return Some(true);
        }
        if self.clang_has_side_effects(operand, false) {
            return Some(false);
        }
        None
    }

    /// Whether the operand of the `__builtin_constant_p` call `call` folds
    /// as Clang's evaluator folds it for the query (`FoldConstant`): its
    /// answer in a constant context, which typing computed, or a read
    /// through a `const` pointer the warnings' evaluation folds and typing
    /// does not (bcc's static initializers fold no such read, so typing
    /// keeps its own answer).
    /// GNU extension: GCC manual, "Other Builtins".
    pub(super) fn clang_query_folds(&mut self, call: &'tu Expression<'tu>) -> bool {
        if self
            .expression_info(call)
            .integer
            .is_some_and(|answer| !answer.is_zero())
        {
            return true;
        }
        let E::Call { arguments, .. } = call.kind else {
            return false;
        };
        let [operand] = arguments.as_slice() else {
            return false;
        };
        self.reads_through_const_pointer(operand)
            && matches!(
                self.evaluate_ignoring_side_effects(operand),
                Some(Value::Integer(_) | Value::Floating(_))
            )
    }

    /// Whether `e` reads an object through a `const` pointer's initializer
    /// and holds no comma or logical operator, whose operands the warnings'
    /// evaluation, which ignores side effects, may skip where the query's
    /// fold does not.
    fn reads_through_const_pointer(&mut self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        let mut reads = false;
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operator: U::Indirection,
                    operand_expression,
                } =>
                    if self.const_pointer_initializer(operand_expression).is_some() {
                        reads = true;
                    } else {
                        work.push(operand_expression);
                    },
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    operator: B::Comma | B::LogicalAnd | B::LogicalOr,
                    ..
                } => return false,
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Conditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::Call { arguments, .. } => work.extend(arguments.iter().copied()),
                | _ => {},
            }
        }
        reads
    }

    /// The truth of the condition `condition` of a `?:` in a constant
    /// context: a `__builtin_constant_p` query's answer as Clang folds it
    /// ([`Self::clang_query_folds`]), else bcc's value.
    fn constant_context_truth(&mut self, condition: &'tu Expression<'tu>) -> Option<bool> {
        let mut e = condition;
        loop {
            e = match e.kind {
                | E::Parenthesized { expression } => expression,
                | E::Cast {
                    operand_expression, ..
                } => operand_expression,
                | _ => break,
            };
        }
        if self.constant_query_call(e) {
            return Some(self.clang_query_folds(e));
        }
        self.expression_info(condition)
            .integer
            .map(|value| !value.is_zero())
    }

    /// Whether `e` holds a `__builtin_constant_p` Clang's evaluator leaves
    /// unanswered outside a constant context ([`Self::clang_query_answer`]),
    /// through parentheses and the operand a selection selects.
    fn holds_deferred_query(&mut self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            let e = self.selected_operand(e);
            if self.constant_query_call(e) {
                if self.clang_query_answer(e).is_none() {
                    return true;
                }
                continue;
            }
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::Call { arguments, .. } => work.extend(arguments.iter().copied()),
                | _ => {},
            }
        }
        false
    }

    /// Whether a `__builtin_constant_p` in `e` folds for Clang where typing
    /// answered 0, so that typing's value of `e` is not Clang's.
    pub(super) fn query_answers_differ(&mut self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            if self.constant_query_call(e) {
                if self
                    .expression_info(e)
                    .integer
                    .is_some_and(Integer::is_zero)
                    && self.clang_query_folds(e)
                {
                    return true;
                }
                continue;
            }
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::Call { arguments, .. } => work.extend(arguments.iter().copied()),
                | _ => {},
            }
        }
        false
    }

    /// The builtin `callee` names, through parentheses: Clang's
    /// `CallExpr::getBuiltinCallee`.
    pub(super) fn builtin_callee(&self, callee: &'tu Expression<'tu>) -> Option<BuiltinId> {
        let binding = self
            .expression_info(Self::without_parentheses(callee))
            .binding?;
        match self.bindings[binding].origin {
            | BindingOrigin::Intrinsic(id) => Some(id),
            | _ => None,
        }
    }

    /// Whether `condition`, past parentheses and casts, calls
    /// `__builtin_constant_p` (`IgnoreParenCasts`).
    fn constant_query_condition(&self, condition: &'tu Expression<'tu>) -> bool {
        let mut e = condition;
        loop {
            e = match e.kind {
                | E::Parenthesized { expression } => expression,
                | E::Cast {
                    operand_expression, ..
                } => operand_expression,
                | _ => return self.constant_query_call(e),
            };
        }
    }

    /// Whether `info` is an integer constant expression to Clang, its value
    /// known to bcc or not.
    pub(super) fn clang_ice_operand(&mut self, info: ExpressionInfo<'tu>) -> bool {
        self.clang_integer_constant(info.expression).is_constant()
    }
}

/// The pointer, array and function derivations of a declarator, nested
/// ones included: their number, and whether one is an array.
#[derive(Clone, Copy, Default)]
pub(super) struct DeclaratorSuffix {
    array: bool,
    depth: usize,
}
