//! `rustscape explain`: says why a model does not start as wanted.

use rustscape::session::{Options, readable};

use crate::arguments::{Arguments, Command, Flag};
use crate::faults::FAULT;
use crate::report::print;
use crate::run::{compiled, fail};
use crate::{Outcome, Verdict, check};

pub const COMMAND: Command = Command {
    name: "explain",
    summary: "Explain why a model does not start from the wanted values.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::list("--set", "NAME=VALUE", "change a parameter or a start value, as for `run`"),
        FAULT,
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
        check::ROBOT,
        check::MESHES,
    ],
    notes: "\
PATH and COMPONENT are as for `rustscape run`. The command looks for the values
that a run starts from. If they are not the wanted ones, it names the initial
values that contradict each other and the equations and bounds that link them;
if there are none, it names the equations that cannot hold.

The explanation goes to standard output. The exit code is 1 if there is one.
Mistakes that prevent a run at all go to standard error, as in `run`.
docs/debugging.md has examples.

examples:
  rustscape explain bench.scape
  rustscape explain models pumps.gear --set \"gear.w=100 rad/s\"
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let Some(model) = compiled(arguments, Vec::new())? else { return Ok(Verdict::Bad) };
    let causes = match model.simulate(&Options::default()).and_then(|run| run.explain_start()) {
        Ok(causes) => causes,
        Err(error) => return Ok(fail(&error)),
    };
    if causes.is_empty() {
        print(&format!("`{}` starts from the wanted values\n", model.name()))?;
        return Ok(Verdict::Good);
    }
    let text: Vec<String> = causes.iter().map(|cause| readable(&cause.message) + "\n").collect();
    print(&text.join("\n"))?;
    Ok(Verdict::Bad)
}
