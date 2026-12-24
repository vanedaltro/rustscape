//! Models that need every part of the generated code.
#![allow(dead_code)]

use std::fmt::Write;

/// Bounces, samples, an ideal diode and a table: events with impacts, modes and
/// conditions.
pub const MIXED: &str = "component mixed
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
    assert(height > {-0.1, 'm'} && x < 0.7, 'x stays small', Action = simscape.enum.assert.action.warn);
  end
end
";

/// A body hits another one that stands still by friction, which cannot hold it.
/// Without a look at the forces of the jump, it would stay.
pub const HIT: &str = "component hit
  variables
    v1 = {value = {4, 'm/s'}, priority = priority.high};
    v2 = {value = {0, 'm/s'}, priority = priority.high};
    f = {0, 'N'};
    rub = {0, 'N'};
  end
  modecharts
    joint = modechart
      modes
        mode apart
          equations
            f == {0, 'N'};
          end
        end
        mode together
          equations
            v1 == v2;
          end
        end
      end
      transitions
        apart -> together : time > {0.0305, 's'};
      end
    end
    floor = modechart
      modes
        mode stuck
          equations
            v2 == {0, 'm/s'};
          end
        end
        mode slides
          equations
            rub == {2, 'N'};
          end
        end
      end
      transitions
        stuck -> slides : rub > {3, 'N'};
        slides -> stuck : v2 < {0, 'm/s'};
      end
    end
  end
  equations
    {1, 'kg'}*der(v1) == -f;
    {1, 'kg'}*der(v2) == f - rub;
  end
end
";

/// Two equations change places, so that no order of elimination suits both
/// cases.
pub const PLACES: &str = "component places
  variables
    a = 0;
    b = 0;
    c = 0;
    x = {value = 0, priority = priority.high};
  end
  equations
    if x < 0.55
      a == 1 + x;
      b == 2;
    else
      b == 1 + x;
      a == 4;
    end
    c == a*b;
    der(x)*{1, 's'} == 1 + 0.01*c;
  end
end
";

/// An input, its filter, and a resistance that can change.
pub const FILTER: &str = "component filter
  parameters
    R = {1, 'kOhm'};
    C = {1, 'uF'};
  end
  inputs
    u = {0, 'V'};
  end
  variables
    v = {value = {0, 'V'}, priority = priority.high};
    i = {0, 'A'};
  end
  equations
    u - v == R*i;
    C*der(v) == i;
  end
end
";

/// Functions of a variable `x` that goes from -3 to 3 and one, `z`, from 0 to 1.
pub const FUNCTIONS: [&str; 33] = [
    "abs(x)",
    "sign(x)",
    "floor(x)",
    "ceil(x)",
    "sqrt(z)",
    "exp(x)",
    "log(0.1 + z)",
    "log10(0.1 + z)",
    "sin(x)",
    "cos(x)",
    "tan(z)",
    "asin(z)",
    "acos(z)",
    "atan(x)",
    "sinh(x)",
    "cosh(x)",
    "tanh(x)",
    "round(x)",
    "fix(x)",
    "z^x",
    "x^3",
    "atan2(x, z - 0.5)",
    "min(x, z)",
    "max(x, z)",
    "mod(x, 0.7)",
    "mod(x, -0.5)",
    "x/(1 + z)",
    "if x > 1 && z < 0.9 || x < -2, x else z end",
    "if ~(x >= 0), 1 else x end",
    "if ~(x > z) && x <= 1, x else -z end",
    "-x + 2*z - 3",
    "asinh(x)",
    "atanh(0.9*z)",
];

/// One equation for each function; each also has an unknown inside, so that
/// slopes matter.
pub fn functions(skip: &[&str]) -> String {
    let functions = || FUNCTIONS.iter().filter(|f| !skip.contains(f)).enumerate();
    let mut text = "component functions\n  variables\n    s = {value = 0, priority = \
                    priority.high};\n    x = 0;\n    z = 0;\n"
        .to_owned();
    for (k, _) in functions() {
        let _ = writeln!(text, "    y{k} = 0;");
    }
    text += "  end\n  equations\n    der(s) == {1, '1/s'};\n    x + 0.1*sin(x) == 6*s - 3;\n    z + \
             0.1*z^2 == 0.05 + 1.04*s;\n";
    for (k, function) in functions() {
        let _ = writeln!(text, "    y{k} == {function};");
    }
    text + "  end\nend\n"
}

/// Tables of all kinds with one to three coordinates, read inside and outside
/// their data at coordinates that are unknowns.
/// `x` and `z` start with the given values and then leave the data.
pub fn tables(kinds: &[(&str, &str)], x: f64, z: f64) -> String {
    let mut text = "component tables\n  variables\n    s = {value = 0, priority = \
                    priority.high};\n    x = 0;\n    z = 0;\n"
        .to_owned();
    let count = 3 * kinds.len();
    for k in 0..count {
        let _ = writeln!(text, "    y{k} = 0;\n    r{k} = 0;");
    }
    text += "  end\n  parameters\n    a = [0, 1, 2.5, 3];\n    b = [-1, 0.5, 2];\n    one = [1, 3, \
             2, 2];\n    two = [1, 2, 0; 3, 1, 4; 2, 2, 5; 0, 7, 1];\n  end\n  equations\n    \
             der(s) == {1, '1/s'};\n";
    let _ = writeln!(text, "    x + 0.1*sin(x) == {x} + 5*s;\n    z + 0.05*z^3 == {z} - 5*s;");
    let mut k = 0;
    for (interpolation, extrapolation) in kinds {
        let options = format!("interpolation = {interpolation}, extrapolation = {extrapolation}");
        for points in ["a, one, x", "a, b, two, x, z", "a, b, two, 3*r/(1 + r^2), x"] {
            let points = points.replace('r', &format!("r{k}"));
            let _ = writeln!(
                text,
                "    y{k} == tablelookup({points}, {options});\n    r{k} == 0.5*x + 0.05*y{k};"
            );
            k += 1;
        }
    }
    text + "  end\nend\n"
}

/// A chain of resistors with a capacitor behind each, and a diode at the end.
pub fn ladder(sections: usize) -> String {
    let mut text = "component ladder\n  variables\n    i0 = {0, 'A'};\n".to_owned();
    for k in 1..=sections {
        let _ = writeln!(
            text,
            "    v{k} = {{value = {{0, 'V'}}, priority = priority.high}};\n    i{k} = {{0, 'A'}};"
        );
    }
    text += "  end\n  equations\n    {5, 'V'} - v1 == i0*{1, 'Ohm'};\n";
    for k in 1..=sections {
        let _ = writeln!(text, "    {{1, 'mF'}}*der(v{k}) == i{} - i{k};", k - 1);
        let _ = if k < sections {
            writeln!(text, "    v{k} - v{} == i{k}*{{1, 'Ohm'}};", k + 1)
        } else {
            writeln!(text, "    i{k} == {{1, 'mA'}}*(exp(min(v{k}/{{0.5, 'V'}}, 20)) - 1);")
        };
    }
    text + "  end\nend\n"
}
