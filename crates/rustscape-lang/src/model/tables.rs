//! `tablelookup` and `scatteredlookup`.
//!
//! The data become part of the model, so the parameters behind them cannot be
//! adjusted during a run. The query can be anything.
//!
//! The data can also be arrays of a domain. They are known only once it is
//! known which component gives them to the network, so the table is made when
//! the whole model is put together.

use rustscape_ir::{
    Diagnostic, Expr, ExprKind, Extrapolation, Interpolation, MAX_AXES, NetworkLookup, Origin,
    Partial, Table,
};
use rustscape_units::Unit;

use super::elaborate::Elaborator;
use super::report::{Outcome, Reported};
use super::term::{Needs, Run, Term, Varies, sizes, union};
use crate::spelling::closest;
use crate::syntax::ast::{self, Argument, ExprKind as Kind};
use crate::syntax::{Profile, Span};
use crate::value::{Array, Value};

/// The data of one argument.
struct Data {
    values: Array<f64>,
    unit: Unit,
    /// Where the data are written: a declaration, or the argument itself.
    origin: Origin,
    /// Where they are used, if that is somewhere else.
    used: Option<Origin>,
}

impl Data {
    /// Adds the places of the data to an error about them.
    fn at(&self, error: Diagnostic, label: impl Into<String>) -> Diagnostic {
        let error = error.at(&self.origin, label);
        match &self.used {
            Some(used) => error.at(used, "used here"),
            None => error,
        }
    }

    /// Numbers and unit for the table, in the unit they are written in.
    fn samples(&self) -> (Vec<f64>, String) {
        (self.values.items().to_vec(), self.unit.to_string())
    }
}

/// What goes into a table.
struct Content {
    axes: Vec<Data>,
    values: Data,
    needs: Needs,
}

/// Where the data of a table come from.
enum Source {
    /// They are known.
    Known(Table),
    /// They belong to a network, whose data are known only in a whole model:
    /// the breakpoints of each coordinate and the values.
    Network(Vec<Expr>, Expr, Interpolation, Extrapolation),
}

/// Units and places of shared arrays, and the arrays.
type Shared = (Vec<(Unit, Origin)>, Vec<Expr>);

/// The elements of a shared array.
pub(super) fn elements_of(whole: &Expr, dims: &[usize]) -> Array<Expr> {
    let rows = dims.first().copied().unwrap_or(1).max(1);
    let count: usize = dims.iter().product();
    let number = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    let element = |position: usize| {
        let kind =
            ExprKind::Element(whole.clone(), number(position % rows), number(position / rows));
        Expr::new(kind, whole.origin().clone())
    };
    Array::build(dims.to_vec(), (0..count).map(element).collect())
}

/// The shared array that an expression is an element of, with the element.
fn shared_part(expr: &Expr) -> Option<(&Expr, u32, u32)> {
    let ExprKind::Element(whole, row, column) = expr.kind() else { return None };
    let mut name = whole;
    while let ExprKind::Member(_, inner) = name.kind() {
        name = inner;
    }
    matches!(name.kind(), ExprKind::DomainData(..)).then_some((whole, *row, *column))
}

/// The shared arrays among whose elements a value was found, each once.
pub(super) fn shared_arrays(items: &[Expr]) -> Vec<Expr> {
    let found = std::cell::RefCell::new(Vec::<Expr>::new());
    // Every name is met once for each place in the shared parts of the items.
    let _ = Expr::rename(items, |name| {
        let mut inner = name;
        while let ExprKind::Member(_, own) = inner.kind() {
            inner = own;
        }
        let mut found = found.borrow_mut();
        if matches!(inner.kind(), ExprKind::DomainData(..))
            && !found.iter().any(|other| same_array(other, name))
        {
            found.push(name.clone());
        }
        name.clone()
    });
    found.into_inner()
}

/// Whether two expressions name the same shared array.
fn same_array(a: &Expr, b: &Expr) -> bool {
    match (a.kind(), b.kind()) {
        (ExprKind::DomainData(a, i), ExprKind::DomainData(b, j)) => a == b && i == j,
        (ExprKind::Member(a, i), ExprKind::Member(b, j)) => a == b && same_array(i, j),
        _ => false,
    }
}

/// Whether a parameter of a domain is an array of data.
pub(super) fn is_shared(term: &Term) -> bool {
    let run = term.run.as_ref();
    run.and_then(|run| run.items.items().first()).is_some_and(|item| shared_part(item).is_some())
}

impl<'p> Elaborator<'_, 'p> {
    /// `tablelookup(x1, ..., values, at1, ..., interpolation = ...,
    /// extrapolation = ...)`
    pub fn table_lookup(&mut self, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        const NAME: &str = "tablelookup";
        let options = ["interpolation", "extrapolation"];
        let (values, options) = self.arguments(NAME, arguments, &options)?;
        let count = values.len().saturating_sub(1) / 2;
        if values.len().is_multiple_of(2) || !(1..=MAX_AXES).contains(&count) {
            let help = "write `tablelookup(x, y, at)` for one coordinate and \
                        `tablelookup(x1, x2, y, at1, at2)` for two; there can be up to four";
            return Err(self.wrong_count(NAME, values.len(), span, help));
        }
        let outside = [
            ("linear", Extrapolation::Linear),
            ("nearest", Extrapolation::Nearest),
            ("error", Extrapolation::Error),
        ];
        let inside = [("linear", Interpolation::Linear), ("smooth", Interpolation::Smooth)];
        let interpolation = self.choice(&options, "interpolation", &inside)?;
        let extrapolation = self.choice(&options, "extrapolation", &outside)?;
        let terms = self.terms(&values[..=count])?;
        if let Some((mut axes, mut data)) = self.shared_content(&values[..=count], &terms)? {
            let (unit, _) = axes.pop().ok_or(Reported)?;
            let whole = data.pop().ok_or(Reported)?;
            let source = Source::Network(data, whole, interpolation, extrapolation);
            let needs = Needs::default();
            return self.looked_up(&source, &axes, unit, &needs, &values[count + 1..], span);
        }
        let content = self.content(&values[..=count], terms)?;
        self.check_grid(&content)?;
        let values_in_order = last_fastest(&content);
        let axes: Vec<_> = content.axes.iter().map(Data::samples).collect();
        let axes: Vec<_> = axes.iter().map(|(data, unit)| (&data[..], unit.as_str())).collect();
        let table = Table::gridded(
            super::units(),
            &axes,
            (&values_in_order, &content.values.unit.to_string()),
            interpolation,
            extrapolation,
            &content.values.origin,
        );
        self.known_table(table, &content, &values[count + 1..], span)
    }

    /// `scatteredlookup(x1, x2, values, at1, at2, extrapolation = ...)`
    pub fn scattered_lookup(&mut self, arguments: &'p [Argument], span: Span) -> Outcome<Term> {
        const NAME: &str = "scatteredlookup";
        let (values, options) = self.arguments(NAME, arguments, &["extrapolation"])?;
        let count = match values.len() {
            5 => 2,
            7 => 3,
            given => {
                let help = "write `scatteredlookup(x1, x2, y, at1, at2)`, or with a third \
                            coordinate `scatteredlookup(x1, x2, x3, y, at1, at2, at3)`";
                return Err(self.wrong_count(NAME, given, span, help));
            }
        };
        let outside = [
            ("linear", Extrapolation::Linear),
            ("nearest", Extrapolation::Nearest),
            ("error", Extrapolation::Error),
        ];
        let extrapolation = self.choice(&options, "extrapolation", &outside)?;
        if extrapolation == Extrapolation::Error
            && self.file().parse.profile() == Profile::Compatible
        {
            let at = options.first().map_or(span, |(_, argument)| argument.span);
            let message = "scattered data have no extrapolation `error` in `.ssc` files";
            let error = self.error("scape-only", at, message, "is a feature of Scape");
            return Err(self.report(
                error.help("rename the file to `.scape`, or choose `linear` or `nearest`"),
            ));
        }
        let terms = self.terms(&values[..=count])?;
        let content = self.content(&values[..=count], terms)?;
        for axis in &content.axes {
            if !axis.values.is_vector() || axis.values.len() != content.values.values.len() {
                let message = "scattered data need one coordinate for each value";
                let error = Diagnostic::error("invalid-table", message);
                let error = axis.at(error, format!("has size {}", sizes(axis.values.dims())));
                let label = format!("has size {}", sizes(content.values.values.dims()));
                return Err(self.report(content.values.at(error, label)));
            }
        }
        let axes: Vec<_> = content.axes.iter().map(Data::samples).collect();
        let axes: Vec<_> = axes.iter().map(|(data, unit)| (&data[..], unit.as_str())).collect();
        let (values_in_order, unit) = content.values.samples();
        let origin = &content.values.origin;
        let table = Table::scattered(
            super::units(),
            &axes,
            (&values_in_order, &unit),
            extrapolation,
            origin,
        );
        self.known_table(table, &content, &values[count + 1..], span)
    }

    fn wrong_count(&mut self, name: &str, given: usize, span: Span, help: &str) -> Reported {
        let message = format!("`{name}` cannot have {given} arguments");
        let error = self.error("argument-count", span, message, "here");
        self.report(error.help(help))
    }

    /// The method that an option names: directly, or by a member of an
    /// enumeration.
    fn choice<T: Copy>(
        &mut self,
        options: &[(&'static str, &'p Argument)],
        name: &'static str,
        choices: &[(&'static str, T)],
    ) -> Outcome<T> {
        let given = options.iter().find(|(other, _)| *other == name);
        let Some((_, argument)) = given else { return Ok(choices[0].1) };
        let value = &argument.value;
        let word = match &value.kind {
            Kind::Name(word) if !self.is_local(word) => Some(word.clone()),
            _ => None,
        };
        let word = if let Some(word) = word {
            word
        } else {
            let term = self.expr(value)?;
            match self.known(&term, value.span)? {
                Value::Members(members) if members.len() == 1 => {
                    members.items()[0].name.to_string()
                }
                other => {
                    let message = format!("`{name}` must be the name of a method");
                    let label = format!("is {}", other.describe());
                    return Err(self.fail("type-mismatch", value.span, message, label));
                }
            }
        };
        if let Some((_, method)) = choices.iter().find(|(other, _)| *other == word) {
            return Ok(*method);
        }
        let message = format!("there is no {name} `{word}` for this kind of table");
        let error = self.error("unknown-name", value.span, message, "is not known");
        let names = || choices.iter().map(|(name, _)| *name);
        let help = match closest(&word, names()) {
            Some(near) => format!("did you mean `{near}`?"),
            None => format!("possible: {}", names().collect::<Vec<_>>().join(", ")),
        };
        Err(self.report(error.help(help)))
    }

    fn terms(&mut self, arguments: &[&'p Argument]) -> Outcome<Vec<Term>> {
        arguments.iter().map(|argument| self.expr(&argument.value)).collect()
    }

    /// The data of a table: its coordinates, then its values.
    fn content(&mut self, arguments: &[&'p Argument], terms: Vec<Term>) -> Outcome<Content> {
        let mut needs = Needs::default();
        let mut data = Vec::with_capacity(arguments.len());
        for (argument, term) in arguments.iter().zip(terms) {
            needs = union(&needs, &term.needs);
            let span = argument.value.span;
            let declared = self.declaration_of(&argument.value);
            if term.known.is_none() {
                let message = "the data of a table must be known before the run";
                let label = format!("is {} that varies", term.describe());
                return Err(self.fail("not-fixed", span, message, label));
            }
            let known = self.known(&term, span)?;
            let Some(quantity) = known.to_quantity() else {
                let message = "the data of a table must be numbers";
                let label = format!("is {}", known.describe());
                return Err(self.fail("type-mismatch", span, message, label));
            };
            let unit = quantity.measure.unit().clone();
            // Differences of temperatures have no other zero.
            let (values, unit) = if quantity.measure.is_point() || unit.offset() == 0.0 {
                (quantity.values, unit)
            } else {
                (quantity.to_si(), Unit::si(unit.dimension()))
            };
            let used = declared.as_ref().map(|_| self.origin(span));
            let origin = declared.unwrap_or_else(|| self.origin(span));
            data.push(Data { values, unit, origin, used });
        }
        let values = data.pop().ok_or(Reported)?;
        Ok(Content { axes: data, values, needs })
    }

    /// Where the member is declared that an expression names.
    fn declaration_of(&self, expr: &ast::Expr) -> Option<Origin> {
        let Kind::Name(name) = &expr.kind else { return None };
        let id = self.visible(name).filter(|_| !self.is_defined_inside(name))?;
        Some(self.value_origin(id))
    }

    /// Checks what concerns single coordinates, to point at the right one.
    fn check_grid(&mut self, content: &Content) -> Outcome {
        let (values, axes) = (&content.values, &content.axes);
        let mut expected = Vec::new();
        for (index, axis) in axes.iter().enumerate() {
            let number = index + 1;
            let items = axis.values.items();
            let wrong = |message: String, label: String| {
                axis.at(Diagnostic::error("invalid-table", message), label)
            };
            if !axis.values.is_vector() && items.len() != 1 {
                let label = format!("has size {}", sizes(axis.values.dims()));
                let message = format!("coordinate {number} of a table must be a row or a column");
                return Err(self.report(wrong(message, label)));
            }
            let ordered = |up: bool| {
                items.windows(2).all(|pair| if up { pair[0] < pair[1] } else { pair[0] > pair[1] })
            };
            if !ordered(true) && !ordered(false) {
                let rises = items.len() > 1 && items[1] > items[0];
                let off = items
                    .windows(2)
                    .position(|p| if rises { p[0] >= p[1] } else { p[0] <= p[1] })
                    .map_or(1, |position| position + 2);
                let message = format!("coordinate {number} of a table must rise or fall strictly");
                let label = format!("is out of order at element {off}");
                return Err(self.report(wrong(message, label)));
            }
            expected.push(items.len());
        }
        let dims = values.values.dims();
        let fits = match expected.as_slice() {
            [one] => (values.values.is_vector() || *one == 1) && values.values.len() == *one,
            several => {
                let size = |index: usize| dims.get(index).copied().unwrap_or(1);
                (0..several.len().max(dims.len()))
                    .all(|index| size(index) == several.get(index).copied().unwrap_or(1))
            }
        };
        if fits {
            return Ok(());
        }
        let wanted = match expected.as_slice() {
            [one] => format!("{one} values"),
            several => format!("size {}", sizes(several)),
        };
        let message = format!("the values of this table must have {wanted}, as its coordinates do");
        let label = format!("has size {}", sizes(dims));
        Err(self.report(values.at(Diagnostic::error("invalid-table", message), label)))
    }

    /// The shared arrays that are the data of a table, with their units and
    /// places; nothing if the data are something else.
    fn shared_content(
        &mut self,
        arguments: &[&'p Argument],
        terms: &[Term],
    ) -> Outcome<Option<Shared>> {
        let mut places = Vec::new();
        let mut arrays = Vec::new();
        let mut other = None;
        for (argument, term) in arguments.iter().zip(terms) {
            let run = term.run.as_ref().filter(|_| term.known.is_none());
            if let Some(whole) = run.and_then(|run| self.whole_array(run)) {
                let unit = run.and_then(|run| run.unit.clone()).unwrap_or_else(Unit::one);
                places.push((unit, self.origin(argument.value.span)));
                arrays.push(whole);
            } else {
                other = Some(argument.value.span);
            }
        }
        match other {
            None => Ok(Some((places, arrays))),
            Some(_) if arrays.is_empty() => Ok(None),
            Some(span) => {
                let message =
                    "the data of a table must all come from the domain of a node, or none";
                let error = self.error("not-fixed", span, message, "is no array of a domain");
                Err(self.report(error.at(&places[0].1, "is an array of a domain")))
            }
        }
    }

    /// The shared array that expressions are all the elements of, in order.
    fn whole_array(&self, run: &Run) -> Option<Expr> {
        let items = run.items.items();
        let (whole, ..) = shared_part(items.first()?)?;
        let dims = self.shared_dims(whole)?;
        let rows = dims.first().copied()?;
        let fits = items.len() == dims.iter().product::<usize>()
            && items.iter().enumerate().all(|(position, item)| {
                shared_part(item).is_some_and(|(array, row, column)| {
                    (row as usize, column as usize) == (position % rows, position / rows)
                        && same_array(array, whole)
                })
            });
        fits.then(|| whole.clone())
    }

    /// The declared size of a shared array.
    fn shared_dims(&self, whole: &Expr) -> Option<Vec<usize>> {
        let library = &self.session.library;
        let mut inside: Option<&rustscape_ir::Component> = None;
        let mut name = whole;
        while let ExprKind::Member(child, inner) = name.kind() {
            let child = child.index();
            let component = match inside {
                None => self.plan.children.get(child)?.component,
                Some(outer) => outer.children.get(child)?.component,
            };
            inside = Some(library.component(component));
            name = inner;
        }
        let ExprKind::DomainData(at, index) = name.kind() else { return None };
        // Only a domain has such arrays itself. Its intermediates use them.
        if let Some((_, _, value, _)) = self.plan.shared.get(*index as usize) {
            return Some(value.dims.clone());
        }
        let node = at.node.index();
        let domain = match inside {
            None => self.plan.nodes.get(node)?.1,
            Some(component) => component.nodes.get(node)?.domain,
        };
        let member = at.member.map(|member| member as usize);
        let domain = match member {
            None => domain,
            Some(member) => library.domain(domain).members.get(member)?.1,
        };
        Some(library.domain(domain).data.get(*index as usize)?.default.dims.clone())
    }

    fn known_table(
        &mut self,
        table: Result<Table, Diagnostic>,
        content: &Content,
        query: &[&'p Argument],
        span: Span,
    ) -> Outcome<Term> {
        let table = table.map_err(|error| {
            self.report(match &content.values.used {
                Some(used) => error.at(used, "used here"),
                None => error,
            })
        })?;
        let axes: Vec<(Unit, Origin)> =
            content.axes.iter().map(|axis| (axis.unit.clone(), axis.origin.clone())).collect();
        let unit = content.values.unit.clone();
        self.looked_up(&Source::Known(table), &axes, unit, &content.needs, query, span)
    }

    /// The value of a table at a point, element by element.
    fn looked_up(
        &mut self,
        source: &Source,
        axes: &[(Unit, Origin)],
        unit: Unit,
        data_needs: &Needs,
        query: &[&'p Argument],
        span: Span,
    ) -> Outcome<Term> {
        let origin = self.origin(span);
        let mut varies = Varies::Never;
        let mut needs = std::rc::Rc::clone(data_needs);
        let mut points: Option<Array<Vec<Expr>>> = None;
        let mut known: Option<Vec<Value>> = Some(Vec::new());
        for (argument, (axis, declared)) in query.iter().zip(axes) {
            let at = argument.value.span;
            let term = self.expr(&argument.value)?;
            let run = self.run(&term, at)?;
            varies = varies.max(term.varies);
            needs = union(&needs, &term.needs);
            let (items, unit) = Run::clone(&run).into_numbers(&self.origin(at));
            if !unit.is_commensurate(axis) {
                let message = "a table must be asked in the unit of its coordinate";
                let error = self
                    .error("unit-mismatch", at, message, format!("has unit {unit}"))
                    .at(declared, format!("has unit {axis}"));
                return Err(self.report(error));
            }
            known = known.zip(term.known).map(|(mut all, value)| {
                all.push(value);
                all
            });
            points = Some(match points {
                None => items.map(|item| vec![item.clone()]),
                Some(points) => {
                    let joined = self.evaluator.zip(&points, &items, |point, item| {
                        point.iter().chain([item]).cloned().collect()
                    });
                    joined.map_err(|problem| self.problem(problem, at, &[]))?
                }
            });
        }
        let points = points.ok_or(Reported)?;
        let items = points.map(|point| {
            let kind = match source {
                Source::Known(table) => ExprKind::Lookup(table.clone(), point.clone()),
                Source::Network(axes, values, interpolation, extrapolation) => {
                    ExprKind::NetworkLookup(NetworkLookup {
                        interpolation: *interpolation,
                        extrapolation: *extrapolation,
                        axes: axes.clone(),
                        values: values.clone(),
                        point: point.clone(),
                    })
                }
            };
            Expr::new(kind, origin.clone())
        });
        let value = match source {
            Source::Known(table) => {
                known.and_then(|known| evaluated(table, &known, items.dims())).map(|values| {
                    let shown =
                        |si: &f64| unit.from_si(*si, rustscape_units::Temperature::Absolute);
                    Value::quantity(values.map(shown), unit.clone())
                })
            }
            Source::Network(..) => None,
        };
        let needs = if value.is_some() { needs } else { Needs::default() };
        let run = Some(std::rc::Rc::new(Run { items, unit: Some(unit) }));
        Ok(Term { known: value, needs, run, varies })
    }
}

/// The values of a table at known points; nothing if one of them is outside
/// and the table has no values there.
fn evaluated(table: &Table, query: &[Value], dims: &[usize]) -> Option<Array<f64>> {
    let query: Vec<Array<f64>> =
        query.iter().map(|value| Some(value.to_quantity()?.to_si())).collect::<Option<_>>()?;
    let count = dims.iter().product();
    let mut values = Vec::with_capacity(count);
    for position in 0..count {
        let coordinate = |axis: &Array<f64>| {
            axis.single().or(axis.items().get(position)).copied().unwrap_or(f64::NAN)
        };
        let point: Vec<f64> = query.iter().map(coordinate).collect();
        if table.extrapolation() == Extrapolation::Error && !table.contains(&point) {
            return None;
        }
        values.push(table.evaluate(Partial::VALUE, &point));
    }
    Some(Array::build(dims.to_vec(), values))
}

/// The values of a grid with the last coordinate changing fastest. In arrays
/// of the language it is the first.
fn last_fastest(content: &Content) -> Vec<f64> {
    let counts: Vec<usize> = content.axes.iter().map(|axis| axis.values.len()).collect();
    let items = content.values.values.items();
    (0..items.len())
        .map(|mut position| {
            let mut index = vec![0; counts.len()];
            for (axis, count) in counts.iter().enumerate().rev() {
                index[axis] = position % count;
                position /= count;
            }
            let strided = index.iter().zip(&counts).rev();
            items[strided.fold(0, |sum, (index, count)| sum * count + index)]
        })
        .collect()
}
