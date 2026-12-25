//! The table of functions. Everything else about them follows from it.

use rustscape_ir::{BinaryOp, UnaryOp, erf, erfc};

use super::Run::{Binary, Many, Map, One, Test, Total, Unary};
use super::{
    Function, Group, Lowering, Run, TimeOperator, UnitRule, Varying, create, fit, matrices, order,
    reduce, shape, text,
};
use crate::value::operators::{BinaryOperator, UnaryOperator};

/// Any number of arguments or results.
const ANY: usize = usize::MAX;

const fn entry(
    group: Group,
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
    (least, most): (usize, usize),
    units: UnitRule,
    run: Run,
) -> Function {
    let (outputs, varying) = (1, Varying::Never);
    Function { name, group, usage, summary, least, most, outputs, units, varying, run }
}

impl Function {
    const fn outputs_up_to(mut self, outputs: usize) -> Self {
        self.outputs = outputs;
        self
    }

    /// Allows the function in equations.
    const fn varying_as(mut self, lowering: Lowering) -> Self {
        self.varying = Varying::Allowed { lowering, discontinuous: false, restriction: None };
        self
    }

    const fn jumps(mut self) -> Self {
        if let Varying::Allowed { discontinuous, .. } = &mut self.varying {
            *discontinuous = true;
        }
        self
    }

    const fn restricted(mut self, text: &'static str) -> Self {
        if let Varying::Allowed { restriction, .. } = &mut self.varying {
            *restriction = Some(text);
        }
        self
    }
}

fn always(_: f64) -> bool {
    true
}

fn not_negative(x: f64) -> bool {
    x >= 0.0
}

fn up_to_one(x: f64) -> bool {
    x.abs() <= 1.0
}

fn from_one(x: f64) -> bool {
    x >= 1.0
}

pub(super) const FUNCTIONS: &[Function] = &[
    entry(Group::Constants, "pi", "pi", "The circle constant", (0, 0), UnitRule::Dimensionless, Total(create::pi)).varying_as(Lowering::Constant),
    entry(Group::Constants, "inf", "inf, inf(sizes...)", "Infinity, or an array of it", (0, ANY), UnitRule::Dimensionless, One(create::infinity)).varying_as(Lowering::Constant),
    entry(Group::Constants, "Inf", "Inf, Inf(sizes...)", "Infinity, or an array of it", (0, ANY), UnitRule::Dimensionless, One(create::infinity)).varying_as(Lowering::Constant),
    entry(Group::Constants, "nan", "nan, nan(sizes...)", "Not a number, or an array of it", (0, ANY), UnitRule::Dimensionless, One(create::nan)).varying_as(Lowering::Constant),
    entry(Group::Constants, "NaN", "NaN, NaN(sizes...)", "Not a number, or an array of it", (0, ANY), UnitRule::Dimensionless, One(create::nan)).varying_as(Lowering::Constant),
    entry(Group::Constants, "eps", "eps, eps(x)", "Distance from 1, or from the size of x, to the next larger number", (0, 1), UnitRule::Dimensionless, One(create::eps)),
    entry(Group::Constants, "true", "true, true(sizes...)", "The truth value true, or an array of it", (0, ANY), UnitRule::Dimensionless, One(create::yes)).varying_as(Lowering::Constant),
    entry(Group::Constants, "false", "false, false(sizes...)", "The truth value false, or an array of it", (0, ANY), UnitRule::Dimensionless, One(create::no)).varying_as(Lowering::Constant),
    entry(Group::Creation, "zeros", "zeros(n), zeros(sizes...)", "Array of zeros", (0, ANY), UnitRule::Dimensionless, One(create::zeros)).varying_as(Lowering::Constant),
    entry(Group::Creation, "ones", "ones(n), ones(sizes...)", "Array of ones", (0, ANY), UnitRule::Dimensionless, One(create::ones)).varying_as(Lowering::Constant),
    entry(Group::Creation, "eye", "eye(n), eye(rows, columns)", "Matrix with ones on the diagonal", (0, 2), UnitRule::Dimensionless, One(create::eye)).varying_as(Lowering::Constant),
    entry(Group::Creation, "linspace", "linspace(a, b), linspace(a, b, n)", "Row of n evenly spaced numbers, 100 unless given; the last is exactly b; empty if n is less than 1", (2, 3), UnitRule::Common, One(create::linspace)),
    entry(Group::Creation, "logspace", "logspace(a, b), logspace(a, b, n)", "Row of n powers of ten with evenly spaced exponents, 50 unless given; if b is pi, the last number is pi", (2, 3), UnitRule::Dimensionless, One(create::logspace)),
    entry(Group::Creation, "meshgrid", "[X, Y, Z] = meshgrid(x, y, z)", "Coordinates of a grid; x varies along rows and y along columns", (1, 3), UnitRule::Same, Many(create::meshgrid)).outputs_up_to(3),
    entry(Group::Creation, "ndgrid", "[X1, X2, ...] = ndgrid(x1, x2, ...)", "Coordinates of a grid; the first varies along the first dimension", (1, ANY), UnitRule::Same, Many(create::ndgrid)).outputs_up_to(ANY),
    entry(Group::Shape, "size", "size(a), size(a, dim), [r, c] = size(a)", "Size of each dimension, or of one", (1, 2), UnitRule::Ignored, Many(shape::size)).outputs_up_to(ANY).varying_as(Lowering::Size),
    entry(Group::Shape, "numel", "numel(a)", "Number of elements", (1, 1), UnitRule::Ignored, Total(shape::numel)).varying_as(Lowering::Size),
    entry(Group::Shape, "length", "length(a)", "Size of the longest dimension; 0 if empty", (1, 1), UnitRule::Ignored, Total(shape::length)).varying_as(Lowering::Size),
    entry(Group::Shape, "ndims", "ndims(a)", "Number of dimensions, at least 2", (1, 1), UnitRule::Ignored, Total(shape::ndims)).varying_as(Lowering::Size),
    entry(Group::Shape, "isempty", "isempty(a)", "Whether there are no elements", (1, 1), UnitRule::Ignored, Total(shape::isempty)).varying_as(Lowering::Size),
    entry(Group::Shape, "reshape", "reshape(a, sizes...), reshape(a, m, [])", "The same elements with other sizes; [] stands for the size that fits", (2, ANY), UnitRule::Same, One(shape::reshape)).varying_as(Lowering::Rearrange).restricted("no size may be []"),
    entry(Group::Shape, "repmat", "repmat(a, n), repmat(a, copies...)", "Copies side by side along each dimension", (2, ANY), UnitRule::Same, One(shape::repmat)).varying_as(Lowering::Rearrange),
    entry(Group::Shape, "cat", "cat(dim, a, b, ...)", "Arrays joined along a dimension", (1, ANY), UnitRule::Common, One(shape::cat)).varying_as(Lowering::Rearrange),
    entry(Group::Shape, "horzcat", "horzcat(a, b, ...)", "Arrays side by side, as [a, b]", (0, ANY), UnitRule::Common, One(shape::horzcat)).varying_as(Lowering::Rearrange),
    entry(Group::Shape, "vertcat", "vertcat(a, b, ...)", "Arrays on top of each other, as [a; b]", (0, ANY), UnitRule::Common, One(shape::vertcat)).varying_as(Lowering::Rearrange),
    entry(Group::Shape, "transpose", "transpose(a)", "Rows and columns swapped, as a.'", (1, 1), UnitRule::Same, One(matrices::transpose)).varying_as(Lowering::Rearrange),
    entry(Group::Shape, "fliplr", "fliplr(a)", "Columns in reverse order", (1, 1), UnitRule::Same, Total(shape::fliplr)),
    entry(Group::Shape, "flipud", "flipud(a)", "Rows in reverse order", (1, 1), UnitRule::Same, Total(shape::flipud)),
    entry(Group::Shape, "circshift", "circshift(a, k), circshift(a, k, dim)", "Elements moved by k positions, re-entering at the other end; k may have one number for each dimension", (2, 3), UnitRule::Same, One(shape::circshift)),
    entry(Group::Shape, "diag", "diag(v), diag(m), diag(a, k)", "Matrix with v on its diagonal, or the diagonal of m; k counts diagonals to the right", (1, 2), UnitRule::Same, One(shape::diag)),
    entry(Group::Arithmetic, "plus", "plus(a, b)", "Sum, as a + b", (2, 2), UnitRule::Common, Binary(BinaryOperator::Add)).varying_as(Lowering::Binary(BinaryOp::Add)),
    entry(Group::Arithmetic, "minus", "minus(a, b)", "Difference, as a - b", (2, 2), UnitRule::Common, Binary(BinaryOperator::Subtract)).varying_as(Lowering::Binary(BinaryOp::Subtract)),
    entry(Group::Arithmetic, "times", "times(a, b)", "Product of elements, as a .* b", (2, 2), UnitRule::Product, Binary(BinaryOperator::ElementMultiply)).varying_as(Lowering::Binary(BinaryOp::Multiply)),
    entry(Group::Arithmetic, "mtimes", "mtimes(a, b)", "Matrix product, as a * b", (2, 2), UnitRule::Product, Binary(BinaryOperator::Multiply)).varying_as(Lowering::MatrixProduct),
    entry(Group::Arithmetic, "rdivide", "rdivide(a, b)", "Quotient of elements, as a ./ b", (2, 2), UnitRule::Quotient, Binary(BinaryOperator::ElementDivide)).varying_as(Lowering::Binary(BinaryOp::Divide)),
    entry(Group::Arithmetic, "ldivide", "ldivide(a, b)", "Quotient of elements, the second by the first, as a .\\ b", (2, 2), UnitRule::Quotient, Binary(BinaryOperator::ElementLeftDivide)).varying_as(Lowering::Formula("b ./ a")),
    entry(Group::Arithmetic, "mrdivide", "mrdivide(a, b)", "Solution x of x*b = a, as a / b", (2, 2), UnitRule::Quotient, Binary(BinaryOperator::Divide)).varying_as(Lowering::Binary(BinaryOp::Divide)).restricted("b must be a scalar"),
    entry(Group::Arithmetic, "mldivide", "mldivide(a, b)", "Solution x of a*x = b, as a \\ b", (2, 2), UnitRule::Quotient, Binary(BinaryOperator::LeftDivide)).varying_as(Lowering::Formula("b ./ a")).restricted("a must be a scalar"),
    entry(Group::Arithmetic, "power", "power(a, b)", "Power of elements, as a .^ b", (2, 2), UnitRule::Power, Binary(BinaryOperator::ElementPower)).varying_as(Lowering::Binary(BinaryOp::Power)),
    entry(Group::Arithmetic, "mpower", "mpower(a, b)", "Matrix power with a whole exponent, as a ^ b", (2, 2), UnitRule::Power, Binary(BinaryOperator::Power)).varying_as(Lowering::Formula("repeated matrix products; one power for scalars")),
    entry(Group::Arithmetic, "uplus", "uplus(a)", "The same number, as +a", (1, 1), UnitRule::Same, Unary(UnaryOperator::Plus)).varying_as(Lowering::Identity),
    entry(Group::Arithmetic, "uminus", "uminus(a)", "The negative number, as -a", (1, 1), UnitRule::Same, Unary(UnaryOperator::Minus)).varying_as(Lowering::Unary(UnaryOp::Negate)),
    entry(Group::Arithmetic, "abs", "abs(x)", "Absolute value", (1, 1), UnitRule::Same, One(matrices::abs)).varying_as(Lowering::Unary(UnaryOp::Abs)).jumps(),
    entry(Group::Arithmetic, "sign", "sign(x)", "-1, 0 or 1", (1, 1), UnitRule::Ignored, One(matrices::sign)).varying_as(Lowering::Unary(UnaryOp::Sign)).jumps(),
    entry(Group::Arithmetic, "mod", "mod(a, b)", "Remainder with the sign of b; a if b is 0; 0 if a is a multiple of a fraction b apart from rounding", (2, 2), UnitRule::Common, One(matrices::modulus)).varying_as(Lowering::Binary(BinaryOp::Modulo)).jumps(),
    entry(Group::Arithmetic, "rem", "rem(a, b)", "Remainder with the sign of a; NaN if b is 0; 0 if a is a multiple of a fraction b apart from rounding", (2, 2), UnitRule::Common, One(matrices::rem)),
    entry(Group::Arithmetic, "hypot", "hypot(a, b)", "Square root of a^2 + b^2 without overflow", (2, 2), UnitRule::Common, One(matrices::hypot)),
    entry(Group::Rounding, "floor", "floor(x)", "Next whole number towards minus infinity", (1, 1), UnitRule::Dimensionless, Map(f64::floor, always)).varying_as(Lowering::Unary(UnaryOp::Floor)).jumps(),
    entry(Group::Rounding, "ceil", "ceil(x)", "Next whole number towards infinity", (1, 1), UnitRule::Dimensionless, Map(f64::ceil, always)).varying_as(Lowering::Unary(UnaryOp::Ceil)).jumps(),
    entry(Group::Rounding, "round", "round(x)", "Nearest whole number; halves go away from zero", (1, 1), UnitRule::Dimensionless, Map(f64::round, always)).varying_as(Lowering::Formula("sign(x) .* floor(abs(x) + 0.5)")).jumps(),
    entry(Group::Rounding, "fix", "fix(x)", "Next whole number towards zero", (1, 1), UnitRule::Dimensionless, Map(f64::trunc, always)).varying_as(Lowering::Formula("sign(x) .* floor(abs(x))")).jumps(),
    entry(Group::Exponential, "sqrt", "sqrt(x)", "Square root", (1, 1), UnitRule::SquareRoot, One(matrices::sqrt)).varying_as(Lowering::Unary(UnaryOp::Sqrt)),
    entry(Group::Exponential, "exp", "exp(x)", "Exponential function", (1, 1), UnitRule::Dimensionless, Map(f64::exp, always)).varying_as(Lowering::Unary(UnaryOp::Exp)),
    entry(Group::Exponential, "log", "log(x)", "Natural logarithm", (1, 1), UnitRule::Dimensionless, Map(f64::ln, not_negative)).varying_as(Lowering::Unary(UnaryOp::Ln)),
    entry(Group::Exponential, "log10", "log10(x)", "Logarithm to base 10", (1, 1), UnitRule::Dimensionless, Map(f64::log10, not_negative)).varying_as(Lowering::Unary(UnaryOp::Log10)),
    entry(Group::Exponential, "log2", "log2(x)", "Logarithm to base 2", (1, 1), UnitRule::Dimensionless, Map(f64::log2, not_negative)),
    entry(Group::Exponential, "erf", "erf(x)", "Error function", (1, 1), UnitRule::Dimensionless, Map(erf, always)).varying_as(Lowering::Unary(UnaryOp::Erf)),
    entry(Group::Exponential, "erfc", "erfc(x)", "1 - erf(x), accurate also where it is tiny", (1, 1), UnitRule::Dimensionless, Map(erfc, always)).varying_as(Lowering::Unary(UnaryOp::Erfc)),
    entry(Group::Trigonometric, "sin", "sin(x)", "Sine of an angle", (1, 1), UnitRule::Dimensionless, Map(f64::sin, always)).varying_as(Lowering::Unary(UnaryOp::Sin)),
    entry(Group::Trigonometric, "cos", "cos(x)", "Cosine of an angle", (1, 1), UnitRule::Dimensionless, Map(f64::cos, always)).varying_as(Lowering::Unary(UnaryOp::Cos)),
    entry(Group::Trigonometric, "tan", "tan(x)", "Tangent of an angle", (1, 1), UnitRule::Dimensionless, Map(f64::tan, always)).varying_as(Lowering::Unary(UnaryOp::Tan)),
    entry(Group::Trigonometric, "asin", "asin(x)", "Angle with this sine, in radians", (1, 1), UnitRule::Dimensionless, Map(f64::asin, up_to_one)).varying_as(Lowering::Unary(UnaryOp::Asin)),
    entry(Group::Trigonometric, "acos", "acos(x)", "Angle with this cosine, in radians", (1, 1), UnitRule::Dimensionless, Map(f64::acos, up_to_one)).varying_as(Lowering::Unary(UnaryOp::Acos)),
    entry(Group::Trigonometric, "atan", "atan(x)", "Angle with this tangent, in radians", (1, 1), UnitRule::Dimensionless, Map(f64::atan, always)).varying_as(Lowering::Unary(UnaryOp::Atan)),
    entry(Group::Trigonometric, "atan2", "atan2(y, x)", "Angle of the point (x, y) from -pi to pi", (2, 2), UnitRule::CommonToNumber, One(matrices::atan2)).varying_as(Lowering::Binary(BinaryOp::Atan2)).jumps(),
    entry(Group::Trigonometric, "sinh", "sinh(x)", "Hyperbolic sine", (1, 1), UnitRule::Dimensionless, Map(f64::sinh, always)).varying_as(Lowering::Unary(UnaryOp::Sinh)),
    entry(Group::Trigonometric, "cosh", "cosh(x)", "Hyperbolic cosine", (1, 1), UnitRule::Dimensionless, Map(f64::cosh, always)).varying_as(Lowering::Unary(UnaryOp::Cosh)),
    entry(Group::Trigonometric, "tanh", "tanh(x)", "Hyperbolic tangent", (1, 1), UnitRule::Dimensionless, Map(f64::tanh, always)).varying_as(Lowering::Unary(UnaryOp::Tanh)),
    entry(Group::Trigonometric, "asinh", "asinh(x)", "Inverse hyperbolic sine", (1, 1), UnitRule::Dimensionless, Map(f64::asinh, always)).varying_as(Lowering::Unary(UnaryOp::Asinh)),
    entry(Group::Trigonometric, "acosh", "acosh(x)", "Inverse hyperbolic cosine", (1, 1), UnitRule::Dimensionless, Map(f64::acosh, from_one)).varying_as(Lowering::Unary(UnaryOp::Acosh)),
    entry(Group::Trigonometric, "atanh", "atanh(x)", "Inverse hyperbolic tangent", (1, 1), UnitRule::Dimensionless, Map(f64::atanh, up_to_one)).varying_as(Lowering::Unary(UnaryOp::Atanh)),
    entry(Group::Logic, "lt", "lt(a, b)", "Whether elements are less, as a < b", (2, 2), UnitRule::CommonToNumber, Binary(BinaryOperator::Less)).varying_as(Lowering::Binary(BinaryOp::Less)).jumps(),
    entry(Group::Logic, "le", "le(a, b)", "Whether elements are less or equal, as a <= b", (2, 2), UnitRule::CommonToNumber, Binary(BinaryOperator::LessEqual)).varying_as(Lowering::Binary(BinaryOp::LessEqual)).jumps(),
    entry(Group::Logic, "gt", "gt(a, b)", "Whether elements are greater, as a > b", (2, 2), UnitRule::CommonToNumber, Binary(BinaryOperator::Greater)).varying_as(Lowering::Binary(BinaryOp::Greater)).jumps(),
    entry(Group::Logic, "ge", "ge(a, b)", "Whether elements are greater or equal, as a >= b", (2, 2), UnitRule::CommonToNumber, Binary(BinaryOperator::GreaterEqual)).varying_as(Lowering::Binary(BinaryOp::GreaterEqual)).jumps(),
    entry(Group::Logic, "eq", "eq(a, b)", "Whether elements are equal, as a == b", (2, 2), UnitRule::CommonToNumber, Binary(BinaryOperator::Equal)).varying_as(Lowering::Binary(BinaryOp::Equal)).jumps().restricted("not for continuous variables"),
    entry(Group::Logic, "ne", "ne(a, b)", "Whether elements are different, as a ~= b", (2, 2), UnitRule::CommonToNumber, Binary(BinaryOperator::NotEqual)).varying_as(Lowering::Binary(BinaryOp::NotEqual)).jumps().restricted("not for continuous variables"),
    entry(Group::Logic, "and", "and(a, b)", "Whether both are true, as a & b", (2, 2), UnitRule::Ignored, Binary(BinaryOperator::And)).varying_as(Lowering::Binary(BinaryOp::And)).jumps(),
    entry(Group::Logic, "or", "or(a, b)", "Whether at least one is true, as a | b", (2, 2), UnitRule::Ignored, Binary(BinaryOperator::Or)).varying_as(Lowering::Binary(BinaryOp::Or)).jumps(),
    entry(Group::Logic, "not", "not(a)", "Whether it is false, as ~a", (1, 1), UnitRule::Ignored, Unary(UnaryOperator::Not)).varying_as(Lowering::Unary(UnaryOp::Not)).jumps(),
    entry(Group::Logic, "any", "any(a), any(a, dim), any(a, 'all')", "Whether an element is not 0; NaN is left out", (1, 2), UnitRule::Ignored, One(reduce::any)).varying_as(Lowering::Fold(BinaryOp::Or)).jumps(),
    entry(Group::Logic, "all", "all(a), all(a, dim), all(a, 'all')", "Whether no element is 0", (1, 2), UnitRule::Ignored, One(reduce::all)).varying_as(Lowering::Fold(BinaryOp::And)).jumps(),
    entry(Group::Logic, "isequal", "isequal(a, b, ...)", "Whether sizes and all elements are equal; false if units do not fit", (2, ANY), UnitRule::Ignored, Total(text::isequal)).varying_as(Lowering::Formula("all(a(:) == b(:)) if sizes and units fit, otherwise false")).jumps(),
    entry(Group::Logic, "strcmp", "strcmp(a, b)", "Whether texts are equal", (2, 2), UnitRule::Ignored, One(text::strcmp)),
    entry(Group::Logic, "checked", "checked(x, condition, 'message')", "x if the condition holds; otherwise the message is an error, so that a function can refuse its arguments; not in `.ssc` files", (3, 3), UnitRule::Same, One(text::checked)),
    entry(Group::Logic, "isfinite", "isfinite(x)", "Whether elements are neither infinite nor NaN", (1, 1), UnitRule::Ignored, Test(f64::is_finite)).varying_as(Lowering::Formula("abs(x) < inf")).jumps(),
    entry(Group::Logic, "isinf", "isinf(x)", "Whether elements are infinite", (1, 1), UnitRule::Ignored, Test(f64::is_infinite)).varying_as(Lowering::Formula("abs(x) == inf")).jumps(),
    entry(Group::Logic, "isnan", "isnan(x)", "Whether elements are not a number", (1, 1), UnitRule::Ignored, Test(f64::is_nan)).varying_as(Lowering::Formula("x ~= x")).jumps(),
    entry(Group::Reduction, "sum", "sum(a), sum(a, dim), sum(a, 'all')", "Sum along a dimension", (1, 2), UnitRule::Same, One(reduce::sum)).varying_as(Lowering::Fold(BinaryOp::Add)),
    entry(Group::Reduction, "prod", "prod(a), prod(a, dim), prod(a, 'all')", "Product along a dimension", (1, 2), UnitRule::PowerOfCount, One(reduce::prod)).varying_as(Lowering::Fold(BinaryOp::Multiply)),
    entry(Group::Reduction, "mean", "mean(a), mean(a, dim), mean(a, 'all')", "Average along a dimension", (1, 2), UnitRule::Same, One(reduce::mean)),
    entry(Group::Reduction, "cumsum", "cumsum(a), cumsum(a, dim)", "Running sum along a dimension", (1, 2), UnitRule::Same, One(reduce::cumsum)).varying_as(Lowering::Formula("element k is sum(a(1:k))")),
    entry(Group::Reduction, "cumprod", "cumprod(a), cumprod(a, dim)", "Running product along a dimension", (1, 2), UnitRule::Dimensionless, One(reduce::cumprod)),
    entry(Group::Reduction, "movsum", "movsum(a, k), movsum(a, [before after]), movsum(a, k, dim)", "Sum over a moving window of k elements, cut off at the ends", (2, 3), UnitRule::Same, One(reduce::movsum)).varying_as(Lowering::Formula("element i is the sum over its window")),
    entry(Group::Reduction, "diff", "diff(a), diff(a, n), diff(a, n, dim)", "Differences between neighbours, n times", (1, 3), UnitRule::Same, One(reduce::diff)).varying_as(Lowering::Formula("a(2:end) - a(1:end-1), n times")),
    entry(Group::Reduction, "trapz", "trapz(y), trapz(x, y), trapz(x, y, dim)", "Area under straight lines through points", (1, 3), UnitRule::Product, One(reduce::trapz)),
    entry(Group::Ordering, "min", "[m, i] = min(a), min(a, b), min(a, [], dim)", "Smallest element and its position, or the smallest of two; NaN is left out", (1, 3), UnitRule::Common, Many(order::min)).outputs_up_to(2).varying_as(Lowering::Fold(BinaryOp::Minimum)).jumps(),
    entry(Group::Ordering, "max", "[m, i] = max(a), max(a, b), max(a, [], dim)", "Largest element and its position, or the largest of two; NaN is left out", (1, 3), UnitRule::Common, Many(order::max)).outputs_up_to(2).varying_as(Lowering::Fold(BinaryOp::Maximum)).jumps(),
    entry(Group::Ordering, "sort", "[s, i] = sort(a), sort(a, dim), sort(a, 'descend')", "Elements in order, and where they were; NaN counts as largest", (1, 3), UnitRule::Same, Many(order::sort)).outputs_up_to(2),
    entry(Group::Ordering, "unique", "[u, first, which] = unique(a)", "Different elements in ascending order, where each occurs first, and which one each element is", (1, 1), UnitRule::Same, Many(order::unique)).outputs_up_to(3),
    entry(Group::Ordering, "find", "[r, c] = find(a), find(a, n), find(a, n, 'last')", "Positions of elements that are not 0", (1, 3), UnitRule::Ignored, Many(order::find)).outputs_up_to(2),
    entry(Group::LinearAlgebra, "dot", "dot(a, b), dot(a, b, dim)", "Sum of products", (2, 3), UnitRule::Product, One(matrices::dot)).varying_as(Lowering::Formula("sum(a .* b)")),
    entry(Group::LinearAlgebra, "cross", "cross(a, b), cross(a, b, dim)", "Vector product along a dimension of size 3", (2, 3), UnitRule::Product, One(matrices::cross)).varying_as(Lowering::Formula("[a2*b3-a3*b2, a3*b1-a1*b3, a1*b2-a2*b1]")),
    entry(Group::LinearAlgebra, "norm", "norm(a), norm(a, p)", "Length of a vector, or largest stretch by a matrix; p is 1, 2, inf, 'fro', or any number for vectors", (1, 2), UnitRule::Same, One(matrices::norm)),
    entry(Group::LinearAlgebra, "inv", "inv(m)", "Inverse of a square matrix", (1, 1), UnitRule::Inverse, One(matrices::inv)),
    entry(Group::LinearAlgebra, "det", "det(m)", "Determinant of a square matrix", (1, 1), UnitRule::PowerOfCount, One(matrices::det)),
    entry(Group::LinearAlgebra, "trace", "trace(m)", "Sum of the diagonal of a square matrix", (1, 1), UnitRule::Same, One(matrices::trace)),
    entry(Group::Interpolation, "interp1", "interp1(x, v, xq), interp1(v, xq), interp1(x, v, xq, 'linear', 'extrap')", "Straight lines through points given as vectors; outside them NaN, a number given instead of 'extrap', or the extended line", (2, 5), UnitRule::Values, One(fit::interp1)),
    entry(Group::Interpolation, "polyfit", "polyfit(x, y, n)", "Coefficients of the polynomial of degree n closest to points, highest power first", (3, 3), UnitRule::Values, One(fit::polyfit)),
    entry(Group::Interpolation, "polyval", "polyval(p, x)", "Value of a polynomial with coefficients p, highest power first", (2, 2), UnitRule::Same, One(fit::polyval)),
    entry(Group::Conversion, "value", "value(a, 'unit'), value(a, 'unit', 'linear')", "Pure number in a unit; 'linear' treats a temperature as a difference", (2, 3), UnitRule::Named, One(text::value)).varying_as(Lowering::Formula("a divided by the unit, after subtracting its offset unless linear")),
    entry(Group::Conversion, "unit", "unit(x)", "The number 1 in the unit of x, which may be a signal or variable whose value is not known yet; not in `.ssc` files", (1, 1), UnitRule::Same, One(text::unit)).varying_as(Lowering::Constant),
    entry(Group::Conversion, "double", "double(x)", "Truth values and enumeration members as numbers", (1, 1), UnitRule::Dimensionless, One(text::double)).varying_as(Lowering::Identity),
    entry(Group::Conversion, "logical", "logical(x)", "Whether elements are not 0", (1, 1), UnitRule::Ignored, One(text::logical)).varying_as(Lowering::Formula("x ~= 0")).jumps(),
    entry(Group::Conversion, "int32", "int32(x)", "Rounded and limited to 32-bit whole numbers", (1, 1), UnitRule::Dimensionless, One(text::int32)).varying_as(Lowering::Formula("min(max(round(x), -2147483648), 2147483647)")).jumps(),
    entry(Group::Conversion, "uint32", "uint32(x)", "Rounded and limited to 32-bit whole numbers from 0", (1, 1), UnitRule::Dimensionless, One(text::uint32)).varying_as(Lowering::Formula("min(max(round(x), 0), 4294967295)")).jumps(),
];

pub(super) const TIME_OPERATORS: &[TimeOperator] = &[
    TimeOperator { name: "time", summary: "the simulation time" },
    TimeOperator { name: "der", summary: "a time derivative" },
    TimeOperator { name: "integ", summary: "an integral over time" },
    TimeOperator { name: "delay", summary: "a value from the past" },
    TimeOperator { name: "edge", summary: "the moment a condition becomes true" },
    TimeOperator { name: "initialevent", summary: "the start of the simulation" },
];

/// Names that have a meaning in equations but are not computed here, and what
/// to do about it.
pub(super) const ELSEWHERE: &[(&str, &str)] = &[
    ("tablelookup", "use it in an equation, or `interp1` for one dimension"),
    ("scatteredlookup", "use it in an equation"),
    ("nozc", "it affects how a simulation is run; use it in an equation"),
];
