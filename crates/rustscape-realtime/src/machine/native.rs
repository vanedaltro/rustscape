//! Runs the programs of a plan as native code.

use std::collections::BTreeMap;

use rustscape_compile::native::{self, Acceleration, Accelerator, Listing, Operand};

use super::{Code, Codes, Machine, Point, Step};
use crate::program::index;

impl Codes {
    /// All programs.
    fn each(&mut self) -> [&mut Code; 9] {
        [
            &mut self.conditions,
            &mut self.residuals,
            &mut self.linearised,
            &mut self.definitions,
            &mut self.watch,
            &mut self.react,
            &mut self.during,
            &mut self.decide,
            &mut self.follow,
        ]
    }
}

impl Machine {
    /// Runs a program as native code from now on, if the accelerator can translate
    /// it.
    pub fn accelerate(
        &self,
        code: &mut Code,
        accelerator: &dyn Accelerator,
        account: &mut Acceleration,
    ) {
        // It cannot be translated again, as its results have moved.
        if code.fast.0.is_some() {
            return;
        }
        let (listing, results) = self.listing(code);
        code.fast.0 = account.translate(accelerator, &listing);
        if code.fast.0.is_some() {
            code.results = results;
        }
    }

    /// The same for all programs of a plan.
    pub fn accelerate_all(
        &self,
        codes: &mut Codes,
        accelerator: &dyn Accelerator,
        account: &mut Acceleration,
    ) {
        for code in codes.each() {
            self.accelerate(code, accelerator, account);
        }
    }

    /// The same program for an accelerator, and where its results are then. Those
    /// that are computed get places at the beginning of the work space. All others
    /// stay where they are, as they are read only when they are used.
    fn listing(&self, code: &Code) -> (Listing, Vec<u32>) {
        let (work, constants) = (index(self.layout.work), index(self.layout.constants));
        let operand = |place: u32| match place {
            place if place >= constants => Operand::Constant(self.memory[place as usize]),
            place if place >= work => Operand::Step(place - work),
            place => Operand::Place(place),
        };
        let point = |(places, count): Point| places[..count].iter().copied().map(operand).collect();
        let step = |step: &Step| match *step {
            Step::Unary(op, a) => native::Step::Unary(op, operand(a)),
            Step::Binary(op, a, b) => native::Step::Binary(op, operand(a), operand(b)),
            Step::Select(c, a, b) => native::Step::Select(operand(c), operand(a), operand(b)),
            Step::Lookup(table, partial, places) => {
                native::Step::Lookup(table, partial, point(places))
            }
            Step::Inside(table, places) => native::Step::Inside(table, point(places)),
        };
        let mut computed = BTreeMap::new();
        let results = code.results.iter().map(|place| {
            if !(work..constants).contains(place) {
                return *place;
            }
            let next = work + index(computed.len());
            *computed.entry(*place - work).or_insert(next)
        });
        let results = results.collect();
        let listing = Listing {
            tables: self.tables.clone(),
            steps: code.steps.iter().map(step).collect(),
            scratch: work + index(computed.len()),
            results: computed.iter().map(|(k, place)| (Operand::Step(*k), *place)).collect(),
        };
        (listing, results)
    }
}
