//! Equations as `f(x) + dq(x)/dt = 0`, with as few unknowns as is reasonable, and
//! with unknowns and equations of a size near one.
//!
//! The solver judges what it finds in volts and amperes. A model of this engine also
//! has pressures, temperatures and speeds, and its equations have no common unit. So
//! each unknown is given to the solver as its distance from the operating point in
//! units of its own, and each equation is divided by the largest of its slopes.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_analysis::Outcome;
use rustscape_compile::CompiledModel;
use rustscape_compile::NominalSource;
use rustscape_ir::{
    BinaryOp, DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, Op, UnaryOp, VariableId,
};
use rustscape_units::{Base, Unit};

use crate::matching::Pairs;
use crate::prepare::{Prepared, Values, refused};

/// What rounding leaves of a sum that is zero, relative to its terms.
const NOTHING: f64 = 1e-13;
/// A slope this much smaller than the largest does not decide a variable.
const WEAK: f64 = 0.1;

/// A sum of unknowns with constant factors, and a constant.
#[derive(Debug, Clone, Default)]
pub(crate) struct Combination {
    pub terms: Vec<(usize, f64)>,
    pub constant: f64,
}

/// One equation of the solver.
#[derive(Debug, Clone, Default)]
pub(crate) struct Row {
    /// The residual of the model it comes from, if it is none of our own.
    pub equation: Option<usize>,
    /// The unknown that it is paired with.
    pub unknown: usize,
    /// It is multiplied by this.
    pub weight: f64,
    /// Terms with constant factors, by unknown.
    pub linear: Vec<(usize, f64)>,
    pub constant: f64,
    /// Terms with constant factors that are differentiated by time.
    pub charges: Vec<(usize, f64)>,
    /// The position of the rest among [`Form::roots`].
    pub bent: Option<usize>,
    /// The positions of its slopes there, with what each means for the unknowns.
    pub slopes: Vec<(usize, Vec<(usize, f64)>)>,
}

/// The equations for the solver.
#[derive(Debug)]
pub(crate) struct Form {
    pub graph: Graph,
    /// What has to be evaluated: rests of equations and their slopes.
    pub roots: Vec<ExprId>,
    pub rows: Vec<Row>,
    /// The symbol of each unknown.
    pub unknowns: Vec<usize>,
    pub names: Vec<String>,
    /// One unit of each unknown for the solver.
    pub sizes: Vec<f64>,
    /// The values of the unknowns at the operating point.
    pub rest: Vec<f64>,
    /// The unknowns that are waves, in the order of [`Prepared::waves`].
    pub waves: Vec<usize>,
    /// Each symbol as a sum of unknowns, if it is one.
    pub symbols: Vec<Option<Combination>>,
    /// For each symbol the one that it is the time derivative of.
    pub rate_of: Vec<Option<usize>>,
    /// The arguments of exponentials, each with the unknowns it depends on.
    pub steep: Vec<(ExprId, Vec<usize>)>,
}

/// An equation while variables are replaced.
#[derive(Debug, Clone, Default)]
struct Draft {
    equation: Option<usize>,
    linear: BTreeMap<usize, f64>,
    charges: BTreeMap<usize, f64>,
    constant: f64,
    bent: Option<ExprId>,
    /// The symbols in the bent part.
    uses: BTreeSet<usize>,
}

impl Draft {
    fn is_linear(&self) -> bool {
        self.bent.is_none() && self.charges.is_empty()
    }
}

/// Splits a sum into its terms with constant factors.
pub(crate) fn terms(graph: &Graph, root: ExprId) -> Vec<(ExprId, f64)> {
    let mut found = Vec::new();
    // Operands have smaller numbers, so each expression is complete when it comes.
    let mut pending = BTreeMap::from([(root, 1.0)]);
    while let Some((id, factor)) = pending.pop_last() {
        let mut add = |id, own: f64| *pending.entry(id).or_insert(0.0) += own;
        match *graph.op(id) {
            Op::Binary(BinaryOp::Add, a, b) => {
                add(a, factor);
                add(b, factor);
            }
            Op::Binary(BinaryOp::Subtract, a, b) => {
                add(a, factor);
                add(b, -factor);
            }
            Op::Unary(UnaryOp::Negate, a) => add(a, -factor),
            Op::Unary(UnaryOp::Quiet, a) => add(a, factor),
            Op::Binary(BinaryOp::Multiply, a, b) => {
                match (graph.as_constant(a), graph.as_constant(b)) {
                    (Some(own), _) => add(b, factor * own),
                    (_, Some(own)) => add(a, factor * own),
                    _ => found.push((id, factor)),
                }
            }
            Op::Binary(BinaryOp::Divide, a, b) => match graph.as_constant(b) {
                Some(own) => add(a, factor / own),
                None => found.push((id, factor)),
            },
            _ => found.push((id, factor)),
        }
    }
    found
}

pub(crate) fn symbols_in(graph: &Graph, root: ExprId) -> BTreeSet<usize> {
    let all = graph.reachable(&[root]).into_iter();
    all.filter_map(|id| if let Op::Variable(own) = graph.op(id) { Some(own.index()) } else { None })
        .collect()
}

/// Adds to a sum of terms, and drops a term that has become nothing but rounding.
fn add(sum: &mut BTreeMap<usize, f64>, symbol: usize, value: f64) {
    let old = sum.get(&symbol).copied().unwrap_or(0.0);
    let new = old + value;
    if new.abs() <= NOTHING * old.abs().max(value.abs()) {
        sum.remove(&symbol);
    } else {
        sum.insert(symbol, new);
    }
}

struct Builder<'a> {
    model: &'a CompiledModel,
    prepared: &'a Prepared,
    graph: Graph,
    rate_of: Vec<Option<usize>>,
    /// Typical sizes of the symbols.
    sizes: Vec<f64>,
    /// Rates that are unknowns of their own.
    free: BTreeSet<usize>,
    /// Symbols that must stay unknowns.
    kept: BTreeSet<usize>,
    drafts: Vec<Draft>,
    /// Symbols that were replaced, in this order.
    replaced: Vec<(usize, BTreeMap<usize, f64>, f64)>,
}

/// Builds the equations. `omega` is the angular frequency that rates are compared at, and
/// `kept` lists symbols that must stay unknowns. The sizes of currents and the like come
/// from slopes at the operating point, and also from those with all voltages `swing`
/// volts away.
pub(crate) fn form(
    model: &CompiledModel,
    prepared: &Prepared,
    omega: f64,
    kept: &[usize],
    swing: f64,
) -> Outcome<Form> {
    let mut builder = Builder::new(model, prepared, omega, kept);
    builder.link_rates();
    builder.replace().map_err(|error| vec![error])?;
    builder.finish(omega, swing)
}

impl<'a> Builder<'a> {
    fn new(model: &'a CompiledModel, prepared: &'a Prepared, omega: f64, kept: &[usize]) -> Self {
        let count = prepared.symbols;
        let info = |k: usize| model.symbol_info(model.symbol_at(k));
        let numbers: HashMap<_, usize> =
            (0..count).map(|k| ((info(k).variable, info(k).element, info(k).order), k)).collect();
        let before = |k: usize| {
            let own = info(k);
            numbers.get(&(own.variable, own.element, own.order.checked_sub(1)?)).copied()
        };
        let mut sizes: Vec<f64> = (0..count)
            .map(|k| {
                let size = model.scaling(model.symbol_at(k)).0.abs();
                let size = if size > 0.0 && size.is_finite() { size } else { 1.0 };
                (0..info(k).order).fold(size, |size, _| size * omega)
            })
            .collect();
        sizes.resize(count + prepared.waves.len(), 1.0);
        let mut graph = prepared.graph.clone();
        let drafts: Vec<Draft> = (prepared.rows.iter().enumerate())
            .map(|(equation, root)| draft(&mut graph, equation, *root))
            .collect();
        let mut kept: BTreeSet<usize> = kept.iter().copied().collect();
        kept.extend(count..count + prepared.waves.len());
        for draft in &drafts {
            for argument in draft.bent.iter().flat_map(|bent| arguments(&graph, *bent)) {
                kept.extend(symbols_in(&graph, argument));
            }
        }
        let rate_of = (0..count).map(before).chain(prepared.waves.iter().map(|_| None)).collect();
        let free = BTreeSet::new();
        Self { model, prepared, graph, rate_of, sizes, free, kept, drafts, replaced: Vec::new() }
    }

    /// Lets rates with a constant factor act through charges, and makes the others
    /// unknowns with an equation of their own.
    fn link_rates(&mut self) {
        let mut plain: BTreeSet<usize> = BTreeSet::new();
        let mut bent: BTreeSet<usize> = BTreeSet::new();
        for draft in &self.drafts {
            plain.extend(draft.linear.keys());
            bent.extend(&draft.uses);
        }
        let used: BTreeSet<usize> = plain.union(&bent).copied().collect();
        for &symbol in &used {
            let Some(base) = self.rate_of[symbol] else { continue };
            // What a second derivative differentiates, what stands in a bent part, and
            // the rate of something that is not in the equations itself, such as the
            // angle of a shaft that only turns.
            let is_base = used.iter().any(|other| self.rate_of[*other] == Some(symbol));
            let is_base_used = used.contains(&base) || self.rate_of[base].is_some();
            if is_base || bent.contains(&symbol) || !is_base_used || self.kept.contains(&symbol) {
                self.free.insert(symbol);
                if is_base_used {
                    let linear = BTreeMap::from([(symbol, 1.0)]);
                    let charges = BTreeMap::from([(base, -1.0)]);
                    self.drafts.push(Draft { linear, charges, ..Draft::default() });
                }
            }
        }
        // The base of a second derivative needs an equation even if nothing uses it.
        for symbol in used.iter().filter_map(|symbol| self.rate_of[*symbol]) {
            if let Some(base) = self.rate_of[symbol]
                && !used.contains(&symbol)
                && self.free.insert(symbol)
            {
                let linear = BTreeMap::from([(symbol, 1.0)]);
                let charges = BTreeMap::from([(base, -1.0)]);
                self.drafts.push(Draft { linear, charges, ..Draft::default() });
            }
        }
        for draft in &mut self.drafts {
            let rates: Vec<(usize, f64)> = (draft.linear.iter())
                .filter(|(symbol, _)| !self.free.contains(symbol))
                .filter_map(|(symbol, factor)| Some((self.rate_of[*symbol]?, *factor)))
                .collect();
            draft
                .linear
                .retain(|symbol, _| self.rate_of[*symbol].is_none() || self.free.contains(symbol));
            for (base, factor) in rates {
                add(&mut draft.charges, base, factor);
            }
        }
    }

    /// Replaces variables that an equation gives as a sum of a few others. Models have
    /// many of them: each connection and each resistor makes some.
    fn replace(&mut self) -> Result<(), Diagnostic> {
        let mut places: HashMap<usize, BTreeSet<usize>> = HashMap::new();
        for (row, draft) in self.drafts.iter().enumerate() {
            for symbol in draft.linear.keys().chain(draft.charges.keys()) {
                places.entry(*symbol).or_default().insert(row);
            }
        }
        let bent: BTreeSet<usize> =
            self.drafts.iter().flat_map(|draft| draft.uses.iter().copied()).collect();
        let is_linear: Vec<bool> = self.drafts.iter().map(Draft::is_linear).collect();
        let mut waiting: BTreeSet<(usize, usize)> = (is_linear.iter().enumerate())
            .filter(|(_, linear)| **linear)
            .map(|(row, _)| (self.drafts[row].linear.len(), row))
            .collect();
        let mut done = vec![false; self.drafts.len()];
        while let Some((length, row)) = waiting.pop_first() {
            if length == 0 {
                self.check_empty(row)?;
                done[row] = true;
                continue;
            }
            let Some(symbol) = self.choose(row, &places, &bent) else { continue };
            done[row] = true;
            let Draft { mut linear, constant, .. } = std::mem::take(&mut self.drafts[row]);
            let own = linear.remove(&symbol).unwrap_or(1.0);
            for other in linear.keys() {
                places.entry(*other).or_default().remove(&row);
            }
            for factor in linear.values_mut() {
                *factor /= -own;
            }
            let constant = -constant / own;
            for other in places.remove(&symbol).unwrap_or_default() {
                if other == row {
                    continue;
                }
                let draft = &mut self.drafts[other];
                let before = draft.linear.len();
                if let Some(factor) = draft.linear.remove(&symbol) {
                    draft.constant += factor * constant;
                    for (term, own) in &linear {
                        add(&mut draft.linear, *term, factor * own);
                    }
                }
                if let Some(factor) = draft.charges.remove(&symbol) {
                    for (term, own) in &linear {
                        add(&mut draft.charges, *term, factor * own);
                    }
                }
                for term in linear.keys() {
                    let has = draft.linear.contains_key(term) || draft.charges.contains_key(term);
                    let list = places.entry(*term).or_default();
                    if has {
                        list.insert(other)
                    } else {
                        list.remove(&other)
                    };
                }
                if is_linear[other] && waiting.remove(&(before, other)) {
                    waiting.insert((draft.linear.len(), other));
                } else if is_linear[other] && !done[other] {
                    // It gave nothing before, but may now.
                    waiting.insert((draft.linear.len(), other));
                }
            }
            self.replaced.push((symbol, linear, constant));
        }
        let mut keep = done.iter();
        self.drafts.retain(|_| !*keep.next().unwrap_or(&false));
        Ok(())
    }

    fn check_empty(&self, row: usize) -> Result<(), Diagnostic> {
        if self.drafts[row].constant.abs() <= 1e-9 {
            return Ok(());
        }
        Err(self.at(&self.drafts[row], refused("an equation contradicts the others")))
    }

    fn at(&self, draft: &Draft, error: Diagnostic) -> Diagnostic {
        match draft.equation.and_then(|row| self.model.equation_behind(row)) {
            Some(equation) => error.at(&equation.origin, "this equation"),
            None => error,
        }
    }

    /// The variable that an equation should give, if it is worth it.
    fn choose(
        &self,
        row: usize,
        places: &HashMap<usize, BTreeSet<usize>>,
        bent: &BTreeSet<usize>,
    ) -> Option<usize> {
        let linear = &self.drafts[row].linear;
        let length = linear.len();
        let weight = |symbol: usize, factor: f64| (factor * self.sizes[symbol]).abs();
        let largest = linear.iter().map(|(k, factor)| weight(*k, *factor)).fold(0.0, f64::max);
        let uses = |symbol: usize| places.get(&symbol).map_or(0, BTreeSet::len);
        let worth = |symbol: usize| {
            let others = uses(symbol).saturating_sub(1);
            (length - 1) * others <= length + others + 2 && (length <= 2 || !bent.contains(&symbol))
        };
        (linear.iter())
            .filter(|(symbol, _)| !self.kept.contains(symbol) && worth(**symbol))
            .filter(|(symbol, factor)| {
                // Of two variables either can be given by the other.
                length <= 2 || weight(**symbol, **factor) >= WEAK * largest
            })
            .min_by_key(|(symbol, _)| (uses(**symbol), **symbol))
            .map(|(symbol, _)| *symbol)
    }

    fn finish(mut self, omega: f64, swing: f64) -> Outcome<Form> {
        let count = self.sizes.len();
        // Unknowns are what is left.
        let mut left: BTreeSet<usize> = (self.prepared.symbols..count).collect();
        let gone: BTreeSet<usize> = self.replaced.iter().map(|(symbol, ..)| *symbol).collect();
        for draft in &self.drafts {
            left.extend(draft.linear.keys().chain(draft.charges.keys()));
            left.extend(draft.uses.iter().filter(|symbol| !gone.contains(symbol)));
        }
        for (_, terms, _) in &self.replaced {
            left.extend(terms.keys().filter(|symbol| !gone.contains(symbol)));
        }
        let unknowns: Vec<usize> = left.into_iter().collect();
        let number: HashMap<usize, usize> =
            unknowns.iter().enumerate().map(|(k, symbol)| (*symbol, k)).collect();
        let mut symbols: Vec<Option<Combination>> = vec![None; count];
        for (k, symbol) in unknowns.iter().enumerate() {
            symbols[*symbol] = Some(Combination { terms: vec![(k, 1.0)], constant: 0.0 });
        }
        // What was replaced last depends only on unknowns.
        for (symbol, terms, constant) in self.replaced.iter().rev() {
            let mut sum = BTreeMap::new();
            let mut whole = *constant;
            for (term, factor) in terms {
                let Some(own) = &symbols[*term] else { continue };
                whole += factor * own.constant;
                own.terms.iter().for_each(|(k, value)| add(&mut sum, *k, factor * value));
            }
            symbols[*symbol] =
                Some(Combination { terms: sum.into_iter().collect(), constant: whole });
        }
        for symbol in &self.prepared.fixed {
            let constant = self.prepared.rest[*symbol];
            symbols[*symbol] = Some(Combination { terms: Vec::new(), constant });
        }
        let waves: Vec<usize> = (self.prepared.symbols..count).map(|k| number[&k]).collect();
        let (rows, roots) = self.rows(&number, &symbols)?;
        let steep = self.steep(&rows, &roots, &number);
        let rest = self.rest(&unknowns);
        let names = unknowns.iter().map(|symbol| self.name(*symbol)).collect();
        let sizes = unknowns.iter().map(|symbol| self.sizes[*symbol]).collect();
        let mut form = Form {
            graph: Graph::default(),
            roots: Vec::new(),
            rows,
            unknowns,
            names,
            sizes,
            rest,
            waves,
            symbols,
            rate_of: std::mem::take(&mut self.rate_of),
            steep: Vec::new(),
        };
        // A graph of its own with nothing that is not needed.
        let all: Vec<ExprId> =
            roots.iter().copied().chain(steep.iter().map(|(argument, _)| *argument)).collect();
        let all = form.graph.rewrite_from(&self.graph, &all, |_, _, _| None);
        let (own, arguments) = all.split_at(roots.len());
        form.roots = own.to_vec();
        form.steep = arguments.iter().copied().zip(steep.into_iter().map(|(_, on)| on)).collect();
        self.pair(&mut form, omega, swing)?;
        Ok(form)
    }

    fn name(&self, symbol: usize) -> String {
        match symbol.checked_sub(self.prepared.symbols) {
            Some(wave) => self.prepared.waves[wave].name.clone(),
            None => self.model.name(self.model.symbol_at(symbol)),
        }
    }

    /// The equations with their slopes.
    fn rows(
        &mut self,
        number: &HashMap<usize, usize>,
        symbols: &[Option<Combination>],
    ) -> Outcome<(Vec<Row>, Vec<ExprId>)> {
        let mut roots = Vec::new();
        let mut known: HashMap<usize, HashMap<ExprId, Option<ExprId>>> = HashMap::new();
        let mut rows = Vec::with_capacity(self.drafts.len());
        for draft in &self.drafts {
            let by_unknown = |list: &BTreeMap<usize, f64>| {
                list.iter().map(|(symbol, factor)| (number[symbol], *factor)).collect()
            };
            let mut row = Row {
                equation: draft.equation,
                linear: by_unknown(&draft.linear),
                charges: by_unknown(&draft.charges),
                constant: draft.constant,
                ..Row::default()
            };
            if let Some(bent) = draft.bent {
                row.bent = Some(roots.len());
                roots.push(bent);
                for symbol in &draft.uses {
                    let index = u32::try_from(*symbol).expect("fewer than 2^32 symbols");
                    let own = VariableId::from_index(index);
                    let own = self.graph.variable(own, rustscape_ir::Shape::SCALAR);
                    let slope = self
                        .graph
                        .differentiate_again(
                            bent,
                            own,
                            &self.model.model().hosts,
                            DEFAULT_SIZE_LIMIT,
                            known.entry(*symbol).or_default(),
                        )
                        .map_err(|error| vec![error])?;
                    let (Some(slope), Some(meaning)) = (slope.expression, &symbols[*symbol]) else {
                        continue;
                    };
                    row.slopes.push((roots.len(), meaning.terms.clone()));
                    roots.push(slope);
                }
            }
            rows.push(row);
        }
        Ok((rows, roots))
    }

    /// The arguments of exponentials in bent parts.
    fn steep(
        &self,
        rows: &[Row],
        roots: &[ExprId],
        number: &HashMap<usize, usize>,
    ) -> Vec<(ExprId, Vec<usize>)> {
        let mut found = BTreeSet::new();
        for bent in rows.iter().filter_map(|row| row.bent) {
            found.extend(arguments(&self.graph, roots[bent]));
        }
        let on = |argument| {
            let symbols = symbols_in(&self.graph, argument).into_iter();
            symbols.filter_map(|symbol| number.get(&symbol).copied()).collect()
        };
        found.into_iter().map(|argument| (argument, on(argument))).collect()
    }

    /// The operating point.
    fn rest(&self, unknowns: &[usize]) -> Vec<f64> {
        let first = self.prepared.symbols;
        let value = |symbol: &usize| match symbol.checked_sub(first) {
            Some(wave) => {
                let at = Values { time: 0.0, symbols: &[], parameters: &[] };
                self.prepared.graph.evaluate(self.prepared.waves[wave].expression, &at)
            }
            None => self.prepared.rest[*symbol],
        };
        unknowns.iter().map(value).map(|x| if x.is_finite() { x } else { 0.0 }).collect()
    }

    /// Pairs each equation with an unknown, and finds sizes for both.
    fn pair(&self, form: &mut Form, omega: f64, swing: f64) -> Outcome<()> {
        let count = form.unknowns.len();
        let slopes = slopes(form, &form.rest, omega);
        let mut steepest = slopes.clone();
        for swing in [swing, -swing].into_iter().filter(|swing| *swing != 0.0) {
            let mut away = form.rest.clone();
            for (value, symbol) in away.iter_mut().zip(&form.unknowns) {
                *value += if self.is_volt(*symbol) { swing } else { 0.0 };
            }
            for (own, other) in steepest.iter_mut().zip(self::slopes(form, &away, omega)) {
                for (k, (slope, rate)) in other {
                    let own = own.entry(k).or_default();
                    *own = (own.0.abs().max(slope.abs()), own.1.abs().max(rate.abs()));
                }
            }
        }
        self.equalise(form, &steepest);
        let weight = |k: usize, (g, c): (f64, f64)| g.abs().max(c.abs()) * form.sizes[k];
        let waves: BTreeSet<usize> = form.waves.iter().copied().collect();
        let wanted: Vec<Vec<(usize, f64)>> = (slopes.iter())
            .map(|own| {
                let own = own.iter().filter(|(k, _)| !waves.contains(k));
                own.map(|(k, slope)| (*k, weight(*k, *slope))).collect()
            })
            .collect();
        let Pairs { of_rows, open } = Pairs::find(&wanted, count);
        if let Some(row) = of_rows.iter().position(Option::is_none) {
            let text = "an equation determines nothing that the others do not";
            return Err(vec![self.at(&self.drafts[row], refused(text))]);
        }
        if let Some(unknown) = open.into_iter().find(|k| !waves.contains(k)) {
            let text = format!("nothing determines `{}`", form.names[unknown]);
            return Err(vec![refused(text)]);
        }
        for ((row, own), unknown) in form.rows.iter_mut().zip(&slopes).zip(of_rows) {
            row.unknown = unknown.unwrap_or_default();
            let largest = own.iter().map(|(k, own)| own.0.abs().max(own.1.abs()) * form.sizes[*k]);
            let largest = largest.fold(0.0, f64::max);
            let (slope, rate) = own.get(&row.unknown).copied().unwrap_or_default();
            // Where the solver adds something to the diagonal, it has to act like a loss.
            let sign = if slope == 0.0 { rate } else { slope };
            let sign = if sign < 0.0 { -1.0 } else { 1.0 };
            row.weight = if largest > 0.0 && largest.is_finite() { sign / largest } else { sign };
        }
        Ok(())
    }

    fn is_volt(&self, symbol: usize) -> bool {
        if symbol >= self.prepared.symbols {
            return false;
        }
        let info = self.model.symbol_info(self.model.symbol_at(symbol));
        let unit: &Unit = &self.model.model().variables[info.variable.index()].unit;
        info.order == 0 && is_voltage(unit)
    }

    /// Finds a size for each unknown that is no voltage, from what the equations make of
    /// the others. A declared size is a lower limit: in Verilog-A it comes from the
    /// tolerance of a nature, which says little about the currents of a circuit.
    fn equalise(&self, form: &mut Form, slopes: &[Slopes]) {
        let first = self.prepared.symbols;
        let has_volts = form.unknowns.iter().any(|symbol| self.is_volt(*symbol));
        let mut is_open = vec![true; form.unknowns.len()];
        let mut declared = vec![None; form.unknowns.len()];
        for (k, symbol) in form.unknowns.iter().enumerate() {
            if let Some(wave) = symbol.checked_sub(first) {
                // Without a voltage, the sizes of the sources are what there is to begin with.
                let size = self.prepared.waves[wave].size;
                form.sizes[k] = if size > 0.0 { size } else { 1.0 };
                is_open[k] = has_volts || size == 0.0;
            } else if self.is_volt(*symbol) {
                (form.sizes[k], is_open[k]) = (1.0, false);
            } else {
                // One SI unit is what a declaration without a size amounts to.
                let id = self.model.symbol_at(*symbol);
                let (size, source) = self.model.scaling(id);
                let is_declared = source != NominalSource::Unit && size != 1.0;
                let has_own = is_declared && self.model.symbol_info(id).order == 0;
                declared[k] = has_own.then_some(form.sizes[k]);
            }
        }
        spread(slopes, &mut form.sizes, &mut is_open, &declared);
        for (is_open, declared) in is_open.iter_mut().zip(&declared) {
            *is_open &= declared.is_none();
        }
        spread(slopes, &mut form.sizes, &mut is_open, &declared);
    }
}

/// Makes each open unknown as large as what stands beside it in an equation, beginning with
/// those that are not open. Of several equations the one with the most counts.
fn spread(slopes: &[Slopes], sizes: &mut [f64], is_open: &mut [bool], least: &[Option<f64>]) {
    loop {
        let mut found = vec![0.0_f64; sizes.len()];
        for own in slopes {
            let slope = |(g, c): &(f64, f64)| g.abs().max(c.abs());
            let known = own.iter().filter(|(k, _)| !is_open[**k]);
            let beside = known.map(|(k, own)| slope(own) * sizes[*k]).fold(0.0, f64::max);
            for (k, own) in own.iter().filter(|(k, _)| is_open[**k]) {
                let size = beside / slope(own);
                if size > 0.0 && size.is_finite() {
                    found[*k] = found[*k].max(size);
                }
            }
        }
        let mut is_done = true;
        for (k, size) in found.into_iter().enumerate().filter(|(_, size)| *size > 0.0) {
            sizes[k] = size.max(least[k].unwrap_or(0.0)).clamp(1e-30, 1e30);
            (is_open[k], is_done) = (false, false);
        }
        if is_done {
            return;
        }
    }
}

impl Form {
    /// The values of all symbols for given unknowns.
    pub fn expand(&self, unknowns: &[f64]) -> Vec<f64> {
        let value = |own: &Option<Combination>| {
            own.as_ref().map_or(f64::NAN, |own| {
                own.constant
                    + own.terms.iter().map(|(k, factor)| factor * unknowns[*k]).sum::<f64>()
            })
        };
        self.symbols.iter().map(value).collect()
    }

    /// How large a symbol usually is, or zero if it follows from no unknown.
    pub fn size(&self, symbol: usize) -> f64 {
        let terms = self.symbols.get(symbol).and_then(Option::as_ref).map(|own| &own.terms);
        let sizes = terms.into_iter().flatten().map(|(k, factor)| (factor * self.sizes[*k]).abs());
        sizes.fold(0.0, f64::max)
    }

    /// The values of the roots for given unknowns.
    pub fn evaluate(&self, unknowns: &[f64]) -> Vec<f64> {
        let symbols = self.expand(unknowns);
        self.graph
            .evaluate_all(&self.roots, &Values { time: 0.0, symbols: &symbols, parameters: &[] })
    }
}

/// The slopes of an equation for each unknown: of the equation itself, and of its rates.
type Slopes = BTreeMap<usize, (f64, f64)>;

fn slopes(form: &Form, unknowns: &[f64], omega: f64) -> Vec<Slopes> {
    let values = form.evaluate(unknowns);
    let of_row = |row: &Row| {
        let mut own = Slopes::new();
        for (k, factor) in &row.linear {
            own.entry(*k).or_default().0 += factor;
        }
        for (root, meaning) in &row.slopes {
            for (k, factor) in meaning {
                let slope = values[*root] * factor;
                own.entry(*k).or_default().0 += if slope.is_finite() { slope } else { 0.0 };
            }
        }
        for (k, factor) in &row.charges {
            own.entry(*k).or_default().1 += omega * factor;
        }
        own
    };
    form.rows.iter().map(of_row).collect()
}

/// Takes an equation apart.
fn draft(graph: &mut Graph, equation: usize, root: ExprId) -> Draft {
    let mut draft = Draft { equation: Some(equation), ..Draft::default() };
    let mut bent = Vec::new();
    for (term, factor) in terms(graph, root) {
        match *graph.op(term) {
            Op::Constant(bits) => draft.constant += factor * f64::from_bits(bits),
            Op::Variable(symbol) => add(&mut draft.linear, symbol.index(), factor),
            _ if factor == 1.0 => bent.push(term),
            _ => {
                let factor = graph.constant(factor);
                bent.push(graph.binary(BinaryOp::Multiply, factor, term));
            }
        }
    }
    if !bent.is_empty() {
        let sum = graph.sum(&bent);
        draft.uses = symbols_in(graph, sum);
        draft.bent = Some(sum);
    }
    draft
}

/// The arguments of the exponentials in an expression.
fn arguments(graph: &Graph, root: ExprId) -> BTreeSet<ExprId> {
    let all = graph.reachable(&[root]).into_iter();
    all.filter_map(|id| match graph.op(id) {
        Op::Unary(UnaryOp::Exp | UnaryOp::Sinh | UnaryOp::Cosh, argument) => Some(*argument),
        _ => None,
    })
    .collect()
}

/// Whether a unit measures voltages: kg m^2 / (s^3 A).
fn is_voltage(unit: &Unit) -> bool {
    let powers = [
        (Base::Kilogram, 1.0),
        (Base::Metre, 2.0),
        (Base::Second, -3.0),
        (Base::Ampere, -1.0),
        (Base::Kelvin, 0.0),
        (Base::Mole, 0.0),
        (Base::Candela, 0.0),
    ];
    powers.iter().all(|(base, power)| unit.dimension().exponent(*base).to_f64() == *power)
}
