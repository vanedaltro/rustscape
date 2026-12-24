//! Mode charts: components that behave differently in different modes.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::builder::{Built, ComponentBuilder, Writer, check_name};
use crate::diagnostic::{Diagnostic, Origin};
use crate::expr::{Expr, ExprKind};
use crate::graph::{BinaryOp, ExprId, ModeId, Op, VariableId};
use crate::lower::Term;
use crate::model::{Component, Equation, Event, Model, Variable, VariableKind};

/// One way in which a chart can behave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartMode {
    /// Name, unique in the chart.
    pub name: String,
    /// Equations that hold while the mode is active. All modes of a chart have
    /// the same number of scalar equations.
    pub equations: Vec<Equation>,
    /// Discrete variables and their new values, assigned when the mode is
    /// entered. The values are computed from those just before.
    pub entry: Vec<(VariableId, ExprId)>,
    /// Where it was declared.
    pub origin: Origin,
}

/// A change from one mode to another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartTransition {
    /// The mode it leaves.
    pub from: ModeId,
    /// A mode that is active for a single micro-step on the way, for example
    /// to give a state a new value.
    pub through: Option<ModeId>,
    /// The mode it leads to.
    pub to: ModeId,
    /// It is taken as soon as this is true while `from` is active.
    pub condition: ExprId,
    /// Where it was written.
    pub origin: Origin,
}

/// Modes of which exactly one is active at any time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeChart {
    /// The discrete variable that holds the number of the active mode, counted
    /// from zero. Its name is the name of the chart.
    pub active: VariableId,
    /// The modes.
    pub modes: Vec<ChartMode>,
    /// The chart starts in the first of these modes whose condition holds, or
    /// else in the first mode. The conditions depend only on parameters.
    pub initial: Vec<(ModeId, ExprId)>,
    /// Transitions; of those enabled together, the first is taken.
    pub transitions: Vec<ChartTransition>,
    /// Where it was declared.
    pub origin: Origin,
}

impl ModeChart {
    /// Copies the chart of a component into a model.
    pub(crate) fn map(
        &self,
        path: &str,
        expr: &impl Fn(ExprId) -> ExprId,
        variable: &impl Fn(VariableId) -> VariableId,
    ) -> Self {
        let equation = |e: &Equation| Equation {
            owner: path.to_owned(),
            residual: expr(e.residual),
            origin: e.origin.clone(),
        };
        let mode = |mode: &ChartMode| ChartMode {
            equations: mode.equations.iter().map(equation).collect(),
            entry: mode.entry.iter().map(|(v, e)| (variable(*v), expr(*e))).collect(),
            ..mode.clone()
        };
        let transition = |t: &ChartTransition| ChartTransition {
            condition: expr(t.condition),
            origin: t.origin.clone(),
            ..*t
        };
        Self {
            active: variable(self.active),
            modes: self.modes.iter().map(mode).collect(),
            initial: self.initial.iter().map(|(mode, c)| (*mode, expr(*c))).collect(),
            transitions: self.transitions.iter().map(transition).collect(),
            origin: self.origin.clone(),
        }
    }

    /// Every expression, in a fixed order.
    pub(crate) fn expressions(&self) -> Vec<ExprId> {
        let modes = self.modes.iter().flat_map(|mode| {
            mode.equations.iter().map(|e| e.residual).chain(mode.entry.iter().map(|(_, e)| *e))
        });
        let initial = self.initial.iter().map(|(_, condition)| *condition);
        modes.chain(initial).chain(self.transitions.iter().map(|t| t.condition)).collect()
    }

    /// A transition as text, such as `open -> closed`.
    ///
    /// # Panics
    ///
    /// Panics if the transition does not belong to this chart.
    #[must_use]
    pub fn transition_text(&self, transition: &ChartTransition) -> String {
        let stops = [Some(transition.from), transition.through, Some(transition.to)];
        let names: Vec<&str> =
            stops.into_iter().flatten().map(|m| self.modes[m.index()].name.as_str()).collect();
        names.join(" -> ")
    }
}

impl ModeId {
    /// The condition that this mode is active, given the expression that
    /// [`ComponentBuilder::chart`] returned.
    #[must_use]
    #[track_caller]
    pub fn is_active(self, chart: &Expr) -> Expr {
        chart.combine(BinaryOp::Equal, f64::from(self.0))
    }
}

/// A mode as described by the user.
#[derive(Debug, Clone)]
struct Draft {
    name: String,
    equations: Vec<(Expr, Expr)>,
    entry: Vec<(Expr, Expr)>,
    origin: Origin,
}

/// A transition as described by the user.
#[derive(Debug, Clone)]
struct Step {
    from: ModeId,
    through: Option<ModeId>,
    to: ModeId,
    condition: Expr,
    origin: Origin,
}

/// Describes a mode chart, to be added with [`ComponentBuilder::chart`].
///
/// Mistakes are reported when the chart is added.
#[derive(Debug, Clone, Default)]
pub struct ChartBuilder {
    modes: Vec<Draft>,
    initial: Vec<(ModeId, Expr)>,
    transitions: Vec<Step>,
    /// The first use of a mode that this chart does not have.
    foreign: Option<Origin>,
    /// The place given by a front end.
    place: Option<Origin>,
}

impl ChartBuilder {
    /// Starts a chart without modes.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Says where in a model file the parts added from now on were written.
    /// Without this, they have the place of the call in the Rust file.
    pub fn locate(&mut self, origin: &Origin) {
        self.place = Some(origin.clone());
    }

    #[track_caller]
    fn here(&self) -> Origin {
        // A closure would hide the caller.
        match &self.place {
            Some(place) => place.clone(),
            None => Origin::caller(),
        }
    }

    /// Adds a mode. The first one is active at the start unless an initial
    /// condition chooses another.
    #[track_caller]
    pub fn mode(&mut self, name: &str) -> ModeId {
        let origin = self.here();
        let (equations, entry) = (Vec::new(), Vec::new());
        self.modes.push(Draft { name: name.to_owned(), equations, entry, origin });
        ModeId::new(self.modes.len() - 1)
    }

    fn draft(&mut self, mode: ModeId, origin: Origin) -> Option<&mut Draft> {
        self.check(&[mode], origin);
        self.modes.get_mut(mode.index())
    }

    fn check(&mut self, modes: &[ModeId], origin: Origin) {
        if modes.iter().any(|mode| mode.index() >= self.modes.len()) {
            self.foreign.get_or_insert(origin);
        }
    }

    /// Adds the equation `left = right` to a mode.
    #[track_caller]
    pub fn equation(&mut self, mode: ModeId, left: impl Into<Expr>, right: impl Into<Expr>) {
        let sides = (left.into(), right.into());
        let origin = self.here();
        if let Some(draft) = self.draft(mode, origin) {
            draft.equations.push(sides);
        }
    }

    /// Assigns a discrete variable whenever a mode is entered, but not when the
    /// simulation starts in it. The value is computed from the values just
    /// before.
    #[track_caller]
    pub fn on_entry(&mut self, mode: ModeId, target: &Expr, value: impl Into<Expr>) {
        let update = (target.clone(), value.into());
        let origin = self.here();
        if let Some(draft) = self.draft(mode, origin) {
            draft.entry.push(update);
        }
    }

    /// Starts in a mode if a condition on parameters holds and no earlier
    /// initial condition does.
    #[track_caller]
    pub fn initial(&mut self, mode: ModeId, condition: impl Into<Expr>) {
        let origin = self.here();
        self.check(&[mode], origin);
        self.initial.push((mode, condition.into()));
    }

    /// Goes from one mode to another as soon as a condition is true.
    #[track_caller]
    pub fn transition(&mut self, from: ModeId, to: ModeId, condition: impl Into<Expr>) {
        let origin = self.here();
        self.step(from, None, to, condition.into(), origin);
    }

    /// Like [`ChartBuilder::transition`], but passes through a mode that is
    /// active for a single micro-step. Its equations can force states to jump.
    #[track_caller]
    pub fn transition_through(
        &mut self,
        from: ModeId,
        through: ModeId,
        to: ModeId,
        condition: impl Into<Expr>,
    ) {
        let origin = self.here();
        self.step(from, Some(through), to, condition.into(), origin);
    }

    fn step(
        &mut self,
        from: ModeId,
        through: Option<ModeId>,
        to: ModeId,
        condition: Expr,
        origin: Origin,
    ) {
        self.check(&[from, through.unwrap_or(from), to], origin.clone());
        self.transitions.push(Step { from, through, to, condition, origin });
    }

    /// Checks what can be checked without the component.
    fn validate(&self, name: &str, origin: &Origin) -> Built<()> {
        if self.modes.is_empty() {
            return Err(Diagnostic::error(
                "empty-chart",
                format!("mode chart `{name}` has no modes"),
            )
            .at(origin, "declared here"));
        }
        if let Some(place) = &self.foreign {
            return Err(Diagnostic::error(
                "foreign-mode",
                format!("mode chart `{name}` uses a mode of another chart"),
            )
            .at(place, "used here"));
        }
        for (k, mode) in self.modes.iter().enumerate() {
            let earlier = self.modes[..k].iter().map(|m| (m.name.as_str(), &m.origin));
            check_name(&mode.name, &mode.origin, earlier)?;
        }
        Ok(())
    }
}

impl ComponentBuilder<'_> {
    /// Adds a mode chart. The result is the number of the active mode, which
    /// [`ModeId::is_active`] turns into a condition.
    ///
    /// # Errors
    ///
    /// Fails if a part of the chart does not fit, the modes differ in their
    /// number of equations, or an initial condition depends on a variable.
    #[track_caller]
    pub fn chart(&mut self, name: &str, chart: &ChartBuilder) -> Built<Expr> {
        let origin = self.here();
        self.add_chart(name, chart, origin, None)
    }

    /// Like [`ComponentBuilder::chart`], but keeps the number of the active
    /// mode in a discrete variable that was declared before.
    ///
    /// # Errors
    ///
    /// Fails like [`ComponentBuilder::chart`], or if `active` is no
    /// dimensionless discrete variable of this component.
    #[track_caller]
    pub fn chart_for(&mut self, active: &Expr, chart: &ChartBuilder) -> Built<()> {
        let origin = self.here();
        let variable = &self.component.variables[self.variable_id(active)?.index()];
        let fits = variable.kind == VariableKind::Discrete && variable.unit.dimension().is_none();
        if !fits || self.component.charts.iter().any(|c| Some(c.active) == own(active)) {
            let message = format!("`{}` cannot hold the active mode of a chart", variable.name);
            return Err(Diagnostic::error("type-mismatch", message)
                .at(&origin, "needs a discrete number of its own"));
        }
        let name = variable.name.clone();
        self.add_chart(&name, chart, origin, Some(active)).map(drop)
    }

    fn add_chart(
        &mut self,
        name: &str,
        chart: &ChartBuilder,
        origin: Origin,
        active: Option<&Expr>,
    ) -> Built<Expr> {
        chart.validate(name, &origin)?;
        let mut modes = Vec::new();
        for draft in &chart.modes {
            let mut equations = Vec::new();
            for (left, right) in &draft.equations {
                let residual = self.component.residual(self.library, left, right)?;
                let origin = left.origin().clone();
                equations.push(Equation { owner: String::new(), residual, origin });
            }
            let entry = self.updates(draft.entry.iter().map(|(t, v)| (t, v)), &draft.origin)?;
            let (name, origin) = (draft.name.clone(), draft.origin.clone());
            modes.push(ChartMode { name, equations, entry, origin });
        }
        same_count(&self.component, name, &modes)?;
        let mut initial = Vec::new();
        for (mode, condition) in &chart.initial {
            let term = self.component.lower(self.library, condition)?;
            self.component.condition(&term)?;
            self.parametric("an initial condition of a mode chart", &term, false)?;
            initial.push((*mode, term.id));
        }
        let mut transitions = Vec::new();
        for step in &chart.transitions {
            let term = self.component.lower(self.library, &step.condition)?;
            self.component.condition(&term)?;
            self.component.reject_previous(&term)?;
            transitions.push(ChartTransition {
                from: step.from,
                through: step.through,
                to: step.to,
                condition: term.id,
                origin: step.origin.clone(),
            });
        }
        let active = match active {
            Some(active) => active.clone(),
            None => self.discrete_at(name, "1", &Expr::from(0.0), origin.clone())?,
        };
        let id = self.variable_id(&active)?;
        let entry = modes.iter().flat_map(|mode| mode.entry.iter().map(|(id, _)| *id));
        let targets = entry.collect();
        let writer = Writer::Chart(self.component.charts.len());
        self.component.charts.push(ModeChart { active: id, modes, initial, transitions, origin });
        let claimed = self.claim(targets, writer);
        if claimed.is_err() {
            self.component.charts.pop();
        }
        claimed.map(|()| active)
    }

    /// Checks that a value depends only on parameters, and on time if that is
    /// allowed. Names what else it uses.
    pub(crate) fn parametric(&self, what: &str, term: &Term, time: bool) -> Built<()> {
        let component = &self.component;
        let mut names = Vec::new();
        for id in component.graph.reachable(&[term.id]) {
            match component.graph.op(id) {
                Op::Time if !time => names.push("time".to_owned()),
                Op::Variable(id) => names.push(component.variables[id.index()].name.clone()),
                Op::Across(at, index) => {
                    let domain = self.library.domain_at(&component.nodes, *at);
                    let node = self.library.node_name(&component.nodes, *at);
                    let across = &self.library.domain(domain).across[*index as usize].name;
                    names.push(format!("{node}.{across}"));
                }
                _ => {}
            }
        }
        if names.is_empty() {
            return Ok(());
        }
        let allowed = if time { "parameters and time" } else { "parameters" };
        Err(Diagnostic::error("not-fixed", format!("{what} may depend only on {allowed}"))
            .at(&term.origin, format!("depends on `{}`", names.join("`, `"))))
    }

    /// Fails if independent parts of the component assign one variable.
    pub(crate) fn check_writers(&self) -> Built<()> {
        let Component { variables, events, charts, .. } = &self.component;
        conflicts(variables, events, charts).into_iter().next().map_or(Ok(()), Err)
    }
}

impl Model {
    /// Messages about variables that independent event clauses or charts
    /// assign, whose value would depend on their order.
    #[must_use]
    pub fn conflicting_updates(&self) -> Vec<Diagnostic> {
        conflicts(&self.variables, &self.events, &self.charts)
    }
}

/// The variable that an expression names.
fn own(expr: &Expr) -> Option<VariableId> {
    if let ExprKind::Variable(id) = expr.kind() { Some(*id) } else { None }
}

fn same_count(component: &Component, name: &str, modes: &[ChartMode]) -> Built<()> {
    let count = |mode: &ChartMode| -> usize {
        mode.equations.iter().map(|e| component.graph.shape(e.residual).count()).sum()
    };
    let first = count(&modes[0]);
    let Some(other) = modes.iter().find(|mode| count(mode) != first) else { return Ok(()) };
    let text = |mode: &ChartMode| format!("`{}` has {}", mode.name, count(mode));
    Err(Diagnostic::error(
        "equation-count",
        format!("all modes of chart `{name}` must have the same number of equations"),
    )
    .at(&modes[0].origin, text(&modes[0]))
    .at(&other.origin, text(other)))
}

/// Finds variables with more than one independent writer. A clause and a chart
/// each count as one writer, and a chart always writes its own mode.
fn conflicts(variables: &[Variable], events: &[Event], charts: &[ModeChart]) -> Vec<Diagnostic> {
    let mut writers: Vec<(usize, VariableId, &Origin)> = Vec::new();
    let mut writer = 0;
    for event in events {
        writer += usize::from(!event.otherwise && !event.then);
        writers.extend(event.updates.iter().map(|(id, _)| (writer, *id, &event.origin)));
    }
    for chart in charts {
        writer += 1;
        writers.push((writer, chart.active, &chart.origin));
        for mode in &chart.modes {
            writers.extend(mode.entry.iter().map(|(id, _)| (writer, *id, &mode.origin)));
        }
    }
    let mut first: HashMap<VariableId, (usize, &Origin)> = HashMap::new();
    let mut messages = Vec::new();
    for (writer, id, origin) in writers {
        let (other, place) = *first.entry(id).or_insert((writer, origin));
        if other == writer {
            continue;
        }
        let name = variables.get(id.index()).map_or("?", |variable| variable.name.as_str());
        messages.push(
            Diagnostic::error(
                "conflicting-events",
                format!("`{name}` is updated by independent events"),
            )
            .at(place, "updated here")
            .at(origin, "updated again here")
            .help("make them cases of one clause, so that their priority is defined"),
        );
    }
    messages
}
