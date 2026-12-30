//! Runs in the whole window, with the real engines.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, TestAppContext};

use super::*;
use crate::desk::{Desk, open};
use crate::results::Shown;
use crate::work::SHOWN;

mod live;
mod why;

impl Desk<'_> {
    fn shell<R>(
        &mut self,
        act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) -> R,
    ) -> R {
        let shell = self.shell.clone();
        let done = self.cx.update(|window, cx| shell.update(cx, |own, cx| act(own, window, cx)));
        self.cx.run_until_parked();
        done
    }

    fn wait(&mut self, wanted: impl Fn(&Shell, &App) -> bool) {
        let begin = Instant::now();
        while !self.shell(|own, _, cx| wanted(own, cx)) {
            assert!(begin.elapsed().as_secs() < 240, "this did not happen");
            std::thread::sleep(Duration::from_millis(5));
            self.cx.run_until_parked();
        }
    }

    /// Runs the model and waits for all curves that are shown.
    fn run(&mut self) -> String {
        self.shell(|own, window, cx| own.begin(&Run, window, cx));
        self.wait(|own, cx| {
            let idle = own.sides.iter().all(|own| own.runner.read(cx).is_idle());
            idle && own.waits.is_none() && own.results.read(cx).is_whole()
        });
        self.shell(|own, _, cx| own.said(cx).to_string())
    }

    fn write(&mut self, settings: &[(&str, &str)]) {
        let settings = settings.to_vec();
        self.shell(|own, window, cx| {
            own.settings.update(cx, |own, cx| own.write(&settings, window, cx));
        });
    }

    fn curves(&mut self) -> Vec<Shown> {
        self.shell(|own, _, cx| own.results.read(cx).read())
    }

    /// The file with all results of a run.
    fn table(&mut self, which: Which) -> String {
        let runner = self.shell(|own, _, _| own.sides[which as usize].runner.clone());
        let found = Rc::new(Cell::new(None));
        let heard = found.clone();
        let _heard = self.cx.update(|_, cx| {
            cx.subscribe(&runner, move |_, gave: &Gave, _| {
                if let Gave::Table(own) = gave {
                    heard.set(Some(String::from_utf8(own.clone()).unwrap()));
                }
            })
        });
        self.cx.update(|_, cx| runner.update(cx, |own, _| own.table()));
        let begin = Instant::now();
        loop {
            self.cx.run_until_parked();
            if let Some(own) = found.take() {
                return own;
            }
            assert!(begin.elapsed().as_secs() < 60);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Puts another text into the editor.
    fn load(&mut self, text: &str) {
        let editor = self.text();
        self.cx.update(|window, cx| {
            editor.update(cx, |own, cx| own.replace_all(text.to_owned(), window, cx));
        });
        self.settle();
    }

    /// Selects a part and waits for its faults.
    fn select(&mut self, part: &str) {
        let part = part.to_owned();
        self.shell(|own, _, cx| own.show(&part, cx));
        self.wait(|own, cx| own.faults.read(cx).known(cx).is_some());
    }

    fn choose(&mut self, fault: &str, values: &[(&str, &str)]) {
        self.shell(|own, window, cx| {
            own.faults.update(cx, |own, cx| {
                let known = own.known(cx).unwrap().iter().find(|own| own.name == fault);
                let known = known.unwrap().clone();
                own.choose(&known, true, window, cx);
                for (name, value) in values {
                    own.write(fault, name, value, window, cx);
                }
            });
        });
    }
}

fn last(curves: &[Shown], name: &str) -> (f64, Option<f64>) {
    let own = curves.iter().find(|own| own.name == name).unwrap();
    let last = |own: &[(f64, f64)]| own.last().unwrap().1;
    (last(&own.main), own.healthy.as_deref().map(last))
}

#[gpui::test]
fn settings_change_how_the_first_model_runs(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    assert!(desk.run().starts_with("Ended at 0.5 s with "));
    let usual = desk.curves();
    assert_eq!(usual.iter().map(|own| &*own.name).collect::<Vec<_>>(), SHOWN);

    desk.write(&[("fixed-step", "0.1 ms"), ("method", "trapezoidal"), ("stop", "50 ms")]);
    // The start and 500 steps.
    assert!(desk.run().starts_with("Ended at 0.05 s with 501 rows"));
    let fixed = last(&desk.curves(), "rotor.w").0;
    desk.write(&[("fixed-step", ""), ("method", "bdf"), ("rtol", "1e-9"), ("atol", "1e-12")]);
    desk.run();
    let exact = last(&desk.curves(), "rotor.w").0;
    assert!((fixed / exact - 1.0).abs() < 1e-5, "{fixed} and {exact}");

    desk.write(&[("rtol", "small")]);
    assert_eq!(desk.run(), "The relative tolerance must be a number such as 1e-6");
    desk.write(&[("rtol", ""), ("max-step", "5 V")]);
    assert_eq!(desk.run(), "The model did not run");
}

#[gpui::test]
fn a_fault_is_compared_with_the_healthy_motor_and_leaves_the_text_alone(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let text = desk.now();
    desk.select("winding");
    desk.choose("winding.open", &[("from", "0.2 s"), ("until", "0.3 s")]);
    let said = desk.run();
    assert!(said.starts_with("With faults: Ended at 0.5 s"), "{said}");
    let curves = desk.curves();
    let current = curves.iter().find(|own| own.name == "winding.i").unwrap();
    let at = |list: &[(f64, f64)], time: f64| list[list.partition_point(|own| own.0 <= time) - 1].1;
    let healthy = current.healthy.as_ref().unwrap();
    assert!((at(&current.main, 0.19) - at(healthy, 0.19)).abs() < 1e-3);
    assert!(at(&current.main, 0.29).abs() < 1e-3 && at(healthy, 0.29) > 0.1);
    assert_eq!(desk.now(), text);

    // The healthy run is still there, so only the other one runs again.
    desk.choose("winding.open", &[("from", "0.4 s"), ("until", "")]);
    let count = |own: &mut Desk<'_>| {
        own.shell(|own, _, cx| own.sides.each_ref().map(|own| own.runner.read(cx).count()))
    };
    let before = count(&mut desk);
    desk.run();
    assert_eq!(count(&mut desk), [before[0], before[1] + 1]);
    let (faulty, healthy) = last(&desk.curves(), "winding.i");
    assert!(faulty.abs() < 1e-3 && healthy.unwrap() > 0.1);

    // Without faults there is one run again.
    desk.shell(|own, _, cx| own.faults.update(cx, Faults::clear));
    assert!(desk.run().starts_with("Ended at 0.5 s"));
    assert!(last(&desk.curves(), "winding.i").1.is_none());
}

#[gpui::test]
fn a_fault_of_another_model_leaves_no_old_curves(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.select("winding");
    desk.choose("winding.open", &[]);
    desk.run();
    assert!(desk.curves()[0].healthy.is_some());
    let other = desk.now().replace("winding", "wire");
    desk.load(&other);
    let said = desk.run();
    assert!(said.starts_with("With faults: The model has a mistake. Healthy: Ended"), "{said}");
    let curves = desk.curves();
    assert_eq!(curves.iter().map(|own| &*own.name).collect::<Vec<_>>(), ["rotor.w"]);
    assert!(curves[0].healthy.is_none() && curves[0].main.last().unwrap().1 > 200.0);
}

#[gpui::test]
fn a_drive_that_loses_a_phase_is_as_slow_as_its_study_says(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.load(include_str!("../../../packs/electronics/examples/drive_loses_a_phase.scape"));
    desk.write(&[("stop", "4 s"), ("interval", "10 ms")]);
    desk.select("motor");
    desk.choose("motor.lost_phase", &[("from", "1 s")]);
    desk.run();
    let (faulty, healthy) = last(&desk.curves(), "speed");
    // The table of docs/fault-studies.md.
    assert!((healthy.unwrap() - 195.645).abs() < 0.01, "{healthy:?}");
    assert!((faulty - 119.376).abs() < 0.01, "{faulty}");
}

#[gpui::test]
fn a_run_that_fails_leads_to_the_part(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let wrong = desk.now().replace("resistor(R = R)", "resistor(R = {-1, 'Ohm'})");
    desk.load(&wrong);
    assert_eq!(desk.run(), "The model has a mistake");
    let part = desk.shell(|own, _, cx| {
        let messages = own.document.read(cx).messages();
        let parts: Vec<String> = vec!["coil".into(), "winding".into()];
        crate::results::part_of(&messages[0], &parts).cloned()
    });
    assert_eq!(part.as_deref(), Some("winding"));
    desk.shell(|own, window, cx| {
        let (place, file) = (None, None);
        own.asked(&Asked::Show { place, file, part: Some("winding".into()) }, window, cx);
    });
    assert_eq!(desk.chosen(), ["winding"]);
}

#[gpui::test]
fn a_network_without_a_reference_leads_to_a_part_of_it(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let wrong = desk.now().replace("ground.V", "machine.n");
    desk.load(&wrong);
    desk.run();
    let (messages, part) = desk.shell(|own, _, cx| {
        let messages = own.document.read(cx).messages();
        let parts: Vec<String> = ["battery", "winding", "machine"].map(str::to_owned).to_vec();
        let own = messages.iter().find(|own| own.text.contains("reference")).cloned();
        (format!("{messages:?}"), crate::results::part_of(&own.unwrap(), &parts).cloned())
    });
    assert!(part.is_some(), "{messages}");
}

#[gpui::test]
fn an_arm_moves_as_its_joints_say(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.load(include_str!("../../../docs/examples/mechanisms/arm.scape"));
    desk.write(&[("stop", "2 s")]);
    desk.run();
    desk.wait(|own, cx| own.results.read(cx).scene().is_some());
    let table = desk.table(Which::Healthy);
    let table = columns(&table);
    let scene = desk.shell(|own, _, cx| own.results.read(cx).scene().unwrap());
    // The end of the arm is a place of its last body, which stays the same seen
    // from that body.
    let tip = |row: usize| {
        ["tip.x [m]", "tip.y [m]", "tip.z [m]"].map(|own| table[own][row].parse::<f64>().unwrap())
    };
    let times: Vec<f64> = table["time [s]"].iter().map(|own| own.parse().unwrap()).collect();
    let rows = [0, times.len() / 3, times.len() / 2, times.len() - 1];
    let seen = |body: usize, row: usize| {
        let pose = scene.poses_at(times[row])[body];
        #[expect(clippy::cast_possible_truncation, reason = "a picture")]
        let tip = tip(row).map(|own| own as f32);
        pose.seen(tip)
    };
    let same = |body: &usize| {
        let first = seen(*body, 0);
        rows.iter().all(|row| {
            let own = seen(*body, *row);
            own.iter().zip(first).all(|(a, b)| (a - b).abs() < 1e-4)
        })
    };
    let fixed: Vec<usize> = (0..scene.bodies.len()).filter(same).collect();
    assert_eq!(fixed.len(), 1, "{fixed:?}");
    assert_ne!(tip(0), tip(times.len() - 1));
}

/// The surface that is drawn at the origin is that of which the run says the height.
#[gpui::test]
fn the_sea_is_that_of_the_run(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.load(FLOAT);
    desk.write(&[("stop", "4 s")]);
    desk.run();
    desk.wait(|own, cx| own.results.read(cx).scene().is_some_and(|own| !own.is_live()));
    let table = desk.table(Which::Healthy);
    let table = columns(&table);
    let column =
        |name: &str| -> Vec<f64> { table[name].iter().map(|own| own.parse().unwrap()).collect() };
    let (times, surface) = (column("time [s]"), column("sea.surface [m]"));
    let scene = desk.shell(|own, _, cx| own.results.read(cx).scene().unwrap());
    let sea = scene.sea.as_ref().unwrap();
    for (time, height) in times.iter().zip(&surface) {
        let found = sea.height(*time, [0.0; 2]);
        assert!((found - height).abs() < 1e-9, "{found} {height} at {time}");
    }
    assert!(times.len() > 20 && surface.iter().any(|own| own.abs() > 0.2));
    // The line begins at the ground, and its points are those of the results.
    let last = times.len() - 1;
    let line = &scene.strung(times[last], &scene.poses_at(times[last]))[0];
    assert_eq!((line.len(), line[0]), (21, [60.0, 5.0, -30.0]));
    let z = column("line.z7 [m]")[last];
    assert!((f64::from(line[7][2]) - z).abs() < 1e-4, "{line:?} {z}");
}

/// A buoy at a chain in two waves.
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
end
";

/// The messages of a run stay when a question about a radio circuit, which was wrong
/// before that run, is right afterwards.
#[gpui::test]
fn a_radio_circuit_leaves_the_messages_of_a_run(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let text = include_str!("../../../packs/rf/examples/matching_network.scape");
    let ends = "  equations\n    assert(time < {5, 'ns'}, 'too late');\n  end\nend\n";
    let text = format!("{}{ends}", text.trim_end().strip_suffix("end").unwrap());
    let compute = |desk: &mut Desk<'_>| {
        desk.shell(|own, _, cx| own.compute(cx));
        desk.wait(|own, cx| !own.radio.read(cx).is_busy());
    };
    let said = |desk: &mut Desk<'_>| {
        desk.read(|own, _| own.messages().iter().map(|own| own.text.clone()).collect::<Vec<_>>())
    };
    desk.load(&text.replace("inductor(l =", "inductor(q ="));
    compute(&mut desk);
    assert!(said(&mut desk)[0].contains("no member `q`"));
    desk.load(&text);
    desk.write(&[("stop", "20 ns")]);
    desk.run();
    assert!(said(&mut desk)[0].contains("too late"));
    compute(&mut desk);
    assert!(said(&mut desk).iter().any(|own| own.contains("too late")), "the run said it");
}

const MODEL: &str = "component room
    components
        supply = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
        inside = chamber;
        ground = foundation.electrical.elements.reference;
    end
    connections
        connect(supply.p, inside.p);
        connect(supply.n, inside.n, ground.V);
    end
end
";
const CHAMBER: &str = "component chamber
    nodes
        p = foundation.electrical.electrical; % p:left
        n = foundation.electrical.electrical; % n:right
    end
    components
        lamp = foundation.electrical.elements.resistor(R = {5, 'Ohm'});
    end
    connections
        connect(p, lamp.p);
        connect(lamp.n, n);
    end
end
";

fn given(all: &[(&str, &str)]) -> crate::save::Given {
    all.iter().map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec())).collect()
}

#[gpui::test]
fn a_change_inside_a_part_changes_the_run(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let files = given(&[("chamber.scape", CHAMBER), ("room.scape", MODEL)]);
    desk.shell(|own, window, cx| own.take_files(Ok(files), window, cx));
    desk.settle();
    assert_eq!(desk.now(), MODEL);
    desk.write(&[("stop", "1 s")]);
    desk.shell(|own, _, cx| {
        own.results.update(cx, |own, cx| own.begin(vec!["inside.lamp.i".into()], cx));
    });
    assert!(desk.run().starts_with("Ended at 1 s"));
    assert!((last(&desk.curves(), "inside.lamp.i").0 - 2.0).abs() < 1e-9);
    // As a double click does it.
    let document = desk.document.clone();
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.enter("inside", cx)));
    desk.settle();
    assert_eq!(desk.now(), CHAMBER);
    desk.change(serde_json::json!({"act": "set", "block": "lamp", "parameter": "R",
        "value": "2", "unit": "Ohm"}));
    desk.until(|own, _| own.now().contains("{2, 'Ohm'}"));
    assert!(desk.run().starts_with("Ended at 1 s"));
    assert!((last(&desk.curves(), "inside.lamp.i").0 - 5.0).abs() < 1e-9);

    // The mistake is inside, and its message leads there from the model.
    let wrong = desk.now().replace("{2, 'Ohm'}", "{-2, 'Ohm'}");
    desk.load(&wrong);
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.up(0, cx)));
    desk.settle();
    assert_eq!(desk.run(), "The model has a mistake");
    desk.shell(|own, window, cx| {
        let part = Some("inside.lamp".into());
        own.asked(&Asked::Show { place: None, file: None, part }, window, cx);
    });
    desk.settle();
    assert_eq!((desk.now(), desk.chosen()), (wrong, vec!["lamp".to_owned()]));
}

#[gpui::test]
fn somebody_is_asked_before_changes_are_left(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let first = desk.now();
    let files = || Ok(given(&[("chamber.scape", CHAMBER), ("room.scape", MODEL)]));
    let is_asked = |own: &mut Desk<'_>| own.cx.update(gpui_component::WindowExt::has_active_dialog);
    desk.after("component motor");
    desk.cx.simulate_input("s");
    desk.settle();
    desk.shell(|own, window, cx| own.take_files(files(), window, cx));
    assert!(is_asked(&mut desk) && desk.now() != first);
    desk.cx.simulate_keystrokes("escape");
    desk.cx.run_until_parked();
    assert!(!is_asked(&mut desk) && desk.now() != first);
    desk.shell(|own, window, cx| own.take_files(files(), window, cx));
    // The keyboard is at the button that keeps the model.
    let place = desk.cx.debug_bounds("dialog-0").unwrap().bottom_right();
    let button = place - gpui::point(gpui::px(50.0), gpui::px(35.0));
    desk.cx.simulate_click(button, gpui::Modifiers::default());
    desk.settle();
    assert!(!is_asked(&mut desk));
    assert_eq!(desk.now(), MODEL);
    // Nothing is lost if the question comes for a model without changes.
    let work = desk.shell(|own, _, cx| own.work(cx));
    assert!(work.saved && work.files.len() == 2 && work.show.is_empty());
    assert_eq!(Work::linked(&work.plan()), Some(work.clone()));
    let again = Work::first();
    desk.shell(|own, window, cx| own.propose(again.clone(), window, cx));
    desk.settle();
    assert_eq!(desk.now(), first);
    assert_eq!(desk.shell(|own, _, cx| own.work(cx)), again);
    // Files that are no models change nothing.
    desk.shell(|own, window, cx| own.take_files(Ok(given(&[("a.txt", "x")])), window, cx));
    assert!(desk.shell(|own, _, cx| own.said(cx)).contains(".scape"));
    assert_eq!(desk.now(), first);
}

#[gpui::test]
fn what_is_done_during_a_change_waits_for_it(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let files = given(&[("room.scape", MODEL), ("chamber.scape", CHAMBER)]);
    desk.shell(|own, window, cx| own.take_files(Ok(files), window, cx));
    desk.settle();
    let set = |own: &mut Desk<'_>, unit: &str| {
        own.change(serde_json::json!({"act": "set", "block": "supply", "parameter": "v0",
            "value": "20", "unit": unit}));
    };
    // A link has the change that the engine still works on.
    set(&mut desk, "V");
    desk.shell(|own, _, cx| own.share(cx));
    desk.wait(|own, _| own.waits.is_none());
    let said = desk.shell(|own, _, cx| own.said(cx).to_string());
    assert!(Work::linked(&said).unwrap().files[0].text.contains("{20, 'V'}"), "{said}");

    // An own copy is such a change too, and a run waits for it.
    let document = desk.document.clone();
    desk.cx.update(|_, cx| {
        let part = "foundation.electrical.sources.dc_voltage".to_owned();
        document.update(cx, |own, cx| own.show(Some(part), cx));
    });
    desk.until(|own, _| own.shown().is_some() && own.is_current());
    desk.cx.update(|_, cx| document.update(cx, Document::copy_own));
    assert!(desk.read(|own, _| own.is_changing()));
    desk.write(&[("stop", "1 s")]);
    assert!(desk.run().starts_with("Ended at 1 s"));
    assert_eq!(desk.read(|own, _| own.files().len()), 3);

    // No other model is opened if the last change is refused. The window goes on
    // with this one, and does not wait for the other one.
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.up(0, cx)));
    desk.until(|own, _| own.is_model() && own.is_current());
    let now = desk.now();
    set(&mut desk, "kg");
    desk.shell(|own, _, cx| own.replace(Work::first(), cx));
    desk.until(|own, _| !own.is_changing());
    desk.shell(|own, _, _| assert!(own.opening.is_none()));
    assert_eq!(desk.now(), now);
}

#[gpui::test]
fn a_run_of_the_model_before_gives_no_curves_to_the_next_one(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.write(&[("stop", "1e5 s"), ("max-step", "1 ms")]);
    desk.shell(|own, window, cx| own.begin(&Run, window, cx));
    desk.wait(|own, cx| own.sides[0].runner.read(cx).done() > 0.0);
    let files = given(&[("room.scape", MODEL), ("chamber.scape", CHAMBER)]);
    desk.shell(|own, window, cx| own.take_files(Ok(files), window, cx));
    desk.settle();
    desk.shell(|own, _, cx| {
        assert!(own.is_idle(cx) && own.results.read(cx).read().is_empty());
        assert_eq!(own.said(cx), "Opened room");
    });
    // Values that only the link has are named.
    let plan = r#"{"text":"component a\nend\n","set":"R = 5 Ohm"}"#;
    desk.shell(|own, window, cx| own.propose(Work::linked(plan).unwrap(), window, cx));
    desk.settle();
    assert!(desk.shell(|own, _, cx| own.said(cx)).contains("R = 5 Ohm"));
}

#[gpui::test]
fn a_name_that_is_still_written_belongs_to_the_part_where_it_began(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    // Both files have a part with this name.
    let room = MODEL.replace("supply", "lamp");
    let files = given(&[("room.scape", &room), ("chamber.scape", CHAMBER)]);
    desk.shell(|own, window, cx| own.take_files(Ok(files), window, cx));
    desk.settle();
    let document = desk.document.clone();
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.enter("inside", cx)));
    desk.settle();
    let rename = |own: &mut Desk<'_>, name: &str| {
        own.click("lamp", gpui::Modifiers::default());
        own.cx.simulate_keystrokes("f2");
        own.cx.simulate_input(name);
    };
    rename(&mut desk, "bulb");
    desk.cx.update(|_, cx| document.update(cx, |own, cx| own.up(0, cx)));
    desk.until(|own, _| own.is_model() && own.is_current() && !own.is_changing());
    desk.settle();
    assert_eq!(desk.now(), room);
    let files = desk.read(|own, _| own.files());
    assert!(files[1].text.contains("bulb = foundation"), "{files:?}");

    // A run has the name too.
    rename(&mut desk, "battery");
    desk.write(&[("stop", "1 s")]);
    assert!(desk.run().starts_with("Ended at 1 s"));
    assert!(desk.shell(|own, _, _| own.ran().contains("battery = ")));
}

/// The columns of a file by their titles.
fn columns(table: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut lines = table.lines().map(|own| own.split(','));
    let mut all: Vec<(&str, Vec<&str>)> =
        lines.next().unwrap().map(|own| (own, Vec::new())).collect();
    for line in lines {
        all.iter_mut().zip(line).for_each(|(own, value)| own.1.push(value));
    }
    all.into_iter().collect()
}

/// One example of each field of the page that runs models, with its end if the
/// text does not say it, and a fault.
const EXAMPLES: [(&str, &str, Option<&str>); 8] = [
    ("docs/examples/motor.scape", "0.5 s", None),
    ("packs/driveline/examples/closing_clutch.scape", "", None),
    ("docs/examples/mechanisms/arm.scape", "5 s", None),
    ("crates/rustscape-lang/library/examples/thermal/heated_room.scape", "", None),
    ("packs/fluid_power/examples/switched_cylinder.scape", "", None),
    ("packs/vehicle/examples/braking.scape", "", None),
    ("packs/electronics/examples/servo_arm.scape", "", None),
    ("packs/electronics/examples/drive_loses_a_phase.scape", "0.2 s", Some("motor.lost_phase")),
];

/// Needs the command line in `RUSTSCAPE_COMMAND`, such as `target/debug/rustscape`.
#[gpui::test]
#[ignore = "needs the command line"]
fn the_window_records_what_the_command_line_does(cx: &mut TestAppContext) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let command = root.join(std::env::var("RUSTSCAPE_COMMAND").unwrap());
    let mut desk = open(cx);
    for (name, stop, fault) in EXAMPLES {
        let path = root.join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        let said = text.split_once("% Run:").map(|own| own.1.lines().next().unwrap().trim());
        let stop = if stop.is_empty() { said.unwrap() } else { stop };
        desk.load(&text);
        desk.write(&[("stop", stop), ("rtol", "1e-7"), ("atol", "1e-10")]);
        let mut options = vec!["--stop", stop, "--rtol", "1e-7", "--atol", "1e-10", "--energy"];
        let mut which = Which::Healthy;
        let begin = fault.map(|own| format!("{own}(from = 0.1 s)"));
        if let (Some(fault), Some(begin)) = (fault, &begin) {
            desk.select(crate::faults::part(fault));
            desk.choose(fault, &[("from", "0.1 s")]);
            options.extend(["--fault", begin]);
            which = Which::Faulty;
        }
        let said = desk.run();
        let own = desk.table(which);
        let mut done = std::process::Command::new(&command);
        let done = done.arg("run").arg(&path).args(&options).output().unwrap();
        let other = String::from_utf8(done.stdout.clone()).unwrap();
        let (own, other) = (columns(&own), columns(&other));
        assert!(!own.is_empty() && own.keys().eq(other.keys()), "{said}: {done:?}");
        let differ = own.iter().filter(|(name, values)| other[*name] != **values).count();
        println!("{name}: {} columns, {differ} differ. {said}", own.len());
        assert_eq!(differ, 0);
    }
}
