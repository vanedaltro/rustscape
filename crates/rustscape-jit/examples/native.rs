//! Runs a model with native code and says what that took.

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::Diagnostic;
use rustscape_jit::Jit;
use rustscape_lang::model::Project;
use rustscape_solve::{Settings, Simulator};

const PENDULUM: &str = "
component pendulum
  variables
    a = {value = {1, 'rad'}, priority = priority.high};
    w = {value = {0, 'rad/s'}, priority = priority.high};
  end
  equations
    der(a) == w;
    der(w) == -{9.81, 'm/s^2'}/{1, 'm'}*sin(a)*{1, 'rad'} - {0.1, '1/s'}*w;
  end
end";

fn main() -> Result<(), Vec<Diagnostic>> {
    let model = Project::new().source("pendulum.scape", PENDULUM).model("pendulum", &[])?;
    let model = Arc::new(compile(&model, &Options::default())?);
    let mut run = Simulator::new(model, Settings::default())?;
    run.set_accelerator(Arc::new(Jit::new()));
    run.advance(10.0)?;
    println!("a = {:?} rad after 10 s", run.value("a"));
    let account = run.acceleration();
    println!(
        "{} programs with {} steps became {} bytes of native code in {:?}",
        account.programs, account.cost.steps, account.cost.bytes, account.cost.time
    );
    println!("{} programs run as bytecode", account.refused);
    for note in run.warnings() {
        println!("{note}");
    }
    Ok(())
}
