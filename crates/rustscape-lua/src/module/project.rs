//! Projects, models and compiled models.

use mlua::Value;
use rustscape::multibody::Import;
use rustscape::session::{
    CompileOptions, CompiledModel, DigitalModel, Model, Project, dialect, hertz, input_derivative,
};

use super::arguments::{Arguments, Fields, Given, to_number};
use super::failure::{Answer, messages};
use super::faults;
use super::mixed::{links, mixed_options};
use super::object::{Class, Methods, Object, create};
use super::simulation::{Running, options};
use super::tables::{channels, list, record, signatures};
use super::unit;

impl Class for Project {
    const NAME: &'static str = "project";

    fn describe(&self) -> String {
        if self.is_digital() {
            return "in digital Verilog".into();
        }
        if self.is_mixed() {
            return "in Verilog-AMS".into();
        }
        format!("with {} components", self.components().len())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.change("add_path", 1, |_, own, arguments| {
            Ok(own.add_path(arguments.next("path").text()?)?)
        })?;
        methods.change("add_library", 1, |_, own, arguments| {
            Ok(own.add_library(arguments.next("path").text()?)?)
        })?;
        methods.change("add_verilog", 1, |_, own, arguments| {
            Ok(own.add_verilog(arguments.next("path").text()?)?)
        })?;
        methods.change("add_robot", 2, |_, own, arguments| {
            let path = arguments.next("path").text()?;
            let meshes = arguments.next_if("meshes").map(|own| own.text()).transpose()?;
            let import = Import { meshes: meshes.map(Into::into), ..Import::default() };
            Ok(own.add_robot_with(path, &import)?)
        })?;
        methods.change("add_unit", 3, unit::add)?;
        methods.change("set_simulator_value", 2, |_, own, arguments| {
            let name = arguments.next("name").text()?;
            own.set_simulator_value(&name, arguments.next("value").number()?);
            Ok(())
        })?;
        methods.change("set_dialect", 1, |_, own, arguments| {
            own.set_dialect(dialect(&arguments.next("name").text()?)?);
            Ok(())
        })?;
        methods.change("add_discipline", 2, |_, own, arguments| {
            let name = arguments.next("name").text()?;
            own.add_discipline(&name, &arguments.next("domain").text()?);
            Ok(())
        })?;
        methods.change("add_function", 3, |_, own, arguments| {
            let name = arguments.next("name").text()?;
            let units = arguments.next("arguments").texts()?;
            let result = arguments.next("result").text()?;
            Ok(own.add_function(&name, &super::study::names(&units), &result)?)
        })?;
        methods.change("add_text", 2, |_, own, arguments| {
            let path = arguments.next("path").text()?;
            own.add_text(path, arguments.next("text").text()?);
            Ok(())
        })?;
        methods.read("components", 0, |_, own, _| Ok(own.components()))?;
        methods.read("check", 0, |lua, own, _| Ok(messages(lua, &own.check())?))?;
        methods.read("model", 3, |lua, own, arguments| {
            let component = arguments.next_if("component").map(|own| own.text()).transpose()?;
            let given = overrides(arguments)?;
            let given: Vec<(&str, &str)> =
                given.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
            let faults = arguments.next_if("faults").map(|own| own.texts()).transpose()?;
            let faults = faults.unwrap_or_default();
            let faults = super::study::names(&faults);
            create(lua, own.model_with_faults(component.as_deref(), &given, &faults)?)
        })?;
        methods.object("fault_study", 2, faults::study)?;
        methods.object("optimise", 3, super::optimise::varied)?;
        methods.read("is_digital", 0, |_, own, _| Ok(own.is_digital()))?;
        methods.read("digital", 2, |lua, own, arguments| {
            let module = arguments.next_if("module").map(|own| own.text()).transpose()?;
            let given = overrides(arguments)?;
            let given: Vec<(&str, &str)> =
                given.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
            create(lua, own.digital(module.as_deref(), &given)?)
        })?;
        methods.read("is_mixed", 0, |_, own, _| Ok(own.is_mixed()))?;
        methods.read("mixed", 3, |lua, own, arguments| {
            let module = arguments.next_if("module").map(|own| own.text()).transpose()?;
            let given = overrides(arguments)?;
            let options = mixed_options(arguments)?;
            let given: Vec<(&str, &str)> =
                given.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
            create(lua, own.mixed(module.as_deref(), &given, &options)?)
        })
    }
}

/// The options for compiling.
pub const COMPILING: [&str; 4] = ["adjustable", "input_derivatives", "phasor", "rotating"];

/// How to compile a model.
pub fn compile_options(given: &Fields) -> Answer<CompileOptions> {
    let mut options = CompileOptions::default();
    given.read("adjustable", &mut options.adjustable, Given::texts)?;
    given.read("input_derivatives", &mut options.input_derivatives, |given| {
        let read = |name, own: Given| -> Answer<_> { Ok((name, input_derivative(&own.text()?)?)) };
        Ok(given.named(read)?.into_iter().collect())
    })?;
    let (mut frequency, mut rotating) = (None, Vec::new());
    given.read("phasor", &mut frequency, |given| match &given.value {
        Value::String(_) => Ok(Some(hertz(&given.text()?)?)),
        _ => Ok(Some(given.number()?)),
    })?;
    given.read("rotating", &mut rotating, Given::texts)?;
    options.set_phasor(frequency, rotating)?;
    Ok(options)
}

/// Values that replace those in the files.
fn overrides(arguments: &mut Arguments) -> Answer<Vec<(String, String)>> {
    arguments.next_if("overrides").map_or_else(|| Ok(Vec::new()), |given| values(&given))
}

/// Names with texts or numbers. A number is written as a text that reads back as
/// the same number.
pub fn values(given: &Given) -> Answer<Vec<(String, String)>> {
    let text = |name: String, given: Given| {
        let value = match to_number(&given.value) {
            Some(number) if !number.is_finite() => {
                return Err(given.refuse("a finite number").into());
            }
            // Whole numbers have no point, in every version of Lua.
            Some(number) if number.abs() < 1e15 => number.to_string(),
            Some(number) => format!("{number:e}"),
            None => given.text()?,
        };
        Ok((name, value))
    };
    given.named(text)
}

impl Class for Model {
    const NAME: &'static str = "model";

    fn describe(&self) -> String {
        format!("`{}`", self.name())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("name", 0, |_, own, _| Ok(own.name().to_owned()))?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, &own.warnings())?))?;
        methods.read("parameters", 0, |lua, own, _| Ok(channels(lua, &own.parameters())?))?;
        methods.read("stated_faults", 0, |lua, own, _| {
            Ok(faults::stated(lua, own.stated_faults())?)
        })?;
        methods.read("compile", 1, |lua, own, arguments| {
            let options = compile_options(&arguments.options(&COMPILING)?)?;
            create(lua, own.compile(&options)?)
        })?;
        methods.read("coupled", 3, |lua, own, arguments| {
            let digital = arguments.next_if("digital").map(|given| given.object()).transpose()?;
            let digital: Option<Object<DigitalModel>> = digital;
            let links = links(&arguments.next("links"))?;
            let options = compile_options(&arguments.options(&COMPILING)?)?;
            let digital = digital.as_ref().map(Object::value).transpose()?;
            create(lua, own.coupled(digital.as_deref(), &links, &options)?)
        })?;
        methods.read("run_split", 1, |lua, own, arguments| {
            let options = options(arguments)?;
            let mut run = own.split(&CompileOptions::default())?.simulate(&options)?;
            run.run()?;
            let report = run.report();
            let couplers = list(lua, &report.couplers, |own| {
                record!(lua, {
                    name: own.coupler.as_str(),
                    error: own.error,
                    largest: own.largest,
                })
            })?;
            let results = create(lua, run.results()?)?;
            let warnings = messages(lua, &run.warnings())?;
            let text = report.to_string();
            Ok(record!(lua, {
                results: results,
                couplers: couplers,
                warnings: warnings,
                text: text,
            })?)
        })?;
        methods.read("places_to_split", 1, |lua, own, arguments| {
            let found = own.places_to_split(&CompileOptions::default(), &options(arguments)?)?;
            let places = list(lua, &found.places, |own| {
                record!(lua, {
                    component: own.component.as_str(),
                    coupler: own.coupler.as_str(),
                    delay_time: own.delay_time,
                    error: own.error,
                    largest: own.largest,
                    gain: own.gain,
                })
            })?;
            let text = found.to_string();
            Ok(record!(lua, {
                places: places,
                together: found.together,
                gain: found.gain,
                reason: found.reason,
                text: text,
            })?)
        })?;
        methods.read("export_unit", 2, unit::export)
    }
}

impl Class for CompiledModel {
    const NAME: &'static str = "compiled model";

    fn describe(&self) -> String {
        format!("`{}`", self.name())
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("name", 0, |_, own, _| Ok(own.name().to_owned()))?;
        methods.read("inputs", 0, |lua, own, _| Ok(channels(lua, &own.inputs())?))?;
        methods.read("parameters", 0, |lua, own, _| Ok(channels(lua, &own.parameters())?))?;
        methods.read("variables", 0, |lua, own, _| Ok(channels(lua, &own.variables())?))?;
        methods.read("functions", 0, |lua, own, _| Ok(signatures(lua, own.functions())?))?;
        methods.read("check", 0, |lua, own, _| Ok(messages(lua, &own.check()?)?))?;
        methods.read("to_si", 3, |_, own, arguments| {
            let (name, value, unit) = conversion(arguments)?;
            Ok(own.to_si(&name, value, &unit)?)
        })?;
        methods.read("from_si", 3, |_, own, arguments| {
            let (name, value, unit) = conversion(arguments)?;
            Ok(own.from_si(&name, value, &unit)?)
        })?;
        methods.read("simulate", 1, |lua, own, arguments| {
            Ok(Value::UserData(create(lua, Running::new(own.simulate(&options(arguments)?)?))?))
        })
    }
}

fn conversion(arguments: &mut Arguments) -> Answer<(String, f64, String)> {
    let name = arguments.next("name").text()?;
    let value = arguments.next("value").number()?;
    Ok((name, value, arguments.next("unit").text()?))
}
