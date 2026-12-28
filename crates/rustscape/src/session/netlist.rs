//! Circuits from SPICE netlists.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

use super::foreign::{Foreign, foreign};
use super::project::Source;
use super::{CompileOptions, CompiledModel, Error, Model, Options, Outcome, Results, Simulation};
use crate::compiler::InputDerivative;
use crate::solver::{OperatingPoint, Simulator, Start};
use crate::spice::{self, Analysis, Circuit, Dialect, Hold};
use crate::{Diagnostic, Initial, Library, Priority};

/// A circuit that was read from a SPICE netlist.
///
/// Every voltage, current and parameter has a name as in other models: the
/// voltage of the node `out` is `out.v`, the current through `r1` inside the
/// subcircuit `x1` is `x1.r1.i`, and its resistance `x1.r1.r`. `docs/spice.md`
/// says what is read.
///
/// ```
/// use rustscape::session::{Computed, Netlist};
///
/// let text = "A filter
/// v1 in 0 dc 0 ac 1
/// r1 in out 1k
/// c1 out 0 1u
/// .ac dec 10 1 1meg
/// .end";
/// let netlist = Netlist::from_text("filter.cir", text, &Default::default())?;
/// let analysis = &netlist.analyses()[0];
/// let Computed::Table(table) = netlist.run(analysis, &netlist.options(analysis))? else {
///     unreachable!("only `.tran` has another kind of result");
/// };
/// let (frequencies, real) = (table.column("frequency")?, table.column("out.v.re")?);
/// for (frequency, real) in frequencies.iter().zip(real) {
///     let ratio = std::f64::consts::TAU * frequency * 1e-3;
///     assert!((real - 1.0 / (1.0 + ratio * ratio)).abs() < 1e-9);
/// }
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Netlist {
    netlist: Arc<spice::Netlist>,
    proof: Foreign,
}

/// Finds a dialect of netlists by its name: `ngspice`, `ltspice` or `pspice`.
///
/// # Errors
///
/// Fails for another name.
pub fn dialect(name: &str) -> Outcome<Dialect> {
    Dialect::from_name(name).ok_or_else(|| {
        let text = format!("there is no dialect `{name}`");
        let error = Diagnostic::error("invalid-setting", text);
        error.help("there are `ngspice`, `ltspice` and `pspice`").into()
    })
}

/// The result of an analysis.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Computed {
    /// Values without a time: one row for `.op`, one for each value for `.dc` and
    /// one for each frequency for `.ac`.
    Table(Table),
    /// The recorded values of `.tran`.
    Run(Results),
}

/// Values with a name.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Column {
    /// The name of a variable, of a quantity that was swept, or `frequency`. For
    /// `.ac`, the real part of a variable has the ending `.re` and the imaginary
    /// part `.im`.
    pub name: String,
    /// The unit of the values.
    pub unit: String,
    /// One value for each row.
    pub values: Vec<f64>,
}

/// The results of an analysis that has no time.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Table {
    /// The columns, beginning with the quantities that were changed.
    pub columns: Vec<Column>,
    /// Problems that did not prevent the analysis.
    pub warnings: Vec<Diagnostic>,
}

impl Table {
    /// The number of rows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.columns.first().map_or(0, |column| column.values.len())
    }

    /// Whether there are no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The values of a column.
    ///
    /// # Errors
    ///
    /// Fails if there is no such column.
    pub fn column(&self, name: &str) -> Outcome<&[f64]> {
        let found = self.columns.iter().find(|column| column.name == name);
        let found = found.ok_or_else(|| {
            let text = format!("there is no column `{name}`");
            Diagnostic::error("unknown-name", text)
        })?;
        Ok(&found.values)
    }

    /// Writes the table with comma-separated values, in the form that
    /// [`Results::write`] has too: the first line has the names and units, and
    /// numbers have all their digits.
    ///
    /// # Errors
    ///
    /// Fails if writing fails.
    pub fn write_csv(&self, writer: impl Write) -> Outcome<()> {
        let write = || -> std::io::Result<()> {
            let mut writer = BufWriter::new(writer);
            for (k, column) in self.columns.iter().enumerate() {
                let comma = if k == 0 { "" } else { "," };
                write!(writer, "{comma}{} [{}]", column.name, column.unit)?;
            }
            writeln!(writer)?;
            for row in 0..self.len() {
                for (k, column) in self.columns.iter().enumerate() {
                    let comma = if k == 0 { "" } else { "," };
                    write!(writer, "{comma}{:?}", column.values[row])?;
                }
                writeln!(writer)?;
            }
            writer.flush()
        };
        write().map_err(|problem| {
            let text = format!("cannot write the results: {problem}");
            Diagnostic::error("unwritable", text).into()
        })
    }

    /// Writes the table to a file, which must end in `.csv`.
    ///
    /// # Errors
    ///
    /// Fails for another ending or if the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Outcome<()> {
        let path = path.as_ref();
        if super::Format::of(path)? != super::Format::Csv {
            let text = "a table without time can be written only as CSV";
            return Err(Diagnostic::error("not-supported", text).into());
        }
        let file = File::create(path).map_err(|problem| {
            let text = format!("cannot write `{}`: {problem}", path.display());
            Diagnostic::error("unwritable", text)
        })?;
        self.write_csv(file)
    }
}

/// A circuit that is ready to be computed.
struct Prepared {
    circuit: Circuit,
    model: CompiledModel,
}

impl Netlist {
    /// Reads a file. It can include files of its directory and of those that the
    /// options name.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn open(path: impl AsRef<Path>, options: &spice::Options) -> Outcome<Self> {
        let proof = foreign()?;
        let netlist = spice::Netlist::open(path, options)?;
        Ok(Self { netlist: Arc::new(netlist), proof })
    }

    /// Reads a text. `name` stands for its file in messages.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn from_text(name: &str, text: &str, options: &spice::Options) -> Outcome<Self> {
        let proof = foreign()?;
        let netlist = spice::Netlist::parse(name, text, options)?;
        Ok(Self { netlist: Arc::new(netlist), proof })
    }

    /// Whether a file has an ending that netlists usually have.
    #[must_use]
    pub fn is_netlist(path: impl AsRef<Path>) -> bool {
        let endings = ["cir", "ckt", "net", "sp", "spi", "spice", "cki"];
        let ending = path.as_ref().extension();
        ending.is_some_and(|own| endings.iter().any(|other| own.eq_ignore_ascii_case(other)))
    }

    /// The netlist for functions of the front end.
    #[must_use]
    pub fn inner(&self) -> &spice::Netlist {
        &self.netlist
    }

    /// The title.
    #[must_use]
    pub fn title(&self) -> &str {
        self.netlist.title()
    }

    /// What was ignored or is probably wrong.
    #[must_use]
    pub fn warnings(&self) -> Vec<Diagnostic> {
        self.netlist.warnings().to_vec()
    }

    /// What the netlist asks to compute, in its order.
    #[must_use]
    pub fn analyses(&self) -> &[Analysis] {
        self.netlist.analyses()
    }

    /// The options that the netlist asks for with an analysis. They can be
    /// changed before [`run`](Self::run); `stop` always comes from the analysis.
    ///
    /// Everything is recorded except the inputs for the small signals of `.ac`
    /// and the voltage of node 0.
    #[must_use]
    pub fn options(&self, analysis: &Analysis) -> Options {
        let mut options = Options::default();
        options.without = vec!["**.ac".to_owned(), "**.gnd.v".to_owned()];
        options.rtol = self.netlist.settings().relative_tolerance.unwrap_or(options.rtol);
        if let Analysis::Transient { step, stop, start, max_step, .. } = analysis {
            options.stop = *stop;
            options.max_step = Some(max_step.unwrap_or_else(|| step.min((stop - start) / 50.0)));
        }
        options
    }

    /// Fills in the options of an analysis: what still has its default gets what
    /// the netlist asks for. Bindings, whose programs name single options, use
    /// this.
    #[must_use]
    pub fn completed(&self, analysis: &Analysis, given: Options) -> Options {
        let (own, usual) = (self.options(analysis), Options::default());
        let without = if given.without.is_empty() { own.without } else { given.without };
        // The defaults are compared, not calculated with.
        let rtol = if given.rtol.to_bits() == usual.rtol.to_bits() { own.rtol } else { given.rtol };
        let max_step = given.max_step.or(own.max_step);
        Options { stop: own.stop, rtol, max_step, without, ..given }
    }

    /// The circuit as a model, for other uses than the analyses of the netlist.
    /// `analysis` decides which values of the sources count: their waveforms
    /// for [`Analysis::Transient`], otherwise their constant values.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes that were found.
    pub fn model(&self, analysis: &Analysis) -> Outcome<Model> {
        self.build(analysis, Hold::default()).map(|(model, _)| model)
    }

    fn explain(&self, errors: Vec<Diagnostic>) -> Error {
        errors.into_iter().map(|own| self.netlist.explain(own)).collect::<Vec<_>>().into()
    }

    fn build(&self, analysis: &Analysis, held: Hold) -> Outcome<(Model, Circuit)> {
        let mut library = Library::new();
        let electrical = spice::electrical(&mut library);
        let circuit = self.netlist.held_circuit(&mut library, electrical, analysis, held)?;
        let mut model = library.flatten(circuit.component).map_err(|e| self.explain(e))?;
        model.warnings.extend(circuit.warnings.iter().cloned());
        let mut want = |name: &str, value: f64, priority: Priority| {
            let value = model.graph.constant(value);
            if let Some(own) = model.variables.iter_mut().find(|own| own.name == name) {
                own.initial = Some(Initial { value, priority });
            }
        };
        for (name, value) in &circuit.guesses {
            // With no priority, a guess would be lost if the compiler replaces
            // the variable by another one. An operating point ignores it anyway.
            want(name, *value, Priority::Low);
        }
        if matches!(analysis, Analysis::Transient { given: true, .. }) {
            for (name, value, firm) in &circuit.starts {
                want(name, *value, if *firm { Priority::High } else { Priority::Low });
            }
        }
        let source = Source::from((Arc::clone(&self.netlist), self.proof));
        Ok((Model::from_parts(model, Arc::new(source)), circuit))
    }

    fn prepare(&self, analysis: &Analysis, held: Hold) -> Outcome<Prepared> {
        let (model, circuit) = self.build(analysis, held)?;
        let mut adjustable = circuit.swept.clone();
        if matches!(analysis, Analysis::Sweep(_)) {
            adjustable.extend(circuit.switches.iter().map(|own| format!("{own}.closed")));
        }
        adjustable.dedup();
        // Of a sinusoidal signal, the rate of change is known too.
        let signals = circuit.signals.iter();
        let input_derivatives =
            signals.map(|(name, ..)| (name.clone(), InputDerivative::Supplied)).collect();
        let model = model.compile(&CompileOptions {
            adjustable,
            input_derivatives,
            ..CompileOptions::default()
        })?;
        Ok(Prepared { circuit, model })
    }

    /// Computes an analysis, one of the netlist or another.
    ///
    /// Of the options, `.op`, `.dc` and `.ac` use only the tolerances and the
    /// selections. In these, `v(out)` and `i(r1)` can also stand for `out.v` and
    /// `r1.i`.
    ///
    /// # Errors
    ///
    /// Fails if the circuit has mistakes or the analysis finds no result.
    pub fn run(&self, analysis: &Analysis, options: &Options) -> Outcome<Computed> {
        if matches!(analysis, Analysis::Transient { .. }) {
            let mut run = self.simulate(analysis, options)?;
            run.run()?;
            return Ok(Computed::Run(run.results()));
        }
        let prepared = self.prepare(analysis, Hold::default())?;
        let options = with_names(options, &prepared.circuit);
        let near = self.guess(analysis, false, &options);
        let near = near.as_ref();
        match analysis {
            Analysis::Sweep(sweeps) => {
                sweep(&prepared, sweeps, near, &options).map(Computed::Table)
            }
            Analysis::Frequency { .. } => {
                let frequencies = analysis.frequencies();
                respond(&prepared, &frequencies, near, &options).map(Computed::Table)
            }
            _ => {
                let run = at_rest(&prepared, near, &options)?;
                let results = run.results();
                let mut table = Table { warnings: run.warnings(), ..Table::default() };
                for (k, own) in results.columns().into_iter().enumerate() {
                    let values = results.column_at(k)?.to_vec();
                    table.columns.push(Column { name: own.name, unit: own.si_unit, values });
                }
                Ok(Computed::Table(table))
            }
        }
    }

    /// Prepares a run for `.tran`, which [`Simulation::run`] completes. It stands
    /// where its results begin.
    ///
    /// # Errors
    ///
    /// Fails if the analysis is another one, the circuit has mistakes, or no
    /// start is found.
    pub fn simulate(&self, analysis: &Analysis, options: &Options) -> Outcome<Simulation> {
        let Analysis::Transient { stop, start, given, .. } = analysis else {
            let text = format!("`.{}` is not a run over time", analysis.name());
            return Err(Diagnostic::error("invalid-request", text).into());
        };
        let prepared = self.prepare(analysis, Hold::default())?;
        let mut options = with_names(options, &prepared.circuit);
        options.stop = *stop;
        let mut run = prepared.model.simulate(&options)?;
        if *given {
            run.start()?;
        } else {
            let from = if self.netlist.has_conditions() || self.netlist.has_guesses() {
                Start::From(self.beginning(analysis, &options)?)
            } else {
                Start::Steady
            };
            run.start_from(&from)?;
        }
        if *start > 0.0 {
            run.advance_to(*start)?;
            // Results begin again in another run.
            let point = run.snapshot();
            run = prepared.model.simulate(&options)?;
            run.restore(&point)?;
        }
        Ok(run)
    }

    /// Where a run begins that finds its operating point first.
    fn beginning(&self, analysis: &Analysis, options: &Options) -> Outcome<OperatingPoint> {
        let near = self.guess(analysis, true, options);
        let hold = Hold { conditions: true, guesses: false };
        self.held_point(analysis, hold, near.as_ref(), options)
    }

    /// The operating point while sources hold the voltages of `.nodeset`, and
    /// perhaps those of `.ic`. The search without them begins there, so that a
    /// circuit with several states stays in the one that was meant. `None` if
    /// there is no `.nodeset`, or no such point.
    fn guess(
        &self,
        analysis: &Analysis,
        conditions: bool,
        options: &Options,
    ) -> Option<OperatingPoint> {
        if !self.netlist.has_guesses() {
            return None;
        }
        let hold = Hold { conditions, guesses: true };
        // It is only a help, and a circuit with mistakes shows them anyway.
        self.held_point(analysis, hold, None, options).ok()
    }

    fn held_point(
        &self,
        analysis: &Analysis,
        hold: Hold,
        near: Option<&OperatingPoint>,
        options: &Options,
    ) -> Outcome<OperatingPoint> {
        let prepared = self.prepare(analysis, hold)?;
        let mut options = options.clone();
        (options.record, options.without) = (vec!["**".to_owned()], Vec::new());
        let mut point = at_rest(&prepared, near, &options)?.inner().operating_point();
        // The sources that held the voltages are gone now.
        point.retain(|name, _| !name.starts_with("hold_"));
        Ok(point)
    }
}

/// Options whose patterns have the names of the model.
fn with_names(options: &Options, circuit: &Circuit) -> Options {
    let mut options = options.clone();
    for name in options.record.iter_mut().chain(&mut options.without) {
        *name = native(name, circuit);
    }
    options
}

/// The name of a variable that is written as in SPICE.
fn native(name: &str, circuit: &Circuit) -> String {
    let lower = name.to_ascii_lowercase();
    let inner = |what: &str| lower.strip_prefix(what)?.strip_suffix(')').map(str::trim);
    if let Some(variable) = inner("v(").and_then(|node| circuit.nodes.get(node)) {
        return variable.clone();
    }
    if let Some(element) = inner("i(").and_then(|own| circuit.elements.get(own)) {
        return format!("{element}.i");
    }
    name.to_owned()
}

/// The circuit at its operating point, which is searched near a known one.
fn at_rest(
    prepared: &Prepared,
    near: Option<&OperatingPoint>,
    options: &Options,
) -> Outcome<Simulation> {
    let mut run = prepared.model.simulate(options)?;
    match near {
        Some(point) => run.rest_near(point)?,
        None => run.start_from(&Start::Steady)?,
    }
    Ok(run)
}

/// The variables that the options choose, with their units.
fn chosen(prepared: &Prepared, options: &Options) -> Outcome<Vec<Column>> {
    let results = prepared.model.simulate(options)?.results();
    let made = |own: super::Channel| Column { name: own.name, unit: own.si_unit, values: vec![] };
    Ok(results.columns().into_iter().map(made).collect())
}

/// How many numbers a table may have.
const NUMBERS: usize = 50_000_000;

/// Refuses a table that would need too much memory. Each row has `width`
/// numbers.
fn check_size(rows: usize, width: usize) -> Outcome<()> {
    if rows.saturating_mul(width) <= NUMBERS {
        return Ok(());
    }
    let text = format!("a table with {rows} rows of {width} numbers is too large");
    let error = Diagnostic::error("too-large", text);
    Err(error.help("record fewer variables or use fewer points").into())
}

/// Operating points for all values. A switch with hysteresis begins each one in
/// the state that it had in the one before. The first is searched near a known
/// one.
fn sweep(
    prepared: &Prepared,
    sweeps: &[spice::Sweep],
    mut near: Option<&OperatingPoint>,
    options: &Options,
) -> Outcome<Table> {
    let Prepared { circuit, model } = prepared;
    let mut found = chosen(prepared, options)?;
    let failed = |errors: Vec<Diagnostic>| model.source().explain(errors);
    let mut run = Simulator::new(Arc::clone(model.inner()), options.settings()).map_err(failed)?;
    let unit = |name: &str| match name.chars().next() {
        _ if !circuit.elements.contains_key(name) => "1",
        Some('v') => "V",
        Some('i') => "A",
        _ => "Ohm",
    };
    let heads = sweeps.iter().map(|own| {
        let (name, unit) = (own.quantity.clone(), unit(&own.quantity).to_owned());
        Column { name, unit, values: Vec::new() }
    });
    let mut heads: Vec<Column> = heads.collect();
    let inner = sweeps.first().map_or_default(spice::Sweep::values);
    let outer = sweeps.get(1).map_or_else(|| vec![0.0], spice::Sweep::values);
    check_size(inner.len().saturating_mul(outer.len()), heads.len() + found.len())?;
    let mut warnings: Vec<Diagnostic> = Vec::new();
    for second in &outer {
        for first in &inner {
            let place = |error: Error| {
                let names = sweeps.iter().zip([first, second]);
                let at: Vec<String> =
                    names.map(|(own, value)| format!("{} = {value}", own.quantity)).collect();
                let text = format!("this is the operating point at {}", at.join(", "));
                let mut messages = error.messages().to_vec();
                messages.push(Diagnostic::note("sweep-value", text));
                Error::from(messages)
            };
            for ((name, value), head) in circuit.swept.iter().zip([first, second]).zip(&mut heads) {
                run.set_parameter(name, *value).map_err(|error| failed(vec![error]))?;
                head.values.push(*value);
            }
            // As in SPICE, one point leads to the next.
            let result = match near.take() {
                Some(point) => run.rest_near(point),
                None => run.rest_again(),
            };
            result.map_err(|errors| place(failed(errors)))?;
            for column in &mut found {
                column.values.push(run.value(&column.name).unwrap_or(f64::NAN));
            }
            for own in &circuit.switches {
                let closed = run.value(&format!("{own}.state")).unwrap_or(0.0);
                let name = format!("{own}.closed");
                run.set_parameter(&name, closed).map_err(|error| failed(vec![error]))?;
            }
            for own in run.warnings() {
                if !warnings.contains(own) {
                    warnings.push(own.clone());
                }
            }
        }
    }
    heads.append(&mut found);
    let warnings = warnings.into_iter().map(|own| model.source().with_line(own)).collect();
    Ok(Table { columns: heads, warnings })
}

/// The response of all variables to the signals of all sources together.
fn respond(
    prepared: &Prepared,
    frequencies: &[f64],
    near: Option<&OperatingPoint>,
    options: &Options,
) -> Outcome<Table> {
    let signals = &prepared.circuit.signals;
    if signals.is_empty() {
        let text = "no source has a signal for `.ac`";
        let error = Diagnostic::error("missing-value", text);
        return Err(error.help("write one as in `v1 in 0 dc 0 ac 1`").into());
    }
    let found = chosen(prepared, options)?;
    // While it is computed, the response to each source is kept separately.
    check_size(frequencies.len(), 1 + 2 * found.len() * (1 + signals.len()))?;
    let run = at_rest(prepared, near, options)?;
    let inputs: Vec<&str> = signals.iter().map(|(name, ..)| name.as_str()).collect();
    let outputs: Vec<&str> = found.iter().map(|own| own.name.as_str()).collect();
    let linear = run.linearise(&inputs, &outputs)?;
    let response = linear.inner().frequency_response(frequencies);
    let response = response.map_err(|errors| run.explain(errors))?;
    let values = frequencies.to_vec();
    let mut columns = vec![Column { name: "frequency".to_owned(), unit: "Hz".to_owned(), values }];
    for (output, own) in found.iter().enumerate() {
        let (mut real, mut imaginary) =
            (vec![0.0; frequencies.len()], vec![0.0; frequencies.len()]);
        for (input, (_, size, phase)) in signals.iter().enumerate() {
            let (sine, cosine) = phase.to_radians().sin_cos();
            for (k, value) in response.values(output, input).into_iter().enumerate() {
                real[k] += size * (value.re * cosine - value.im * sine);
                imaginary[k] += size * (value.re * sine + value.im * cosine);
            }
        }
        for (ending, values) in [("re", real), ("im", imaginary)] {
            let (name, unit) = (format!("{}.{ending}", own.name), own.unit.clone());
            columns.push(Column { name, unit, values });
        }
    }
    let warnings = run.warnings().into_iter().chain(linear.warnings().iter().cloned()).collect();
    Ok(Table { columns, warnings })
}
