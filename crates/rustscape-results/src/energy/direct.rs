//! The reversed motion of components whose equations are linear.
//!
//! Most parts of a circuit are as simple as `i = C dv/dt`: nothing but
//! parameters and conditions decides the factors of their variables. Then the
//! equations need to be solved only once, for any values. What follows from them
//! is a sum of what is given, each times a number, see [`Row`].
//!
//! Such a component also needs no search for losses that are mistaken for
//! storage. All its variables are `a + b s` in a motion at the pace `s`, so its
//! power is a polynomial of degree two in `s`, and half the difference between
//! ahead and back is always proportional to `s`.

use std::collections::HashMap;

use rustscape_ir::{BinaryOp, ExprId, Graph, Op, UnaryOp};

/// Factors smaller than this, relative to the largest, count as zero.
const NOTHING: f64 = 1e-12;

/// Pivots smaller than this, relative to the largest, are left to the general
/// method, which knows the values.
const CLEAR: f64 = 1e-6;

/// Whether expressions are linear in some variables. `given` tells for the time,
/// which is `None`, and for each variable by its number whether it only takes
/// part in the factors; `None` if it must not occur at all. Conditions are given.
pub(super) fn is_linear(
    graph: &Graph,
    roots: &[ExprId],
    conditions: &[ExprId],
    given: impl Fn(Option<usize>) -> Option<bool>,
) -> bool {
    // Whether each expression depends on a variable; absent if it is not linear.
    let mut varies: HashMap<ExprId, bool> = conditions.iter().map(|id| (*id, false)).collect();
    // Operands always have smaller numbers than what uses them.
    for id in graph.reachable(roots) {
        if varies.contains_key(&id) {
            continue;
        }
        let op = graph.op(id);
        let of = |id: &ExprId| varies.get(id).copied();
        let own = match op {
            Op::Constant(_) | Op::Parameter(_) => Some(false),
            Op::Time => given(None).map(|given| !given),
            Op::Variable(id) => given(Some(id.index())).map(|given| !given),
            Op::Unary(UnaryOp::Quiet | UnaryOp::Negate, a) => of(a),
            Op::Binary(BinaryOp::Add | BinaryOp::Subtract, a, b) => {
                of(a).zip(of(b)).map(|(a, b)| a || b)
            }
            Op::Binary(BinaryOp::Multiply, a, b) => {
                of(a).zip(of(b)).filter(|(a, b)| !(*a && *b)).map(|(a, b)| a || b)
            }
            Op::Binary(BinaryOp::Divide, a, b) => of(a).filter(|_| of(b) == Some(false)),
            Op::Select(c, a, b) => {
                of(a).zip(of(b)).filter(|_| of(c) == Some(false)).map(|(a, b)| a || b)
            }
            // Host functions and random numbers may give something else each time.
            Op::Unary(..) | Op::Binary(..) | Op::Lookup(..) | Op::Inside(..) => {
                op.operands().iter().all(|id| of(id) == Some(false)).then_some(false)
            }
            _ => None,
        };
        if let Some(own) = own {
            varies.insert(id, own);
        }
    }
    roots.iter().all(|id| varies.contains_key(id))
}

/// A variable as a sum: a constant plus others, each times a factor.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Row {
    symbol: usize,
    terms: Vec<(usize, f64)>,
    constant: f64,
}

impl Row {
    /// Sets the variable. It is in no sum itself.
    pub fn set(&self, values: &mut [f64]) {
        let terms = self.terms.iter().map(|(symbol, factor)| factor * values[*symbol]);
        values[self.symbol] = terms.fold(self.constant, |sum, term| sum + term);
    }
}

/// Linear equations `factors * values + constants = 0`.
pub(super) struct Equations<'a> {
    /// The number of variables, and a typical size of each.
    pub sizes: &'a [f64],
    /// Equation and variable of each factor.
    pub places: &'a [(usize, usize)],
    pub factors: &'a [f64],
    pub constants: &'a [f64],
    /// Variables that follow from the equations.
    pub free: &'a [usize],
    /// How each other variable changes in the reversed motion: whether its sign
    /// does, or `None` if not in such a simple way.
    pub negated: &'a [Option<bool>],
}

/// A product of two variables with its sign.
pub(super) type Product = (usize, usize, f64);

impl Equations<'_> {
    /// The variables that `wanted` names and that follow from the others, or
    /// `None` if the values decide whether the equations have a solution, and
    /// whether it gives one sum of the products.
    pub fn solve(&self, products: &[Product], wanted: &[usize]) -> Option<Vec<Row>> {
        let (count, height) = (self.sizes.len(), self.constants.len());
        // One column for each variable, in units of its size, and the constants.
        let mut rows = vec![vec![0.0; count + 1]; height];
        for ((row, symbol), factor) in self.places.iter().zip(self.factors) {
            rows[*row][*symbol] += factor * self.sizes[*symbol];
        }
        for (row, constant) in rows.iter_mut().zip(self.constants) {
            row[count] = *constant;
        }
        if !rows.iter().flatten().all(|x| x.is_finite()) {
            return None;
        }
        let largest = |row: &[f64]| {
            let sizes = self.free.iter().map(|k| (row[*k].abs(), *k));
            sizes.fold((0.0, 0), |most, own| if own.0 > most.0 { own } else { most })
        };
        for row in &mut rows {
            let most = largest(row).0;
            if most > 0.0 {
                for x in row {
                    *x /= most;
                }
            }
        }
        // What rounding can leave of each factor.
        let mut noise: Vec<Vec<f64>> =
            rows.iter().map(|row| row.iter().map(|x| NOTHING * x.abs()).collect()).collect();
        let (mut pivots, mut greatest) = (Vec::new(), 0.0_f64);
        while pivots.len() < height {
            let open = (pivots.len()..height).map(|row| (largest(&rows[row]), row));
            let ((size, column), row) = open.max_by(|a, b| a.0.0.total_cmp(&b.0.0))?;
            greatest = greatest.max(size);
            if size <= noise[row][column] || size == 0.0 {
                break;
            }
            if size < CLEAR * greatest {
                return None;
            }
            let step = pivots.len();
            rows.swap(step, row);
            noise.swap(step, row);
            let pivot = rows[step][column];
            rows[step].iter_mut().for_each(|x| *x /= pivot);
            noise[step].iter_mut().for_each(|x| *x /= pivot.abs());
            let (own, limits) = (rows[step].clone(), noise[step].clone());
            for other in (0..height).filter(|other| *other != step) {
                let factor = rows[other][column];
                if factor != 0.0 {
                    for k in 0..=count {
                        rows[other][k] -= factor * own[k];
                        noise[other][k] += factor.abs() * limits[k];
                    }
                    rows[other][column] = 0.0;
                }
            }
            pivots.push(column);
        }
        for (row, noise) in rows.iter_mut().zip(&noise) {
            let small = row.iter_mut().zip(noise).filter(|(x, noise)| x.abs() <= **noise);
            small.for_each(|(x, _)| *x = 0.0);
        }
        let (known, rest) = rows.split_at(pivots.len());
        let solved = rest.iter().all(|row| self.holds_reversed(row));
        let single = || self.is_unique(products, (known, &pivots));
        if !solved || !single() {
            return None;
        }
        let made = known.iter().zip(&pivots).filter(|(_, own)| wanted.contains(own));
        let made = made.map(|(row, own)| {
            let size = self.sizes[*own];
            let terms = (0..count).filter(|k| k != own && row[*k] != 0.0);
            let terms = terms.map(|k| (k, -row[k] * size / self.sizes[k])).collect();
            Row { symbol: *own, terms, constant: -row[count] * size }
        });
        Some(made.collect())
    }

    /// Whether an equation between given variables holds in the reversed motion
    /// because it holds in the present one: all of it changes its sign, or
    /// nothing does.
    fn holds_reversed(&self, row: &[f64]) -> bool {
        let count = self.sizes.len();
        let given = (0..count).filter(|k| row[*k] != 0.0).map(|k| self.negated[k]);
        let constant = (row[count] != 0.0).then_some(Some(false));
        let mut signs = given.chain(constant);
        let Some(first) = signs.next() else { return true };
        first.is_some() && signs.all(|sign| sign == first)
    }

    /// Whether what the equations leave open makes no difference to the sum of
    /// the products, whatever the values are.
    fn is_unique(&self, products: &[Product], (rows, pivots): (&[Vec<f64>], &[usize])) -> bool {
        let count = self.sizes.len();
        // Each variable as a sum of those that are given or open.
        let sum = |symbol: usize| -> Vec<f64> {
            if let Some(place) = pivots.iter().position(|own| *own == symbol) {
                let mut sum: Vec<f64> = rows[place].iter().map(|x| -x).collect();
                sum[symbol] = 0.0;
                return sum;
            }
            let mut sum = vec![0.0; count + 1];
            sum[symbol] = 1.0;
            sum
        };
        let products: Vec<(Vec<f64>, Vec<f64>, f64)> = products
            .iter()
            .map(|(a, b, sign)| (sum(*a), sum(*b), sign * self.sizes[*a] * self.sizes[*b]))
            .collect();
        let largest = products.iter().fold(0.0_f64, |most, own| most.max(own.2.abs()));
        self.free.iter().filter(|own| !pivots.contains(own)).all(|open| {
            (0..=count).all(|k| {
                let (mut change, mut size) = (0.0, 0.0);
                for (a, b, scale) in &products {
                    let part = scale * (a[*open] * b[k] + b[*open] * a[k]);
                    change += part;
                    size += part.abs();
                }
                f64::abs(change) <= NOTHING * (size + largest)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use rustscape_ir::{ParameterId, Shape, VariableId};

    use super::*;

    #[test]
    fn only_factors_without_variables_are_linear() {
        let mut graph = Graph::default();
        let atom = |graph: &mut Graph, k| graph.variable(VariableId::from_index(k), Shape::SCALAR);
        let (x, y) = (atom(&mut graph, 0), atom(&mut graph, 1));
        let p = graph.parameter(ParameterId::from_index(0));
        let time = graph.time();
        let scaled = graph.binary(BinaryOp::Divide, x, p);
        let sum = graph.binary(BinaryOp::Add, scaled, p);
        let product = graph.binary(BinaryOp::Multiply, x, y);
        let inverse = graph.binary(BinaryOp::Divide, p, x);
        let size = graph.unary(UnaryOp::Abs, x);
        let step = graph.unary(UnaryOp::Floor, x);
        let ramp = graph.binary(BinaryOp::Multiply, time, x);
        let condition = graph.binary(BinaryOp::Less, x, p);
        let either = graph.select(condition, scaled, sum);
        let linear = |id| is_linear(&graph, &[id], &[condition], |own| own.map(|_| false));
        assert!([sum, either].into_iter().all(linear));
        assert!(![product, inverse, size, step, ramp].into_iter().any(linear));
        assert!(!is_linear(&graph, &[either], &[], |own| own.map(|_| false)));
        // If y and the time are given, products with them are linear in x.
        let in_x = |id| is_linear(&graph, &[id], &[condition], |own| Some(own != Some(0)));
        assert!([sum, product, ramp].into_iter().all(in_x) && !in_x(inverse) && !in_x(size));
    }

    /// `i = 2 dv/dt` and `v = p - n`, for the variables p, n, v, dv/dt and i.
    fn capacitor(products: &[Product], constants: &[f64]) -> Option<Vec<Row>> {
        let equations = Equations {
            sizes: &[1.0, 1.0, 10.0, 1e3, 1e-3],
            places: &[(0, 4), (0, 3), (1, 2), (1, 0), (1, 1)],
            factors: &[1.0, -2.0, 1.0, -1.0, 1.0],
            constants,
            free: &[0, 1, 4],
            negated: &[None, None, Some(false), Some(true), None],
        };
        equations.solve(products, &[0, 1, 4])
    }

    #[test]
    fn a_potential_that_makes_no_difference_may_stay_open() {
        let rows = capacitor(&[(4, 0, 1.0), (4, 1, -1.0)], &[0.0, 0.0]).unwrap();
        // Forwards 6 A enter at 5 V and leave at 2 V; backwards the rate is -3 V/s.
        let mut values = [5.0, 2.0, 3.0, -3.0, 6.0];
        for row in &rows {
            row.set(&mut values);
        }
        let [p, n, v, _, i] = values;
        assert!((i + 6.0).abs() < 1e-14 && (p - n - v).abs() < 1e-14, "{values:?}");
        // The power at one end alone depends on it.
        assert_eq!(capacitor(&[(4, 0, 1.0)], &[0.0, 0.0]), None);
    }

    #[test]
    fn equations_between_given_values_must_hold_backwards() {
        // x = rate, x = x0 and rate = 3 of a quantity whose rate changes its sign.
        let given = |factors: &[f64], constant: f64| {
            let equations = Equations {
                sizes: &[1.0, 1.0],
                places: &[(0, 0), (0, 1)],
                factors,
                constants: &[constant],
                free: &[],
                negated: &[Some(false), Some(true)],
            };
            equations.solve(&[], &[])
        };
        assert_eq!(given(&[1.0, 0.0], -2.0), Some(Vec::new()));
        assert_eq!(given(&[0.0, 1.0], 0.0), Some(Vec::new()));
        assert_eq!(given(&[0.0, 1.0], -3.0), None);
        assert_eq!(given(&[1.0, -1.0], 0.0), None);
        assert_eq!(given(&[f64::NAN, 0.0], 0.0), None);
    }
}
