//! Which components the work of a run belongs to.

use rustscape::session::{CompileOptions, Options, Project, Simulation};

/// Fills at 1 m/s. The valve opens at 1.1 m, where the level begins to fall at
/// 1 m/s, and closes at 0.9 m.
const TANK: &str = "component tank
  inputs
    out = {0, 'm/s'};
  end
  outputs
    level = {value = {0, 'm'}, priority = priority.high};
  end
  equations
    der(level) == {1, 'm/s'} - out;
  end
end";

const VALVE: &str = "component valve
  inputs
    level = {0, 'm'};
  end
  outputs
    flow = {0, 'm/s'};
  end
  variables (Event = true)
    open = 0;
  end
  events
    when edge(level > {1.1, 'm'})
      open = 1;
    elsewhen edge(level < {0.9, 'm'})
      open = 0;
    end
  end
  equations
    flow == {2, 'm/s'}*open;
  end
end";

/// Passes a level once.
const ALARM: &str = "component alarm
  variables
    x = {value = 0, priority = priority.high};
    on = 0;
  end
  equations
    der(x) == {0.1, '1/s'};
    if x > 0.5
      on == 1;
    else
      on == 0;
    end
  end
end";

const PLANT: &str = "component plant
  components
    bell = alarm;
    basin = tank;
    outlet = valve;
  end
  connections
    connect(basin.level, outlet.level);
    connect(outlet.flow, basin.out);
  end
end";

fn finished(files: &[(&str, &str)], options: &Options) -> Simulation {
    let mut project = Project::new();
    for (name, text) in files {
        project.add_text(format!("{name}.scape"), *text);
    }
    let model = project.model(Some(files[0].0), &[]).unwrap_or_else(|error| panic!("{error}"));
    let mut run = model.compile(&CompileOptions::default()).unwrap().simulate(options).unwrap();
    run.run().unwrap();
    run
}

const FILES: [(&str, &str); 4] =
    [("plant", PLANT), ("tank", TANK), ("valve", VALVE), ("alarm", ALARM)];

#[test]
fn a_chattering_valve_comes_first() {
    let options = Options { profile: true, ..Options::until(20.0) };
    let run = finished(&FILES, &options);
    let profile = run.profile().unwrap();
    let valve = &profile.components[0];
    assert_eq!(valve.component, "outlet", "{profile}");
    assert_eq!(profile.by_events()[0].component, "outlet");
    // The first event is at 1.1 s, the others follow every 0.2 s up to 19.9 s.
    assert_eq!(valve.work.events, 95);
    let alarm = profile.components.iter().find(|own| own.component == "bell").unwrap();
    assert_eq!(alarm.work.events, 1);
    // It opens 48 times and closes 47 times.
    let counts: Vec<u64> = valve.conditions.iter().map(|own| own.count).collect();
    assert_eq!(counts, [48, 47]);
    assert!(valve.conditions[0].description.contains("level > 1.1"), "{profile}");
    // Most steps begin or end at one of its events.
    let steps = run.summary().work.steps;
    assert!(2 * valve.work.steps > steps, "{profile}");
    let text = profile.to_string();
    let first = text.lines().nth(1).unwrap();
    assert!(first.ends_with("`outlet`"), "{text}");
    assert!(
        text.contains("48 x the event on") && text.contains("in `outlet` (valve.scape:"),
        "{text}"
    );
}

#[test]
fn each_count_belongs_to_one_component() {
    let options = Options { profile: true, ..Options::until(20.0) };
    let run = finished(&FILES, &options);
    let (profile, all) = (run.profile().unwrap(), run.summary().work);
    let sum = |of: fn(&rustscape::solver::Work) -> u64| {
        profile.components.iter().map(|own| of(&own.work)).sum::<u64>() + of(&profile.other)
    };
    assert_eq!(sum(|work| work.steps), all.steps);
    assert_eq!(sum(|work| work.rejected_steps), all.rejected_steps);
    assert_eq!(sum(|work| work.newton_iterations), all.newton_iterations);
    assert_eq!(sum(|work| work.events), all.events);
    // No event comes from outside here.
    assert_eq!(profile.other.events, 0);
}

#[test]
fn the_fastest_part_decides_the_steps() {
    let files = [
        (
            "pair",
            "component pair
  components
    fast = swing(rate = {50, 'rad/s'});
    slow = swing(rate = {0.05, 'rad/s'});
  end
end",
        ),
        (
            "swing",
            "component swing
  parameters
    rate = {1, 'rad/s'};
  end
  variables
    x = {value = 1, priority = priority.high};
    y = {value = 0, priority = priority.high};
  end
  equations
    der(x) == -rate*y/{1, 'rad'};
    der(y) == rate*x/{1, 'rad'};
  end
end",
        ),
    ];
    let run = finished(&files, &Options { profile: true, ..Options::until(2.0) });
    let profile = run.profile().unwrap();
    let fast = &profile.components[0];
    assert_eq!(fast.component, "fast", "{profile}");
    let steps = run.summary().work.steps;
    assert!(10 * fast.work.steps > 9 * steps, "{profile}");
    assert!(fast.variables.iter().any(|(name, _)| name == "fast.x"), "{profile:?}");
}

#[test]
fn a_profile_changes_nothing_and_must_be_asked_for() {
    let options = Options::until(20.0);
    let plain = finished(&FILES, &options);
    assert_eq!(plain.profile().unwrap_err().code(), "invalid-request");
    let watched = finished(&FILES, &Options { profile: true, ..options });
    let (a, b) = (plain.results(), watched.results());
    assert_eq!(a.times().unwrap(), b.times().unwrap());
    assert_eq!(a.column("basin.level").unwrap(), b.column("basin.level").unwrap());
}
