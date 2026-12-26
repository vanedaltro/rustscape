//! Projects with programs in Verilog-AMS, robots, simulation units and compiled
//! compact models.

mod client;

use std::fs;
use std::io::Write;
use std::path::Path;

use client::{Client, text_of};
use serde_json::{Value, json};

fn code(message: &Value) -> &str {
    message["code"].as_str().unwrap_or_default()
}

/// Tells the server that a file changed.
fn report(client: &mut Client, path: &str) {
    let changes = json!([{ "uri": client.uri(path), "type": 2 }]);
    client.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
}

/// A comparator, which has an analog and a digital part.
const COMPARE: &str = "`include \"disciplines.vams\"
module compare(a, high);
  input a;
  electrical a;
  output high;
  reg high;
`include \"values.vams\"
  initial high = 0;
  always @(cross(V(a) - level, 1)) high = 1;
endmodule
";

/// A part of a module, which is no program by itself.
const VALUES: &str = "  parameter real level = 0.5;\n";

#[test]
fn supports_programs_in_verilog_ams() {
    let files = [("compare.vams", COMPARE), ("values.vams", VALUES)];
    let mut client = Client::new("ams", &files, Value::Null);
    client.open("compare.vams");
    let found = client.wait("compare.vams", |version, _| *version == 1);
    assert_eq!(found, Vec::<Value>::new());
    client.open("values.vams");
    let found = client.wait("values.vams", |version, _| *version == 1);
    assert_eq!(found, Vec::<Value>::new());

    let place = client.at("compare.vams", "level", 0);
    let found = client.request("textDocument/definition", place);
    assert_eq!(found["uri"], client.uri("values.vams"));
    let wrong = COMPARE.replace("V(a) - level", "V(a) - limit");
    client.change("compare.vams", 2, &wrong);
    let found = client.wait("compare.vams", |version, _| *version == 2);
    assert_eq!(code(&found[0]), "unknown-name");
    assert_eq!(text_of(&wrong, &found[0]["range"]), "limit");

    // A file that nothing includes any more is a program, though a wrong one.
    let own = COMPARE.replace("`include \"values.vams\"\n", VALUES);
    client.change("compare.vams", 3, &own);
    client.wait("compare.vams", |version, list| *version == 3 && list.is_empty());
    let found = client.wait("values.vams", |_, list| !list.is_empty());
    assert_eq!(found[0]["severity"], 1);
    client.change("compare.vams", 4, COMPARE);
    client.wait("values.vams", |_, list| list.is_empty());
    client.wait("compare.vams", |version, list| *version == 4 && list.is_empty());
}

const FOLLOWER: &str = "`include \"disciplines.vams\"
module follower;
  electrical in, out, gnd;
  ground gnd;
  vsine #(.dc(2)) v1(in, gnd);
  Divider #(.r(2k)) x1(in, out, gnd);
  diode d1(out, gnd);
endmodule
";

const DIVIDER: &str = "* parts
.subckt divider a b c r=1k
r1 a b {r}
r2 b c {r}
.ends
";

/// The devices need no netlist, and netlists are used if the settings name
/// them, as with `rustscape check`.
#[test]
fn modules_use_parts_of_netlists() {
    let files = [("follower.va", FOLLOWER), ("parts/divider.cir", DIVIDER)];
    let options = json!({ "libraries": ["parts"] });
    let mut client = Client::new("netlist", &files, options);
    client.open("follower.va");
    let found = client.wait("follower.va", |version, _| *version == 1);
    let codes: Vec<_> = found.iter().map(code).collect();
    assert_eq!(codes, ["unknown-module"], "a netlist in a directory is not searched: {found:?}");

    let options = json!({ "libraries": ["parts/divider.cir"] });
    let settings = json!({ "settings": { "rustscape": options } });
    client.notify("workspace/didChangeConfiguration", settings);
    client.wait("follower.va", |_, list| list.is_empty());
    // A change of the netlist is noticed.
    let path = client.directory.join("parts/divider.cir");
    fs::write(&path, DIVIDER.replace("divider", "other")).unwrap();
    report(&mut client, "parts/divider.cir");
    let found = client.wait("follower.va", |_, list| !list.is_empty());
    assert_eq!(code(&found[0]), "unknown-module");
}

/// Settings can come with a folder, so a path without an end must not take all
/// memory.
#[cfg(unix)]
#[test]
fn devices_in_the_settings_are_not_read() {
    let files = [("follower.va", "module follower; endmodule\n")];
    let device = ["/dev/zero"];
    let units = ["/dev/zero", "own=/dev/zero"];
    let options = json!({
        "robots": device, "verilog": device, "libraries": device, "units": units,
    });
    let mut client = Client::new("device", &files, options);
    client.open("follower.va");
    client.wait("follower.va", |version, _| *version == 1);
    assert!(client.shown.keys().all(|name| !name.contains("zero")), "{:?}", client.shown);
    assert_eq!(client.end(), Some(0));
}

const ARM: &str = "<robot name=\"arm\">
  <link name=\"base\"/>
  <link name=\"rod\">
    <inertial>
      <mass value=\"1.2\"/>
      <inertia ixx=\"0.01\" iyy=\"0.2\" izz=\"0.2\" ixy=\"0\" ixz=\"0\" iyz=\"0\"/>
    </inertial>
  </link>
  <joint name=\"hinge\" type=\"continuous\">
    <parent link=\"base\"/>
    <child link=\"rod\"/>
    <axis xyz=\"0 0 1\"/>
  </joint>
</robot>
";

const SWING: &str = "component swing
  components
    robot = arm(hinge_start = {0.25, 'rad'});
    motor = foundation.mechanical.sources.constant_torque(t0 = {1, 'N*m'});
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(motor.R, robot.hinge);
    connect(motor.C, frame.W);
  end
end
";

#[test]
fn robots_are_parts_of_a_project() {
    let files = [("models/swing.scape", SWING), ("robots/arm.urdf", ARM)];
    let mut client = Client::new("robot", &files, json!({ "roots": ["models"] }));
    client.open("models/swing.scape");
    let found = client.wait("models/swing.scape", |_, list| !list.is_empty());
    assert_eq!(code(&found[0]), "unknown-name");
    assert!(text_of(SWING, &found[0]["range"]).starts_with("arm("));

    let options = json!({ "roots": ["models"], "robots": ["robots/arm.urdf"] });
    let settings = json!({ "settings": { "rustscape": options } });
    client.notify("workspace/didChangeConfiguration", settings);
    client.wait("models/swing.scape", |_, list| list.is_empty());
    let place = client.at("models/swing.scape", "hinge_start", 0);
    let list = client.request("textDocument/completion", place);
    let list = list.as_array().unwrap();
    assert!(list.iter().any(|item| item["label"] == "hinge_start"), "{list:?}");
    client.change("models/swing.scape", 2, &SWING.replace("robot.hinge", "robot.elbow"));
    let found = client.wait("models/swing.scape", |version, _| *version == 2);
    assert_eq!(code(&found[0]), "unknown-name");
    client.change("models/swing.scape", 3, SWING);
    client.wait("models/swing.scape", |version, list| *version == 3 && list.is_empty());

    // A mistake in the description shows there, until it is corrected.
    let path = client.directory.join("robots/arm.urdf");
    fs::write(&path, ARM.replace("<child link=\"rod\"/>", "<child link=\"rode\"/>")).unwrap();
    report(&mut client, "robots/arm.urdf");
    let found = client.wait("robots/arm.urdf", |_, list| !list.is_empty());
    assert_eq!(found[0]["severity"], 1);
    fs::write(&path, ARM).unwrap();
    report(&mut client, "robots/arm.urdf");
    client.wait("robots/arm.urdf", |_, list| list.is_empty());
    client.wait("models/swing.scape", |_, list| list.is_empty());
}

/// A pyramid with a corner at the origin.
const CORNER: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 3 2\nf 1 2 4\nf 1 4 3\nf 2 3 4\n";

/// Only with the setting are the files of meshes looked at, so a missing one
/// shows then.
#[test]
fn the_folder_of_meshes_is_a_setting() {
    let shape = "<link name=\"rod\"><collision><geometry>
        <mesh filename=\"package://parts/corner.obj\"/></geometry></collision>";
    let arm = ARM.replace("<link name=\"rod\">", shape);
    let files =
        [("models/swing.scape", SWING), ("arm.urdf", &arm), ("shapes/parts/corner.obj", CORNER)];
    let options =
        |meshes: &str| json!({ "roots": ["models"], "robots": ["arm.urdf"], "meshes": meshes });
    let mut client = Client::new("meshes", &files, options("models"));
    client.open("models/swing.scape");
    let found = client.wait("arm.urdf", |_, list| !list.is_empty());
    assert_eq!((found.len(), &found[0]["severity"]), (1, &json!(2)), "{found:?}");
    assert!(found[0]["message"].as_str().unwrap().contains("corner.obj"), "{found:?}");
    for meshes in ["shapes", ""] {
        let settings = |own: &str| json!({ "settings": { "rustscape": options(own) } });
        client.notify("workspace/didChangeConfiguration", settings(meshes));
        client.wait("arm.urdf", |_, list| list.is_empty());
        client.notify("workspace/didChangeConfiguration", settings("models"));
        client.wait("arm.urdf", |_, list| !list.is_empty());
    }
    // A folder that does not exist is a mistake.
    let settings = json!({ "settings": { "rustscape": options("nowhere") } });
    client.notify("workspace/didChangeConfiguration", settings);
    let found = client.wait("arm.urdf", |_, list| list.iter().any(|own| own["severity"] == 1));
    assert!(found[0]["message"].as_str().unwrap().contains("nowhere"), "{found:?}");
}

/// A unit with one input and one output. It has no library, which an editor
/// does not need.
const UNIT: &str = "<fmiModelDescription fmiVersion=\"2.0\" modelName=\"lag\" guid=\"lag\">
<ModelExchange modelIdentifier=\"lag\"/>
<UnitDefinitions><Unit name=\"V\"><BaseUnit kg=\"1\" m=\"2\" s=\"-3\" A=\"-1\"/></Unit></UnitDefinitions>
<ModelVariables>
<ScalarVariable name=\"u\" valueReference=\"0\" causality=\"input\"><Real start=\"0\" unit=\"V\"/></ScalarVariable>
<ScalarVariable name=\"y\" valueReference=\"1\" causality=\"output\"><Real unit=\"V\"/></ScalarVariable>
</ModelVariables>
<ModelStructure><Outputs><Unknown index=\"2\"/></Outputs></ModelStructure>
</fmiModelDescription>
";

const USER: &str = "component user
  components
    part = shaper;
  end
  outputs
    y = {0, 'V'};
  end
  equations
    part.u == {1, 'V'};
    y == part.y;
  end
end
";

fn write_unit(path: &Path) {
    let mut writer = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("modelDescription.xml", options).unwrap();
    writer.write_all(UNIT.as_bytes()).unwrap();
    writer.finish().unwrap();
}

#[test]
fn simulation_units_are_parts_of_a_project() {
    let mut client = Client::without_start("unit", &[("user.scape", USER)]);
    write_unit(&client.directory.join("lag.fmu"));
    client.initialize(json!({ "units": ["shaper=lag.fmu"] }));
    client.open("user.scape");
    let found = client.wait("user.scape", |version, _| *version == 1);
    assert_eq!(found, Vec::<Value>::new());

    // The text that describes it can be read but not changed.
    let place = client.at("user.scape", "shaper", 0);
    let found = client.request("textDocument/definition", place.clone());
    let uri = found["uri"].as_str().unwrap().to_owned();
    assert_eq!(uri, "rustscape:/units/shaper.scape");
    let text = client.request("rustscape/text", json!({ "uri": uri }));
    assert_eq!(text_of(text.as_str().unwrap(), &found["range"]), "shaper");
    let mut change = place;
    change["newName"] = "other".into();
    let answer = client.answer("textDocument/rename", change);
    let reason = answer["error"]["message"].as_str().unwrap();
    assert!(reason.contains("simulation unit"), "{reason}");

    client.change("user.scape", 2, &USER.replace("y = {0, 'V'}", "y = {0, 'A'}"));
    let found = client.wait("user.scape", |version, _| *version == 2);
    assert_eq!(code(&found[0]), "unit-mismatch");

    let settings = json!({ "settings": { "rustscape": { "units": ["shaper=gone.fmu"] } } });
    client.notify("workspace/didChangeConfiguration", settings);
    let found = client.wait("gone.fmu", |_, list| !list.is_empty());
    assert_eq!(code(&found[0]), "unreadable");
}

#[cfg(unix)]
mod compiled {
    use super::*;

    include!("../../rustscape-osdi/tests/library/build.rs");

    const LAMP: &str = "component lamp
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    r = foundation.electrical.elements.resistor(R = {1, 'kOhm'});
    d = diode(is = {2e-15, 'A'});
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, r.p);
    connect(r.n, d.a);
    connect(d.c, s.n, g.V);
  end
end
";

    /// The names that nothing defines, after everything was looked at.
    fn unknown(client: &mut Client) -> Vec<Value> {
        client.open("lamp.scape");
        client.wait("lamp.scape", |version, _| *version == 1)
    }

    #[test]
    fn only_arguments_load_native_code() {
        let directory = Client::directory("osdi", &[("lamp.scape", LAMP)]);
        let library = directory.join("parts.osdi");
        // It leaves this file when it is loaded.
        let trace = directory.join("loaded");
        compile_models(5, &library, &trace);
        assert!(!trace.exists());

        // Neither the file in the folder nor any setting loads it.
        let mut client = Client::with_arguments(&directory, &[]);
        let options = json!({ "osdi": [library], "osdiLibraries": [library], "libraries": ["."] });
        client.initialize(options.clone());
        assert_eq!(code(&unknown(&mut client)[0]), "unknown-name");
        let mut settings = options;
        settings["units"] = json!(["parts.osdi"]);
        settings["robots"] = json!(["parts.osdi"]);
        settings["verilog"] = json!(["parts.osdi"]);
        let settings = json!({ "settings": { "rustscape": settings } });
        client.notify("workspace/didChangeConfiguration", settings);
        client.wait("parts.osdi", |_, list| !list.is_empty());
        assert_eq!(client.end(), Some(0));
        assert!(!trace.exists());

        // The program starts in the folder, so this could be anyone's file.
        let short = ["--osdi".as_ref(), "parts.osdi".as_ref()];
        let mut client = Client::with_arguments(&directory, &short);
        client.initialize(Value::Null);
        let told = loop {
            let message = client.next();
            if message["method"] == "window/showMessage" {
                break message["params"]["message"].clone();
            }
        };
        assert!(told.as_str().unwrap().contains("complete path"), "{told}");
        assert_eq!(code(&unknown(&mut client)[0]), "unknown-name");
        assert!(!trace.exists());

        let long = ["--osdi".as_ref(), library.as_os_str()];
        let mut client = Client::with_arguments(&directory, &long);
        client.initialize(Value::Null);
        assert_eq!(unknown(&mut client), Vec::<Value>::new());
        assert!(trace.exists());
    }
}
