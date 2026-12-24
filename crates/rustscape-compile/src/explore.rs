//! What a model can become while it runs, judged from its structure alone.

use std::collections::HashMap;

use rustscape_ir::ExprId;

use crate::compiled::{CompiledModel, Mode};
use crate::system::System;

impl CompiledModel {
    /// Combinations of conditions that lead to different equations, beginning
    /// with the one in which all of them are true, and whether these are all.
    /// Some of them may never occur.
    ///
    /// The number of modes can double with each condition, so the search ends
    /// after `limit` of them.
    #[must_use]
    pub fn modes(&self, limit: usize) -> (Vec<Mode>, bool) {
        let charts = self.chart_of_conditions();
        let mut found = Vec::new();
        // The answers that lead to the next mode.
        let mut answers: Vec<bool> = Vec::new();
        while found.len() < limit {
            let mut asked = 0;
            let mut active: HashMap<usize, ExprId> = HashMap::new();
            let mode = self.mode(|_, id| {
                let chart = charts.get(&id);
                if chart.is_some_and(|chart| active.contains_key(chart)) {
                    // A chart is in one mode only.
                    return false;
                }
                if asked == answers.len() {
                    answers.push(true);
                }
                asked += 1;
                let answer = answers[asked - 1];
                if let (true, Some(chart)) = (answer, chart) {
                    active.insert(*chart, id);
                }
                answer
            });
            found.push(mode);
            while answers.pop_if(|last| !*last).is_some() {}
            match answers.last_mut() {
                Some(last) => *last = false,
                None => return (found, true),
            }
        }
        (found, false)
    }
}

impl System {
    /// Whether [`System::reselect`] can find another choice of states because
    /// of the values of variables, and not only because parameters change.
    #[must_use]
    pub fn choice_varies(&self) -> bool {
        self.has_choice() && self.constraint_slopes_vary()
    }
}
