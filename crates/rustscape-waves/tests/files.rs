//! Files of all programs, good and damaged.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rustscape_ir::Random;
use rustscape_waves::{
    Coefficients, Complex, FitOptions, Kind, Matrix, Memory, Nemoh, ReadOptions, Sea, SeaOptions,
    open, read_aqwa, read_capytaine, read_wamit, read_wec_sim,
};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

fn sphere() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/water/sphere")
}

fn read(path: &Path) -> Coefficients {
    open(path, &ReadOptions::default()).unwrap()
}

/// The largest difference between two tables of the same kind, as a part of the
/// largest value.
fn apart(a: &Coefficients, b: &Coefficients) -> f64 {
    assert_eq!(a.frequencies.len(), b.frequencies.len());
    let numbers = |own: &[Matrix]| own.iter().flat_map(|own| own.values().to_vec()).collect();
    let parts = |own: &[Vec<Vec<Complex>>]| {
        own.iter().flatten().flatten().flat_map(|own| [own.re, own.im]).collect()
    };
    let lists = |own: &Coefficients| -> [Vec<f64>; 5] {
        [
            numbers(&own.added_mass),
            numbers(&own.damping),
            parts(&own.excitation),
            own.frequencies.clone(),
            own.directions.clone(),
        ]
    };
    let mut worst = 0.0_f64;
    for (a, b) in lists(a).iter().zip(&lists(b)) {
        assert_eq!(a.len(), b.len());
        let most = a.iter().fold(0.0, |most: f64, own| most.max(own.abs()));
        let gap = a.iter().zip(b).fold(0.0, |most: f64, (a, b)| most.max((a - b).abs()));
        worst = worst.max(gap / most);
    }
    worst
}

#[test]
fn one_body_in_four_formats() {
    let own = read(&data("one_body.nc"));
    assert_eq!((own.bodies.len(), own.frequencies.len(), own.directions.len()), (1, 12, 2));
    assert_eq!((own.density, own.depth), (1025.0, 25.0));
    assert_eq!(own.bodies[0].name, "buoy");
    assert_eq!(own.bodies[0].reference, Some([0.0, 0.0, -1.0]));
    assert!(own.added_mass_infinite.is_none() && own.froude_krylov.is_some());
    // A half sphere with a radius of 3 m, whose mesh has fewer than 200 panels.
    let volume = own.bodies[0].volume.unwrap();
    assert!((volume / 56.549 - 1.0).abs() < 0.06, "{volume}");
    // In long waves the force in heave is the stiffness times the height.
    let stiffness = own.bodies[0].stiffness.as_ref().unwrap()[(2, 2)];
    let force = own.wave_force(2, 0.4, 0.0).unwrap();
    assert!(force.size() < stiffness && force.size() > 0.9 * stiffness, "{force:?}");
    assert!(force.angle() > 0.0 && force.angle() < 0.03, "{force:?}");
    // The force along the wave is a quarter of a turn before the crest.
    assert!((own.wave_force(0, 0.4, 0.0).unwrap().angle() - 1.57).abs() < 0.03);

    assert_eq!(own, read(&data("one_body_classic.nc")));
    for name in ["one_body.h5", "one_body_packed.h5"] {
        let other = read(&data(name));
        assert!(apart(&own, &other) < 1e-14, "{name}");
        let [a, b] = [&own, &other].map(|own| own.bodies[0].stiffness.clone().unwrap());
        assert!((a[(3, 3)] / b[(3, 3)] - 1.0).abs() < 1e-14);
        assert!((other.bodies[0].volume.unwrap() / volume - 1.0).abs() < 1e-14);
        assert!(other.added_mass_infinite.is_some());
    }
}

#[test]
fn two_bodies() {
    let own = read(&data("two_bodies.nc"));
    let names: Vec<_> = own.bodies.iter().map(|own| own.name.as_str()).collect();
    assert_eq!(names, ["large", "small"]);
    assert_eq!((own.body("small").unwrap(), own.body("1").unwrap()), (1, 0));
    assert!(own.body("middle").is_err() && own.body("3").is_err());
    assert_eq!(own.name(8), "heave of small");
    assert_eq!(
        [own.bodies[0].reference, own.bodies[1].reference],
        [Some([0.0, 0.0, -1.0]), Some([9.0, 0.0, -0.5])]
    );
    // The small body is 9 m behind the large one, so the wave comes later.
    let [a, b] = [2, 8].map(|place| own.wave_force(place, 1.0, 0.0).unwrap().angle());
    assert!(b < a - 0.5, "{a} {b}");
    // What one body does to the other is the same both ways.
    let k = 5;
    let [a, b] = [(2, 8), (8, 2)].map(|place| own.damping[k][place]);
    assert!((a / b - 1.0).abs() < 0.02 && a > 0.0);
}

/// The table as Aqwa writes it.
fn as_aqwa(own: &Coefficients) -> String {
    let mut text = String::from("* A comment\n");
    let degrees: Vec<f64> = own.directions.iter().map(|own| own.to_degrees()).collect();
    write!(text, "  1  {}  {}", degrees.len(), own.frequencies.len()).unwrap();
    for own in degrees.iter().chain(&own.frequencies) {
        write!(text, " {own:.12}").unwrap();
    }
    let body = &own.bodies[0];
    let point = |own: [f64; 3]| format!("  1  {} {} {}\n", own[0], own[1], own[2]);
    write!(text, "\nGENERAL\n  1  {}  {}  {}  0  0\n", own.depth, own.density, own.gravity)
        .unwrap();
    write!(text, "COG\n{}", point(body.centre_of_gravity.unwrap())).unwrap();
    write!(text, "COB\n{}", point(body.centre_of_buoyancy.unwrap())).unwrap();
    write!(text, "DISPLACEMENT\n  1  {}\n", body.volume.unwrap()).unwrap();
    let block = |text: &mut String, start: &str, own: &Matrix| {
        for row in 0..6 {
            text.push_str(if row == 0 { start } else { "    " });
            for column in 0..6 {
                write!(text, " {:.14E}", own[(row, column)]).unwrap();
            }
            text.push('\n');
        }
    };
    text.push_str("HYDSTIFFNESS\n");
    block(&mut text, "  1", body.stiffness.as_ref().unwrap());
    for (name, list) in [("ADDEDMASS", &own.added_mass), ("DAMPING", &own.damping)] {
        writeln!(text, "{name}").unwrap();
        for (k, own) in list.iter().enumerate() {
            block(&mut text, &format!("  1  1  {}", k + 1), own);
        }
    }
    text.push_str("FORCERAO\n");
    for (heading, rows) in own.excitation.iter().enumerate() {
        for k in 0..own.frequencies.len() {
            write!(text, "  1  {}  {}", heading + 1, k + 1).unwrap();
            for row in rows {
                write!(text, " {:.14E}", row[k].size()).unwrap();
            }
            text.push_str("\n     ");
            for row in rows {
                // Aqwa counts how late the force is.
                write!(text, " {:.12}", -row[k].angle().to_degrees()).unwrap();
            }
            text.push('\n');
        }
    }
    text
}

/// The table as WAMIT writes it.
fn as_wamit(own: &Coefficients) -> String {
    let body = &own.bodies[0];
    let (weight, centre) = (own.density * own.gravity, body.reference.unwrap());
    let volume = body.volume.unwrap();
    let mut text = format!(
        " Gravity:     {}                Length scale:        1.00000\n\
         \x20Water depth:        {}\n\
         \x20XBODY =  {} YBODY =  {} ZBODY =  {} PHIBODY =   0.0\n\
         \x20Volumes (VOLX,VOLY,VOLZ):   {volume} {volume} {volume}\n",
        own.gravity, own.depth, centre[0], centre[1], centre[2]
    );
    let stiffness =
        |row: usize, column: usize| body.stiffness.as_ref().unwrap()[(row, column)] / weight;
    write!(
        text,
        " Hydrostatic and gravitational restoring coefficients:\n\
         \x20C(3,3),C(3,4),C(3,5):   {} {} {}\n\
         \x20C(4,4),C(4,5),C(4,6):   {} {} {}\n\
         \x20       C(5,5),C(5,6):   {} {}\n",
        stiffness(2, 2),
        stiffness(2, 3),
        stiffness(2, 4),
        stiffness(3, 3),
        stiffness(3, 4),
        stiffness(3, 5),
        stiffness(4, 4),
        stiffness(4, 5)
    )
    .unwrap();
    text.push_str(" Wave period = infinite      Wavenumber = zero\n I     J         A(I,J)\n\n");
    text.push_str("     3     3   1.5\n\n");
    text.push_str(" Wave period = zero      Wavenumber = infinite\n I     J         A(I,J)\n\n");
    text.push_str("     3     3   2.5\n\n");
    for (k, frequency) in own.frequencies.iter().enumerate() {
        let period = 2.0 * std::f64::consts::PI / frequency;
        writeln!(text, " Wave period (sec) =  {period:.15E}   Wavenumber (kL) = 1").unwrap();
        text.push_str(" ADDED-MASS AND DAMPING COEFFICIENTS\n     I     J    A(I,J)   B(I,J)\n\n");
        for row in 0..6 {
            for column in 0..6 {
                let mass = own.added_mass[k][(row, column)] / own.density;
                let damping = own.damping[k][(row, column)] / own.density / frequency;
                writeln!(text, " {} {} {mass:.14E} {damping:.14E}", row + 1, column + 1).unwrap();
            }
        }
        // The second table counts.
        for (name, factor) in [("HASKIND", 1.01), ("DIFFRACTION", 1.0)] {
            write!(text, "\n\n   {name} EXCITING FORCES AND MOMENTS\n\n").unwrap();
            for (heading, rows) in own.excitation.iter().enumerate() {
                let degrees = own.directions[heading].to_degrees();
                write!(
                    text,
                    "  Wave Heading (deg) :  {degrees:.12}\n\n   I   Mod[Xh(I)]  Pha[Xh(I)]\n\n"
                )
                .unwrap();
                for (row, own) in rows.iter().enumerate() {
                    let (size, angle) =
                        (factor * own[k].size() / weight, own[k].angle().to_degrees());
                    writeln!(text, " {} {size:.14E} {angle:.12}", row + 1).unwrap();
                }
                text.push('\n');
            }
        }
    }
    text
}

#[test]
fn texts_of_aqwa_and_wamit() {
    // The programs are not free, so their files are not here. These have the
    // same layout, which was compared with public ones.
    let mut own = read(&data("one_body.nc"));
    let aqwa = read_aqwa(&as_aqwa(&own)).unwrap();
    assert!(apart(&own, &aqwa) < 1e-10);
    assert_eq!(aqwa.bodies[0].volume, own.bodies[0].volume);
    let options = ReadOptions { density: Some(1025.0) };
    let wamit = read_wamit(&as_wamit(&own), &options).unwrap();
    assert!(apart(&own, &wamit) < 1e-10);
    assert_eq!(wamit.added_mass_zero.unwrap()[(2, 2)], 1.5 * 1025.0);
    assert_eq!(wamit.added_mass_infinite.unwrap()[(2, 2)], 2.5 * 1025.0);
    let [a, b] = [&own, &read_wamit(&as_wamit(&own), &options).unwrap()]
        .map(|own| own.bodies[0].stiffness.clone().unwrap());
    assert!(
        (a[(2, 2)] / b[(2, 2)] - 1.0).abs() < 1e-12 && (a[(4, 4)] / b[(4, 4)] - 1.0).abs() < 1e-12
    );
    let error = read_wamit(&as_wamit(&own), &ReadOptions::default()).unwrap_err();
    assert!(error.to_string().contains("dense"), "{error}");

    // Aqwa counts the angle from the crest at the body, all others from the
    // origin.
    own.bodies[0].centre_of_gravity = Some([7.0, 0.0, -1.0]);
    let moved = read_aqwa(&as_aqwa(&own)).unwrap();
    let k = 4;
    let number = rustscape_waves::wave_number(own.frequencies[k], own.depth, own.gravity);
    let late = own.excitation[0][2][k].angle() - moved.excitation[0][2][k].angle();
    let turn = 2.0 * std::f64::consts::PI;
    assert!(((late - 7.0 * number) / turn - ((late - 7.0 * number) / turn).round()).abs() < 1e-9);
}

#[test]
fn false_bands_of_the_sphere() {
    // The scenario of the specification. The public file has false bands near
    // 2.2, 3.3, 4.1 and 4.8 rad/s, some with a damping below zero.
    let own = read(&sphere());
    let before = own.clone();
    let found = own.check();
    assert_eq!(own, before);
    for (kind, frequency) in [
        (Kind::FalseBand, 2.24),
        (Kind::FalseBand, 3.3),
        (Kind::FalseBand, 4.12),
        (Kind::FalseBand, 4.8),
        (Kind::NegativeDamping, 4.12),
        (Kind::NegativeDamping, 4.8),
    ] {
        let hit = found.iter().any(|own| {
            own.kind == kind && own.band.from <= frequency + 1e-6 && frequency - 1e-6 <= own.band.to
        });
        assert!(hit, "{kind:?} {frequency}");
    }
    assert!(found.iter().all(|own| own.text.starts_with("heave: ")));
    let words = &found.iter().find(|own| own.kind == Kind::FalseBand).unwrap().text;
    assert!(words.contains("a false band between 2.1") && words.contains("rad/s"), "{words}");

    let repair = own.repair(&found).unwrap();
    assert_eq!(repair.replaced.len(), found.len());
    assert_eq!(repair.left, [] as [rustscape_waves::Finding; 0]);
    assert!(repair.coefficients.check().iter().all(|own| own.kind != Kind::NegativeDamping));
    // Only the bands changed.
    for (k, frequency) in own.frequencies.iter().enumerate() {
        let inside =
            found.iter().any(|own| own.band.from <= *frequency && *frequency <= own.band.to);
        assert!(inside || own.damping[k] == repair.coefficients.damping[k]);
    }
}

#[test]
fn findings_in_a_changed_table() {
    let good = read(&data("two_bodies.nc"));
    let kinds = |own: &Coefficients| -> Vec<(Kind, String)> {
        own.check().into_iter().map(|own| (own.kind, own.text)).collect()
    };
    let has = |own: &Coefficients, kind: Kind, text: &str| {
        let all = kinds(own);
        assert!(all.iter().any(|own| own.0 == kind && own.1.contains(text)), "{all:?}");
    };
    // The spheres are small, and the table ends at 4.8 rad/s.
    has(
        &good,
        Kind::EndsEarly,
        "heave of small: the table ends too early: at its last frequency 4.8",
    );
    let bad = [Kind::NotFinite, Kind::NegativeDamping, Kind::FalseBand, Kind::GivesEnergy];
    assert!(kinds(&good).iter().all(|own| !bad.contains(&own.0)), "{:?}", kinds(&good));

    let mut own = good.clone();
    own.damping[7][(8, 8)] = -500.0;
    has(&own, Kind::NegativeDamping, "heave of small: the damping is below zero at 1.600 rad/s");
    let mut own = good.clone();
    own.added_mass[3][(0, 2)] = f64::NAN;
    has(&own, Kind::NotFinite, "surge of large: values at 0.800 rad/s are not numbers");
    let mut own = good.clone();
    for k in 0..own.damping.len() {
        own.damping[k][(2, 8)] *= 1.5;
    }
    has(&own, Kind::NotSymmetric, "heave of large and heave of small");
    let mut own = good.clone();
    for k in 0..own.damping.len() {
        own.damping[k][(2, 8)] *= 3.0;
        own.damping[k][(8, 2)] *= 3.0;
    }
    has(&own, Kind::GivesEnergy, "together with other motions: the damping gives out energy");
    // A band at the end of a table is cut off.
    let mut own = good.clone();
    own.damping[23][(2, 2)] = -900.0;
    let repair = own.repair(&own.check()).unwrap();
    assert_eq!(repair.coefficients.frequencies.len(), 23);
    assert_eq!(good.until(2.05).unwrap().frequencies.len(), 10);
    assert!(good.until(0.3).is_err());
}

#[test]
fn wave_forces_between_the_values_of_a_table() {
    let own = read(&data("two_bodies.nc"));
    // At the values of the table there is nothing to compute.
    for (heading, direction) in own.directions.iter().enumerate() {
        let force = own.wave_force(8, own.frequencies[3], *direction).unwrap();
        assert!((force - own.excitation[heading][8][3]).size() < 1e-9 * force.size());
    }
    assert!(own.wave_force(2, 0.1, 0.0).is_err());
    assert!(own.wave_force(2, 4.9, 0.0).is_err());
    assert!(own.wave_force(2, 1.0, 0.5).is_ok());
    let error = own.wave_force(2, 1.0, 3.0).unwrap_err().to_string();
    assert!(error.contains("0.0, 60.0 degrees"), "{error}");
    // A whole turn changes nothing.
    let turn = own.wave_force(2, 1.0, 2.0 * std::f64::consts::PI).unwrap();
    assert!((turn - own.wave_force(2, 1.0, 0.0).unwrap()).size() < 1e-6 * turn.size());
}

#[test]
fn wave_forces_on_a_body_at_an_unknown_place() {
    // A body with a motion along one line has no point for its turns, and may be
    // far from the origin.
    let mut near = read(&data("one_body.nc"));
    let forget = |own: &mut Coefficients| {
        for body in &mut own.bodies {
            (body.reference, body.centre_of_buoyancy, body.centre_of_gravity) = (None, None, None);
        }
    };
    let mut far = near.clone();
    for (heading, direction) in far.directions.clone().iter().enumerate() {
        for row in &mut far.excitation[heading] {
            for (own, w) in row.iter_mut().zip(&far.frequencies) {
                let number = rustscape_waves::wave_number(*w, far.depth, far.gravity);
                *own = *own * Complex::polar(1.0, -number * 60.0 * direction.cos());
            }
        }
    }
    forget(&mut near);
    forget(&mut far);
    for w in [0.6, 1.0, 1.4] {
        let [a, b] = [&near, &far].map(|own| own.wave_force(2, w, 0.0).unwrap().size());
        assert!((a / b - 1.0).abs() < 0.02, "{w} {a} {b}");
    }
    // With one of these points there is nothing to guess.
    far.bodies[0].centre_of_buoyancy = Some([60.0, 0.0, -1.0]);
    let [a, b] = [&near, &far].map(|own| own.wave_force(2, 1.0, 0.7).unwrap().size());
    assert!((a / b - 1.0).abs() < 0.02, "{a} {b}");

    // Between directions, several bodies need their places.
    let mut two = read(&data("two_bodies.nc"));
    forget(&mut two);
    assert!(two.wave_force(8, 1.1, 0.0).is_ok());
    let error = two.wave_force(8, 1.1, 0.5).unwrap_err().to_string();
    assert!(error.contains("where `small` is"), "{error}");
}

#[test]
fn a_sea_has_the_depth_of_the_coefficients() {
    let mut own = read(&data("one_body.nc"));
    let sea = |depth| {
        let options = SeaOptions { depth, ..SeaOptions::of(&own) };
        Sea::regular(1.0, 5.0, &options).unwrap()
    };
    let (shallow, deep) = (sea(25.0), sea(f64::INFINITY));
    assert!(shallow.force(&own, 2).is_ok() && deep.force(&own, 2).is_err());
    own.depth = f64::INFINITY;
    assert!(shallow.force(&own, 2).is_err() && deep.force(&own, 2).is_ok());
}

#[test]
fn a_small_body_beside_a_large_one_has_its_waves() {
    let mut own = read(&data("two_bodies.nc"));
    let factor = |place: usize| if place < 6 { 1.0 } else { 3e-3 };
    for list in [&mut own.damping, &mut own.added_mass] {
        for matrix in list {
            for i in 0..12 {
                for j in 0..12 {
                    matrix[(i, j)] *= factor(i) * factor(j);
                }
            }
        }
    }
    let options = FitOptions { error: 0.05, ..FitOptions::default() };
    let memory = Memory::fit(&own, &[8], &options).unwrap();
    assert!(memory.states() > 0 && memory.errors.mean > 0.0, "{:?}", memory.errors);
    own.damping[7][(8, 8)] = -5e-3;
    assert!(own.check().iter().any(|own| own.kind == Kind::NegativeDamping && own.row == 8));
}

#[test]
fn energy_from_motions_together_is_found_beside_a_negative_damping() {
    let mut own = read(&data("two_bodies.nc"));
    for matrix in &mut own.damping {
        matrix[(2, 8)] *= 3.0;
        matrix[(8, 2)] *= 3.0;
    }
    own.damping[4][(2, 2)] = -900.0;
    let found = own.check();
    for kind in [Kind::NegativeDamping, Kind::GivesEnergy] {
        assert!(found.iter().any(|own| own.kind == kind), "{found:?}");
    }
}

#[test]
fn many_findings_are_repaired_in_a_short_time() {
    let mut own = read(&data("one_body.nc"));
    let count = 2000;
    own.frequencies = (1..=count).map(|k| 0.002 * f64::from(k)).collect();
    (own.directions, own.excitation, own.froude_krylov) = (Vec::new(), Vec::new(), None);
    own.added_mass = vec![Matrix::zeros(6, 6); own.frequencies.len()];
    own.damping = own.added_mass.clone();
    for matrix in own.damping.iter_mut().step_by(2) {
        for k in 0..6 {
            matrix[(k, k)] = f64::NAN;
        }
    }
    let found = own.check();
    assert_eq!(found.len(), 6000);
    let repair = own.repair(&found).unwrap();
    assert!(repair.coefficients.check().iter().all(|own| own.kind != Kind::NotFinite));
}

/// A table of NEMOH with one frequency for each pair of columns.
fn zones(titles: &[String], columns: &[(usize, usize)], values: &[f64]) -> String {
    let mut text = String::from("VARIABLES=\"w (rad/s)\"\n");
    for (body, row) in columns {
        writeln!(text, "\"abs(F {body} {row})\" \"angle(F {body} {row})\"").unwrap();
    }
    for title in titles {
        writeln!(text, "Zone t=\"{title}\",I= 1,F=POINT").unwrap();
        text.push_str(" 1.0");
        for value in values {
            write!(text, " {value} 0.0").unwrap();
        }
        text.push('\n');
    }
    text
}

#[test]
fn nemoh_counts_forces_in_two_ways() {
    // The first body has one motion and the second three.
    let heave = "1 0. 0. 1. 0. 0. 0.\n";
    let three = "1 1. 0. 0. 0. 0. 0.\n1 0. 1. 0. 0. 0. 0.\n1 0. 0. 1. 0. 0. 0.\n";
    let body = |name: &str, count: usize, lines: &str| {
        format!("--- Body\n{name}.dat ! mesh\n1 1\n{count}\n{lines}{count}\n{lines}0\n")
    };
    let description = format!(
        "--- Environment\n1000.\n9.81\n0.\n0. 0.\n--- Bodies\n2\n{}{}",
        body("one", 1, heave),
        body("two", 3, three)
    );
    let own = [(1, 1), (2, 1), (2, 2), (2, 3)];
    let on = [(1, 1), (2, 2), (2, 3), (2, 4)];
    let motions: Vec<String> = (0..4).map(|k| format!("Motion {k}")).collect();
    let waves = ["Force - beta = 0.000 deg".to_owned()];
    let nemoh = Nemoh {
        description,
        radiation: zones(&motions, &own, &[1.0, 2.0, 3.0, 4.0]),
        excitation: zones(&waves, &own, &[1.0, 2.0, 3.0, 4.0]),
        froude_krylov: Some(zones(&waves, &on, &[1.0, 2.0, 3.0, 4.0])),
        ..Nemoh::default()
    };
    let read = nemoh.read().unwrap();
    assert_eq!(read.froude_krylov.as_ref().unwrap()[0], read.excitation[0]);
    let sizes = [2, 6, 7, 8].map(|place: usize| read.excitation[0][place][0].re);
    assert_eq!(sizes, [1.0, 2.0, 3.0, 4.0]);
    let twice = zones(&waves, &[(1, 1), (2, 1), (2, 1), (2, 3)], &[1.0, 2.0, 3.0, 4.0]);
    assert!(Nemoh { excitation: twice, ..nemoh }.read().is_err());
}

#[test]
fn files_that_are_none() {
    for (name, word) in
        [("Cargo.toml", "cannot tell"), ("missing.h5", "cannot open"), ("tests/data", "Nemoh.cal")]
    {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        let error = open(&path, &ReadOptions::default()).unwrap_err().to_string();
        assert!(error.contains(word), "{error}");
    }
    assert!(read_wec_sim(b"").is_err() && read_wec_sim(b"\x89HDF\r\n\x1a\n").is_err());
    assert!(read_capytaine(b"CDF").is_err() && read_capytaine(b"nothing").is_err());
    // A file of Capytaine is not one of WEC-Sim.
    let other = std::fs::read(data("one_body.nc")).unwrap();
    assert!(read_wec_sim(&other).unwrap_err().to_string().contains("is missing"));
}

/// Damages a file in some way that a number of a sequence chooses.
fn damage(own: &[u8], random: &mut Random) -> Vec<u8> {
    let mut own = own.to_vec();
    let mut below = |most: usize| usize::try_from(random.bits() % most.max(1) as u64).unwrap();
    match below(4) {
        0 => own.truncate(below(own.len())),
        1 => {
            // The start has the structure, so more often there.
            for _ in 0..=below(8) {
                let place = below(own.len());
                own[place] = u8::try_from(below(256)).unwrap();
            }
        }
        2 => {
            for _ in 0..=below(4) {
                let most = own.len().min(4096);
                let place = below(most);
                own[place] = [0, 1, 0x7f, 0xff][below(4)];
            }
        }
        _ => {
            let (from, to) = (below(own.len()), below(own.len()));
            let count = below(64).min(own.len() - from.max(to));
            own.copy_within(from..from + count, to);
        }
    }
    own
}

#[test]
fn damaged_files_end_in_errors() {
    // Each must end, with coefficients or an error, and use little memory.
    let mut random = Random::new(1, 0);
    let options = ReadOptions { density: Some(1000.0) };
    for name in ["one_body.nc", "one_body_classic.nc", "one_body.h5", "one_body_packed.h5"] {
        let own = std::fs::read(data(name)).unwrap();
        for _ in 0..400 {
            let bad = damage(&own, &mut random);
            let result =
                if name.ends_with("nc") { read_capytaine(&bad) } else { read_wec_sim(&bad) };
            if let Ok(own) = result {
                let _ = own.check();
            }
        }
    }
    let own = read(&data("one_body.nc"));
    let folder = sphere();
    let part = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    let nemoh = Nemoh {
        description: part("Nemoh.cal"),
        radiation: part("Results/RadiationCoefficients.tec"),
        excitation: part("Results/ExcitationForce.tec"),
        froude_krylov: Some(part("Results/FKForce.tec")),
        hydrostatics: vec![part("Mesh/Hydrostatics.dat")],
        stiffness: vec![part("Mesh/KH.dat")],
    };
    let (aqwa, wamit) = (as_aqwa(&own), as_wamit(&own));
    let mut text =
        |own: &str| String::from_utf8_lossy(&damage(own.as_bytes(), &mut random)).into_owned();
    for _ in 0..200 {
        let _ = read_aqwa(&text(&aqwa));
        let _ = read_wamit(&text(&wamit), &options);
        let bad = Nemoh { description: text(&nemoh.description), ..nemoh.clone() };
        let _ = bad.read();
        let bad = Nemoh { radiation: text(&nemoh.radiation), ..nemoh.clone() };
        let _ = bad.read();
        let bad = Nemoh { hydrostatics: vec![text(&nemoh.hydrostatics[0])], ..nemoh.clone() };
        let _ = bad.read();
    }
}
