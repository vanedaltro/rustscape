//! Looking at a run while it goes on.

use std::time::{Duration, Instant};

use rustscape::session::{
    CompileOptions, CompiledModel, InputChange, Options, Project, RunState, Simulation, Turn,
    Watch, WatchOptions, read_changes, write_changes,
};
use rustscape::solver::Progress;

use crate::{bits, close, fails, relax};

/// An arm of two links that a torque drives and that hits a stop.
const ARM: &str = "mechanism arm
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    upper = block({3, 'kg'}, {[0.5 0.04 0.04], 'm'}, at = {[0.25 0 0], 'm'});
    lower = block({2, 'kg'}, {[0.4 0.03 0.03], 'm'}, at = {[0.2 0 0], 'm'});
  end
  joints
    shoulder = revolute(ground, upper, [0 -1 0], start = {-60, 'deg'}, damping = {0.5, 'N*m*s/rad'});
    elbow = revolute(upper, lower, [0 -1 0], on_parent = {[0.5 0 0], 'm'}, ...
      damping = {0.1, 'N*m*s/rad'}, LIMITS);
  end
  ports
    motor = joint(shoulder);
  end
end";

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

/// The arm with its stop.
fn driven() -> CompiledModel {
    arm("lower = {-0.5, 'rad'}, upper = {0.5, 'rad'}")
}

fn arm(limits: &str) -> CompiledModel {
    let mut project = Project::from_text("driven.scape", DRIVEN);
    project.add_text("arm.scape", ARM.replace("LIMITS", limits));
    let model = project.model(Some("driven"), &[]).unwrap();
    model.compile(&CompileOptions::default()).unwrap()
}

/// All recorded values and what they belong to.
fn recorded(run: &Simulation) -> Vec<(String, Vec<u64>)> {
    let results = run.results();
    let columns = results.columns().into_iter();
    let one = |name: String| {
        let values = bits(results.column(&name).unwrap());
        (name, values)
    };
    let events = results.inner().rows().to_string();
    let times = ("time".to_owned(), bits(results.times().unwrap()));
    columns.map(|own| one(own.name)).chain([times, (events, Vec::new())]).collect()
}

/// A failure should not print all values.
#[track_caller]
fn same(one: &Simulation, other: &Simulation) {
    let (one, other) = (recorded(one), recorded(other));
    for (one, other) in one.iter().zip(&other) {
        assert_eq!(one.0, other.0);
        let first = one.1.iter().zip(&other.1).position(|(a, b)| a != b);
        assert_eq!((one.1.len(), first), (other.1.len(), None), "{}", one.0);
    }
    assert!(one[0].1.len() > 20, "{} rows are no test", one[0].1.len());
}

fn plain(model: &CompiledModel, options: &Options) -> Simulation {
    let mut run = model.simulate(options).unwrap();
    run.run().unwrap();
    run
}

/// Options that lead to different ways through the solver.
fn kinds(stop: f64) -> [Options; 4] {
    let usual = Options::until(stop);
    [
        usual.clone(),
        Options { interval: Some(stop / 77.0), events: true, ..usual.clone() },
        Options { fixed_step: Some(stop / 300.0), ..usual.clone() },
        Options { energy: true, memory_limit: Some(1 << 30), rtol: 1e-9, ..usual },
    ]
}

/// Advances with a clock of the test, which ends each part after some steps.
fn in_parts(run: &mut Simulation, to: f64, steps: usize) -> usize {
    for parts in 1.. {
        let mut left = steps;
        let mut clock = || {
            left = left.checked_sub(1)?;
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            Some(parts as f64)
        };
        match run.advance_while(to, &mut clock).unwrap() {
            Turn::Done(progress) => {
                assert_eq!(progress, Progress::Reached);
                return parts;
            }
            Turn::More => {}
            other => panic!("{other:?}"),
        }
    }
    unreachable!()
}

#[test]
fn results_do_not_depend_on_who_watches() {
    for (model, stop) in [(driven(), 3.0), (relax(), 6.0)] {
        for options in kinds(stop) {
            let alone = plain(&model, &options);
            let mut run = model.simulate(&options).unwrap();
            let own = WatchOptions { rate: 1e9, ..WatchOptions::of(&["**"]) };
            let mut watch = run.watch(&own).unwrap();
            let screen = std::thread::spawn(move || {
                let mut count = 0;
                while !watch.is_over() {
                    count += usize::from(watch.wait(1.0).is_some());
                }
                count
            });
            run.run().unwrap();
            same(&alone, &run);
            assert_eq!(
                alone.summary().to_string().lines().count(),
                run.summary().to_string().lines().count()
            );
            drop(run);
            assert!(screen.join().unwrap() > 0);

            let mut run = model.simulate(&options).unwrap();
            assert!(in_parts(&mut run, stop, 3) > 5);
            same(&alone, &run);
        }
    }
}

#[test]
fn pictures_show_the_bodies_where_they_are() {
    let mut run = driven().simulate(&Options::until(1.0)).unwrap();
    let mut watch = run.watch(&WatchOptions::of(&["robot.*.q", "torque"])).unwrap();
    assert_eq!(watch.bodies(), ["robot.ground", "robot.upper", "robot.lower"]);
    let names: Vec<String> = watch.variables().iter().map(|own| own.name.clone()).collect();
    assert!(watch.latest().is_none());
    for time in [0.0, 0.3, 1.0] {
        run.advance_to(time).unwrap();
        let picture = watch.latest().unwrap();
        assert_eq!((picture.time, picture.state), (time, RunState::Resting));
        assert_eq!(picture.values.len(), names.len());
        for (name, value) in names.iter().zip(&picture.values) {
            assert_eq!(run.value(name, None).unwrap(), *value, "{name}");
        }
        // The elbow is at the end of the upper link.
        let angle = run.value("robot.shoulder.q", None).unwrap();
        let elbow = picture.places[2].position;
        close(elbow[0], 0.5 * angle.cos(), 1e-12);
        close(elbow[2], 0.5 * angle.sin(), 1e-12);
        // It was taken.
        assert!(watch.latest().is_none());
    }
    // A copy that comes later sees the last one too.
    assert!(run.shapes().unwrap().contains("\"name\":\"robot.lower\""));
    drop(run);
    assert!(watch.is_over() && watch.wait(1e9).is_none());
    fails(watch.set("torque", 1.0, None), "invalid-request", "over");
}

/// The newest picture takes the place of the one before.
#[test]
fn a_slow_reader_misses_pictures_and_not_the_last_one() {
    let mut run = driven().simulate(&Options::until(2.0)).unwrap();
    let own = WatchOptions { rate: 1e9, ..WatchOptions::default() };
    let mut watch = run.watch(&own).unwrap();
    let mut second = watch.clone();
    let first = {
        run.advance_to(0.5).unwrap();
        watch.latest().unwrap()
    };
    run.run().unwrap();
    let last = watch.latest().unwrap();
    assert!(last.number > first.number + 5, "{} {}", first.number, last.number);
    assert_eq!(last.time, 2.0);
    assert!(watch.latest().is_none());
    assert_eq!(second.latest().unwrap().number, last.number);
}

/// A clock that the test moves on.
struct Player {
    run: Simulation,
    watch: Watch,
    now: f64,
}

impl Player {
    fn new(model: &CompiledModel, options: &Options, own: &WatchOptions) -> Self {
        let mut run = model.simulate(options).unwrap();
        let watch = run.watch(own).unwrap();
        Self { run, watch, now: 100.0 }
    }

    /// Lets the clock go on until a moment, in steps of 10 ms.
    fn play(&mut self, to: f64, seconds: f64) -> Option<Progress> {
        let end = self.now + seconds;
        while self.now < end {
            self.now += 0.01;
            let now = self.now;
            if let Turn::Done(own) = self.run.advance_while(to, &mut || Some(now)).unwrap() {
                return Some(own);
            }
        }
        None
    }
}

#[test]
fn a_run_with_a_pace_follows_the_clock() {
    let model = driven();
    let options = Options::until(2.0);
    let own = WatchOptions::of(&["robot.shoulder.q"]).at_pace(0.5);
    let mut player = Player::new(&model, &options, &own);
    let alone = plain(&model, &options);
    let (times, angles) = (alone.results(), alone.results());
    let (times, angles) = (times.times().unwrap(), angles.column("robot.shoulder.q").unwrap());
    let begin = player.now + 0.01;
    let mut count = 0;
    while player.play(2.0, 0.01).is_none() {
        let Some(own) = player.watch.latest() else { continue };
        count += 1;
        close(own.time, 0.5 * (player.now - begin), 1e-9);
        assert_eq!((own.behind, own.state), (0.0, RunState::Running));
        // Between two steps it is where the solver has it, and not only near.
        let k = times.partition_point(|time| *time < own.time).max(1);
        let part = (own.time - times[k - 1]) / (times[k] - times[k - 1]);
        let line = angles[k - 1] + part * (angles[k] - angles[k - 1]);
        close(own.values[0], line, 2e-3);
    }
    // 60 pictures in a second at most, and here 50 since the clock is coarse.
    assert!((150..=250).contains(&count), "{count}");
    close(player.now - begin, 4.0, 0.03);
    same(&alone, &player.run);
}

#[test]
fn a_run_that_cannot_keep_its_pace_says_how_far_it_is_behind() {
    let own = WatchOptions::default().at_pace(1000.0);
    let mut run = driven().simulate(&Options::until(1000.0)).unwrap();
    let mut watch = run.watch(&own).unwrap();
    // Each step takes a tenth of a second here, and so 100 s of the model.
    let mut now = 0.0;
    let mut clock = || {
        now += 0.1;
        (now < 2.0).then_some(now)
    };
    assert_eq!(run.advance_while(1000.0, &mut clock).unwrap(), Turn::More);
    let picture = watch.latest().unwrap();
    close(picture.behind, 1.8 - picture.time / 1000.0, 0.11);
    assert!(picture.behind > 1.0);
    // After a pause it has no debts.
    watch.pause();
    assert!(matches!(run.advance_while(1000.0, &mut || Some(2.5)).unwrap(), Turn::Wait(_)));
    watch.resume();
    let mut clock = [Some(9.0), None].into_iter();
    run.advance_while(1000.0, &mut || clock.next().unwrap()).unwrap();
    assert_eq!(watch.latest().unwrap().behind, 0.0);
}

#[test]
fn a_pause_holds_the_picture_and_not_the_results() {
    let model = driven();
    let options = Options::until(1.0);
    let mut player = Player::new(&model, &options, &WatchOptions::default().at_pace(1.0));
    assert_eq!(player.play(1.0, 0.33), None);
    player.watch.pause();
    assert!(player.watch.is_paused());
    assert_eq!(player.play(1.0, 5.0), None);
    let picture = player.watch.latest().unwrap();
    assert_eq!(picture.state, RunState::Paused);
    close(picture.time, 0.33, 0.011);
    assert!(player.watch.latest().is_none());
    player.watch.resume();
    assert_eq!(player.play(1.0, 0.6), None);
    assert_eq!(player.play(1.0, 0.1), Some(Progress::Reached));
    same(&plain(&model, &options), &player.run);
}

/// Changes while the run is shown within a step, during a pause, twice at once,
/// and without a pace, each with several ways through the solver.
#[test]
fn a_repeated_run_gives_the_same_results() {
    for options in kinds(3.0) {
        // Steps of a fixed length are too long for the stiff stop.
        let is_fixed = options.fixed_step.is_some();
        let model = if is_fixed { arm("start = {0.1, 'rad'}") } else { driven() };
        for pace in [None, Some(1.0), Some(0.2)] {
            let own = WatchOptions { pace, ..WatchOptions::default() };
            let mut player = Player::new(&model, &options, &own);
            // Set before the start, so that it counts from the beginning.
            player.watch.set("torque", 0.02, Some("kN*m")).unwrap();
            let long = 0.217 / pace.unwrap_or(1.0);
            let part = |player: &mut Player| {
                if pace.is_some() {
                    assert_eq!(player.play(3.0, long), None);
                    return;
                }
                let mut left = 25;
                let mut clock = || {
                    left -= 1;
                    (left > 0).then_some(0.0)
                };
                player.run.advance_while(3.0, &mut clock).unwrap();
            };
            part(&mut player);
            for value in [35.0, -10.0, 5.0] {
                player.watch.set("torque", 1000.0, None).unwrap();
                player.watch.set("torque", value, None).unwrap();
                part(&mut player);
            }
            player.watch.pause();
            part_paused(&mut player);
            player.watch.set("torque", 12.0, None).unwrap();
            part_paused(&mut player);
            player.watch.set("torque", 13.0, None).unwrap();
            part_paused(&mut player);
            player.watch.resume();
            assert_eq!(player.play(3.0, 100.0), Some(Progress::Reached));

            let changes = player.run.changes().to_vec();
            let values: Vec<f64> = changes.iter().map(|own| own.value).collect();
            let expected = [20.0, 35.0, -10.0, 5.0, 12.0, 13.0];
            assert!(values == expected || values == [20.0, 35.0, -10.0, 5.0, 13.0], "{values:?}");
            assert_eq!(changes[0].time, 0.0);
            assert!(changes.windows(2).all(|own| own[0].time <= own[1].time));
            if let Some(pace) = pace {
                // The change is where somebody saw it and not at the end of a step.
                close(changes[1].time, 0.217, 0.021 * pace + 0.011 * pace);
            }

            let read = read_changes(&write_changes(&changes)).unwrap();
            assert_eq!(read, changes);
            let mut again = model.simulate(&options).unwrap();
            again.repeat(&read).unwrap();
            again.run().unwrap();
            same(&player.run, &again);
            assert_eq!(again.changes(), changes);

            // Nor does it matter if somebody watches the repetition.
            let mut player = Player::new(&model, &options, &WatchOptions::default().at_pace(3.0));
            player.run.repeat(&changes).unwrap();
            assert_eq!(player.play(3.0, 100.0), Some(Progress::Reached));
            same(&player.run, &again);
        }
    }
}

fn part_paused(player: &mut Player) {
    assert_eq!(player.play(3.0, 0.3), None);
}

#[test]
fn changes_of_the_program_are_noted_while_somebody_watches() {
    let mut run = relax().simulate(&Options::until(4.0)).unwrap();
    run.set("u", 5.0, None).unwrap();
    let _watch = run.watch(&WatchOptions::default()).unwrap();
    run.advance_to(1.0).unwrap();
    run.set("tau", 1000.0, Some("ms")).unwrap();
    run.set_ramp("u", 6.0, 0.0, None).unwrap();
    run.run().unwrap();
    let expected = [InputChange::new(1.0, "tau", 1.0), InputChange::new(1.0, "u", 6.0)];
    assert_eq!(run.changes(), expected);
}

/// Changes that somebody wrote by hand fall within steps.
#[test]
fn a_step_ends_at_a_planned_change() {
    let mut run = relax().simulate(&Options::until(6.0)).unwrap();
    let plan = [InputChange::new(3.0, "u", 0.0), InputChange::new(1.234, "u", 1.0)];
    run.repeat(&plan).unwrap();
    run.run().unwrap();
    assert_eq!(run.changes(), [plan[1].clone(), plan[0].clone()]);
    let results = run.results();
    assert!(results.times().unwrap().contains(&1.234) && results.times().unwrap().contains(&3.0));
    let first = 4.0 * (1.0 - (-1.234_f64 / 2.0).exp());
    let second = 1.0 + (first - 1.0) * (-(3.0 - 1.234_f64) / 2.0).exp();
    close(run.value("x", None).unwrap(), second * (-1.5_f64).exp(), 1e-4);

    let past = [InputChange::new(1.0, "u", 0.0)];
    fails(run.repeat(&past), "invalid-request", "cannot change at 1 s");
    let mut run = relax().simulate(&Options::until(6.0)).unwrap();
    fails(run.repeat(&[InputChange::new(1.0, "x", 0.0)]), "unknown-name", "`x`");
    fails(run.repeat(&[InputChange::new(1.0, "u", f64::NAN)]), "invalid-value", "`u`");
}

#[test]
fn going_back_takes_the_changes_along() {
    let mut run = relax().simulate(&Options::until(6.0)).unwrap();
    let plan = [InputChange::new(1.0, "u", 1.0), InputChange::new(3.0, "u", 2.0)];
    run.repeat(&plan).unwrap();
    run.advance_to(2.0).unwrap();
    let snapshot = run.snapshot();
    run.run().unwrap();
    assert_eq!(run.changes(), plan);
    let end = run.value("x", None).unwrap();
    run.restore(&snapshot).unwrap();
    assert_eq!(run.changes(), &plan[..1]);
    run.run().unwrap();
    assert_eq!((run.changes(), run.value("x", None).unwrap()), (&plan[..], end));
}

#[test]
fn wishes_that_make_no_sense_are_refused_at_once() {
    let mut run = relax().simulate(&Options::until(1.0)).unwrap();
    fails(run.watch(&WatchOptions::of(&["nothing"])), "unknown-name", "nothing");
    fails(run.watch(&WatchOptions::default().at_pace(0.0)), "invalid-setting", "pace");
    let watch = run.watch(&WatchOptions::default()).unwrap();
    fails(watch.set_pace(Some(f64::NAN)), "invalid-setting", "pace");
    fails(watch.set("x", 1.0, None), "unknown-name", "`x`");
    fails(watch.set("u", 1.0, Some("A")), "unit-mismatch", "`u`");
    fails(watch.set("u", f64::INFINITY, None), "invalid-value", "`u`");
    fails(run.shapes(), "nothing-to-show", "no mechanism");
    for text in
        ["", "a", "time,value,name\n1,2", "time,value,name\nx,2,u", "time,value,name\n1,nan,u"]
    {
        fails(read_changes(text), "invalid-value", "line");
    }
}

/// With the clock of the computer: pace, a change and a pause from another
/// thread, and the end of a run that waits.
#[test]
fn another_thread_steers_a_run() {
    let model = driven();
    let options = Options::until(0.5);
    let mut run = model.simulate(&options).unwrap();
    let mut watch = run.watch(&WatchOptions::default().at_pace(1.0)).unwrap();
    let cancel = run.canceller();
    let begin = Instant::now();
    let hand = std::thread::spawn(move || {
        while watch.wait(1.0).unwrap().time < 0.2 {}
        watch.set("torque", 30.0, None).unwrap();
        while watch.wait(1.0).unwrap().time < 0.3 {}
        watch.pause();
        std::thread::sleep(Duration::from_millis(200));
        watch.resume();
        while watch.wait(1.0).unwrap().time < 0.4 {}
        watch.pause();
        std::thread::sleep(Duration::from_millis(50));
        cancel.cancel();
        watch
    });
    assert_eq!(run.run().unwrap(), Progress::Cancelled);
    assert!(begin.elapsed() >= Duration::from_millis(600), "{:?}", begin.elapsed());
    let watch = hand.join().unwrap();
    watch.resume();
    assert_eq!(run.run().unwrap(), Progress::Reached);
    let changes = run.changes().to_vec();
    assert!(changes.len() == 1 && (0.19..0.5).contains(&changes[0].time), "{changes:?}");
    let mut again = model.simulate(&options).unwrap();
    again.repeat(&changes).unwrap();
    again.run().unwrap();
    same(&run, &again);
}

/// One thread is enough.
#[test]
fn a_program_can_look_between_parts_of_an_advance() {
    let model = driven();
    let options = Options::until(3.0);
    let wanted = plain(&model, &options);
    let mut tries = 0;
    let (mut run, watch) = loop {
        let mut run = model.simulate(&options).unwrap();
        let mut watch = run.watch(&WatchOptions { rate: 1e9, ..WatchOptions::default() }).unwrap();
        let mut pictures = 0;
        while run.advance_for(3.0, 1e-4).unwrap().is_none() {
            pictures += usize::from(watch.latest().is_some());
        }
        same(&wanted, &run);
        // Pictures get a small part of the time. If the computer does something else during one,
        // this short run ends before the next.
        if pictures > 3 {
            break (run, watch);
        }
        tries += 1;
        assert!(tries < 20, "{pictures}");
    };

    watch.set_pace(Some(1e-3)).unwrap();
    let begin = Instant::now();
    assert_eq!(run.advance_for(4.0, 0.05).unwrap(), None);
    let long = begin.elapsed().as_secs_f64();
    assert!((0.04..2.0).contains(&long), "{long}");
}

/// Somebody who looks for the first time when the run is gone.
#[test]
fn the_last_picture_can_be_taken_after_the_end() {
    let mut run = relax().simulate(&Options::until(1.0)).unwrap();
    let mut watch = run.watch(&WatchOptions::default()).unwrap();
    run.run().unwrap();
    drop(run);
    assert!(!watch.is_over());
    fails(watch.set("u", 1.0, None), "invalid-request", "over");
    assert_eq!(watch.wait(1e9).unwrap().time, 1.0);
    assert!(watch.is_over() && watch.wait(1e9).is_none());
}

/// Run by hand with `--ignored` and optimisations.
#[test]
#[ignore = "measures time"]
fn a_watched_run_is_as_fast() {
    let model = driven();
    let options = Options { rtol: 1e-9, record: vec!["torque".into()], ..Options::until(60.0) };
    let measure = |watched: bool| {
        let mut run = model.simulate(&options).unwrap();
        // This reader needs a tenth of a second for each picture.
        let screen = watched.then(|| {
            let mut watch = run.watch(&WatchOptions::of(&["**"])).unwrap();
            std::thread::spawn(move || {
                while !watch.is_over() {
                    watch.wait(1.0);
                    std::thread::sleep(Duration::from_millis(100));
                }
            })
        });
        let begin = Instant::now();
        run.run().unwrap();
        let long = begin.elapsed().as_secs_f64();
        drop(run);
        if let Some(screen) = screen {
            screen.join().unwrap();
        }
        long
    };
    let best = |watched| (0..15).map(|_| measure(watched)).fold(f64::INFINITY, f64::min);
    let (alone, watched) = (best(false), best(true));
    println!(
        "{alone:.4} s alone, {watched:.4} s watched, {:.2} %",
        100.0 * (watched / alone - 1.0)
    );
    assert!(watched < 1.05 * alone);
}

#[test]
fn a_change_during_a_pause_never_shows_the_past() {
    let model = driven();
    let mut run = model.simulate(&Options::until(3.0)).unwrap();
    let mut watch = run.watch(&WatchOptions::default().at_pace(0.1)).unwrap();
    let (mut now, mut last) = (0.0, 0.0);
    for part in 0..400 {
        match part % 40 {
            10 => watch.pause(),
            // Long after the last picture.
            25 => watch.set("torque", f64::from(part % 7), None).unwrap(),
            30 => watch.resume(),
            _ => {}
        }
        for _ in 0..12 {
            run.advance_while(3.0, &mut || Some(now)).unwrap();
            if let Some(own) = watch.latest() {
                assert!(own.time >= last, "{} after {last}", own.time);
                last = own.time;
            }
            now += 0.005;
        }
    }
    assert!(last > 0.5 && run.changes().len() == 10, "{last}");
}

#[test]
fn a_run_goes_on_when_nobody_can_end_its_pause() {
    let model = driven();
    let mut run = model.simulate(&Options::until(1.0)).unwrap();
    let paused = WatchOptions { paused: true, ..WatchOptions::default().at_pace(1e-6) };
    let watch = run.watch(&paused).unwrap();
    let copy = watch.clone();
    drop(watch);
    assert_eq!(run.advance_for(1.0, 0.05).unwrap(), None);
    assert_eq!(run.time(), 0.0);
    // With a wish that nobody has heard.
    copy.pause();
    drop(copy);
    assert_eq!(run.run().unwrap(), Progress::Reached);
}

/// A delay, events of values, and a parameter that can change.
const BUSY: &str = "component busy
  inputs
    u = {4, 'V'};
  end
  parameters
    tau = {0.2, 's'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
    y = {value = {0, 'V'}, priority = priority.high};
  end
  variables (Event = true)
    count = 0;
  end
  events
    when edge(x > y)
      count = count + 1;
    elsewhen edge(x < y)
      count = count + 2;
    end
  end
  equations
    tau*der(x) == u - x + count*{0.01, 'V'};
    {0.3, 's'}*der(y) == delay(x, {70, 'ms'}, History = {0, 'V'}) - y;
  end
end
";

/// Whatever somebody does while watching, the notes repeat it to the last bit.
#[test]
fn whatever_somebody_does_can_be_repeated() {
    // A small generator, always with the same numbers.
    let mut state = 1_u32;
    let mut next = move |below: u32| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state % below
    };
    let busy = Project::from_text("busy.scape", BUSY).model(None, &[]).unwrap();
    let busy = busy.compile(&CompileOptions::adjustable(&["tau"])).unwrap();
    let models = [(driven(), "torque"), (busy, "u")];
    for round in 0..16 {
        let (model, input) = &models[round % 2];
        let options = kinds(2.0)[[0, 1, 3][round / 2 % 3]].clone();
        let mut run = model.simulate(&options).unwrap();
        let pace = [None, Some(1.0), Some(0.05), Some(20.0)][round / 2 % 4];
        let mut watch = run.watch(&WatchOptions { pace, ..WatchOptions::default() }).unwrap();
        let (mut now, mut last) = (0.0, 0.0);
        loop {
            match next(60) {
                0..3 => watch.set(input, f64::from(next(50)) - 20.0, None).unwrap(),
                3 if *input == "u" => {
                    watch.set("tau", 0.05 + 0.01 * f64::from(next(40)), None).unwrap();
                }
                4 => watch.pause(),
                5..10 => watch.resume(),
                10 => watch.set_pace(Some(0.02)).unwrap(),
                11 => watch.set_pace(Some(1.0 + f64::from(next(50)))).unwrap(),
                12 => watch.set_pace(None).unwrap(),
                _ => {}
            }
            let mut left = next(6);
            let mut clock = || {
                left = left.checked_sub(1)?;
                now += 1e-3 * f64::from(next(30));
                Some(now)
            };
            let turn = run.advance_while(2.0, &mut clock).unwrap();
            if let Some(own) = watch.latest() {
                assert!(own.time >= last, "round {round}: {} after {last}", own.time);
                last = own.time;
            }
            if let Turn::Done(own) = turn {
                assert_eq!(own, Progress::Reached);
                break;
            }
        }
        let changes = run.changes().to_vec();
        assert!(!changes.is_empty(), "round {round}");
        let mut again = model.simulate(&options).unwrap();
        again.repeat(&changes).unwrap();
        again.run().unwrap();
        assert_eq!(again.changes(), changes, "round {round}");
        same(&run, &again);
    }
}
