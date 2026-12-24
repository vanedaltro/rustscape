//! Subcircuits of netlists as parts of models in Scape.

use std::path::{Path, PathBuf};

use rustscape::session::{CompileOptions, Options, Project, Results};
use rustscape::spice::Dialect;

use super::close;

const USE: &str = "component use
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
    ground = foundation.electrical.elements.reference;
    PARTS
  end
  connections
    connect(source.n, ground.V);
    CONNECTIONS
  end
end";

/// A project with a netlist `parts.cir` and a model `use` with a source of 10 V.
fn project(netlist: &str, parts: &str, connections: &str) -> Project {
    let text = USE.replace("PARTS", parts).replace("CONNECTIONS", connections);
    let mut project = Project::from_text("use.scape", &text);
    project.add_text("parts.cir", netlist);
    project
}

fn simulated(project: &Project, given: &[(&str, &str)], options: &Options) -> Results {
    let model = project.model(None, given).unwrap_or_else(|error| panic!("{error}"));
    assert!(model.warnings().is_empty(), "{:?}", model.warnings());
    let mut run = model.compile(&CompileOptions::default()).unwrap().simulate(options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run.results()
}

fn first(results: &Results, name: &str) -> f64 {
    results.column(name).unwrap_or_else(|error| panic!("{error}"))[0]
}

/// All mistakes in the files, as people see them.
fn mistakes(project: &Project) -> String {
    let list = project.check();
    list.iter().map(|own| rustscape::session::readable(own) + "\n").collect()
}

/// A speed control: the operational amplifier with its transistors is a
/// subcircuit, the motor is written in Scape. The expected values are from
/// ngspice 47, with a circuit in place of the motor that has the same equations:
/// the speed as the voltage of a capacitor of `j` with a resistor of `1/b`.
#[test]
fn an_amplifier_controls_the_speed_of_a_motor() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/netlists/drive");
    let project = Project::open(folder).unwrap();
    assert!(project.check().is_empty(), "{}", mistakes(&project));
    // The amplifier is a part and nothing that can run alone.
    assert_eq!(project.components(), ["drive", "loop"]);

    let mut options = Options::until(80e-3);
    options.interval = Some(50e-6);
    let model = project.model(Some("loop"), &[]).unwrap();
    let mut run = model.compile(&CompileOptions::default()).unwrap().simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    let results = run.results();

    // Time in ms, the voltage of the tachometer, that of the amplifier, and the
    // current of the motor.
    let expected = [
        (59.9, [0.0005765643, 0.001499067, 1.153129e-07]),
        (60.05, [0.01161809, 8.705099, 0.01019186]),
        (60.2, [0.1278055, 8.95127, 0.01715468]),
        (60.5, [0.3818834, 9.227326, 0.01665086]),
        (61.0, [0.7768906, 9.432788, 0.01511799]),
        (62.0, [1.429058, 9.156696, 0.01132686]),
        (64.0, [2.149458, 7.420659, 0.004208386]),
        (67.0, [2.263543, 5.350237, -0.0005959575]),
        (71.0, [2.03277, 4.920488, -0.0003346075]),
        (79.0, [1.995859, 5.224616, 0.0004707893]),
    ];
    let times = results.times().unwrap();
    for (time, values) in expected {
        let row = times.partition_point(|own| *own < time * 1e-3 - 1e-9);
        close(times[row], time * 1e-3, 1e-12);
        for (name, value) in ["input.p.v", "amp.out.v", "motor.i"].into_iter().zip(values) {
            close(results.column(name).unwrap()[row], value, 1e-3 * value.abs());
        }
    }
}

const DIVIDER: &str = "parts
.subckt divider top middle bottom params: r=1k ratio={1/4}
r1 top middle {r*(1-ratio)}
r2 middle bottom {r*ratio}
.ends";

#[test]
fn parameters_of_subcircuits_are_set_and_changed() {
    let project = project(
        DIVIDER,
        "a = parts.divider;
         b = parts.divider(r = 2e3, ratio = 0.5);",
        "connect(source.p, a.top, b.top);
         connect(ground.V, a.bottom, b.bottom);",
    );
    let options = Options::until(1.0);
    let results = simulated(&project, &[], &options);
    close(first(&results, "a.middle.v"), 2.5, 1e-9);
    close(first(&results, "a.r1.i"), 10e-3, 1e-11);
    close(first(&results, "b.middle.v"), 5.0, 1e-9);
    close(first(&results, "b.r1.i"), 5e-3, 1e-11);
    // The default of one parameter stays when the other changes.
    let results = simulated(&project, &[("a.ratio", "0.1"), ("b.r", "500")], &options);
    close(first(&results, "a.middle.v"), 1.0, 1e-9);
    close(first(&results, "a.r1.i"), 10e-3, 1e-11);
    close(first(&results, "b.r1.i"), 20e-3, 1e-11);
}

/// The level of a transistor decides its equations, so that each value needs
/// its own component. In saturation with the gate at the drain, all levels have
/// the current `kp/2 w/l (vgs - vto)^2` if the bulk has no influence.
#[test]
fn a_parameter_can_decide_the_equations() {
    let project = project(
        "parts
        .subckt load d s params: lev=1 w=10u
        m1 d d s s own w={w} l=1u
        .model own nmos(level={lev} vto=1 kp=50u gamma=0)
        .ends",
        "a = parts.load;
         b = parts.load(lev = 2, w = 20e-6);
         c = parts.load(lev = 3);",
        "connect(source.p, a.d, b.d, c.d);
         connect(ground.V, a.s, b.s, c.s);",
    );
    let options = Options::until(1.0);
    let results = simulated(&project, &[], &options);
    let expected = 50e-6 / 2.0 * 10.0 * 9.0 * 9.0;
    // Junctions and `gmin` add less than this.
    close(first(&results, "a.m1.i"), expected, 1e-9);
    close(first(&results, "b.m1.i"), 2.0 * expected, 1e-9);
    close(first(&results, "c.m1.i"), expected, 1e-9);
    // The same model with other values, some of which need other equations.
    let results = simulated(&project, &[("a.lev", "3"), ("c.w", "5e-6")], &options);
    close(first(&results, "a.m1.i"), expected, 1e-9);
    close(first(&results, "c.m1.i"), expected / 2.0, 1e-9);

    let error = project.model(None, &[("a.lev", "9")]).unwrap_err().to_string();
    assert!(error.contains("level 9") && error.contains("parts.cir:4"), "{error}");
}

/// Each part has its own temperature, that of the netlist by default.
#[test]
fn parts_have_a_temperature() {
    let project = project(
        "parts
        .subckt sensor out common
        i1 common out 1m
        r1 out common {1k*(1 + 0.01*(temper-27))}
        .ends",
        "a = parts.sensor;
         b = parts.sensor(temper = 77);",
        "connect(ground.V, a.common, b.common);",
    );
    let results = simulated(&project, &[], &Options::until(1.0));
    close(first(&results, "a.out.v"), 1.0, 1e-9);
    close(first(&results, "b.out.v"), 1.5, 1e-9);
}

/// Names that Scape cannot have get similar ones, and global nodes of the
/// netlist are pins, because nobody else can connect them.
#[test]
fn pins_have_names_that_are_valid() {
    let project = project(
        "parts
        .global vcc+
        .subckt op-amp 1 end 1a
        r1 1 end 1k
        r2 end vcc+ 1k
        r3 1a 0 1k
        .ends",
        "a = parts.op_amp;",
        "connect(source.p, a.vcc_); connect(ground.V, a.n1); connect(a.end_, a.n1a);",
    );
    let results = simulated(&project, &[], &Options::until(1.0));
    // 1 kOhm above two of them in parallel.
    close(first(&results, "a.end_.v"), 10.0 / 3.0, 1e-9);
}

/// A waveform has no `.tran` to take missing values from. One that is complete
/// runs with the time of the model, even if there is a constant value too.
#[test]
fn waveforms_follow_the_time_of_the_model() {
    let netlist =
        |wave: &str| format!("parts\n.subckt clock out common\nv1 out common {wave}\n.ends");
    let parts =
        |wave: &str| project(&netlist(wave), "a = parts.clock;", "connect(ground.V, a.common);");
    let mut options = Options::until(1.0);
    options.interval = Some(0.125);
    let results = simulated(&parts("dc 7 sin(1 2 1)"), &[], &options);
    close(first(&results, "a.v1.v"), 1.0, 1e-9);
    close(results.column("a.v1.v").unwrap()[2], 3.0, 1e-6);
    let results = simulated(&parts("pulse(0 5 0.3 0.1 0.1)"), &[], &options);
    close(results.column("a.v1.v").unwrap()[8], 5.0, 1e-9);
    for wave in ["pulse(0 5 1)", "sin(0 1)", "exp(0 1)", "sffm(0 1 1k 2)", "am(1 1 1)"] {
        let found = mistakes(&parts(wave));
        let expected = found.contains("missing-value") && found.contains("parts.cir:3");
        assert!(expected, "{wave}: {found}");
    }
}

#[test]
fn mistakes_have_a_place_in_the_right_file() {
    let part = "a = parts.divider;";
    let wires = "connect(source.p, a.top); connect(ground.V, a.bottom);";
    let with = |netlist: &str, part: &str, wires: &str| mistakes(&project(netlist, part, wires));
    for (found, expected) in [
        // In the netlist.
        (
            with(&DIVIDER.replace("r2 middle bottom {r*ratio}", "n2 middle bottom x"), part, wires),
            &["unsupported-element", "parts.cir:4:1", "n2 middle bottom x"][..],
        ),
        (
            with(&DIVIDER.replace("{r*ratio}", "{r*ration}"), part, wires),
            &["unknown-name", "`ration`", "parts.cir:4"],
        ),
        (with(&DIVIDER.replace(".ends", ".if"), part, wires), &["parts.cir:5", "correct them"]),
        // In the model.
        (
            with(DIVIDER, "a = parts.divide;", ""),
            &["unknown-name", "did you mean `divider`", "use.scape:5"],
        ),
        (
            with(DIVIDER, "a = parts.divider(rr = 1);", wires),
            &["unknown-name", "use.scape:5", "`rr`"],
        ),
        (
            with(DIVIDER, "a = parts.divider(r = {1, 'kOhm'});", wires),
            &["unit-mismatch", "use.scape:5", "parts.cir:2"],
        ),
        (with(DIVIDER, part, "connect(a.up, source.p);"), &["unknown-name", "use.scape:9", "top"]),
    ] {
        for text in expected {
            assert!(found.contains(text), "no {text} in: {found}");
        }
        assert!(!found.contains("internal"), "{found}");
    }
}

/// Uses share a component if they can. Each value is checked all the same.
#[test]
fn a_wrong_value_is_found_in_every_use() {
    let project = project(
        "parts
        .subckt junction a b params: is=1e-14
        d1 a b own
        .model own d(is={is} rs=100)
        .ends",
        "a = parts.junction;
         b = parts.junction(is = -1);",
        "connect(source.p, a.a, b.a); connect(ground.V, a.b, b.b);",
    );
    let model = project.model(None, &[]).unwrap();
    let error = model.compile(&CompileOptions::default()).unwrap_err().to_string();
    assert!(error.contains("`is` must be greater than zero"), "{error}");
    assert!(error.contains("parts.cir:3") && error.contains("b.d1"), "{error}");
}

/// A directory for the files of a test, which is removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("rustscape-parts-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(path.join("models/parts")).unwrap();
        std::fs::create_dir_all(path.join("vendor")).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn netlists_are_found_next_to_models() {
    let folder = Folder::new("found");
    let model = USE.replace("PARTS", "a = parts.own.divider;");
    let model =
        model.replace("CONNECTIONS", "connect(source.p, a.top); connect(ground.V, a.bottom);");
    folder.write("models/use.scape", &model);
    folder.write("models/parts/own.cir", "own\n.include common.inc");
    folder.write("models/parts/common.inc", DIVIDER.strip_prefix("parts\n").unwrap());
    // These have nothing to offer, whatever is in them.
    folder.write("models/board.net", "(export (version D) (design (source here)))");
    folder.write("models/bench.cir", "a circuit\nn1 a b c\n.nonsense\n");
    let mut project = Project::open(folder.0.join("models")).unwrap();
    assert!(project.check().is_empty(), "{}", mistakes(&project));
    assert_eq!(project.only_component().unwrap(), "use");
    let results = simulated(&project, &[], &Options::until(1.0));
    close(first(&results, "a.middle.v"), 2.5, 1e-9);

    // Files elsewhere are read only if their directory was named.
    folder.write("vendor/common.inc", DIVIDER.strip_prefix("parts\n").unwrap());
    folder.write("models/parts/own.cir", "own\n.include ../../vendor/common.inc");
    let mut again = Project::open(folder.0.join("models")).unwrap();
    let found = mistakes(&again);
    assert!(found.contains("not-allowed") && found.contains("own.cir:2"), "{found}");
    again.add_library(folder.0.join("vendor")).unwrap();
    assert!(again.check().is_empty(), "{}", mistakes(&again));

    // A single file can be a library, but it is no model.
    let file = folder.0.join("vendor/parts.cir");
    std::fs::write(&file, DIVIDER).unwrap();
    project = Project::from_text("use.scape", &model.replace("parts.own", "parts"));
    project.add_library(&file).unwrap();
    assert!(project.model(None, &[]).is_ok());
    assert!(Project::open(&file).is_err());
}

#[test]
fn a_dialect_counts_for_all_netlists() {
    let netlist = "parts\n.subckt load a b\nr1 a b 4k7\n.ends";
    let mut project =
        project(netlist, "a = parts.load;", "connect(source.p, a.a); connect(ground.V, a.b);");
    assert!(mistakes(&project).contains("parts.cir:3"));
    project.set_dialect(Dialect::Ltspice);
    let results = simulated(&project, &[], &Options::until(1.0));
    close(first(&results, "a.r1.i"), 10.0 / 4700.0, 1e-12);
}
