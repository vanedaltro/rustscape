//! The primitives of circuit simulators in programs. The expected values come
//! from closed forms.
#![allow(clippy::unwrap_used)]

use std::f64::consts::PI;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rustscape_compile::{Options, compile};
use rustscape_ir::{
    ComponentBuilder, Constant, ConstantKind, Diagnostic, Expr, ForeignParameter, ForeignPort,
    Guest, Host, Interface, Made, Model, Order, Origin, Severity,
};
use rustscape_solve::{Settings, Simulator, Start};
use rustscape_vams::{Conditions, MixedOptions, Project};

const HEAD: &str = "`include \"disciplines.vams\"\n`include \"constants.vams\"\n";

fn project(text: &str) -> Project {
    Project::new().source("circuit.va", format!("{HEAD}{text}"))
}

fn show(list: &[Diagnostic]) -> String {
    list.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
fn model(text: &str, conditions: Conditions) -> Model {
    let built = project(text).model_at("top", &[], &conditions);
    built.unwrap_or_else(|list| panic!("{}", show(&list)))
}

#[track_caller]
fn started(model: &Model) -> Simulator {
    let compiled = compile(model, &Options::default());
    let compiled = compiled.unwrap_or_else(|list| panic!("{}", show(&list)));
    let settings = Settings { relative_tolerance: 1e-9, ..Settings::default() };
    let mut run = Simulator::new(Arc::new(compiled), settings).unwrap();
    run.start(&Start::Targets).unwrap_or_else(|error| panic!("{}", show(&error)));
    run
}

#[track_caller]
fn run(text: &str) -> Simulator {
    started(&model(text, Conditions::default()))
}

#[track_caller]
fn close(run: &Simulator, name: &str, expected: f64, within: f64) {
    let value = run.value(name).unwrap_or_else(|| {
        let names: Vec<_> = run.model().model().variables.iter().map(|v| &v.name).collect();
        panic!("no `{name}` in {names:?}")
    });
    assert!((value - expected).abs() <= within, "{name} = {value}, not {expected}");
}

/// The potential at a time compared with a function of time.
#[track_caller]
fn follows(text: &str, name: &str, times: &[f64], expected: impl Fn(f64) -> f64, within: f64) {
    let mut run = run(text);
    for time in times {
        run.advance(*time).unwrap_or_else(|error| panic!("{}", show(&error)));
        let value = run.value(name).unwrap();
        let wanted = expected(*time);
        assert!((value - wanted).abs() <= within, "{name}({time}) = {value}, not {wanted}");
    }
}

#[track_caller]
fn failure(text: &str, code: &str) -> String {
    let list = project(text).parse().check();
    let text = show(&list);
    let found =
        list.iter().any(|own| own.severity == Severity::Error && own.code.as_deref() == Some(code));
    assert!(found, "no `{code}` in: {text}");
    text
}

#[test]
fn a_divider_by_name_and_by_order() {
    let run = run("module top; electrical a, b, g; ground g;
        vsine #(.dc(9)) v1(a, g);
        resistor #(2k) r1(.n(b), .p(a));
        RESISTOR #(.r(1k)) r2(b, g);
        endmodule");
    close(&run, "b.V", 3.0, 1e-9);
}

#[test]
fn a_resistor_follows_the_temperature() {
    let text = "module top; electrical a, g; ground g;
        isine #(.dc(1m)) i1(g, a);
        resistor #(1k, 1e-3, 1e-5) r1(a, g);
        endmodule";
    let run = started(&model(text, Conditions { temperature: 320.15 }));
    // 20 degrees above: 1000*(1 + 0.02 + 0.004).
    close(&run, "a.V", 1.024, 1e-9);
}

#[test]
fn a_capacitor_and_an_inductor_begin_with_a_given_value() {
    let text = "module top; electrical a, b, g; ground g;
        capacitor #(.c(1u), .ic(2)) c1(a, g); resistor #(1k) r1(a, g);
        inductor #(1m, 3m) l1(b, g); resistor #(1) r2(b, g);
        endmodule";
    let times = [1e-3, 2e-3];
    follows(text, "a.V", &times, |t| 2.0 * (-t / 1e-3).exp(), 1e-6);
    follows(text, "b.V", &times, |t| -3e-3 * (-t / 1e-3).exp(), 1e-8);
}

#[test]
fn sources_controlled_by_a_voltage() {
    let run = run("module top; electrical a, b, c, g; ground g;
        vsine #(.dc(2)) v1(a, g);
        vccs #(1m) g1(b, g, a, g); resistor #(1k) r1(b, g);
        vcvs #(.gain(-5)) e1(c, g, a, g);
        endmodule");
    close(&run, "b.V", -2.0, 1e-9);
    close(&run, "c.V", -10.0, 1e-9);
}

#[test]
fn a_sine_with_damping_and_phase() {
    let text = "module top; electrical a, g; ground g;
        vsine #(.offset(1), .ampl(2), .freq(50), .td(1m), .damp(100), .sinephase(30)) v1(a, g);
        resistor r1(a, g);
        endmodule";
    let wave = |t: f64| {
        let late = (t - 1e-3).max(0.0);
        1.0 + 2.0 * (-100.0 * late).exp() * (2.0 * PI * 50.0 * late + PI / 6.0).sin()
    };
    follows(text, "a.V", &[0.0005, 0.002, 0.0071, 0.02], wave, 1e-9);
}

#[test]
fn a_modulated_sine() {
    let text = "module top; electrical a, g; ground g;
        isine #(.ampl(1m), .freq(1k), .ammodindex(0.5), .ammodfreq(100), .ammodphase(90),
            .fmmodindex(0.1), .fmmodfreq(50)) i1(g, a);
        resistor #(1k) r1(a, g);
        endmodule";
    let wave = |t: f64| {
        let size = 1.0 + 0.5 * (2.0 * PI * 100.0 * t - PI / 2.0).cos();
        size * (2.0 * PI * 1e3 * (1.0 + 0.1 * (2.0 * PI * 50.0 * t).cos()) * t).sin()
    };
    follows(text, "a.V", &[0.00123, 0.00456, 0.0101], wave, 1e-8);
}

#[test]
fn a_pulse_repeats() {
    let text = "module top; electrical a, g; ground g;
        vpulse #(.val0(1), .val1(3), .td(1m), .rise(1m), .fall(2m), .width(3m), .period(10m))
            v1(a, g);
        resistor r1(a, g);
        endmodule";
    let wave = |t: f64| {
        if t < 1e-3 {
            return 1.0;
        }
        match (t - 1e-3) % 10e-3 {
            s if s < 1e-3 => 1.0 + 2.0 * s / 1e-3,
            s if s < 4e-3 => 3.0,
            s if s < 6e-3 => 3.0 - 2.0 * (s - 4e-3) / 2e-3,
            _ => 1.0,
        }
    };
    let times: Vec<f64> = (0..70).map(|k| 0.00037 + 0.0005 * f64::from(k)).collect();
    follows(text, "a.V", &times, wave, 1e-7);
}

#[test]
fn a_pulse_without_edges_charges_a_capacitor() {
    // A square wave between 0 and 1 with equal halves behind a low-pass.
    let text = "module top; electrical a, b, g; ground g;
        vpulse #(.val1(1), .width(1m), .period(2m)) v1(a, g);
        resistor #(1k) r1(a, b); capacitor #(1u) c1(b, g);
        endmodule";
    let e = (-1.0_f64).exp();
    let first = 1.0 - e;
    follows(text, "b.V", &[1e-3], |_| first, 1e-6);
    follows(text, "b.V", &[2e-3], |_| first * e, 1e-6);
    follows(text, "b.V", &[3e-3], |_| 1.0 - (1.0 - first * e) * e, 1e-6);
}

#[test]
fn a_pulse_longer_than_its_period_begins_again() {
    let text = "module top; electrical a, g; ground g;
        vpulse #(.val1(1), .rise(2m), .width(9m), .fall(1m), .period(4m)) v1(a, g);
        resistor r1(a, g);
        endmodule";
    let times: Vec<f64> = (0..20).map(|k| 0.00031 + 0.0007 * f64::from(k)).collect();
    follows(text, "a.V", &times, |t| ((t % 4e-3) / 2e-3).min(1.0), 1e-7);
}

#[test]
fn lines_and_an_exponential() {
    let text = "module top; electrical a, b, g; ground g;
        vpwl #(.wave('{1m,0, 2m,5, 4m,-1})) v1(a, g); resistor r1(a, g);
        ipwl #(.dc(7), .wave('{0,1m, 1m,2m})) i1(g, b); resistor #(1k) r2(b, g);
        endmodule";
    let wave = |t: f64| match t {
        t if t < 1e-3 => 0.0,
        t if t < 2e-3 => 5.0 * (t - 1e-3) / 1e-3,
        t if t < 4e-3 => 5.0 - 6.0 * (t - 2e-3) / 2e-3,
        _ => -1.0,
    };
    let times: Vec<f64> = (0..12).map(|k| 0.00025 + 0.0005 * f64::from(k)).collect();
    follows(text, "a.V", &times, wave, 1e-9);
    follows(text, "b.V", &times, |t| 1.0 + (t / 1e-3).min(1.0), 1e-9);
    let text = "module top; electrical a, g; ground g;
        vexp #(.val0(1), .val1(4), .td0(1m), .tau0(1m), .td1(3m), .tau1(2m)) v1(a, g);
        resistor r1(a, g);
        endmodule";
    let turned = 4.0 - 3.0 * (-2.0_f64).exp();
    let wave = |t: f64| match t {
        t if t < 1e-3 => 1.0,
        t if t < 3e-3 => 4.0 - 3.0 * (-(t - 1e-3) / 1e-3).exp(),
        _ => 1.0 + (turned - 1.0) * (-(t - 3e-3) / 2e-3).exp(),
    };
    follows(text, "a.V", &times, wave, 1e-9);
}

/// Each point costs the same, however many there are. These took a quarter of an
/// hour when every point looked at all others.
#[test]
fn many_points_of_a_line_are_as_quick_as_few() {
    let level = |k: u32| f64::from(k * 7919 % 13) - 6.0;
    let points: Vec<String> = (0..3000).map(|k| format!("{k}u,{:?}", level(k))).collect();
    let text = format!(
        "module top; electrical a, g; ground g;
        vpwl #(.wave('{{{}}})) v1(a, g); resistor r1(a, g);
        endmodule",
        points.join(",")
    );
    let wave = |t: f64| {
        let place = (t / 1e-6).min(2999.0);
        let k = place.floor().min(2998.0);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "it is small")]
        let index = k as u32;
        level(index) + (place - k) * (level(index + 1) - level(index))
    };
    let times: Vec<f64> = (0..32).map(|k| (f64::from(k) * 97.0 + 0.25) * 1e-6).collect();
    let begin = Instant::now();
    follows(&text, "a.V", &times, wave, 1e-8);
    assert!(begin.elapsed().as_secs() < 60, "{:?}", begin.elapsed());
}

#[test]
fn lines_with_one_point_or_a_past() {
    let text = "module top; electrical a, b, g; ground g;
        vpwl #(.wave('{1m,3})) v1(a, g); resistor r1(a, g);
        vpwl #(.wave('{-3m,1, -1m,5, 1m,1, 2m,2})) v2(b, g); resistor r2(b, g);
        endmodule";
    let times = [0.0, 0.5e-3, 1e-3, 1.5e-3, 3e-3];
    follows(text, "a.V", &times, |_| 3.0, 1e-12);
    let past = |t: f64| if t < 1e-3 { 3.0 - 2.0 * t / 1e-3 } else { (t / 1e-3).min(2.0) };
    follows(text, "b.V", &times, past, 1e-9);
}

/// The parameters with the tables of the points are nobody's to give.
#[test]
fn no_message_names_the_tables_of_a_line() {
    let text = "module top; electrical a, g; ground g;
        vpwl #(.wave_count(3), .wave('{0,0, 1m,1})) v1(a, g); resistor r1(a, g);
        endmodule";
    let message = failure(text, "unknown-parameter");
    assert!(message.contains("no parameter `wave_count`"), "{message}");
    assert!(!message.contains("wave.count"), "{message}");
}

#[test]
fn a_line_delays_what_enters_it() {
    // Matched at the source; the open end doubles the wave.
    let text = "module top; electrical s, a, b, g; ground g;
        vpwl #(.wave('{0,0, 1m,1})) v1(s, g);
        resistor #(50) r1(s, a);
        tline #(.z0(50), .f(100), .nl(0.05)) t1(a, g, b, g);
        endmodule";
    let source = |t: f64| (t / 1e-3).clamp(0.0, 1.0);
    let times: Vec<f64> = (0..12).map(|k| 0.00013 + 0.0002 * f64::from(k)).collect();
    // The delay is 0.05/100 seconds.
    follows(text, "b.V", &times, |t| source(t - 5e-4), 1e-5);
    follows(text, "a.V", &times, |t| f64::midpoint(source(t), source(t - 1e-3)), 1e-5);
}

#[test]
fn ports_take_the_discipline_of_their_nets() {
    // A shaft: torque through a damper of 2 N*m*s, and a spring.
    let text = "module drive(s); inout s; rotational_omega s;
        analog Tau(s) <+ -6;
        endmodule
        module top; rotational_omega a, g; ground g;
        drive d(a); resistor #(0.5) r1(a, g);
        endmodule";
    // `Omega = r Tau`.
    close(&run(text), "a.Omega", 3.0, 1e-9);
    // By the attribute, and by the other instance at the net.
    let text = "module drive(s); inout s; rotational_omega s;
        analog Tau(s) <+ -6;
        endmodule
        module top; rotational_omega g; ground g;
        drive d(a);
        (* port_discipline = \"rotational_omega\" *) resistor #(1) r1(a, b);
        resistor #(0.5) r2((* port_discipline = \"rotational_omega\" *) b, g);
        resistor #(3) r3(a, g);
        endmodule";
    close(&run(text), "a.Omega", 6.0 / (1.0 / 1.5 + 1.0 / 3.0), 1e-9);
}

#[test]
fn a_paramset_gives_values_to_a_primitive() {
    let run = run("paramset sheet resistor; parameter real squares = 1; .r = 100*squares;
        endparamset
        module top; electrical a, g; ground g;
        isine #(.dc(1m)) i1(g, a); sheet #(.squares(5)) r1(a, g);
        endmodule");
    close(&run, "a.V", 0.5, 1e-9);
}

#[test]
fn several_equal_devices() {
    let run = run("module top; electrical a, g; ground g;
        isine #(.dc(1m)) i1(g, a); resistor #(.r(1k), .$mfactor(4)) r1(a, g);
        endmodule");
    close(&run, "a.V", 0.25, 1e-9);
}

#[test]
fn a_module_with_the_name_of_a_primitive_comes_first() {
    let run = run("module resistor(p, n); inout p, n; electrical p, n;
        analog V(p, n) <+ 7*I(p, n);
        endmodule
        module top; electrical a, g; ground g;
        isine #(.dc(1)) i1(g, a); resistor r1(a, g);
        endmodule");
    close(&run, "a.V", 7.0, 1e-9);
}

#[test]
fn primitives_in_a_program_with_a_digital_part() {
    let text = format!(
        "{HEAD}module top; electrical a, b, g; ground g; reg on;
        integer high;
        initial begin on = 0; high = 0; #1000000 high = V(b) > 0.6; end
        vpwl #(.wave('{{0,1, 1m,1}})) v1(a, g);
        resistor #(.r(1k)) r1(a, b); capacitor #(1u) c1(b, g);
        endmodule"
    );
    let program = Project::new().source("top.vams", text).parse();
    let built = program.mixed(&["top"], &[], &MixedOptions::default());
    let built = built.unwrap_or_else(|list| panic!("{}", show(&list)));
    let mut run = started(&built.model);
    run.advance(1e-3).unwrap();
    close(&run, "b.V", 1.0, 1e-6);
}

#[test]
fn mistakes_name_what_is_wrong() {
    let instance = |text: &str| format!("module top; electrical a, b; {text} endmodule");
    for (text, code, part) in [
        ("ccvs h1(a, b);", "not-available", "subcircuit of a netlist"),
        ("diode d1(a, b);", "not-available", "reader of netlists"),
        ("mesfet z1(a, b, b);", "not-available", "write a module"),
        ("vpwl #(.wave('{0,1,2})) v1(a, b);", "wrong-size", "pairs"),
        ("vpwl #(.wave('{1,1, 0,2})) v1(a, b);", "invalid-value", "rise"),
        ("resistor #(.q(1)) r1(a, b);", "unknown-parameter", "`resistor`"),
        ("resistor r1(a, b, a);", "wrong-arguments", "2 ports"),
        ("resistr r1(a, b);", "unknown-module", "`resistor`"),
        ("(* port_discipline = \"logic\" *) resistor r1(a, b);", "no-discipline", "`logic`"),
        ("(* port_discipline = 3 *) resistor r1(a, b);", "no-discipline", "text"),
    ] {
        let message = failure(&instance(text), code);
        assert!(message.contains(part), "{message}");
    }
    let program =
        Project::new().source("a.va", "module top(a, b); inout a, b; resistor r(a, b); endmodule");
    assert!(show(&program.parse().check()).contains("disciplines.vams"));
}

#[test]
fn a_program_does_not_show_the_modules_of_primitives() {
    let text = "module top; electrical a; resistor r1(a, a); endmodule";
    assert_eq!(project(text).parse().modules(), ["top"]);
}

/// A device from outside: a resistor of one ohm for each degree Celsius. It
/// also notes which of its ports are open.
#[derive(Debug, Default)]
struct Sensor {
    open: Mutex<Vec<String>>,
}

impl Guest for Sensor {
    fn interfaces(&self) -> Result<Vec<Interface>, Vec<Diagnostic>> {
        let origin = Origin::caller();
        let port =
            |name: &str| ForeignPort { name: name.to_owned(), width: None, origin: origin.clone() };
        let temper = ForeignParameter {
            name: "temper".to_owned(),
            kind: ConstantKind::Number,
            dims: Vec::new(),
            unit: None,
            values: vec![Constant::Number(27.0)],
            origin: origin.clone(),
        };
        Ok(vec![Interface {
            name: "Sensor".to_owned(),
            ports: ["p", "n", "case"].map(port).to_vec(),
            parameters: vec![temper],
            origin: origin.clone(),
        }])
    }

    fn make(&self, order: &Order, host: &mut dyn Host) -> Result<Made, Vec<Diagnostic>> {
        self.open.lock().unwrap().clone_from(&order.open);
        let given = order.parameters.iter().find(|own| own.name == "temper");
        let ohms = match given.map(|own| &own.values[0]) {
            Some(Constant::Number(value)) => *value,
            _ => 27.0,
        };
        let domain = host.domain("foundation.electrical.electrical")?.unwrap();
        let library = host.library();
        let names =
            [&library.domain(domain).across[0].name, &library.domain(domain).through[0].name];
        let [across, through] = names.map(Clone::clone);
        let made = {
            let mut part = ComponentBuilder::new(library, "sensor");
            let (p, n) = (part.node("p", domain).unwrap(), part.node("n", domain).unwrap());
            let amperes = part.branch("i", &through, p, Some(n)).unwrap();
            let volts = part.across(p, &across).unwrap() - part.across(n, &across).unwrap();
            part.equation(volts, amperes * Expr::quantity(ohms, "Ohm")).unwrap();
            (part.finish().unwrap(), vec![vec![p], vec![n], Vec::new()])
        };
        let component = library.add(made.0);
        let interface = self.interfaces()?.remove(0);
        Ok(Made { component, nodes: made.1, interface, settings: Vec::new(), warnings: Vec::new() })
    }

    fn check(&self, _: &mut dyn Host) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn with_line(&self, message: Diagnostic) -> Diagnostic {
        message
    }
}

#[test]
fn parts_from_outside_have_the_temperature_of_the_program() {
    let text = "module top; electrical a, g; ground g;
        isine #(.dc(1)) i1(g, a); sensor s1(.P(a), .n(g));
        endmodule";
    let sensor = Arc::new(Sensor::default());
    let circuits: Arc<dyn Guest> = Arc::<Sensor>::clone(&sensor);
    let project = project(text).circuits(circuits);
    for (temperature, volts) in [(300.15, 27.0), (373.15, 100.0)] {
        let built = project.model_at("top", &[], &Conditions { temperature });
        let built = built.unwrap_or_else(|list| panic!("{}", show(&list)));
        assert!(built.warnings.is_empty(), "{}", show(&built.warnings));
        close(&started(&built), "a.V", volts, 1e-9);
        assert_eq!(*sensor.open.lock().unwrap(), ["case"]);
    }
}

#[test]
fn a_module_that_hides_a_part_from_outside_is_a_warning() {
    let check = |name: &str| {
        let text = format!(
            "module {name}(p, n); inout p, n; electrical p, n; analog I(p, n) <+ V(p, n); endmodule
            module top; electrical a, g; ground g; isine #(.dc(1)) i1(g, a);
            {name} s1(a, g); endmodule"
        );
        project(&text).circuits(Arc::new(Sensor::default())).parse().check()
    };
    for name in ["Sensor", "sensor"] {
        let list = check(name);
        assert_eq!(list.len(), 1, "{}", show(&list));
        assert_eq!(list[0].severity, Severity::Warning);
        assert_eq!(list[0].code.as_deref(), Some("hidden-part"));
    }
    assert_eq!(check("probe"), []);
}
