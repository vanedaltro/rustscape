//! Runs that are shown while they go on, in the whole window.

use super::*;
use crate::document::File;
use crate::work::Work;

const DRIVEN: &str = "component driven
  inputs
    torque = {0, 'N*m'};
  end
  components
    robot = arm;
    source = foundation.mechanical.sources.torque;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(torque, source.S);
    connect(source.R, robot.motor);
    connect(source.C, frame.W);
  end
end";
const ARM: &str = "mechanism arm
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    rod = block({1, 'kg'}, {[0.5 0.05 0.05], 'm'}, at = {[0.25 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], damping = {0.1, 'N*m*s/rad'});
  end
  ports
    motor = joint(hinge);
  end
end";

/// The window with a mechanism that has an input.
fn driven(cx: &mut TestAppContext) -> Desk<'_> {
    let mut desk = open(cx);
    let mut work = Work::one(DRIVEN, "2 s", &["robot.hinge.q", "torque"].map(str::to_owned));
    work.files.push(File::new(ARM));
    desk.shell(|own, window, cx| own.propose(work, window, cx));
    desk.settle();
    desk
}

impl Desk<'_> {
    fn begin(&mut self) {
        self.shell(|own, window, cx| own.begin(&Run, window, cx));
    }

    fn pace(&mut self, pace: &str) {
        self.write(&[("pace", pace)]);
    }

    fn runner<R>(&mut self, act: impl FnOnce(&Runner) -> R) -> R {
        self.shell(|own, _, cx| act(own.sides[0].runner.read(cx)))
    }

    /// Waits until the bodies are shown at this time or later.
    fn reach(&mut self, time: f64) {
        self.wait(|own, cx| {
            let own = own.results.read(cx);
            own.is_live(Which::Healthy) && own.scene().is_some_and(|own| own.ends().1 >= time)
        });
    }

    fn end(&mut self) -> String {
        self.wait(|own, cx| {
            own.is_idle(cx) && own.waits.is_none() && own.results.read(cx).is_whole()
        });
        self.shell(|own, _, cx| own.said(cx).to_string())
    }
}

#[gpui::test]
fn a_run_with_a_pace_is_seen_and_gives_the_same_results(cx: &mut TestAppContext) {
    let mut desk = driven(cx);
    let said = desk.run();
    assert!(said.starts_with("Ended at 2 s"), "{said}");
    let alone = desk.table(Which::Healthy);

    // A computer with much to do needs time before it looks, and must not find the end.
    desk.pace("0.01");
    let begin = Instant::now();
    desk.begin();
    desk.reach(0.1);
    // The curves reach as far as the bodies and not beyond them.
    desk.wait(|own, cx| own.results.read(cx).read().len() == 2);
    desk.shell(|own, _, cx| {
        let results = own.results.read(cx);
        let scene = results.scene().unwrap();
        let curves = results.read();
        assert!(scene.is_live() && scene.len() > 5 && scene.bodies.len() == 2);
        assert!(curves.iter().all(|own| own.main.last().unwrap().0 < scene.ends().1));
        assert!(own.said.is_none() && own.sides[0].runner.read(cx).said().contains(" of 2 s"));
    });
    assert!(begin.elapsed().as_secs_f64() > 9.0);
    desk.pace("");
    let said = desk.end();
    assert!(said.starts_with("Ended at 2 s"), "{said}");
    desk.wait(|own, cx| own.results.read(cx).scene().is_some_and(|own| !own.is_live()));
    assert_eq!(desk.table(Which::Healthy), alone);
}

#[gpui::test]
fn a_paused_run_waits_and_shows_curves_that_are_chosen_then(cx: &mut TestAppContext) {
    let mut desk = driven(cx);
    // A computer with much to do needs time before it looks again.
    desk.pace("0.01");
    desk.begin();
    desk.reach(0.05);
    desk.shell(|own, _, cx| own.wish(&Wish::Paused(true), cx));
    desk.wait(|own, cx| own.said(cx).starts_with("Paused at"));
    std::thread::sleep(Duration::from_millis(200));
    let place =
        |own: &mut Desk<'_>| own.shell(|own, _, cx| own.results.read(cx).scene().unwrap().ends().1);
    let first = place(&mut desk);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(place(&mut desk), first);
    // The solver is ahead of what is seen, and nobody needs to know.
    let place_in_words = format!("Paused at {} of 2 s", crate::results::number(first));
    desk.wait(|own, cx| own.said(cx) == place_in_words);
    let results = desk.shell(|own, _, _| own.results.clone());
    desk.cx.update(|_, cx| results.update(cx, |own, cx| own.show("robot.hinge.w", true, cx)));
    desk.wait(|own, cx| own.results.read(cx).read().len() == 3);
    desk.shell(|own, _, cx| {
        let curves = own.results.read(cx).read();
        assert!(curves[2].main.len() == curves[0].main.len() && curves[2].main.len() > 1);
    });
    // Another pace is heard at once, and none ends the run soon.
    desk.shell(|own, _, cx| own.wish(&Wish::Paused(false), cx));
    desk.pace("");
    assert!(desk.end().starts_with("Ended at 2 s"));
}

#[gpui::test]
fn inputs_that_change_during_a_run_are_noted(cx: &mut TestAppContext) {
    let mut desk = driven(cx);
    // A computer with much to do needs time before it looks again.
    desk.pace("0.01");
    desk.begin();
    desk.reach(0.05);
    let write = |desk: &mut Desk<'_>, text: &str| {
        let text = text.to_owned();
        desk.shell(|own, window, cx| {
            assert!(own.inputs.read(cx).is_open());
            own.inputs.update(cx, |own, cx| own.write("torque", &text, window, cx));
        });
    };
    write(&mut desk, "much");
    assert!(desk.shell(|own, _, cx| own.said(cx)).contains("needs a number"));
    write(&mut desk, "3");
    let time = desk.shell(|own, _, cx| own.results.read(cx).scene().unwrap().ends().1);
    desk.reach(time + 0.05);
    desk.pace("");
    desk.end();
    let steered = desk.shell(|own, _, cx| own.results.read(cx).last().steered.clone()).unwrap();
    assert!(steered.lines().count() == 2 && steered.ends_with(",3.0,torque\n"), "{steered}");
    let torque = last(&desk.curves(), "torque").0;
    assert_eq!(torque, 3.0);
    // The text says nothing about it, so this run is not one of the text.
    desk.shell(|own, _, cx| {
        assert!(!own.inputs.read(cx).is_open());
        let plan = own.settings.read(cx).plan(own.document.read(cx).model(), cx).unwrap();
        assert!(!own.sides[0].runner.read(cx).has(&plan));
    });
}

#[gpui::test]
fn the_example_of_a_robot_has_its_cad_file_and_moves(cx: &mut TestAppContext) {
    let mut all = crate::examples::all().into_iter().flat_map(|own| own.examples);
    let example = all.find(|own| own.title.contains("CAD")).unwrap();
    let mut desk = open(cx);
    let work = example.work().unwrap();
    assert_eq!((work.files.len(), &*work.shapes.names()), (3, "robot_arm.step"));
    desk.shell(|own, window, cx| own.propose(work, window, cx));
    desk.settle();
    let said = desk.run();
    assert!(said.starts_with("Ended at 8 s"), "{said}");
    // The joints follow waves of 30, 45 and 40 degrees.
    let curves = desk.curves();
    for (name, wave) in example.show.iter().zip([0.524, 0.785, 0.698]) {
        let own = curves.iter().find(|own| own.name == *name).unwrap();
        let most = own.main.iter().map(|own| own.1.abs()).fold(0.0, f64::max);
        assert!((most - wave).abs() < 0.08, "{name}: {most}");
    }
    // The motion comes after the results.
    desk.wait(|own, cx| own.results.read(cx).scene().is_some());
}

#[gpui::test]
fn a_paused_run_can_be_stopped(cx: &mut TestAppContext) {
    let mut desk = driven(cx);
    desk.pace("0.1");
    // A wish that comes before the run has begun counts too. The engine does not
    // wait for it, so nothing may come between the two.
    desk.shell(|own, window, cx| {
        own.begin(&Run, window, cx);
        own.wish(&Wish::Paused(true), cx);
    });
    desk.wait(|own, cx| own.results.read(cx).is_live(Which::Healthy));
    assert!(desk.runner(Runner::is_paused));
    desk.shell(|own, _, cx| own.halt(cx));
    assert!(desk.end().starts_with("Stopped at 0 s"));
    assert!(!desk.runner(Runner::is_live));
}
