//! Faults: runs, calls, studies, and what works together with them.

use std::sync::Arc;

use rustscape::analysis::Design;
use rustscape::codegen_c::{self, generate_model};
use rustscape::realtime::{self, Initial, Stepper, prepare};
use rustscape::results::ExportUnits;
use rustscape::session::{
    CompileOptions, CompiledModel, ExportOptions, FaultStudy, FaultTable, Format, Model, Options,
    Phasor, Project, SweepOptions,
};

use crate::{close, precise};

const BULB: &str = "component bulb < foundation.electrical.branch
% A lamp
  parameters
    R = {4, 'Ohm'}; % Resistance
  end
  intermediates (Access = private, Energy = stored)
    nothing = {0, 'J'};
  end
  intermediates (Access = private, Energy = lost)
    heat = v*i;
  end
  equations
    law : v == i*R;
  end
  faults
    fault burnt % The filament breaks
      parameters
        leakage = {1, 'uS'}; % What still conducts
      end
      equations
        law : i == leakage*v;
      end
    end
    fault drift % The resistance moves away
      parameters
        factor = 2; % How far
      end
      changes
        R = R*(1 + (factor - 1)*severity);
      end
    end
    fault stuck % The current keeps its value
      equations
        law : i == frozen(i);
      end
    end
  end
end";

/// 12 V, 10 mH and 4 Ohm with 3 A at the start, which is the current at rest.
const LOOP: &str = "component loop
  outputs
    current = {0, 'mA'}; % Through the lamp
  end
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    coil = foundation.electrical.elements.inductor(l = {10, 'mH'}, i_L = {3, 'A'});
    lamp = bulb;
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, coil.p);
    connect(coil.n, lamp.p);
    connect(lamp.n, s.n, g.V);
  end
  equations
    current == lamp.i;
  end
end";

fn project() -> Project {
    let mut project = Project::from_text("loop.scape", LOOP);
    project.add_text("bulb.scape", BULB);
    project
}

fn model(faults: &[&str]) -> Model {
    project().model_with_faults(Some("loop"), &[], faults).unwrap_or_else(|e| panic!("{e}"))
}

fn compiled(faults: &[&str]) -> CompiledModel {
    model(faults).compile(&CompileOptions::default()).unwrap_or_else(|e| panic!("{e}"))
}

fn csv(compiled: &CompiledModel) -> Vec<u8> {
    let mut run = compiled.simulate(&Options::until(5e-3)).unwrap();
    run.set("s.v0", 6.0, None).unwrap_err();
    run.run().unwrap();
    let mut text = Vec::new();
    run.results().write(&mut text, Format::Csv, ExportUnits::Si).unwrap();
    text
}

#[test]
fn a_model_without_a_chosen_fault_is_the_same() {
    let start = BULB.find("  faults\n").unwrap();
    let plain = format!("{}end", &BULB[..start]).replace("law : ", "      ");
    let mut without = Project::from_text("loop.scape", LOOP);
    without.add_text("bulb.scape", plain);
    let (before, after) = (without.model(Some("loop"), &[]).unwrap(), model(&[]));
    let bytes = |model: &Model| serde_json::to_vec(model.equations()).unwrap();
    assert!(bytes(&before) == bytes(&after));
    // The coil of the library has faults of its own.
    assert_eq!((before.stated_faults().len(), after.stated_faults().len()), (2, 5));
    let before = before.compile(&CompileOptions::default()).unwrap();
    assert_eq!(csv(&before), csv(&compiled(&[])));
}

#[test]
fn faults_are_listed_with_what_they_do() {
    let faults = model(&[]).stated_faults();
    let names: Vec<_> = faults.iter().map(|own| own.name.as_str()).collect();
    assert_eq!(names, ["coil.open", "coil.shorted", "lamp.burnt", "lamp.drift", "lamp.stuck"]);
    let faults = &faults[2..];
    assert_eq!(faults[0].description, "The filament breaks");
    let parameter = ("leakage".into(), "{1, 'uS'}".into(), "What still conducts".into());
    assert_eq!(faults[0].parameters, [parameter]);
    assert!(faults[1].grows && !faults[0].grows);
}

#[test]
fn calls_begin_and_end_a_fault() {
    let compiled = compiled(&["lamp.drift(from = call) + touch(lamp.p, lamp.n, from = 1 s)"]);
    let options = Options { record: vec!["coil.i".into()], ..precise(3e-3) };
    let mut run = compiled.simulate(&options).unwrap();
    run.advance_to(1e-3).unwrap();
    run.start_fault("lamp.drift").unwrap();
    run.advance_to(2e-3).unwrap();
    run.end_fault(" lamp.drift ").unwrap();
    run.run().unwrap();
    let middle = 1.5 + 1.5 * (-0.8_f64).exp();
    close(run.value("coil.i", None).unwrap(), 3.0 + (middle - 3.0) * (-0.4_f64).exp(), 1e-7);
    // The begin and the end are known, whatever was recorded.
    let changes = run.fault_changes();
    let found: Vec<_> = changes.iter().map(|own| (own.time, own.began)).collect();
    assert_eq!(found, [(1e-3, true), (2e-3, false)]);

    // It can be called again.
    let mut run = compiled.simulate(&options).unwrap();
    for time in [1e-3, 2e-3, 2.5e-3] {
        run.advance_to(time).unwrap();
        run.start_fault("lamp.drift").unwrap();
        run.advance_by(0.25e-3).unwrap();
        run.end_fault("lamp.drift").unwrap();
    }
    run.run().unwrap();
    let starts = run.fault_changes().iter().filter(|own| own.began).count();
    assert_eq!((starts, run.fault_changes().len()), (3, 6));

    let unknown = run.start_fault("lamp.burnt").unwrap_err();
    assert_eq!(unknown.code(), "unknown-fault");
    let itself = run.start_fault("touch(lamp.p, lamp.n)").unwrap_err();
    assert_eq!(itself.code(), "invalid-request");
    assert!(itself.help().unwrap().contains("from = call"), "{itself}");
}

fn study(cases: &[&str], outputs: &[&str]) -> FaultStudy {
    let texts = |list: &[&str]| list.iter().map(|text| (*text).to_owned()).collect();
    FaultStudy {
        component: Some("loop".into()),
        cases: texts(cases),
        outputs: texts(outputs),
        run: precise(2e-3),
        ..FaultStudy::default()
    }
}

/// A source of current in the place of the lamp cannot work against the coil if
/// it asks for another current, and the solver has to give up at a division by
/// zero: the fault `broken` makes one.
const WEAK: &str = "    fault broken % It has no value
      equations
        law : v == i*R + {1, 'V'}*sqrt(-1 - i/{1, 'A'}*0);
      end
    end\n";

fn weak() -> Project {
    let bulb = BULB.replace("    fault stuck", &format!("{WEAK}    fault stuck"));
    let mut project = Project::from_text("loop.scape", LOOP);
    project.add_text("bulb.scape", bulb);
    project
}

#[test]
fn a_study_compares_faults_with_the_healthy_model() {
    let cases = [
        "lamp.drift(from = 1 ms)",
        "touch(lamp.p, lamp.n, from = 1 ms, resistance = 0.5 Ohm)",
        "lamp.broken(from = 1 ms)",
        "open(lamp.p, from = 1 ms, until = 1.5 ms)",
        "lamp.drift(from = 5 ms)",
    ];
    let mut wanted = study(&cases, &["coil.i", "max(coil.i)", "min(lamp.v)"]);
    let table = weak().fault_study(&wanted).unwrap();
    assert_eq!(table.cases.len(), 6);
    let values = |case: usize| table.cases[case].values().unwrap();
    close(values(0)[0], 3.0, 1e-9);
    close(values(1)[0], 1.5 + 1.5 * (-0.8_f64).exp(), 1e-7);
    // 4 Ohm and 0.5 Ohm next to each other.
    let total = 2.0 / 4.5;
    let rest = 12.0 / total;
    let shorted = rest + (3.0 - rest) * (-total * 0.1_f64).exp();
    close(values(2)[0], shorted, 1e-6);
    close(values(2)[1], shorted, 1e-6);
    close(values(1)[1], 3.0, 1e-9);
    // The wire is a contact of 1 mOhm after the fault.
    let again = 12.0 / 4.001 * (1.0 - (-0.4001 * 0.5_f64).exp());
    close(values(4)[0], again, 1e-6);
    assert_eq!(values(5), values(0));
    assert_eq!((table.cases[5].began(), table.cases[5].ended()), (None, None));
    close(table.cases[4].ended().unwrap(), 1.5e-3, 1e-10);

    // The one that failed says why and names the fault.
    let failed = &table.cases[3];
    assert_eq!((failed.status(), failed.values()), ("failed", None));
    let error = failed.error().unwrap();
    assert!(error.to_string().contains("lamp.broken"), "{error}");
    // The time of an error is that of the last good step.
    assert!(error.time().unwrap() < 1e-3 && error.message().contains("at 0.00100000"), "{error}");

    // Any number of threads gives the same table.
    let all =
        |table: &FaultTable| [table.to_csv(ExportUnits::Declared), table.to_json(ExportUnits::Si)];
    let expected = all(&table);
    for threads in [1, 3, 16] {
        wanted.sweep = SweepOptions { threads, ..SweepOptions::default() };
        assert_eq!(all(&weak().fault_study(&wanted).unwrap()), expected);
    }
    let lines: Vec<&str> = expected[0].lines().collect();
    assert_eq!(
        lines[0],
        "fault,began [s],ended [s],status,coil.i [A],max(coil.i) [A],min(lamp.v) [V],reason"
    );
    assert!(lines[1].starts_with(",,,done,3.0"), "{}", lines[1]);
    assert!(lines[4].starts_with("lamp.broken(from = 1 ms),") && lines[4].contains(",failed,,,,"));
    assert!(lines[3].starts_with("\"touch(lamp.p, lamp.n"), "{}", lines[3]);
    let json: serde_json::Value = serde_json::from_str(&expected[1]).unwrap();
    assert_eq!(json["cases"][3]["status"], "failed");
    assert_eq!(json["cases"][4]["changes"][1]["change"], "ended");
    assert_eq!(json["cases"][1]["values"][0].as_f64(), Some(values(1)[0]));
    let text = table.to_text(ExportUnits::Declared);
    assert!(text.contains("(none)") && text.contains("lamp.broken(from = 1 ms) failed: ["));
}

#[test]
fn a_study_without_cases_tries_every_stated_fault() {
    let mut wanted = study(&[], &[]);
    wanted.sweep.keep = true;
    let table = project().fault_study(&wanted).unwrap();
    let names: Vec<_> = table.cases.iter().map(|own| own.faults.as_str()).collect();
    assert_eq!(names, ["", "coil.open", "coil.shorted", "lamp.burnt", "lamp.drift", "lamp.stuck"]);
    // The declared output, in its own unit where that is wanted.
    assert_eq!((table.outputs[0].name.as_str(), &*table.outputs[0].unit), ("current", "mA"));
    let line = table.to_csv(ExportUnits::Declared);
    assert!(line.lines().nth(1).unwrap().starts_with(",,,done,3000"), "{line}");
    assert!(table.cases[4].results.as_ref().unwrap().column("lamp.v").is_ok());
}

#[test]
fn extremes_do_not_depend_on_what_is_recorded() {
    // The contact raises the current, and the time after it lowers it again.
    let cases = ["touch(lamp.p, lamp.n, from = 0.5 ms, until = 1 ms)"];
    let wanted = study(&cases, &["max(coil.i)"]);
    let value = |study: &FaultStudy| {
        let table = project().fault_study(study).unwrap();
        table.cases[1].values().unwrap_or_else(|| panic!("{}", table.to_text(ExportUnits::Si)))[0]
    };
    // 4 Ohm next to 1 mOhm, for 0.5 ms from 3 A.
    let total = 4.0 * 1e-3 / 4.001;
    let peak = 12.0 / total + (3.0 - 12.0 / total) * (-total * 0.05_f64).exp();
    close(value(&wanted), peak, 1e-6);
    // Without its results, a study looks at every step, whatever the interval.
    let mut rare = wanted.clone();
    rare.run.interval = Some(2e-3);
    rare.run.events = false;
    close(value(&rare), peak, 1e-6);
    // With them, it records what it compares besides what is wanted.
    let mut kept = wanted;
    kept.sweep.keep = true;
    kept.run.record = vec!["lamp.v".into()];
    close(value(&kept), peak, 1e-6);
}

#[test]
fn mistakes_in_a_study_stop_it() {
    let code = |cases: &[&str], outputs: &[&str]| {
        project().fault_study(&study(cases, outputs)).unwrap_err().code().to_owned()
    };
    let good = "lamp.drift";
    assert_eq!(code(&[good, "lamp.dirft", "coil.x"], &["coil.i"]), "unknown-fault");
    assert_eq!(code(&[good], &["coil.j"]), "unknown-name");
    assert_eq!(code(&["lamp.drift(from = call)"], &["coil.i"]), "invalid-fault");
    assert_eq!(code(&[good, " "], &["coil.i"]), "invalid-fault");
    // The first mistake is reported, not the one that was found first.
    for _ in 0..20 {
        let mut wanted = study(&[good, good, "lamp.dirft", "coil.x"], &["coil.i"]);
        wanted.sweep.threads = 4;
        let error = project().fault_study(&wanted).unwrap_err();
        assert!(error.message().contains("dirft"), "{error}");
    }
}

#[test]
fn an_error_of_a_run_names_the_active_faults() {
    let project = weak();
    let faults = ["lamp.broken", "open(coil.p, from = 1 s)"];
    let model = project.model_with_faults(Some("loop"), &[], &faults).unwrap();
    let mut run =
        model.compile(&CompileOptions::default()).unwrap().simulate(&precise(1e-3)).unwrap();
    let error = run.run().unwrap_err().to_string();
    assert!(error.contains("fault `lamp.broken`"), "{error}");

    let faults = ["lamp.drift(from = 0.1 ms)", "lamp.broken(from = 0.5 ms)"];
    let model = project.model_with_faults(Some("loop"), &[], &faults).unwrap();
    let mut run =
        model.compile(&CompileOptions::default()).unwrap().simulate(&precise(1e-3)).unwrap();
    let error = run.run().unwrap_err().to_string();
    let line = |name: &str| error.lines().find(|line| line.contains(name)).unwrap();
    assert!(line("fault `lamp.drift`").contains("active since 1e-4 s"), "{error}");
    assert!(line("fault `lamp.broken`").contains("had not begun"), "{error}");
}

#[test]
fn faults_pass_the_energy_audit() {
    let faults = [
        "lamp.drift(from = 1 ms, growth = 1 ms)",
        "lamp.burnt(from = 1 ms, leakage = 0.01 S)",
        "lamp.stuck(from = 1 ms)",
        "open(lamp.p, from = 1 ms, leakage = 0.01 S)",
        "open(lamp.p, from = 1 ms, until = 2 ms)",
        "touch(lamp.p, lamp.n, from = 1 ms, until = 2 ms)",
        "open(g.V, from = 1 ms)",
        "lamp.drift(from = 1 ms) + open(coil.n, from = 2 ms) + touch(s.p, lamp.p, from = 2.5 ms)",
    ];
    for fault in faults {
        let options = Options { energy: true, ..precise(3e-3) };
        let mut run = compiled(&[fault]).simulate(&options).unwrap();
        run.run().unwrap_or_else(|e| panic!("{fault}: {e}"));
        let report = run.energy().unwrap();
        let total = report.total();
        let scale = total.supplied.abs().max(total.dissipated.abs());
        assert!(report.imbalance().abs() <= 1e-6 * scale, "{fault}\n{report}");
        assert!(total.unresolved.abs() <= 1e-6 * scale, "{fault}\n{report}");
        for own in &report.accounts {
            assert!(own.resolved && own.dissipated >= -1e-9 * scale, "{fault}\n{report}");
        }
    }
}

#[test]
fn a_snapshot_goes_back_before_a_fault() {
    let compiled = compiled(&["lamp.stuck(from = 1 ms, until = 2 ms)"]);
    let mut run = compiled.simulate(&precise(3e-3)).unwrap();
    run.advance_to(0.5e-3).unwrap();
    let before = run.snapshot();
    run.advance_to(1.5e-3).unwrap();
    let during = run.snapshot();
    run.run().unwrap();
    let (end, changes) = (run.value("coil.i", None).unwrap(), run.fault_changes());
    for snapshot in [&during, &before] {
        run.restore(snapshot).unwrap();
        // The same stops give the same steps.
        run.advance_to(1.5e-3).unwrap();
        run.run().unwrap();
        assert_eq!(run.value("coil.i", None).unwrap().to_bits(), end.to_bits());
        assert_eq!(run.fault_changes(), changes);
    }
}

#[test]
fn sensitivities_and_sweeps_know_the_numbers_of_a_fault() {
    let names = ["lamp.R", "lamp.drift.factor", "lamp.drift.from"];
    let compiled =
        model(&["lamp.drift(from = 1 ms)"]).compile(&CompileOptions::adjustable(&names)).unwrap();
    let run = compiled.simulate(&precise(2e-3)).unwrap();
    // i = 12/(R k) + (3 - 12/(R k)) exp(-R k (t - t0)/L) from t0 on, but with
    // another R the current also leaves 3 A before.
    let current = |r: f64, k: f64, t0: f64| {
        let first = 12.0 / r + (3.0 - 12.0 / r) * (-r * t0 / 0.01).exp();
        12.0 / (r * k) + (first - 12.0 / (r * k)) * (-r * k * (2e-3 - t0) / 0.01).exp()
    };
    let found = run.sensitivities(&["coil.i"], &names, &[2e-3]).unwrap();
    let slope = |change: [f64; 3]| {
        let at = |sign: f64| {
            current(4.0 + sign * change[0], 2.0 + sign * change[1], 1e-3 + sign * change[2])
        };
        (at(1.0) - at(-1.0)) / (2.0 * change.iter().sum::<f64>())
    };
    close(found.of("coil.i", names[0]).unwrap()[0], slope([1e-4, 0.0, 0.0]), 1e-5);
    close(found.of("coil.i", names[1]).unwrap()[0], slope([0.0, 1e-4, 0.0]), 1e-5);
    let expected = slope([0.0, 0.0, 1e-7]);
    close(found.of("coil.i", names[2]).unwrap()[0], expected, 1e-4 * expected.abs());

    let design = Design::grid(&[("lamp.drift.from", &[0.5e-3, 1.5e-3])]);
    let samples = run.sweep(&design, &["coil.i"], &SweepOptions::default()).unwrap();
    for (sample, time) in samples.iter().zip([0.5e-3, 1.5e-3]) {
        close(sample.done().unwrap().outputs[0], current(4.0, 2.0, time), 1e-6);
    }
}

#[test]
fn points_at_rest_have_the_faults_of_the_start() {
    // At time zero, only the first fault has begun.
    let compiled = compiled(&["lamp.drift", "open(coil.p, from = 1 ms)"]);
    let run = compiled.simulate(&precise(2e-3)).unwrap();
    let point = run.operating_point().unwrap();
    close(point.simulation.value("coil.i", None).unwrap(), 1.5, 1e-9);
}

#[test]
fn steps_of_fixed_length_have_faults() {
    let compiled =
        compiled(&["lamp.drift(from = 1 ms, growth = 1 ms) + open(coil.p, from = 3 ms)"]);
    let settings = realtime::Settings::new(1e-6);
    let plan = prepare(compiled.inner(), &settings, &Initial::default()).unwrap();
    let mut fixed = Stepper::new(Arc::new(plan));
    let mut run = compiled.simulate(&precise(4e-3)).unwrap();
    for part in 1..=8_u32 {
        for _ in 0..500 {
            assert!(fixed.step().is_good());
        }
        run.advance_to(f64::from(part) * 0.5e-3).unwrap();
        let exact = run.value("coil.i", None).unwrap();
        // At 3 ms the wire opens, and the step there is not finished.
        if part != 6 {
            close(fixed.value("coil.i").unwrap(), exact, 1e-3);
        }
    }
    let options = codegen_c::Options::default();
    let code = generate_model(compiled.inner(), &settings, &Initial::default(), &options).unwrap();
    assert!(code.source.contains("open(coil.p)") || code.header.contains("open"), "names");
}

#[test]
fn an_exported_unit_contains_its_faults() {
    // A file that looks like the runtime for a system.
    let path = std::env::temp_dir().join(format!("rustscape-faults-{}.so", std::process::id()));
    let mut library = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0".to_vec();
    library.extend([62, 0]);
    library.extend(rustscape::fmi::RUNTIME_MARK.as_bytes());
    std::fs::write(&path, library).unwrap();
    let model = model(&["lamp.drift(from = call)", "touch(lamp.p, lamp.n, from = 1 ms)"]);
    let options = ExportOptions { runtimes: vec![path.clone()], ..ExportOptions::default() };
    let unit = model.export_unit(&options);
    std::fs::remove_file(path).unwrap();
    let unit = unit.unwrap_or_else(|error| panic!("{error}"));
    assert!(unit.co_simulation);
}

/// The lamp as a module of Verilog-A, and as a subcircuit of a netlist.
#[test]
fn wires_at_parts_in_other_languages_open() {
    let place = std::env::temp_dir().join(format!("rustscape-faults-{}", std::process::id()));
    std::fs::create_dir_all(&place).unwrap();
    let module = "`include \"disciplines.vams\"
module ohm(p, n); inout p, n; electrical p, n; parameter real r = 4;
analog V(p, n) <+ r*I(p, n); endmodule\n";
    std::fs::write(place.join("ohm.va"), module).unwrap();
    std::fs::write(place.join("part.cir"), "* part\n.subckt load a b\nR1 a b 4\n.ends\n").unwrap();
    for (part, node) in [("ohm", "p"), ("part.load", "a")] {
        let text = LOOP
            .replace("bulb;", &format!("{part};"))
            .replace("lamp.p", &format!("lamp.{node}"))
            .replace("lamp.n", if node == "p" { "lamp.n" } else { "lamp.b" })
            .replace("lamp.i;", "coil.i;");
        let mut project = Project::from_text("loop.scape", &text);
        project.add_verilog(place.join("ohm.va")).unwrap();
        project.add_library(&place).unwrap();
        let fault = format!("open(lamp.{node}, from = coil.i > {{2, 'A'}}, leakage = 0.01 S)");
        let model = project
            .model_with_faults(Some("loop"), &[("coil.i_L", "0 A")], &[&fault])
            .unwrap_or_else(|e| panic!("{part}: {e}"));
        let compiled = model.compile(&CompileOptions::default()).unwrap();
        let mut run = compiled.simulate(&precise(4e-3)).unwrap();
        run.run().unwrap_or_else(|e| panic!("{part}: {e}"));
        let start = 3.0_f64.ln() / 400.0;
        close(run.fault_changes()[0].time, start, 1e-8);
        let rest = 12.0 / 104.0;
        let end = rest + (2.0 - rest) * (-(4e-3 - start) * 104.0 / 0.01).exp();
        close(run.value("coil.i", None).unwrap(), end, 1e-6);
        // Such a part states no faults itself.
        let error = project.model_with_faults(Some("loop"), &[], &["lamp.worn"]).unwrap_err();
        assert_eq!(error.code(), "unknown-fault", "{error}");
    }
    // Alone, a program in Verilog-A has none at all.
    let project = Project::open(place.join("ohm.va")).unwrap();
    let error = project.model_with_faults(None, &[], &["open(p)"]).unwrap_err();
    assert_eq!(error.code(), "invalid-request");
    std::fs::remove_dir_all(place).unwrap();
}

#[test]
fn amplitudes_change_with_a_fault() {
    let mains = LOOP
        .replace(
            "dc_voltage(v0 = {12, 'V'})",
            "ac_voltage(amp = {12, 'V'}, frequency = {50, 'Hz'})",
        )
        .replace("i_L = {3, 'A'}", "i_L = {0, 'A'}");
    let mut project = Project::from_text("loop.scape", &mains);
    project.add_text("bulb.scape", BULB);
    let faults = ["lamp.drift(from = 0.5 s)"];
    let model = project.model_with_faults(Some("loop"), &[], &faults).unwrap();
    let phasor = Some(Phasor { frequency: 50.0, rotating: Vec::new() });
    let compiled = model.compile(&CompileOptions { phasor, ..CompileOptions::default() }).unwrap();
    let mut run = compiled.simulate(&precise(1.0)).unwrap();
    run.run().unwrap();
    let reactance = 2.0 * std::f64::consts::PI * 50.0 * 0.01;
    let amplitudes = run.results().amplitude("coil.i", None).unwrap();
    close(*amplitudes.last().unwrap(), 12.0 / 8.0_f64.hypot(reactance), 1e-6);
    close(run.fault_changes()[0].time, 0.5, 1e-10);

    // The current itself has no moment at which it crosses something.
    let faults = ["lamp.drift(from = coil.i > {1, 'A'})"];
    let model = project.model_with_faults(Some("loop"), &[], &faults).unwrap();
    let phasor = Some(Phasor { frequency: 50.0, rotating: Vec::new() });
    let options = CompileOptions { phasor, ..CompileOptions::default() };
    let error = model.compile(&options).unwrap_err();
    assert_eq!(error.code(), "phasor-switching", "{error}");
    assert!(error.to_string().contains("this fault is chosen"), "{error}");
}

/// A source of 9 A with a diode, and a resistance to the outside that jumps. Without
/// states, only the equations say where the voltage goes.
const LIT: &str = "component lit < foundation.electrical.branch
  parameters
    R = {5, 'mOhm'};
  end
  outputs
    power = {0, 'W'};
  end
  variables
    u = {0.4, 'V'};
  end
  equations
    v == u + R*i;
    -i == {9, 'A'} - {5e-11, 'A'}*(exp(u/{0.0244, 'V'}) - 1) - u/{3, 'Ohm'};
    power == -v*i;
  end
  faults
    fault loose
      parameters
        resistance = {1, 'Ohm'};
      end
      changes
        R = resistance;
      end
    end
  end
end";

#[test]
fn an_abrupt_change_without_states_finds_the_solution() {
    let mut project = Project::from_text(
        "bench.scape",
        "component bench
          components
            x = lit;
            r = foundation.electrical.elements.resistor(R = {0.05, 'Ohm'});
            g = foundation.electrical.elements.reference;
          end
          connections
            connect(x.p, r.p);
            connect(x.n, r.n, g.V);
          end
        end",
    );
    project.add_text("lit.scape", LIT);
    for resistance in [0.02, 0.1, 0.5, 1.0, 100.0, 1e3, 1e5, 1e6] {
        // The current that leaves falls with u, and u rises with it: halve the interval.
        let left =
            |u: f64| 9.0 - 5e-11 * ((u / 0.0244).exp() - 1.0) - u / 3.0 - u / (resistance + 0.05);
        let (mut low, mut high) = (0.0_f64, 1.0_f64);
        for _ in 0..60 {
            let middle = f64::midpoint(low, high);
            if left(middle) > 0.0 { low = middle } else { high = middle }
        }
        let fault = format!("x.loose(from = 1 s, resistance = {resistance} Ohm)");
        let model = project.model_with_faults(Some("bench"), &[], &[&fault]).unwrap();
        let mut run =
            model.compile(&CompileOptions::default()).unwrap().simulate(&precise(2.0)).unwrap();
        run.run().unwrap_or_else(|e| panic!("{resistance} Ohm: {e}"));
        close(run.value("x.u", None).unwrap(), low, 1e-8);
        close(run.value("r.i", None).unwrap(), low / (resistance + 0.05), 1e-6);
    }
}
