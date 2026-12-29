//! `rustscape site`: the energy of a year from the command line.

mod common;

use common::{Directory, repository};
use rustscape::waves::{Matrix, ReadOptions, open};
use serde_json::Value;

/// A body with a damper whose losses are known. It is too weak for high waves.
const BUOY: &str = "component buoy
    parameters
        frequencies = {1, 'rad/s'};
        heights = {0, 'm'};
        phases = {0, 'rad'};
        soft_start = {1, 's'};
        damping = {20, 'kN*s/m'};
        strength = {5, 'm'};
    end
    outputs
        absorbed = {0, 'kW'};
    end
    variables
        z = {value = {0, 'm'}, priority = priority.high};
        v = {value = {0, 'm/s'}, priority = priority.high};
    end
    equations
        assert(max(heights) < strength, 'the wave is too high');
        let
            grown = if time < soft_start, time/soft_start else 1 end;
            push = {50, 'kN/m'}*grown*sum(heights .* cos(frequencies*time + phases));
        in
            der(z) == v;
            {40, 't'}*der(v) == push - {60, 'kN/m'}*z - (damping + {4, 'kN*s/m'})*v;
        end
        absorbed == damping*v^2;
    end
end
";

const SITE: &str = "Hs [m],Tp [s],hours [h]\n1,5,3000\n1.5,7,3760\n2.5,9,2000\n";

const SHORT: [&str; 6] = ["--count", "20", "--seeds", "2", "--length", "60 s"];

fn here() -> Directory {
    Directory::with(&[("buoy.scape", BUOY), ("site.csv", SITE)])
}

#[test]
fn a_site_gives_a_year_as_text_and_for_programs() {
    let here = here();
    let base = ["site", "buoy.scape", "--table", "site.csv"];
    let done = here.run(&[&base[..], &SHORT].concat()).with(0);
    for part in [
        "absorbed: `absorbed`, the power taken from the waves by the take-off",
        "no power delivered",
        "scatter",
        "energy absorbed in 8760 h: ",
        "Each mean is over 60 s, after 90 s that are left out, in which the waves grow for 45 s",
        "Each state has 2 seas",
    ] {
        assert!(done.output.contains(part), "{part}: {done:?}");
    }
    let json = [&base[..], &SHORT, &["--format", "json", "--threads", "1"]].concat();
    let one = here.run(&json).with(0).output;
    let found: Value = serde_json::from_str(&one).unwrap();
    let states = found["states"].as_array().unwrap();
    let sum: f64 = states
        .iter()
        .map(|own| own["absorbed"]["mean"].as_f64().unwrap() * own["hours"].as_f64().unwrap())
        .sum();
    let energy = found["absorbed"]["energy"].as_f64().unwrap();
    assert!((1e3 * energy / sum - 1.0).abs() < 1e-12, "{energy} {sum}");
    assert!(found["delivered"].is_null() && states.len() == 3);
    let json = [&base[..], &SHORT, &["--format", "json", "--threads", "3"]].concat();
    assert_eq!(here.run(&json).with(0).output, one);
    // Into a file, whose name chooses the format.
    let file = [&base[..], &["--sea", "regular", "-o", "year.csv"]].concat();
    assert_eq!(here.run(&file).with(0).output, "");
    assert_eq!(here.read("year.csv").lines().count(), 4);
}

#[test]
fn a_state_that_fails_ends_with_an_error() {
    let here = here();
    let base = ["site", "buoy.scape", "--table", "site.csv", "--sea", "regular"];
    let done = here.run(&[&base[..], &["--set", "strength=1 m"]].concat()).with(1);
    assert!(done.errors.contains("state 3 failed and is not counted:"), "{done:?}");
    assert!(done.errors.contains("the wave is too high"), "{done:?}");
    assert!(done.errors.contains("lacks 2000.0 h"), "{done:?}");
    assert!(done.output.contains("failed") && done.output.contains("in 6760 h"), "{done:?}");
}

#[test]
fn the_best_settings_for_a_site_are_found() {
    let here = here();
    let base = ["site", "buoy.scape", "--table", "site.csv", "--sea", "regular"];
    let vary = ["--vary", "damping = 1 .. 200 kN*s/m", "--starts", "2"];
    let done = here.run(&[&base[..], &vary, &["--format", "json"]].concat()).with(0);
    let found: Value = serde_json::from_str(&done.output).unwrap();
    let own = found["design"]["designs"][0]["parameters"][0]["value"].as_f64().unwrap();
    // The sum over the states for all dampings in steps of 10 N*s/m.
    let year = |damping: f64| -> f64 {
        let one = |(height, period, hours): (f64, f64, f64)| {
            let w = std::f64::consts::TAU / period;
            let (a, b) = (60.0 - 40.0 * w * w, w * (damping + 4.0));
            hours * damping * (0.5 * height * 50.0 * w).powi(2) / (a * a + b * b)
        };
        [(1.0, 5.0, 3000.0), (1.5, 7.0, 3760.0), (2.5, 9.0, 2000.0)].map(one).iter().sum()
    };
    let all = (100..20_000).map(|k| 0.01 * f64::from(k));
    let best = all.max_by(|a, b| year(*a).total_cmp(&year(*b))).unwrap();
    assert!((own / best - 1.0).abs() < 5e-3, "{own} {best}");
    let (before, after) = (&found["before"]["absorbed"], &found["best"]["absorbed"]);
    assert!(after["energy"].as_f64() > before["energy"].as_f64());
    let done = here.run(&[&base[..], &vary].concat()).with(0);
    assert!(done.output.contains("with the values of the model: "), "{done:?}");
    // A limit that no damping can keep.
    let limit = ["--limit", "max(z) <= 1 cm"];
    let done = here.run(&[&base[..], &vary, &limit].concat()).with(1);
    assert!(done.errors.contains("no design was found that keeps all limits"), "{done:?}");
}

#[test]
fn wrong_arguments_are_refused() {
    let here = here();
    let base = ["site", "buoy.scape", "--table", "site.csv"];
    for (more, word) in [
        (&["--seeds", "3", "--sea", "regular"][..], "without `--seeds`"),
        (&["--sea", "round"], "not `round`"),
        (&["--goal", "absorbed"], "needs `--vary`"),
        (&["--body", "2"], "needs `--coefficients`"),
        (&["--vary", "damping"], "does not say what can be chosen"),
        (&["--sharpness", "2", "--sea", "pierson-moskowitz"], "no meaning with"),
    ] {
        let done = here.run(&[&base[..], more].concat()).with(2);
        assert!(done.errors.contains(word), "{word}: {done:?}");
    }
    let done = here.run(&["site", "buoy.scape"]).with(2);
    assert!(done.errors.contains("needs `--table`"), "{done:?}");
    here.write("site.csv", "Hs,share\n1,3\n2,4\n");
    let done = here.run(&base).with(1);
    assert!(done.errors.contains("error[invalid-site]"), "{done:?}");
}

/// A part says the power of those inside it. Of two parts beside each other, neither is
/// meant.
#[test]
fn the_outermost_power_is_taken() {
    let outer = |name: &str, parts: &str, more: &str| {
        format!("component {name}\n    components\n{parts}    end\n{more}end\n")
    };
    let more = "    outputs
        absorbed = {0, 'W'};
    end
    equations
        absorbed == own.absorbed;
    end
";
    let here = here();
    here.write("whole.scape", outer("whole", "        own = buoy;\n", more));
    here.write("device.scape", outer("device", "        part = whole;\n", ""));
    here.write("pair.scape", outer("pair", "        a = buoy;\n        b = buoy;\n", ""));
    let run =
        |name: &str| here.run(&["site", ".", name, "--table", "site.csv", "--sea", "regular"]);
    let done = run("device").with(0);
    assert!(done.output.contains("absorbed: `part.absorbed`"), "{done:?}");
    let done = run("pair").with(1);
    assert!(done.errors.contains("several variables are called `absorbed`"), "{done:?}");
}

/// A body from the file of another program, with a damper, against the equation of
/// motion for each frequency.
#[test]
fn a_body_from_a_file_gives_the_power_of_its_table() {
    let here = Directory::new();
    let sphere = repository().join("docs/examples/water/sphere").display().to_string();
    let write = ["waves", "write", &sphere, "--repair", "--error", "0.01", "-o", "float.scape"];
    let sea = ["--sea", "regular", "--height", "1", "--period", "8 s", "--soft-start", "20 s"];
    here.run(&[&write[..], &sea].concat()).with(0);
    here.write(
        "take_off.scape",
        "component take_off
    nodes
        R = foundation.mechanical.translational.translational;
    end
    parameters
        damping = {150, 'kN*s/m'};
    end
    outputs
        absorbed = {0, 'W'};
    end
    variables
        f = {0, 'N'};
    end
    branches
        f : R.f -> *;
    end
    equations
        f == damping*R.v;
        absorbed == f*R.v;
    end
end
",
    );
    here.write(
        "device.scape",
        "component device
    components
        body = float;
        damper = take_off;
    end
    connections
        connect(body.R, damper.R);
    end
end
",
    );
    here.write("site.csv", "height,period,hours\n0.5,6,4000\n1,8,3000\n1,11,1760\n");
    let run = ["site", ".", "device", "--table", "site.csv", "--sea", "regular"];
    let more = ["--coefficients", &format!("body={sphere}"), "--format", "json"];
    let done = here.run(&[&run[..], &more].concat()).with(0);
    let found: Value = serde_json::from_str(&done.output).unwrap();

    let own = open(sphere.as_ref(), &ReadOptions::default()).unwrap();
    let own = own.repair(&own.check()).unwrap().coefficients;
    for state in found["states"].as_array().unwrap() {
        let number = |name: &str| state[name].as_f64().unwrap();
        let w = std::f64::consts::TAU / number("period");
        let k = own.frequencies.partition_point(|own| *own < w);
        let part = (w - own.frequencies[k - 1]) / (own.frequencies[k] - own.frequencies[k - 1]);
        let mix = |list: &[Matrix]| list[k - 1][(2, 2)] * (1.0 - part) + list[k][(2, 2)] * part;
        let mass = own.density * own.bodies[0].volume.unwrap() + mix(&own.added_mass);
        let stiffness = own.bodies[0].stiffness.as_ref().unwrap()[(2, 2)];
        let under = (stiffness - w * w * mass).hypot(w * (mix(&own.damping) + 150e3));
        let force = own.wave_force(2, w, 0.0).unwrap().size();
        let speed = 0.5 * number("height") * w * force / under;
        let known = 0.5 * 150e3 * speed * speed;
        let mean = state["absorbed"]["mean"].as_f64().unwrap();
        println!("{mean} {known}");
        // As good as the memory that was fitted.
        assert!((mean / known - 1.0).abs() < 0.02, "{mean} {known}");
    }
    // Without the file, its forces are not known.
    let done = here.run(&run).with(1);
    assert!(done.errors.contains("need the coefficients of the body"), "{done:?}");
}
