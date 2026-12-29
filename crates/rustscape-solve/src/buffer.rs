//! The past of a signal, kept for delays.

use std::collections::VecDeque;

use crate::integrate::interpolation;

/// Relative positions of the values kept for each step.
pub(crate) const NODES: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// The signal during one step.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Segment {
    start: f64,
    end: f64,
    values: [f64; 5],
}

impl Segment {
    fn value(&self, time: f64) -> f64 {
        let position = (time - self.start) / (self.end - self.start);
        // Exact at the ends, so that a signal is continuous between steps.
        if position <= 0.0 {
            return self.values[0];
        }
        if position >= 1.0 {
            return self.values[4];
        }
        let (weights, _) = interpolation(&NODES, position);
        // This way a constant signal stays exactly constant.
        let first = self.values[0];
        let changes = weights.iter().zip(&self.values).map(|(w, value)| w * (value - first));
        first + changes.sum::<f64>()
    }
}

/// A part of the past without a jump or kink inside it.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// Lies before the start of the run, where the history applies.
    before: bool,
    start: f64,
    end: f64,
    /// The value just after the start.
    first: f64,
    /// Which derivative of the signal jumps at the start.
    level: u8,
    segments: VecDeque<Segment>,
}

impl Piece {
    fn new(start: f64, first: f64, level: u8) -> Self {
        Self { before: false, start, end: start, first, level, segments: VecDeque::new() }
    }
}

/// What a buffer holds at one time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kept {
    /// A value of the run.
    Value(f64),
    /// The history at a time before the run.
    Before(f64),
}

/// The past of one signal.
///
/// It consists of pieces, between which the signal or one of its derivatives
/// jumps. Pieces have numbers that never change.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Buffer {
    pieces: VecDeque<Piece>,
    /// Number of pieces that were forgotten.
    dropped: usize,
}

/// The size of a buffer at one moment, to return to it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    pieces: usize,
    segments: usize,
    start: f64,
    end: f64,
    first: f64,
    level: u8,
}

impl Buffer {
    /// Begins a run. `level` tells which derivative jumps there.
    pub fn new(begin: f64, first: f64, level: u8) -> Self {
        let history = Piece {
            before: true,
            start: f64::NEG_INFINITY,
            end: begin,
            first,
            level: 0,
            segments: VecDeque::new(),
        };
        Self { pieces: VecDeque::from([history, Piece::new(begin, first, level)]), dropped: 0 }
    }

    fn last(&self) -> usize {
        self.dropped + self.pieces.len() - 1
    }

    fn piece(&self, number: usize) -> &Piece {
        let position = number.saturating_sub(self.dropped).min(self.pieces.len() - 1);
        &self.pieces[position]
    }

    /// The first and last time in a piece.
    pub fn span(&self, number: usize) -> (f64, f64) {
        let piece = self.piece(number);
        (piece.start, piece.end)
    }

    /// Whether another piece follows.
    pub fn is_complete(&self, number: usize) -> bool {
        number < self.last()
    }

    /// Which derivative of the signal jumps at the start of a piece.
    pub fn level(&self, number: usize) -> u8 {
        self.piece(number).level
    }

    /// The oldest time that is still known.
    pub fn oldest(&self) -> f64 {
        self.pieces[0].start
    }

    /// The piece in use just after the moment at which a time in the past is
    /// reached. `backwards` tells that this time decreases.
    pub fn find(&self, time: f64, slack: f64, backwards: bool) -> usize {
        let starts = |piece: &Piece| {
            if backwards { piece.start < time - slack } else { piece.start <= time + slack }
        };
        let after = self.pieces.partition_point(starts);
        self.dropped + after.saturating_sub(1)
    }

    /// The signal at a time, taken from a piece also slightly outside it.
    pub fn read(&self, number: usize, time: f64) -> Kept {
        let piece = self.piece(number);
        if piece.before {
            return Kept::Before(time.min(piece.end));
        }
        let position = piece.segments.partition_point(|segment| segment.end < time);
        let segment = piece.segments.get(position).or_else(|| piece.segments.back());
        Kept::Value(segment.map_or(piece.first, |segment| segment.value(time)))
    }

    /// How many pieces are kept.
    pub fn count(&self) -> usize {
        self.pieces.len()
    }

    /// The latest value of the run, if there is one in the last piece.
    pub fn latest(&self) -> Option<f64> {
        let segment = self.pieces.back()?.segments.back()?;
        Some(segment.values[4])
    }

    /// Adds the values of one step.
    pub fn push(&mut self, start: f64, end: f64, values: [f64; 5]) {
        if let Some(piece) = self.pieces.back_mut() {
            piece.end = end;
            piece.segments.push_back(Segment { start, end, values });
        }
    }

    /// Begins a new piece where the signal is not smooth.
    pub fn split(&mut self, time: f64, first: f64, level: u8) {
        match self.pieces.back_mut() {
            // Nothing happened since the last one.
            Some(piece) if !piece.before && piece.segments.is_empty() => {
                piece.first = first;
                piece.level = piece.level.min(level);
            }
            _ => self.pieces.push_back(Piece::new(time, first, level)),
        }
    }

    /// Forgets everything before a time, but nothing of the pieces from a
    /// number on.
    pub fn forget(&mut self, before: f64, in_use: usize) {
        while self.dropped < in_use && self.pieces.len() > 1 && self.pieces[0].end < before {
            self.pieces.pop_front();
            self.dropped += 1;
        }
        let piece = &mut self.pieces[0];
        while piece.segments.len() > 1 && piece.segments[0].end < before {
            piece.segments.pop_front();
            piece.start = piece.segments[0].start;
        }
    }

    /// Adds a number to all values.
    pub fn shift(&mut self, by: f64) {
        for piece in &mut self.pieces {
            piece.first += by;
            for value in piece.segments.iter_mut().flat_map(|segment| &mut segment.values) {
                *value += by;
            }
        }
    }

    pub fn mark(&self) -> Mark {
        let piece = &self.pieces[self.pieces.len() - 1];
        Mark {
            pieces: self.pieces.len(),
            segments: piece.segments.len(),
            start: piece.start,
            end: piece.end,
            first: piece.first,
            level: piece.level,
        }
    }

    /// Returns to a mark. Nothing may have been forgotten since.
    pub fn rewind(&mut self, mark: &Mark) {
        self.pieces.truncate(mark.pieces);
        if let Some(piece) = self.pieces.back_mut() {
            piece.segments.truncate(mark.segments);
            (piece.start, piece.end) = (mark.start, mark.end);
            (piece.first, piece.level) = (mark.first, mark.level);
        }
    }

    /// Number of steps that are kept.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.pieces.iter().map(|piece| piece.segments.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> Buffer {
        let mut buffer = Buffer::new(0.0, 0.0, 0);
        for k in 0..20_u8 {
            let start = f64::from(k) / 10.0;
            if k == 10 {
                buffer.split(start, 5.0, 0);
            }
            let jump = if k < 10 { 0.0 } else { 4.0 };
            buffer.push(start, start + 0.1, NODES.map(|n| (start + 0.1 * n).powi(3) + jump));
        }
        buffer
    }

    fn value(buffer: &Buffer, number: usize, time: f64) -> f64 {
        match buffer.read(number, time) {
            Kept::Value(value) => value,
            Kept::Before(time) => panic!("nothing is kept at {time}"),
        }
    }

    #[test]
    fn a_jump_has_two_sides() {
        let buffer = filled();
        assert!((value(&buffer, 1, 0.55) - 0.55_f64.powi(3)).abs() < 1e-12);
        assert!((value(&buffer, 1, 1.0) - 1.0).abs() < 1e-12);
        assert!((value(&buffer, 2, 1.0) - 5.0).abs() < 1e-12);
        assert_eq!(buffer.find(1.0, 1e-9, false), 2);
        assert_eq!(buffer.find(1.0, 1e-9, true), 1);
        assert_eq!(buffer.read(0, -1.0), Kept::Before(-1.0));
    }

    #[test]
    fn old_values_are_forgotten_and_new_ones_taken_back() {
        let mut buffer = filled();
        buffer.forget(1.45, buffer.find(1.45, 0.0, false));
        assert_eq!(buffer.len(), 6);
        assert!((value(&buffer, 2, 1.45) - 4.0 - 1.45_f64.powi(3)).abs() < 1e-12);
        let (mark, before) = (buffer.mark(), buffer.clone());
        buffer.push(2.0, 2.1, [0.0; 5]);
        buffer.split(2.1, 1.0, 2);
        buffer.push(2.1, 2.2, [0.0; 5]);
        buffer.rewind(&mark);
        assert_eq!(buffer, before);
    }
}
