//! Factors never take more memory than allowed. This file has one test, so that
//! nothing else allocates at the same time.
#![allow(clippy::unwrap_used)]

mod common;

use std::alloc::System;
use std::fmt::Write;
use std::sync::Arc;

use common::{model, split};
use rustscape_realtime::{Kind, Method, Settings, SplitPlan, SplitSettings, Stepper};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};

#[global_allocator]
static ALLOCATOR: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// Five rectifiers that charge one capacitor over a common resistor, a resistor
/// that an event changes among five values, and a warm body that is not linear.
fn rectifiers() -> String {
    let (mut variables, mut equations, mut sum) = (String::new(), String::new(), String::new());
    for k in 0..5 {
        let _ = writeln!(variables, "    v{k} = {{0, 'V'}};\n    i{k} = {{0, 'A'}};");
        let _ = writeln!(
            equations,
            "    {{10, 'V'}}*sin(2*pi*(time*{{50, 'Hz'}} + {k}/5)) == v{k} + {{1, 'Ohm'}}*i{k} + node;
    if v{k} > {{0, 'V'}}
      i{k} == {{100, 'S'}}*v{k};
    else
      i{k} == {{1e-6, 'S'}}*v{k};
    end"
        );
        let _ = write!(sum, "{}i{k}", if k == 0 { "" } else { " + " });
    }
    format!(
        "
component rectifiers
  variables
    node = {{0, 'V'}};
    out = {{value = {{0, 'V'}}, priority = priority.high}};
    x = {{value = {{0, 'V'}}, priority = priority.high}};
    T = {{value = {{350, 'K'}}, priority = priority.high}};
{variables}  end
  variables (Event = true)
    R = {{1, 'Ohm'}};
  end
  events
    when edge(sin(2*pi*time*{{370, 'Hz'}}) > 0)
      R = {{1, 'Ohm'}} + mod(R, {{5, 'Ohm'}});
    end
  end
  equations
{equations}    node == out + {{0.2, 'Ohm'}}*({sum});
    {{1, 'mF'}}*der(out) == {sum} - out/{{50, 'Ohm'}};
    {{1, 'mF'}}*der(x) == (out - x)/R;
    {{0.1, 'J/K'}}*der(T) == {{1e-7, 'W/K^4'}}*({{300, 'K'}}^4 - T^4) + out^2/{{50, 'Ohm'}};
  end
end
"
    )
}

/// Bytes that preparing a run leaves allocated.
fn taken(plan: &Arc<SplitPlan>) -> (Stepper, usize) {
    let region = Region::new(ALLOCATOR);
    let run = Stepper::split(Arc::clone(plan));
    let change = region.change();
    (run, change.bytes_allocated - change.bytes_deallocated)
}

#[test]
fn factors_stay_within_their_memory() {
    let model = model(&rectifiers());
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let settings = Settings { method, ..Settings::new(1e-4) };
        let plan = |memory: usize| {
            split(&model, &settings, &SplitSettings { memory, ..SplitSettings::default() })
        };
        let without = plan(0);
        assert_eq!(without.memory(), 0);
        let rectifier = without.parts.iter().find(|part| part.modes == Some(32));
        assert!(rectifier.is_some_and(|part| part.kind == Kind::Switched), "{without}");
        // The values of R are not true or false, so that nobody knows how many
        // modes there are.
        let resistor =
            without.parts.iter().find(|part| part.kind == Kind::Switched && part.modes.is_none());
        assert!(resistor.is_some(), "{without}");
        let (mut run, base) = taken(&without);
        let mut wanted = Vec::new();
        let mut operations = Vec::new();
        for _ in 0..2_000 {
            let before = run.work().operations;
            assert!(run.step().is_good());
            operations.push(run.work().operations - before);
            wanted.extend_from_slice(run.values());
        }
        assert!(operations.iter().all(|count| *count == without.effort.most));

        let (mut hits, mut computed) = (Vec::new(), 0);
        for memory in [1, 63, 200, 777, 1_500, 4_000, 10_000, 64 * 1024, 1 << 20] {
            let plan = plan(memory);
            assert!(plan.memory() <= memory, "{} of {memory}", plan.memory());
            let (mut run, all) = taken(&plan);
            assert_eq!(run.kept().bytes, plan.memory());
            assert!(all - base <= memory, "{} bytes of {memory}", all - base);
            let region = Region::new(ALLOCATOR);
            for wanted in wanted.chunks_exact(run.values().len()) {
                let before = run.work().operations;
                run.step();
                // Factors that were kept are those that would be computed.
                assert!(run.values() == wanted, "{memory}");
                assert!(run.work().operations - before <= plan.effort.most);
            }
            let change = region.change();
            assert_eq!(change.allocations + change.reallocations + change.deallocations, 0);
            assert_eq!(run.kept().bytes, plan.memory());
            hits.push(run.kept().found);
            computed = run.kept().computed;
        }
        // More memory finds more, and enough of it finds everything linear. In each step
        // the warm body needs 3*3 iterations, and for each of 3 possible events
        // 3*(2 + 3). Beyond that only the five values of R need factors, once for each
        // length.
        assert!(hits.is_sorted() && hits[0] == 0 && hits[1] > 0, "{hits:?}");
        let rest = computed - 2_000 * (9 + 3 * 15);
        assert!((1..=5 * without.lengths.len() as u64).contains(&rest), "{rest}");
    }
}
