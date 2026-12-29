//! Radio circuits: S-parameters, stability and noise, and lines.

use mlua::{AnyUserData, Lua, Table, Value};
use rustscape::rf::{Beyond, Complex, LineOptions, Matrix, RationalOptions, Substrate};
use rustscape::session::{
    LineLosses, LineWave, RadioFile, RadioLine, RadioNetwork, RadioOptions, TimeModel,
    write_options,
};

use super::arguments::{Arguments, Fields, Given, to_number};
use super::failure::{Answer, messages, wrong};
use super::object::{Class, Methods, Object, create};
use super::tables::{list, numbers, record};

/// `rustscape.network(path)`
pub fn open(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    create(lua, RadioNetwork::open(arguments.next("path").text()?)?)
}

/// `rustscape.network_from_text(name, text)`
pub fn from_text(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let (name, text) = (arguments.next("name").text()?, arguments.next("text").text()?);
    create(lua, RadioNetwork::from_text(&name, &text)?)
}

/// `rustscape.network_from_matrices(frequencies, matrices, options)`
pub fn from_matrices(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let frequencies = arguments.next("frequencies").numbers()?;
    let matrices = arguments.next("matrices").list(|given| {
        let rows = given.list(|row| row.list(complex))?;
        let (height, width) = (rows.len(), rows.first().map_or(0, Vec::len));
        let is_even = rows.iter().all(|own| own.len() == width);
        let own = Matrix::from_rows(height, width, rows.concat()).filter(|_| is_even);
        Ok(own.ok_or_else(|| given.refuse("a list of rows with the same length"))?)
    })?;
    let given = arguments.options(&["references", "parameter"])?;
    let ports = matrices.first().map_or(1, Matrix::rows);
    let references = match references(given.get("references"))?.as_slice() {
        [one] => vec![*one; ports],
        all => all.to_vec(),
    };
    let mut parameter = "S".to_owned();
    given.read("parameter", &mut parameter, Given::text)?;
    create(lua, RadioNetwork::new(frequencies, references, &parameter, matrices)?)
}

/// A number, or a table with the parts `real` and `imaginary`.
fn complex(given: &Given) -> Answer<Complex> {
    if let Some(real) = to_number(&given.value) {
        return Ok(real.into());
    }
    if !matches!(given.value, Value::Table(_)) {
        return Err(given.refuse("a number or a table with `real` and `imaginary`").into());
    }
    let parts = given.fields(&["real", "imaginary"])?;
    Ok(Complex::new(parts.need("real")?.number()?, parts.need("imaginary")?.number()?))
}

/// The references of ports: one for all, or a list. Without them, there are 50 ohms.
fn references(given: Option<&Given>) -> Answer<Vec<Complex>> {
    let Some(given) = given else { return Ok(vec![Complex::from(50.0)]) };
    if to_number(&given.value).is_some() {
        return Ok(vec![complex(given)?]);
    }
    given.list(complex)
}

/// One number or a list of them.
pub fn one_or_more(given: &Given) -> Answer<Vec<f64>> {
    match to_number(&given.value) {
        Some(one) => Ok(vec![one]),
        None => given.numbers(),
    }
}

/// Complex numbers as a table with the lists `real` and `imaginary`.
pub fn parts(lua: &Lua, own: &[Complex]) -> mlua::Result<Table> {
    record!(lua, {
        real: lua.create_sequence_from(own.iter().map(|own| own.re))?,
        imaginary: lua.create_sequence_from(own.iter().map(|own| own.im))?,
    })
}

fn way(arguments: &mut Arguments) -> Answer<(usize, usize)> {
    Ok((arguments.next("to").count()?, arguments.next("from").count()?))
}

fn time_model(lua: &Lua, own: TimeModel) -> mlua::Result<Table> {
    record!(lua, {
        text: own.text,
        error: own.error,
        worst: own.worst,
        states: own.states,
        delays: own.delays,
    })
}

const WRITING: [&str; 5] = ["version", "parameter", "format", "unit", "digits"];

fn writing(arguments: &mut Arguments) -> Answer<rustscape::rf::WriteOptions> {
    let given = arguments.options(&WRITING)?;
    let text = |name: &str| given.get(name).map(Given::text).transpose();
    let digits = given.get("digits").map(Given::count).transpose()?;
    let [version, parameter, format, unit] =
        [text("version")?, text("parameter")?, text("format")?, text("unit")?];
    Ok(write_options(
        version.as_deref(),
        parameter.as_deref(),
        format.as_deref(),
        unit.as_deref(),
        digits,
    )?)
}

impl Class for RadioNetwork {
    const NAME: &'static str = "network";

    fn describe(&self) -> String {
        format!("with {} ports at {} frequencies", self.ports().len(), self.frequencies().len())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("ports", 0, |_, own, _| Ok(own.ports().to_vec()))?;
        methods.read("frequencies", 0, |lua, own, _| Ok(numbers(lua, own.frequencies())?))?;
        methods.read("references", 0, |lua, own, _| Ok(parts(lua, own.references())?))?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, own.warnings())?))?;
        methods.read("comments", 0, |_, own, _| Ok(own.comments().to_vec()))?;
        methods.read("has_noise", 0, |_, own, _| Ok(own.has_noise()))?;
        methods.read("element", 3, |lua, own, arguments| {
            let (to, from) = way(arguments)?;
            let kind = arguments.next_if("parameter").map(|own| own.text()).transpose()?;
            Ok(parts(lua, &own.element(kind.as_deref().unwrap_or("S"), to, from)?)?)
        })?;
        methods.read("decibels", 2, |lua, own, arguments| {
            let (to, from) = way(arguments)?;
            Ok(numbers(lua, &own.decibels(to, from)?)?)
        })?;
        methods.read("group_delay", 2, |lua, own, arguments| {
            let (to, from) = way(arguments)?;
            Ok(numbers(lua, &own.group_delay(to, from)?)?)
        })?;
        methods.read("largest_gains", 0, |lua, own, _| Ok(numbers(lua, &own.largest_gains())?))?;
        methods.read("stability", 0, |lua, own, _| stability(lua, own))?;
        methods.read("noise", 2, |lua, own, arguments| {
            let to = arguments.next_if("to").map_or(Ok(2), |own| own.count())?;
            let from = arguments.next_if("from").map_or(Ok(1), |own| own.count())?;
            Ok(noise(lua, &own.noise(to, from)?)?)
        })?;
        methods.read("renormalised", 1, |lua, own, arguments| {
            let given = arguments.next("references");
            create(lua, own.renormalised(&references(Some(&given))?)?)
        })?;
        methods.read("followed_by", 1, |lua, own, arguments| {
            let next = arguments.next("next").object::<Self>()?;
            next.read(|next| create(lua, own.then(next)?))
        })?;
        methods.read("text", 1, |_, own, arguments| Ok(own.text(&writing(arguments)?)?))?;
        methods.read("save", 2, |_, own, arguments| {
            let path = arguments.next("path").text()?;
            Ok(own.save(path, &writing(arguments)?)?)
        })?;
        methods.read("over_time", 2, |lua, own, arguments| {
            let name = arguments.next("name").text()?;
            let given = arguments.options(&["error", "poles", "gain"])?;
            let mut options = RationalOptions::default();
            given.read("error", &mut options.error, Given::number)?;
            given.read("poles", &mut options.poles, Given::count)?;
            given.read("gain", &mut options.gain, Given::number)?;
            Ok(time_model(lua, own.over_time(&name, &options)?)?)
        })
    }
}

fn stability(lua: &Lua, own: &RadioNetwork) -> Answer<Table> {
    let all = own.stability()?;
    let column =
        |pick: fn(&rustscape::rf::Stability) -> f64| lua.create_sequence_from(all.iter().map(pick));
    Ok(record!(lua, {
        frequencies: numbers(lua, own.frequencies())?,
        k: column(|own| own.k)?,
        delta: column(|own| own.delta)?,
        mu: column(|own| own.mu)?,
        mu_source: column(|own| own.mu_source)?,
        available_gain: column(|own| own.available_gain.unwrap_or(f64::NAN))?,
        stable_gain: column(|own| own.stable_gain)?,
    })?)
}

fn noise(lua: &Lua, all: &[rustscape::session::NoiseAt]) -> mlua::Result<Table> {
    let column = |pick: fn(&rustscape::session::NoiseAt) -> f64| {
        lua.create_sequence_from(all.iter().map(pick))
    };
    let best: Vec<_> = all.iter().map(|own| own.parameters.best_source).collect();
    record!(lua, {
        frequencies: column(|own| own.frequency)?,
        figure: column(|own| own.parameters.figure())?,
        minimum_figure: column(|own| own.parameters.minimum_figure())?,
        minimum: column(|own| own.parameters.minimum)?,
        best_source: parts(lua, &best)?,
        resistance: column(|own| own.parameters.resistance())?,
    })
}

/// What `simulation:s_parameters` was asked for.
pub fn options(arguments: &mut Arguments) -> Answer<RadioOptions> {
    let given =
        arguments.options(&["files", "noise", "group_delay", "temperature", "temperatures"])?;
    let mut own = RadioOptions::default();
    given.read("files", &mut own.files, |given| given.named(|name, given| file(name, &given)))?;
    given.read("noise", &mut own.noise, Given::boolean)?;
    given.read("group_delay", &mut own.group_delay, Given::boolean)?;
    given.read("temperature", &mut own.temperature, Given::number)?;
    given.read("temperatures", &mut own.temperatures, |given| {
        Ok(given.named(|name, given| Ok((name, given.number()?)))?.into_iter().collect())
    })?;
    Ok(own)
}

/// What a part does: a network, or a table with more about it.
fn file(name: String, given: &Given) -> Answer<RadioFile> {
    if let Some(network) = Object::<RadioNetwork>::from(&given.value) {
        return Ok(RadioFile::new(name, network.value()?.touchstone().clone()));
    }
    if !matches!(given.value, Value::Table(_)) {
        return Err(given.refuse("a network or a table with a `network`").into());
    }
    let fields = given.fields(&["network", "hold", "temperature"])?;
    let network = fields.need("network")?.object::<RadioNetwork>()?;
    let mut file = RadioFile::new(name, network.value()?.touchstone().clone());
    let mut hold = false;
    fields.read("hold", &mut hold, Given::boolean)?;
    if hold {
        file.beyond = Beyond::Hold;
    }
    fields.read("temperature", &mut file.temperature, |given| Ok(Some(given.number()?)))?;
    Ok(file)
}

/// `rustscape.line(impedances, permittivities, options)`
pub fn line(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let impedances = one_or_more(&arguments.next("impedances"))?;
    let permittivities = one_or_more(&arguments.next("permittivities"))?;
    let known = ["resistance", "skin", "conductance", "loss_tangent", "frequency"];
    let given = arguments.options(&known)?;
    let mut own = LineLosses::default();
    given.read("resistance", &mut own.resistance, Given::number)?;
    given.read("skin", &mut own.skin, Given::number)?;
    given.read("conductance", &mut own.conductance, Given::number)?;
    given.read("loss_tangent", &mut own.loss_tangent, Given::number)?;
    given.read("frequency", &mut own.frequency, Given::number)?;
    create(lua, RadioLine::new(&impedances, &permittivities, &own)?)
}

fn board(given: &Given) -> Answer<Substrate> {
    let known =
        ["permittivity", "height", "thickness", "loss_tangent", "conductivity", "roughness"];
    let fields: Fields = given.fields(&known)?;
    let (permittivity, height) = (fields.need("permittivity")?, fields.need("height")?);
    let mut own = Substrate::new(permittivity.number()?, height.number()?);
    fields.read("thickness", &mut own.thickness, Given::number)?;
    fields.read("loss_tangent", &mut own.loss_tangent, Given::number)?;
    fields.read("conductivity", &mut own.conductivity, Given::number)?;
    fields.read("roughness", &mut own.roughness, Given::number)?;
    Ok(own)
}

/// `rustscape.line_on_board(kind, board, width, gap)`
pub fn line_on_board(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let (kind, board) = (arguments.next("kind").text()?, board(&arguments.next("board"))?);
    let width = arguments.next("width").number()?;
    let gap = arguments.next_if("gap").map(|own| own.number()).transpose()?;
    create(lua, RadioLine::on_board(&kind, &board, width, gap)?)
}

/// `rustscape.line_with_impedances(kind, board, impedances, frequency)`
pub fn line_with_impedances(lua: &Lua, arguments: &mut Arguments) -> Answer<AnyUserData> {
    let (kind, board) = (arguments.next("kind").text()?, board(&arguments.next("board"))?);
    let impedances = one_or_more(&arguments.next("impedances"))?;
    let frequency = arguments.next("frequency").number()?;
    create(lua, RadioLine::with_impedances(&kind, &board, &impedances, frequency)?)
}

impl Class for RadioLine {
    const NAME: &'static str = "line";

    fn describe(&self) -> String {
        self.kind().into()
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("kind", 0, |_, own, _| Ok(own.kind()))?;
        methods.read("width", 0, |_, own, _| Ok(own.width()))?;
        methods.read("gap", 0, |_, own, _| Ok(own.gap()))?;
        methods.read("conductors", 0, |_, own, _| Ok(own.conductors()))?;
        methods.read("open_end", 0, |_, own, _| Ok(own.open_end()))?;
        methods.read("waves", 1, |lua, own, arguments| {
            let waves = own.waves(arguments.next("frequency").number()?)?;
            Ok(list(lua, waves, |own: LineWave| {
                record!(lua, {
                    impedance: own.impedance,
                    permittivity: own.permittivity,
                    conductor: own.conductor,
                    dielectric: own.dielectric,
                    wavelength: own.wavelength,
                })
            })?)
        })?;
        methods.read("warnings", 2, |lua, own, arguments| {
            let lowest = arguments.next("lowest").number()?;
            Ok(messages(lua, &own.warnings(lowest, arguments.next("highest").number()?))?)
        })?;
        methods.read("network", 3, |lua, own, arguments| {
            let length = arguments.next("length").number()?;
            let frequencies = arguments.next("frequencies").numbers()?;
            let references = references(arguments.next_if("references").as_ref())?;
            create(lua, own.network(length, &frequencies, &references)?)
        })?;
        methods.read("over_time", 3, |lua, own, arguments| {
            let name = arguments.next("name").text()?;
            let length = arguments.next("length").number()?;
            let given = arguments.options(&["highest", "at", "error", "poles"])?;
            let Some(highest) = given.get("highest") else {
                let text = "`over_time` of a line needs `highest`, the highest frequency in Hz";
                return Err(wrong(text).into());
            };
            let mut options = LineOptions::up_to(highest.number()?);
            given.read("error", &mut options.error, Given::number)?;
            given.read("poles", &mut options.poles, Given::count)?;
            let at = given.get("at").map(Given::number).transpose()?;
            Ok(time_model(lua, own.over_time(&name, length, at, &options)?)?)
        })
    }
}
