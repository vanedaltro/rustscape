//! Linkages: positions from separate geometry, power at each moment, and dead points.

use std::f64::consts::PI;

use crate::bench::{Bench, account, text};
use crate::{circuit, near};

/// A linkage whose shaft turns with 3 rad/s and whose slide is loaded by a damper.
fn driven(part: &str) -> Bench {
    circuit(
        &format!(
            "drive = constant_angular_velocity(w0 = {{3, 'rad/s'}}); link = M.linkages.{part}; \
             load = T.damper(D = {{500, 'N*s/m'}});"
        ),
        "drive.R link.S; drive.C *; link.P load.R; link.G load.C *",
    )
}

/// Checks the way of the slide since the start and its speed against a function of the angle, and that no
/// power is lost at any moment.
fn follows(bench: &mut Bench, start: f64, position: impl Fn(f64) -> f64) {
    let step = 1e-5;
    let mut way = 0.0;
    let mut last = 0.0;
    for k in 1..=60 {
        let time = f64::from(k) * 0.05;
        let angle = start + 3.0 * time;
        // The way is the integral of the speed of the slide, which the linkage must have moved.
        way += crate::integral(last, time, |t| {
            let a = start + 3.0 * t;
            3.0 * (position(a + step) - position(a - step)) / (2.0 * step)
        });
        last = time;
        near(way, position(angle) - position(start), 1e-6 + 1e-9 / way.abs());
        bench.to(time);
        let speed = 3.0 * (position(angle + step) - position(angle - step)) / (2.0 * step);
        bench.is("link.v", speed, 1e-8);
        bench.is("link.angle", angle, 1e-9);
        let (into, out) =
            (bench.value("link.t") * 3.0, bench.value("link.f") * bench.value("link.v"));
        assert!((into + out).abs() <= 1e-9 * (into.abs() + 1e-3), "{into} W became {out} W");
        near(bench.value("load.f"), 500.0 * speed, 1e-6 + 1e-6 / speed.abs());
    }
    bench.audit(&["drive"]);
}

#[test]
fn a_slider_crank_follows_its_geometry() {
    for offset in [0.0, 0.02, -0.03] {
        let mut bench = driven(&format!(
            "slider_crank(offset = {{{offset}, 'm'}}, angle.value = {{0.4, 'rad'}})"
        ));
        // The pin lies on the circle of the crank. The slide is where the circle of the rod around it meets
        // the line at the height of the offset.
        follows(&mut bench, 0.4, |angle: f64| {
            let (px, py) = (0.05 * angle.cos(), 0.05 * angle.sin());
            px + (0.2_f64.powi(2) - (offset - py).powi(2)).sqrt()
        });
    }
}

#[test]
fn a_scotch_yoke_follows_a_cosine() {
    let mut bench = driven("scotch_yoke");
    follows(&mut bench, 0.0, |angle: f64| 0.05 * angle.cos());
}

/// A flywheel with 0.05 kg m^2 and a slide with a heavy mass, left alone.
fn coasting(part: &str, slope: impl Fn(f64) -> f64) {
    let mut bench = circuit(
        &format!(
            "wheel = inertia(inertia = {{0.05, 'kg*m^2'}}, w.value = {{10, 'rad/s'}}); link = M.linkages.{part}; \
             load = T.mass(mass = {{40, 'kg'}});"
        ),
        "wheel.I link.S; link.P load.M; link.G *",
    );
    // It starts at a dead point, where the load rests. All energy is 0.05 * 10^2/2.
    let mut half_turns = 0.0;
    let mut crossed = 0;
    for k in 1..=200 {
        bench.to(f64::from(k) * 0.01);
        let angle = bench.value("link.angle");
        if (angle / PI).floor() > half_turns {
            crossed += 1;
        }
        half_turns = (angle / PI).floor();
        let j = slope(angle);
        let speed = (5.0 / (0.05 + 40.0 * j * j)).sqrt();
        near(bench.value("wheel.w"), speed, 1e-6);
        bench.is("load.v", j * speed, 1e-6);
    }
    assert!(crossed >= 3, "it passed only {crossed} dead points");
    bench.audit(&[]);
}

#[test]
fn a_flywheel_carries_a_crank_through_its_dead_points() {
    coasting("scotch_yoke", |a| -0.05 * a.sin());
    coasting("slider_crank", |a| {
        let across = 0.05 * a.sin();
        -across * (1.0 + 0.05 * a.cos() / (0.04 - across * across).sqrt())
    });
}

#[test]
fn a_load_on_a_dead_point_turns_nothing() {
    let mut bench = circuit(
        "push = constant_force(f0 = {-1000, 'N'}); link = M.linkages.slider_crank; wheel = inertia; \
         drag = damper(D = {0.01, 'N*m*s/rad'});",
        "push.R link.P; push.C link.G *; link.S wheel.I drag.R; drag.C *",
    );
    bench.to(1.0).is("wheel.w", 0.0, 0.0).is("link.t", 0.0, 0.0);
}

#[test]
fn a_guide_brakes_a_crank_also_at_its_dead_points() {
    // All energy goes into the friction of 7 N on the way of the slide, 0.1 m for each half of a turn.
    let mut bench = circuit(
        "wheel = inertia(inertia = {0.05, 'kg*m^2'}, w.value = {10, 'rad/s'}); \
         link = M.linkages.scotch_yoke(angle.value = {-90, 'deg'}); load = T.mass(mass = {4, 'kg'}, v.priority = priority.low); \
         guide = M.guides.linear_guide(viscous = {0, 'N*s/m'});",
        "wheel.I link.S; link.P load.M guide.R; link.G guide.C *",
    );
    bench.to(5.0).is("wheel.w", 0.0, 1e-9);
    // 0.05 * 100/2 J for the wheel, and 4 * 0.5^2/2 J for the slide
    let way = 3.0 / 7.0;
    let angle: f64 = bench.value("link.angle") + PI / 2.0;
    let halves = (angle / PI).floor();
    let rest = angle - halves * PI;
    // From the middle, the slide goes to its end and comes back; the sine of the angle is its place.
    let last = if rest < PI / 2.0 { rest.sin() } else { 2.0 - rest.sin() };
    near(0.05 * (2.0 * halves + last), way, 1e-5);
    account(&bench.audit(&[]), "guide", 0.0, 3.0);
}

/// Speeds of the output and angles of a four-bar linkage from the meeting of two circles.
fn corner(links: [f64; 4], angle: f64, crossed: bool) -> (f64, f64) {
    let [a, b, c, d] = links;
    let (ax, ay) = (a * angle.cos(), a * angle.sin());
    // Circles around the pin of the crank with b and around the bearing of the rocker with c
    let (dx, dy) = (d - ax, -ay);
    let far = dx.hypot(dy);
    let along = (b * b - c * c + far * far) / (2.0 * far);
    let across = (b * b - along * along).sqrt() * if crossed { -1.0 } else { 1.0 };
    let (bx, by) = (ax + (along * dx - across * dy) / far, ay + (along * dy + across * dx) / far);
    (bx, by)
}

fn turns_like(values: &str, links: [f64; 4], crossed: bool) -> f64 {
    let mut bench = circuit(
        &format!(
            "drive = constant_angular_velocity(w0 = {{3, 'rad/s'}}); link = M.linkages.four_bar({values}); \
             load = damper(D = {{2, 'N*m*s/rad'}}); far = foundation.mechanical.sensors.rotational_motion;"
        ),
        "drive.R link.S; link.O load.R far.R; drive.C load.C far.C *",
    );
    let output = |angle: f64| {
        let (x, y) = corner(links, angle, crossed);
        y.atan2(x - links[3])
    };
    let wrapped = |a: f64| (a + PI).rem_euclid(2.0 * PI) - PI;
    let first = output(0.0);
    for k in 1..=100 {
        bench.to(f64::from(k) * 0.05);
        let angle = 0.15 * f64::from(k);
        let turned = bench.value("far.A");
        assert!(wrapped(turned - (output(angle) - first)).abs() < 1e-7, "at {angle}: {turned}");
        let step = 1e-6;
        let speed = 3.0 * wrapped(output(angle + step) - output(angle - step)) / (2.0 * step);
        bench.is("link.w_O", speed, 1e-7);
        let power = bench.value("link.t_S") * 3.0 + bench.value("link.t_O") * speed;
        assert!(power.abs() < 1e-6, "{power} W are missing");
    }
    bench.audit(&["drive"]);
    bench.value("far.A")
}

#[test]
fn a_four_bar_linkage_closes() {
    // A crank and a rocker, which stays near its angle.
    for crossed in [false, true] {
        let far = turns_like(&format!("crossed = {crossed}"), [0.04, 0.12, 0.08, 0.1], crossed);
        assert!(far.abs() < PI, "the rocker turned around: {far}");
    }
    // Two cranks that turn around both, because the frame is the shortest link.
    let long =
        "crank = {120, 'mm'}, coupler = {110, 'mm'}, rocker = {90, 'mm'}, frame = {40, 'mm'}";
    let far = turns_like(long, [0.12, 0.11, 0.09, 0.04], false);
    near(far, 15.0, 0.1);
}

#[test]
fn a_four_bar_linkage_has_the_angles_of_a_published_example() {
    // R. L. Norton, Design of Machinery, examples 4-1 and 6-7: links of 40, 120, 80 and 100 mm at 40 degrees give the
    // rocker angles 57.33 and -98.01 degrees, and with 25 rad/s the open one turns with 6.998 rad/s.
    let mut bench = Bench::new(
        crate::PACKS,
        "components
            drive = constant_angular_velocity(w0 = {25, 'rad/s'}); end_1 = free_end; end_2 = free_end;
            open = mechanics.linkages.four_bar(angle.value = {40, 'deg'});
            crossed = mechanics.linkages.four_bar(angle.value = {40, 'deg'}, crossed = true);
          end
          outputs
            a = {0, 'deg'}; b = {0, 'deg'};
          end
          equations
            a == open.turned; b == crossed.turned;
          end
          connections
            connect(drive.R, open.S, crossed.S); connect(open.O, end_1.W); connect(crossed.O, end_2.W);
            connect(drive.C, *);
          end",
    );
    let degree = PI / 180.0;
    bench.to(1e-9).is("a", 57.33 * degree, 0.01 * degree);
    bench.is("b", (360.0 - 98.01) * degree, 0.01 * degree).is("open.w_O", 6.998, 0.001);
}

#[test]
fn a_four_bar_linkage_stops_where_its_links_end() {
    // Without the condition of F. Grashof no link turns around.
    let mut bench = circuit(
        "drive = constant_angular_velocity(w0 = {1, 'rad/s'}); swing = inertia(w.priority = priority.low); \
         link = M.linkages.four_bar(crank = {70, 'mm'}, coupler = {60, 'mm'}, rocker = {60, 'mm'});",
        "drive.R link.S; drive.C *; link.O swing.I",
    );
    let errors = text(&bench.run.advance(10.0).unwrap_err());
    assert!(errors.contains("the links do not reach each other"), "{errors}");
    // Coupler and rocker in one line: 120^2 = 70^2 + 100^2 - 2 * 70 * 100 * cos(angle).
    near(bench.run.time(), f64::acos((4900.0 + 10_000.0 - 14_400.0) / 14_000.0), 1e-3);
}

#[test]
fn a_rocker_drives_its_crank_with_a_flywheel() {
    // The crank is dead in line with the coupler; its inertia carries it on.
    let mut bench = circuit(
        "wheel = inertia(inertia = {0.02, 'kg*m^2'}, w.value = {20, 'rad/s'}); link = M.linkages.four_bar; \
         arm = inertia(inertia = {0.05, 'kg*m^2'}, w.priority = priority.low);",
        "wheel.I link.S; link.O arm.I",
    );
    let energy = |b: &Bench| 0.01 * b.value("wheel.w").powi(2) + 0.025 * b.value("arm.w").powi(2);
    bench.to(1e-9);
    let first = energy(&bench);
    for k in 1..=100 {
        bench.to(f64::from(k) * 0.02);
        near(energy(&bench), first, 1e-5);
    }
    assert!(bench.value("link.angle") > 10.0 * PI, "it stayed at a dead point");
    bench.audit(&[]);
}

#[test]
fn a_toggle_goes_through_its_line() {
    // 100 N push the knee, and the slide carries 3 kg. It starts at rest 40 mm above the line.
    let mut bench = circuit(
        "push = constant_force(f0 = {100, 'N'}); knee = T.mass(mass = {2, 'kg'}); slide = T.mass(mass = {3, 'kg'}); \
         link = M.linkages.toggle(second = {200, 'mm'});",
        "push.R knee.M link.K; link.P slide.M; push.C link.G *",
    );
    let mut below = false;
    for k in 1..=12 {
        bench.to(f64::from(k) * 5e-3);
        let h = bench.value("link.height");
        below |= h < 0.0;
        let slope = h / (0.0225 - h * h).sqrt() + h / (0.04 - h * h).sqrt();
        let speed = (2.0 * 100.0 * (0.04 - h) / (2.0 + 3.0 * slope * slope)).sqrt();
        near(bench.value("knee.v"), speed, 1e-6);
        bench.is("slide.v", slope * speed, 1e-6);
        let power = bench.value("link.f_K") * speed + bench.value("link.f_P") * slope * speed;
        assert!(power.abs() < 1e-6, "{power} W are missing");
    }
    assert!(below, "the knee did not pass the line");
    bench.audit(&["push"]);
}

#[test]
fn a_toggle_multiplies_its_force() {
    // A slow knee against a stiff spring: near the line the force on the slide is much larger.
    let mut bench = circuit(
        "push = constant_velocity(v0 = {1, 'mm/s'}); link = M.linkages.toggle(height.value = {20, 'mm'}); \
         work = T.spring(spr_rate = {1e6, 'N/m'});",
        "push.R link.K; link.P work.R; push.C link.G work.C *",
    );
    bench.to(18.0);
    let reach = |h: f64| 2.0 * (0.0225 - h * h).sqrt();
    let force = 1e6 * (reach(0.002) - reach(0.02));
    near(bench.value("work.f"), force, 1e-6);
    near(bench.value("link.f_K"), force * 2.0 * 0.002 / (0.0225_f64 - 4e-6).sqrt(), 1e-6);
    bench.audit(&["push"]);
}
