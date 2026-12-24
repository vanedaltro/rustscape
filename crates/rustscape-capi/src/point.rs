//! Operating points.
//!
//! An analysis takes a simulation as the pattern for runs of its own, with its
//! options, functions and present inputs and parameters. The simulation stays
//! as it is, but cannot be used by others meanwhile.

use std::ffi::CString;

use rustscape::analysis::{Free, Trim};
use rustscape::session::{Analysis, EquationCheck, OperatingPoint, Outcome, Quantity, Simulation};

use crate::foreign::{Give, In, Made, Numbers, Out, RecordIn, RecordOut, Text, Texts};
use crate::list::entry;
use crate::object::Opaque;
use crate::options::{Wanted, rustscape_unknowns, unknowns};
use crate::simulation::{Run, rustscape_simulation, with_simulation};
use crate::status::{c_text, call, invalid, rustscape_status};

/// How well a static solution satisfies the equations.
pub struct rustscape_point {
    _private: [u8; 0],
}

#[derive(Debug)]
struct Equation {
    own: EquationCheck,
    component: CString,
    text: CString,
}

#[derive(Debug)]
struct Rate {
    name: CString,
    unit: CString,
    value: f64,
}

/// A report with its texts for C.
#[derive(Debug)]
pub struct Point {
    satisfied: bool,
    equations: Vec<Equation>,
    rates: Vec<Rate>,
}

impl Opaque for rustscape_point {
    type Value = Point;
    const NAME: &'static str = "report about an operating point";
}

/// Computes a point and hands both parts of it over.
fn find(
    simulation: In<rustscape_simulation>,
    rest: &Made<rustscape_simulation>,
    report: &Made<rustscape_point>,
    body: impl FnOnce(&Simulation) -> Outcome<OperatingPoint>,
) -> Outcome<()> {
    rest.clear("rest")?;
    if !report.is_null() {
        report.clear("report")?;
    }
    let point = with_simulation(simulation, |run| body(run))?;
    let equation = |own: EquationCheck| Equation {
        component: c_text(&own.component),
        text: c_text(&own.text),
        own,
    };
    let rate =
        |own: Quantity| Rate { name: c_text(&own.name), unit: c_text(&own.unit), value: own.value };
    report.put(Point {
        satisfied: point.satisfied,
        equations: point.equations.into_iter().map(equation).collect(),
        rates: point.rates.into_iter().map(rate).collect(),
    });
    rest.put(Run::new(point.simulation));
    Ok(())
}

/// Finds values at which every state of the model rests.
///
/// `rest` gets a new simulation that stands at this point; it can be asked for
/// values, continued or linearised. `report` gets a report, and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_operating_point(
    simulation: In<rustscape_simulation>,
    rest: Made<rustscape_simulation>,
    report: Made<rustscape_point>,
) -> rustscape_status {
    call(|| find(simulation, &rest, &report, Simulation::operating_point))
}

/// What a point is needed for. Programs in Verilog-A can ask for this.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_analysis {
    /// Only an operating point.
    OperatingPoint = 0,
    /// A simulation in time.
    Transient = 1,
    /// Small signals around an operating point.
    Frequency = 2,
    /// Noise around an operating point.
    Noise = 3,
}

/// Finds an operating point like `rustscape_simulation_operating_point`, but for
/// an analysis of small signals or noise around it. `analysis` is one of
/// `rustscape_analysis`. This makes a difference only for programs in Verilog-A
/// that ask for the kind of analysis.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_operating_point_for(
    simulation: In<rustscape_simulation>,
    analysis: i32,
    rest: Made<rustscape_simulation>,
    report: Made<rustscape_point>,
) -> rustscape_status {
    const POINT: i32 = rustscape_analysis::OperatingPoint as i32;
    const TRANSIENT: i32 = rustscape_analysis::Transient as i32;
    const FREQUENCY: i32 = rustscape_analysis::Frequency as i32;
    const NOISE: i32 = rustscape_analysis::Noise as i32;
    call(|| {
        find(simulation, &rest, &report, |run| {
            let analysis = match analysis {
                POINT => Analysis::OperatingPoint,
                TRANSIENT => Analysis::Transient,
                FREQUENCY => Analysis::Frequency,
                NOISE => Analysis::Noise,
                _ => return Err(invalid(format!("{analysis} is not one of `rustscape_analysis`"))),
            };
            run.operating_point_for(analysis)
        })
    })
}

/// What to hold and what to find. There must be as many unknown quantities as
/// fixed ones; fixing a moving state does not count.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_trim_request {
    /// The size of this struct.
    pub size: usize,
    /// Variables, or derivatives such as `der(x)`, that must have a value.
    pub fixed_names: Texts,
    /// Their values in SI units.
    pub fixed_values: Numbers,
    /// How many there are.
    pub fixed_count: usize,
    /// States that need not rest, such as the position of a vehicle at constant
    /// speed.
    pub moving: Texts,
    /// How many there are.
    pub moving_count: usize,
    /// Inputs and adjustable parameters to find.
    pub free: RecordIn<rustscape_unknowns>,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_trim_request_init(
    request: RecordOut<rustscape_trim_request>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_trim_request {
        size,
        fixed_names: Texts::NONE,
        fixed_values: Numbers::NONE,
        fixed_count: 0,
        moving: Texts::NONE,
        moving_count: 0,
        free: RecordIn::NONE,
    };
    call(|| request.begin(&defaults, size, "request"))
}

fn request(given: RecordIn<rustscape_trim_request>) -> Outcome<Trim> {
    let own = given.get("request")?;
    let names = own.fixed_names.get(own.fixed_count, "fixed_names")?;
    let values = own.fixed_values.get(own.fixed_count, "fixed_values")?;
    let moving = own.moving.get(own.moving_count, "moving")?;
    let free = if own.free.is_null() { Vec::new() } else { unknowns(own.free)? };
    let free = free.into_iter().map(|Wanted { name, guess, bounds }| Free { name, guess, bounds });
    let fixed = names.into_iter().zip(values);
    Ok(Trim {
        fixed: fixed.map(|(name, value)| (name.to_owned(), *value)).collect(),
        free: free.collect(),
        moving: moving.into_iter().map(str::to_owned).collect(),
    })
}

/// Finds inputs and parameters that hold the model in a wanted condition. It
/// gives the same as `rustscape_simulation_operating_point`; ask `rest` for the
/// values that were found.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_trim(
    simulation: In<rustscape_simulation>,
    request: RecordIn<rustscape_trim_request>,
    rest: Made<rustscape_simulation>,
    report: Made<rustscape_point>,
) -> rustscape_status {
    call(|| {
        let request = self::request(request)?;
        find(simulation, &rest, &report, |run| run.trim(&request))
    })
}

/// How well one equation is satisfied. Set `size` before asking for it. The
/// texts belong to the report.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_equation {
    /// The size of this struct.
    pub size: usize,
    /// The component that the equation belongs to.
    pub component: Text,
    /// The equation, unless it is too long, or what it belongs to.
    pub text: Text,
    /// 1 if this is within the tolerance of the run, otherwise 0.
    pub satisfied: i32,
    /// The difference of both sides in SI units.
    pub error: f64,
    /// The same relative to the terms of the equation.
    pub relative_error: f64,
}

/// Gives 1 if every equation is satisfied, otherwise 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_point_is_satisfied(
    point: In<rustscape_point>,
    satisfied: Out<i32>,
) -> rustscape_status {
    call(|| satisfied.put(i32::from(point.get()?.satisfied), "satisfied"))
}

/// Gives the number of equations that hold at the point.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_point_equation_count(
    point: In<rustscape_point>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(point.get()?.equations.len(), "count"))
}

/// Gives an equation. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_point_equation(
    point: In<rustscape_point>,
    index: usize,
    equation: RecordOut<rustscape_equation>,
) -> rustscape_status {
    call(|| {
        let own = point.get()?;
        let own = entry(&own.equations, index, "equation")?;
        let parts = rustscape_equation {
            size: 0,
            component: Text::of(&own.component),
            text: Text::of(&own.text),
            error: own.own.error,
            relative_error: own.own.relative_error,
            satisfied: i32::from(own.own.satisfied),
        };
        equation.put(&parts, "equation")
    })
}

/// A name with a value in its SI unit. Set `size` before asking for it. The
/// texts belong to the report.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_quantity {
    /// The size of this struct.
    pub size: usize,
    /// The name.
    pub name: Text,
    /// The SI unit.
    pub unit: Text,
    /// The value.
    pub value: f64,
}

/// Gives the number of states of the model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_point_rate_count(
    point: In<rustscape_point>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(point.get()?.rates.len(), "count"))
}

/// Gives the rate of change of a state for each second. It is zero at rest. The
/// unit is that of the state.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_point_rate(
    point: In<rustscape_point>,
    index: usize,
    rate: RecordOut<rustscape_quantity>,
) -> rustscape_status {
    call(|| {
        let own = point.get()?;
        let own = entry(&own.rates, index, "state")?;
        let (name, unit) = (Text::of(&own.name), Text::of(&own.unit));
        rate.put(&rustscape_quantity { size: 0, name, unit, value: own.value }, "rate")
    })
}

/// Releases a report. The simulation that came with it stays.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_point_release(point: Give<rustscape_point>) -> rustscape_status {
    call(|| point.release())
}
