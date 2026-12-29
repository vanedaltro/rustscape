//! Lines of the package, and components made from lines, over frequency and over time.

use super::*;
use rustscape::rf::{CoupledMicrostrip, Line, LineOptions, Microstrip, Network, Substrate};

/// A step of the source of a port, in volts at a time in nanoseconds.
fn step(volts: f64, at: f64) -> String {
    format!(
        "e = foundation.signal.sources.step(before = {{0, 'V'}}, after = {{{volts:?}, 'V'}}, \
         t_step = {{{at:?}, 'ns'}});"
    )
}

/// Both ends of a line `x` of the package between the ports.
const LINE: &str = "connect(a.p, x.p1);connect(b.p, x.p2);connect(x.n1, x.n2, a.n);";
/// Four ports at a pair `x`.
const FOUR: &str = "a = rf.port(port_number = 1);b = rf.port(port_number = 2);\
     c = rf.port(port_number = 3);d = rf.port(port_number = 4);";
const PAIR: &str = "connect(a.p, x.p1);connect(b.p, x.p2);connect(c.p, x.p3);connect(d.p, x.p4);\
     connect(a.n, b.n, c.n, d.n, x.n, *);";

/// A run of a project up to a time in nanoseconds.
#[track_caller]
fn over_time(own: &Project, nanoseconds: f64, rtol: f64) -> Simulation {
    let model = own.model(Some("trial"), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap_or_else(|e| panic!("{e}"));
    let options =
        Options { rtol, atol: rtol * 1e-2, energy: true, ..Options::until(nanoseconds * 1e-9) };
    let mut run = model.simulate(&options).unwrap_or_else(|error| panic!("{error}"));
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

/// A result at times in nanoseconds, between its points on straight lines.
#[track_caller]
fn read(run: &Simulation, name: &str, at: &[f64]) -> Vec<f64> {
    let results = run.results();
    let (times, values) = (results.times().unwrap(), results.column(name).unwrap());
    let one = |at: &f64| {
        let next = times.partition_point(|own| *own < at * 1e-9).clamp(1, times.len() - 1);
        let (from, to) = (times[next - 1], times[next]);
        let part = if to > from { (at * 1e-9 - from) / (to - from) } else { 1.0 };
        values[next - 1] + (values[next] - values[next - 1]) * part
    };
    at.iter().map(one).collect()
}

#[track_caller]
fn near(own: f64, wanted: f64, within: f64) {
    assert!((own - wanted).abs() <= within, "{own} is not {wanted}, but {:e} away", own - wanted);
}

/// The largest difference between two networks.
fn between(a: &Network, b: &Network) -> f64 {
    let one = |(a, b): (&Matrix, &Matrix)| {
        a.minus(b).values().iter().map(|own| own.abs()).fold(0.0, f64::max)
    };
    a.matrices().iter().zip(b.matrices()).map(one).fold(0.0, f64::max)
}

/// The length in metres of a line in vacuum with a delay in nanoseconds.
fn metres(delay: f64) -> f64 {
    delay * 0.299_792_458
}

#[test]
fn a_quarter_of_a_wave_makes_25_ohms_of_100() {
    // The first scenario of the specification: 250 ps are a quarter at 1 GHz.
    let parts = "a = rf.port(port_number = 1);x = rf.line(travel = {0.25, 'ns'});
        r = EE.resistor(R = {100, 'Ohm'});";
    let wires = "connect(a.p, x.p1);connect(x.p2, r.p);connect(a.n, x.n1, x.n2, r.n, *);";
    let found = scatter(parts, wires, &[1e9]);
    let own = found.network.impedances().unwrap()[0][(0, 0)];
    close(own, c(25.0, 0.0), 25.0 * 1e-9);
}

#[test]
fn a_step_comes_back_after_twice_the_delay() {
    // The second scenario: an open end sends the whole step back.
    let parts = format!(
        "a = rf.port(port_number = 1);{}x = rf.line(travel = {{3, 'ns'}});",
        step(2.0, 1.0)
    );
    let wires = "connect(e.y, a.e);connect(a.p, x.p1);connect(a.n, x.n1, x.n2, *);";
    let run = over_time(&project(&parts, wires), 20.0, 1e-6);
    let times = [0.9, 1.1, 6.9, 7.1, 19.0];
    for (own, wanted) in read(&run, "a.v", &times).iter().zip([0.0, 1.0, 1.0, 2.0, 2.0]) {
        near(*own, wanted, 1e-9);
    }
    for (own, wanted) in read(&run, "x.v2", &[3.9, 4.1]).iter().zip([0.0, 2.0]) {
        near(*own, wanted, 1e-9);
    }
    // The source ends the only wave. The start and the step each come by once in 3 ns.
    let work = run.inner().statistics();
    assert!(work.events <= 14 && work.steps < 200, "{work:?}");
}

/// The voltages at both ends of a line from its lattice diagram: a step of `e` volts
/// behind `rs`, with `rl` at the end, `t` after the step in travel times.
fn lattice(e: f64, (rs, z, rl): (f64, f64, f64), k: f64, t: f64) -> (f64, f64) {
    let (near, far) = ((rs - z) / (rs + z), (rl - z) / (rl + z));
    let mut wave = e * z / (rs + z);
    let mut sum = [0.0, 0.0];
    if t >= 0.0 {
        sum[0] = wave;
    }
    let mut arrives = 1.0;
    while arrives <= t {
        let end = usize::from(arrives % 2.0 == 1.0);
        let back = if end == 1 { far } else { near };
        sum[end] += k * wave * (1.0 + back);
        wave *= k * back;
        arrives += 1.0;
    }
    (sum[0], sum[1])
}

#[test]
fn echoes_follow_the_lattice_diagram() {
    // 10 ohms at the source and 400 at the end, with and without a loss of 1 dB.
    for loss in [0.0_f64, 1.0] {
        let parts = format!(
            "a = rf.port(port_number = 1, R = {{10, 'Ohm'}});{}
             x = rf.line(travel = {{2, 'ns'}}, loss = {loss:?});r = EE.resistor(R = {{400, 'Ohm'}});",
            step(1.0, 1.0)
        );
        let wires = "connect(e.y, a.e);connect(a.p, x.p1);connect(x.p2, r.p);
            connect(a.n, x.n1, x.n2, r.n, *);";
        let run = over_time(&project(&parts, wires), 200.0, 1e-6);
        let k = 10.0_f64.powf(-loss / 20.0);
        // Between the waves.
        let places: Vec<f64> = (0..99).map(|own| f64::from(own) - 0.5).collect();
        let times: Vec<f64> = places.iter().map(|own| 1.0 + 2.0 * own).collect();
        let (first, last) = (read(&run, "x.v1", &times), read(&run, "x.v2", &times));
        for (k_, t) in places.iter().enumerate() {
            let wanted = lattice(1.0, (10.0, 50.0, 400.0), k, *t);
            near(first[k_], wanted.0, 1e-5);
            near(last[k_], wanted.1, 1e-5);
        }
        // One event for each arrival of the step and of the start, and a few steps between.
        let work = run.inner().statistics();
        assert!(work.events <= 202 && work.steps < 1500, "{work:?}");
        // At the end all energy has gone somewhere: what the line lost and what the
        // resistor took came from the source.
        let report = run.energy().unwrap();
        let line = report.account("x").unwrap();
        let load = report.account("r").unwrap().absorbed;
        let source = report.account("a").unwrap().absorbed;
        near(source + line.absorbed + load, 0.0, 1e-6 * load);
        assert!(line.lowest >= -1e-6 * load, "{report}");
        if loss == 0.0 {
            // What stays in it is the energy of the field: v^2 t / Z in both fields.
            let v: f64 = 400.0 / 410.0;
            let stored = f64::midpoint(v * v / 50.0, (v / 400.0).powi(2) * 50.0) * 2e-9;
            near(line.absorbed, stored, 1e-3 * stored);
        }
    }
}

#[test]
fn loss_and_delay_over_frequency_and_over_time() {
    let parts = format!("{PORTS}{}x = rf.line(travel = {{4, 'ns'}}, loss = 6);", step(2.0, 1.0));
    let own = project(&parts, &format!("{GROUND}{LINE}connect(e.y, a.e);"));
    let k = 10.0_f64.powf(-0.3);
    let mut options = RadioOptions { noise: true, ..RadioOptions::default() };
    options.group_delay = true;
    let found = solve(&own, &[1e6, 1.234e9], &options);
    for (own, f) in found.network.s(2, 1).iter().zip([1e6, 1.234e9]) {
        close(*own, c(0.0, -TAU * f * 4e-9).exp() * k, 1e-9);
    }
    near(found.group_delay(2, 1)[1], 4e-9, 1e-15);
    // A line at 290 K has a noise figure as large as its loss.
    near(found.noise().unwrap()[1].figure(), 6.0, 1e-6);
    let run = over_time(&own, 20.0, 1e-6);
    let far = read(&run, "b.v", &[4.9, 5.1, 19.0]);
    near(far[0], 0.0, 1e-9);
    near(far[1], k, 1e-6);
    near(far[2], k, 1e-6);
}

#[test]
fn crosstalk_at_both_ends() {
    // With Ze = 75 and Zo = 100/3, matched at 50 ohms: the coupling is 5/13. Speeds that
    // are the same leave nothing at the far end; others make a short pulse there.
    let (even, odd) = (75.0, 100.0 / 3.0);
    let near_end: f64 = (even - odd) / (even + odd);
    for (te, to) in [(4.0, 4.0), (4.0, 3.0)] {
        let parts = format!(
            "{FOUR}{}x = rf.coupled_lines(Z_even = {{75, 'Ohm'}}, Z_odd = {{100/3, 'Ohm'}}, \
             travel_even = {{{te:?}, 'ns'}}, travel_odd = {{{to:?}, 'ns'}});",
            step(2.0, 1.0)
        );
        let run = over_time(&project(&parts, &format!("{PAIR}connect(e.y, a.e);")), 60.0, 1e-6);
        // The modes one by one: each is a line between 50 ohms with half of the step.
        let mode =
            |z: f64, travel: f64, at: f64| lattice(1.0, (50.0, z, 50.0), 1.0, (at - 1.0) / travel);
        let times: Vec<f64> = (0..58).map(|own| f64::from(own) + 0.5).collect();
        let found = ["a.v", "b.v", "c.v", "d.v"].map(|name| read(&run, name, &times));
        for (k, at) in times.iter().enumerate() {
            let (e, o) = (mode(even, te, *at), mode(odd, to, *at));
            let wanted = [e.0 + o.0, e.1 + o.1, e.0 - o.0, e.1 - o.1];
            for (own, wanted) in found.iter().zip(wanted) {
                near(own[k], wanted, 1e-6);
            }
        }
        // The first wave at the near end of the other conductor lasts two delays.
        let first = read(&run, "c.v", &[1.1, 6.9]);
        near(first[0], near_end / (1.0 + (1.0 - near_end * near_end).sqrt()), 1e-6);
        near(first[1], first[0], if te == to { 1e-6 } else { 1.0 });
        let far = read(&run, "d.v", &[4.5]);
        if te == to {
            near(far[0], 0.0, 1e-9);
        } else {
            assert!(far[0] < -0.3, "{far:?}");
        }
        // The two delays meet at many times, but their waves soon are small.
        let work = run.inner().statistics();
        assert!(work.events < 200 && work.steps < 1500, "{work:?}");
    }
}

#[test]
fn coupled_lines_over_frequency() {
    let parts = format!(
        "{FOUR}x = rf.coupled_lines(Z_even = {{60, 'Ohm'}}, Z_odd = {{37, 'Ohm'}}, \
         travel_even = {{0.45, 'ns'}}, travel_odd = {{0.4, 'ns'}});"
    );
    let f = [0.0, 1e8, 1e9, 3.3e9];
    let found = scatter(&parts, PAIR, &f);
    // The same line by its matrices, for a length of 100 mm.
    let e = |travel: f64| (metres(travel) / 0.1).powi(2);
    let line = Line::pair((60.0, e(0.45)), (37.0, e(0.40))).unwrap();
    let wanted = line.network(0.1, &f, &[c(50.0, 0.0); 4]).unwrap();
    assert!(between(&found.network, &wanted) < 1e-9, "{}", between(&found.network, &wanted));
}

/// The voltage of the port in the next test on a grid of 0.4 ps, on which all jumps are.
fn two_delays_on_a_grid(count: usize) -> Vec<f64> {
    let (even, odd, slow, fast) = (75.0, 30.0, 2500, 2179);
    // Two conductors with resistances to sources: v = e - r i, and what arrives in both
    // modes: v1 + v3 - Ze (i1 + i3) = p, v1 - v3 - Zo (i1 - i3) = q. The rest are the waves
    // that leave.
    let end = |e: f64, (r1, r3): (f64, f64), (p, q): (f64, f64)| {
        let (a, b, c, d) = (r1 + even, r3 + even, r1 + odd, -(r3 + odd));
        let (x, y) = (e - p, e - q);
        let below = a * d - b * c;
        let (i1, i3) = ((x * d - b * y) / below, (a * y - x * c) / below);
        let (v1, v3) = (e - r1 * i1, -r3 * i3);
        (v1, v1 + v3 + even * (i1 + i3), v1 - v3 + odd * (i1 - i3))
    };
    let mut sent = [vec![0.0; count], vec![0.0; count], vec![0.0; count], vec![0.0; count]];
    let mut list = Vec::new();
    for k in 0..count {
        let of = |own: &Vec<f64>, by: usize| if k < by { 0.0 } else { own[k - by] };
        let near = end(1.0, (5.0, 1e3), (of(&sent[2], slow), of(&sent[3], fast)));
        let far = end(0.0, (2e3, 3e3), (of(&sent[0], slow), of(&sent[1], fast)));
        list.push(near.0);
        for (own, value) in sent.iter_mut().zip([near.1, near.2, far.1, far.2]) {
            own[k] = value;
        }
    }
    list
}

#[test]
fn echoes_of_two_delays_make_no_endless_events() {
    // Ends that reflect nearly all, and two delays without a common measure. Each jump
    // makes others in both modes, at all sums of the delays.
    let parts = "a = rf.port(port_number = 1, R = {5, 'Ohm'});
        x = rf.coupled_lines(Z_even = {75, 'Ohm'}, Z_odd = {30, 'Ohm'},
            travel_even = {1, 'ns'}, travel_odd = {0.8716, 'ns'});
        r = EE.resistor(R = {2, 'kOhm'});s = EE.resistor(R = {1, 'kOhm'});
        q = EE.resistor(R = {3, 'kOhm'});"
        .to_owned()
        + &step(1.0, 1.0);
    let wires = "connect(e.y, a.e);connect(a.p, x.p1);connect(r.p, x.p2);connect(s.p, x.p3);
        connect(q.p, x.p4);connect(a.n, r.n, s.n, q.n, x.n, *);";
    let own = project(&parts, wires);
    let (short, long) = (over_time(&own, 50.0, 1e-4), over_time(&own, 400.0, 1e-4));
    let work = [&short, &long].map(|run| run.inner().statistics());
    // Eight times the time needs less than eight times the work.
    assert!(work[1].events < 16_000 && work[1].steps < 8 * work[0].steps, "{work:?}");

    let exact = two_delays_on_a_grid(990_000);
    let times: Vec<f64> = (0..3900).map(|k| 1.5 + 0.1 * f64::from(k) + 1.7e-4).collect();
    let mut worst = 0.0_f64;
    for (at, own) in times.iter().zip(read(&long, "a.v", &times)) {
        // Jumps may be some cells away by rounding.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cell = ((at - 1.0) / 4e-4) as usize;
        let around = &exact[cell - 2..cell + 3];
        let (low, high) =
            around.iter().fold((f64::MAX, f64::MIN), |(a, b), own| (a.min(*own), b.max(*own)));
        worst = worst.max(low - own).max(own - high);
    }
    assert!(worst < 2e-3, "{worst:e}");
}

/// A pulse with the shape of a bell, whose spectrum is known.
const PULSE: &str = "component bell
    parameters
        height = {2, 'V'};
        middle = {1, 'ns'};
        width = {0.1, 'ns'};
    end
    outputs
        y = {0, 'V'};
    end
    equations
        y == height * exp(-((time - middle) / width)^2);
    end
end";

/// What a port sees at times in nanoseconds if that pulse, of 2 V with a middle at `t`
/// and a width of `w`, enters port 1 of an exact line: the integral of all waves.
fn answer(line: &Line, length: f64, to: usize, (t, w): (f64, f64), times: &[f64]) -> Vec<f64> {
    let (t, w) = (t * 1e-9, w * 1e-9);
    // So far that the pulse has nothing left there, in steps for a time of 100 ns.
    let count = 4000;
    let last = 2.4 / w;
    let frequencies: Vec<f64> =
        (0..=count).map(|k| last * f64::from(k) / f64::from(count)).collect();
    let references = vec![c(50.0, 0.0); 2 * line.conductors()];
    let s = line.network(length, &frequencies, &references).unwrap().s(to, 1);
    let gap = last / f64::from(count);
    let one = |at: &f64| {
        let mut sum = 0.0;
        for (k, (s, f)) in s.iter().zip(&frequencies).enumerate() {
            let size =
                w * std::f64::consts::PI.sqrt() * (-(std::f64::consts::PI * f * w).powi(2)).exp();
            let wave = *s * c(0.0, TAU * f * (at * 1e-9 - t)).exp() * size;
            sum += wave.re * if k == 0 { 1.0 } else { 2.0 } * gap;
        }
        sum
    };
    times.iter().map(one).collect()
}

/// A component made from a line against the line itself, over frequency and over time.
#[track_caller]
fn same_line(line: &Line, length: f64, highest: f64, delay: f64) {
    let model = line.over_time(length, &LineOptions::up_to(highest)).unwrap();
    let text = model.text("made", "a trial").unwrap();
    let count = 2 * line.conductors();
    let (ports, wires) = if count == 2 {
        (PORTS.to_owned(), format!("{GROUND}{FILE_WIRES}"))
    } else {
        (FOUR.to_owned(), PAIR.to_owned())
    };
    let mut own =
        project(&format!("{ports}e = bell;x = made;"), &format!("{wires}connect(e.y, a.e);"));
    own.add_text("made.scape", text);
    own.add_text("bell.scape", PULSE.to_owned());
    let f: Vec<f64> = (0..=200).map(|k| highest * f64::from(k) / 200.0).collect();
    let found = solve(&own, &f, &RadioOptions::default()).network;
    let references = vec![c(50.0, 0.0); count];
    let exact = line.network(length, &f, &references).unwrap();
    assert!(between(&found, &exact) < 3e-3, "{}", between(&found, &exact));
    // The component is what the model promises.
    let promised = model.network(&f, &references).unwrap();
    assert!(between(&found, &promised) < 1e-8, "{}", between(&found, &promised));

    let run = over_time(&own, 1.0 + 4.0 * delay, 1e-6);
    let times: Vec<f64> = (0..200).map(|k| f64::from(k) / 200.0 * (1.0 + 4.0 * delay)).collect();
    for (k, name) in ["a.v", "b.v", "c.v", "d.v"].iter().take(count).enumerate() {
        let wanted = answer(line, length, k + 1, (1.0, 0.1), &times);
        // Port 1 also has the wave that goes in, of 1 V.
        let sent = |at: f64| if k == 0 { (-((at - 1.0) / 0.1).powi(2)).exp() } else { 0.0 };
        let worst = read(&run, name, &times)
            .iter()
            .zip(&wanted)
            .zip(&times)
            .map(|((own, wanted), at)| (own - wanted - sent(*at)).abs())
            .fold(0.0, f64::max);
        assert!(worst < 4e-3, "{name} is {worst} away");
    }
    let report = run.energy().unwrap();
    let own = report.account("x").unwrap();
    assert!(own.lowest >= -1e-9 * own.absorbed.abs(), "{report}");
}

/// Both ports at a component with the nodes `p1`, `p2` and `n`.
const FILE_WIRES: &str = "connect(a.p, x.p1);\nconnect(x.p2, b.p);\nconnect(x.n, a.n);";

#[test]
fn a_line_with_every_loss_is_the_same_over_time() {
    // 2 ns with 60 ohms, 1 ohm in the metal at rest, a skin effect and a usual board.
    let length = metres(2.0) / 2.0;
    let line = Line::single(60.0, 4.0).unwrap();
    same_line(&line, length, 2e10, 2.0);
    let line = line.with_resistance(&[1.0 / length]).unwrap();
    same_line(&line, length, 2e10, 2.0);
    let line = line.with_skin(&[1e-4 / length]).unwrap();
    same_line(&line, length, 2e10, 2.0);
    let line = line.with_loss_tangent(0.02, 1e9).unwrap();
    same_line(&line, length, 2e10, 2.0);
}

#[test]
fn coupled_strips_are_the_same_over_time() {
    let board = Substrate {
        thickness: 35e-6,
        conductivity: 5.8e7,
        loss_tangent: 0.02,
        ..Substrate::new(4.4, 1.6e-3)
    };
    let strips = CoupledMicrostrip::new(board, 3e-3, 0.5e-3).unwrap();
    let line = strips.line(3e9).unwrap();
    same_line(&line, 0.2, 2e10, 1.3);
}

#[test]
fn a_microstrip_of_the_package_is_that_of_rust() {
    let f = [1e8, 3e9, 7e9];
    for (width, thickness, tangent, resistivity) in
        [(0.6, 17.0, 0.0, 0.0), (0.6, 0.0, 1e-3, 0.0), (1.5, 35.0, 2e-3, 1.72e-8)]
    {
        let parts = format!(
            "{PORTS}x = rf.microstrip(width = {{{width:?}, 'mm'}}, height = {{0.635, 'mm'}}, \
             permittivity = 9.8, length = {{20, 'mm'}}, frequency = {{3, 'GHz'}}, \
             thickness = {{{thickness:?}, 'um'}}, loss_tangent = {tangent:?}, \
             resistivity = {{{resistivity:?}, 'Ohm*m'}});"
        );
        let found = scatter(&parts, &format!("{GROUND}{LINE}"), &f);
        let board = Substrate {
            thickness: thickness * 1e-6,
            loss_tangent: tangent,
            conductivity: 1.0 / resistivity,
            ..Substrate::new(9.8, 0.635e-3)
        };
        let own = Microstrip::new(board, width * 1e-3).unwrap();
        let wave = own.at(3e9);
        // The same line, whose loss does not change with the frequency.
        let angle = |f: f64| {
            c(
                -(wave.conductor + wave.dielectric),
                -TAU * f / 299_792_458.0 * wave.permittivity.sqrt(),
            ) * 0.02
        };
        for (k, f) in f.iter().enumerate() {
            let through = angle(*f).exp();
            let found = found.network.renormalised(&[c(wave.impedance, 0.0); 2]).unwrap();
            close(found.s(2, 1)[k], through, 1e-6);
            close(found.s(1, 1)[k], c(0.0, 0.0), 1e-6);
        }
        // Where losses are small, the complete line is nearly the same at 3 GHz.
        let exact = own.network(0.02, &[3e9], [c(50.0, 0.0); 2]).unwrap();
        let away = exact.matrices()[0].minus(&found.network.matrices()[1]).largest_gain();
        assert!(away < 1.5e-2, "{away}");
    }
}

#[test]
fn lines_of_the_package_say_what_is_wrong() {
    let fails = |part: &str, wanted: &str| {
        let own = project(&format!("{PORTS}x = {part};"), &format!("{GROUND}{LINE}"));
        let model = own.model(Some("trial"), &[]);
        let model = model.and_then(|own| own.compile(&CompileOptions::default()));
        let text = model.unwrap_err().to_string();
        assert!(text.contains(wanted), "{text}");
    };
    fails("rf.line(loss = -1)", "loss must be 0 or more");
    fails("rf.line(Z = {0, 'Ohm'})", "Z must be greater than 0 Ohm");
    fails("rf.line(travel = {0, 's'})", "greater than 0 s");
    fails("rf.microstrip(permittivity = 0.5)", "permittivity must be 1 or more");
    // Beyond the formulas, a warning.
    let own = project(
        &format!("{PORTS}x = rf.microstrip(width = {{0.02, 'mm'}});"),
        &format!("{GROUND}{LINE}"),
    );
    let run = over_time(&own, 1.0, 1e-4);
    let text = format!("{:?}", run.warnings());
    assert!(text.contains("widths from 0.1 to 10 heights"), "{text}");
}

/// Three resonators between four pairs of coupled strips, by S. B. Cohn (1958): 0.1 dB of
/// ripple in 4 % around 5 GHz, on a board of 0.508 mm. Each pair has its length.
fn filter() -> Vec<(CoupledMicrostrip, f64)> {
    let board = Substrate {
        thickness: 17e-6,
        conductivity: 5.8e7,
        loss_tangent: 0.0021,
        ..Substrate::new(3.55, 0.508e-3)
    };
    // The low-pass filter behind it.
    let g: [f64; 5] = [1.0, 1.0316, 1.1474, 1.0316, 1.0];
    let part = 0.02 * std::f64::consts::PI;
    let one = |k: usize| {
        let size = if k == 0 || k == 3 { part.sqrt() } else { part };
        let j = size / (g[k] * g[k + 1]).sqrt();
        let wanted = (50.0 * (1.0 + j + j * j), 50.0 * (1.0 - j + j * j));
        let strips = CoupledMicrostrip::with_impedances(board.clone(), wanted, 5e9).unwrap();
        assert!(strips.warnings(4e9, 6e9).is_empty(), "{:?}", strips.warnings(4e9, 6e9));
        // A quarter of a wave at the mean speed of both modes, less the open end.
        let (even, odd) = strips.at(5e9);
        let slow = f64::midpoint(even.permittivity.sqrt(), odd.permittivity.sqrt());
        let open = Microstrip::new(board.clone(), strips.width).unwrap().open_end();
        (strips, 299_792_458.0 / 5e9 / 4.0 / slow - open)
    };
    (0..4).map(one).collect()
}

/// The way from the near end of the first strip to the far end of the second one. No
/// current leaves the other ends, so their rows and columns drop out.
fn between_open_ends(all: &Network) -> Network {
    let one = |z: &Matrix| {
        let list = vec![z[(0, 0)], z[(0, 3)], z[(3, 0)], z[(3, 3)]];
        Matrix::from_rows(2, 2, list).unwrap()
    };
    let list = all.impedances().unwrap().iter().map(one).collect();
    Network::from_impedances(all.frequencies().to_vec(), vec![c(50.0, 0.0); 2], list).unwrap()
}

#[test]
fn a_filter_of_coupled_strips() {
    let f: Vec<f64> = (0..=300).map(|k| 3.5e9 + 1e7 * f64::from(k)).collect();
    let strips = filter();
    // The open end of a strip is longer than it seems, on both sides of a pair.
    let sections: Vec<Network> = strips
        .iter()
        .map(|(own, length)| {
            let open = Microstrip::new(own.substrate.clone(), own.width).unwrap().open_end();
            own.network(length + open, &f, [c(50.0, 0.0); 4]).unwrap()
        })
        .collect();
    let two = sections.iter().map(between_open_ends);
    let whole = two.reduce(|own, next| own.then(&next).unwrap()).unwrap();
    let (back, through) = (whole.decibels(1, 1), whole.decibels(2, 1));
    let at = |own: f64| f.iter().position(|f| *f >= own - 1.0).unwrap();
    // It passes 5 GHz with small losses, and holds back what is 20 % away.
    assert!(through[at(5e9)] > -2.5 && back[at(5e9)] < -10.0);
    assert!(through[at(4e9)] < -30.0 && through[at(6e9)] < -20.0);

    // The analysis finds the same for a circuit of the four sections.
    let mut parts = PORTS.to_owned();
    let mut wires = GROUND.to_owned();
    let mut options = RadioOptions::default();
    for (k, own) in sections.iter().enumerate() {
        parts += &format!("x{k} = rf.four_port;");
        let before = if k == 0 { "a.p".to_owned() } else { format!("x{}.p4", k - 1) };
        wires += &format!("connect({before}, x{k}.p1);connect(a.n, x{k}.n);");
        options.files.push(rustscape::session::RadioFile::new(
            &format!("x{k}"),
            rustscape::rf::Touchstone::new(own.clone()),
        ));
    }
    wires += "connect(x3.p4, b.p);";
    let found = solve(&project(&parts, &wires), &f, &options).network;
    assert!(between(&found, &whole) < 1e-6, "{}", between(&found, &whole));

    // Its file has the same numbers.
    let text = rustscape::rf::Touchstone::new(whole.clone())
        .text(&rustscape::rf::WriteOptions::default())
        .unwrap();
    let again = rustscape::rf::Touchstone::parse("filter.s2p", &text, None).unwrap();
    assert!(between(&again.network, &whole) < 1e-12);
}
