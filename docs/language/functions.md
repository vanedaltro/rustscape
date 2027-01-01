# Functions in constant expressions

<!-- Generated from the table in crates/rustscape-lang/src/value/functions/table.rs.
     To update it, run: UPDATE_GUIDE=1 cargo test -p rustscape-lang --test guide -->

Declarations, sizes and the arguments of other constants are computed before a simulation starts. They may use the functions on this page and [functions of your own](reference.md#functions), and no others.

## General rules

- Every value is an array. A single number is an array of size 1x1, and positions count from 1.
- Functions of one number work on each element. Functions of two arrays repeat a dimension of size 1 to fit the other array.
- Functions that combine elements work along `dim`, or along the first dimension whose size is not 1.
- A result that would be complex, such as `sqrt(-1)`, is an error.
- Dividing by a singular matrix is an error. A nearly singular matrix gives a warning. A system that is not square is solved by least squares.
- `int32` and `uint32` round and limit a number, but the result behaves like any other number afterwards.
- A result may have at most 10 million elements unless the host program sets another limit. Longer computations are refused as well.

## Units

The column *Units* says what happens to the units of the arguments:

| Rule | Meaning |
|---|---|
| any | Any unit; the result has none |
| none | Arguments and result have no unit |
| same | The result has the unit of the first argument |
| common | Arguments are converted to one of their units, which the result has too |
| common to none | Arguments are converted to one of their units; the result has none |
| product | Units are multiplied |
| quotient | Units are divided |
| power | The unit is raised to the exponent, which has no unit and must be the same simple fraction for all elements unless the base has no unit either |
| root | The square root of the unit |
| power of count | The unit to the power of the number of factors |
| inverse | One divided by the unit |
| values | The result has the unit of the values; positions have no unit, or for `interp1` a common one |
| named | Converted to the unit that is named; the result has none |

Arguments that give a size, dimension, position or count never have a unit.

Units such as `degC` whose zero is not absolute zero follow extra rules. A temperature plus a difference is a temperature, and the difference of two temperatures is a difference. Choosing, ordering and averaging keep the unit. All other operations convert to kelvin first, as equations do. There is a warning where that is probably not what was meant, for example in `2*{20, 'degC'}`.

## In equations

Functions marked *yes* may also be used on values that change with time. *Jumps* means that the result or its slope can jump, so the solver looks for the moment at which it does. A function marked *planned* belongs to the language, but the engine cannot compute it during a simulation yet.

These names depend on time. They are allowed in equations, but not in constant expressions or in the body of a function:

- `time`: the simulation time
- `der`: a time derivative
- `integ`: an integral over time
- `delay`: a value from the past
- `edge`: the moment a condition becomes true
- `initialevent`: the start of the simulation

A program that runs a model can declare [functions of its own](../bindings.md#functions-of-the-program) with other names. They can be used in the same places as `time`. Each argument is one value with the declared unit or one that can be converted.

## Constants

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `pi` | `pi` | The circle constant | none | yes |
| `inf` | `inf, inf(sizes...)` | Infinity, or an array of it | none | yes |
| `Inf` | `Inf, Inf(sizes...)` | Infinity, or an array of it | none | yes |
| `nan` | `nan, nan(sizes...)` | Not a number, or an array of it | none | yes |
| `NaN` | `NaN, NaN(sizes...)` | Not a number, or an array of it | none | yes |
| `eps` | `eps, eps(x)` | Distance from 1, or from the size of x, to the next larger number | none | no |
| `true` | `true, true(sizes...)` | The truth value true, or an array of it | none | yes |
| `false` | `false, false(sizes...)` | The truth value false, or an array of it | none | yes |

## Creating arrays

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `zeros` | `zeros(n), zeros(sizes...)` | Array of zeros | none | yes |
| `ones` | `ones(n), ones(sizes...)` | Array of ones | none | yes |
| `eye` | `eye(n), eye(rows, columns)` | Matrix with ones on the diagonal | none | yes |
| `linspace` | `linspace(a, b), linspace(a, b, n)` | Row of n evenly spaced numbers, 100 unless given; the last is exactly b; empty if n is less than 1 | common | no |
| `logspace` | `logspace(a, b), logspace(a, b, n)` | Row of n powers of ten with evenly spaced exponents, 50 unless given; if b is pi, the last number is pi | none | no |
| `meshgrid` | `[X, Y, Z] = meshgrid(x, y, z)` | Coordinates of a grid; x varies along rows and y along columns | same | no |
| `ndgrid` | `[X1, X2, ...] = ndgrid(x1, x2, ...)` | Coordinates of a grid; the first varies along the first dimension | same | no |

## Size and shape

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `size` | `size(a), size(a, dim), [r, c] = size(a)` | Size of each dimension, or of one | any | yes |
| `numel` | `numel(a)` | Number of elements | any | yes |
| `length` | `length(a)` | Size of the longest dimension; 0 if empty | any | yes |
| `ndims` | `ndims(a)` | Number of dimensions, at least 2 | any | yes |
| `isempty` | `isempty(a)` | Whether there are no elements | any | yes |
| `reshape` | `reshape(a, sizes...), reshape(a, m, [])` | The same elements with other sizes; [] stands for the size that fits | same | yes; no size may be [] |
| `repmat` | `repmat(a, n), repmat(a, copies...)` | Copies side by side along each dimension | same | yes |
| `cat` | `cat(dim, a, b, ...)` | Arrays joined along a dimension | common | yes |
| `horzcat` | `horzcat(a, b, ...)` | Arrays side by side, as [a, b] | common | yes |
| `vertcat` | `vertcat(a, b, ...)` | Arrays on top of each other, as [a; b] | common | yes |
| `transpose` | `transpose(a)` | Rows and columns swapped, as a.' | same | yes |
| `fliplr` | `fliplr(a)` | Columns in reverse order | same | no |
| `flipud` | `flipud(a)` | Rows in reverse order | same | no |
| `circshift` | `circshift(a, k), circshift(a, k, dim)` | Elements moved by k positions, re-entering at the other end; k may have one number for each dimension | same | no |
| `diag` | `diag(v), diag(m), diag(a, k)` | Matrix with v on its diagonal, or the diagonal of m; k counts diagonals to the right | same | no |

## Arithmetic

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `plus` | `plus(a, b)` | Sum, as a + b | common | yes |
| `minus` | `minus(a, b)` | Difference, as a - b | common | yes |
| `times` | `times(a, b)` | Product of elements, as a .* b | product | yes |
| `mtimes` | `mtimes(a, b)` | Matrix product, as a * b | product | yes |
| `rdivide` | `rdivide(a, b)` | Quotient of elements, as a ./ b | quotient | yes |
| `ldivide` | `ldivide(a, b)` | Quotient of elements, the second by the first, as a .\ b | quotient | yes |
| `mrdivide` | `mrdivide(a, b)` | Solution x of x*b = a, as a / b | quotient | yes; b must be a scalar |
| `mldivide` | `mldivide(a, b)` | Solution x of a*x = b, as a \ b | quotient | yes; a must be a scalar |
| `power` | `power(a, b)` | Power of elements, as a .^ b | power | yes |
| `mpower` | `mpower(a, b)` | Matrix power with a whole exponent, as a ^ b | power | yes |
| `uplus` | `uplus(a)` | The same number, as +a | same | yes |
| `uminus` | `uminus(a)` | The negative number, as -a | same | yes |
| `abs` | `abs(x)` | Absolute value | same | yes, jumps |
| `sign` | `sign(x)` | -1, 0 or 1 | any | yes, jumps |
| `mod` | `mod(a, b)` | Remainder with the sign of b; a if b is 0; 0 if a is a multiple of a fraction b apart from rounding | common | yes, jumps |
| `rem` | `rem(a, b)` | Remainder with the sign of a; NaN if b is 0; 0 if a is a multiple of a fraction b apart from rounding | common | no |
| `hypot` | `hypot(a, b)` | Square root of a^2 + b^2 without overflow | common | no |

## Rounding

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `floor` | `floor(x)` | Next whole number towards minus infinity | none | yes, jumps |
| `ceil` | `ceil(x)` | Next whole number towards infinity | none | yes, jumps |
| `round` | `round(x)` | Nearest whole number; halves go away from zero | none | yes, jumps |
| `fix` | `fix(x)` | Next whole number towards zero | none | yes, jumps |

## Roots, exponentials and logarithms

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `sqrt` | `sqrt(x)` | Square root | root | yes |
| `exp` | `exp(x)` | Exponential function | none | yes |
| `log` | `log(x)` | Natural logarithm | none | yes |
| `log10` | `log10(x)` | Logarithm to base 10 | none | yes |
| `log2` | `log2(x)` | Logarithm to base 2 | none | no |
| `erf` | `erf(x)` | Error function | none | yes |
| `erfc` | `erfc(x)` | 1 - erf(x), accurate also where it is tiny | none | yes |

## Trigonometric and hyperbolic functions

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `sin` | `sin(x)` | Sine of an angle | none | yes |
| `cos` | `cos(x)` | Cosine of an angle | none | yes |
| `tan` | `tan(x)` | Tangent of an angle | none | yes |
| `asin` | `asin(x)` | Angle with this sine, in radians | none | yes |
| `acos` | `acos(x)` | Angle with this cosine, in radians | none | yes |
| `atan` | `atan(x)` | Angle with this tangent, in radians | none | yes |
| `atan2` | `atan2(y, x)` | Angle of the point (x, y) from -pi to pi | common to none | yes, jumps |
| `sinh` | `sinh(x)` | Hyperbolic sine | none | yes |
| `cosh` | `cosh(x)` | Hyperbolic cosine | none | yes |
| `tanh` | `tanh(x)` | Hyperbolic tangent | none | yes |
| `asinh` | `asinh(x)` | Inverse hyperbolic sine | none | yes |
| `acosh` | `acosh(x)` | Inverse hyperbolic cosine | none | yes |
| `atanh` | `atanh(x)` | Inverse hyperbolic tangent | none | yes |

## Conditions and comparisons

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `lt` | `lt(a, b)` | Whether elements are less, as a < b | common to none | yes, jumps |
| `le` | `le(a, b)` | Whether elements are less or equal, as a <= b | common to none | yes, jumps |
| `gt` | `gt(a, b)` | Whether elements are greater, as a > b | common to none | yes, jumps |
| `ge` | `ge(a, b)` | Whether elements are greater or equal, as a >= b | common to none | yes, jumps |
| `eq` | `eq(a, b)` | Whether elements are equal, as a == b | common to none | yes, jumps; not for continuous variables |
| `ne` | `ne(a, b)` | Whether elements are different, as a ~= b | common to none | yes, jumps; not for continuous variables |
| `and` | `and(a, b)` | Whether both are true, as a & b | any | yes, jumps |
| `or` | `or(a, b)` | Whether at least one is true, as a \| b | any | yes, jumps |
| `not` | `not(a)` | Whether it is false, as ~a | any | yes, jumps |
| `any` | `any(a), any(a, dim), any(a, 'all')` | Whether an element is not 0; NaN is left out | any | yes, jumps |
| `all` | `all(a), all(a, dim), all(a, 'all')` | Whether no element is 0 | any | yes, jumps |
| `isequal` | `isequal(a, b, ...)` | Whether sizes and all elements are equal; false if units do not fit | any | yes, jumps |
| `strcmp` | `strcmp(a, b)` | Whether texts are equal | any | no |
| `checked` | `checked(x, condition, 'message')` | x if the condition holds; otherwise the message is an error, so that a function can refuse its arguments; not in `.ssc` files | same | no |
| `isfinite` | `isfinite(x)` | Whether elements are neither infinite nor NaN | any | yes, jumps |
| `isinf` | `isinf(x)` | Whether elements are infinite | any | yes, jumps |
| `isnan` | `isnan(x)` | Whether elements are not a number | any | yes, jumps |

## Sums, products and differences

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `sum` | `sum(a), sum(a, dim), sum(a, 'all')` | Sum along a dimension | same | yes |
| `prod` | `prod(a), prod(a, dim), prod(a, 'all')` | Product along a dimension | power of count | yes |
| `mean` | `mean(a), mean(a, dim), mean(a, 'all')` | Average along a dimension | same | no |
| `cumsum` | `cumsum(a), cumsum(a, dim)` | Running sum along a dimension | same | yes |
| `cumprod` | `cumprod(a), cumprod(a, dim)` | Running product along a dimension | none | no |
| `movsum` | `movsum(a, k), movsum(a, [before after]), movsum(a, k, dim)` | Sum over a moving window of k elements, cut off at the ends | same | yes |
| `diff` | `diff(a), diff(a, n), diff(a, n, dim)` | Differences between neighbours, n times | same | yes |
| `trapz` | `trapz(y), trapz(x, y), trapz(x, y, dim)` | Area under straight lines through points | product | no |

## Minimum, maximum and order

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `min` | `[m, i] = min(a), min(a, b), min(a, [], dim)` | Smallest element and its position, or the smallest of two; NaN is left out | common | yes, jumps |
| `max` | `[m, i] = max(a), max(a, b), max(a, [], dim)` | Largest element and its position, or the largest of two; NaN is left out | common | yes, jumps |
| `sort` | `[s, i] = sort(a), sort(a, dim), sort(a, 'descend')` | Elements in order, and where they were; NaN counts as largest | same | no |
| `unique` | `[u, first, which] = unique(a)` | Different elements in ascending order, where each occurs first, and which one each element is | same | no |
| `find` | `[r, c] = find(a), find(a, n), find(a, n, 'last')` | Positions of elements that are not 0 | any | no |

## Linear algebra

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `dot` | `dot(a, b), dot(a, b, dim)` | Sum of products | product | yes |
| `cross` | `cross(a, b), cross(a, b, dim)` | Vector product along a dimension of size 3 | product | yes |
| `norm` | `norm(a), norm(a, p)` | Length of a vector, or largest stretch by a matrix; p is 1, 2, inf, 'fro', or any number for vectors | same | no |
| `inv` | `inv(m)` | Inverse of a square matrix | inverse | no |
| `det` | `det(m)` | Determinant of a square matrix | power of count | no |
| `trace` | `trace(m)` | Sum of the diagonal of a square matrix | same | no |

## Interpolation and polynomials

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `interp1` | `interp1(x, v, xq), interp1(v, xq), interp1(x, v, xq, 'linear', 'extrap')` | Straight lines through points given as vectors; outside them NaN, a number given instead of 'extrap', or the extended line | values | no |
| `polyfit` | `polyfit(x, y, n)` | Coefficients of the polynomial of degree n closest to points, highest power first | values | no |
| `polyval` | `polyval(p, x)` | Value of a polynomial with coefficients p, highest power first | same | no |

## Conversion

| Function | Usage | Result | Units | In equations |
|---|---|---|---|---|
| `value` | `value(a, 'unit'), value(a, 'unit', 'linear')` | Pure number in a unit; 'linear' treats a temperature as a difference | named | yes |
| `unit` | `unit(x)` | The number 1 in the unit of x, which may be a signal or variable whose value is not known yet; not in `.ssc` files | same | yes |
| `double` | `double(x)` | Truth values and enumeration members as numbers | none | yes |
| `logical` | `logical(x)` | Whether elements are not 0 | any | yes, jumps |
| `int32` | `int32(x)` | Rounded and limited to 32-bit whole numbers | none | yes, jumps |
| `uint32` | `uint32(x)` | Rounded and limited to 32-bit whole numbers from 0 | none | yes, jumps |
