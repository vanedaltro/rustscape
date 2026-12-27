//! The last results as far as the window has them. The engine keeps the rest,
//! until it begins with another model or ends.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Deref;
use std::rc::Rc;

use super::plot::{self, Piece};
use crate::engine::{Column, Results};

/// The values of a column. The window is drawn again with each letter that
/// somebody writes, and millions of values cannot be read each time.
#[derive(Debug, Default)]
pub struct Values {
    all: Vec<f64>,
    /// The least and the greatest finite value.
    ends: Vec<f64>,
    /// The points for a drawing that is so many pixels wide.
    drawn: RefCell<(f64, Rc<Vec<Piece>>)>,
}

impl Values {
    fn new(all: Vec<f64>) -> Self {
        let ends = plot::ends(&all).map_or_else(Vec::new, |(low, high)| vec![low, high]);
        Self { all, ends, drawn: RefCell::default() }
    }

    /// Two values between which all others are, or nothing if none is finite.
    pub fn ends(&self) -> &[f64] {
        &self.ends
    }

    /// The pieces of the curve for a drawing that is `wide`.
    pub fn pieces(&self, times: &[f64], wide: f64) -> Rc<Vec<Piece>> {
        let mut drawn = self.drawn.borrow_mut();
        if drawn.0 != wide {
            *drawn = (wide, Rc::new(plot::thinned(times, &self.all, wide)));
        }
        drawn.1.clone()
    }
}

impl Deref for Values {
    type Target = [f64];

    fn deref(&self) -> &[f64] {
        &self.all
    }
}

/// Results with the columns that have arrived.
#[derive(Debug, Default)]
pub struct Kept {
    results: Results,
    /// Columns by their numbers, where 0 has the times.
    values: BTreeMap<usize, Rc<Values>>,
    /// Whether the engine still has the others.
    there: bool,
}

impl Kept {
    /// Results that the engine has just given.
    pub fn new(results: Results) -> Self {
        Self { results, values: BTreeMap::new(), there: true }
    }

    /// Says that the engine has these results no longer.
    pub fn release(&mut self) {
        self.there = false;
    }

    /// All of the results.
    #[cfg(not(target_family = "wasm"))]
    pub fn results(&self) -> &Results {
        &self.results
    }

    /// The recorded variables, without the times.
    pub fn columns(&self) -> &[Column] {
        &self.results.columns
    }

    /// The number of a variable for the engine.
    pub fn number(&self, name: &str) -> Option<usize> {
        self.columns().iter().position(|own| own.name == name).map(|own| own + 1)
    }

    /// The values of a column, if they have arrived.
    pub fn values(&self, number: usize) -> Option<&Rc<Values>> {
        self.values.get(&number)
    }

    /// Takes a column. One of another length does not belong to these results.
    pub fn take(&mut self, number: usize, values: Vec<f64>) {
        if values.len() == self.results.rows {
            self.values.insert(number, Rc::new(Values::new(values)));
        }
    }

    /// Whether a column is here or can still be asked for.
    pub fn offers(&self, number: usize) -> bool {
        self.there || self.values.contains_key(&number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_kept_until_its_width_changes() {
        let own = Values::new(vec![1.0, f64::NAN, 3.0]);
        assert_eq!(own.ends(), [1.0, 3.0]);
        let times = [0.0, 1.0, 2.0];
        let first = own.pieces(&times, 100.0);
        assert_eq!(*first, [[(0.0, 1.0)], [(2.0, 3.0)]]);
        assert!(Rc::ptr_eq(&first, &own.pieces(&times, 100.0)));
        assert!(!Rc::ptr_eq(&first, &own.pieces(&times, 50.0)));
    }

    #[test]
    fn only_columns_that_are_here_are_offered_after_the_engine_went_on() {
        let column = |name: &str| Column { name: name.into(), unit: "V".into(), last: None };
        let columns = vec![column("a"), column("b")];
        let mut kept = Kept::new(Results { rows: 2, columns, ..Results::default() });
        assert_eq!((kept.number("b"), kept.number("c")), (Some(2), None));
        assert!(kept.offers(1) && kept.offers(2));
        kept.take(1, vec![3.0, 4.0]);
        kept.release();
        assert!(kept.offers(1) && !kept.offers(2));
        // The engine has nothing to give after a mistake.
        kept.take(2, Vec::new());
        assert!(kept.values(2).is_none() && kept.values(1).is_some());
    }
}
