//! The sun and its light against the program pvlib 0.15.2 (BSD licence), which was run once
//! for these places and moments, and against closed forms.

use std::fmt::Write as _;

use crate::{bench, near};

/// A bench with the sun at a place, which begins at a day and hour.
fn sun(date: (u32, u32, u32), hour: f64, place: (f64, f64), rest: &str) -> String {
    format!(
        "components
           sun = energy.sun.position(year = {}, month = {}, day = {}, hour = {hour}, latitude = {{{}, 'deg'}}, longitude = {{{}, 'deg'}});
           {rest}
         end",
        date.0, date.1, date.2, place.0, place.1
    )
}

#[test]
fn the_sun_stands_where_the_algorithm_of_nrel_puts_it() {
    // I. Reda and A. Andreas, Solar Energy 76, 577 (2004): elevation without refraction and
    // azimuth of the first case are the example of the paper, 39.872046 and 194.340241 degrees.
    // The others, and all values of the light, come from pvlib's version of it.
    let cases = [
        ((2003, 10, 17), 19.508_333_333, (39.742_476, -105.1786), 39.872_046, 194.340_241, 1370.46),
        ((2026, 6, 21), 10.0, (48.0, 10.0), 60.553_074, 139.301_884, 1317.96),
        ((2026, 12, 21), 8.5, (48.0, 10.0), 9.243_917, 141.538_591, 1406.28),
        ((2026, 3, 20), 15.0, (-33.9, 18.4), 23.286_846, 286.818_243, 1372.17),
        ((2026, 9, 1), 2.0, (35.7, 139.7), 61.034_169, 158.495_931, 1336.09),
    ];
    for (date, hour, place, elevation, azimuth, strength) in cases {
        let mut run = bench(&sun(date, hour, place, ""));
        run.to(1e-3);
        // The formulas promise 0.01 degrees on the sky. Close to the zenith, that is more of azimuth.
        let across = 0.012 / f64::to_radians(elevation).cos();
        run.is("sun.elevation", f64::to_radians(elevation), 0.012_f64.to_radians());
        run.is("sun.azimuth", f64::to_radians(azimuth), across.to_radians());
        near(run.value("sun.strength"), strength, 1e-3);
        let parts = ["1", "2", "3"].map(|k| run.value(&format!("sun.direction({k})")));
        near(parts.iter().map(|x| x * x).sum(), 1.0, 1e-12);
        near(
            parts[0].atan2(parts[1]).rem_euclid(std::f64::consts::TAU),
            run.value("sun.azimuth"),
            1e-9,
        );
    }
}

#[test]
fn the_sun_moves_through_a_day() {
    // On the day of the solstice the sun stands 23.44 degrees north of the equator, and at
    // noon 90 - 48 + 23.44 degrees high, at midnight 90 - 48 - 23.44 degrees low.
    let mut run = bench(&sun((2026, 6, 21), 0.0, (48.0, 0.0), ""));
    let (mut most, mut least) = (f64::MIN, f64::MAX);
    for minute in (0..=1440).step_by(5) {
        run.to(60.0 * f64::from(minute));
        let height = run.value("sun.elevation").to_degrees();
        most = most.max(height);
        least = least.min(height);
    }
    assert!((most - 65.44).abs() < 0.02, "{most}");
    assert!((least + 18.56).abs() < 0.02, "{least}");
}

/// The light of a clear sky for the zenith angle, turbidity and altitude, with the sun at an
/// azimuth of 160 degrees, on a plane that is tilted by 35 degrees to the south.
fn sky(zenith: f64, turbidity: f64, altitude: f64, clouds: f64) -> String {
    let (s, c) = zenith.to_radians().sin_cos();
    let (e, n) = 160_f64.to_radians().sin_cos();
    let mut text = format!(
        "components
           way = SS.constant(c = [{}, {}, {c}]);
           cover = SS.constant(c = {clouds});
           sky = energy.sun.clear_sky(altitude = {{{altitude}, 'm'}}, turbidity = {turbidity});
           roof = energy.sun.tilted_plane(tilt = {{35, 'deg'}}, facing = {{180, 'deg'}});
         end
         connections",
        s * e,
        s * n
    );
    let _ = write!(
        text,
        "\nconnect(way.y, sky.direction, roof.direction); connect(cover.y, sky.clouds);
         connect(sky.direct, roof.direct); connect(sky.diffuse, roof.diffuse);\nend"
    );
    text
}

#[test]
fn a_clear_sky_and_a_tilted_plane_give_the_light_of_pvlib() {
    // pvlib: clearsky.ineichen without enhancement for 1361 W/m^2, irradiance.get_total_irradiance
    // with an isotropic sky, and iam.ashrae
    for (zenith, turbidity, altitude, [total, direct, diffuse, plane]) in [
        (30.0, 3.0, 500.0, [911.370_841, 937.258_289, 99.681_353, 1_023.642_320]),
        (75.0, 3.0, 500.0, [195.229_813, 597.080_595, 40.693_983, 470.003_431]),
        (60.0, 2.0, 0.0, [506.186_912, 937.185_023, 37.594_401, 858.858_378]),
        (85.0, 5.0, 1500.0, [20.353_733, 52.972_962, 15.736_835, 45.869_495]),
    ] {
        let mut run = bench(&sky(zenith, turbidity, altitude, 0.0));
        run.to(1e-3);
        near(run.value("sky.total"), total, 1e-7);
        near(run.value("sky.direct"), direct, 1e-7);
        near(run.value("sky.diffuse"), diffuse, 1e-6);
        near(run.value("roof.E"), plane, 1e-7);
    }
}

#[test]
fn clouds_take_light_and_the_night_has_none() {
    // Kasten and Czeplak: 1 - 0.75 N^3.4 of the light is left
    let mut run = bench(&sky(30.0, 3.0, 500.0, 0.5));
    run.to(1e-3);
    near(run.value("sky.total"), 911.370_841 * (1.0 - 0.75 * 0.5_f64.powf(3.4)), 1e-7);
    near(run.value("sky.direct"), 937.258_289 / 2.0, 1e-7);
    let mut run = bench(&sky(30.0, 3.0, 500.0, 1.0));
    run.to(1e-3).is("sky.direct", 0.0, 0.0);
    near(run.value("sky.diffuse"), 911.370_841 / 4.0, 1e-7);
    let mut run = bench(&sky(100.0, 3.0, 500.0, 0.0));
    run.to(1e-3).is("sky.total", 0.0, 0.0).is("sky.diffuse", 0.0, 0.0).is("roof.E", 0.0, 0.0);
}

#[test]
fn a_plane_looks_away_from_the_sun() {
    // The sun in the south, 45 degrees high, and a wall that faces north: half of the sky and
    // half of the ground, but nothing direct. A plane that faces the sun gets all of it.
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let plane = |tilt: f64, facing: f64| {
        let mut run = bench(&format!(
            "components
               way = SS.constant(c = [0, -{h}, {h}]);
               beam = SS.constant(c = {{800, 'W/m^2'}});
               sky = SS.constant(c = {{100, 'W/m^2'}});
               x = energy.sun.tilted_plane(tilt = {{{tilt}, 'deg'}}, facing = {{{facing}, 'deg'}}, reflectance = 0.3);
             end
             connections
               connect(way.y, x.direction); connect(beam.y, x.direct); connect(sky.y, x.diffuse);
             end"
        ));
        run.to(1e-3);
        run.value("x.E")
    };
    let ground = 0.3 * (800.0 * h + 100.0);
    near(plane(90.0, 0.0), 50.0 + ground / 2.0, 1e-9);
    near(plane(45.0, 180.0), 800.0 + 100.0 * (1.0 + h) / 2.0 + ground * (1.0 - h) / 2.0, 1e-9);
}
