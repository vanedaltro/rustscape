//! Expressions in equations.

use pyo3::class::basic::CompareOp;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use rustscape::{BinaryOp, Expr as Inner, ExprKind, Origin, UnaryOp};

use super::{Identity, choose, here};

/// Something in an equation: a number with a unit, a variable, a parameter, or
/// what was computed from them.
///
/// `+ - * / ** %`, `abs`, comparisons, and `& | ~` for conditions give new
/// expressions. A number without a unit has none; see `quantity`.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Expr {
    pub inner: Inner,
    pub owner: Owner,
}

/// The component and the library whose names an expression contains.
#[derive(Debug, Clone, Copy, Default)]
pub struct Owner {
    pub component: Option<Identity>,
    pub library: Option<Identity>,
}

/// Gives a name the place where it is used, instead of that where it was
/// declared, so that messages point at the use.
fn used(py: Python<'_>, inner: &Inner) -> PyResult<Inner> {
    let is_name = matches!(
        inner.kind(),
        ExprKind::Variable(_)
            | ExprKind::Parameter(_)
            | ExprKind::Across(..)
            | ExprKind::DomainParameter(..)
            | ExprKind::Member(..)
    );
    Ok(if is_name { Inner::new(inner.kind().clone(), here(py)?) } else { inner.clone() })
}

/// An operand: an expression or a number.
pub struct Operand {
    pub inner: Inner,
    pub owner: Owner,
}

impl<'py> FromPyObject<'_, 'py> for Operand {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(own) = object.cast::<Expr>() {
            let Expr { inner, owner } = own.get();
            return Ok(Self { inner: used(object.py(), inner)?, owner: *owner });
        }
        let Ok(value) = object.extract::<f64>() else {
            let kind = object.get_type().name()?.to_string();
            let text = format!("expected an expression or a number, not {kind}");
            return Err(PyTypeError::new_err(text));
        };
        let kind = ExprKind::Number { value, unit: None, difference: false };
        Ok(Self { inner: Inner::new(kind, here(object.py())?), owner: Owner::default() })
    }
}

impl Operand {
    /// A number is meant in this unit.
    pub fn in_unit(self, unit: &str) -> Inner {
        match self.inner.kind() {
            ExprKind::Number { value, unit: None, .. } => {
                let (value, unit) = (*value, Some(unit.to_owned()));
                let kind = ExprKind::Number { value, unit, difference: false };
                Inner::new(kind, self.inner.origin().clone())
            }
            _ => self.inner,
        }
    }
}

/// What several expressions have in common.
fn common(py: Python<'_>, owners: &[Owner]) -> PyResult<Owner> {
    let mut found = Owner::default();
    for Owner { component, library } in owners {
        if let Some(own) = component {
            found.component.get_or_insert(*own).check(py, *own, "expression", "component")?;
        }
        if let Some(own) = library {
            found.library.get_or_insert(*own).check(py, *own, "function", "library")?;
        }
    }
    Ok(found)
}

impl Expr {
    pub fn new(inner: Inner, owner: Identity) -> Self {
        Self { inner, owner: Owner { component: Some(owner), library: None } }
    }

    fn make(py: Python<'_>, owners: &[Owner], kind: impl FnOnce() -> ExprKind) -> PyResult<Self> {
        let owner = common(py, owners)?;
        Ok(Self { inner: Inner::new(kind(), here(py)?), owner })
    }

    fn unary(&self, py: Python<'_>, op: UnaryOp) -> PyResult<Self> {
        let own = used(py, &self.inner)?;
        Self::make(py, &[self.owner], || ExprKind::Unary(op, own))
    }

    /// An operation with something that may not be an operand, so that Python
    /// can try the other side.
    fn binary(
        &self,
        py: Python<'_>,
        other: &Bound<'_, PyAny>,
        is_swapped: bool,
        kind: impl FnOnce(Inner, Inner) -> ExprKind,
    ) -> PyResult<Py<PyAny>> {
        let Ok(other) = other.extract::<Operand>() else { return Ok(py.NotImplemented()) };
        let own = used(py, &self.inner)?;
        let made = Self::make(py, &[self.owner, other.owner], || {
            let other = other.inner;
            if is_swapped { kind(other, own) } else { kind(own, other) }
        });
        Ok(Py::new(py, made?)?.into_any())
    }
}

fn operation(op: BinaryOp) -> impl FnOnce(Inner, Inner) -> ExprKind {
    move |a, b| ExprKind::Binary(op, a, b)
}

const UNARY: [(&str, UnaryOp); 24] = [
    ("quiet", UnaryOp::Quiet),
    ("not", UnaryOp::Not),
    ("abs", UnaryOp::Abs),
    ("sign", UnaryOp::Sign),
    ("floor", UnaryOp::Floor),
    ("ceil", UnaryOp::Ceil),
    ("sqrt", UnaryOp::Sqrt),
    ("exp", UnaryOp::Exp),
    ("log", UnaryOp::Ln),
    ("log10", UnaryOp::Log10),
    ("sin", UnaryOp::Sin),
    ("cos", UnaryOp::Cos),
    ("tan", UnaryOp::Tan),
    ("asin", UnaryOp::Asin),
    ("acos", UnaryOp::Acos),
    ("atan", UnaryOp::Atan),
    ("sinh", UnaryOp::Sinh),
    ("cosh", UnaryOp::Cosh),
    ("tanh", UnaryOp::Tanh),
    ("asinh", UnaryOp::Asinh),
    ("acosh", UnaryOp::Acosh),
    ("atanh", UnaryOp::Atanh),
    ("erf", UnaryOp::Erf),
    ("erfc", UnaryOp::Erfc),
];

const BINARY: [(&str, BinaryOp); 4] = [
    ("atan2", BinaryOp::Atan2),
    ("minimum", BinaryOp::Minimum),
    ("maximum", BinaryOp::Maximum),
    ("multiply", BinaryOp::Multiply),
];

#[pymethods]
impl Expr {
    /// Tells NumPy to leave operations with its numbers to this class.
    #[classattr]
    #[allow(non_upper_case_globals)]
    const __array_ufunc__: Option<u8> = None;

    /// The derivative by time.
    fn der(&self, py: Python<'_>) -> PyResult<Self> {
        Self::make(py, &[self.owner], || ExprKind::Derivative(self.inner.clone()))
    }

    /// The value just before the present event, for use in event updates.
    fn previous(&self, py: Python<'_>) -> PyResult<Self> {
        Self::make(py, &[self.owner], || ExprKind::Previous(self.inner.clone()))
    }

    /// Applies a function of one value by its name; see `rustscape.build`.
    fn apply(&self, py: Python<'_>, function: &str) -> PyResult<Self> {
        self.unary(py, choose(py, "function", function, &UNARY)?)
    }

    /// Applies a function of two values by its name; see `rustscape.build`.
    fn combine(&self, py: Python<'_>, function: &str, other: Operand) -> PyResult<Self> {
        let (op, own) = (choose(py, "function", function, &BINARY)?, used(py, &self.inner)?);
        Self::make(py, &[self.owner, other.owner], || ExprKind::Binary(op, own, other.inner))
    }

    /// Uses this as a condition: `yes` if it is true, otherwise `no`.
    fn select(&self, py: Python<'_>, yes: Operand, no: Operand) -> PyResult<Self> {
        Self::make(py, &[self.owner, yes.owner, no.owner], || {
            ExprKind::Select(self.inner.clone(), yes.inner, no.inner)
        })
    }

    /// The element of an array at a row and column, counted from zero.
    #[pyo3(signature = (row, column=0))]
    fn at(&self, py: Python<'_>, row: u32, column: u32) -> PyResult<Self> {
        Self::make(py, &[self.owner], || ExprKind::Element(self.inner.clone(), row, column))
    }

    /// The transposed matrix.
    fn transpose(&self, py: Python<'_>) -> PyResult<Self> {
        Self::make(py, &[self.owner], || ExprKind::Transpose(self.inner.clone()))
    }

    fn __add__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, operation(BinaryOp::Add))
    }

    fn __radd__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, operation(BinaryOp::Add))
    }

    fn __sub__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, operation(BinaryOp::Subtract))
    }

    fn __rsub__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, operation(BinaryOp::Subtract))
    }

    fn __mul__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, ExprKind::Product)
    }

    fn __rmul__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, ExprKind::Product)
    }

    fn __truediv__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, operation(BinaryOp::Divide))
    }

    fn __rtruediv__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, operation(BinaryOp::Divide))
    }

    fn __mod__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, operation(BinaryOp::Modulo))
    }

    fn __rmod__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, operation(BinaryOp::Modulo))
    }

    fn __pow__(
        &self,
        py: Python<'_>,
        other: &Bound<'_, PyAny>,
        modulo: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        if modulo.is_some() {
            return Ok(py.NotImplemented());
        }
        self.binary(py, other, false, operation(BinaryOp::Power))
    }

    fn __rpow__(
        &self,
        py: Python<'_>,
        other: &Bound<'_, PyAny>,
        modulo: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        if modulo.is_some() {
            return Ok(py.NotImplemented());
        }
        self.binary(py, other, true, operation(BinaryOp::Power))
    }

    fn __and__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, operation(BinaryOp::And))
    }

    fn __or__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, false, operation(BinaryOp::Or))
    }

    fn __rand__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, operation(BinaryOp::And))
    }

    fn __ror__(&self, py: Python<'_>, other: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        self.binary(py, other, true, operation(BinaryOp::Or))
    }

    fn __invert__(&self, py: Python<'_>) -> PyResult<Self> {
        self.unary(py, UnaryOp::Not)
    }

    fn __neg__(&self, py: Python<'_>) -> PyResult<Self> {
        self.unary(py, UnaryOp::Negate)
    }

    fn __pos__(slf: Bound<'_, Self>) -> Bound<'_, Self> {
        slf
    }

    fn __abs__(&self, py: Python<'_>) -> PyResult<Self> {
        self.unary(py, UnaryOp::Abs)
    }

    fn __richcmp__(
        &self,
        py: Python<'_>,
        other: &Bound<'_, PyAny>,
        op: CompareOp,
    ) -> PyResult<Py<PyAny>> {
        let op = match op {
            CompareOp::Lt => BinaryOp::Less,
            CompareOp::Le => BinaryOp::LessEqual,
            CompareOp::Gt => BinaryOp::Greater,
            CompareOp::Ge => BinaryOp::GreaterEqual,
            CompareOp::Eq => BinaryOp::Equal,
            CompareOp::Ne => BinaryOp::NotEqual,
        };
        self.binary(py, other, false, operation(op))
    }

    /// Without this, `a < b < c` and `if a < b` would silently mean something
    /// else.
    fn __bool__(&self) -> PyResult<bool> {
        Err(PyTypeError::new_err(
            "an expression is neither true nor false while a model is built; use `select`, \
             and `&`, `|` and `~` instead of `and`, `or` and `not`",
        ))
    }

    fn __repr__(&self) -> String {
        match (self.inner.kind(), self.inner.origin()) {
            (ExprKind::Number { value, unit, .. }, _) => {
                format!("<rustscape.build.Expr {value} {}>", unit.as_deref().unwrap_or("1"))
            }
            (_, Origin::Source { file, line, .. }) => {
                format!("<rustscape.build.Expr from {file}:{line}>")
            }
            (_, Origin::Generated { .. }) => "<rustscape.build.Expr>".to_owned(),
        }
    }
}

/// A number with a unit. A temperature is a point on its scale, unless
/// `difference` is true.
#[pyfunction]
#[pyo3(signature = (value, unit="1", *, difference=false))]
pub fn quantity(py: Python<'_>, value: f64, unit: &str, difference: bool) -> PyResult<Expr> {
    let unit = Some(unit.to_owned());
    Expr::make(py, &[], || ExprKind::Number { value, unit, difference })
}

/// An array from rows of expressions or numbers.
#[pyfunction]
pub fn array(py: Python<'_>, rows: Vec<Vec<Operand>>) -> PyResult<Expr> {
    let owners: Vec<_> = rows.iter().flatten().map(|own| own.owner).collect();
    let row = |row: Vec<Operand>| row.into_iter().map(|own| own.inner).collect();
    let rows = rows.into_iter().map(row).collect();
    Expr::make(py, &owners, || ExprKind::Array(rows))
}

/// The time of the simulation.
#[pyfunction]
pub fn time(py: Python<'_>) -> PyResult<Expr> {
    Expr::make(py, &[], || ExprKind::Time)
}

/// Checks that expressions belong together, and joins them.
pub fn join(
    py: Python<'_>,
    library: Owner,
    parts: Vec<Operand>,
    kind: impl FnOnce(Vec<Inner>) -> ExprKind,
) -> PyResult<Expr> {
    let owners: Vec<_> = parts.iter().map(|own| own.owner).chain([library]).collect();
    let parts = parts.into_iter().map(|own| own.inner).collect();
    Expr::make(py, &owners, || kind(parts))
}
