//! What functions of the module give, as tables.

use mlua::{IntoLua, Lua, Table, Value};
use rustscape::Origin;
use rustscape::results::{EnergyAccount, EnergyReport, Summary};
use rustscape::session::{
    Channel, Descriptor, DigitalSignal, EquationCheck, Explanation, Fit, FrequencyResponse, Matrix,
    ModelMessage, NoiseSource, NoiseSpectrum, NoiseTotal, Quantity, Sensitivities, Signature,
    StateSpace, Trace, level,
};

use super::failure::{messages, set_place};

/// A list with one item for each item of another.
pub fn list<T, R: IntoLua>(
    lua: &Lua,
    items: impl IntoIterator<Item = T>,
    mut convert: impl FnMut(T) -> mlua::Result<R>,
) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    for item in items {
        table.raw_push(convert(item)?)?;
    }
    Ok(table)
}

pub fn numbers(lua: &Lua, values: &[f64]) -> mlua::Result<Table> {
    lua.create_sequence_from(values.iter().copied())
}

/// A table from names and values.
macro_rules! record {
    ($lua:expr, { $($name:ident: $value:expr),* $(,)? }) => {{
        let table = $lua.create_table()?;
        $(table.raw_set(stringify!($name), $value)?;)*
        Ok::<mlua::Table, mlua::Error>(table)
    }};
}
pub(super) use record;

pub fn channels(lua: &Lua, own: &[Channel]) -> mlua::Result<Table> {
    list(lua, own, |own| channel(lua, own))
}

fn channel(lua: &Lua, own: &Channel) -> mlua::Result<Table> {
    record!(lua, {
        name: own.name.as_str(),
        unit: own.unit.as_str(),
        si_unit: own.si_unit.as_str(),
    })
}

pub fn signatures(lua: &Lua, own: Vec<Signature>) -> mlua::Result<Table> {
    list(
        lua,
        own,
        |own| record!(lua, { name: own.name, arguments: own.arguments, result: own.result }),
    )
}

/// A list of rows, with the numbers of rows and columns, because a matrix can
/// be empty.
pub fn matrix(lua: &Lua, own: &Matrix) -> mlua::Result<Table> {
    let table = list(lua, 0..own.rows, |row| {
        let begin = row * own.columns;
        numbers(lua, own.values.get(begin..begin + own.columns).unwrap_or_default())
    })?;
    table.raw_set("rows", own.rows)?;
    table.raw_set("columns", own.columns)?;
    Ok(table)
}

pub fn state_space(lua: &Lua, own: &StateSpace) -> mlua::Result<Table> {
    record!(lua, {
        states: channels(lua, &own.states)?,
        inputs: channels(lua, &own.inputs)?,
        outputs: channels(lua, &own.outputs)?,
        a: matrix(lua, &own.a)?,
        b: matrix(lua, &own.b)?,
        c: matrix(lua, &own.c)?,
        d: matrix(lua, &own.d)?,
    })
}

pub fn descriptor(lua: &Lua, own: &Descriptor) -> mlua::Result<Table> {
    record!(lua, {
        variables: channels(lua, &own.variables)?,
        inputs: channels(lua, &own.inputs)?,
        outputs: channels(lua, &own.outputs)?,
        e: matrix(lua, &own.e)?,
        a: matrix(lua, &own.a)?,
        b: matrix(lua, &own.b)?,
        c: matrix(lua, &own.c)?,
        d: matrix(lua, &own.d)?,
    })
}

fn sources(lua: &Lua, own: &[NoiseSource]) -> mlua::Result<Table> {
    list(
        lua,
        own,
        |own| record!(lua, { component: own.component.as_str(), label: own.label.as_str() }),
    )
}

pub fn spectrum(lua: &Lua, own: &NoiseSpectrum) -> mlua::Result<Table> {
    let input_density = own.input_density.as_ref().map(|own| numbers(lua, own)).transpose()?;
    record!(lua, {
        frequencies: numbers(lua, &own.frequencies)?,
        output: channel(lua, &own.output)?,
        input: own.input.as_ref().map(|own| channel(lua, own)).transpose()?,
        density: numbers(lua, &own.density)?,
        input_density: input_density,
        sources: sources(lua, &own.sources)?,
        contributions: matrix(lua, &own.contributions)?,
    })
}

pub fn noise_total(lua: &Lua, own: &NoiseTotal) -> mlua::Result<Table> {
    record!(lua, {
        band: vec![own.band.0, own.band.1],
        output: channel(lua, &own.output)?,
        rms: own.rms,
        power: own.power,
        sources: sources(lua, &own.sources)?,
        powers: numbers(lua, &own.powers)?,
    })
}

/// Everything there is in a design in digital Verilog.
pub fn signals(lua: &Lua, own: Vec<DigitalSignal>) -> mlua::Result<Table> {
    let pair = |own: (i64, i64)| lua.create_sequence_from([own.0, own.1]);
    list(lua, own, |own| {
        record!(lua, {
            name: own.name,
            kind: own.kind,
            width: own.width,
            is_signed: own.signed,
            range: own.range.map(pair).transpose()?,
            elements: own.elements.map(pair).transpose()?,
        })
    })
}

/// What was recorded of a signal.
pub fn trace(lua: &Lua, own: Trace) -> mlua::Result<Table> {
    record!(lua, {
        times: numbers(lua, &own.times)?,
        values: numbers(lua, &own.values)?,
        bits: own.bits,
    })
}

/// What a model wrote.
pub fn written(lua: &Lua, own: Vec<ModelMessage>) -> mlua::Result<Table> {
    list(lua, own, |own| {
        let (file, line) = match &own.origin {
            Origin::Source { file, line, .. } => (Some(file.to_string()), Some(*line)),
            Origin::Generated { .. } => (None, None),
        };
        record!(lua, {
            time: own.time,
            level: level(own.level),
            text: own.text,
            file: file,
            line: line,
        })
    })
}

pub fn response(lua: &Lua, own: &FrequencyResponse) -> mlua::Result<Table> {
    record!(lua, {
        frequencies: numbers(lua, &own.frequencies)?,
        real: numbers(lua, &own.real)?,
        imaginary: numbers(lua, &own.imaginary)?,
        gain_db: numbers(lua, &own.gain_db)?,
        phase: numbers(lua, &own.phase)?,
    })
}

/// Poles or zeros.
pub fn roots(lua: &Lua, own: Vec<(f64, f64)>) -> mlua::Result<Table> {
    list(lua, own, |(real, imaginary)| record!(lua, { real: real, imaginary: imaginary }))
}

pub fn equations(lua: &Lua, own: Vec<EquationCheck>) -> mlua::Result<Table> {
    list(lua, own, |own| {
        record!(lua, {
            component: own.component,
            text: own.text,
            error: own.error,
            relative_error: own.relative_error,
            satisfied: own.satisfied,
        })
    })
}

pub fn quantities(lua: &Lua, own: Vec<Quantity>) -> mlua::Result<Table> {
    list(lua, own, |own| record!(lua, { name: own.name, unit: own.unit, value: own.value }))
}

/// Values by output, and slopes by output and parameter, for each time.
pub fn sensitivities(lua: &Lua, own: &Sensitivities) -> mlua::Result<Table> {
    let (values, slopes) = (lua.create_table()?, lua.create_table()?);
    for (row, output) in own.outputs.iter().enumerate() {
        let column = (0..own.times.len()).filter_map(|time| own.values.get(time, row));
        values.raw_set(output.name.as_str(), lua.create_sequence_from(column)?)?;
        let by = lua.create_table()?;
        for (column, parameter) in own.parameters.iter().enumerate() {
            let slope = own.slopes.iter().filter_map(|matrix| matrix.get(row, column));
            by.raw_set(parameter.name.as_str(), lua.create_sequence_from(slope)?)?;
        }
        slopes.raw_set(output.name.as_str(), by)?;
    }
    record!(lua, {
        times: numbers(lua, &own.times)?,
        outputs: channels(lua, &own.outputs)?,
        parameters: channels(lua, &own.parameters)?,
        values: values,
        slopes: slopes,
        warnings: messages(lua, &own.warnings)?,
    })
}

pub fn fit(lua: &Lua, own: Fit) -> mlua::Result<Table> {
    let parameters = list(lua, own.parameters, |own| {
        record!(lua, {
            name: own.name,
            unit: own.unit,
            value: own.value,
            deviation: own.deviation,
            interval: own.interval.map(|(lower, upper)| vec![lower, upper]),
            is_at_bound: own.is_at_bound,
        })
    })?;
    let residuals = list(lua, own.residuals, |own| {
        record!(lua, {
            trial: own.trial + 1,
            measurement: own.measurement + 1,
            time: own.time,
            measured: own.measured,
            computed: own.computed,
        })
    })?;
    record!(lua, {
        parameters: parameters,
        covariance: matrix(lua, &own.covariance)?,
        residuals: residuals,
        sum_of_squares: own.sum_of_squares,
        evaluations: own.evaluations,
        converged: own.converged,
        warnings: messages(lua, &own.warnings)?,
    })
}

pub fn summary(lua: &Lua, own: &Summary) -> mlua::Result<Table> {
    let sources = list(lua, &own.sources, |own| {
        let table = record!(lua, {
            description: own.description.as_str(),
            component: own.component.as_str(),
            count: own.count,
        })?;
        set_place(&table, &own.origin)?;
        Ok(table)
    })?;
    let work = &own.work;
    record!(lua, {
        model: own.model.as_str(),
        time: own.time,
        steps: work.steps,
        rejected_steps: work.rejected_steps,
        newton_iterations: work.newton_iterations,
        factorisations: work.factorisations,
        events: work.events,
        elapsed: work.elapsed.as_secs_f64(),
        sources: sources,
        text: own.to_string(),
    })
}

fn account(lua: &Lua, own: &EnergyAccount) -> mlua::Result<Table> {
    record!(lua, {
        component: own.component.as_str(),
        absorbed: own.absorbed,
        supplied: own.supplied,
        stored: own.stored,
        dissipated: own.dissipated,
        unresolved: own.unresolved,
        exchanged: own.exchanged,
        lost: own.lost,
        gained: own.gained,
        lowest: own.lowest,
        mismatch: own.mismatch,
        resolved: own.resolved,
        heat: own.heat,
    })
}

pub fn energy(lua: &Lua, own: &EnergyReport) -> mlua::Result<Table> {
    let total = own.within(&own.model).ok();
    let left_out = list(lua, &own.left_out, |own| {
        record!(lua, {
            domain: own.domain.as_deref(),
            through: own.through.as_str(),
            unit: own.unit.as_str(),
            points: own.points.clone(),
        })
    })?;
    record!(lua, {
        model: own.model.as_str(),
        accounts: list(lua, &own.accounts, |own| account(lua, own))?,
        total: total.map(|own| account(lua, &own)).transpose()?.map_or(Value::Nil, Value::Table),
        left_out: left_out,
        text: own.to_string(),
    })
}

/// A number, or nothing if it is missing.
fn known(value: f64) -> Option<f64> {
    (!value.is_nan()).then_some(value)
}

pub fn explanation(lua: &Lua, own: &Explanation) -> mlua::Result<Table> {
    let reasons = list(lua, &own.reasons, |own| {
        record!(lua, {
            kind: own.kind.as_str(),
            name: own.name.as_str(),
            component: own.component.as_str(),
            place: own.place.as_str(),
            file: own.file.as_str(),
            line: own.line,
            column: own.column,
            value: known(own.value),
            time: known(own.time),
            count: own.count,
            variables: own.variables.clone(),
            level: own.level,
        })
    })?;
    record!(lua, {
        question: own.question.as_str(),
        name: own.name.as_str(),
        component: own.component.as_str(),
        unit: own.unit.as_str(),
        si_unit: own.si_unit.as_str(),
        determination: own.determination.as_str(),
        from: own.from,
        to: own.to,
        before: known(own.before),
        after: own.after,
        remainder: own.remainder,
        doubtful: own.doubtful,
        solved: own.solved,
        reasons: reasons,
        text: own.text.as_str(),
    })
}
