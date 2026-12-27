//! From a CAD file to a motion, in the whole window with the real engines.

use gpui::{Modifiers, Pixels, Point, TestAppContext};

use super::*;
use crate::desk::{Desk, open};
use crate::save::Given;

/// A wall, a bar that hangs on it, and a bob on the bar. What draws them is
/// `clock` in the tests of the crate `rustscape-step`.
const CLOCK: &[u8] = include_bytes!("../../check/files/clock.step");
/// The same with a larger bob and with a hook.
const NEW: &[u8] = include_bytes!("../../check/files/clock_new.step");

fn given(name: &str, bytes: &[u8]) -> Given {
    vec![(name.to_owned(), bytes.to_vec())]
}

impl Desk<'_> {
    fn parts(&mut self) -> Entity<PartsView> {
        self.cx.update(|_, cx| self.shell.read(cx).parts().clone())
    }

    fn view<R>(
        &mut self,
        act: impl FnOnce(&mut PartsView, &mut Window, &mut Context<PartsView>) -> R,
    ) -> R {
        let parts = self.parts();
        let done = self.cx.update(|window, cx| parts.update(cx, |own, cx| act(own, window, cx)));
        self.cx.run_until_parked();
        done
    }

    /// Lets time pass until the view is so.
    fn sees(&mut self, wanted: impl Fn(&PartsView) -> bool) {
        let parts = self.parts();
        self.until(|_, cx| wanted(parts.read(cx)));
    }

    fn give(&mut self, given: Given) {
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            shell.update(cx, |own, cx| own.take_files(Ok(given), window, cx));
        });
        self.cx.run_until_parked();
    }

    fn told(&mut self) -> String {
        self.cx.update(|_, cx| self.shell.read(cx).told(cx).to_string())
    }

    /// Writes a density with the keyboard.
    fn dense(&mut self, density: &str) {
        self.view(|own, window, cx| {
            own.density.update(cx, |own, cx| {
                own.set_value("", window, cx);
                own.focus(window, cx);
            });
        });
        self.cx.simulate_input(density);
        self.cx.run_until_parked();
    }

    /// Opens the clock with a density and makes a model of it.
    fn clock(&mut self) {
        self.give(given("clock.step", CLOCK));
        self.sees(|own| own.answer.is_some() && own.scene.is_some());
        self.dense("2700 kg/m^3");
        self.view(|own, _, cx| own.write(false, cx));
        self.until(|own, _| own.now().starts_with("mechanism clock"));
        self.settle();
        self.sees(|own| own.open.is_some());
    }

    /// Where a place in space is in the window.
    fn on_stage(&mut self, place: [f64; 3]) -> Point<Pixels> {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        self.view(|own, _, _| {
            let eye = own.stage.eye([0.0; 3]);
            own.stage.place(&eye, single(place)).unwrap()
        })
    }
}

#[gpui::test]
fn a_file_becomes_a_model_that_moves(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let motor = desk.now();
    desk.give(given("clock.step", CLOCK));
    desk.sees(|own| own.answer.is_some() && own.scene.is_some());
    let answer = desk.view(|own, _, _| own.answer.clone().unwrap());
    let names: Vec<&str> = answer.parts.iter().map(|own| &*own.name).collect();
    assert_eq!(names, ["wall", "bar", "bob"]);
    assert!(answer.parts.iter().all(|own| own.mass.is_none()));
    // Nothing is in the model yet, and without a density nothing can be.
    assert!(desk.read(|own, _| own.shapes().is_empty() && !own.is_changed()));
    desk.view(|own, _, cx| own.write(false, cx));
    desk.sees(|own| own.wrong.is_some());
    assert_eq!(desk.now(), motor);

    desk.dense("2700 kg/m^3");
    desk.sees(|own| own.answer.as_ref().is_some_and(|own| own.parts[0].mass.is_some()));
    let answer = desk.view(|own, _, _| own.answer.clone().unwrap());
    // By hand from the sizes in the drawing.
    let pi = std::f64::consts::PI;
    let wall = 80.0 * 60.0 * 10.0 - pi * 25.0 * 10.0;
    assert!((answer.parts[0].mass.unwrap().mass - 2.7e-6 * wall).abs() < 1e-12);
    desk.clock();
    assert_eq!(desk.read(|own, _| own.shapes().names()), "clock.step");
    assert!(desk.read(|own, _| own.is_changed()), "it is in no file yet");
    let first = desk.now();
    assert_eq!(desk.view(|own, _, _| own.offered()), [0, 1]);

    // One is refused and comes back, one is accepted, and then all that are clear.
    desk.view(|own, _, _| own.refused.insert(1));
    assert_eq!(desk.view(|own, _, _| own.offered()), [0]);
    desk.view(|own, _, _| own.refused.clear());
    desk.view(|own, _, cx| {
        assert_eq!(own.still(), Some("wall"), "the largest one");
        own.accept_one(0, cx);
    });
    desk.until(|own, _| own.now().contains("= revolute(wall, bar"));
    desk.settle();
    desk.sees(|own| own.offered() == [1]);
    desk.view(|own, _, cx| {
        own.kinds.insert(1, "fixed".to_owned());
        own.accept_one(1, cx);
    });
    desk.until(|own, _| own.now().contains("= fixed(bar, bob"));
    desk.settle();
    desk.sees(|own| own.offered().is_empty());
    let whole = desk.now();

    // The run has the real shapes.
    let shell = desk.shell.clone();
    desk.cx.update(|window, cx| {
        shell.update(cx, |own, cx| own.run_until("0.1 s".to_owned(), window, cx));
    });
    desk.until(|_, cx| shell.read(cx).ended(cx).is_some_and(|own| own.1.rows > 1));
    let results = desk.cx.update(|_, cx| shell.read(cx).ended(cx).unwrap().1.clone());
    assert!(results.moves && !results.failed, "{results:?}");

    // Each of the two joints is one step, and the file goes with its model.
    desk.undo();
    desk.undo();
    assert_eq!(desk.now(), first);
    desk.undo();
    assert_eq!(desk.now(), motor);
    assert!(desk.read(|own, _| own.shapes().is_empty()));
    let document = desk.document.clone();
    for _ in 0..3 {
        desk.cx.update(|window, cx| Document::redo(&document, window, cx));
        desk.cx.run_until_parked();
    }
    assert_eq!(desk.now(), whole);
    assert_eq!(desk.read(|own, _| own.shapes().names()), "clock.step");
    desk.settle();
    assert!(!desk.read(|own, _| own.has_errors()), "{}", desk.said());
}

#[gpui::test]
fn places_that_somebody_clicks_give_frames_and_joints(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.clock();
    // The front of the wall, beside the bar.
    let front = desk.on_stage([0.01, -0.005, 0.05]);
    desk.cx.simulate_click(front, Modifiers::default());
    desk.sees(|own| own.place.is_some());
    let place = desk.view(|own, _, _| own.place.clone().unwrap());
    let spot = place.spot().unwrap();
    assert_eq!((place.body, &*spot.feature), (0, "face"));
    // z points out of the solid.
    assert!((spot.axes[2][1] + 1.0).abs() < 1e-9, "{spot:?}");
    // Nothing is behind the bodies.
    let corner = desk.cx.debug_bounds("stage").unwrap().origin + gpui::point(px(30.0), px(30.0));
    desk.cx.simulate_click(corner, Modifiers::default());
    assert!(desk.view(|own, _, _| own.place.is_none()));

    // A turn of the picture is no click.
    let camera = desk.view(|own, _, _| own.stage.camera);
    desk.drag(front, front + gpui::point(px(40.0), px(0.0)));
    assert!(desk.view(|own, _, _| own.stage.camera != camera && own.place.is_none()));

    // Nobody can say yet on what the bar hangs.
    desk.view(|own, _, cx| own.accept_one(1, cx));
    desk.sees(|own| own.doing.is_none());
    assert!(desk.told().contains("from `wall`"), "{}", desk.told());
    desk.view(|own, _, cx| own.accept_one(0, cx));
    desk.until(|own, _| own.now().contains("= revolute(wall, bar"));
    desk.settle();
    desk.sees(|own| own.offered() == [1]);

    // Both ends of a hinge by hand: the hole of the bob and the pin in it.
    let (sin, cos) = 0.5_f64.sin_cos();
    let axis = [0.04 + 0.11 * sin, 0.045 - 0.11 * cos];
    let ask = |desk: &mut Desk<'_>, body: usize, far: f64| {
        let near = [axis[0] + far, -0.006, axis[1]];
        let action = json!({"body": body, "near": near, "within": 1e-4});
        desk.view(|own, _, cx| {
            let hear = move |own: &mut PartsView,
                             answer: Result<Answer, String>,
                             _: &mut Context<PartsView>| {
                let spots = answer.unwrap().spots;
                own.place = Some(Place { body, face: (0, 1), spot: meant(&spots, 1e-4), spots });
            };
            own.asking = own.ask(own.source(), "spots", action, hear, cx);
        });
        desk.sees(|own| own.place.is_some());
    };
    ask(&mut desk, 1, 0.0039);
    desk.view(|own, _, _| own.first = own.place.take());
    ask(&mut desk, 2, 0.004);
    desk.view(|own, _, cx| own.join(cx));
    desk.sees(|own| own.doing.is_none());
    desk.until(|own, _| own.now().contains("= revolute(bar, bob"));
    desk.settle();
    desk.sees(|own| own.offered().is_empty() && own.first.is_none());
}

#[gpui::test]
fn a_newer_file_shows_its_changes_first(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.clock();
    let old = desk.now();
    desk.give(given("clock_new.step", NEW));
    desk.sees(|own| own.answer.as_ref().is_some_and(|own| own.parts.len() == 4));
    let parts = desk.parts();
    let older = desk.cx.update(|_, cx| parts.update(cx, |own, cx| own.older(cx)));
    assert_eq!(older, ["clock.step"]);
    desk.view(|own, _, cx| own.compare("clock.step".to_owned(), cx));
    desk.sees(|own| own.newer.is_some());
    let changes = desk.view(|own, _, _| own.newer.as_ref().unwrap().changes.join("\n"));
    assert!(changes.contains("bob") && changes.contains("hook"), "{changes}");
    assert_eq!(desk.now(), old);
    desk.view(|own, _, cx| own.update(cx));
    desk.until(|own, _| own.now().contains("hook"));
    desk.settle();
    assert!(!desk.read(|own, _| own.has_errors()), "{}", desk.said());
    let size = |own: &Document| own.shapes().get("clock.step").unwrap().bytes().len();
    assert_eq!(desk.read(|own, _| size(own)), NEW.len());
    // The old text comes back with the old file, and the view shows it.
    desk.undo();
    assert_eq!(desk.now(), old);
    assert_eq!(desk.read(|own, _| size(own)), CLOCK.len());
    desk.sees(|own| own.answer.as_ref().is_some_and(|own| own.parts.len() == 3));
}

#[gpui::test]
fn strange_files_leave_the_model_alone(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    let motor = desk.now();
    for (name, bytes) in
        [("half.step", &CLOCK[..CLOCK.len() / 2]), ("a.stl", b"solid"), ("b.glb", b"")]
    {
        desk.give(given(name, bytes));
        desk.sees(|own| own.trouble.is_some());
        assert!(desk.view(|own, _, _| own.answer.is_none() && own.path == name), "{name}");
    }
    desk.view(|own, _, cx| own.close(cx));
    assert!(desk.view(|own, _, _| !own.is_open()));
    desk.give(given("a.bin", b"1"));
    assert!(desk.told().contains("belongs to a file of glTF"));
    assert_eq!(desk.now(), motor);
    assert!(desk.read(|own, _| !own.is_changed()));
}

#[gpui::test]
fn a_model_gets_the_files_that_its_text_names(cx: &mut TestAppContext) {
    let mut desk = open(cx);
    desk.clock();
    let text = desk.now();
    let shell = desk.shell.clone();
    let work = desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.work(cx)));
    let (name, _, bytes) = Work::packed(&work.files, &work.shapes).unwrap();
    assert_eq!(name, "clock.zip");
    // A link cannot carry the file.
    desk.cx.update(|_, cx| shell.update(cx, crate::window::Shell::share));
    assert!(desk.told().contains("clock.step"), "{}", desk.told());

    // The text alone misses its file and says so until somebody adds it.
    let lonely = Work { shapes: Shapes::default(), ..work };
    desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.replace(lonely, cx)));
    desk.until(|own, _| own.shapes().is_empty());
    desk.settle();
    assert!(desk.read(|own, _| own.has_errors()));
    assert!(desk.said().contains("the project has no file `clock.step`"), "{}", desk.said());
    desk.give(given("clock.step", CLOCK));
    desk.settle();
    assert!(!desk.read(|own, _| own.has_errors()), "{}", desk.said());
    assert!(desk.view(|own, _, _| !own.is_open()));

    // A zip file has both.
    desk.cx.update(|_, cx| shell.update(cx, |own, cx| own.replace(Work::first(), cx)));
    desk.until(|own, _| own.shapes().is_empty());
    desk.settle();
    desk.give(vec![(name, bytes)]);
    desk.until(|own, _| !own.shapes().is_empty());
    assert_eq!(desk.now(), text);
}

#[gpui::test]
fn triangles_become_a_body_too(cx: &mut TestAppContext) {
    // The corner of a cube with edges of 60 mm.
    const CORNER: &[u8] =
        b"v 0 0 0\nv 60 0 0\nv 0 60 0\nv 0 0 60\nf 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n";
    let mut desk = open(cx);
    desk.give(given("corner.obj", CORNER));
    desk.sees(|own| own.answer.is_some() && own.scene.is_some());
    desk.dense("7850 kg/m^3");
    let steel = 7850.0 * 0.06_f64.powi(3) / 6.0;
    desk.sees(|own| own.answer.as_ref().is_some_and(|own| own.parts[0].mass.is_some()));
    let mass = desk.view(|own, _, _| own.answer.as_ref().unwrap().parts[0].mass.unwrap().mass);
    assert!((mass - steel).abs() < 1e-12, "{mass}");
    // Beside the first model, as a file of its own.
    desk.view(|own, _, cx| own.write(true, cx));
    desk.until(|own, _| own.now().contains("mesh('corner.obj'"));
    desk.settle();
    assert_eq!(desk.read(|own, _| own.files().len()), 2);
    assert!(!desk.read(|own, _| own.has_errors()), "{}", desk.said());

    // Another file with this name does not come in place of the first one unseen.
    let document = desk.document.clone();
    let renamed = desk.now().replace("mechanism corner", "mechanism block");
    desk.cx.update(|_, cx| {
        document.update(cx, |own, cx| {
            let (number, shapes) = (own.naming("corner.obj"), own.shapes().clone());
            own.take(number, own.now().to_owned(), renamed.clone(), shapes, cx);
        });
    });
    desk.until(|own, _| own.now() == renamed);
    desk.settle();
    let small = String::from_utf8(CORNER.to_vec()).unwrap().replace("60", "30");
    desk.give(given("corner.obj", small.as_bytes()));
    desk.sees(|own| own.answer.is_some() && !own.is_own);
    desk.view(|own, _, cx| own.write(true, cx));
    desk.sees(|own| own.doing.is_none());
    desk.settle();
    let wrong = desk.view(|own, _, _| own.wrong.clone());
    assert!(wrong.is_some_and(|own| own.contains("another file")));
    let bytes = |own: &Document| own.shapes().get("corner.obj").unwrap().bytes().to_vec();
    assert_eq!(desk.read(|own, _| bytes(own)), CORNER);
    assert_eq!(desk.read(|own, _| own.files().len()), 2);
}
