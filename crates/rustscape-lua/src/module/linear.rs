//! Linear models.

use rustscape::session::Linear;

use super::arguments::{Arguments, Given};
use super::failure::{Answer, messages};
use super::object::{Class, Methods};
use super::tables::{descriptor, response, roots, state_space};

fn path(arguments: &mut Arguments) -> Answer<(String, String)> {
    Ok((arguments.next("output").text()?, arguments.next("input").text()?))
}

impl Class for Linear {
    const NAME: &'static str = "linear model";

    fn describe(&self) -> String {
        let (inputs, outputs) = (self.inner().inputs.len(), self.inner().outputs.len());
        format!("with {inputs} inputs and {outputs} outputs")
    }

    fn add_methods(methods: &Methods<Self>) -> mlua::Result<()> {
        methods.read("state_space", 0, |lua, own, _| Ok(state_space(lua, &own.state_space()?)?))?;
        methods.read("descriptor", 0, |lua, own, _| Ok(descriptor(lua, &own.descriptor()?)?))?;
        methods.read("poles", 0, |lua, own, _| Ok(roots(lua, own.poles()?)?))?;
        methods.read("zeros", 2, |lua, own, arguments| {
            let (output, input) = path(arguments)?;
            Ok(roots(lua, own.zeros(&output, &input)?)?)
        })?;
        methods.read("frequency_response", 3, |lua, own, arguments| {
            let (output, input) = path(arguments)?;
            let frequencies = Given::numbers(&arguments.next("frequencies"))?;
            Ok(response(lua, &own.frequency_response(&output, &input, &frequencies)?)?)
        })?;
        methods.read("warnings", 0, |lua, own, _| Ok(messages(lua, own.warnings())?))
    }
}
