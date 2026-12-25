//! Clutches and brakes: locking, slipping, heat, and gear shifts.

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use rustscape::solver::{Progress, Settings};

use crate::bench::{Bench, account, text};

/// Advances to a time, but gives up after a while instead of running forever.
fn within_seconds(bench: &mut Bench, time: f64) {
    let cancel = bench.run.canceller();
    let (done, wait) = channel::<()>();
    let guard = std::thread::spawn(move || {
        if wait.recv_timeout(Duration::from_secs(20)) == Err(RecvTimeoutError::Timeout) {
            cancel.cancel();
        }
    });
    let progress = bench.run.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    drop(done);
    guard.join().unwrap();
    assert_eq!(progress, Progress::Reached, "the run stalled at {} s", bench.run.time());
}

/// An engine and a load behind two clutches and two gears.
fn shifting(engine: f64, load: f64, timing: [&str; 2], efficiency: f64) -> String {
    let [first, second] = timing;
    format!(
        "components
            timing1 = driveline.controls.clutch_timing({first});
            timing2 = driveline.controls.clutch_timing({second});
            push = constant_torque(t0 = {{100, 'N*m'}});
            engine = inertia(inertia = {{0.2, 'kg*m^2'}}, w.value = {{{engine}, 'rad/s'}});
            clutch1 = driveline.clutches.disk_clutch(capacity = {{200, 'N*m'}}, heat_port = true);
            clutch2 = driveline.clutches.disk_clutch(capacity = {{200, 'N*m'}}, heat_port = true);
            gear1 = driveline.gears.simple_gear(ratio = 3, efficiency = {efficiency});
            gear2 = driveline.gears.simple_gear(ratio = 2, efficiency = {efficiency});
            load = inertia(inertia = {{50, 'kg*m^2'}}, w.value = {{{load}, 'rad/s'}});
            disks = foundation.thermal.elements.mass(mass = {{1, 'kg'}},
              sp_heat = {{1000, 'J/(kg*K)'}}, T.value = {{300, 'K'}});
            frame = reference;
          end
          connections
            connect(timing1.y, clutch1.u);
            connect(timing2.y, clutch2.u);
            connect(push.C, frame.W);
            connect(push.R, engine.I);
            connect(engine.J, clutch1.R, clutch2.R);
            connect(clutch1.C, gear1.S);
            connect(clutch2.C, gear2.S);
            connect(gear1.O, gear2.O, load.I);
            connect(clutch1.H, clutch2.H, disks.M);
          end"
    )
}

#[test]
fn a_closing_clutch_turns_the_lost_energy_into_heat() {
    // 80 N*m brake 0.2 kg*m^2 from 100 rad/s and speed up 0.3 kg*m^2 from rest.
    let mut bench = Bench::new(
        "driveline",
        "components
            pedal = foundation.signal.sources.constant(c = 5);
            rotor = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {100, 'rad/s'});
            clutch = driveline.clutches.disk_clutch(capacity = {100, 'N*m'}, slip_share = 0.8);
            load = inertia(inertia = {0.3, 'kg*m^2'});
          end
          connections
            connect(pedal.y, clutch.u);
            connect(rotor.J, clutch.R);
            connect(clutch.C, load.I);
          end",
    );
    bench.to(0.1).is("clutch.w", 100.0 - 0.1 * 80.0 * (5.0 + 1.0 / 0.3), 1e-6);
    let heat = 80.0 * bench.value("clutch.w");
    bench.is("clutch.t", 80.0, 1e-9).is("clutch.heat", heat, 1e-6);
    bench.to(0.149).is("clutch.surface", 2.0, 0.0).to(0.151).is("clutch.surface", 1.0, 0.0);
    bench.to(5.0).is("clutch.w", 0.0, 0.0).is("load.w", 40.0, 1e-6);
    let report = bench.audit(&[]);
    account(&report, "clutch", 0.0, 1000.0 - 0.5 * 0.5 * 1600.0);
}

/// Two clutches between the same shafts leave open how they share the torque once
/// both hold. They do it evenly.
#[test]
fn parallel_clutches_lock_together() {
    let mut bench = Bench::new(
        "driveline",
        "components
            pedal = foundation.signal.sources.constant(c = 1);
            push = constant_torque(t0 = {70, 'N*m'});
            rotor = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {100, 'rad/s'});
            one = driveline.clutches.disk_clutch(capacity = {300, 'N*m'}, slip_share = 0.8);
            two = driveline.clutches.disk_clutch(capacity = {300, 'N*m'}, slip_share = 0.8);
            load = inertia(inertia = {0.5, 'kg*m^2'}, w.value = {10, 'rad/s'});
            frame = reference;
          end
          connections
            connect(pedal.y, one.u, two.u);
            connect(push.C, frame.W);
            connect(push.R, rotor.I);
            connect(rotor.J, one.R, two.R);
            connect(one.C, two.C, load.I);
          end",
    );
    // Both slip with 240 N*m, so that the slip of 90 rad/s falls by 3010 rad/s^2.
    let time = 90.0 / ((480.0 - 70.0) / 0.2 + 480.0 / 0.5);
    bench.to(time - 1e-4).is("one.surface", 2.0, 0.0).to(time + 1e-4).is("one.surface", 1.0, 0.0);
    // Then 70 N*m drive 0.7 kg*m^2, of which 0.5 kg*m^2 are behind the clutches.
    bench.to(1.0).is("load.w", (20.0 + 5.0 + 70.0) / 0.7, 1e-6);
    bench.is("one.t", 25.0, 1e-9).is("two.t", 25.0, 1e-9);
    let report = bench.audit(&["push"]);
    account(&report, "one", 0.0, 240.0 * 90.0 * time / 2.0);
    account(&report, "two", 0.0, 240.0 * 90.0 * time / 2.0);
}

#[test]
fn a_shift_loses_what_the_clutch_turns_into_heat() {
    let sections = shifting(
        300.0,
        100.0,
        [
            "close = {-1, 's'}, open = {0.2, 's'}, fall = {0.01, 'ms'}",
            "close = {0.2, 's'}, rise = {0.01, 'ms'}",
        ],
        1.0,
    );
    let mut bench = Bench::new("driveline", &sections);
    // In first gear all turns as one.
    let first = 100.0 / (0.2 + 50.0 / 9.0);
    let (engine, load) = (300.0 + 0.2 * first, 100.0 + 0.2 * first / 3.0);
    bench.to(0.2).is("engine.w", engine, 1e-6).is("load.w", load, 1e-6);
    // The second clutch slips with 160 N*m until both sides are equally fast.
    let (down, up) = ((160.0 - 100.0) / 0.2, 2.0 * 160.0 / 50.0);
    let slip = engine - 2.0 * load;
    let time = slip / (down + 2.0 * up);
    let load = load + up * time;
    bench.to(0.2 + time - 1e-3).is("clutch2.surface", 2.0, 0.0);
    // The switching itself takes 0.01 ms.
    bench.to(0.2 + time + 1e-3).is("clutch2.surface", 1.0, 0.0);
    let second = 100.0 / (0.2 + 50.0 / 4.0);
    let load = load + second / 2.0 * (0.8 - time);
    bench.to(1.0).is("load.w", load, 1e-3).is("engine.w", 2.0 * load, 2e-3);
    let heat = 160.0 * slip * time / 2.0;
    bench.is("disks.T", 300.0 + heat / 1000.0, 2e-3);
    let report = bench.audit(&["push"]);
    let clutches = ["clutch1", "clutch2"].map(|name| report.account(name).unwrap().heat);
    // What left the clutches as heat arrived in the disks.
    let warmth = 1000.0 * (bench.value("disks.T") - 300.0);
    let lost: f64 = clutches.iter().sum();
    assert!((lost - warmth).abs() < 1e-5 * warmth, "{lost} J against {warmth} J");
}

/// One clutch opens slowly while the other one closes, with losses in the gears.
#[test]
fn power_is_balanced_while_two_clutches_overlap() {
    let sections = shifting(
        300.0,
        100.0,
        [
            "close = {-1, 's'}, open = {0.2, 's'}, fall = {0.3, 's'}",
            "close = {0.25, 's'}, rise = {0.3, 's'}",
        ],
        0.97,
    );
    let mut bench = Bench::new("driveline", &sections);
    for step in 1..=40_u32 {
        bench.to(0.05 * f64::from(step));
        // At every moment: power of the engine = growth of both energies + all heat.
        let supplied = 100.0 * bench.value("engine.w");
        let stored = bench.value("engine.t") * bench.value("engine.w")
            + bench.value("load.t") * bench.value("load.w");
        let heat: f64 = ["clutch1", "clutch2", "gear1", "gear2"]
            .map(|part| bench.value(&format!("{part}.heat")))
            .iter()
            .sum();
        assert!((supplied - stored - heat).abs() < 1e-6 * supplied, "{supplied} {stored} {heat}");
    }
    bench.is("clutch2.surface", 1.0, 0.0);
    bench.is("engine.w", 2.0 * bench.value("load.w"), 1e-6);
    // Speeds alone tell the stored energy. The rest is heat in clutches and gears.
    let kinetic = |j: f64, w: f64| j / 2.0 * w * w;
    let stored = kinetic(0.2, bench.value("engine.w")) + kinetic(50.0, bench.value("load.w"))
        - kinetic(0.2, 300.0)
        - kinetic(50.0, 100.0);
    let report = bench.audit(&["push"]);
    let heat = |name: &str| report.account(name).unwrap().dissipated;
    let supplied = report.account("push").unwrap().supplied;
    let gears = heat("gear1") + heat("gear2");
    let clutches = supplied - stored - gears;
    let warmth = 1000.0 * (bench.value("disks.T") - 300.0);
    assert!((clutches - warmth).abs() < 1e-5 * supplied, "{clutches} J against {warmth} J");
    assert!(warmth > 1000.0 && gears > 100.0, "{warmth} {gears}");
}

#[test]
fn many_shifts_do_not_stall_the_solver() {
    let mut bench = Bench::new(
        "driveline",
        "components
            wave = foundation.signal.sources.sine(amp = 2, frequency = {1, 'Hz'});
            other = foundation.signal.arithmetic.gain(K = -1);
            push = constant_torque(t0 = {50, 'N*m'});
            engine = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {100, 'rad/s'});
            clutch1 = driveline.clutches.disk_clutch;
            clutch2 = driveline.clutches.disk_clutch;
            gear1 = driveline.gears.simple_gear(ratio = 3);
            gear2 = driveline.gears.simple_gear(ratio = 1.5);
            load = inertia(inertia = {5, 'kg*m^2'});
            drag = damper(D = {2, 'N*m*s/rad'});
            frame = reference;
          end
          connections
            connect(wave.y, clutch1.u, other.u);
            connect(other.y, clutch2.u);
            connect(push.C, drag.C, frame.W);
            connect(push.R, engine.I);
            connect(engine.J, clutch1.R, clutch2.R);
            connect(clutch1.C, gear1.S);
            connect(clutch2.C, gear2.S);
            connect(gear1.O, gear2.O, load.I);
            connect(load.J, drag.R);
          end",
    );
    bench.to(50.0);
    let steps = bench.run.statistics().steps;
    // 100 shifts, each with a few events.
    assert!(steps < 60_000, "{steps} steps");
    bench.audit(&["push"]);
}

/// A shaft of 1 kg*m^2 that a brake slows down.
fn braking(brake: &str, signal: &str, speed: f64, torque: f64) -> Bench {
    let port = signal.split(' ').next().unwrap();
    let value = signal.split(' ').nth(1).unwrap();
    Bench::new(
        "driveline",
        &format!(
            "components
                press = foundation.signal.sources.constant(c = {value});
                wheel = inertia(inertia = {{1, 'kg*m^2'}}, w.value = {{{speed}, 'rad/s'}});
                brake = driveline.brakes.{brake};
                push = constant_torque(t0 = {{{torque}, 'N*m'}});
                frame = reference;
              end
              connections
                connect(press.y, brake.{port});
                connect(wheel.J, brake.R, push.R);
                connect(brake.C, push.C, frame.W);
              end"
        ),
    )
}

#[test]
fn a_disk_brake_stops_a_wheel_and_holds_it() {
    // 2 * 0.4 * 10 bar * 20 cm^2 * 0.12 m
    let torque = 192.0;
    let mut bench = braking("disk_brake", "p {10,'bar'}", 200.0, 0.0);
    bench.to(1.0).is("wheel.w", 200.0 - torque, 1e-6).to(1.1).is("wheel.w", 0.0, 0.0);
    account(&bench.audit(&[]), "brake", 0.0, 20_000.0);
    // At rest it holds a tenth more.
    for (push, holds) in [(211.0, true), (-211.0, true), (211.4, false), (-211.4, false)] {
        let mut bench = braking("disk_brake", "p {10,'bar'}", 0.0, push);
        bench.to(1.0);
        let expected = if holds { 0.0 } else { push - f64::signum(push) * torque };
        bench.is("wheel.w", expected, 1e-6);
    }
    let mut bench = braking("disk_brake", "p {-3,'bar'}", 10.0, 0.0);
    bench.to(1.0).is("wheel.w", 10.0, 1e-9);
}

/// If the pads let the wheel turn back by a tiny speed before they hold it, a heavy
/// wheel needs more torque to stop at once than a light pressure gives. It then swung
/// around zero in steps of less than a microsecond.
#[test]
fn a_light_brake_stops_a_heavy_wheel() {
    for inertia in [0.01, 100.0, 1e6] {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    press = foundation.signal.sources.constant(c = {{0.05, 'bar'}});
                    wheel = inertia(inertia = {{{inertia}, 'kg*m^2'}}, w.value = {{10, 'rad/s'}});
                    brake = driveline.brakes.disk_brake;
                    frame = reference;
                  end
                  connections
                    connect(press.y, brake.p);
                    connect(wheel.J, brake.R);
                    connect(brake.C, frame.W);
                  end"
            ),
        );
        // 2 * 0.4 * 0.05 bar * 20 cm^2 * 0.12 m = 0.96 N*m
        let stop = 10.0 * inertia / 0.96;
        within_seconds(&mut bench, 0.75 * stop);
        bench.is("wheel.w", 2.5, 1e-6);
        within_seconds(&mut bench, 3.0 * stop);
        bench.is("wheel.w", 0.0, 0.0).is("brake.surface", 1.0, 0.0);
        account(&bench.audit(&[]), "brake", 0.0, 50.0 * inertia);
    }
}

/// Three loaded clutches in a row open at the same moment and close slowly. The one
/// in the middle has no slip then, and must hold again without a struggle.
#[test]
fn heavy_shafts_can_be_joined_slowly() {
    let clutch = "driveline.clutches.disk_clutch";
    let shaft = "inertia(inertia = {1000, 'kg*m^2'})";
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                before = driveline.controls.clutch_timing(close = {{-1, 's'}}, open = {{1, 's'}},
                  fall = {{1e-13, 's'}});
                after = driveline.controls.clutch_timing(close = {{2, 's'}}, rise = {{0.1, 's'}});
                both = foundation.signal.arithmetic.add;
                push = constant_torque(t0 = {{50, 'N*m'}});
                a = {shaft}; b = {shaft}; c = {shaft}; d = {shaft};
                ab = {clutch}; bc = {clutch}; cd = {clutch};
                frame = reference;
              end
              connections
                connect(before.y, both.u1);
                connect(after.y, both.u2);
                connect(both.y, ab.u, bc.u, cd.u);
                connect(push.C, frame.W);
                connect(push.R, a.I);
                connect(a.J, ab.R);
                connect(ab.C, b.I);
                connect(b.J, bc.R);
                connect(bc.C, c.I);
                connect(c.J, cd.R);
                connect(cd.C, d.I);
              end"
        ),
    );
    within_seconds(&mut bench, 10.0);
    // In the end all four turn with the momentum of 500 N*m*s.
    for shaft in ["a", "b", "c", "d"] {
        bench.is(&format!("{shaft}.w"), 0.125, 1e-8);
    }
    bench.audit(&["push"]);
}

#[test]
fn a_band_brake_is_stronger_in_one_direction() {
    let wrap = 0.12 * 1.5 * std::f64::consts::PI;
    let ahead = 500.0 * 0.1 * (f64::exp(wrap) - 1.0);
    let behind = 500.0 * 0.1 * (1.0 - f64::exp(-wrap));
    let mut bench = braking("band_brake", "F {500,'N'}", 50.0, 0.0);
    bench.to(0.5).is("wheel.w", 50.0 - 0.5 * ahead, 1e-6);
    bench.audit(&[]);
    let mut bench = braking("band_brake", "F {500,'N'}", -50.0, 0.0);
    bench.to(0.5).is("wheel.w", -50.0 + 0.5 * behind, 1e-6);
    bench.audit(&[]);
}

#[test]
fn a_freewheel_without_drag_grips_without_an_impact() {
    let sections = "components
            wave = foundation.signal.sources.sine(amp = {40, 'N*m'}, frequency = {50, 'Hz'});
            push = torque;
            drive = inertia(inertia = {0.01, 'kg*m^2'});
            freewheel = driveline.clutches.freewheel(drag = {0, 'N*m*s/rad'});
            load = inertia(inertia = {0.1, 'kg*m^2'});
            loss = damper(D = {0.1, 'N*m*s/rad'});
            frame = reference;
          end
          connections
            connect(wave.y, push.S);
            connect(push.R, drive.I);
            connect(drive.J, freewheel.R);
            connect(freewheel.C, load.I, loss.R);
            connect(push.C, loss.C, frame.W);
          end";
    for relative_tolerance in [1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8] {
        let settings = Settings { relative_tolerance, ..Settings::default() };
        let mut bench = Bench::with("driveline", sections, settings, &[]);
        // Until the torque turns, both inertias J move together with damping D:
        // J w' + D w = A sin(W t).
        let (j, d, omega, time) = (0.11, 0.1, 100.0 * std::f64::consts::PI, 0.01);
        let moving = j * omega * (1.0 + f64::exp(-d * time / j));
        let speed = 40.0 * moving / ((j * omega).powi(2) + d * d);
        bench.to(time).is("load.w", speed, 0.01 * speed);
        bench.to(2.0);
        let warnings = bench.run.warnings();
        assert!(warnings.is_empty(), "{relative_tolerance}: {}", text(warnings));
    }
}

#[test]
fn a_freewheel_grips_only_in_one_direction() {
    let mut bench = Bench::new(
        "driveline",
        "components
            wave = foundation.signal.sources.pulse_train(high = {4, 'N*m'}, low = {-4, 'N*m'},
              t_width = {2, 's'}, t_period = {4, 's'});
            push = torque;
            drive = inertia(inertia = {0.1, 'kg*m^2'});
            freewheel = driveline.clutches.freewheel(drag = {0.01, 'N*m*s/rad'});
            wheel = inertia(inertia = {0.3, 'kg*m^2'}, w.value = {5, 'rad/s'});
            frame = reference;
          end
          connections
            connect(wave.y, push.S);
            connect(push.C, frame.W);
            connect(push.R, drive.I);
            connect(drive.J, freewheel.R);
            connect(freewheel.C, wheel.I);
          end",
    );
    // With the relative speed w and both torques: w' = 4/0.1 - 0.01 w (1/0.1 + 1/0.3).
    let rate = 0.01 * (10.0 + 1.0 / 0.3);
    let end = 40.0 / rate;
    let time = -f64::ln(end / (end + 5.0)) / rate;
    bench.to(time - 1e-4).is("freewheel.rollers", 0.0, 0.0);
    bench.to(time + 1e-4).is("freewheel.rollers", 1.0, 0.0);
    // The total momentum grows with the torque alone.
    let speed = (0.3 * 5.0 + 4.0 * 1.9) / 0.4;
    bench.to(1.9).is("wheel.w", speed, 1e-6).is("drive.w", speed, 1e-6);
    // Then the drive is pulled back, and the wheel goes on.
    bench.to(3.0);
    assert!(bench.value("drive.w") < 0.0 && bench.value("wheel.w") > 20.0);
    bench.audit(&["push"]);
}
