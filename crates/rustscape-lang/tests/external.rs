//! Components whose equations call functions of the program.

use std::sync::{Arc, Mutex};

use rustscape_compile::{Options, compile};
use rustscape_lang::model::{ExternalFunction, Project, Workspace};
use rustscape_solve::{HostFunctions, Settings, Simulator};

/// A ball that keeps its number of impacts and its last speed outside of the
/// model. The mode `reset` lasts for one micro-step.
const BALL: &str = "component ball
  outputs
    height = {0, 'm'};
  end
  parameters
    g = {-9.81, 'm/s^2'};
  end
  variables
    h = {value = first#(value(g, 'm/s^2'))*{1, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  variables (Event = true, Access = private)
    epoch# = 0;
  end
  modecharts (Access = private)
    mode# = modechart
      modes
        mode run
          equations
            der(h) == slope#1(value(v, 'm/s'))*{1, 'm/s'};
            der(v) == g;
          end
        end
        mode reset
          entry
            epoch# = event#(epoch#, value(v, 'm/s'));
          end
          equations
            h == {0, 'm'};
            v == speed#(epoch#)*{1, 'm/s'};
          end
        end
      end
      transitions
        run -> reset -> run : due#(epoch#, value(h, 'm'), value(v, 'm/s')) > 0;
      end
    end
  end
  equations
    height == h;
  end
end
";

fn function(name: &str, arguments: usize, partials: &[Option<usize>]) -> ExternalFunction {
    let host = format!("ball.{name}");
    ExternalFunction { name: name.into(), host, arguments, partials: partials.to_vec() }
}

fn functions() -> Vec<ExternalFunction> {
    vec![
        function("first#", 1, &[None]),
        function("slope#1", 1, &[Some(2)]),
        function("slope#1/1", 1, &[None]),
        function("event#", 2, &[None; 2]),
        function("speed#", 1, &[None]),
        function("due#", 3, &[None; 3]),
        function("unused#", 0, &[]),
    ]
}

fn project() -> Project {
    Project::new().external("ball", "ball.fmu", BALL, functions())
}

#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "they are small counts"
)]
fn an_external_component_calls_functions_of_the_program() {
    let project = project();
    assert_eq!(project.check(), []);
    assert_eq!(project.components(), ["ball"]);
    let model = project.model("ball", &[]).unwrap();
    // Those that are called, and the derivative of one of them.
    let names: Vec<String> = model.hosts.iter().map(|host| host.name.clone()).collect();
    assert!(names.contains(&"ball.slope#1/1".to_owned()));
    assert!(!names.contains(&"ball.unused#".to_owned()));

    let speeds = Mutex::new(vec![0.0]);
    let hosts: HostFunctions = Arc::new(move |id, a, _| {
        let mut speeds = speeds.lock().unwrap();
        Ok(match &*names[id.index()] {
            "ball.first#" | "ball.slope#1/1" => 1.0,
            "ball.slope#1" => a[0],
            "ball.event#" => {
                speeds.push(-0.5 * a[1]);
                (speeds.len() - 1) as f64
            }
            "ball.speed#" => speeds[a[0] as usize],
            "ball.due#" => f64::from(u8::from(a[1] <= 0.0 && a[2] < 0.0)),
            other => panic!("{other} was called"),
        })
    });
    let model = compile(&model, &Options::default()).unwrap();
    let settings = Settings { relative_tolerance: 1e-9, ..Settings::default() };
    let mut run = Simulator::new(Arc::new(model), settings).unwrap();
    run.set_host_functions(hosts);
    // It falls for sqrt(2/g) and returns with half the speed.
    let fall = (2.0 / 9.81_f64).sqrt();
    run.advance(1.5 * fall).unwrap();
    // Half the time of the second flight is half of `fall`, at a quarter of the
    // height.
    assert!((run.value("height").unwrap() - 0.25).abs() < 1e-6, "{:?}", run.value("height"));
    assert!(run.value("v").unwrap().abs() < 1e-5);
    assert_eq!(run.warnings(), []);
    // Names of the program stay out of results.
    assert!(run.trace().names.iter().all(|name| !name.contains('#')), "{:?}", run.trace().names);
}

#[test]
fn only_the_external_component_can_call_them() {
    let user = "component user
      variables x = 0; end
      equations x == first#(1); end
    end";
    let messages = project().source("user.scape", user).check();
    assert!(messages.iter().any(|message| message.message.contains('#')), "{messages:?}");
    let user = "component user
      components b = ball(g = {-1.6, 'm/s^2'}); end
      outputs y = {0, 'm'}; end
      equations y == b.height; end
    end";
    let project = project().source("user.scape", user);
    assert_eq!(project.check(), []);
    assert!(project.model("user", &[]).is_ok());
}

#[test]
fn wrong_calls_and_names_are_errors() {
    let text = BALL.replace("speed#(epoch#)", "speed#(epoch#, 1)");
    let project =
        Project::new().external("ball", "ball.fmu", text, vec![function("speed#", 1, &[None])]);
    let messages = project.check();
    assert!(messages.iter().any(|m| m.message.contains("`speed#` has 1 arguments")));
    assert!(messages.iter().any(|m| m.to_string().contains("ball.fmu:")));
}

#[test]
fn a_workspace_has_external_components() {
    let user = "component user
      components b = ball(g = {-1.6, 'm/s^2'}); end
      outputs y = {0, 'm'}; end
      equations y == b.height; end
    end";
    let look = |files: &mut Workspace| {
        while let Some(file) = files.pending().first() {
            let found = files.check(file).unwrap().run();
            files.accept(found);
        }
        files.messages()
    };
    let mut files = Workspace::new();
    files.set("user.scape", user);
    assert_eq!(look(&mut files)[0].code.as_deref(), Some("unknown-name"));
    files.add_external("ball", "ball.fmu", BALL, functions());
    // Only what uses the new name is looked at again.
    assert_eq!(files.pending(), ["user.scape"]);
    assert_eq!(look(&mut files), []);
    assert_eq!(files.defining("ball").next().unwrap().path(), "ball.fmu");
    let model = files.model("user.scape").unwrap();
    assert!(model.hosts.iter().any(|host| host.name == "ball.first#"));
    files.set("user.scape", &user.replace("'m/s^2'", "'m/s'"));
    assert_eq!(look(&mut files)[0].code.as_deref(), Some("unit-mismatch"));
}
