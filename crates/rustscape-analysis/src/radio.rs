//! Waves between the ports of a circuit, and the noise that they carry.
//!
//! The equations of the linear model stay as they are. Only the ports change: at
//! each, the equation of its source becomes the definition of the wave that comes
//! in. One solution for each frequency then gives all S-parameters, for any
//! number of ports and any reference impedances, also where an impedance or an
//! admittance does not exist.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::fmt;

use rustscape_compile::CompiledModel;
use rustscape_ir::{Diagnostic, Environment, Graph, HostId, NoiseKind, Op, Origin};
use rustscape_solve::{Complex, Simulator};

use crate::eigen;
use crate::gradient::Atom;
use crate::linear::{Linear, linear_model, symbol_channel};
use crate::matrix::Matrix;
use crate::noise::{density, strengths};
use crate::sparse::Factored;
use crate::{Outcome, error};

const ZERO: Complex = Complex::new(0.0, 0.0);

/// The constant of Boltzmann in J/K, which is exact.
const BOLTZMANN: f64 = 1.380_649e-23;

/// The most ports of a circuit.
const MOST_PORTS: u16 = 1000;

/// Parts of the library whose losses are resistances with one temperature.
const PASSIVE: [&str; 9] = [
    "foundation/electrical/couplers/wave_line.scape",
    "foundation/electrical/elements/capacitor.scape",
    "foundation/electrical/elements/inductor.scape",
    "foundation/electrical/elements/mutual_inductor.scape",
    "foundation/electrical/elements/potentiometer.scape",
    "foundation/electrical/elements/resistor.scape",
    "foundation/electrical/elements/variable_capacitor.scape",
    "foundation/electrical/elements/variable_inductor.scape",
    "foundation/electrical/elements/variable_resistor.scape",
];

/// The eigenvalues of a square matrix, or nothing if they cannot be found.
#[must_use]
pub fn eigenvalues(own: &Matrix) -> Option<Vec<Complex>> {
    let square = own.rows() == own.columns();
    let rows = (0..own.rows()).map(|row| own.row(row).to_vec()).collect();
    if square { eigen::solve(rows) } else { None }
}

/// A port of a circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioPort {
    /// The component.
    pub name: String,
    /// Its number, from one.
    pub number: usize,
    /// The reference impedance in ohms.
    pub reference: Complex,
}

/// The S-parameters of a network at one frequency and the noise waves that leave
/// it, as the mean of `c(i) conj(c(j))` in W/Hz. Both are stored row by row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RadioWaves {
    /// The S-parameters.
    pub s: Vec<Complex>,
    /// The noise waves, or nothing if there are none.
    pub noise: Vec<Complex>,
}

/// What a network does at a frequency in Hz.
pub type RadioFunction<'a> = Box<dyn Fn(f64) -> Result<RadioWaves, Diagnostic> + 'a>;

/// A component whose equations give way to S-parameters.
pub struct RadioPart<'a> {
    /// The component. It has a voltage `v1` and a current `i1` into port 1, and so
    /// on, or just `v` and `i` if there is one port.
    pub component: String,
    /// The reference impedance of each port in ohms.
    pub references: Vec<Complex>,
    /// What it does at each frequency.
    pub waves: RadioFunction<'a>,
}

impl fmt::Debug for RadioPart<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut own = f.debug_struct("RadioPart");
        own.field("component", &self.component).field("references", &self.references);
        own.finish_non_exhaustive()
    }
}

/// Which noise a circuit has beyond the sources of its models.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioNoise {
    /// The temperature in K of resistors and other passive parts of the library.
    pub temperature: f64,
    /// Parts with a temperature in K of their own. This also makes other passive
    /// parts warm, which the library does not know.
    pub parts: BTreeMap<String, f64>,
}

/// The waves between the ports of a circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioResponse {
    /// The ports by their numbers.
    pub ports: Vec<RadioPort>,
    /// The frequencies in Hz.
    pub frequencies: Vec<f64>,
    /// The S-parameters at each frequency, row by row.
    pub s: Vec<Vec<Complex>>,
    /// The noise waves that leave the ports at each frequency while none come in,
    /// like [`RadioWaves::noise`]. It is empty if noise was not asked for.
    pub noise: Vec<Vec<Complex>>,
    /// What to know about the result.
    pub warnings: Vec<Diagnostic>,
}

/// Parameters by name, with the values of the run.
struct Known<'a>(&'a Simulator);

impl Environment<f64> for Known<'_> {
    fn atom(&self, graph: &Graph, atom: &Op, _: u32) -> f64 {
        let Op::Parameter(id) = atom else { return f64::NAN };
        let own = &self.0.model().model().parameters[id.index()];
        let adjusted = self.0.parameter(&own.name);
        adjusted.or_else(|| Some(graph.evaluate(own.value?, self))).unwrap_or(f64::NAN)
    }

    fn call(&self, _: HostId, _: &[f64]) -> f64 {
        f64::NAN
    }
}

fn parameter(run: &Simulator, component: &str, name: &str) -> Option<f64> {
    let model = run.model().model();
    let name = if component.is_empty() { name.to_owned() } else { format!("{component}.{name}") };
    let own = &model.parameters[model.parameter(&name)?.index()];
    run.parameter(&name).or_else(|| Some(model.graph.evaluate(own.value?, &Known(run))))
}

/// The component that a variable belongs to, and its own name.
fn split(name: &str) -> (&str, &str) {
    let mut own = name;
    while let Some(inner) = own.strip_prefix("der(").and_then(|own| own.strip_suffix(')')) {
        own = inner;
    }
    let own = own.split('[').next().unwrap_or(own);
    own.rsplit_once('.').unwrap_or(("", own))
}

/// One number of the system at some frequency.
type Entry = (usize, usize, Complex);

/// The linear model with what belongs to which part.
struct Circuit<'a> {
    run: &'a Simulator,
    linear: Linear,
    /// The rows and columns of each component and each connection point.
    rows: BTreeMap<String, Vec<usize>>,
    columns: BTreeMap<String, Vec<usize>>,
    /// The column of the voltage of a connection point, and the row with the sum of
    /// all currents out of it.
    points: BTreeMap<usize, usize>,
    /// The variable that each fixed place of the system belongs to.
    fixed: Vec<(usize, usize)>,
}

impl<'a> Circuit<'a> {
    fn new(run: &'a Simulator, noise: bool) -> Outcome<Self> {
        let model = run.model();
        let symbols: Vec<usize> = if noise {
            model.runtime().noises.iter().map(|plan| plan.symbol.index()).collect()
        } else {
            Vec::new()
        };
        let drives: Vec<Atom> = symbols.iter().copied().map(Atom::Symbol).collect();
        let channels = symbols.iter().map(|own| symbol_channel(model, *own)).collect();
        let linear = linear_model(run, &drives, channels, &[])?.0;
        let mut columns: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (column, own) in linear.variables.iter().enumerate() {
            columns.entry(split(&own.name).0.to_owned()).or_default().push(column);
        }
        let mut rows: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut points = BTreeMap::new();
        let mode = crate::point::moment(run)?.mode();
        let sources = model.sources(mode);
        let place = |name: &str| linear.variables.iter().position(|own| own.name == name);
        let mut leading: BTreeMap<usize, usize> = BTreeMap::new();
        for (row, column, _) in &linear.a.entries {
            leading.entry(*row).or_insert(*column);
        }
        for row in 0..linear.a.rows {
            let source = row.checked_sub(linear.first).and_then(|own| *sources.get(own)?);
            // Other rows define a derivative, a delay or the like.
            let Some(source) = source else {
                let own = leading.get(&row).map(|own| split(&linear.variables[*own].name).0);
                rows.entry(own.unwrap_or_default().to_owned()).or_default().push(row);
                continue;
            };
            let own = &model.model().equations[source];
            if let Origin::Generated { reason, .. } = &own.origin
                && reason == "conservation of i"
            {
                if let Some(column) = place(&format!("{}.v", own.owner)) {
                    points.insert(column, row);
                }
                continue;
            }
            rows.entry(own.owner.clone()).or_default().push(row);
        }
        let mut own = Self { run, linear, rows, columns, points, fixed: Vec::new() };
        own.fixed = own.entries(ZERO).iter().map(|entry| (entry.0, entry.1)).collect();
        Ok(own)
    }

    fn model(&self) -> &CompiledModel {
        self.run.model()
    }

    /// All numbers of the system at `s`, always in the same order.
    fn entries(&self, s: Complex) -> Vec<Entry> {
        let linear = &self.linear;
        let mut own: Vec<Entry> = Vec::new();
        own.extend(linear.e.entries.iter().map(|(row, column, value)| (*row, *column, s * *value)));
        own.extend(linear.a.entries.iter().map(|(r, c, value)| (*r, *c, Complex::from(-value))));
        for delay in &linear.delays {
            let lag = -turned(s, delay.seconds);
            own.extend(delay.variables.iter().map(|(c, value)| (delay.row, *c, lag * *value)));
            own.extend(delay.rates.iter().map(|(c, value)| (delay.row, *c, lag * s * *value)));
        }
        own
    }

    fn column(&self, component: &str, name: &str) -> Option<usize> {
        let own = self.columns.get(component)?;
        own.iter().copied().find(|column| {
            let own = &self.linear.variables[*column].name;
            !own.starts_with("der(") && !own.contains('[') && split(own).1 == name
        })
    }

    fn rows_of(&self, component: &str) -> &[usize] {
        self.rows.get(component).map_or(&[], |own| own)
    }

    fn columns_of(&self, component: &str) -> &[usize] {
        self.columns.get(component).map_or(&[], |own| own)
    }

    fn has(&self, row: usize, column: usize) -> bool {
        self.fixed.contains(&(row, column))
    }

    fn ports(&self) -> Outcome<Vec<(RadioPort, Place)>> {
        let mut found = Vec::new();
        for component in self.columns.keys() {
            let Some(number) = parameter(self.run, component, "port_number") else { continue };
            let own = self.column(component, "v").zip(self.column(component, "i"));
            let Some((v, i)) = own else { continue };
            let row = self.rows_of(component).iter().find(|row| self.has(**row, i));
            let Some(row) = row else { continue };
            let value = |name: &str| parameter(self.run, component, name).unwrap_or(0.0);
            let reference = Complex::new(value("R"), value("X"));
            if !(reference.re > 0.0 && reference.is_finite()) {
                let text = format!("port `{component}` has the reference {reference} ohms");
                return Err(vec![
                    Diagnostic::error("invalid-port", text)
                        .help("its real part must be above zero"),
                ]);
            }
            let Some(number) = (1..=MOST_PORTS).find(|own| f64::from(*own) == number) else {
                let text = format!("port `{component}` has the number {number}");
                return Err(vec![
                    Diagnostic::error("invalid-port", text).help("the numbers are 1, 2 and so on"),
                ]);
            };
            let port = RadioPort { name: component.clone(), number: number.into(), reference };
            found.push((port, Place { row: *row, v, i }));
        }
        found.sort_by_key(|(own, _)| own.number);
        if found.is_empty() {
            return Err(vec![
                Diagnostic::error("invalid-port", "the model has no ports")
                    .help("add a component `rf.port` for each, with the numbers 1, 2 and so on"),
            ]);
        }
        for (k, (own, _)) in found.iter().enumerate() {
            if own.number != k + 1 {
                let text = format!("port `{}` has the number {}", own.name, own.number);
                let help = format!("the {} ports need the numbers 1, 2 and so on", found.len());
                return Err(vec![Diagnostic::error("invalid-port", text).help(help)]);
            }
        }
        Ok(found)
    }

    /// The rows and columns of a component that gives way to S-parameters.
    fn replaced(&self, component: &str, ports: usize) -> Outcome<Replaced> {
        let find = |k: usize| {
            let own = |name: &str| self.column(component, &format!("{name}{k}"));
            let alone = |name: &str| (ports == 1).then(|| self.column(component, name)).flatten();
            Some((own("v").or_else(|| alone("v"))?, own("i").or_else(|| alone("i"))?))
        };
        let places: Option<Vec<(usize, usize)>> = (1..=ports).map(find).collect();
        let Some(places) = places else {
            let text = format!("`{component}` is not a component with {ports} ports");
            return Err(vec![Diagnostic::error("unfit-part", text).help(
                "it needs a voltage `v1` and a current `i1` into port 1, and so on, as the \
                 components `rf.one_port`, `rf.two_port` and others have",
            )]);
        };
        // The equations of the voltages say how it is connected.
        let rows = self.rows_of(component);
        let known = |column: usize| self.columns_of(component).contains(&column);
        let connects = |row: usize| self.fixed.iter().any(|own| own.0 == row && !known(own.1));
        let given: Vec<usize> = rows.iter().copied().filter(|row| !connects(*row)).collect();
        let is_wave = |column: usize| places.iter().any(|own| own.0 == column || own.1 == column);
        let others = self.columns_of(component).iter().copied().filter(|own| !is_wave(*own));
        let others: Vec<usize> = others.collect();
        if rows.len() - given.len() != ports || given.len() != ports + others.len() {
            let text = format!("the equations of `{component}` cannot give way to S-parameters");
            let help = "use `rf.one_port`, `rf.two_port` and others, and leave their inputs alone";
            return Err(vec![Diagnostic::error("unfit-part", text).help(help)]);
        }
        Ok(Replaced { rows: given, places, others })
    }

    /// The admittances of a part between the points that it is connected with, as
    /// the currents into it that voltages cause.
    fn admittances(&self, component: &str, entries: &[Entry]) -> Option<Nodal> {
        self.admittances_behind(component, entries, 0.0)
    }

    /// The power that a part takes up for voltages behind a resistance at each of its
    /// points, as `Y` whose `Y + Y*` stands for it. This also exists for most parts
    /// without admittances, such as sources of a voltage and transformers.
    fn power(&self, component: &str, entries: &[Entry]) -> Option<Nodal> {
        const BEHIND: f64 = 50.0;
        let mut own = self.admittances_behind(component, entries, BEHIND)?;
        let count = own.rows.len();
        // Without what the resistances take up: Y + Y* - 2 R Y* Y, and half of it.
        let one = |i: usize, j: usize| {
            let both = (0..count).fold(ZERO, |sum, k| sum + own.y[k][i].conj() * own.y[k][j]);
            (own.y[i][j] + own.y[j][i].conj()) * 0.5 - both * BEHIND
        };
        let y = (0..count).map(|i| (0..count).map(|j| one(i, j)).collect()).collect();
        own.y = y;
        Some(own)
    }

    /// The admittances of a part with a resistance in ohms before each of its points.
    fn admittances_behind(
        &self,
        component: &str,
        entries: &[Entry],
        resistance: f64,
    ) -> Option<Nodal> {
        let (rows, own) = (self.rows_of(component), self.columns_of(component));
        let mut nodes: Vec<usize> = Vec::new();
        let mut currents: Vec<(usize, usize, Complex)> = Vec::new();
        let at = |list: &[usize], own: usize| list.iter().position(|other| *other == own);
        for (row, column, value) in entries {
            if let Some(k) = at(own, *column) {
                if let Some((node, _)) = self.points.iter().find(|own| own.1 == row) {
                    currents.push((*node, k, *value));
                    nodes.push(*node);
                }
            } else if self.points.contains_key(column) && rows.contains(row) {
                nodes.push(*column);
            }
        }
        nodes.sort_unstable();
        nodes.dedup();
        // Own variables that others supply stay as they are.
        let extra = own.len().checked_sub(rows.len())?;
        let mut supplied: Vec<usize> = own
            .iter()
            .copied()
            .filter(|column| {
                let outside = |entry: &&Entry| {
                    entry.1 == *column
                        && !rows.contains(&entry.0)
                        && !self.points.values().any(|row| *row == entry.0)
                };
                let is_current = currents.iter().any(|own_k| own[own_k.1] == *column);
                !is_current && entries.iter().any(|entry| outside(&entry))
            })
            .collect();
        let is_rate = |column: usize| self.linear.variables[column].name.starts_with("der(");
        supplied.sort_by_key(|own| is_rate(*own));
        let choose = |held: &[usize]| {
            let free: Vec<usize> = own.iter().copied().filter(|k| !held.contains(k)).collect();
            let mut table = vec![vec![ZERO; free.len() + nodes.len()]; rows.len()];
            for (row, column, value) in entries {
                let Some(row) = at(rows, *row) else { continue };
                if let Some(k) = at(&free, *column) {
                    table[row][k] += *value;
                } else if let Some(k) = at(&nodes, *column) {
                    table[row][free.len() + k] -= *value;
                    // The current lowers the voltage behind the resistance.
                    let through = currents.iter().filter(|own| own.0 == *column);
                    for (_, k, factor) in through.filter(|_| resistance > 0.0) {
                        let Some(k) = at(&free, own[*k]) else { continue };
                        table[row][k] -= *value * *factor * resistance;
                    }
                }
            }
            let answers = eliminate(table, free.len())?;
            let mut own_y = vec![vec![ZERO; nodes.len()]; nodes.len()];
            for (node, k, value) in &currents {
                let Some(k) = at(&free, own[*k]) else { continue };
                let row = at(&nodes, *node)?;
                for (sum, answer) in own_y[row].iter_mut().zip(&answers[k]) {
                    *sum += *value * *answer;
                }
            }
            Some(own_y)
        };
        let y = match extra {
            0 => choose(&[])?,
            _ if extra <= supplied.len() => supplied.windows(extra).find_map(&choose)?,
            _ => return None,
        };
        let rows = nodes.iter().map(|node| self.points[node]).collect();
        let size = y.iter().flatten().map(|own| length(*own)).fold(0.0, f64::max);
        Some(Nodal { rows, y, size })
    }

    fn solver<'b>(
        &'b self,
        ports: &'b [(RadioPort, Place)],
        networks: &'b [(&'b RadioPart<'b>, Replaced)],
    ) -> Outcome<Solver<'b>> {
        let mut dropped: BTreeSet<usize> = ports.iter().map(|own| own.1.row).collect();
        dropped.extend(networks.iter().flat_map(|own| own.1.rows.iter().copied()));
        let mut own = Solver { circuit: self, ports, networks, dropped, factored: None };
        let waves: Vec<RadioWaves> = networks
            .iter()
            .map(|(own, _)| RadioWaves {
                s: vec![Complex::from(1.0); own.references.len().pow(2)],
                noise: Vec::new(),
            })
            .collect();
        let places = own.places(&self.entries(ZERO), &waves);
        let factored = Factored::new(self.linear.a.rows, places.iter().map(|e| (e.0, e.1)));
        own.factored = Some(factored.map_err(|own| {
            let name = &self.linear.variables[own.column].name;
            vec![error(format!("no linear equation determines `{name}`"))]
        })?);
        Ok(own)
    }
}

/// `exp(-s seconds)` with the same bits everywhere.
fn turned(s: Complex, seconds: f64) -> Complex {
    let (size, angle) = (libm::exp(-s.re * seconds), -s.im * seconds);
    Complex::new(size * libm::cos(angle), size * libm::sin(angle))
}

/// Where the equation and the variables of a port are.
struct Place {
    row: usize,
    v: usize,
    i: usize,
}

struct Replaced {
    rows: Vec<usize>,
    /// Voltage and current of each port.
    places: Vec<(usize, usize)>,
    others: Vec<usize>,
}

/// Admittances between points, with the rows of their currents.
struct Nodal {
    rows: Vec<usize>,
    y: Vec<Vec<Complex>>,
    /// The size of the largest admittance, with which others are compared.
    size: f64,
}

impl Nodal {
    /// The correlation of the currents that thermal noise at a temperature sends
    /// through the points, for positive frequencies: `2 k T (Y + Y*)`, after R. Q.
    /// Twiss (1955). It is nothing if the part is not passive.
    fn noise(&self, temperature: f64) -> Option<Vec<Vec<Complex>>> {
        let scale = 2.0 * BOLTZMANN * temperature;
        let count = self.rows.len();
        let row = |i: usize| (0..count).map(|j| self.part(i, j) * scale).collect();
        self.is_passive(1e-12).then(|| (0..count).map(row).collect())
    }

    /// An entry of `Y + Y*`.
    fn part(&self, i: usize, j: usize) -> Complex {
        self.y[i][j] + self.y[j][i].conj()
    }

    /// Whether it never gives out power, but for this part of its largest number.
    fn is_passive(&self, tolerance: f64) -> bool {
        (0..self.rows.len()).all(|i| {
            self.part(i, i).re >= -tolerance * self.size
                && (0..i).all(|j| {
                    let most = self.part(i, i).re.max(0.0) * self.part(j, j).re.max(0.0);
                    length(self.part(i, j)) <= most.sqrt() * (1.0 + 1e-9) + tolerance * self.size
                })
        })
    }

    /// Whether it turns more than rounding into heat.
    fn is_lossy(&self) -> bool {
        (0..self.rows.len()).any(|k| self.y[k][k].re > 1e-9 * self.size)
    }
}

fn length(own: Complex) -> f64 {
    libm::hypot(own.re, own.im)
}

/// Solves equations whose first `count` columns are the unknowns and whose others
/// are the right sides. Nothing if they are singular.
fn eliminate(mut table: Vec<Vec<Complex>>, count: usize) -> Option<Vec<Vec<Complex>>> {
    if table.len() != count {
        return None;
    }
    // Rows have different units, so each is compared with its largest number.
    for row in &mut table {
        let most = row[..count].iter().map(|own| length(*own)).fold(0.0, f64::max);
        if most == 0.0 || !most.is_finite() {
            return None;
        }
        for own in row.iter_mut() {
            *own = *own * (1.0 / most);
        }
    }
    for k in 0..count {
        let best = (k..count)
            .max_by(|a, b| length(table[*a][k]).total_cmp(&length(table[*b][k])).then(b.cmp(a)))?;
        if length(table[best][k]) <= 1e-14 {
            return None;
        }
        table.swap(k, best);
        let pivot = table[k].clone();
        for (i, row) in table.iter_mut().enumerate() {
            let factor = if i == k { ZERO } else { row[k] / pivot[k] };
            if i != k && factor != ZERO {
                row.iter_mut().zip(&pivot).skip(k).for_each(|(own, up)| *own -= factor * *up);
            }
        }
    }
    let answer = |(k, row): (usize, Vec<Complex>)| {
        let pivot = row[k];
        row[count..].iter().map(|own| *own / pivot).collect::<Vec<_>>()
    };
    let found: Vec<Vec<Complex>> = table.into_iter().enumerate().map(answer).collect();
    found.iter().flatten().all(|own| own.is_finite()).then_some(found)
}

struct Solver<'a> {
    circuit: &'a Circuit<'a>,
    ports: &'a [(RadioPort, Place)],
    networks: &'a [(&'a RadioPart<'a>, Replaced)],
    /// Rows of the model that waves replace.
    dropped: BTreeSet<usize>,
    factored: Option<Factored<Complex>>,
}

impl Solver<'_> {
    /// The numbers of the system with the waves.
    fn places(&self, entries: &[Entry], waves: &[RadioWaves]) -> Vec<Entry> {
        let one = Complex::from(1.0);
        let mut own: Vec<Entry> =
            entries.iter().copied().filter(|own| !self.dropped.contains(&own.0)).collect();
        for (port, place) in self.ports {
            // The current of the port goes through it from p to n, so into the
            // circuit goes its opposite.
            own.extend([(place.row, place.v, one), (place.row, place.i, -port.reference)]);
        }
        for ((part, place), waves) in self.networks.iter().zip(waves) {
            let ports = place.places.len();
            let scale: Vec<f64> = part.references.iter().map(|z| 0.5 / z.re.sqrt()).collect();
            for m in 0..ports {
                let row = place.rows[m];
                let (v, i) = place.places[m];
                let z = part.references[m];
                own.extend([(row, v, one * scale[m]), (row, i, -z.conj() * scale[m])]);
                for (j, (v, i)) in place.places.iter().enumerate() {
                    let s = waves.s[m * ports + j] * -scale[j];
                    own.extend([(row, *v, s), (row, *i, s * part.references[j])]);
                }
            }
            let rest = place.rows[ports..].iter().zip(&place.others);
            own.extend(rest.map(|(row, column)| (*row, *column, one)));
        }
        own
    }

    fn load(&mut self, s: Complex, entries: &[Entry], waves: &[RadioWaves]) -> Outcome<()> {
        let own = self.places(entries, waves);
        let Some(factored) = &mut self.factored else { return Ok(()) };
        factored
            .load(own.iter().map(|entry| entry.2))
            .map_err(|singular| vec![self.circuit.linear.unbounded(s, singular.column)])
    }

    /// The waves that leave the ports for a right side.
    fn answer(&mut self, right: &[Complex]) -> Vec<Complex> {
        let solution = self.factored.as_mut().map_or_else(Vec::new, |own| own.solve(right));
        let wave = |(port, place): &(RadioPort, Place)| {
            let own = solution[place.v] + port.reference.conj() * solution[place.i];
            own * (0.5 / port.reference.re.sqrt())
        };
        self.ports.iter().map(wave).collect()
    }

    fn waves(&mut self) -> Result<Vec<Complex>, usize> {
        let (count, size) = (self.ports.len(), self.circuit.linear.a.rows);
        let mut s = vec![ZERO; count * count];
        for j in 0..count {
            let mut right = vec![ZERO; size];
            let (port, place) = &self.ports[j];
            right[place.row] = Complex::from(2.0 * port.reference.re.sqrt());
            for (i, own) in self.answer(&right).into_iter().enumerate() {
                if !own.is_finite() {
                    return Err(self.ports[i].1.v);
                }
                s[i * count + j] = own;
            }
        }
        Ok(s)
    }

    /// The answer to one in a single row.
    fn unit(&mut self, row: usize) -> Vec<Complex> {
        let mut right = vec![ZERO; self.circuit.linear.a.rows];
        right[row] = Complex::from(1.0);
        self.answer(&right)
    }
}

/// Where noise comes from.
struct Warm {
    /// The sources that models state, with their names.
    kinds: Vec<(NoiseKind<f64>, String)>,
    /// Passive parts with their temperatures.
    parts: Vec<(String, f64)>,
    /// Other parts of the circuit, which might have losses.
    others: Vec<String>,
    /// Those of them that turned out to have losses or to amplify.
    lossy: Vec<String>,
    amplifying: Vec<String>,
}

impl Warm {
    fn new(circuit: &Circuit, noise: &RadioNoise, silent: &[&str]) -> Outcome<Self> {
        let model = circuit.model();
        let plans = &model.runtime().noises;
        let names = plans.iter().map(|plan| model.name(plan.symbol));
        let kinds = strengths(circuit.run, plans)?.into_iter().zip(names).collect();
        let stated: BTreeSet<&str> = plans.iter().map(|plan| plan.owner.as_str()).collect();
        let mut passive: BTreeSet<&str> = BTreeSet::new();
        for own in &model.model().equations {
            if let Origin::Source { file, .. } = &own.origin
                && PASSIVE.iter().any(|name| &**file == *name)
            {
                passive.insert(&own.owner);
            }
        }
        for name in noise.parts.keys() {
            if !circuit.columns.contains_key(name) {
                return Err(vec![Diagnostic::error(
                    "unknown-name",
                    format!("there is no part `{name}` for a temperature"),
                )]);
            }
            if silent.contains(&name.as_str()) {
                let text = format!("`{name}` cannot have a temperature here");
                let help = "a port adds no noise, and a network from a file has its own";
                return Err(vec![Diagnostic::error("invalid-argument", text).help(help)]);
            }
        }
        let (mut parts, mut others) = (Vec::new(), Vec::new());
        for component in circuit.rows.keys() {
            let name = component.as_str();
            if silent.contains(&name) {
                continue;
            }
            let given = noise.parts.get(name).copied();
            let own = given.or_else(|| parameter(circuit.run, name, "noise_temperature"));
            let library =
                || (passive.contains(name) && !stated.contains(name)).then_some(noise.temperature);
            match own.or_else(library) {
                Some(own) if own >= 0.0 && own.is_finite() => parts.push((component.clone(), own)),
                Some(own) => {
                    let text = format!("`{component}` has a temperature of {own} K");
                    return Err(vec![
                        Diagnostic::error("invalid-argument", text)
                            .help("it must not be below zero"),
                    ]);
                }
                None if !stated.contains(name) => others.push(component.clone()),
                None => {}
            }
        }
        Ok(Self { kinds, parts, others, lossy: Vec::new(), amplifying: Vec::new() })
    }

    /// Sorts out other parts that amplify or have losses at a frequency.
    fn find_silent(&mut self, circuit: &Circuit, entries: &[Entry]) {
        let (amplifying, lossy) = (&mut self.amplifying, &mut self.lossy);
        self.others.retain(|name| {
            let Some(own) = circuit.power(name, entries) else { return true };
            let list = if !own.is_passive(1e-9) {
                &mut *amplifying
            } else if own.is_lossy() {
                &mut *lossy
            } else {
                return true;
            };
            list.push(name.clone());
            false
        });
    }

    /// Parts without noise that should have some.
    fn silent(&self) -> impl Iterator<Item = Diagnostic> {
        let lossy = Self::named(&self.lossy, "takes up power, but its model has no noise").map(
            |own| own.help(
                "if it is a warm passive part, give it a temperature; otherwise the true noise is higher",
            ),
        );
        let text = "amplifies, but its model has no noise";
        let amplifying = Self::named(&self.amplifying, text).map(|own| {
            own.help(
                "the noise of a real part comes on top; describe it in Verilog-A, or use a file \
                 with noise data",
            )
        });
        lossy.into_iter().chain(amplifying)
    }

    /// A warning that names the first of some parts.
    fn named(found: &[String], what: &str) -> Option<Diagnostic> {
        let first = found.first()?;
        let rest = if found.len() > 1 {
            format!(" and {} others", found.len() - 1)
        } else {
            String::new()
        };
        Some(Diagnostic::warning("no-noise-data", format!("`{first}`{rest} {what}")))
    }
}

/// Adds the noise of one origin, which acts on some answers, to that of the ports.
fn add(sum: &mut [Complex], answers: &[Vec<Complex>], own: impl Fn(usize, usize) -> Complex) {
    let Some(count) = answers.first().map(Vec::len) else { return };
    for (a, x) in answers.iter().enumerate() {
        for (b, y) in answers.iter().enumerate() {
            let factor = own(a, b);
            if factor == ZERO {
                continue;
            }
            for i in 0..count {
                for j in 0..count {
                    sum[i * count + j] += x[i] * factor * y[j].conj();
                }
            }
        }
    }
}

/// The names of the ports of a circuit with their numbers and references.
///
/// A port is a component with the parameters `port_number`, `R` and possibly `X`,
/// a voltage `v` and a current `i`, such as `rf.port`.
///
/// # Errors
///
/// Fails if there is none, or if their numbers are not 1, 2 and so on.
pub fn radio_ports(run: &Simulator) -> Outcome<Vec<RadioPort>> {
    Ok(Circuit::new(run, false)?.ports()?.into_iter().map(|own| own.0).collect())
}

/// The S-parameters between the [ports](radio_ports) of a circuit around the
/// current point of a run, for frequencies in Hz, and with `noise` also the noise
/// waves that leave the ports.
///
/// The waves are the power waves of K. Kurokawa (1965), for the reference
/// impedances of the ports. The equations of the ports themselves do not matter,
/// so a source in them only decides the point.
///
/// Noise comes from the sources that models state, with all their correlations,
/// from the losses of passive parts of the library at `noise.temperature`, from
/// parts with a parameter `noise_temperature`, and from `networks`, which take the
/// places of components.
///
/// # Errors
///
/// Fails if there are no ports, a part does not fit its S-parameters, the
/// frequencies are invalid, or a response is unbounded.
pub fn radio(
    run: &Simulator,
    frequencies: &[f64],
    networks: &[RadioPart],
    noise: Option<&RadioNoise>,
) -> Outcome<RadioResponse> {
    if let Some(wrong) = frequencies.iter().find(|own| !(own.is_finite() && **own >= 0.0)) {
        return Err(vec![Diagnostic::error(
            "invalid-argument",
            format!("{wrong} Hz is not a frequency"),
        )]);
    }
    let circuit = Circuit::new(run, noise.is_some())?;
    let ports = circuit.ports()?;
    let mut replaced = Vec::new();
    for network in networks {
        if networks.iter().filter(|own| own.component == network.component).count() > 1 {
            let text = format!("`{}` has S-parameters twice", network.component);
            return Err(vec![Diagnostic::error("invalid-argument", text)]);
        }
        replaced.push((network, circuit.replaced(&network.component, network.references.len())?));
    }
    let mut silent: Vec<&str> = ports.iter().map(|own| own.0.name.as_str()).collect();
    silent.extend(networks.iter().map(|own| own.component.as_str()));
    for component in circuit.columns.keys() {
        let empty = parameter(run, component, "needs_file").is_some();
        if empty && !silent.contains(&component.as_str()) {
            let text = format!("`{component}` has no S-parameters");
            return Err(vec![
                Diagnostic::error("unfit-part", text).help("give the network that it stands for"),
            ]);
        }
    }
    let mut warm = noise.map(|own| Warm::new(&circuit, own, &silent)).transpose()?;
    let mut warnings = circuit.linear.warnings.clone();
    let mut solver = circuit.solver(&ports, &replaced)?;
    let (mut list, mut noises) = (Vec::new(), Vec::new());
    for frequency in frequencies {
        let s = Complex::new(0.0, TAU * frequency);
        let entries = circuit.entries(s);
        let mut waves = Vec::new();
        for network in networks {
            let own = (network.waves)(*frequency).map_err(|error| vec![error])?;
            let wanted = network.references.len().pow(2);
            if own.s.len() != wanted || !matches!(own.noise.len(), 0) && own.noise.len() != wanted {
                let text =
                    format!("the S-parameters of `{}` have the wrong size", network.component);
                return Err(vec![Diagnostic::error("invalid-argument", text)]);
            }
            waves.push(own);
        }
        solver.load(s, &entries, &waves)?;
        let own = solver.waves();
        list.push(own.map_err(|column| vec![circuit.linear.unbounded(s, column)])?);
        let Some(warm) = &mut warm else { continue };
        warm.find_silent(&circuit, &entries);
        noises.push(noise_waves(&circuit, &mut solver, warm, &waves, &entries, *frequency)?);
    }
    warnings.extend(warm.iter().flat_map(Warm::silent));
    Ok(RadioResponse {
        ports: ports.iter().map(|own| own.0.clone()).collect(),
        frequencies: frequencies.to_vec(),
        s: list,
        noise: noises,
        warnings,
    })
}

/// All noise waves that leave the ports at one frequency.
fn noise_waves(
    circuit: &Circuit,
    solver: &mut Solver,
    warm: &Warm,
    waves: &[RadioWaves],
    entries: &[Entry],
    frequency: f64,
) -> Outcome<Vec<Complex>> {
    let linear = &circuit.linear;
    let mut sum = vec![ZERO; solver.ports.len().pow(2)];
    for (k, (kind, name)) in warm.kinds.iter().enumerate() {
        let own = density(kind, frequency);
        if !own.is_finite() {
            let text = format!("`{name}` has no finite density at {frequency} Hz");
            let own = Diagnostic::error("invalid-noise", text);
            return Err(vec![own.help("begin at a frequency above zero")]);
        }
        let mut right = vec![ZERO; linear.a.rows];
        for (row, _, value) in linear.b.entries.iter().filter(|entry| entry.1 == k) {
            right[*row] += Complex::from(*value);
        }
        for delay in &linear.delays {
            let lag = turned(Complex::new(0.0, TAU * frequency), delay.seconds);
            for (_, value) in delay.inputs.iter().filter(|own| own.0 == k) {
                right[delay.row] += lag * *value;
            }
        }
        // A source in a port or in a network from a file has no part in it.
        for row in &solver.dropped {
            right[*row] = ZERO;
        }
        let answer = solver.answer(&right);
        add(&mut sum, &[answer], |_, _| Complex::from(own));
    }
    let mut units: BTreeMap<usize, Vec<Complex>> = BTreeMap::new();
    let networks = solver.networks;
    for ((_, place), waves) in networks.iter().zip(waves) {
        if waves.noise.is_empty() {
            continue;
        }
        let ports = place.places.len();
        let answers: Vec<_> = place.rows[..ports].iter().map(|row| solver.unit(*row)).collect();
        add(&mut sum, &answers, |a, b| waves.noise[a * ports + b]);
    }
    for (name, temperature) in &warm.parts {
        let Some(nodal) = circuit.admittances(name, entries) else {
            let text = format!("the thermal noise of `{name}` is not known at {frequency} Hz");
            return Err(vec![Diagnostic::error("invalid-noise", text).help(
                "it has no admittance there, as an inductor at 0 Hz or a resistor of 0 ohms; choose \
                 another frequency, or a small resistance",
            )]);
        };
        let Some(own) = nodal.noise(*temperature) else {
            let text = format!("`{name}` gives out power at {frequency} Hz, so it is not passive");
            let help = "only passive parts have the thermal noise of their losses";
            return Err(vec![Diagnostic::error("invalid-noise", text).help(help)]);
        };
        if own.iter().flatten().all(|own| *own == ZERO) {
            continue;
        }
        let mut answers = Vec::new();
        for row in &nodal.rows {
            if !units.contains_key(row) {
                let answer = solver.unit(*row);
                units.insert(*row, answer);
            }
            answers.push(units[row].clone());
        }
        add(&mut sum, &answers, |a, b| own[a][b]);
    }
    if sum.iter().all(|own| own.is_finite()) {
        return Ok(sum);
    }
    Err(vec![Diagnostic::error(
        "invalid-noise",
        format!("the noise at {frequency} Hz has no limit"),
    )])
}
