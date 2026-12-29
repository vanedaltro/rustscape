//! The sea and mooring lines in the data for pictures.

use std::fmt::Write as _;

use rustscape::session::{CompileOptions, Options, Project, Simulation, ViewOptions, WatchOptions};
use rustscape::waves::{Sea, Wave};
use serde_json::Value;

use crate::close;

/// A buoy at a chain, 30 m deep, in two waves from different sides.
const FLOAT: &str = "mechanism float
  bodies
    buoy = sphere({10, 't'}, {2, 'm'});
  end
  joints
    heave = prismatic(ground, buoy, [0 0 1], start = {0.3, 'm'});
  end
  contacts
    sea = waves(frequencies = {[0.8 1.3], 'rad/s'}, amplitudes = {[0.6 0.3], 'm'}, ...
      phases = {[1 2], 'rad'}, directions = {[0.5 -1], 'rad'}, depth = {30, 'm'}, ...
      soft_start = {2, 's'});
    water = pressure(buoy, {1025, 'kg/m^3'});
    line = mooring_line(ground, buoy, {75, 'm'}, {20, 'kg/m'}, {50, 'mm'}, {5e7, 'N'}, ...
      on_first = {[60 5 -30], 'm'}, on_second = {[1.5 0 -1], 'm'});
  end
end";
const TWO: &str = "component two
  components
    a = float;
    b = float;
  end
end";

fn sea() -> Sea {
    let wave =
        |frequency, amplitude, phase, direction| Wave { frequency, amplitude, phase, direction };
    let mut own = Sea::of(vec![wave(0.8, 0.6, 1.0, 0.5), wave(1.3, 0.3, 2.0, -1.0)], 30.0, 9.80665);
    own.soft_start = 2.0;
    own
}

fn begun(name: &str, options: &Options) -> Simulation {
    let mut project = Project::from_text("float.scape", FLOAT);
    project.add_text("two.scape", TWO);
    let model = project.model(Some(name), &[]).unwrap();
    model.compile(&CompileOptions::default()).unwrap().simulate(options).unwrap()
}

fn run(name: &str, options: &Options) -> Simulation {
    let mut own = begun(name, options);
    own.run().unwrap();
    own
}

/// Bytes from text in base 64.
fn bytes(own: &Value) -> Vec<u8> {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut all, mut bits, mut count) = (Vec::new(), 0_u32, 0);
    for letter in own.as_str().unwrap().trim_end_matches('=').chars() {
        bits = bits << 6 | u32::try_from(LETTERS.find(letter).unwrap()).unwrap();
        count += 6;
        if count >= 8 {
            count -= 8;
            all.push((bits >> count & 255).try_into().unwrap());
        }
    }
    all
}

fn singles(own: &Value) -> Vec<f64> {
    bytes(own).as_chunks().0.iter().map(|own| f32::from_le_bytes(*own).into()).collect()
}

fn doubles(own: &Value) -> Vec<f64> {
    bytes(own).as_chunks().0.iter().map(|own| f64::from_le_bytes(*own)).collect()
}

/// The height by the numbers that a page gets.
fn height(sea: &Value, time: f64, x: f64, y: f64) -> f64 {
    let waves = doubles(&sea["waves"]);
    let sum: f64 = waves
        .as_chunks()
        .0
        .iter()
        .map(|[w, a, phase, along, across]| a * (w * time - along * x - across * y + phase).cos())
        .sum();
    sum * rustscape::waves::soft_start(time, sea["soft_start"].as_f64().unwrap())
}

#[test]
fn a_page_gets_the_sea_of_the_run() {
    let own = run("float", &Options { interval: Some(0.1), ..Options::until(4.0) });
    let data: Value = serde_json::from_str(&own.motion().unwrap()).unwrap();
    for (time, x, y) in [(0.5, 3.0, 1.0), (3.0, -20.0, 7.5), (4.0, 0.0, 100.0)] {
        close(height(&data["sea"], time, x, y), sea().height_at(time, x, y), 1e-9);
    }
    // The run itself says how high the water is at the origin.
    let results = own.results();
    let times = results.times().unwrap();
    let surface = results.values("sea.surface", None).unwrap();
    for row in [3, 11, 25, 40] {
        close(height(&data["sea"], times[row], 0.0, 0.0), surface[row], 1e-9);
    }
    assert!(surface.iter().any(|own| own.abs() > 0.2));
}

#[test]
fn a_page_gets_the_points_of_lines() {
    let own = run("two", &Options { interval: Some(0.1), ..Options::until(1.0) });
    let data: Value = serde_json::from_str(&own.motion().unwrap()).unwrap();
    let strands = data["strands"].as_array().unwrap();
    let ends = |k: usize| strands[k]["ends"].as_array().unwrap().iter().map(|own| own[0].as_u64());
    // Each float has its ground and its buoy.
    assert_eq!(ends(0).collect::<Vec<_>>(), [Some(0), Some(1)]);
    assert_eq!(ends(1).collect::<Vec<_>>(), [Some(2), Some(3)]);
    assert_eq!((&strands[1]["name"], &strands[1]["between"]), (&"b.line".into(), &19.into()));
    let bends = singles(&data["bends"]);
    assert_eq!(bends.len(), 11 * 2 * 19 * 3);
    let z = own.results().values("b.line.z7", None).unwrap();
    for (row, z) in z.iter().enumerate() {
        close(bends[(row * 38 + 19 + 6) * 3 + 2], *z, 1e-5);
    }
    // Lines are not worth an error if somebody did not record their points.
    let options = Options { record: vec!["*.heave.*".into()], ..Options::until(0.1) };
    let data: Value = serde_json::from_str(&run("two", &options).motion().unwrap()).unwrap();
    assert!(data["sea"].is_object() && data["strands"].is_null() && data["bends"].is_null());
}

#[test]
fn pictures_of_a_run_that_goes_on_have_the_lines() {
    let mut own = begun("two", &Options::until(1.0));
    let mut watch = own.watch(&WatchOptions::of(&["a.heave.q"])).unwrap();
    let shapes: Value = serde_json::from_str(&own.shapes().unwrap()).unwrap();
    close(height(&shapes["sea"], 3.0, 5.0, 6.0), sea().height_at(3.0, 5.0, 6.0), 1e-9);
    assert_eq!(shapes["strands"].as_array().unwrap().len(), 2);
    own.advance_to(0.5).unwrap();
    let picture = watch.latest().unwrap();
    assert_eq!((picture.values.len(), picture.bends.len()), (1, 38));
    assert_eq!(picture.values[0], own.value("a.heave.q", None).unwrap());
    for (axis, name) in ["b.line.x3", "b.line.y3", "b.line.z3"].iter().enumerate() {
        assert_eq!(picture.bends[19 + 2][axis], own.value(name, None).unwrap());
    }
    let json: Value = serde_json::from_str(&picture.to_json()).unwrap();
    assert_eq!(singles(&json["bends"]).len(), 38 * 3);
    let page = own.watch_page(&watch, None).unwrap();
    assert!(page.contains("\"sea\":{") && page.contains("\"strands\":["));
    // Another page tells a stage the places of bodies only.
    let stage = own.stage_within(1_000_000).unwrap().page;
    assert!(stage.contains("\"sea\":{") && !stage.contains("\"strands\":["));
}

#[test]
fn lines_count_for_the_size_of_a_page() {
    let own = run("float", &Options { interval: Some(0.002), ..Options::until(1.0) });
    let whole = own.view(&ViewOptions::default()).unwrap();
    for limit in [100_000, 150_000, 1_000_000] {
        let page = own.view_within(&ViewOptions::default(), limit).unwrap().page;
        assert!(page.len() <= limit, "{} of {limit}", page.len());
        assert!(page.len() > limit * 9 / 10 || page == whole, "{} of {limit}", page.len());
    }
}

/// Run with `RUSTSCAPE_BROWSER` as `view::a_browser_shows_the_page`.
#[test]
#[ignore = "needs Node and a browser"]
fn a_browser_shows_the_sea() {
    let own = run("float", &Options { interval: Some(0.1), ..Options::until(4.0) });
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let page = folder.join("sea.html");
    own.save_view(&page, &ViewOptions::default()).unwrap();
    let browser = std::env::var_os("RUSTSCAPE_BROWSER").expect("RUSTSCAPE_BROWSER is not set");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/session/browser.mjs");
    let done = std::process::Command::new("node")
        .args([script.as_ref(), browser.as_os_str(), page.as_os_str()])
        .args(std::env::var_os("RUSTSCAPE_PICTURE"))
        .output()
        .unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert!(done.status.success(), "{said}{}", String::from_utf8_lossy(&done.stderr));
    // Each line has a time and the place of a corner of the surface in the page.
    let (mut count, mut most, mut wrong) = (0, 0.0_f64, String::new());
    for line in said.lines().filter_map(|own| own.strip_prefix("sea ")) {
        let numbers: Vec<f64> = line.split(' ').map(|own| own.parse().unwrap()).collect();
        let [time, x, y, z] = numbers[..] else { panic!("{line}") };
        let height = sea().height_at(time, x, y);
        if (height - z).abs() > 1e-5 {
            writeln!(wrong, "{z} at {x}, {y} and {time} s is not {height}").unwrap();
        }
        (count, most) = (count + 1, most.max(z.abs()));
    }
    assert!(wrong.is_empty() && count >= 60 && most > 0.3, "{count} {most}\n{wrong}");
}
