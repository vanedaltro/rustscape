//! Netlists and devices as parts of modules in Verilog.

use std::path::{Path, PathBuf};

use rustscape::session::{CompileOptions, Options, Project, Results};
use rustscape::{Diagnostic, Severity};

use super::close;

/// A directory for the files of one test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let own = std::env::temp_dir().join(format!("rustscape-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&own).unwrap();
        for (path, text) in files {
            std::fs::write(own.join(path), text).unwrap();
        }
        Self(own)
    }

    fn project(&self, main: &str, libraries: &[&str]) -> Project {
        let mut project = Project::open(self.0.join(main)).unwrap();
        for path in libraries {
            project.add_library(self.0.join(path)).unwrap();
        }
        project
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn simulated(project: &Project, name: &str, options: &Options) -> Results {
    let model = project.model(Some(name), &[]).unwrap_or_else(|error| panic!("{error}"));
    assert!(model.warnings().is_empty(), "{:?}", model.warnings());
    let mut run = model.compile(&CompileOptions::default()).unwrap().simulate(options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run.results()
}

fn first(results: &Results, name: &str) -> f64 {
    results.column(name).unwrap_or_else(|error| panic!("{error}"))[0]
}

fn messages(project: &Project) -> String {
    let list = project.check();
    list.iter().map(|own| rustscape::session::readable(own) + "\n").collect()
}

const HEAD: &str = "`include \"disciplines.vams\"\n";

/// The control loop of `parts.rs` with the same expected values from ngspice 47.
#[test]
fn an_amplifier_of_a_netlist_controls_a_motor_in_verilog() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/netlists");
    let mut project = Project::open(folder.join("verilog/speed.va")).unwrap();
    project.add_library(folder.join("drive/parts/amps.cir")).unwrap();
    assert!(project.check().is_empty(), "{}", messages(&project));
    assert_eq!(project.components(), ["drive", "speed"]);

    let mut options = Options::until(80e-3);
    options.interval = Some(50e-6);
    let results = simulated(&project, "speed", &options);
    let expected = [
        (59.9, [5.7656e-4, 1.4991e-3, 1.1531e-7]),
        (60.05, [1.1618e-2, 8.7051, 1.0192e-2]),
        (60.2, [1.2781e-1, 8.9513, 1.7155e-2]),
        (60.5, [3.8188e-1, 9.2273, 1.6651e-2]),
        (61.0, [7.7689e-1, 9.4328, 1.5118e-2]),
        (62.0, [1.4291, 9.1567, 1.1327e-2]),
        (64.0, [2.1495, 7.4207, 4.2084e-3]),
        (67.0, [2.2635, 5.3502, -5.9596e-4]),
        (71.0, [2.0328, 4.9205, -3.3461e-4]),
        (79.0, [1.9959, 5.2246, 4.7079e-4]),
    ];
    let times = results.times().unwrap();
    for (time, values) in expected {
        let row = times.partition_point(|own| *own < time * 1e-3 - 1e-9);
        close(times[row], time * 1e-3, 1e-12);
        for (name, value) in ["back.V", "out.V", "motor.I(p,n)"].into_iter().zip(values) {
            close(results.column(name).unwrap()[row], value, 1e-3 * value.abs());
        }
    }
}

const DIVIDER: &str = "parts
.subckt Divider top middle bottom params: r=1k ratio={1/4}
r1 top middle {r*(1-ratio)}
r2 middle bottom {r*ratio}
.ends
.model Rough d(is=1e-14 n=2)
.model fast npn(is=1e-15 bf=100)
.model wide nmos(level=1 vto=1 kp=50u)
";

#[test]
fn names_in_netlists_have_no_case() {
    let text = "module top; electrical a, b, c, g; ground g;
        vsine #(.dc(10)) v1(a, g);
        divider x1(a, b, g);
        DIVIDER #(.R(2k), .ratio(0.5)) x2(.TOP(a), .middle(c), .Bottom(g));
        endmodule";
    let folder = Folder::new("case", &[("a.va", &format!("{HEAD}{text}")), ("parts.cir", DIVIDER)]);
    let results = simulated(&folder.project("a.va", &["parts.cir"]), "top", &Options::until(1.0));
    close(first(&results, "b.V"), 2.5, 1e-9);
    close(first(&results, "c.V"), 5.0, 1e-9);
    // 10 mA and 5 mA flow through the two.
    close(first(&results, "v1.I(p,n)").abs(), 15e-3, 1e-11);
}

/// Models with the names of Annex E, and the primitives themselves.
#[test]
fn models_and_devices_carry_currents() {
    let text = "paramset leaky diode; parameter real scale = 1; .is = 1e-14*scale; .n = 2;
        endparamset
        module top; electrical a, b, c, d, e, vb, vg, g; ground g;
        vsine #(.dc(5)) v1(a, g);
        isine #(.dc(1m)) i1(a, b), i2(a, c), i3(a, d);
        rough d1(b, g); leaky #(.scale(4)) d2(c, g);
        diode #(.area(4), .is(1e-14), .n(2)) d3(d, g);
        vsine #(.dc(0.65)) v2(vb, g); vsine #(.dc(3)) v3(vg, g);
        fast q1(a, vb, g);
        wide #(.w(20u), .l(1u)) m1(e, vg, g, g); resistor #(100) r1(a, e);
        mosfet #(.type(-1), .w(20u), .l(1u), .vto(-1), .kp(50u)) m2(g, g, a, a);
        endmodule";
    let folder =
        Folder::new("models", &[("a.va", &format!("{HEAD}{text}")), ("parts.cir", DIVIDER)]);
    let results = simulated(&folder.project("a.va", &["parts.cir"]), "top", &Options::until(1.0));
    // The equation of the diode at 27 degrees.
    let vt = 1.380_649e-23 * 300.15 / 1.602_176_634e-19;
    let drop = |is: f64| 2.0 * vt * (1e-3 / is).ln_1p();
    close(first(&results, "b.V"), drop(1e-14), 1e-6);
    close(first(&results, "c.V"), drop(4e-14), 1e-6);
    close(first(&results, "d.V"), drop(4e-14), 1e-6);
    let base = 1e-15 / 100.0 * (0.65 / vt).exp();
    close(first(&results, "v2.I(p,n)").abs(), base, 1e-4 * base);
    // In saturation: 50u/2*20*(3 - 1)^2.
    close(first(&results, "e.V"), 5.0 - 100.0 * 2e-3, 1e-6);
    // In saturation with 4 V above its threshold: 50u/2*20*16 from the source.
    let collector = 100.0 * base;
    let own = 3e-3 + collector + 2e-3 + 8e-3;
    close(first(&results, "v1.I(p,n)").abs(), own, 1e-5 * own);
}

#[test]
fn several_equal_parts_carry_their_current_together() {
    let text = "module top; electrical a, b, g; ground g;
        vsine #(.dc(10)) v1(a, g);
        divider #(.$mfactor(3)) x1(a, b, g); resistor #(.r(250)) load(b, g);
        endmodule";
    let folder = Folder::new("many", &[("a.va", &format!("{HEAD}{text}")), ("p.cir", DIVIDER)]);
    let results = simulated(&folder.project("a.va", &["p.cir"]), "top", &Options::until(1.0));
    // Three dividers of 750 and 250 Ohm with a load of 250 Ohm.
    let low = 1.0 / (3.0 / 250.0 + 1.0 / 250.0);
    close(first(&results, "b.V"), 10.0 * low / (250.0 + low), 1e-9);
}

#[test]
fn a_module_hides_a_part_with_a_warning() {
    let text = "module rough(p, n); inout p, n; electrical p, n; analog V(p, n) <+ 3*I(p, n);
        endmodule
        module top; electrical a, g; ground g;
        isine #(.dc(1)) i1(g, a); rough x1(a, g);
        endmodule";
    let folder = Folder::new("hidden", &[("a.va", &format!("{HEAD}{text}")), ("p.cir", DIVIDER)]);
    let project = folder.project("a.va", &["p.cir"]);
    let list = project.check();
    assert_eq!(list.len(), 1, "{}", messages(&project));
    assert_eq!(list[0].severity, Severity::Warning);
    assert_eq!(list[0].code.as_deref(), Some("hidden-part"));
    let model = project.model(Some("top"), &[]).unwrap();
    let mut run =
        model.compile(&CompileOptions::default()).unwrap().simulate(&Options::until(1.0)).unwrap();
    run.run().unwrap();
    close(first(&run.results(), "a.V"), 3.0, 1e-9);
}

/// Whichever part counts, nobody has to guess it.
#[test]
fn a_name_with_several_meanings_is_a_warning() {
    let other = "other\n.subckt DIVIDER a b c\nr1 a b 1\nr2 b c 1\n.ends\n\
                 .subckt resistor p n\nr1 p n 7\n.ends\n";
    let head = "module top; electrical a, b, g; ground g; vsine #(.dc(8)) v1(a, g);";
    let module = "module Divider(a, b, c); inout a, b, c; electrical a, b, c;
        analog begin V(a, b) <+ I(a, b); V(b, c) <+ 3*I(b, c); end endmodule";
    let codes = |text: &str, libraries: &[&str]| {
        let text = format!("{HEAD}{text}");
        let files = [("a.va", &*text), ("p.cir", DIVIDER), ("o.cir", other)];
        let folder = Folder::new("several", &files);
        let project = folder.project("a.va", libraries);
        let list = project.check();
        assert!(list.iter().all(|own| own.severity == Severity::Warning), "{list:?}");
        let codes = list.iter().filter(|own| own.code.as_deref() == Some("hidden-part"));
        codes.map(ToString::to_string).collect::<Vec<_>>()
    };
    let used = format!("{head} divider x1(a, b, g); endmodule");
    // Two netlists define it.
    let list = codes(&used, &["p.cir", "o.cir"]);
    let [message] = &list[..] else { panic!("{list:?}") };
    assert!(message.contains("p.cir:2:1: is used"), "{message}");
    assert!(message.contains("o.cir:2:1: is not used"), "{message}");
    assert_eq!(codes(&used, &["p.cir"]), [""; 0]);
    // The primitive hides a subcircuit, and only where someone wants it.
    let list = codes(&format!("{head} resistor r1(a, b); endmodule"), &["o.cir"]);
    let [message] = &list[..] else { panic!("{list:?}") };
    assert!(message.contains("primitive `resistor`") && message.contains("o.cir:6"), "{message}");
    // Names of netlists have no case, so this module has the same one.
    let list = codes(&format!("{module} {head} Divider x1(a, b, g); endmodule"), &["p.cir"]);
    assert_eq!(list.len(), 1, "{list:?}");
}

/// Equations of a primitive are not in a file of the user, whichever netlists the
/// program uses.
#[test]
fn a_primitive_has_no_place_in_a_netlist() {
    let text = "module top; electrical a, g; ground g;
        vsine #(.dc(1)) v1(a, g), v2(a, g); divider x1(a, , g);
        endmodule";
    let folder = Folder::new("place", &[("a.va", &format!("{HEAD}{text}")), ("p.cir", DIVIDER)]);
    let project = folder.project("a.va", &["p.cir"]);
    let model = project.model(Some("top"), &[]).unwrap();
    let compiled = model.compile(&CompileOptions::default());
    let run = compiled.and_then(|own| own.simulate(&Options::until(1.0))?.run());
    let message = run.unwrap_err().to_string();
    assert!(message.contains("`top`") && message.contains("circuit parts"), "{message}");
    let lines = DIVIDER.lines().count();
    for (_, rest) in
        message.match_indices("p.cir:").map(|(at, own)| message.split_at(at + own.len()))
    {
        let line: usize = rest.split(':').next().unwrap().parse().unwrap();
        assert!(line <= lines, "{message}");
    }
}

/// The analog side of a program with a digital part.
#[test]
fn a_program_with_both_parts_uses_a_netlist() {
    let text = "`timescale 1us/1ns
        module top; electrical a, b, g; ground g; reg on; real high;
        initial begin on = 0; high = 0; #100 on = 1; #100 high = V(b) > 2.4 && V(b) < 2.6; end
        analog V(a, g) <+ transition(on ? 10.0 : 0.0, 0, 1u);
        divider x1(a, b, g);
        endmodule";
    let folder = Folder::new("both", &[("a.vams", &format!("{HEAD}{text}")), ("p.cir", DIVIDER)]);
    let project = folder.project("a.vams", &["p.cir"]);
    assert!(project.check().is_empty(), "{}", messages(&project));
    let program = project.mixed(Some("top"), &[], &rustscape::session::MixedOptions::default());
    let mut run = program.unwrap().simulate(&Options::until(300e-6)).unwrap();
    run.run().unwrap();
    let engine = run.digital().unwrap();
    let high = engine.value(engine.find("top.high").unwrap()).unwrap();
    assert_eq!(high, rustscape::digital::Value::Real(1.0));
    let results = run.results();
    close(*results.column("b.V").unwrap().last().unwrap(), 2.5, 1e-9);
}

/// Modules within a project in Scape reach the netlists in both ways: by their
/// own name if the file is a library, and by the qualified one.
#[test]
fn modules_among_components_use_netlists() {
    let text = "module half(a, b, g); inout a, b, g; electrical a, b, g;
        \\p.divider #(.ratio(0.5)) x1(a, b, g);
        divider #(.ratio(0.5)) x2(a, b, g);
        endmodule";
    let scape = "component use
        components
          v = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
          h = half; ground = foundation.electrical.elements.reference;
        end
        connections
          connect(v.p, h.a); connect(v.n, h.g, ground.V);
        end
        end";
    let folder = Folder::new(
        "scape",
        &[("m.va", &format!("{HEAD}{text}")), ("p.cir", DIVIDER), ("use.scape", scape)],
    );
    let mut project = Project::open(folder.0.join("use.scape")).unwrap();
    project.add_verilog(folder.0.join("m.va")).unwrap();
    project.add_library(folder.0.join("p.cir")).unwrap();
    assert!(project.check().is_empty(), "{}", messages(&project));
    let results = simulated(&project, "use", &Options::until(1.0));
    close(first(&results, "h.b.v"), 5.0, 1e-9);
    close(first(&results, "v.i").abs(), 20e-3, 1e-11);
}

#[test]
fn mistakes_name_the_instance_or_the_netlist() {
    let broken =
        "parts\n.subckt bad a b\nr1 a b nothing\n.ends\n.subckt open a\nc1 a 0 {x}\n.ends\n";
    let error = |use_of: &str, netlist: &str| {
        let text = format!("{HEAD}module top; electrical a, b; {use_of} endmodule");
        let folder = Folder::new("mistakes", &[("a.va", &text), ("p.cir", netlist)]);
        let project = folder.project("a.va", &["p.cir"]);
        match project.model(Some("top"), &[]) {
            Err(error) => error.to_string(),
            Ok(_) => panic!("no error for {use_of}"),
        }
    };
    let message = error("divider #(.size(1)) x1(a, b, b);", DIVIDER);
    assert!(message.contains("`divider` has no parameter `size`"), "{message}");
    let message = error("divider x1(a, b, b, b);", DIVIDER);
    assert!(message.contains("`divider` has 3 ports"), "{message}");
    let message = error("dividr x1(a, b, b);", DIVIDER);
    assert!(message.contains("did you mean `divider`?"), "{message}");
    let message = error("mosfet #(.type(2)) m1(a, b, b, b);", DIVIDER);
    assert!(message.contains("must be 1 or -1") && message.contains("a.va:2"), "{message}");
    let message = error("bad x1(a, b);", broken);
    assert!(message.contains("p.cir:3") && message.contains("nothing"), "{message}");
}

/// Shows that a message can be compared.
#[test]
fn a_netlist_that_cannot_be_read_is_reported() {
    let text = format!("{HEAD}module top; electrical a; part x1(a); endmodule");
    let folder = Folder::new("unread", &[("a.va", &text), ("p.cir", "x\n.subckt part a\n")]);
    let project = folder.project("a.va", &["p.cir"]);
    let list: Vec<Diagnostic> = project.check();
    assert!(list.iter().any(|own| own.to_string().contains("p.cir")), "{}", messages(&project));
}
