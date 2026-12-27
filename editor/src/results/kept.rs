//! The last results as far as the window has them. The engine keeps the rest,
//! until it begins with another model or ends.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Deref;
use std::rc::Rc;

use super::plot::{self, Piece, Span};
use gpui::SharedString;

use crate::engine::{Column, Part, Results};
use crate::motion::Scene;

/// The points for a span of time and a drawing that is so many pixels wide.
type Drawn = ((Span, f64), Rc<Vec<Piece>>);

/// The values of a column. The window is drawn again with each letter that
/// somebody writes, and millions of values cannot be read each time.
#[derive(Debug, Default)]
pub struct Values {
    all: Vec<f64>,
    /// The points that were drawn last.
    drawn: RefCell<Drawn>,
}

impl Values {
    fn new(all: Vec<f64>) -> Self {
        Self { all, drawn: RefCell::default() }
    }

    fn append(&mut self, more: &[f64]) {
        self.all.extend(more);
        self.drawn = RefCell::default();
    }

    /// The pieces of the curve in a span of time, for a drawing that is `wide`.
    pub fn pieces(&self, times: &[f64], span: Span, wide: f64) -> Rc<Vec<Piece>> {
        let mut drawn = self.drawn.borrow_mut();
        if drawn.0 != (span, wide) {
            *drawn = ((span, wide), Rc::new(plot::thinned(times, &self.all, span, wide)));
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
    /// How the mechanisms move, or why this cannot be shown.
    scene: Option<Moving>,
    /// Whether the engine still has the others.
    there: bool,
    /// Whether the run goes on, so that columns become longer.
    live: bool,
}

/// How mechanisms move, or why this cannot be shown.
pub type Moving = Result<Rc<Scene>, SharedString>;

impl Kept {
    /// Results that the engine has just given.
    pub fn new(results: Results) -> Self {
        Self { results, values: BTreeMap::new(), scene: None, there: true, live: false }
    }

    /// A run that goes on.
    pub fn live(results: Results) -> Self {
        Self { live: true, there: false, ..Self::new(results) }
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    /// Takes what is new of a run that goes on. Columns that somebody has just
    /// asked for come from their beginning.
    pub fn append(&mut self, parts: &[Part]) {
        for own in parts.iter().filter(|_| self.live) {
            let values = self.values.entry(own.index).or_insert_with(|| Rc::new(Values::default()));
            if values.len() != own.from {
                continue;
            }
            match Rc::get_mut(values) {
                Some(values) => values.append(&own.values),
                // The window still draws the old ones.
                None => *values = Rc::new(Values::new([values.as_ref(), &own.values[..]].concat())),
            }
            let column = own.index.checked_sub(1).and_then(|at| self.results.columns.get_mut(at));
            if let (Some(column), Some(last)) = (column, own.values.last()) {
                column.last = Some(*last);
            }
        }
    }

    /// Says that the engine has these results no longer.
    pub fn release(&mut self) {
        self.there = false;
        self.live = false;
        if let Some(Ok(own)) = &self.scene {
            own.end();
        }
    }

    /// Whether there was no run yet.
    pub fn is_empty(&self) -> bool {
        self.columns().is_empty()
    }

    /// How the mechanisms move, if this has arrived.
    pub fn scene(&self) -> Option<&Moving> {
        self.scene.as_ref()
    }

    pub fn take_scene(&mut self, scene: Moving) {
        self.scene = Some(scene);
    }

    /// What the run gave beside the curves.
    pub fn results(&self) -> &Results {
        &self.results
    }

    /// Whether the engine still has these results.
    pub fn is_there(&self) -> bool {
        self.there
    }

    /// The recorded times, if they have arrived.
    pub fn times(&self) -> Option<&Rc<Values>> {
        self.values(0).filter(|own| !own.is_empty())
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
        self.there || self.live || self.values.contains_key(&number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_kept_until_it_shows_something_else() {
        let own = Values::new(vec![1.0, f64::NAN, 3.0]);
        let times = [0.0, 1.0, 2.0];
        let pieces = |span, wide| own.pieces(&times, span, wide);
        let first = pieces((0.0, 2.0), 100.0);
        assert_eq!(*first, [[(0.0, 1.0)], [(2.0, 3.0)]]);
        assert!(Rc::ptr_eq(&first, &pieces((0.0, 2.0), 100.0)));
        assert!(!Rc::ptr_eq(&first, &pieces((0.0, 2.0), 50.0)));
        assert_eq!(*pieces((0.0, 0.5), 50.0), [[(0.0, 1.0)]]);
    }

    #[test]
    fn a_run_that_goes_on_makes_curves_longer() {
        let column = Column { name: "a".into(), unit: "V".into(), last: None };
        let mut kept = Kept::live(Results { columns: vec![column], ..Results::default() });
        let part = |index, from, values: &[f64]| Part { index, from, values: values.to_vec() };
        kept.append(&[part(0, 0, &[0.0, 1.0])]);
        let drawn = kept.times().unwrap().clone();
        kept.append(&[part(0, 2, &[2.0]), part(1, 0, &[5.0, 6.0, 7.0])]);
        assert_eq!((drawn.len(), &kept.times().unwrap()[..]), (2, &[0.0, 1.0, 2.0][..]));
        assert_eq!(kept.values(1).unwrap()[..], [5.0, 6.0, 7.0]);
        assert_eq!(kept.columns()[0].last, Some(7.0));
        // What does not fit is left out.
        kept.append(&[part(1, 9, &[1.0])]);
        assert_eq!(kept.values(1).unwrap().len(), 3);
        assert!(kept.offers(1) && !kept.is_there());
        kept.release();
        kept.append(&[part(1, 3, &[1.0])]);
        assert!(kept.values(1).unwrap().len() == 3 && !kept.is_live());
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
