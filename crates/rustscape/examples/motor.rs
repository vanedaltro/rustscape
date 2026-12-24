//! The example of the front page: a DC motor that drives a fan.

use rustscape::session::{CompileOptions, Error, Options, Project};

/// Runs it.
pub fn main() -> Result<(), Error> {
    let project = Project::open("docs/examples/motor.scape")?;
    let model = project.model(None, &[("supply", "24 V")])?;
    let motor = model.compile(&CompileOptions::default())?;

    let mut run = motor.simulate(&Options::until(0.5))?;
    run.run()?;

    let speed = run.value("rotor.w", Some("rad/s"))?;
    println!("{speed:.1} rad/s");
    assert!((speed - 470.6).abs() < 0.05);
    Ok(())
}
