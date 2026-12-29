//! States that repeat, by harmonic balance.

use mlua::{Lua, Table};
use rustscape::session::{SteadyDrive, SteadyFollowed, SteadyRequest, SteadyShare, SteadyState};

use super::arguments::{Arguments, Given, to_number};
use super::failure::{Answer, messages};
use super::network::{one_or_more, parts};
use super::object::{Class, Methods};
use super::tables::{list, numbers, record};

/// What `simulation:periodic_state` was asked for.
pub fn request(arguments: &mut Arguments) -> Answer<SteadyRequest> {
    let tones = one_or_more(&arguments.next("tones"))?;
    let mut own = SteadyRequest::new(&tones);
    let known =
        ["harmonics", "order", "oscillation", "drives", "tolerance", "iterations", "points"];
    let given = arguments.options(&known)?;
    given.read("harmonics", &mut own.harmonics, |given| match to_number(&given.value) {
        Some(_) => Ok(vec![small(given)?]),
        None => given.list(small),
    })?;
    given.read("order", &mut own.order, |given| Ok(Some(small(given)?)))?;
    given.read("oscillation", &mut own.oscillation, |given| Ok(Some(given.text()?)))?;
    given.read("drives", &mut own.drives, |given| given.list(drive))?;
    given.read("tolerance", &mut own.tolerance, Given::number)?;
    given.read("iterations", &mut own.iterations, small)?;
    given.read("points", &mut own.points, |given| Ok(Some(small(given)?)))?;
    Ok(own)
}

fn small(given: &Given) -> Answer<u32> {
    Ok(u32::try_from(given.whole()?).map_err(|_| given.refuse("a smaller number"))?)
}

fn drive(given: &Given) -> Answer<SteadyDrive> {
    let fields = given.fields(&["input", "amplitude", "frequency", "phase", "mean"])?;
    let (mut phase, mut mean) = (0.0, 0.0);
    fields.read("phase", &mut phase, Given::number)?;
    fields.read("mean", &mut mean, Given::number)?;
    Ok(SteadyDrive {
        input: fields.need("input")?.text()?,
        amplitude: fields.need("amplitude")?.number()?,
        frequency: fields.need("frequency")?.number()?,
        phase,
        mean,
    })
}

/// A harmonic, or a list with the numbers of both tones.
fn product(given: &Given) -> Answer<[i32; 2]> {
    let one = |given: &Given| -> Answer<i32> {
        let number = to_number(&given.value).filter(|own| own.fract() == 0.0);
        #[expect(clippy::cast_possible_truncation, reason = "checked")]
        let number = number.filter(|own| own.abs() < 1e9).map(|own| own as i32);
        Ok(number.ok_or_else(|| given.refuse("a whole number"))?)
    };
    if to_number(&given.value).is_some() {
        return Ok([one(given)?, 0]);
    }
    let [a, b] = given.pair()?;
    Ok([one(&a)?, one(&b)?])
}

/// How far a run moved away from a state.
pub fn followed(lua: &Lua, own: SteadyFollowed) -> mlua::Result<Table> {
    record!(lua, {
        first: own.first.value,
        first_variable: own.first.variable,
        last: own.last.value,
        last_variable: own.last.variable,
    })
}

fn share(lua: &Lua, own: Option<SteadyShare>) -> mlua::Result<Option<Table>> {
    own.map(|own| record!(lua, { value: own.value, variable: own.variable })).transpose()
}

impl Class for SteadyState {
    const NAME: &'static str = "periodic state";

    fn describe(&self) -> String {
        let tones: Vec<_> = self.tones().iter().map(|own| format!("{own} Hz")).collect();
        format!("at {}", tones.join(" and "))
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("tones", 0, |lua, own, _| Ok(numbers(lua, &own.tones())?))?;
        methods.read("products", 0, |lua, own, _| {
            Ok(list(
                lua,
                own.products(),
                |([a, b], frequency)| record!(lua, { a: a, b: b, frequency: frequency }),
            )?)
        })?;
        methods.read("names", 0, |_, own, _| Ok(own.names()))?;
        methods
            .read("unit", 1, |_, own, arguments| Ok(own.unit(&arguments.next("name").text()?)?))?;
        methods.read("spectrum", 2, |lua, own, arguments| {
            let name = arguments.next("name").text()?;
            let found = own.spectrum(&name, arguments.unit()?.as_deref())?;
            let list: Vec<_> = found.iter().map(|own| own.amplitude).collect();
            Ok(parts(lua, &list)?)
        })?;
        methods.read("amplitude", 3, |lua, own, arguments| {
            let name = arguments.next("name").text()?;
            let product = product(&arguments.next("product"))?;
            let found = own.amplitude(&name, product, arguments.unit()?.as_deref())?;
            Ok(record!(lua, { real: found.re, imaginary: found.im })?)
        })?;
        methods.read("value", 3, |_, own, arguments| {
            let (name, time) = (arguments.next("name").text()?, arguments.next("time").number()?);
            Ok(own.value(&name, time, arguments.unit()?.as_deref())?)
        })?;
        methods.read("waveform", 3, |lua, own, arguments| {
            let name = arguments.next("name").text()?;
            let points = arguments.next_if("points").map_or(Ok(200), |own| small(&own))?;
            let (times, values) = own.waveform(&name, points, arguments.unit()?.as_deref())?;
            Ok(record!(lua, { times: numbers(lua, &times)?, values: numbers(lua, &values)? })?)
        })?;
        methods.read("power", 2, |lua, own, arguments| {
            let across = arguments.next("across").text()?;
            let found = own.power(&across, &arguments.next("through").text()?)?;
            Ok(lua.create_sequence_from(found.iter().map(|own| own.power))?)
        })?;
        methods.read("gain", 4, |lua, own, arguments| {
            let output = arguments.next("output").text()?;
            let to = product(&arguments.next("output_product"))?;
            let input = arguments.next("input").text()?;
            let from = product(&arguments.next("input_product"))?;
            let found = own.gain((&output, to), (&input, from))?;
            Ok(record!(lua, { real: found.re, imaginary: found.im })?)
        })?;
        methods.read("accuracy", 0, |lua, own, _| {
            let own = own.accuracy();
            Ok(record!(lua, {
                omitted: share(lua, own.omitted)?,
                truncation: share(lua, own.truncation)?,
                aliasing: share(lua, own.aliasing)?,
                highest: share(lua, Some(own.highest))?,
                residual: own.residual,
            })?)
        })?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, &own.warnings())?))
    }
}
