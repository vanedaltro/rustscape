//! What a question about a model can name.

use rustscape::session::{Channel, CompileOptions, Model, Options, Outcome};
use serde_json::{Value, json};

use crate::reply;

/// The `parameters` of a model with their values, its `inputs` and `variables`.
/// Parameters that are `built` decide the shape of the model and cannot have a range.
pub fn names(model: &Model) -> Outcome<Value> {
    let own = &model.equations().parameters;
    let is_built = |name: &str| own.iter().any(|own| own.name == name && own.structural);
    let channels = model.parameters();
    let free: Vec<&str> =
        channels.iter().map(|own| own.name.as_str()).filter(|name| !is_built(name)).collect();
    // The values that others follow from are known only if they can change.
    let compiled = model
        .compile(&CompileOptions::adjustable(&free))
        .or_else(|_| model.compile(&CompileOptions::default()))?;
    let run = compiled.simulate(&Options::until(0.0))?;
    let list = |all: &[Channel], built: &dyn Fn(&str) -> bool| -> Value {
        let one = |own: &Channel| {
            let value = run.value(&own.name, Some(&own.unit)).ok();
            let value = value.filter(|value| value.is_finite());
            json!({"name": own.name, "unit": own.unit, "value": value, "built": built(&own.name)})
        };
        all.iter().map(one).collect()
    };
    let inputs = compiled.inputs();
    let mut variables = compiled.variables();
    variables.retain(|own| inputs.iter().all(|input| input.name != own.name));
    Ok(json!({
        "ok": true,
        "name": model.name(),
        "parameters": list(&channels, &is_built),
        "inputs": list(&inputs, &|_| false),
        "variables": reply::columns(&variables, |_| None)
    }))
}
