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

#[cfg(test)]
mod tests {
    use rustscape_ir::{BinaryOp, ChartBuilder, ComponentBuilder, Diagnostic, Expr, Library};

    use crate::{CompiledModel, Options, compile};

    /// Two switches that depend on time, and a chart with three modes.
    fn switches() -> Result<CompiledModel, Diagnostic> {
        let mut library = Library::new();
        let mut c = ComponentBuilder::new(&library, "Test");
        let late = |time: f64| Expr::time().combine(BinaryOp::Greater, Expr::quantity(time, "s"));
        for (name, time) in [("x", 1.0), ("y", 2.0)] {
            let x = c.variable(name, "1")?;
            c.equation(x, late(time).select(1.0, 2.0))?;
        }
        let z = c.variable("z", "1")?;
        let mut chart = ChartBuilder::new();
        let modes = ["a", "b", "c"].map(|name| chart.mode(name));
        for (mode, value) in modes.into_iter().zip([0.0, 1.0, 2.0]) {
            chart.equation(mode, &z, value);
        }
        chart.transition(modes[0], modes[1], late(3.0));
        chart.transition(modes[1], modes[2], late(4.0));
        c.chart("chart", &chart)?;
        let component = c.finish()?;
        let id = library.add(component);
        let model = library.flatten(id).map_err(|mut errors| errors.remove(0))?;
        compile(&model, &Options::default()).map_err(|mut errors| errors.remove(0))
    }

    #[test]
    fn a_chart_is_in_one_mode_at_a_time() {
        let model = switches().unwrap();
        let (modes, complete) = model.modes(100);
        assert!(complete);
        let mut charts: Vec<usize> =
            modes.iter().flat_map(|mode| model.active_modes(mode)).collect();
        charts.sort_unstable();
        charts.dedup();
        assert_eq!(charts, [0, 1, 2]);
        // Every combination once, whether or not the switches count.
        let count = modes.len();
        assert_eq!(count % 3, 0);
        let different: std::collections::BTreeSet<_> = modes.into_iter().collect();
        assert_eq!(different.len(), count);
        let (few, complete) = model.modes(2);
        assert_eq!((few.len(), complete), (2, false));
    }
}
