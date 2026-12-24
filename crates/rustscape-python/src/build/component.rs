//! Components.

use std::sync::Arc;

use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::{
    Action, ChartBuilder, ChildId, ComponentBuilder, ComponentId, Diagnostic, Direction,
    Expr as Inner, ExprKind, FlowEnd, ModeId, NodeRef, Operator, ParameterId, Port, Priority,
    Shape, Trigger, UnfinishedComponent, VariableId,
};

use super::expr::{Expr, Operand};
use super::library::{Domain, Shelf};
use super::{Identity, Size, built, choose, here};
use crate::error::unusable;
use crate::exclusive::Exclusive;

/// A component that is being built, shared by its nodes and children.
struct Core {
    shelf: Arc<Shelf>,
    identity: Identity,
    state: Exclusive<Option<UnfinishedComponent>>,
}

/// Discrete variables with their new values.
type Updates = Vec<(Operand, Operand)>;

const PRIORITIES: [(&str, Priority); 3] =
    [("high", Priority::High), ("low", Priority::Low), ("none", Priority::None)];

impl Core {
    /// Goes on building. Parts that `work` adds have the present line of the
    /// program.
    fn edit<T>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut ComponentBuilder<'_>) -> Result<T, Diagnostic>,
    ) -> PyResult<T> {
        let origin = here(py)?;
        let done = self.state.with(|state| {
            let own = state.take().ok_or_else(finished)?;
            let library = self.shelf.read();
            let mut builder = own.resume(&library);
            builder.locate(&origin);
            let result = work(&mut builder);
            *state = Some(builder.suspend());
            result
        });
        built(py, done.map_err(|refusal| unusable(py, "component", refusal))?)
    }

    /// An expression that belongs here.
    fn own(&self, py: Python<'_>, operand: Operand) -> PyResult<Inner> {
        if let Some(owner) = operand.owner.component {
            self.identity.check(py, owner, "expression", "component")?;
        }
        if let Some(owner) = operand.owner.library {
            self.shelf.check(py, owner, "function")?;
        }
        Ok(operand.inner)
    }

    /// Pairs of expressions that belong here.
    fn pairs(&self, py: Python<'_>, pairs: Updates) -> PyResult<Vec<(Inner, Inner)>> {
        pairs.into_iter().map(|(a, b)| Ok((self.own(py, a)?, self.own(py, b)?))).collect()
    }

    fn maybe(&self, py: Python<'_>, operand: Option<Operand>) -> PyResult<Option<Inner>> {
        operand.map(|own| self.own(py, own)).transpose()
    }

    fn node<'a>(&self, py: Python<'_>, node: &'a Bound<'_, Node>) -> PyResult<&'a Node> {
        let node = node.get();
        self.identity.check(py, node.core.identity, "node", "component")?;
        Ok(node)
    }

    /// A node of the component itself.
    fn inside(&self, py: Python<'_>, node: &Bound<'_, Node>) -> PyResult<NodeRef> {
        let node = self.node(py, node)?;
        if node.port.child.is_none() {
            return Ok(node.port.node);
        }
        let text = format!("`{}` is a node of a child; connect it instead", node.path);
        built(py, Err(Diagnostic::error("access", text)))
    }

    fn child(&self, py: Python<'_>, child: &Bound<'_, Child>) -> PyResult<ChildId> {
        let child = child.get();
        self.identity.check(py, child.core.identity, "child", "component")?;
        Ok(child.id)
    }
}

fn finished() -> Diagnostic {
    Diagnostic::error("invalid-request", "this component is finished and cannot change")
}

/// A component that is being built.
///
/// `Library.component` makes it, and `finish` completes it. Expressions, nodes
/// and children belong to one component and cannot be used in another.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Component {
    core: Arc<Core>,
    name: String,
}

impl Component {
    pub fn new(py: Python<'_>, shelf: &Arc<Shelf>, name: &str) -> PyResult<Self> {
        let origin = here(py)?;
        let library = shelf.read();
        let mut builder = ComponentBuilder::new(&library, name);
        builder.locate(&origin);
        let state = Exclusive::new(Some(builder.suspend()));
        let core = Core { shelf: Arc::clone(shelf), identity: Identity::new(), state };
        Ok(Self { core: Arc::new(core), name: name.to_owned() })
    }

    fn expr(&self, inner: Inner) -> Expr {
        Expr::new(inner, self.core.identity)
    }

    fn operator(&self, py: Python<'_>, name: &str, operator: &Operator<Inner>) -> PyResult<Expr> {
        self.core.edit(py, |own| own.operator(name, operator)).map(|inner| self.expr(inner))
    }
}

#[pymethods]
impl Component {
    /// The name.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    /// Adds a parameter.
    ///
    /// Args:
    ///     name: Its name.
    ///     default: A number in `unit`, or an expression of other parameters.
    ///         Without it, every user of the component must set the parameter.
    ///     unit: Its unit.
    ///     structural: Whether it decides the shape of the model, so that it
    ///         cannot become adjustable. It needs a number as its default.
    #[pyo3(signature = (name, default=None, unit="1", *, structural=false))]
    fn parameter(
        &self,
        py: Python<'_>,
        name: &str,
        default: Option<Operand>,
        unit: &str,
        structural: bool,
    ) -> PyResult<Expr> {
        let default = self.core.maybe(py, default)?;
        let number = default.as_ref().and_then(|value| match value.kind() {
            ExprKind::Number { value, unit: None, .. } => Some(*value),
            _ => None,
        });
        let inner = self.core.edit(py, |own| match (number, default) {
            (Some(value), _) if structural => own.structural_parameter(name, value, unit),
            (Some(value), _) => own.parameter(name, value, unit),
            _ if structural => {
                let text = format!("the structural parameter `{name}` needs a number as default");
                Err(Diagnostic::error("invalid-argument", text))
            }
            (None, Some(value)) => own.derived_parameter(name, unit, value),
            (None, None) => own.required_parameter(name, unit),
        });
        inner.map(|inner| self.expr(inner))
    }

    /// Adds a variable.
    ///
    /// Args:
    ///     name: Its name.
    ///     unit: Its unit.
    ///     size: Number of rows, or rows and columns, of an array.
    ///     initial: The wanted value at the start, a number in `unit` or an
    ///         expression of parameters.
    ///     priority: How strongly it is wanted: `high`, `low` or `none`.
    ///     nominal: The typical size in `unit`.
    ///     bounds: The lowest and highest value at the start in `unit`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        name, unit="1", *, size=None, initial=None, priority="high", nominal=None, bounds=None
    ))]
    fn variable(
        &self,
        py: Python<'_>,
        name: &str,
        unit: &str,
        size: Option<Size>,
        initial: Option<Operand>,
        priority: &str,
        nominal: Option<f64>,
        bounds: Option<(f64, f64)>,
    ) -> PyResult<Expr> {
        let shape = size.map_or(Shape::SCALAR, |Size(shape)| shape);
        let priority = choose(py, "priority", priority, &PRIORITIES)?;
        if let Some(own) = &initial {
            self.core.own(py, Operand { inner: own.inner.clone(), owner: own.owner })?;
        }
        let initial = initial.map(|own| own.in_unit(unit));
        let inner = self.core.edit(py, |own| {
            let variable = own.array_variable(name, unit, shape)?;
            if let Some(value) = initial {
                own.initial(&variable, value, priority)?;
            }
            if let Some(size) = nominal {
                own.nominal(&variable, size)?;
            }
            if let Some((lower, upper)) = bounds {
                own.bounds(&variable, lower, upper)?;
            }
            Ok(variable)
        });
        inner.map(|inner| self.expr(inner))
    }

    /// Adds a value that the user of the model supplies while it runs.
    #[pyo3(signature = (name, unit="1", default=0.0))]
    fn input(&self, py: Python<'_>, name: &str, unit: &str, default: f64) -> PyResult<Expr> {
        let default = Inner::quantity(default, unit);
        self.core.edit(py, |own| own.input(name, unit, default)).map(|inner| self.expr(inner))
    }

    /// Adds a variable that changes only at events, with its first value.
    #[pyo3(signature = (name, unit="1", initial=0.0))]
    fn discrete(&self, py: Python<'_>, name: &str, unit: &str, initial: f64) -> PyResult<Expr> {
        let initial = Inner::quantity(initial, unit);
        self.core.edit(py, |own| own.discrete(name, unit, initial)).map(|inner| self.expr(inner))
    }

    /// Adds a connection point. `node["v"]` is an across variable there.
    fn node(&self, py: Python<'_>, name: &str, domain: &Bound<'_, Domain>) -> PyResult<Node> {
        let domain = domain.get();
        self.core.shelf.check(py, domain.library, "domain")?;
        let node = self.core.edit(py, |own| own.node(name, domain.id))?;
        let core = Arc::clone(&self.core);
        Ok(Node { core, port: node.into(), component: None, path: name.to_owned() })
    }

    /// Adds a variable for a flow that enters at one node and leaves at another,
    /// or goes to the reference of the domain.
    ///
    /// Args:
    ///     name: Its name.
    ///     through: The through variable of the domain.
    ///     origin: Where it enters.
    ///     target: Where it leaves.
    #[pyo3(signature = (name, through, origin, target=None))]
    fn branch(
        &self,
        py: Python<'_>,
        name: &str,
        through: &str,
        origin: &Bound<'_, Node>,
        target: Option<&Bound<'_, Node>>,
    ) -> PyResult<Expr> {
        let origin = self.core.inside(py, origin)?;
        let target = target.map(|node| self.core.inside(py, node)).transpose()?;
        let inner = self.core.edit(py, |own| own.branch(name, through, origin, target));
        inner.map(|inner| self.expr(inner))
    }

    /// Makes an existing variable flow from one end to the other, also between
    /// domains. An end is a node and its through variable; `None` is the
    /// reference.
    fn flow(
        &self,
        py: Python<'_>,
        variable: Operand,
        origin: Option<(Bound<'_, Node>, String)>,
        target: Option<(Bound<'_, Node>, String)>,
    ) -> PyResult<()> {
        let variable = self.core.own(py, variable)?;
        let end = |end: Option<(Bound<'_, Node>, String)>| {
            end.map(|(node, name)| Ok::<_, PyErr>((self.core.inside(py, &node)?, name))).transpose()
        };
        let (origin, target) = (end(origin)?, end(target)?);
        self.core.edit(py, |own| {
            let find = |end: Option<(NodeRef, String)>| -> Result<Option<FlowEnd>, Diagnostic> {
                end.map(|(node, name)| own.flow_end(node, &name)).transpose()
            };
            let (origin, target) = (find(origin)?, find(target)?);
            own.flow(&variable, origin, target)
        })
    }

    /// Sets a parameter for the whole network at a node.
    fn set_domain_parameter(
        &self,
        py: Python<'_>,
        node: &Bound<'_, Node>,
        name: &str,
        value: Operand,
    ) -> PyResult<()> {
        let (node, value) = (self.core.inside(py, node)?, self.core.own(py, value)?);
        self.core.edit(py, |own| own.set_domain_parameter(node, name, value))
    }

    /// Adds the equation `left = right`.
    fn equation(&self, py: Python<'_>, left: Operand, right: Operand) -> PyResult<()> {
        let (left, right) = (self.core.own(py, left)?, self.core.own(py, right)?);
        self.core.edit(py, |own| own.equation(left, right))
    }

    /// Adds an equation that holds only at the start.
    fn initial_equation(&self, py: Python<'_>, left: Operand, right: Operand) -> PyResult<()> {
        let (left, right) = (self.core.own(py, left)?, self.core.own(py, right)?);
        self.core.edit(py, |own| own.initial_equation(left, right))
    }

    /// Requires a condition to hold.
    ///
    /// Args:
    ///     condition: What must be true.
    ///     message: What to say if it is not.
    ///     action: `error` to stop the run, or `warning`.
    ///     at_start: Whether it is checked only at the start.
    #[pyo3(signature = (condition, message, *, action="error", at_start=false))]
    fn require(
        &self,
        py: Python<'_>,
        condition: Operand,
        message: &str,
        action: &str,
        at_start: bool,
    ) -> PyResult<()> {
        let actions = [("error", Action::Error), ("warning", Action::Warn)];
        let action = choose(py, "action", action, &actions)?;
        let condition = self.core.own(py, condition)?;
        self.core.edit(py, |own| {
            if at_start {
                own.assert_at_start(condition, message, action)
            } else {
                own.assert(condition, message, action)
            }
        })
    }

    /// Assigns discrete variables when a condition becomes true.
    ///
    /// Args:
    ///     condition: The condition, or `None` for the start of the run.
    ///     updates: Pairs of a discrete variable and its new value.
    fn when(&self, py: Python<'_>, condition: Option<Operand>, updates: Updates) -> PyResult<()> {
        self.clause(py, vec![(condition, updates)])
    }

    /// Adds several cases like that of `when`. Of those that are triggered at
    /// the same moment, only the first makes its assignments.
    fn clause(&self, py: Python<'_>, cases: Vec<(Option<Operand>, Updates)>) -> PyResult<()> {
        let mut own = Vec::new();
        for (condition, updates) in cases {
            let condition = self.core.maybe(py, condition)?;
            own.push((
                condition.map_or(Trigger::Start, Trigger::BecomesTrue),
                self.core.pairs(py, updates)?,
            ));
        }
        let updates: Vec<Vec<(&Inner, Inner)>> = own
            .iter()
            .map(|(_, list)| list.iter().map(|(target, value)| (target, value.clone())).collect())
            .collect();
        let cases = own.iter().zip(&updates);
        let cases: Vec<_> =
            cases.map(|((trigger, _), updates)| (trigger.clone(), &**updates)).collect();
        self.core.edit(py, |own| own.clause(&cases))
    }

    /// Adds a chart of modes, each with equations of its own. The result is the
    /// number of the active mode, counted from zero in the order of `modes`.
    ///
    /// Args:
    ///     name: Its name.
    ///     modes: For each mode its equations as pairs of both sides. The first
    ///         mode is active at the start.
    ///     transitions: `(mode, next, condition)`, or `(mode, through, next,
    ///         condition)` to pass through a mode for a moment.
    ///     entry: For some modes, updates of discrete variables when the mode is
    ///         entered.
    ///     initial: Pairs of a mode and a condition on parameters with which the
    ///         run starts there.
    #[pyo3(signature = (name, modes, transitions, *, entry=None, initial=Vec::new()))]
    #[pyo3(text_signature = "($self, name, modes, transitions, *, entry=None, initial=())")]
    fn chart(
        &self,
        py: Python<'_>,
        name: &str,
        modes: &Bound<'_, PyAny>,
        transitions: Vec<Bound<'_, PyAny>>,
        entry: Option<&Bound<'_, PyAny>>,
        initial: Vec<(String, Operand)>,
    ) -> PyResult<Expr> {
        let mut chart = ChartBuilder::new();
        chart.locate(&here(py)?);
        let mut names: Vec<(String, ModeId)> = Vec::new();
        for pair in modes.call_method0("items")?.try_iter()? {
            let (mode, equations): (String, Updates) = pair?.extract()?;
            let id = chart.mode(&mode);
            let equations = self.core.pairs(py, equations)?;
            for (left, right) in equations {
                chart.equation(id, left, right);
            }
            names.push((mode, id));
        }
        let known: Vec<(&str, ModeId)> = names.iter().map(|(name, id)| (&**name, *id)).collect();
        let find = |name: &str| choose(py, "mode", name, &known);
        if let Some(entry) = entry {
            for pair in entry.call_method0("items")?.try_iter()? {
                let (mode, updates): (String, Updates) = pair?.extract()?;
                let id = find(&mode)?;
                let updates = self.core.pairs(py, updates)?;
                for (target, value) in updates {
                    chart.on_entry(id, &target, value);
                }
            }
        }
        for step in transitions {
            if step.len()? == 4 {
                let (from, through, to, condition): (String, String, String, Operand) =
                    step.extract()?;
                let condition = self.core.own(py, condition)?;
                chart.transition_through(find(&from)?, find(&through)?, find(&to)?, condition);
            } else {
                let (from, to, condition): (String, String, Operand) = step.extract()?;
                chart.transition(find(&from)?, find(&to)?, self.core.own(py, condition)?);
            }
        }
        for (mode, condition) in initial {
            chart.initial(find(&mode)?, self.core.own(py, condition)?);
        }
        self.core.edit(py, |own| own.chart(name, &chart)).map(|inner| self.expr(inner))
    }

    /// Adds the value that `input` had some time ago.
    ///
    /// Args:
    ///     name: The name of the result.
    ///     input: The value to delay.
    ///     delay: How long ago, with a unit of time.
    ///     maximum: The upper limit of `delay`, if it varies.
    ///     history: The result until the delay has passed since the start.
    #[pyo3(signature = (name, input, delay, *, maximum=None, history=None))]
    fn delay(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        delay: Operand,
        maximum: Option<Operand>,
        history: Option<Operand>,
    ) -> PyResult<Expr> {
        let (input, delay) = (self.core.own(py, input)?, self.core.own(py, delay)?);
        let (maximum, history) = (self.core.maybe(py, maximum)?, self.core.maybe(py, history)?);
        self.operator(py, name, &Operator::Delay { input, delay, maximum, history })
    }

    /// Adds the integral of `input` over time, which begins again at `initial`
    /// whenever `reset` becomes true.
    #[pyo3(signature = (name, input, initial, *, reset=None))]
    fn integral(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        initial: Operand,
        reset: Option<Operand>,
    ) -> PyResult<Expr> {
        let (input, initial) = (self.core.own(py, input)?, self.core.own(py, initial)?);
        let reset = self.core.maybe(py, reset)?;
        self.operator(py, name, &Operator::Integral { input, initial, reset })
    }

    /// Adds the integral of `input` over the last `window` seconds.
    fn moving_integral(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        window: Operand,
    ) -> PyResult<Expr> {
        let (input, window) = (self.core.own(py, input)?, self.core.own(py, window)?);
        self.operator(py, name, &Operator::MovingIntegral { input, window })
    }

    /// Adds a value that turns steps of `input` into ramps.
    fn transition(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        delay: Operand,
        rise: Operand,
        fall: Operand,
    ) -> PyResult<Expr> {
        let own = |operand| self.core.own(py, operand);
        let (input, delay, rise, fall) = (own(input)?, own(delay)?, own(rise)?, own(fall)?);
        self.operator(py, name, &Operator::Transition { input, delay, rise, fall })
    }

    /// Adds a value that follows `input` with limited rates of increase and
    /// decrease, both given as positive numbers.
    fn slew(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        rise: Operand,
        fall: Operand,
    ) -> PyResult<Expr> {
        let own = |operand| self.core.own(py, operand);
        let (input, rise, fall) = (own(input)?, own(rise)?, own(fall)?);
        self.operator(py, name, &Operator::Slew { input, rise, fall })
    }

    /// Adds the time at which `input` last passed through zero, or -1 s.
    ///
    /// Args:
    ///     name: The name of the result.
    ///     input: The watched value.
    ///     direction: `rising`, `falling` or `either`.
    #[pyo3(signature = (name, input, direction="either"))]
    fn last_crossing(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        direction: &str,
    ) -> PyResult<Expr> {
        let directions = [
            ("rising", Direction::Rising),
            ("falling", Direction::Falling),
            ("either", Direction::Either),
        ];
        let direction = choose(py, "direction", direction, &directions)?;
        let input = self.core.own(py, input)?;
        self.operator(py, name, &Operator::LastCrossing { input, direction })
    }

    /// Adds a transfer function of `input`, with coefficients in ascending
    /// powers.
    fn laplace(
        &self,
        py: Python<'_>,
        name: &str,
        input: Operand,
        numerator: Vec<Operand>,
        denominator: Vec<Operand>,
    ) -> PyResult<Expr> {
        let all = |list: Vec<Operand>| -> PyResult<Vec<Inner>> {
            list.into_iter().map(|own| self.core.own(py, own)).collect()
        };
        let (numerator, denominator) = (all(numerator)?, all(denominator)?);
        let input = self.core.own(py, input)?;
        self.operator(py, name, &Operator::Laplace { input, numerator, denominator })
    }

    /// Adds another component inside this one. Named values set its parameters.
    #[pyo3(signature = (name, component, **values))]
    fn child(
        &self,
        py: Python<'_>,
        name: &str,
        component: &Bound<'_, Definition>,
        values: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Child> {
        let component = component.get();
        self.core.shelf.check(py, component.library, "component")?;
        let mut given: Vec<(String, Inner)> = Vec::new();
        for (parameter, value) in values.into_iter().flatten() {
            given.push((parameter.extract()?, self.core.own(py, value.extract()?)?));
        }
        let id = self.core.edit(py, |own| {
            let id = own.child(name, component.id)?;
            given.into_iter().try_for_each(|(name, value)| own.set(id, &name, value))?;
            Ok(id)
        })?;
        let core = Arc::clone(&self.core);
        Ok(Child { core, id, component: component.id, name: name.to_owned() })
    }

    /// Sets a parameter of a child.
    fn set(
        &self,
        py: Python<'_>,
        child: &Bound<'_, Child>,
        name: &str,
        value: Operand,
    ) -> PyResult<()> {
        let (child, value) = (self.core.child(py, child)?, self.core.own(py, value)?);
        self.core.edit(py, |own| own.set(child, name, value))
    }

    /// Asks for another initial value or priority of a variable of a child.
    #[pyo3(signature = (child, name, value=None, *, priority=None))]
    fn target(
        &self,
        py: Python<'_>,
        child: &Bound<'_, Child>,
        name: &str,
        value: Option<Operand>,
        priority: Option<&str>,
    ) -> PyResult<()> {
        let priority = priority.map(|own| choose(py, "priority", own, &PRIORITIES)).transpose()?;
        let (child, value) = (self.core.child(py, child)?, self.core.maybe(py, value)?);
        self.core.edit(py, |own| own.target(child, name, value, priority))
    }

    /// Supplies an input of a child, instead of the user of the model.
    fn supply(&self, py: Python<'_>, input: Operand, value: Operand) -> PyResult<()> {
        let (input, value) = (self.core.own(py, input)?, self.core.own(py, value)?);
        self.core.edit(py, |own| own.supply(&input, value))
    }

    /// Connects two nodes, of this component or its children.
    fn connect(
        &self,
        py: Python<'_>,
        first: &Bound<'_, Node>,
        second: &Bound<'_, Node>,
    ) -> PyResult<()> {
        let (first, second) = (self.core.node(py, first)?.port, self.core.node(py, second)?.port);
        self.core.edit(py, |own| own.connect(first, second))
    }

    /// Connects a node to the reference of its domain, such as the ground.
    fn connect_reference(&self, py: Python<'_>, node: &Bound<'_, Node>) -> PyResult<()> {
        let port = self.core.node(py, node)?.port;
        self.core.edit(py, |own| {
            own.connect_reference(port);
            Ok(())
        })
    }

    /// Completes the component, which cannot change any more.
    fn finish(&self, py: Python<'_>) -> PyResult<Definition> {
        let done = self.core.state.with(|state| {
            let own = state.take().ok_or_else(finished)?;
            let library = self.core.shelf.read();
            own.resume(&library).finish()
        });
        let own = built(py, done.map_err(|refusal| unusable(py, "component", refusal))?)?;
        let id = self.core.shelf.change(|library| library.add(own));
        Ok(Definition { id, library: self.core.shelf.identity, name: self.name.clone() })
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.build.Component {}>", self.name)
    }
}

/// A finished component of a library.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Definition {
    pub id: ComponentId,
    pub library: Identity,
    name: String,
}

#[pymethods]
impl Definition {
    /// The name.
    #[getter]
    fn name(&self) -> &str {
        &self.name
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.build.Definition {}>", self.name)
    }
}

/// A connection point of a component or of one of its children.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Node {
    core: Arc<Core>,
    port: Port,
    /// The definition of the child that it belongs to.
    component: Option<ComponentId>,
    path: String,
}

impl Node {
    /// The number of an across variable at a node of a child. The library is
    /// free again before anything calls Python.
    fn across_index(&self, component: ComponentId, name: &str) -> Result<u32, Diagnostic> {
        let library = self.core.shelf.read();
        let node = self.port.node;
        let mut domain =
            library.domain(library.component(component).nodes[node.node.index()].domain);
        if let Some(member) = node.member {
            domain = library.domain(domain.members[member as usize].1);
        }
        let index = domain.across.iter().position(|own| own.name == name);
        index.and_then(|index| u32::try_from(index).ok()).ok_or_else(|| {
            let text = format!("domain `{}` has no across variable `{name}`", domain.name);
            Diagnostic::error("unknown-name", text)
        })
    }

    /// Writes a name of a child as its parent sees it.
    fn seen(&self, inner: Inner) -> Inner {
        let origin = inner.origin().clone();
        match self.port.child {
            Some(child) => Inner::new(ExprKind::Member(child, inner), origin),
            None => inner,
        }
    }
}

#[pymethods]
impl Node {
    /// An across variable at the node.
    fn __getitem__(&self, py: Python<'_>, name: &str) -> PyResult<Expr> {
        let origin = here(py)?;
        let inner = match self.component {
            None => self.core.edit(py, |own| own.across(self.port.node, name))?,
            Some(component) => {
                let index = self.across_index(component, name);
                let index = index.map_err(|error| error.at(&origin, "used here"));
                Inner::new(ExprKind::Across(self.port.node, built(py, index)?), origin)
            }
        };
        Ok(Expr::new(self.seen(inner), self.core.identity))
    }

    /// A member of a node that joins several domains; see `Library.bundle`.
    fn member(&self, py: Python<'_>, name: &str) -> PyResult<Self> {
        let path = format!("{}.{name}", self.path);
        let port = self.core.edit(py, |own| match self.port.child {
            Some(child) => own.port(child, &path),
            None => own.member(self.port.node, name).map(Port::from),
        })?;
        Ok(Self { core: Arc::clone(&self.core), port, component: self.component, path })
    }

    /// A parameter of the network at a node of the component itself.
    fn parameter(slf: &Bound<'_, Self>, name: &str) -> PyResult<Expr> {
        let (py, own) = (slf.py(), slf.get());
        let node = own.core.inside(py, slf)?;
        let inner = own.core.edit(py, |builder| builder.domain_parameter(node, name))?;
        Ok(Expr::new(inner, own.core.identity))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.build.Node {}>", self.path)
    }
}

/// A component inside another.
#[pyclass(module = "rustscape.build", frozen)]
pub struct Child {
    core: Arc<Core>,
    id: ChildId,
    component: ComponentId,
    name: String,
}

#[pymethods]
impl Child {
    /// A node, written `node` or `node.member`.
    fn node(&self, py: Python<'_>, path: &str) -> PyResult<Node> {
        let port = self.core.edit(py, |own| own.port(self.id, path))?;
        let (core, path) = (Arc::clone(&self.core), path.to_owned());
        Ok(Node { core, port, component: Some(self.component), path })
    }

    /// A variable, input or parameter, for use in equations of the parent.
    fn value(&self, py: Python<'_>, name: &str) -> PyResult<Expr> {
        let origin = here(py)?;
        let kind = {
            let library = self.core.shelf.read();
            let own = library.component(self.component);
            let index = |found: Option<usize>| found.and_then(|index| u32::try_from(index).ok());
            let variable = index(own.variables.iter().position(|own| own.name == name));
            let parameter = index(own.parameters.iter().position(|own| own.name == name));
            let variable = variable.map(|k| ExprKind::Variable(VariableId::from_index(k)));
            variable.or(parameter.map(|k| ExprKind::Parameter(ParameterId::from_index(k))))
        };
        let kind = kind.ok_or_else(|| {
            let text = format!("`{}` has no variable or parameter `{name}`", self.name);
            Diagnostic::error("unknown-name", text).at(&origin, "used here")
        });
        let inner = Inner::new(built(py, kind)?, origin.clone());
        let inner = Inner::new(ExprKind::Member(self.id, inner), origin);
        Ok(Expr::new(inner, self.core.identity))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.build.Child {}>", self.name)
    }
}
