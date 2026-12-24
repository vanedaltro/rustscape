//! Programs in Verilog-A as projects.

use std::sync::Arc;

use rustscape::analysis::Design;
use rustscape::realtime::{Initial, Settings, Stepper, prepare};
use rustscape::session::{
    CompileOptions, ExportOptions, Options, Project, SweepOptions, UnitOptions,
};
use rustscape::solver::Progress;

use crate::{Directory, close, fails};

const RC: &str = "`include \"disciplines.vams\"
`include \"parts.va\"
module rc;
  electrical a, b, gnd; ground gnd;
  parameter real step = 1;
  parameter real level = 2;
  analog begin
    V(a, gnd) <+ $abstime > 1m ? level + step : level;
    @(initial_step) $display(\"starts at %g V\", level);
    @(final_step) $strobe(\"ends\");
  end
  resistor r1(a, b);
  analog I(b, gnd) <+ 1u * ddt(V(b, gnd));
endmodule
";

const PARTS: &str = "module resistor(p, n);
  inout p, n; electrical p, n;
  parameter real r = 1k from (0:inf);
  analog I(p, n) <+ V(p, n) / r;
endmodule
";

fn files(name: &str) -> Directory {
    let here = Directory::new(name);
    here.write("rc.va", RC);
    here.write("library/parts.va", PARTS);
    here
}

/// A unit would begin elsewhere than the program.
#[test]
fn a_program_alone_is_no_unit() {
    let here = files("program-unit");
    let mut project = Project::open(here.0.join("rc.va")).unwrap();
    project.add_library(here.0.join("library")).unwrap();
    let error = project.add_unit("engine.fmu", None, UnitOptions::default()).unwrap_err();
    assert_eq!(error.code(), "invalid-request");
    let model = project.model(None, &[]).unwrap();
    assert_eq!(model.outputs(), Vec::<String>::new());
    let error = model.export_unit(&ExportOptions::default()).unwrap_err();
    assert_eq!(error.code(), "not-exportable");
}

#[test]
fn a_program_is_a_project() {
    let here = files("program");
    let mut project = Project::open(here.0.join("rc.va")).unwrap();
    assert_eq!(project.model(None, &[]).unwrap_err().code(), "unknown-file");
    project.add_library(here.0.join("library")).unwrap();
    assert_eq!(project.components(), ["rc", "resistor"]);
    assert!(project.check().is_empty(), "{:?}", project.check());
    let model = project.model(None, &[("r1.r", "2k")]).unwrap();
    assert_eq!(model.name(), "rc");
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    assert_eq!(compiled.check().unwrap(), []);
    let mut run = compiled.simulate(&Options::until(3e-3)).unwrap();
    // It begins at its operating point, not with an empty capacitor.
    run.start().unwrap();
    close(run.value("b.V", None).unwrap(), 2.0, 1e-9);
    assert_eq!(run.run().unwrap(), Progress::Reached);
    let expected = 3.0 - (-1.0_f64).exp();
    close(run.value("b.V", None).unwrap(), expected, 1e-4);
    run.finish().unwrap();
    let written: Vec<String> = run.take_messages().into_iter().map(|own| own.text).collect();
    assert_eq!(written.concat(), "starts at 2 V\nends\n");
    assert_eq!(run.take_messages(), []);

    // The runs of an analysis begin there, too.
    let run = compiled.simulate(&Options::until(0.5e-3)).unwrap();
    let design = Design::grid(&[]);
    let read = |own: &mut rustscape::session::Simulation| {
        own.run()?;
        own.value("b.V", None)
    };
    let samples = run.sweep_with(&design, &SweepOptions::default(), read).unwrap();
    assert_eq!(samples.len(), 1);
    for sample in &samples {
        close(*sample.done().unwrap(), 2.0, 1e-9);
    }

    let error = project.model(None, &[("r1.r", "0")]).unwrap_err();
    assert_eq!(error.code(), "parameter-range");
}

#[test]
fn a_program_can_end_and_pause_a_run() {
    let here = Directory::new("ends");
    let text = "`include \"disciplines.vams\"
module clock; electrical a; real n;
  analog begin
    @(timer(1m)) begin n = 1; $stop; end
    @(timer(2m)) begin n = 2; $finish; end
    V(a) <+ n;
  end
endmodule
";
    here.write("clock.va", text);
    let model = Project::open(here.0.join("clock.va")).unwrap().model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options::until(5e-3)).unwrap();
    assert_eq!(run.run().unwrap(), Progress::Paused);
    close(run.time(), 1e-3, 1e-12);
    assert_eq!(run.run().unwrap(), Progress::Finished);
    close(run.time(), 2e-3, 1e-12);
    assert_eq!(run.run().unwrap(), Progress::Finished);
}

#[test]
fn modules_are_parts_of_a_project() {
    let here = files("modules");
    let parts = here.0.join("library/parts.va");
    here.write("library/parts.va", &format!("`include \"disciplines.vams\"\n{PARTS}"));
    let bench = "component bench
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
    r = resistor(r = 2000);
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, r.p);
    connect(s.n, r.n, g.V);
  end
end
";
    let mut project = Project::from_text("bench.scape", bench);
    assert!(project.model(None, &[]).is_err());
    project.add_verilog(&parts).unwrap();
    let compiled = project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&Options::until(1e-3)).unwrap();
    run.run().unwrap();
    close(run.value("s.i", Some("mA")).unwrap(), -3.0, 1e-9);

    fails(project.add_verilog(here.0.join("missing.va")), "unreadable", "cannot open");
    fails(project.add_verilog(here.0.join("library")), "unreadable", "end in `.va`");
    // A program does not mix with other files.
    fails(project.add_path(&parts), "invalid-request", "project of its own");
    let mut program = Project::open(&parts).unwrap();
    fails(program.add_path(here.0.join("library")), "invalid-request", "project of its own");
    fails(program.add_verilog(&parts), "invalid-request", "project of its own");
}

/// What only small signals, the search for a solution or the kind of analysis
/// need does not keep a program from running at a fixed cost.
#[test]
fn a_program_runs_at_a_fixed_cost() {
    let text = "`include \"disciplines.vams\"
module filter;
  electrical a, b, gnd; ground gnd;
  real x;
  analog function real step;
    input new, old; real new, old;
    step = new > old + 1 ? old + 1 : new;
  endfunction
  analog begin
    V(a, gnd) <+ 2 + (analysis(\"tran\") ? $abstime * 1k : 0) + ac_stim(\"ac\", 1);
    x = $limit(V(b, gnd), step);
    I(a, b) <+ V(a, b) / 1k + white_noise(1e-20, \"thermal\");
    I(b, gnd) <+ 1u * ddt(V(b, gnd)) + 1u * x;
  end
endmodule
";
    let here = Directory::new("fixed");
    here.write("filter.va", text);
    let model = Project::open(here.0.join("filter.va")).unwrap().model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-9, atol: 1e-12, ..Options::until(4e-3) };
    let mut run = compiled.simulate(&options).unwrap();
    run.run().unwrap();
    let initial = Initial { start: compiled.start().clone(), ..Initial::default() };
    let plan = prepare(compiled.inner(), &Settings::new(1e-6), &initial).unwrap();
    let mut stepper = Stepper::new(Arc::new(plan));
    close(stepper.value("b.V").unwrap(), 2.0 / 1.001, 1e-9);
    for _ in 0..4000 {
        stepper.step();
    }
    let expected = run.value("b.V", None).unwrap();
    close(stepper.value("b.V").unwrap(), expected, 1e-3);
}

#[test]
fn what_needs_variable_steps_is_refused() {
    let here = Directory::new("refused");
    for (statement, words) in [
        ("@(cross(V(a) - 0.5)) x = 1;", "an event at the moment of a crossing"),
        ("@(timer(1m)) x = 1;", "an event at given times"),
        ("@(final_step) $display(\"done\");", "an event at the end"),
        ("$bound_step(1u);", "a bound of the step"),
        ("x = zi_nd(V(a), '{1}, '{1, 0.5}, 1m);", "an event at given times"),
        ("x = transition(V(a) > 0.5 ? 1 : 0, 0, 1u);", "the signal with ramps"),
        ("x = $rdist_uniform(seed, 0, V(a));", "a random number"),
    ] {
        let text = format!(
            "`include \"disciplines.vams\"
module wrong(a); inout a; electrical a, c; real x; integer seed;
  analog begin
    {statement}
    I(a) <+ V(a) + 1 - $abstime + x;
  end
endmodule
"
        );
        here.write("wrong.va", &text);
        let model = Project::open(here.0.join("wrong.va")).unwrap().model(None, &[]).unwrap();
        let compiled = model.compile(&CompileOptions::default()).unwrap();
        let initial = Initial { start: compiled.start().clone(), ..Initial::default() };
        let errors = prepare(compiled.inner(), &Settings::new(1e-5), &initial).unwrap_err();
        let error = compiled.explain(errors);
        assert_eq!(error.code(), "no-fixed-cost", "{statement}: {error}");
        assert!(error.to_string().contains(words), "{statement}: {error}");
        assert!(error.to_string().contains("wrong.va:"), "{statement}: {error}");
    }
}
