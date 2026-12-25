//! Divides a listing into native functions and the steps between them.
//!
//! Host functions and tables that are not grids are evaluated outside native code.
//! So the steps are put into layers: native steps that need none of these, then
//! those that need only these native steps, then native steps that need them, and so
//! on. Values that are needed after the function that computes them go through the
//! memory.

use std::collections::{HashMap, HashSet};

use rustscape_compile::native::{Listing, Operand, Step};
use rustscape_ir::MAX_AXES;

use crate::grid;

/// Most steps in one native function; lookups count several times. The time to
/// translate a function grows faster than its length.
const LONGEST: usize = 1000;

/// Most lists of given numbers.
pub(crate) const LISTS: usize = 4;

/// Places have to fit into the offsets of machine instructions.
const PLACES: u32 = 1 << 27;

/// What runs without interruption.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stage {
    /// Steps for one native function.
    Native(Vec<u32>),
    /// A step that Rust code computes.
    Step(u32),
}

/// How many numbers a program can touch.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Rooms {
    pub memory: usize,
    pub given: [usize; LISTS],
}

impl Rooms {
    fn include(&mut self, operand: Operand) {
        match operand {
            Operand::Given(list, k) => {
                let list = list as usize;
                self.given[list] = self.given[list].max(k as usize + 1);
            }
            Operand::Place(place) => self.memory = self.memory.max(place as usize + 1),
            Operand::Constant(_) | Operand::Step(_) => {}
        }
    }

    /// Whether these lists are long enough.
    pub fn fit(&self, given: &[&[f64]; LISTS], memory: &[f64]) -> bool {
        // Without branches, because this happens before every run.
        let lists = self.given.iter().zip(given);
        lists.fold(self.memory <= memory.len(), |fine, (room, list)| fine & (*room <= list.len()))
    }
}

/// The order of the steps, and where their results are kept.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Schedule {
    pub stages: Vec<Stage>,
    /// For each step the place of its result, if others need it after its stage.
    pub places: Vec<Option<u32>>,
    /// More places for the results of steps that are wanted several times.
    pub copies: HashMap<u32, Vec<u32>>,
    /// How much of the memory and of each given list is needed.
    pub rooms: Rooms,
}

/// Calls a function with each operand of a step.
pub(crate) fn operands(step: &Step, mut visit: impl FnMut(Operand)) {
    match step {
        Step::Unary(_, a) => visit(*a),
        Step::Binary(_, a, b) => [*a, *b].into_iter().for_each(visit),
        Step::Select(c, a, b) => [*c, *a, *b].into_iter().for_each(visit),
        Step::Call(_, list)
        | Step::CallDifference(_, _, list)
        | Step::Lookup(_, _, list)
        | Step::Inside(_, list)
        | Step::Draw(_, list) => list.iter().copied().for_each(visit),
    }
}

/// Whether machine code can do a step of a listing without [`problem`].
fn is_native(listing: &Listing, step: &Step) -> bool {
    match step {
        Step::Unary(..) | Step::Binary(..) | Step::Select(..) => true,
        Step::Lookup(table, _, point) | Step::Inside(table, point) => {
            grid::is_native(&listing.tables[*table as usize], point.len())
        }
        Step::Call(..) | Step::CallDifference(..) | Step::Draw(..) => false,
    }
}

/// How long a native step is, compared to a simple one.
fn size(listing: &Listing, step: &Step) -> usize {
    match step {
        Step::Lookup(table, ..) => grid::size(&listing.tables[*table as usize]),
        _ => 1,
    }
}

/// Divides native steps into parts that are not too long.
fn parts(listing: &Listing, steps: &[u32]) -> Vec<Vec<u32>> {
    let (mut parts, mut length) = (Vec::new(), LONGEST);
    for step in steps {
        let own = size(listing, &listing.steps[*step as usize]);
        if length + own > LONGEST {
            length = 0;
            parts.push(Vec::new());
        }
        length += own;
        if let Some(part) = parts.last_mut() {
            part.push(*step);
        }
    }
    parts
}

/// A place that is read or written although something else is written there.
fn conflict(listing: &Listing) -> Option<u32> {
    let mut written = HashSet::new();
    for (_, place) in &listing.results {
        if *place >= listing.scratch || !written.insert(*place) {
            return Some(*place);
        }
    }
    let mut found = None;
    let mut read = |operand| {
        if let Operand::Place(place) = operand
            && (place >= listing.scratch || written.contains(&place))
        {
            found = Some(place);
        }
    };
    listing.steps.iter().for_each(|step| operands(step, &mut read));
    listing.results.iter().for_each(|(operand, _)| read(*operand));
    found
}

/// What is wrong with a listing.
fn problem(listing: &Listing) -> Option<String> {
    let known = |operand: Operand, before: usize| match operand {
        Operand::Given(list, k) => (list as usize) < LISTS && k < PLACES,
        Operand::Place(k) => k < PLACES,
        Operand::Constant(_) => true,
        Operand::Step(k) => (k as usize) < before,
    };
    for (index, step) in listing.steps.iter().enumerate() {
        let mut fine = true;
        operands(step, |operand| fine &= known(operand, index));
        fine &= match step {
            Step::Lookup(table, _, point) | Step::Inside(table, point) => {
                (*table as usize) < listing.tables.len() && point.len() <= MAX_AXES
            }
            Step::CallDifference(_, position, list) => *position < list.len(),
            _ => true,
        };
        if !fine {
            return Some(format!(
                "step {index} of the program refers to something that is missing"
            ));
        }
    }
    let results = listing.results.iter();
    let fine = results.clone().all(|(a, place)| known(*a, listing.steps.len()) && *place < PLACES);
    if !fine {
        return Some("a result of the program refers to something that is missing".to_owned());
    }
    if let Some(place) = conflict(listing) {
        return Some(format!("the program uses place {place} for two purposes"));
    }
    let last = listing.scratch as usize + listing.steps.len();
    (last > PLACES as usize).then(|| "the program is too large".to_owned())
}

impl Schedule {
    /// All places where the result of a step belongs.
    pub fn targets(&self, step: u32) -> impl Iterator<Item = u32> + '_ {
        let copies = self.copies.get(&step).into_iter().flatten().copied();
        self.places[step as usize].into_iter().chain(copies)
    }

    pub fn new(listing: &Listing) -> Result<Self, String> {
        if let Some(problem) = problem(listing) {
            return Err(problem);
        }
        // Native steps have even layers, the steps after them odd ones.
        let mut layers: Vec<usize> = Vec::with_capacity(listing.steps.len());
        for step in &listing.steps {
            let mut layer = 0;
            operands(step, |operand| {
                if let Operand::Step(k) = operand {
                    layer = layer.max(layers[k as usize]);
                }
            });
            layers.push(if is_native(listing, step) {
                layer.next_multiple_of(2)
            } else {
                layer | 1
            });
        }
        // A host function that needs another one of the same layer comes later in
        // the list, so the order within a layer is right.
        let mut sorted: Vec<Vec<u32>> = vec![Vec::new(); layers.iter().max().map_or(0, |k| k + 1)];
        for (step, layer) in (0..).zip(&layers) {
            sorted[*layer].push(step);
        }
        let mut stages = Vec::new();
        for (layer, steps) in sorted.into_iter().enumerate() {
            if layer % 2 == 0 {
                stages.extend(parts(listing, &steps).into_iter().map(Stage::Native));
            } else {
                stages.extend(steps.into_iter().map(Stage::Step));
            }
        }
        // Operands that no step computes still have to reach the results.
        let given = |(operand, _): &(Operand, u32)| !matches!(operand, Operand::Step(_));
        if !matches!(stages.first(), Some(Stage::Native(_))) && listing.results.iter().any(given) {
            stages.insert(0, Stage::Native(Vec::new()));
        }
        let places = vec![None; listing.steps.len()];
        let mut schedule = Self { stages, places, ..Self::default() };
        schedule.place(listing);
        Ok(schedule)
    }

    /// Finds places for the values that outlive their stage.
    fn place(&mut self, listing: &Listing) {
        let mut stage_of = vec![0; listing.steps.len()];
        for (index, stage) in self.stages.iter().enumerate() {
            match stage {
                Stage::Native(steps) => steps.iter().for_each(|k| stage_of[*k as usize] = index),
                Stage::Step(k) => stage_of[*k as usize] = index,
            }
        }
        for (operand, place) in &listing.results {
            self.rooms.include(*operand);
            self.rooms.include(Operand::Place(*place));
            if let Operand::Step(k) = operand {
                let known = &mut self.places[*k as usize];
                if known.is_some() {
                    self.copies.entry(*k).or_default().push(*place);
                } else {
                    *known = Some(*place);
                }
            }
        }
        let mut free = listing.scratch;
        for (index, step) in listing.steps.iter().enumerate() {
            operands(step, |operand| {
                self.rooms.include(operand);
                if let Operand::Step(k) = operand {
                    let place = &mut self.places[k as usize];
                    if stage_of[k as usize] != stage_of[index] && place.is_none() {
                        *place = Some(free);
                        self.rooms.include(Operand::Place(free));
                        free += 1;
                    }
                }
            });
        }
    }
}
