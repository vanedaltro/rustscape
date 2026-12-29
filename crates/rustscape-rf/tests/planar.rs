//! Lines on boards against published numbers, and against a solution of the field.
#![allow(clippy::unwrap_used, clippy::cast_precision_loss, clippy::similar_names)]

use rustscape_rf::{
    Complex, Coplanar, CoupledMicrostrip, CoupledStripline, Microstrip, Stripline, Substrate,
};

const VACUUM: f64 = 376.730_313_668;

#[track_caller]
fn near(own: f64, wanted: f64, part: f64) {
    assert!((own / wanted - 1.0).abs() <= part, "{own} is not {wanted} within {part}");
}

/// A board of one millimetre, so that GHz are GHz mm.
fn board(permittivity: f64) -> Substrate {
    Substrate::new(permittivity, 1e-3)
}

fn strip(permittivity: f64, u: f64) -> Microstrip {
    Microstrip::new(board(permittivity), u * 1e-3).unwrap()
}

#[test]
fn microstrips_of_a_table() {
    // Table 3.5.1 of M. Steer, Microwave and RF Design II: Transmission Lines (2019),
    // with permittivity, width in heights, effective permittivity and impedance. Its row
    // for 2 and 0.01 is left out: the 1.525 there does not fit its own impedances of 401.1
    // and 322.5 ohms, which give 1.547, and the field gives 1.545.
    for (e, u, effective, impedance) in [
        (1.0, 0.01, 1.0, 401.1),
        (1.0, 0.1, 1.0, 262.9),
        (1.0, 1.0, 1.0, 126.5),
        (1.0, 10.0, 1.0, 29.04),
        (1.0, 100.0, 1.0, 3.61),
        (2.0, 0.1, 1.565, 210.0),
        (2.0, 1.0, 1.645, 98.64),
        (2.0, 10.0, 1.848, 21.36),
    ] {
        let own = strip(e, u).at(0.0);
        near(own.impedance, impedance, 2e-3);
        near(own.permittivity, effective, 2.5e-3);
    }
    // An example there: 600 um on 635 um with 4.1.
    let own = Microstrip::new(Substrate::new(4.1, 635e-6), 600e-6).unwrap().at(0.0);
    near(own.permittivity, 2.967, 1e-3);
    near(own.impedance, 75.3, 1e-3);
}

#[test]
fn microstrips_against_the_field() {
    // Impedance and effective permittivity by charges on the strip and their images in
    // both faces of the board, solved with 160 cells for this test.
    for (u, e, impedance, effective) in [
        (0.1, 1.0, 262.761, 1.0),
        (0.1, 9.8, 107.903, 5.9299),
        (0.5, 2.2, 126.648, 1.7325),
        (1.0, 2.2, 94.910, 1.7744),
        (1.0, 9.8, 49.307, 6.5745),
        (1.0, 18.0, 36.901, 11.7381),
        (3.0, 9.8, 25.720, 7.3611),
        (10.0, 18.0, 7.426, 15.2720),
    ] {
        let own = strip(e, u).at(0.0);
        near(own.impedance, impedance, 1e-3);
        near(own.permittivity, effective, 2e-3);
    }
}

#[test]
fn pairs_against_the_field() {
    // As above: width and gap in heights, permittivity, then even and odd mode.
    for (u, g, e, even, odd) in [
        (0.1, 0.1, 9.8, (162.259, 6.1129), (51.708, 5.4063)),
        (0.5, 0.5, 9.8, (83.132, 6.7410), (48.732, 5.5442)),
        (0.5, 2.0, 2.2, (135.805, 1.7910), (117.393, 1.6668)),
        (1.0, 0.1, 9.8, (65.217, 7.0644), (26.827, 5.5646)),
        (1.0, 0.5, 9.8, (59.603, 7.1443), (37.387, 5.7126)),
        (1.0, 2.0, 18.0, (38.923, 12.5689), (34.797, 10.8592)),
        (2.0, 0.5, 2.2, (77.544, 1.9217), (50.967, 1.6951)),
        (2.0, 10.0, 9.8, (33.750, 7.0903), (33.410, 6.9681)),
        (10.0, 2.0, 2.2, (21.240, 2.0673), (19.567, 1.9553)),
    ] {
        let own = CoupledMicrostrip::new(board(e), u * 1e-3, g * 1e-3).unwrap().at(0.0);
        near(own.0.impedance, even.0, 6e-3);
        near(own.0.permittivity, even.1, 7e-3);
        near(own.1.impedance, odd.0, 6e-3);
        near(own.1.permittivity, odd.1, 7e-3);
    }
}

#[test]
fn dispersion_as_another_program_has_it() {
    // Values of the same formulas in scikit-rf 1.x (hammerstad_* and kirsching_*).
    for (e, u, f, impedance, effective) in [
        (2.2, 3.0, 5e9, 50.9846, 1.89479),
        (4.4, 1.9, 3.2e9, 50.2148, 3.36846),
        (9.8, 1.0, 10e9, 50.9092, 7.19425),
        (9.8, 0.5, 20e9, 76.6500, 7.36269),
        (12.9, 2.0, 30e9, 38.2163, 11.89972),
        (3.66, 8.0, 15e9, 20.3920, 3.43150),
    ] {
        let own = strip(e, u).at(f);
        near(own.impedance, impedance, 2e-4);
        near(own.permittivity, effective, 1e-5);
    }
}

#[test]
fn wide_gaps_leave_single_strips() {
    // Over frequency too, within the accuracy of both formulas.
    for (e, u) in [(2.2, 1.0), (9.8, 1.0), (9.8, 3.0), (12.9, 0.5)] {
        for f in [0.0, 5e9, 15e9] {
            let alone = strip(e, u).at(f);
            let (even, odd) = CoupledMicrostrip::new(board(e), u * 1e-3, 10e-3).unwrap().at(f);
            for own in [even, odd] {
                near(own.impedance, alone.impedance, 0.03);
                near(own.permittivity, alone.permittivity, 0.03);
            }
        }
    }
    // Closer strips couple more, and the even mode has more of its field in the board.
    let pair = |g: f64| CoupledMicrostrip::new(board(9.8), 1e-3, g).unwrap().at(5e9);
    let (near_even, near_odd) = pair(0.2e-3);
    let (far_even, far_odd) = pair(2e-3);
    assert!(near_even.impedance > far_even.impedance && far_odd.impedance > near_odd.impedance);
    assert!(near_even.permittivity > near_odd.permittivity);
}

#[test]
fn losses_of_metal_and_board() {
    // R w / (2 Rs) by the rule of Wheeler for a strip of a hundredth of the height, from
    // how the impedance in air changes if all walls recede.
    let copper = Substrate { conductivity: 5.8e7, thickness: 1e-5, ..board(1.0) };
    for (u, wanted) in [(0.5, 0.509), (1.0, 0.576), (2.0, 0.649), (5.0, 0.741), (10.0, 0.805)] {
        let own = Microstrip::new(copper.clone(), u * 1e-3).unwrap().at(1e9);
        let square = (std::f64::consts::PI * 1e9 * 4e-7 * std::f64::consts::PI / 5.8e7).sqrt();
        near(own.conductor * own.impedance * u * 1e-3 / square, wanted, 0.03);
    }
    // Four times the frequency has twice the loss, but for dispersion.
    let own = Microstrip::new(copper.clone(), 1e-3).unwrap();
    near(own.at(4e9).conductor / own.at(1e9).conductor, 2.0, 1e-2);
    // A very rough metal doubles its loss.
    let rough = Substrate { roughness: 1e-4, ..copper };
    near(
        Microstrip::new(rough, 1e-3).unwrap().at(1e9).conductor,
        2.0 * own.at(1e9).conductor,
        1e-2,
    );
    // A board that is everywhere has pi f sqrt(e) tan(d) / c.
    let lossy = Substrate { loss_tangent: 0.02, ..board(4.0) };
    let own = Stripline::new(lossy, 0.5e-3).unwrap().at(1e9);
    near(own.dielectric, std::f64::consts::PI * 1e9 * 2.0 * 0.02 / 299_792_458.0, 1e-12);
}

#[test]
fn an_open_end_is_longer() {
    // For 50 ohms on alumina about a third of the height.
    let own = strip(9.8, 1.0).open_end() / 1e-3;
    assert!((0.28..0.38).contains(&own), "{own}");
    // It grows with the width.
    assert!(strip(9.8, 0.1).open_end() < strip(9.8, 10.0).open_end());
}

#[test]
fn strips_between_planes() {
    // Exact values for thin strips: Z sqrt(e) = 30 pi K(k') / K(k), by integration.
    for (w, impedance) in [(0.05, 235.694), (0.5, 100.432), (1.0, 65.354), (5.0, 17.309)] {
        near(Stripline::new(board(1.0), w * 1e-3).unwrap().at(1e9).impedance, impedance, 1e-5);
        // A very thin strip of the other formula is the same within its accuracy.
        let thin = Substrate { thickness: 1e-9, ..board(1.0) };
        near(Stripline::new(thin, w * 1e-3).unwrap().at(1e9).impedance, impedance, 5e-3);
    }
    // Thick strips that are wide have the fringing capacitance of S. B. Cohn:
    // Z = 30 pi / (w/(b-t) + C), C = (2 x ln(x + 1) - (x - 1) ln(x^2 - 1)) / pi with
    // x = 1 / (1 - t/b), and 0.25 of 377 ohms.
    for t in [0.01, 0.1, 0.25] {
        let x: f64 = 1.0 / (1.0 - t);
        let ends =
            (2.0 * x * (x + 1.0).ln() - (x - 1.0) * (x * x - 1.0).ln()) / std::f64::consts::PI;
        let thick = Substrate { thickness: t * 1e-3, ..board(1.0) };
        for w in [1.0, 2.0, 5.0] {
            let own = Stripline::new(thick.clone(), w * 1e-3).unwrap().at(1e9).impedance;
            near(own, 0.25 * VACUUM / (w * x + ends), 1e-2);
        }
    }
    // An example of the same book: 0.5 mm in 1 mm with 5.6 has about 42.8 ohms.
    near(Stripline::new(board(5.6), 0.5e-3).unwrap().at(1e9).impedance, 42.77, 1e-2);
}

#[test]
fn two_strips_between_planes() {
    let of = |gap: f64| CoupledStripline::new(board(2.25), 0.7e-3, gap).unwrap().at(1e9);
    let alone = Stripline::new(board(2.25), 0.7e-3).unwrap().at(1e9).impedance;
    let (even, odd) = of(5e-3);
    near(even.impedance, alone, 1e-6);
    near(odd.impedance, alone, 1e-6);
    // Without a gap, the even mode is one strip of twice the width, with half of its
    // current in each.
    let (even, _) = of(1e-9);
    let double = Stripline::new(board(2.25), 1.4e-3).unwrap().at(1e9).impedance;
    near(even.impedance, 2.0 * double, 1e-5);
    let (even, odd) = of(0.1e-3);
    assert!(even.impedance > alone && odd.impedance < alone);
}

#[test]
fn strips_far_apart_or_very_wide() {
    // Hyperbolic sines of a wide gap are larger than any number. The odd mode then was a
    // half too large, without a word.
    let alone = Stripline::new(board(2.25), 1e-3).unwrap().at(1e9).impedance;
    for gap in [0.1, 0.5, 1.0, 100.0] {
        let (even, odd) = CoupledStripline::new(board(2.25), 1e-3, gap).unwrap().at(1e9);
        near(even.impedance, alone, 1e-12);
        near(odd.impedance, alone, 1e-12);
    }
    // The widest strip is nearly a plate on both sides: 377 b / (4 (w + 2 ln(2) b / pi)).
    let ends = 2.0 * std::f64::consts::LN_2 / std::f64::consts::PI;
    let own = Stripline::new(board(1.0), 0.1).unwrap().at(1e9).impedance;
    near(own, 0.25 * VACUUM / (100.0 + ends), 1e-6);
    assert!(Stripline::new(board(1.0), 0.11).is_err());
    assert!(CoupledStripline::new(board(1.0), 0.11, 1e-3).is_err());
    // A coplanar line on a very thin board above a plane: the same on both sides of the
    // place where another form takes over, and a plate far beyond.
    let backed = |u: f64| {
        let line = Coplanar::new(board(9.0), u * 1e-3, 1e-3).unwrap();
        Coplanar { backed: true, ..line }.at(1e6)
    };
    let border = 400.0 / std::f64::consts::PI;
    near(backed(border * (1.0 - 1e-12)).impedance, backed(border * (1.0 + 1e-12)).impedance, 1e-10);
    near(backed(5e3).impedance, VACUUM / 3.0 / 5e3, 1e-3);
}

#[test]
fn coplanar_lines() {
    // On a half space the permittivity is (e + 1) / 2 and Z = 30 pi K(k')/K(k) / sqrt(..).
    // With k = 0.5: K(k) = 1.685750, K(k') = 2.156516.
    let thick = Substrate::new(9.0, 1.0);
    let own = Coplanar::new(thick, 1e-4, 0.5e-4).unwrap().at(1e9);
    near(own.permittivity, 5.0, 1e-6);
    near(own.impedance, 0.25 * VACUUM / 5.0_f64.sqrt() * 2.156_516 / 1.685_750, 1e-5);
    // No board leaves air, a thin one little of it, and a plane below lowers both.
    let own = |height: f64, backed: bool| {
        let line = Coplanar::new(Substrate::new(9.0, height), 1e-4, 0.5e-4).unwrap();
        Coplanar { backed, ..line }.at(1e9)
    };
    assert!(own(1e-9, false).permittivity < 1.001 && own(1e-9, false).impedance.is_finite());
    assert!(own(1e-4, true).impedance < own(1e-4, false).impedance);
    // A plane far below makes no difference.
    near(own(1.0, true).impedance, own(1.0, false).impedance, 1e-3);
    // A plane very close makes a microstrip without fields at its edges.
    let plate = VACUUM / 3.0 / 100.0;
    near(own(1e-6, true).impedance, plate, 0.02);
}

#[test]
fn widths_for_an_impedance() {
    let alumina = Substrate { thickness: 5e-6, ..Substrate::new(9.8, 0.635e-3) };
    let own = Microstrip::with_impedance(alumina.clone(), 50.0, 5e9).unwrap();
    near(own.at(5e9).impedance, 50.0, 1e-9);
    assert!((0.9..1.0).contains(&(own.width / 0.635e-3)), "{}", own.width);
    let error = Microstrip::with_impedance(alumina.clone(), 1000.0, 5e9).unwrap_err();
    assert!(error.to_string().contains("1000 ohms are not between"), "{error}");
    let pair = CoupledMicrostrip::with_impedances(alumina.clone(), (70.0, 40.0), 5e9).unwrap();
    near(pair.at(5e9).0.impedance, 70.0, 1e-9);
    near(pair.at(5e9).1.impedance, 40.0, 1e-9);
    let error = CoupledMicrostrip::with_impedances(alumina.clone(), (40.0, 70.0), 5e9);
    assert!(error.unwrap_err().to_string().contains("no gap on this board"));
    let own = Stripline::with_impedance(alumina, 40.0).unwrap();
    near(own.at(1e9).impedance, 40.0, 1e-9);
}

#[test]
fn a_line_with_its_dispersion() {
    let substrate =
        Substrate { loss_tangent: 1e-3, conductivity: 4.1e7, thickness: 17e-6, ..board(9.8) };
    let own = Microstrip::new(substrate, 1e-3).unwrap();
    let frequencies = [1e9, 5e9, 10e9];
    let network = own.network(0.03, &frequencies, [Complex::new(50.0, 0.0); 2]).unwrap();
    for (k, f) in frequencies.iter().enumerate() {
        // What arrives between references with the impedance of the line.
        let wave = own.at(*f);
        let matched = Complex::new(wave.impedance, 0.0);
        let through = network.renormalised(&[matched; 2]).unwrap().s(2, 1)[k];
        let loss = (wave.conductor + wave.dielectric) * 0.03;
        near(-through.abs().ln(), loss, 0.02);
        let turns = 0.03 / wave.wavelength(*f);
        let angle = -through.im.atan2(through.re) / std::f64::consts::TAU;
        let off = (turns - angle) - (turns - angle).round();
        assert!(off.abs() < 5e-3, "{turns} {angle}");
    }
}

#[test]
fn warnings_and_wrong_numbers() {
    let good = strip(9.8, 1.0);
    assert_eq!(good.warnings(1e9, 2e10), []);
    let list = strip(9.8, 0.005).warnings(0.0, 0.0);
    assert!(list[0].to_string().contains("the width in heights is 0.005"), "{list:?}");
    assert_eq!(good.warnings(1e9, 1e11).len(), 1);
    let thin = Substrate { conductivity: 5.8e7, thickness: 1e-6, ..board(9.8) };
    let list = Microstrip::new(thin, 1e-3).unwrap().warnings(1e8, 1e10);
    assert!(list[0].to_string().contains("three skin depths"), "{list:?}");
    // At rest, the resistance of the metal is left out, however thick it is.
    let copper = Substrate { conductivity: 5.8e7, thickness: 35e-6, ..board(9.8) };
    let own = Microstrip::new(copper, 1e-3).unwrap();
    assert!(own.warnings(1e9, 1e10).is_empty());
    assert!(own.warnings(0.0, 1e10)[0].to_string().contains("three skin depths"));
    let own = CoupledMicrostrip::new(board(9.8), 1e-3, 0.05e-3).unwrap();
    assert!(own.warnings(1e9, 1e10)[0].to_string().contains("the gap in heights"));
    let own = Stripline::new(board(4.0), 1e-3).unwrap();
    assert!(own.warnings(1e9, 1e10).is_empty() && own.warnings(1e9, 1e11).len() == 1);

    assert!(Microstrip::new(board(0.5), 1e-3).is_err());
    assert!(Microstrip::new(board(2.0), 0.0).is_err());
    assert!(Microstrip::new(Substrate::new(2.0, f64::NAN), 1e-3).is_err());
    let thick = Substrate { thickness: 1e-3, ..board(2.0) };
    assert!(Stripline::new(thick.clone(), 1e-3).is_err());
    assert!(CoupledStripline::new(thick.clone(), 1e-3, 1e-3).is_err());
    assert!(Coplanar::new(thick, 1e-3, 1e-3).is_err());
}
