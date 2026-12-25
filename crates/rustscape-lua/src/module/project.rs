//! Projects, models and compiled models.

use mlua::Value;
use rustscape::session::{CompileOptions, CompiledModel, Model, Project, input_derivative};

use super::arguments::{Arguments, Given, to_number};
use super::failure::{Answer, messages};
use super::object::{Class, Methods, create};
use super::simulation::{Running, options};
use super::tables::{channels, signatures};

impl Class for Project {
    const NAME: &'static str = "project";

    fn describe(&self) -> String {
        if self.is_digital() {
            return "in digital Verilog".into();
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
        methods.read("model", 2, |lua, own, arguments| {
            let component = arguments.next_if("component").map(|own| own.text()).transpose()?;
            let given = overrides(arguments)?;
            let given: Vec<(&str, &str)> =
                given.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
            create(lua, own.model(component.as_deref(), &given)?)
        })?;
        methods.read("is_digital", 0, |_, own, _| Ok(own.is_digital()))?;
        methods.read("digital", 2, |lua, own, arguments| {
            let module = arguments.next_if("module").map(|own| own.text()).transpose()?;
            let given = overrides(arguments)?;
            let given: Vec<(&str, &str)> =
                given.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
            create(lua, own.digital(module.as_deref(), &given)?)
        })
    }
}

/// Values that replace those in the files. A number is written as a text that
/// reads back as the same number.
fn overrides(arguments: &mut Arguments) -> Answer<Vec<(String, String)>> {
    let Some(given) = arguments.next_if("overrides") else { return Ok(Vec::new()) };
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
        methods.read("compile", 1, |lua, own, arguments| {
            let given = arguments.options(&["adjustable", "input_derivatives"])?;
            let mut options = CompileOptions::default();
            given.read("adjustable", &mut options.adjustable, Given::texts)?;
            given.read("input_derivatives", &mut options.input_derivatives, |given| {
                let read =
                    |name, own: Given| -> Answer<_> { Ok((name, input_derivative(&own.text()?)?)) };
                Ok(given.named(read)?.into_iter().collect())
            })?;
            create(lua, own.compile(&options)?)
        })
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
