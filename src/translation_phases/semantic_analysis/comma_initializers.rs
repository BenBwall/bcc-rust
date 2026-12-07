//! GCC's reading of a comma operator in the initializer of an object with
//! static storage duration, which no constant expression may evaluate.
//!
//! GCC decides by the tree its folder leaves (`digest_init` in GCC 14's
//! `c-typeck.cc`): it takes the initializer, with a `-Wpedantic` report,
//! only where that tree is a comma expression itself, the initializer is
//! not an element of a braced list, the comma's type is the object's, every
//! operand is a constant, and the `pedantic` flag is set. [`Shape`] follows
//! the folder far enough to say which tree an expression leaves:
//!
//! - A conversion moves into the comma (`convert_to_integer_1` and its kin in
//!   `convert.cc`, `fold_unary_loc` in `fold-const.cc`), so `(long)(1, 2)` is
//!   the comma `(1, (long)2)`.
//! - From C99 on, a comma whose operands are integer constants is marked as
//!   having integer operands (`build_compound_expr`), and `c_fully_fold` then
//!   leaves every operator over it unfolded: `(1, 2) + 0` is never a constant.
//!   Any other comma moves out of an operator over it (`fold_binary_loc`), so
//!   `(1, 2.0) + 0`, and before C99 `(1, 2) + 0`, are commas again.
//! - `!`, a comparison with zero and a conversion to `_Bool` ask whether the
//!   comma is nonzero. Over an unmarked comma whose value is a nonzero constant
//!   the folder answers and drops the comma (`tree_expr_nonzero_warnv_p`); over
//!   a marked one it answers only once a conversion to another arithmetic type
//!   builds the comparison again, so `long x = !(1, 2);` is taken and `int x =
//!   !(1, 2);` is not.
//!
//! An element of a braced list is folded twice (`output_init_element`, then
//! `digest_init`), and refused whenever the first reading left a comma in
//! it; the value of a scalar compound literal in a block was folded before
//! the static object it initializes saw it ([`CommaSite`]).
//!
//! Read [`Analyzer::gcc_comma_initializer`] first, then
//! [`Analyzer::gcc_comma_shape`] and [`Shape`].
//!
//! Not modelled, each found by a differential probe against GCC 14.2
//! (language-standards.md, "Status and known gaps"): the narrowing
//! conversions GCC folds through an operator over a marked comma
//! (`char x = !(1, 2) + 0;`, `_Bool x = (1, 2) ? 3 : 4;` and
//! `int x = (_Bool)!(1, 2);`, which GCC takes and bcc refuses), and a comma
//! whose value is a compound literal, which GCC replaces by the literal.
//!
//! C99: §6.6 paragraph 3, p. 95; PDF p. 107 (no comma operator in a
//! constant expression); §6.7.8 paragraph 4, p. 125; PDF p. 137. GNU
//! extension: GCC accepts the forms above.

use super::{
    Analyzer,
    ExpressionInfo,
    expressions::ConstantClass,
    types::{
        Scalar,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::CStandard,
    translation_phases::parsing::syntax::{
        BinaryOperator,
        Expression,
        ExpressionType,
        UnaryOperator,
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// What GCC makes of the static initializer `e` of an object of type
    /// `target`, whose value is `info`, if it evaluates a comma; `site`
    /// says where `e` stands ([`CommaSite`]). The caller reports what the
    /// answer asks for, but the `-Wpedantic` report of a comma in a braced
    /// list, which is made here.
    ///
    /// GCC's `pedantic` flag is the command line's or a pragma's, whatever
    /// the pragmas made of the `-Wpedantic` reports: after
    /// `#pragma GCC diagnostic ignored "-Wpedantic"` GCC takes the comma
    /// silently. `__extension__` clears the flag while GCC reads its
    /// operand or the declaration it marks, so GCC refuses the comma in an
    /// initializer that either encloses. An `__extension__` operand that is
    /// the initializer has ended by then; it is no node of GCC's, and the
    /// report follows it ([`Context::gcc_pedantic_at`]).
    ///
    /// GCC folds an element of a braced list twice: `output_init_element`
    /// first, whose result decides whether the element is a constant, and
    /// then `digest_init`, which no longer finds the comma marked and so
    /// reports under `-Wpedantic` a comma the first reading left under an
    /// operator. The value of a scalar compound literal in a block was
    /// folded and converted when the literal was read, as no constant, so
    /// the static object it initializes takes a comma that reading left,
    /// whatever its type was.
    /// C99: §6.6 paragraph 3, p. 95; PDF p. 107. GNU extension: GCC manual,
    /// "Alternate Keywords".
    ///
    /// [`Context::gcc_pedantic_at`]: crate::translation_phases::Context::gcc_pedantic_at
    pub(super) fn gcc_comma_initializer(
        &mut self,
        target: TypeId,
        info: ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
        site: CommaSite,
    ) -> GccComma<'tu> {
        if !self.gcc_personality() || !self.evaluates_comma(e) {
            return GccComma::Absent;
        }
        let pedantic = self
            .context
            .gcc_pedantic_at(e.source_vectors, self.under_extension());
        if site == CommaSite::BlockLiteral {
            // The literal converted its value to its own type as it was
            // read, and one to `_Bool` asked whether the value is nonzero.
            let shape = self.gcc_comma_shape(e, false);
            let shape = if self.boolean_type(target) && !self.boolean_type(info.ty) {
                shape.asked_nonzero(self)
            } else {
                shape
            };
            return match shape {
                | Shape::Plain => GccComma::Absent,
                | Shape::Folded => GccComma::Folded,
                | Shape::Head(head) if pedantic && head.constant => GccComma::Taken(head.value),
                | Shape::Head(_) | Shape::Truth { .. } | Shape::Buried => GccComma::Refused,
            };
        }
        let shape = self.gcc_comma_shape(e, true);
        if site == CommaSite::Root {
            return match shape {
                | Shape::Plain => GccComma::Absent,
                | Shape::Folded => GccComma::Folded,
                // The initialization converts to another integer type,
                // which answers the question; `_Bool` asks it again.
                | Shape::Truth { nonzero: true }
                    if self.integer_type(target).is_some()
                        && !self.boolean_type(target)
                        && !self.compatible_value(target, info.ty) =>
                    GccComma::Folded,
                | Shape::Head(head)
                    if pedantic && head.constant && self.compatible_value(target, info.ty) =>
                    GccComma::Taken(head.value),
                | Shape::Head(_) | Shape::Truth { .. } | Shape::Buried => GccComma::Refused,
            };
        }
        let constant = matches!(shape, Shape::Plain | Shape::Folded);
        match self.gcc_comma_shape(e, false) {
            | Shape::Head(head)
                if pedantic && head.constant && self.compatible_value(target, info.ty) =>
            {
                self.gcc_pedantic_comma("initializer element is not constant", e);
                // `-pedantic-errors` ends the element with that report.
                if self.context.configuration.pedantic_errors() {
                    return GccComma::Reported;
                }
            },
            | Shape::Folded if !constant =>
                self.gcc_pedantic_comma("initializer element is not a constant expression", e),
            | _ => {},
        }
        match shape {
            | Shape::Plain => GccComma::Absent,
            | Shape::Folded => GccComma::Folded,
            | Shape::Head(_) | Shape::Truth { .. } | Shape::Buried => GccComma::Refused,
        }
    }

    /// Reports `text` about the static initializer `e` as GCC's
    /// `-Wpedantic` does, which it makes only while its `pedantic` flag is
    /// set there, a pragma inside an enclosing `__extension__` included.
    pub(super) fn gcc_pedantic_comma(&mut self, text: &str, e: &'tu Expression<'tu>) {
        if self
            .context
            .gcc_pedantic_at(e.source_vectors, self.under_extension())
        {
            self.pedantic_constant(text, e.source_vectors);
        }
    }

    /// Whether `ty` is `_Bool`, atomic or not.
    fn boolean_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(ty).index],
            TypeKind::Scalar(Scalar::Bool)
        )
    }

    /// The tree GCC's folder leaves of `e` ([`Shape`]). `marks` says whether
    /// it still finds the commas of integer constants marked, as it does
    /// the first time it reads an initializer.
    fn gcc_comma_shape(&self, e: &'tu Expression<'tu>, marks: bool) -> Shape<'tu> {
        use ExpressionType as E;
        match e.kind {
            | E::Parenthesized { expression } => self.gcc_comma_shape(expression, marks),
            | E::Unary {
                operator,
                operand_expression,
            } => {
                let operand = self.gcc_comma_shape(operand_expression, marks);
                match operator {
                    | UnaryOperator::Extension | UnaryOperator::Plus => operand,
                    | UnaryOperator::LogicalNot => operand.asked_nonzero(self),
                    | UnaryOperator::Minus | UnaryOperator::BitwiseNot => operand.under_operator(),
                    | _ => operand.unfolded(),
                }
            },
            | E::Cast {
                operand_expression, ..
            } => {
                let operand = self.gcc_comma_shape(operand_expression, marks);
                let to = self.expression_info(e).ty;
                let from = self.expression_info(operand_expression).ty;
                self.gcc_converted_comma(operand, to, from)
            },
            | E::Binary {
                operator: BinaryOperator::Comma,
                left_expression,
                right_expression,
            } => self.gcc_comma(left_expression, right_expression, marks),
            | E::Binary {
                operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
                left_expression,
                right_expression,
            } => {
                // The folder answers each operand, which leaves a marked
                // comma unfolded; a decided left operand leaves the right
                // one unevaluated.
                let left = self
                    .gcc_comma_shape(left_expression, marks)
                    .asked_nonzero(self)
                    .under_operator();
                let decides = operator == BinaryOperator::LogicalOr;
                if Self::constant_truth(self.expression_info(left_expression)) == Some(decides) {
                    // Before C99 GCC still notes the comma it did not
                    // evaluate.
                    let c99 = self.context.configuration.standard() >= CStandard::C99;
                    let unevaluated = self.evaluates_comma(right_expression);
                    return if c99 || !unevaluated {
                        left
                    } else {
                        left.beside(Shape::Folded)
                    };
                }
                let right = self
                    .gcc_comma_shape(right_expression, marks)
                    .asked_nonzero(self)
                    .under_operator();
                left.beside(right)
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => {
                let left = self.gcc_comma_shape(left_expression, marks);
                let right = self.gcc_comma_shape(right_expression, marks);
                let zero = |operand: &'tu Expression<'tu>| {
                    self.expression_info(operand)
                        .integer
                        .is_some_and(super::integer::Integer::is_zero)
                };
                match operator {
                    | BinaryOperator::Equal | BinaryOperator::NotEqual
                        if matches!(right, Shape::Plain) && zero(right_expression) =>
                        left.asked_nonzero(self),
                    | BinaryOperator::Equal | BinaryOperator::NotEqual
                        if matches!(left, Shape::Plain) && zero(left_expression) =>
                        right.asked_nonzero(self),
                    | BinaryOperator::Multiplication
                    | BinaryOperator::Division
                    | BinaryOperator::Modulo
                    | BinaryOperator::Addition
                    | BinaryOperator::Subtraction
                    | BinaryOperator::LeftShift
                    | BinaryOperator::RightShift
                    | BinaryOperator::LessThan
                    | BinaryOperator::GreaterThan
                    | BinaryOperator::LessThanOrEqual
                    | BinaryOperator::GreaterThanOrEqual
                    | BinaryOperator::Equal
                    | BinaryOperator::NotEqual
                    | BinaryOperator::BitwiseAnd
                    | BinaryOperator::BitwiseXor
                    | BinaryOperator::BitwiseOr =>
                        left.under_operator().beside(right.under_operator()),
                    | _ => left.unfolded().beside(right.unfolded()),
                }
            },
            | E::Conditional(c) | E::OmittedConditional(c) => {
                let condition = self
                    .gcc_comma_shape(c.condition_expression, marks)
                    .asked_nonzero(self)
                    .under_operator();
                let arm = match Self::constant_truth(self.expression_info(c.condition_expression)) {
                    | Some(true) => self.gcc_comma_shape(c.then_expression, marks),
                    | Some(false) => self.gcc_comma_shape(c.else_expression, marks),
                    | None => self
                        .gcc_comma_shape(c.then_expression, marks)
                        .unfolded()
                        .beside(self.gcc_comma_shape(c.else_expression, marks).unfolded()),
                };
                // The selected arm replaces the expression, unless its
                // comma is marked, which the expression then is too.
                let arm = match arm {
                    | Shape::Head(Head { marked: true, .. }) | Shape::Truth { .. } => Shape::Buried,
                    | arm => arm,
                };
                condition.beside(arm)
            },
            | _ => Shape::Plain,
        }
    }

    /// The tree of the comma expression `left, right`.
    ///
    /// A chain `a, b, c` nests in its left operand as deep as it is long,
    /// and no nesting limit counts it, so the chain is read in a loop from
    /// its first operand out, which also asks each operand once whether it
    /// has a side effect.
    fn gcc_comma(
        &self,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        marks: bool,
    ) -> Shape<'tu> {
        // The right operands of the chain, the outermost first.
        let mut rights = ArenaVec::new_in(self.scratch);
        rights.push(right);
        let mut first = left;
        while let Some((left, right)) = Self::comma_operands(first) {
            rights.push(right);
            first = left;
        }
        let c99 = self.context.configuration.standard() >= CStandard::C99;
        // The left operand of the comma being read: whether it is an
        // integer constant operand, a constant, and free of side effects.
        let shape = self.gcc_comma_shape(first, marks);
        let mut integer = self.gcc_integer_operand(first, shape);
        let mut left_constant = match shape {
            | Shape::Plain => self.gcc_constant_operand(first),
            | Shape::Head(head) => head.constant,
            | Shape::Folded => true,
            | Shape::Truth { .. } | Shape::Buried => false,
        };
        let mut pure = !self.has_side_effects(first);
        loop {
            let right = rights.pop().expect("a comma has a right operand");
            let right_shape = self.gcc_comma_shape(right, marks);
            let marked = marks && c99 && integer && self.gcc_integer_operand(right, right_shape);
            let (value, constant, right_pure) = match right_shape {
                // The caller still checks a constant value against the object.
                | Shape::Plain => (Some(right), self.gcc_constant_operand(right), true),
                | Shape::Head(head) => (head.value, head.constant, head.pure),
                | Shape::Folded => (None, true, true),
                | Shape::Truth { .. } | Shape::Buried => (None, false, true),
            };
            let head = Head {
                value,
                marked,
                constant: left_constant && constant,
                pure: pure && right_pure,
            };
            if rights.is_empty() {
                return Shape::Head(head);
            }
            integer = head.marked;
            left_constant = head.constant;
            pure = pure && !self.has_side_effects(right);
        }
    }

    /// The operands of the comma expression `e` is, in parentheses or not.
    fn comma_operands(
        mut e: &'tu Expression<'tu>,
    ) -> Option<(&'tu Expression<'tu>, &'tu Expression<'tu>)> {
        while let ExpressionType::Parenthesized { expression } = e.kind {
            e = expression;
        }
        match e.kind {
            | ExpressionType::Binary {
                operator: BinaryOperator::Comma,
                left_expression,
                right_expression,
            } => Some((left_expression, right_expression)),
            | _ => None,
        }
    }

    /// The tree of a conversion from the type `from` to `to` of an
    /// expression whose tree is `operand`: the conversion moves into a
    /// comma, which stays marked only at an integer type; one to `_Bool`
    /// asks whether its operand is nonzero; and one to another integer
    /// type answers that question about a marked comma.
    fn gcc_converted_comma(&self, operand: Shape<'tu>, to: TypeId, from: TypeId) -> Shape<'tu> {
        let integer = self.integer_type(to).is_some();
        let same =
            self.types.non_atomic(to).unqualified() == self.types.non_atomic(from).unqualified();
        if self.boolean_type(to) && !self.boolean_type(from) {
            return operand.asked_nonzero(self);
        }
        match operand {
            | Shape::Plain | Shape::Folded | Shape::Buried => operand,
            | Shape::Head(head) if integer => Shape::Head(head),
            | Shape::Head(head) if self.scalar_type(to) => Shape::Head(Head {
                marked: false,
                ..head
            }),
            | Shape::Truth { .. } if same => operand,
            // Another arithmetic type builds the comparison again, which
            // the folder then answers; a comma whose value is zero moves
            // out of it instead.
            | Shape::Truth { nonzero: true } if self.arithmetic(to) => Shape::Folded,
            | Shape::Truth { nonzero: false } if self.arithmetic(to) => Shape::Head(Head {
                value:    None,
                marked:   false,
                constant: true,
                pure:     true,
            }),
            | Shape::Head(_) | Shape::Truth { .. } => Shape::Buried,
        }
    }

    /// Whether GCC counts `operand`, whose tree is `shape`, as an integer
    /// constant operand: an integer constant expression's operand, or the
    /// conversion of an arithmetic constant to an integer type.
    fn gcc_integer_operand(&self, operand: &'tu Expression<'tu>, shape: Shape<'tu>) -> bool {
        match shape {
            | Shape::Plain => {
                let info = self.expression_info(operand);
                info.integer.is_some() && self.integer_type(info.ty).is_some()
            },
            | Shape::Head(head) => head.marked,
            | Shape::Truth { .. } | Shape::Buried => true,
            | Shape::Folded => false,
        }
    }

    /// Whether `operand`, which evaluates no comma, is a constant GCC
    /// takes among a comma's operands: an arithmetic or address constant,
    /// or an array or function with static storage, which converts to its
    /// address.
    fn gcc_constant_operand(&self, operand: &'tu Expression<'tu>) -> bool {
        let info = self.expression_info(operand);
        info.constant != ConstantClass::None
            || info.integer.is_some()
            || info.floating().is_some()
            || info.binary128().is_some()
            || (info.static_address
                && matches!(
                    self.types.nodes[info.ty.index],
                    TypeKind::Array(..) | TypeKind::Function { .. }
                ))
    }
}

/// Where a static initializer expression stands, which decides how GCC
/// reads a comma in it ([`Analyzer::gcc_comma_initializer`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CommaSite {
    /// The object's own initializer.
    Root,
    /// An element of a braced list.
    Element,
    /// The value of a scalar compound literal in a block, which is the
    /// initializer of a static object there.
    BlockLiteral,
}

/// What GCC makes of a static initializer that evaluates a comma
/// ([`Analyzer::gcc_comma_initializer`]).
pub(super) enum GccComma<'tu> {
    /// No comma decides: the initializer is checked as any other.
    Absent,
    /// GCC refuses the initializer.
    Refused,
    /// GCC's `-Wpedantic` report, already made, was the error that ended
    /// the element.
    Reported,
    /// GCC takes the comma, with a `-Wpedantic` report, for the value of
    /// the expression given, which is still to be checked against the
    /// object; `None` where an operator over the comma changed the value.
    Taken(Option<&'tu Expression<'tu>>),
    /// GCC folded the comma away, and reports under `-Wpedantic` that the
    /// initializer is no constant expression.
    Folded,
}

/// The tree GCC's folder leaves of an expression that may evaluate a
/// comma.
#[derive(Clone, Copy)]
enum Shape<'tu> {
    /// No comma is left: an ordinary expression.
    Plain,
    /// A comma expression.
    Head(Head<'tu>),
    /// Whether a marked comma is nonzero, unfolded until a conversion to
    /// another arithmetic type asks again; `nonzero` says whether the
    /// comma's value is known to be.
    Truth { nonzero: bool },
    /// A constant folded from a comma, which GCC does not call a constant
    /// expression.
    Folded,
    /// A comma left under an operator: never a constant.
    Buried,
}

/// A comma expression as GCC's folder leaves it.
#[derive(Clone, Copy)]
struct Head<'tu> {
    /// The expression that gives the comma its value, where no operator
    /// over the comma changed it.
    value:    Option<&'tu Expression<'tu>>,
    /// Whether GCC marked the comma as having integer constant operands,
    /// which keeps every operator over it unfolded (C99 on).
    marked:   bool,
    /// Whether every operand, the value included, is a constant.
    constant: bool,
    /// Whether no operand before the value has a side effect.
    pure:     bool,
}

impl<'tu> Shape<'tu> {
    /// The tree of an arithmetic operator over this operand: a marked
    /// comma stays under it, and any other moves out of it.
    const fn under_operator(self) -> Self {
        match self {
            | Self::Head(Head { marked: true, .. }) | Self::Truth { .. } => Self::Buried,
            | Self::Head(head) => Self::Head(Head {
                value: None,
                ..head
            }),
            | other => other,
        }
    }

    /// The tree of an operator the folder does not fold over this operand.
    const fn unfolded(self) -> Self {
        match self {
            | Self::Plain => Self::Plain,
            | _ => Self::Buried,
        }
    }

    /// The tree of an operator's two operands taken together.
    const fn beside(self, other: Self) -> Self {
        match (self, other) {
            | (Self::Buried | Self::Truth { .. }, _) | (_, Self::Buried | Self::Truth { .. }) =>
                Self::Buried,
            | (Self::Head(a), Self::Head(b)) => Self::Head(Head {
                value:    None,
                marked:   false,
                constant: a.constant && b.constant,
                pure:     a.pure && b.pure,
            }),
            | (Self::Head(head), _) | (_, Self::Head(head)) => Self::Head(Head {
                value: None,
                ..head
            }),
            | (Self::Folded, _) | (_, Self::Folded) => Self::Folded,
            | (Self::Plain, Self::Plain) => Self::Plain,
        }
    }

    /// The tree of the question whether this operand is nonzero, which
    /// `!`, a comparison with zero and a conversion to `_Bool` ask. Over a
    /// marked comma it stays unfolded; over another whose value is a
    /// nonzero integer or address constant and whose other operands have
    /// no side effect, the folder answers and drops the comma.
    fn asked_nonzero(self, analyzer: &Analyzer<'_, 'tu, '_>) -> Self {
        let Self::Head(head) = self else {
            return match self {
                | Self::Truth { .. } => Self::Buried,
                | other => other,
            };
        };
        let nonzero = head.value.is_some_and(|value| {
            let info = analyzer.expression_info(value);
            info.integer
                .map_or(info.constant == ConstantClass::Address, |value| {
                    !value.is_zero()
                })
        });
        if head.marked {
            Self::Truth { nonzero }
        } else if nonzero && head.pure {
            Self::Folded
        } else {
            Self::Head(Head {
                value: None,
                ..head
            })
        }
    }
}
