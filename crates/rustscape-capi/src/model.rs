//! Models, and models that are compiled.

use std::ffi::CString;

use rustscape::session::{CompiledModel, Model};

use crate::foreign::{Give, In, Made, Out, OutText, RecordIn, Text};
use crate::list::{channels, rustscape_channels, rustscape_signatures, signatures};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::options::{compile_options, options, rustscape_compile_options, rustscape_options};
use crate::simulation::{Run, rustscape_simulation};
use crate::status::{c_text, call, rustscape_status};

/// A component with everything it contains.
pub struct rustscape_model {
    _private: [u8; 0],
}

/// A model with its name for C.
#[derive(Debug)]
pub struct Built {
    model: Model,
    name: CString,
}

impl Built {
    pub fn new(model: Model) -> Self {
        Self { name: c_text(model.name()), model }
    }

    /// The model itself.
    pub fn model(&self) -> &Model {
        &self.model
    }
}

impl Opaque for rustscape_model {
    type Value = Built;
    const NAME: &'static str = "model";
}

/// Gives the name of the component, which belongs to the model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_name(
    model: In<rustscape_model>,
    name: OutText,
) -> rustscape_status {
    call(|| name.put(&model.get()?.name, "name"))
}

/// Gives what is probably wrong but does not prevent using the model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_warnings(
    model: In<rustscape_model>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&model.get()?.model.warnings()));
        Ok(())
    })
}

/// Gives all parameters. Those that do not decide the shape of the model can be
/// made adjustable.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_parameters(
    model: In<rustscape_model>,
    parameters: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        parameters.clear("parameters")?;
        parameters.put(channels(&model.get()?.model.parameters()));
        Ok(())
    })
}

/// Prepares a model for running.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_compile(
    model: In<rustscape_model>,
    options: RecordIn<rustscape_compile_options>,
    compiled: Made<rustscape_compiled>,
) -> rustscape_status {
    call(|| {
        compiled.clear("compiled")?;
        let options = compile_options(options)?;
        compiled.put(Prepared::new(model.get()?.model.compile(&options)?));
        Ok(())
    })
}

/// Releases a model. Compiled models made from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_release(model: Give<rustscape_model>) -> rustscape_status {
    call(|| model.release())
}

/// A model that is prepared for running. It never changes, and any number of
/// threads can use it.
pub struct rustscape_compiled {
    _private: [u8; 0],
}

/// A compiled model with its name for C.
#[derive(Debug)]
pub struct Prepared {
    model: CompiledModel,
    name: CString,
}

impl Prepared {
    pub fn new(model: CompiledModel) -> Self {
        Self { name: c_text(model.name()), model }
    }
}

impl Opaque for rustscape_compiled {
    type Value = Prepared;
    const NAME: &'static str = "compiled model";
}

/// Gives the name of the component, which belongs to the compiled model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_name(
    compiled: In<rustscape_compiled>,
    name: OutText,
) -> rustscape_status {
    call(|| name.put(&compiled.get()?.name, "name"))
}

/// Gives the inputs, which a run or a function supplies.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_inputs(
    compiled: In<rustscape_compiled>,
    inputs: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        inputs.clear("inputs")?;
        inputs.put(channels(&compiled.get()?.model.inputs()));
        Ok(())
    })
}

/// Gives the parameters that can change without compiling again.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_parameters(
    compiled: In<rustscape_compiled>,
    parameters: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        parameters.clear("parameters")?;
        parameters.put(channels(&compiled.get()?.model.parameters()));
        Ok(())
    })
}

/// Gives everything that a run computes: variables, inputs, and the derivatives
/// that the model uses, such as `der(x)`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_variables(
    compiled: In<rustscape_compiled>,
    variables: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        variables.clear("variables")?;
        variables.put(channels(&compiled.get()?.model.variables()));
        Ok(())
    })
}

/// Gives the functions that the program must supply.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_functions(
    compiled: In<rustscape_compiled>,
    functions: Made<rustscape_signatures>,
) -> rustscape_status {
    call(|| {
        functions.clear("functions")?;
        functions.put(signatures(&compiled.get()?.model.functions()));
        Ok(())
    })
}

/// Looks for mistakes that show only when the equations are solved, such as
/// missing ones, by solving for the start of a run. Gives warnings; `messages`
/// can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_check(
    compiled: In<rustscape_compiled>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        if !messages.is_null() {
            messages.clear("messages")?;
        }
        messages.put(Messages::new(&compiled.get()?.model.check()?));
        Ok(())
    })
}

/// Converts a value of something in the model from a unit to SI units.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_to_si(
    compiled: In<rustscape_compiled>,
    name: Text,
    value: f64,
    unit: Text,
    result: Out<f64>,
) -> rustscape_status {
    call(|| {
        let own = compiled.get()?;
        result.put(own.model.to_si(name.get("name")?, value, unit.get("unit")?)?, "result")
    })
}

/// Converts a value of something in the model from SI units to a unit.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_from_si(
    compiled: In<rustscape_compiled>,
    name: Text,
    value: f64,
    unit: Text,
    result: Out<f64>,
) -> rustscape_status {
    call(|| {
        let own = compiled.get()?;
        result.put(own.model.from_si(name.get("name")?, value, unit.get("unit")?)?, "result")
    })
}

/// Prepares a run. Nothing is computed until it starts.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_simulate(
    compiled: In<rustscape_compiled>,
    options: RecordIn<rustscape_options>,
    simulation: Made<rustscape_simulation>,
) -> rustscape_status {
    call(|| {
        simulation.clear("simulation")?;
        let options = self::options(options)?;
        simulation.put(Run::new(compiled.get()?.model.simulate(&options)?));
        Ok(())
    })
}

/// Releases a compiled model. Simulations made from it stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_compiled_release(
    compiled: Give<rustscape_compiled>,
) -> rustscape_status {
    call(|| compiled.release())
}
