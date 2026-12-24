"""Building models in Python.

A `Library` holds domains and components. A `Component` gets its parameters,
variables, nodes and equations by methods, and `Component.finish` completes it:

    from rustscape.build import Library, der

    library = Library()
    tank = library.component("tank")
    tau = tank.parameter("tau", 2, "s")
    level = tank.variable("level", "m", initial=1)
    tank.equation(tau * der(level), -level)
    model = library.model(tank.finish())

Equations are written with the usual operators. Conditions use `&`, `|` and `~`
instead of `and`, `or` and `not`. Messages about the model name the lines of the
program that built it.
"""

from __future__ import annotations

from collections.abc import Callable
from typing import TypeAlias

from ._native import (
    Child,
    Component,
    Definition,
    Domain,
    Expr,
    Function,
    Library,
    Node,
    Table,
    array,
    quantity,
    time,
)

#: What equations accept: an expression or a number.
Operand: TypeAlias = Expr | float

__all__ = [
    "Child",
    "Component",
    "Definition",
    "Domain",
    "Expr",
    "Function",
    "Library",
    "Node",
    "Operand",
    "Table",
    "acos",
    "acosh",
    "array",
    "asin",
    "asinh",
    "atan",
    "atan2",
    "atanh",
    "ceil",
    "cos",
    "cosh",
    "der",
    "erf",
    "erfc",
    "exp",
    "floor",
    "log",
    "log10",
    "maximum",
    "minimum",
    "multiply",
    "previous",
    "quantity",
    "quiet",
    "select",
    "sign",
    "sin",
    "sinh",
    "sqrt",
    "tan",
    "tanh",
    "time",
]


def _expr(value: Operand) -> Expr:
    return value if isinstance(value, Expr) else quantity(value)


def der(value: Expr) -> Expr:
    """The derivative by time."""
    return value.der()


def previous(value: Expr) -> Expr:
    """The value just before the present event, for use in event updates."""
    return value.previous()


def select(condition: Expr, yes: Operand, no: Operand) -> Expr:
    """`yes` while the condition is true, otherwise `no`."""
    return condition.select(yes, no)


def _unary(name: str, text: str) -> Callable[[Operand], Expr]:
    def function(value: Operand) -> Expr:
        return _expr(value).apply(name)

    function.__name__ = function.__qualname__ = name
    function.__doc__ = text
    return function


def _binary(name: str, text: str) -> Callable[[Operand, Operand], Expr]:
    def function(first: Operand, second: Operand) -> Expr:
        return _expr(first).combine(name, second)

    function.__name__ = function.__qualname__ = name
    function.__doc__ = text
    return function


sqrt = _unary("sqrt", "The square root.")
exp = _unary("exp", "The exponential function.")
log = _unary("log", "The natural logarithm.")
log10 = _unary("log10", "The decimal logarithm.")
sin = _unary("sin", "The sine of an angle.")
cos = _unary("cos", "The cosine of an angle.")
tan = _unary("tan", "The tangent of an angle.")
asin = _unary("asin", "The angle with this sine.")
acos = _unary("acos", "The angle with this cosine.")
atan = _unary("atan", "The angle with this tangent.")
sinh = _unary("sinh", "The hyperbolic sine.")
cosh = _unary("cosh", "The hyperbolic cosine.")
tanh = _unary("tanh", "The hyperbolic tangent.")
asinh = _unary("asinh", "The inverse hyperbolic sine.")
acosh = _unary("acosh", "The inverse hyperbolic cosine.")
atanh = _unary("atanh", "The inverse hyperbolic tangent.")
erf = _unary("erf", "The error function.")
erfc = _unary("erfc", "One minus the error function.")
floor = _unary("floor", "The largest whole number that is not above the value.")
ceil = _unary("ceil", "The smallest whole number that is not below the value.")
sign = _unary("sign", "1 for positive, -1 for negative values, and 0 for zero.")
quiet = _unary("quiet", "The value without events at the conditions inside it.")
atan2 = _binary("atan2", "The angle of a point with the height `first` and width `second`.")
minimum = _binary("minimum", "The smaller of two values.")
maximum = _binary("maximum", "The larger of two values.")
multiply = _binary("multiply", "The product of each element; `*` multiplies matrices.")
