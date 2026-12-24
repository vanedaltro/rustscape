//! Plans in parts: which parts there are, and how the results compare with those
//! without a split.
#![allow(clippy::unwrap_used)]

mod common;

use std::fmt::Write;
use std::sync::Arc;

use common::{adjustable, close, model, split};
use rustscape_realtime::{
    Flags, Initial, Kind, Method, Part, Role, Settings, SplitPlan, SplitSettings, Stepper, compare,
    prepare_split,
};
use rustscape_solve::Simulator;

fn default(model: &Arc<rustscape_compile::CompiledModel>, settings: &Settings) -> Arc<SplitPlan> {
    split(model, settings, &SplitSettings::default())
}

/// The part that finds a variable.
fn part<'a>(plan: &'a SplitPlan, name: &str) -> &'a Part {
    let symbol = plan.plan.symbol(name).unwrap();
    let found = plan.parts.iter().find(|part| {
        let unknowns = part.unknowns.iter().map(|k| &plan.plan.unknowns[*k as usize]);
        let integrals = part.integrals.iter().map(|k| plan.plan.integrals[*k as usize].value);
        unknowns.map(|unknown| unknown.symbol).chain(integrals).any(|k| k as usize == symbol)
    });
    found.unwrap()
}

/// Two decays that disturb each other. The first is linear in `x` with a factor
/// that changes, the second has constant factors.
fn pair(there: f64, back: f64) -> String {
    format!(
        "
component couple
  variables
    x = {{value = 1, priority = priority.high}};
    y = {{value = 0.5, priority = priority.high}};
  end
  equations
    {{1, 's'}}*der(x) == -x*(1 + {there}*y);
    {{1, 's'}}*der(y) == {back}*x - y;
  end
end
"
    )
}

#[test]
fn a_continued_value_follows_its_old_rate() {
    let model = model(&pair(1.0, 1.0));
    let h = 0.01;
    let plan = default(&model, &Settings::new(h));
    assert_eq!(plan.parts.len(), 2);
    assert_eq!((part(&plan, "x").kind, part(&plan, "y").kind), (Kind::Varying, Kind::Constant));
    let names: Vec<&str> =
        plan.continued.iter().map(|k| &*plan.plan.symbols[*k as usize].name).collect();
    assert_eq!(names, ["y"]);
    // By hand: an error e of y changes x by -h x e/(1 + h(1+y)), and that y by
    // h/(1+h) times as much. Values of x up to 1.5 are examined.
    let coupling = plan.couplings.iter().find(|coupling| coupling.continued).unwrap();
    assert!((0.9e-4..1.6e-4).contains(&coupling.feedback), "{}", coupling.feedback);

    let mut run = Stepper::split(plan);
    // The rates at the start follow from the equations.
    let (mut x, mut y, mut rate) = (1.0, 0.5, 1.0 - 0.5);
    for _ in 0..200 {
        assert!(run.step().is_good());
        let assumed = y + h * rate;
        x /= 1.0 + h * (1.0 + assumed);
        y = (y + h * x) / (1.0 + h);
        rate = x - y;
        close(run.value("x").unwrap(), x, 1e-13);
        close(run.value("y").unwrap(), y, 1e-13);
        close(run.deviation(), (y - assumed).abs() / (y + 1.0), 1e-13);
    }
}

/// The error of a continued value is that of a straight line. So a split adds an
/// error of second order, also to methods of the first order.
#[test]
fn the_error_of_a_split_shrinks_with_the_square_of_the_step() {
    let model = model(&pair(3.0, 2.0));
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let added = |step: f64, steps: u32| {
            let plan = default(&model, &Settings { method, ..Settings::new(step) });
            assert_eq!(plan.parts.len(), 2);
            compare(&plan, steps).largest
        };
        let (long, short) = (added(0.01, 200), added(0.005, 400));
        assert!((3.5..4.5).contains(&(long / short)), "{method:?}: {long:e} and {short:e}");
        assert!(long < 1e-3, "{long:e}");
    }
}

#[test]
fn strong_couplings_are_not_cut() {
    let model = model(&pair(1.0, 1.0));
    // An error comes back with nearly h^2/(1 + h)^2, here more than a tenth.
    let plan = default(&model, &Settings::new(1.0));
    assert_eq!(plan.parts.len(), 1);
    assert!(plan.couplings.is_empty() && plan.continued.is_empty());
    let reason = plan.reason.as_ref().unwrap();
    assert_eq!(reason.code.as_deref(), Some("not-split"));
    assert!(reason.message.contains("is coupled too strongly"), "{}", reason.message);
    assert!(plan.to_string().contains(&reason.message));
    // One part gives the results without a split.
    assert!(compare(&plan, 50).largest < 1e-12);
    // A stricter limit has the same effect with short steps.
    let strict = SplitSettings { feedback: 1e-6, ..SplitSettings::default() };
    assert_eq!(split(&model, &Settings::new(0.01), &strict).parts.len(), 1);
}

#[test]
fn an_algebraic_loop_stays_in_one_part() {
    let model = model(
        "
component ring
  variables
    a = 0;
    b = 0;
  end
  equations
    a == cos(b) + time*{0.1, '1/s'};
    b == 0.5*a + 0.1*b^3;
  end
end
",
    );
    let plan = default(&model, &Settings::new(0.01));
    assert_eq!(plan.parts.len(), 1);
    let reason = &plan.reason.as_ref().unwrap().message;
    assert!(reason.contains("`ring`") && reason.contains("at the same moment"), "{reason}");
    assert_eq!(compare(&plan, 100).largest, 0.0);
}

/// An ideal switch makes two capacitors share their charge at once. In that mode,
/// a part with one of them alone would have nothing to find the current with.
#[test]
fn what_a_switch_joins_stays_together() {
    let model = model(
        "
component share
  variables
    v1 = {value = {10, 'V'}, priority = priority.high};
    v2 = {value = {0, 'V'}, priority = priority.high};
    i = {0, 'A'};
    T = {value = {300, 'K'}, priority = priority.high};
  end
  variables (Event = true)
    on = 0;
  end
  events
    when edge(time > {0.0105, 's'})
      on = 1;
    end
  end
  equations
    {1, 'mF'}*der(v1) == -i;
    {2, 'mF'}*der(v2) == i - v2/{100, 'Ohm'};
    if on > 0.5
      v1 == v2;
    else
      i == {0, 'A'};
    end
    {1, 'J/K'}*der(T) == {1e-7, 'W/K^4'}*({300, 'K'}^4 - T^4) + v2^2/{100, 'Ohm'};
  end
end
",
    );
    let plan = default(&model, &Settings::new(1e-3));
    assert!(plan.parts.len() > 1, "{plan}");
    assert_eq!(part(&plan, "v1"), part(&plan, "v2"));
    assert_eq!(part(&plan, "T").kind, Kind::Nonlinear);
    let mut run = Stepper::split(Arc::clone(&plan));
    for _ in 0..11 {
        assert!(run.step().is_good());
    }
    // The charge of 10 mC in 3 mF, a third of it for v1. It decays by 0.03 % in the
    // two short steps of the event at most.
    close(run.value("v1").unwrap(), 10.0 / 3.0, 1e-3);
    close(run.value("v2").unwrap(), 10.0 / 3.0, 1e-3);
    assert!(compare(&plan, 1000).largest < 1e-9);
}

/// A converter with a switch and a diode, a filter with many
/// sections, a motor with a fan, and a chain of masses that the losses heat.
fn plant(sections: usize, masses: usize) -> String {
    let mut variables = String::new();
    let mut equations = String::new();
    for k in 1..=sections {
        let _ = writeln!(variables, "    i{k} = {{value = {{0, 'A'}}, priority = priority.high}};");
        let _ = writeln!(variables, "    v{k} = {{value = {{0, 'V'}}, priority = priority.high}};");
        let before = if k == 1 { "out".to_owned() } else { format!("v{}", k - 1) };
        let next = if k == sections { "ia".to_owned() } else { format!("i{}", k + 1) };
        let _ = writeln!(
            equations,
            "    {{20, 'uH'}}*der(i{k}) == {before} - v{k} - {{0.05, 'Ohm'}}*i{k};
    {{50, 'uF'}}*der(v{k}) == i{k} - {next} - v{k}/{{200, 'Ohm'}};"
        );
    }
    for k in 1..=masses {
        let _ =
            writeln!(variables, "    T{k} = {{value = {{300, 'K'}}, priority = priority.high}};");
        let inflow = if k == 1 {
            "{0.5, 'Ohm'}*ia^2".to_owned()
        } else {
            format!("{{2, 'W/K'}}*(T{} - T{k})", k - 1)
        };
        let next = if k == masses { "{300, 'K'}".to_owned() } else { format!("T{}", k + 1) };
        let _ = writeln!(
            equations,
            "    {{0.05, 'J/K'}}*der(T{k}) == {inflow} - {{2, 'W/K'}}*(T{k} - {next});"
        );
    }
    format!(
        "
component plant
  variables
    il = {{value = {{0, 'A'}}, priority = priority.high}};
    out = {{value = {{0, 'V'}}, priority = priority.high}};
    ia = {{value = {{0, 'A'}}, priority = priority.high}};
    w = {{value = {{0, 'rad/s'}}, priority = priority.high}};
    vs = {{0, 'V'}};
    is = {{0, 'A'}};
    vd = {{0, 'V'}};
    id = {{0, 'A'}};
{variables}  end
  variables (Event = true)
    on = 1;
  end
  events
    when edge(sin(2*pi*time*{{20, 'kHz'}}) > 0)
      on = 1;
    elsewhen edge(sin(2*pi*time*{{20, 'kHz'}}) < 0)
      on = 0;
    end
  end
  equations
    if on > 0.5
      vs == {{0.01, 'Ohm'}}*is;
    else
      is == {{1e-6, 'S'}}*vs;
    end
    {{48, 'V'}} == vs - vd;
    is + id == il;
    {{0.2, 'mH'}}*der(il) == -vd - {{0.02, 'Ohm'}}*il - out;
    if vd > {{0, 'V'}}
      id == {{100, 'S'}}*vd;
    else
      id == {{1e-6, 'S'}}*vd;
    end
    {{100, 'uF'}}*der(out) == il - i1;
    {{1, 'mH'}}*der(ia) == v{sections} - {{0.5, 'Ohm'}}*ia - {{0.05, 'V*s/rad'}}*w;
    {{1e-4, 'kg*m^2'}}*der(w) == {{0.05, 'N*m/A'}}*ia - {{1e-6, 'N*m*s^2/rad^2'}}*w*abs(w);
{equations}  end
end
"
    )
}

#[test]
fn a_plant_is_split_by_how_its_parts_are_solved() {
    let model = model(&plant(6, 8));
    let settings = Settings::new(1e-6);
    let plan = default(&model, &settings);
    assert!(plan.reason.is_none(), "{plan}");
    // Switch and diode have two conditions with four modes, the fan is not linear.
    let converter = part(&plan, "id");
    assert_eq!((converter.kind, converter.modes), (Kind::Switched, Some(4)));
    assert_eq!(part(&plan, "w").kind, Kind::Nonlinear);
    assert_eq!(part(&plan, "v3").kind, Kind::Constant);
    assert_eq!(part(&plan, "T5").kind, Kind::Constant);
    // Each equation and each unknown is in one part.
    let count = plan.plan.equations.len();
    for list in [|part: &Part| part.equations.clone(), |part: &Part| part.unknowns.clone()] {
        let mut all: Vec<u32> = plan.parts.iter().flat_map(list).collect();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..u32::try_from(count).unwrap()));
    }
    // No step takes less without a split, and none more than was promised.
    let mut run = Stepper::split(Arc::clone(&plan));
    let mut before = 0;
    for _ in 0..500 {
        run.step();
        let operations = run.work().operations;
        assert_eq!(operations - before, plan.effort.usual);
        before = operations;
    }
    assert_eq!(run.kept().computed % 500, 0);
    assert!(3 * plan.effort.usual < plan.effort.whole, "{:?}", plan.effort);
    assert!(plan.effort.usual < plan.effort.most && plan.effort.most < plan.effort.whole);
}

/// Two decays a thousand times faster than a step. Only a hundredth of an error
/// comes back, but the trapezoidal rule does not damp what is so fast, and the
/// eigenvalues of a step in parts, calculated separately, reach 1.031.
#[test]
fn a_split_that_would_be_unstable_is_not_made() {
    let model = model(
        "
component swift
  variables
    a = {value = 1, priority = priority.high};
    b = {value = 1, priority = priority.high};
  end
  equations
    {1, 's'}*der(a) == -1e6*a*(1 + 1e-3*a^2) - 1e7*b;
    {1, 's'}*der(b) == 1e3*a - 1e6*b;
  end
end
",
    );
    let trapezoidal = Settings { method: Method::Trapezoidal, ..Settings::new(1e-3) };
    let plan = default(&model, &trapezoidal);
    assert_eq!(plan.parts.len(), 1, "{plan}");
    let reason = &plan.reason.as_ref().unwrap().message;
    assert!(reason.contains("changes too fast to be continued"), "{reason}");
    // Backward Euler damps it, with the split too.
    let plan = default(&model, &Settings::new(1e-3));
    assert_eq!((plan.parts.len(), plan.continued.len()), (2, 1));
    let mut run = Stepper::split(plan);
    for _ in 0..2000 {
        run.step();
    }
    assert!(run.value("a").unwrap().abs() < 1e-12 && run.value("b").unwrap().abs() < 1e-12);
}

/// The largest value of `x` in a run without a split and in one with it, and the
/// number of steps with a flag.
fn sizes(plan: &Arc<SplitPlan>, steps: u32) -> ([f64; 2], u32) {
    let mut runs = [Stepper::new(Arc::clone(&plan.plan)), Stepper::split(Arc::clone(plan))];
    let (mut sizes, mut flagged) = ([0.0_f64; 2], 0);
    for _ in 0..steps {
        for (run, size) in runs.iter_mut().zip(&mut sizes) {
            flagged += u32::from(!run.step().is_good());
            *size = size.max(run.value("x").unwrap().abs());
        }
    }
    (sizes, flagged)
}

/// An oscillation without damping, with a tenth of a radian in a step. The
/// trapezoidal rule keeps its size. With a continued value it would grow by about
/// `0.1^4/8` in each step, which no flag shows, and by a quarter in 20000 steps.
#[test]
fn an_oscillation_does_not_gain_energy() {
    let model = model(
        "
component swinging
  variables
    x = {value = 1, priority = priority.high};
    v = {value = 0, priority = priority.high};
    energy = 1;
  end
  equations
    {1, 's'}*der(x) == 100*v - 1e-6*x^3;
    {1, 's'}*der(v) == -100*x*(1 + 1e-6*x^2);
    energy == x^2 + v^2;
  end
end
",
    );
    let settings = Settings { method: Method::Trapezoidal, ..Settings::new(1e-3) };
    let (found, flagged) = sizes(&default(&model, &settings), 20_000);
    // The first step is backward Euler, which divides the size by this root.
    let size = 1.01_f64.sqrt().recip();
    assert!(found.iter().all(|found| (found - size).abs() < 1e-3), "{found:?}");
    assert_eq!(flagged, 0);
}

/// The same with a ring of 70 oscillations, which are too many to square the matrix
/// of a step. Here a run of some steps has to show that they would grow.
#[test]
fn many_oscillations_do_not_gain_energy() {
    let count = 70;
    let (mut variables, mut equations) = (String::new(), String::new());
    for k in 0..count {
        let (x, first) = if k == 0 { ("x".to_owned(), 1) } else { (format!("x{k}"), 0) };
        let _ = writeln!(variables, "{x} = {{value = {first}, priority = priority.high}};");
        let _ = writeln!(variables, "v{k} = {{value = 0, priority = priority.high}};");
        let next = if k + 1 == count { "x".to_owned() } else { format!("x{}", k + 1) };
        // Each force acts on both neighbours, so that they exchange energy only.
        let before = (k + count - 1) % count;
        let _ = writeln!(
            equations,
            "{{1, 's'}}*der({x}) == 200*v{k} - 20*v{before} - 1e-6*{x}^3;
{{1, 's'}}*der(v{k}) == -200*{x} + 20*{next};"
        );
    }
    let text = format!("component ring\nvariables\n{variables}end\nequations\n{equations}end\nend");
    let settings = Settings { method: Method::Trapezoidal, ..Settings::new(1e-3) };
    let plan = default(&model(&text), &settings);
    assert!(plan.continued.is_empty(), "{plan}");
    let reason = &plan.reason.as_ref().unwrap().message;
    assert!(reason.contains("changes too fast to be continued"), "{reason}");
}

/// Two decays that turn into each other as soon as `s` is not zero any more. At
/// the start there is nothing between them.
#[test]
fn couplings_that_begin_later_are_seen() {
    let model = model(
        "
component later
  variables
    s = {value = 0, priority = priority.high};
    x = {value = 0, priority = priority.high};
    y = {value = 0, priority = priority.high};
  end
  equations
    {1, 's'}*der(s) == 20*(1 - s);
    {1, 's'}*der(x) == -5*x + 600*s*y + 1;
    {1, 's'}*der(y) == -600*s*x - 5*y;
  end
end
",
    );
    for (method, step) in [(Method::Trapezoidal, 1e-3), (Method::BackwardEuler, 2e-3)] {
        let plan = default(&model, &Settings { method, ..Settings::new(step) });
        assert_eq!(part(&plan, "x"), part(&plan, "y"), "{plan}");
        let ([whole, parts], flagged) = sizes(&plan, 2000);
        close(parts, whole, 1e-9);
        assert_eq!(flagged, 0);
    }
}

#[test]
fn a_value_that_is_not_finite_is_an_infinite_difference() {
    // Infinite at 5 ms, with and without a split.
    let pole = model(
        "
component pole
  variables
    a = 0;
  end
  equations
    a == {1, 's'}/(time - {0.005, 's'});
  end
end
",
    );
    let found = compare(&default(&pole, &Settings::new(1e-3)), 10);
    assert_eq!((found.largest, &*found.variable), (f64::INFINITY, "a"));
    assert_eq!(found.flagged, (1, 1));
}

/// A sensor that follows within a nanosecond moves at once with what it measures,
/// also when that jumps. So it must never use a continued value of it.
#[test]
fn what_moves_at_once_is_not_continued() {
    for (sensor, body) in [("a", "b"), ("b", "a")] {
        let model = model(&format!(
            "
component measured
  variables
    a = {{value = 1, priority = priority.high}};
    b = {{value = 1, priority = priority.high}};
  end
  variables (Event = true)
    u = 0;
  end
  events
    when edge(time > {{0.0205, 's'}})
      u = 3;
    end
  end
  equations
    {{1, 'ns'}}*der({sensor}) == {body} - {sensor};
    {{1, 's'}}*der({body}) == u - {body}*(1 + 0.01*{sensor} + {body}^2);
  end
end
"
        ));
        let plan = default(&model, &Settings::new(1e-3));
        let names = plan.continued.iter().map(|k| &*plan.plan.symbols[*k as usize].name);
        assert_eq!(names.collect::<Vec<_>>(), [sensor], "{plan}");
        let found = compare(&plan, 200);
        assert!(found.largest < 1e-6 && found.flagged == (0, 0), "{found:?}");
    }
}

/// The variable-step solver judges both runs. The split may not make the largest
/// error of any variable much larger.
#[test]
fn a_split_keeps_the_accuracy_of_the_steps() {
    let model = model(&plant(3, 4));
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let settings = Settings { method, ..Settings::new(2e-7) };
        let plan = default(&model, &settings);
        assert!(plan.parts.len() > 2 && !plan.continued.is_empty(), "{plan}");
        let mut runs = [Stepper::new(Arc::clone(&plan.plan)), Stepper::split(Arc::clone(&plan))];
        let mut reference = Simulator::new(model.clone(), common::tight(1e-8)).unwrap();
        let symbols: Vec<usize> = (0..plan.plan.symbols.len())
            .filter(|k| plan.plan.symbols[*k].role == Role::Integrated)
            .collect();
        let mut largest = vec![0.0_f64; symbols.len()];
        let mut errors = [vec![0.0_f64; symbols.len()], vec![0.0_f64; symbols.len()]];
        for _ in 0..40 {
            for run in &mut runs {
                for _ in 0..200 {
                    let status = run.step();
                    assert!(status.is_good(), "{status:?} at {}", run.time());
                }
            }
            reference.advance(runs[0].time()).unwrap();
            for (k, symbol) in symbols.iter().enumerate() {
                let right = reference.value(&plan.plan.symbols[*symbol].name).unwrap();
                largest[k] = largest[k].max(right.abs());
                for (errors, run) in errors.iter_mut().zip(&runs) {
                    errors[k] = errors[k].max((run.values()[*symbol] - right).abs());
                }
            }
        }
        for (k, symbol) in symbols.iter().enumerate() {
            let [whole, parts] = [errors[0][k] / largest[k], errors[1][k] / largest[k]];
            let name = &plan.plan.symbols[*symbol].name;
            println!("{method:?} {name}: {whole:.2e} without a split, {parts:.2e} with it");
            assert!(parts < 0.02 && parts < 1.5 * whole + 1e-3, "{name}: {parts} and {whole}");
        }
    }
}

/// A filter that is a thousand times faster than a step, behind a source whose
/// equation changes. The trapezoidal rule would let it swing around the new value
/// to nearly the double, so that a change of a condition in one part must end that
/// rule for the parts after it as well.
#[test]
fn a_switch_does_not_make_later_parts_swing() {
    let model = model(
        "
component swing
  variables
    y = 0;
    f = {value = 1, priority = priority.high};
    T = {value = 1, priority = priority.high};
  end
  equations
    if time < {0.0105, 's'}
      y == 1;
    else
      0.1*y == 0.5;
    end
    {1, 'us'}*der(f) == y - f;
    {1, 's'}*der(T) == f - T^4;
  end
end
",
    );
    let plan = default(&model, &Settings { method: Method::Trapezoidal, ..Settings::new(1e-3) });
    assert_eq!(part(&plan, "y").kind, Kind::Switched, "{plan}");
    assert_eq!(part(&plan, "f").kind, Kind::Constant, "{plan}");
    assert_eq!(plan.continued, [] as [u32; 0]);
    let mut run = Stepper::split(plan);
    for _ in 0..10 {
        run.step();
        close(run.value("f").unwrap(), 1.0, 1e-12);
    }
    // By hand: backward Euler in the step with the change, then the trapezoidal rule.
    let ratio = 1000.0;
    let mut f = (1.0 + ratio * 5.0) / (1.0 + ratio);
    for _ in 0..5 {
        run.step();
        close(run.value("f").unwrap(), f, 1e-9);
        f = ((1.0 - 0.5 * ratio) * f + ratio * 5.0) / (1.0 + 0.5 * ratio);
    }
}

/// Factors that do not fit are computed again, and give the very same results.
#[test]
fn a_changed_parameter_renews_the_factors() {
    let text = "
component bridge
  parameters
    R = {10, 'Ohm'};
  end
  variables
    v = {value = {0, 'V'}, priority = priority.high};
    T = {value = {300, 'K'}, priority = priority.high};
  end
  equations
    {1, 'mF'}*der(v) == ({5, 'V'} - v)/R;
    {1, 'J/K'}*der(T) == {1e-7, 'W/K^4'}*({300, 'K'}^4 - T^4) + v^2/{1, 'Ohm'};
  end
end
";
    let model = adjustable(text, &["R"]);
    let h = 1e-3;
    let plan = default(&model, &Settings::new(h));
    assert_eq!((plan.parts.len(), part(&plan, "v").kind), (2, Kind::Constant));
    let mut run = Stepper::split(plan);
    let mut v = 0.0;
    for (resistance, computed) in [(10.0, 0), (2.0, 1), (10.0, 1)] {
        let before = run.kept();
        run.set_parameter("R", resistance).unwrap();
        // The other part always computes its factors, nine times in each step.
        let steps = 20;
        for _ in 0..steps {
            assert!(run.step().is_good());
            let share = h / (resistance * 1e-3);
            v = (v + share * 5.0) / (1.0 + share);
            close(run.value("v").unwrap(), v, 1e-12);
        }
        let kept = run.kept();
        assert_eq!(kept.found - before.found, steps - computed.max(1));
        assert_eq!(kept.bytes, before.bytes);
    }
}

#[test]
fn a_large_change_within_a_step_is_flagged() {
    // A jump of the input makes `y` leave the line on which it is continued.
    let model = model(
        "
component kicked
  inputs
    u = 0;
  end
  variables
    x = {value = 1, priority = priority.high};
    y = {value = 0, priority = priority.high};
  end
  equations
    {1, 's'}*der(x) == -x*(1 + y);
    {1, 's'}*der(y) == x - y + u;
  end
end
",
    );
    let plan = default(&model, &Settings::new(0.01));
    assert_eq!(plan.parts.len(), 2);
    let mut run = Stepper::split(plan);
    assert!(run.step().is_good());
    run.set_input("u", 100.0).unwrap();
    assert_eq!(run.step().flags, Flags::PARTS_DIFFER);
    // By hand: h*100/(1 + h) more than expected, relative to 1 + y.
    let change = 0.01 * 100.0 / 1.01;
    close(run.deviation(), change / (1.0 + run.value("y").unwrap()), 1e-3);
    assert!(run.step().is_good());
}

#[test]
fn settings_without_sense_are_refused() {
    let model = model(&pair(1.0, 1.0));
    let codes = |split: &SplitSettings| {
        let errors = prepare_split(&model, &Settings::new(0.01), &Initial::default(), split);
        errors.unwrap_err().iter().map(|error| error.code.clone().unwrap()).collect::<Vec<_>>()
    };
    for feedback in [0.0, 0.6, f64::NAN] {
        assert_eq!(codes(&SplitSettings { feedback, ..Default::default() }), ["invalid-setting"]);
    }
    for deviation in [0.0, f64::INFINITY] {
        assert_eq!(codes(&SplitSettings { deviation, ..Default::default() }), ["invalid-setting"]);
    }
    for (memory, wrong) in [(1 << 30, false), ((1 << 30) + 1, true), (usize::MAX, true)] {
        let split = SplitSettings { memory, ..Default::default() };
        let found = prepare_split(&model, &Settings::new(0.01), &Initial::default(), &split);
        assert_eq!(found.is_err(), wrong, "{memory}");
    }
    // No memory is a sensible choice.
    let none = SplitSettings { memory: 0, ..Default::default() };
    assert_eq!(split(&model, &Settings::new(0.01), &none).memory(), 0);
}

/// Numbers from zero to one that are always the same.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self.0 * 48_271 % 0x7fff_ffff;
        f64::from(u32::try_from(self.0).unwrap()) / f64::from(0x7fff_ffff_u32)
    }
}

/// A network of decays with random connections, some with products, some behind
/// conditions, some algebraic. Conditions change slopes but no values, or some
/// networks would switch without end.
fn random(dice: &mut Dice) -> String {
    let count = 6;
    let (mut variables, mut equations) = (String::new(), String::new());
    for k in 0..count {
        let first = dice.roll();
        let _ =
            writeln!(variables, "x{k} = {{value = {first}, priority = priority.high}}; a{k} = 0;");
        let mut sum = format!("-{}*x{k}", 1.0 + 9.0 * dice.roll());
        for other in (0..count).filter(|other| *other != k) {
            let factor = 10.0 * (dice.roll() - 0.5);
            let term = match (12.0 * dice.roll()).floor() {
                0.0 => format!(" + {factor}*x{other}"),
                1.0 => format!(" + {factor}*sin(x{other})*x{k}"),
                2.0 => format!(" + (if x{other} > 0.3, {factor}*(x{other} - 0.3) else 0 end)"),
                3.0 => format!(" + {factor}*tanh(x{other})"),
                4.0 if other < k => format!(" + {factor}*a{other}"),
                _ => String::new(),
            };
            sum += &term;
        }
        let factor = dice.roll();
        let _ = writeln!(equations, "{{0.1, 's'}}*der(x{k}) == {sum} + sin(time*{{9, '1/s'}});");
        let _ = writeln!(equations, "a{k} == {factor}*tanh(x{k});");
    }
    format!("component web\nvariables\n{variables}end\nequations\n{equations}end\nend\n")
}

/// The largest error of an integrated variable without a split, relative to its
/// largest value.
fn error_of_steps(
    model: &Arc<rustscape_compile::CompiledModel>,
    plan: &SplitPlan,
    steps: u32,
) -> f64 {
    let mut run = Stepper::new(Arc::clone(&plan.plan));
    let mut reference = Simulator::new(model.clone(), common::tight(1e-8)).unwrap();
    let all = plan.plan.symbols.iter().enumerate();
    let symbols: Vec<usize> =
        all.filter(|(_, symbol)| symbol.role == Role::Integrated).map(|(k, _)| k).collect();
    let mut errors = vec![(0.0_f64, 0.0_f64); symbols.len()];
    for _ in 0..steps {
        run.step();
        reference.advance(run.time()).unwrap();
        for (symbol, (error, size)) in symbols.iter().zip(&mut errors) {
            let right = reference.value(&plan.plan.symbols[*symbol].name).unwrap();
            *error = error.max((run.values()[*symbol] - right).abs());
            *size = size.max(right.abs());
        }
    }
    errors.iter().map(|(error, size)| error / size).fold(0.0, f64::max)
}

#[test]
fn random_networks_give_the_same_with_and_without_a_split() {
    let mut dice = Dice(90_210);
    let (mut split_count, mut continued, mut marked) = (0, 0, 0);
    for case in 0..60 {
        let text = random(&mut dice);
        let model = model(&text);
        // Decays take from 0.01 s on. The error of a split must be much smaller than
        // that of the steps for short steps. For long ones it may be as large, and
        // larger only if a flag says so.
        for (step, steps, share) in [(1e-4, 2000, 0.1), (5e-3, 200, 1.0)] {
            let plan = default(&model, &Settings::new(step));
            split_count += u32::from(plan.parts.len() > 1);
            continued += u32::from(!plan.continued.is_empty());
            assert!(plan.effort.usual <= plan.effort.most);
            let own = error_of_steps(&model, &plan, steps);
            let found = compare(&plan, steps);
            assert_eq!(found.flagged.0, 0);
            let limit = if share == 1.0 && found.flagged.1 > 0 { 1.0 } else { share * own + 1e-3 };
            marked += u32::from(found.flagged.1 > 0);
            println!("{case} at {step}: split {:.2e} of {own:.2e}", found.largest);
            assert!(found.largest < limit, "{case} at {step}: {found:?}, {own}\n{plan}\n{text}");
        }
    }
    // The test is worth nothing if hardly any of them is split.
    assert!(split_count > 60 && continued > 30, "{split_count} and {continued}");
    assert!(marked < 40, "{marked}");
}

/// The same with an event variable that jumps and changes a slope, and with a
/// variable that a chart sets back when it becomes too large.
fn eventful(dice: &mut Dice) -> String {
    let text = random(dice);
    let (rate, jump) = (10.0 + 60.0 * dice.roll(), 5.0 * (dice.roll() - 0.5));
    let start = text.find("{0.1, 's'}*der(x4) ==").unwrap();
    let line = text[start..].lines().next().unwrap().to_owned();
    let text = text.replacen(&line, "", 1).replacen(
        "der(x1) == ",
        "der(x1) == u*(1 + 0.2*x2) - g*x1 + ",
        1,
    );
    let events = format!(
        "end
variables (Event = true)
u = 0; g = 1; target = 0;
end
events
when edge(sin(time*{{{rate}, '1/s'}}) > 0)
u = {jump} - u; g = 3 - g;
end
end
modecharts
m = modechart
modes
mode free
equations
{line}
end
end
mode back
entry
target = x4 - 0.7;
end
equations
x4 == target;
end
end
end
transitions
free -> back -> free : x4 > 0.4;
end
end
end
equations
"
    );
    text.replacen("end\nequations\n", &events, 1)
}

#[test]
fn random_networks_with_events_stay_close() {
    let mut dice = Dice(777);
    let mut continued = 0;
    for case in 0..20 {
        let text = eventful(&mut dice);
        let model = model(&text);
        for method in [Method::BackwardEuler, Method::Trapezoidal] {
            let plan = default(&model, &Settings { method, ..Settings::new(1e-4) });
            continued += u32::from(!plan.continued.is_empty());
            let own = error_of_steps(&model, &plan, 2000);
            let found = compare(&plan, 2000);
            println!("{case} {method:?}: split {:.2e} of {own:.2e}", found.largest);
            assert_eq!(found.flagged, (0, 0), "{case}\n{plan}");
            assert!(found.largest < 0.1 * own + 1e-3, "{case}: {found:?}, {own}\n{plan}\n{text}");
        }
    }
    assert!(continued > 30, "{continued}");
}
