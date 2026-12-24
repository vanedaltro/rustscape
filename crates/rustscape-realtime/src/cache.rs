//! Keeps the factors of matrices that return.

use crate::order::Elimination;

/// Among how many places a matrix is looked for. A larger number finds more, and
/// the time for it is part of every step.
const PLACES: usize = 4;

/// What is known about a place besides the numbers in it.
#[derive(Debug, Clone, Copy, Default)]
struct Mark {
    /// When it was used last; zero if it is empty.
    used: u64,
    singular: bool,
}

/// The memory for the factors of one matrix.
pub(crate) fn entry_bytes(elimination: &Elimination, keys: usize) -> usize {
    elimination.cells * size_of::<f64>()
        + elimination.kernel.rows.len() * size_of::<(f64, f64)>()
        // One more for the length of the step.
        + (keys + 1) * size_of::<u64>()
        + size_of::<Mark>()
}

/// Factors of several matrices. All memory is allocated at the beginning.
#[derive(Debug, Clone)]
pub(crate) struct Cache {
    slots: usize,
    /// Every matrix has its own place, which follows from its key.
    complete: bool,
    lengths: usize,
    /// Numbers of cells, reflections and keys for each matrix.
    width: usize,
    kernel: usize,
    keys: usize,
    cells: Vec<f64>,
    reflections: Vec<(f64, f64)>,
    /// The bits of the keys.
    known: Vec<u64>,
    marks: Vec<Mark>,
    clock: u64,
}

/// Where factors are, or where they should go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Found(usize),
    Free(usize),
}

impl Cache {
    /// Room for a number of matrices. If it is `complete`, keys are true or false
    /// and there is room for all of them.
    pub fn new(
        elimination: &Elimination,
        keys: usize,
        slots: usize,
        complete: Option<usize>,
    ) -> Self {
        let (width, kernel) = (elimination.cells, elimination.kernel.rows.len());
        Self {
            slots,
            complete: complete.is_some(),
            lengths: complete.unwrap_or(1),
            width,
            kernel,
            keys: keys + 1,
            cells: vec![0.0; slots * width],
            reflections: vec![(0.0, 0.0); slots * kernel],
            known: vec![0; slots * (keys + 1)],
            marks: vec![Mark::default(); slots],
            clock: 0,
        }
    }

    /// The memory in use.
    pub fn bytes(&self) -> usize {
        size_of_val(&*self.cells)
            + size_of_val(&*self.reflections)
            + size_of_val(&*self.known)
            + size_of_val(&*self.marks)
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        self.marks.fill(Mark::default());
    }

    /// The first of the places for a key.
    fn first(&self, key: impl Iterator<Item = u64>) -> usize {
        if self.complete {
            let mut key = key;
            // The first is the number of the length, the others are zero or one.
            let length = usize::try_from(key.next().unwrap_or(0)).unwrap_or(0);
            let mode = key.fold(0, |mode, bits| 2 * mode + usize::from(bits != 0));
            return (mode * self.lengths + length) % self.slots;
        }
        // The multiplier of the FNV hash.
        let mix = |hash: u64, bits: u64| {
            (hash ^ bits ^ (bits >> 32)).wrapping_mul(0x0100_0000_01b3).rotate_left(23)
        };
        let hash = key.fold(0xcbf2_9ce4_8422_2325, mix);
        usize::try_from(hash % self.slots as u64).unwrap_or(0)
    }

    /// Looks for a matrix. If it is not there, the result is the place that was not
    /// used for the longest time.
    pub fn find(&mut self, key: &(impl Iterator<Item = u64> + Clone)) -> Place {
        self.clock += 1;
        let first = self.first(key.clone());
        let places = if self.complete { 1 } else { PLACES.min(self.slots) };
        let mut oldest = first;
        for k in 0..places {
            let slot = (first + k) % self.slots;
            let known = &self.known[slot * self.keys..(slot + 1) * self.keys];
            if self.marks[slot].used > 0 && known.iter().copied().eq(key.clone()) {
                self.marks[slot].used = self.clock;
                return Place::Found(slot);
            }
            oldest = if self.marks[slot].used < self.marks[oldest].used { slot } else { oldest };
        }
        Place::Free(oldest)
    }

    /// Stores factors in a place that [`find`](Self::find) gave.
    pub fn store(
        &mut self,
        slot: usize,
        key: impl Iterator<Item = u64>,
        (cells, reflections): (&[f64], &[(f64, f64)]),
        singular: bool,
    ) {
        self.cells[slot * self.width..][..self.width].copy_from_slice(cells);
        self.reflections[slot * self.kernel..][..self.kernel].copy_from_slice(reflections);
        let known = &mut self.known[slot * self.keys..(slot + 1) * self.keys];
        known.iter_mut().zip(key).for_each(|(known, bits)| *known = bits);
        self.marks[slot] = Mark { used: self.clock, singular };
    }

    /// Factors, and whether the matrix was singular.
    pub fn factors(&self, slot: usize) -> (&[f64], &[(f64, f64)], bool) {
        (
            &self.cells[slot * self.width..][..self.width],
            &self.reflections[slot * self.kernel..][..self.kernel],
            self.marks[slot].singular,
        )
    }
}
