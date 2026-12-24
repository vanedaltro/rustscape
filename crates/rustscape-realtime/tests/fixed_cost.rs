//! Every step costs the same and allocates nothing. This file has one test, so
//! that nothing else allocates at the same time.
#![allow(clippy::unwrap_used)]

mod common;

use std::alloc::System;

use common::{model, stepper};
use rustscape_realtime::{Flags, Method, Settings, Work};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};

#[global_allocator]
static ALLOCATOR: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// A ball that bounces, a sampled controller, an ideal diode and a table, so
/// that steps with and without events, impacts and other modes follow each
/// other.
const MIXED: &str = "
component mixed
  parameters
    keep = 0.6;
    knots = [0, 1, 2, 4];
    values = [0, 2, 3, 3.5];
  end
  variables
    height = {value = {0.2, 'm'}, priority = priority.high};
    speed = {value = {0, 'm/s'}, priority = priority.high};
    x = {value = 0.5, priority = priority.high};
    i = {0, 'A'};
    v = {0, 'V'};
    look = 0;
    clock = 0;
  end
  variables (Event = true)
    leaving = {0, 'm/s'};
    held = 0;
    bounces = 0;
  end
  modecharts
    contact = modechart
      modes
        mode flight
          equations
            der(speed) == {-9.81, 'm/s^2'};
          end
        end
        mode impact
          entry
            leaving = -keep*speed;
            bounces = bounces + 1;
          end
          equations
            speed == leaving;
          end
        end
      end
      transitions
        flight -> impact -> flight : height < {0, 'm'} && speed < {0, 'm/s'};
      end
    end
  end
  events
    when edge(clock > 0)
      held = 1 - x;
    end
  end
  equations
    der(height) == speed;
    clock == sin(2*pi*time*{20, 'Hz'});
    der(x)*{0.1, 's'} == held - x^3;
    look == tablelookup(knots, values, 1 + x);
    {5, 'V'}*sin(2*pi*time*{50, 'Hz'}) == {10, 'Ohm'}*i + v;
    if v > {0, 'V'}
      i == {0.1, 'S'}*v;
    else
      i == {1e-6, 'S'}*v;
    end
  end
end
";

/// The equations for `a` and `b` say the same after 0.1 s.
const SINGULAR: &str = "
component singular
  variables
    a = 0;
    b = 0;
  end
  variables (Event = true)
    kick = 0;
  end
  events
    when edge(time > {0.05, 's'})
      kick = 1;
    end
  end
  equations
    if time < {0.1, 's'}
      a == 2 + kick;
      b == 1;
    else
      a + b == 3;
      2*a + 2*b == 6;
    end
  end
end
";

fn difference(after: Work, before: Work) -> Work {
    Work {
        operations: after.operations - before.operations,
        iterations: after.iterations - before.iterations,
        impulse_iterations: after.impulse_iterations - before.impulse_iterations,
    }
}

#[test]
fn every_step_has_the_same_cost_and_allocates_nothing() {
    // The counter must see allocations, or the test below would prove nothing.
    let region = Region::new(ALLOCATOR);
    drop(std::hint::black_box(vec![1_u8; 100]));
    assert!(region.change().allocations >= 1);

    let mixed = model(MIXED);
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let settings = Settings {
            method,
            newton_iterations: 4,
            mode_iterations: 2,
            event_iterations: 3,
            impulse_iterations: 5,
            ..Settings::new(1e-3)
        };
        let mut run = stepper(&mixed, &settings);
        let (mut costs, mut open) = (Vec::with_capacity(2_000), 0);
        let region = Region::new(ALLOCATOR);
        for k in 0..2_000 {
            let before = run.work();
            if k == 1_000 {
                run.restart();
            }
            let status = run.step();
            open += u32::from(status.flags.contains(Flags::EVENTS_OPEN));
            costs.push(difference(run.work(), before));
        }
        let change = region.change();
        assert_eq!(change.allocations + change.reallocations + change.deallocations, 0);

        assert!(costs.iter().all(|cost| *cost == costs[0]), "{method:?}");
        // Two solutions with the given number of iterations for the step, and as
        // many to find the jump and to settle after each possible event.
        assert_eq!(costs[0].iterations, 2 * 4 + 3 * 2 * 4);
        assert_eq!(costs[0].impulse_iterations, 3 * 2 * 5);
        assert!(costs[0].operations > 100);

        // Things did happen: a ball dropped from 0.2 m hits the floor after
        // 0.2 s, and then several times.
        assert!(run.value("bounces").unwrap() >= 3.0);
        assert!(run.value("held").unwrap() > 0.0);
        assert_eq!(open, 0);
    }

    // A jump that cannot be solved costs as much as any other.
    let mut run = stepper(&model(SINGULAR), &Settings::new(1e-3));
    let (mut costs, mut flags) = (Vec::new(), Vec::new());
    for _ in 0..200 {
        let before = run.work();
        flags.push(run.step().flags.contains(Flags::SINGULAR));
        costs.push(difference(run.work(), before));
    }
    assert!(!flags[0] && flags[199]);
    assert!(costs.iter().all(|cost| *cost == costs[0]));
}
