//! Parameter studies.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

use common::{experiment, motor, near, q, single, text};
use rustscape_analysis::{
    Completion, Design, Distribution, MOST_SAMPLES, Sample, Stop, SweepOptions, in_parallel,
    linearise, sweep, sweep_with,
};
use rustscape_ir::{HostError, Model, Priority, UnaryOp};
use rustscape_solve::{Simulator, Start, interruptible};

fn threads(threads: usize) -> SweepOptions {
    SweepOptions { threads, ..SweepOptions::default() }
}

/// `T x' = u - x` from zero.
fn lag() -> Model {
    single(|c| {
        let u = c.input("u", "1", 1.0)?;
        let time = c.parameter("T", 1.0, "s")?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(time * x.der(), u - &x)
    })
}

#[test]
fn a_grid_covers_all_combinations_in_order() {
    let base = experiment(&lag(), &["T"]).until(1.0);
    let design = Design::grid(&[("T", &[0.5, 1.0, 2.0]), ("u", &[1.0, -3.0])]);
    assert_eq!((design.len(), design.sample(6)), (6, None));
    let read = |run: &Simulator| run.value("x").unwrap();
    let samples = sweep(&base, &design, &threads(3), read).unwrap();
    let mut expected = Vec::new();
    for time in [0.5, 1.0, 2.0] {
        for u in [1.0, -3.0] {
            expected.push((time, u));
        }
    }
    assert_eq!(samples.len(), 6);
    for (k, (sample, (time, u))) in samples.iter().zip(expected).enumerate() {
        assert_eq!(sample.index, k);
        assert_eq!(sample.values, [("T".to_owned(), time), ("u".to_owned(), u)]);
        let wanted = u * (1.0 - (-1.0 / time).exp());
        near(*sample.done().unwrap(), wanted, 1e-5);
    }
}

#[test]
fn random_studies_do_not_depend_on_the_number_of_threads() {
    let base = experiment(&motor(), &["load"]).until(0.05).with("u", 6.0);
    let study = |seed: u64, count: usize, options: &SweepOptions| {
        let parameters = [
            ("load", Distribution::normal(0.02, 0.01).within(0.0, 0.05)),
            ("u", Distribution::log_normal(6.0, 0.2)),
        ];
        let design = Design::random(seed, count, &parameters);
        let read = |run: &Simulator| [run.value("w").unwrap(), run.value("i").unwrap()];
        sweep(&base, &design, options, read).unwrap()
    };
    let one = study(42, 40, &threads(1));
    for count in [2, 5, 16] {
        assert_eq!(one, study(42, 40, &threads(count)));
    }
    // More samples do not change the first ones; another seed changes all.
    assert_eq!(one[..], study(42, 60, &threads(0))[..40]);
    assert!(one.iter().zip(&study(43, 40, &threads(0))).all(|(a, b)| a.values != b.values));
}

/// The start has no solution if `p` is negative.
fn fragile() -> Model {
    single(|c| {
        let p = c.parameter("p", 1.0, "1")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 0.0, Priority::High)?;
        c.initial(&y, 1.0, Priority::Low)?;
        c.equation(y.apply(UnaryOp::Exp), p)?;
        c.equation(q(1.0, "s") * x.der(), y)
    })
}

#[test]
fn a_failed_sample_does_not_stop_the_others() {
    let base = experiment(&fragile(), &["p"]).until(1.0);
    let design = Design::list(&["p"], vec![vec![1.0], vec![-2.0], vec![3.0], vec![f64::NAN]]);
    let read = |run: &Simulator| run.value("x").unwrap();
    let samples = sweep(&base, &design, &threads(2), read).unwrap();
    near(*samples[2].done().unwrap(), 3.0_f64.ln(), 1e-6);
    assert!(samples[0].done().is_some());
    let Completion::Failed(reasons) = &samples[1].result else { panic!("{}", samples[1]) };
    assert!(text(reasons).contains("no consistent values"), "{}", text(reasons));
    let message = samples[1].to_string();
    assert!(message.starts_with("sample 1 with p = -2 failed"), "{message}");
    assert!(matches!(&samples[3].result, Completion::Failed(_)));
    // Neither does a measurement that panics.
    let samples = sweep(&base, &Design::grid(&[("p", &[1.0, 2.0])]), &threads(1), |run| {
        assert!(run.parameter("p") != Some(1.0), "a mistake of the caller");
    });
    let samples = samples.unwrap();
    assert!(text_of(&samples[0]).contains("panicked") && samples[1].done().is_some());
}

fn text_of<T>(sample: &Sample<T>) -> String {
    sample.to_string()
}

#[test]
fn progress_is_reported_and_a_study_can_be_stopped() {
    let base = experiment(&lag(), &["T"]).until(1.0);
    let times: Vec<f64> = (1..=50).map(f64::from).collect();
    let design = Design::grid(&[("T", &times)]);
    let (stop, seen) = (Stop::default(), Arc::new(Mutex::new(Vec::new())));
    let options = SweepOptions {
        threads: 4,
        stop: stop.clone(),
        progress: Some({
            let (stop, seen) = (stop.clone(), Arc::clone(&seen));
            Arc::new(move |done, total| {
                seen.lock().unwrap().push((done, total));
                if done == 10 {
                    stop.stop();
                }
            })
        }),
    };
    let samples = sweep(&base, &design, &options, Simulator::time).unwrap();
    let done = samples.iter().filter(|sample| sample.done().is_some()).count();
    let cancelled = samples.iter().filter(|s| s.result == Completion::Cancelled).count();
    assert!((10..=14).contains(&done), "{done}");
    assert_eq!((samples.len(), done + cancelled), (50, 50));
    assert!(samples.iter().all(|sample| sample.done().is_none_or(|time| *time == 1.0)));
    let seen = seen.lock().unwrap();
    assert!(seen.iter().enumerate().all(|(k, pair)| *pair == (k + 1, 50)));
    assert!(stop.is_stopped());
}

#[test]
fn a_long_run_ends_soon_after_a_stop() {
    let base = experiment(&lag(), &["T"]).until(1e9);
    let stop = Stop::default();
    let options = SweepOptions { stop: stop.clone(), ..threads(2) };
    let mut settings = base.settings.clone();
    settings.max_step = Some(1e-3);
    let base = base.with_settings(settings);
    let samples = std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            stop.stop();
        });
        sweep(&base, &Design::grid(&[("T", &[1.0, 2.0, 3.0])]), &options, |_| ()).unwrap()
    });
    assert!(samples.iter().all(|sample| sample.result == Completion::Cancelled));
}

/// The thread of the caller has a short sample and then waits for a long one.
#[test]
fn an_interrupted_study_ends_soon() {
    let mut base = experiment(&lag(), &["T"]).until(1e9);
    base.settings.max_step = Some(1e-3);
    for count in [1, 2] {
        let (caller, barrier) = (std::thread::current().id(), Barrier::new(count));
        let begin = Instant::now();
        let check = move || {
            let late = begin.elapsed() > Duration::from_millis(50);
            if late { Err(HostError::new("enough", ())) } else { Ok(()) }
        };
        let design = Design::grid(&[("T", &[1.0, 2.0, 3.0, 4.0][..2 * count])]);
        let samples = interruptible(check, || {
            sweep_with(&base, &design, &threads(count), |run| {
                if run.parameter("T").is_some_and(|time| time <= 2.0) {
                    barrier.wait();
                }
                let is_short = count == 2 && std::thread::current().id() == caller;
                run.advance(if is_short { 1.0 } else { 1e9 })
            })
        });
        let samples = samples.unwrap();
        assert!(begin.elapsed() < Duration::from_secs(20), "{:?}", begin.elapsed());
        // With one thread the second sample was not begun, with two the long one ended.
        assert!(samples.iter().any(|sample| sample.result == Completion::Cancelled));
    }
}

#[test]
fn stopping_a_study_ends_studies_within_it() {
    let base = experiment(&lag(), &["T"]).until(1e9);
    let design = Design::grid(&[("T", &[1.0, 2.0])]);
    for count in [1, 2] {
        let (outer, begin) = (threads(count), Instant::now());
        let stop = outer.stop.clone();
        let samples = std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                stop.stop();
            });
            // These have a stop of their own.
            sweep_with(&base, &design, &outer, |_| {
                sweep_with(&base, &design, &threads(2), |run| {
                    // Without the stop, this goes on for much longer.
                    while begin.elapsed() < Duration::from_secs(20) {
                        run.advance(run.time() + 1.0)?;
                    }
                    Ok(())
                })
            })
        });
        assert!(begin.elapsed() < Duration::from_secs(10), "{:?}", begin.elapsed());
        assert!(samples.unwrap().iter().all(|own| own.result == Completion::Cancelled));
    }
}

#[test]
fn linear_models_can_be_studied() {
    let base = experiment(&lag(), &["T"]);
    let design = Design::grid(&[("T", &[0.5, 4.0])]);
    let samples = sweep_with(&base, &design, &threads(2), |run| {
        run.start(&Start::Steady)?;
        linearise(run, &["u"], &["x"])?.poles()
    });
    let poles: Vec<f64> =
        samples.unwrap().iter().map(|sample| sample.done().unwrap()[0].re).collect();
    assert_eq!(poles, [-2.0, -0.25]);
}

#[test]
fn designs_that_make_no_sense_are_refused() {
    let base = experiment(&lag(), &[]).until(1.0);
    let refused = |design: &Design| text(&sweep(&base, design, &threads(1), |_| ()).unwrap_err());
    let message = refused(&Design::grid(&[("T", &[1.0]), ("w", &[1.0])]));
    assert!(message.contains("list it in the compiler options"), "{message}");
    assert!(message.contains("`w` is neither"), "{message}");
    let message = refused(&Design::list(&["u"], vec![vec![1.0], vec![1.0, 2.0]]));
    assert!(message.contains("sample 1 has 2 values instead of 1"), "{message}");
    let message = refused(&Design::random(1, 5, &[("u", Distribution::uniform(1.0, 0.0))]));
    assert!(message.contains("distribution of `u`"), "{message}");
    let message = refused(&Design::list(&["u", "u"], Vec::new()));
    assert!(message.contains("more than once"), "{message}");
    let many = Design::random(1, MOST_SAMPLES + 1, &[("u", Distribution::uniform(0.0, 1.0))]);
    // Without the limit, this would soon end with a list of cancelled samples.
    let options = threads(1);
    options.stop.stop();
    let errors = sweep(&base, &many, &options, |_| ()).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("invalid-argument"));
    assert!(text(&errors).contains("at most 1000000 samples, not 1000001"));
    let base = base.until(f64::NAN);
    let none = Design::list(&[], vec![]);
    assert!(sweep(&base, &none, &threads(1), |_| ()).is_err());
    let base = base.until(0.0);
    assert_eq!(sweep(&base, &none, &threads(1), |_| ()).unwrap(), []);
    let huge = vec![0.0; 1 << 20];
    let axis = |name| (name, &huge[..]);
    assert_eq!(Design::grid(&[axis("a"), axis("b"), axis("c"), axis("d")]).len(), usize::MAX);
}

#[test]
fn very_many_threads_are_not_started() {
    let base = experiment(&lag(), &["T"]).until(0.5);
    let running = Arc::new(Mutex::new(std::collections::HashSet::new()));
    let times: Vec<f64> = (1..=2000).map(f64::from).collect();
    let samples = sweep(&base, &Design::grid(&[("T", &times)]), &threads(usize::MAX), |_| {
        running.lock().unwrap().insert(std::thread::current().id());
    });
    assert!(samples.unwrap().iter().all(|sample| sample.done().is_some()));
    assert!(running.lock().unwrap().len() <= rustscape_analysis::MOST_THREADS);
}

#[test]
fn other_work_uses_the_same_threads() {
    let told = Arc::new(Mutex::new(Vec::new()));
    let list = Arc::clone(&told);
    let progress = move |done, all| list.lock().unwrap().push((done, all));
    let options = SweepOptions { threads: 3, progress: Some(Arc::new(progress)), ..threads(3) };
    let mut found = in_parallel(20, &options, |number, thread| Some((number, thread)));
    found.sort_unstable();
    assert!(found.iter().map(|own| own.0).eq(0..20));
    assert!(found.iter().all(|own| own.1 < 3));
    assert!(told.lock().unwrap().iter().copied().eq((1..=20).map(|done| (done, 20))));

    // `None` ends the work of a thread.
    let few = in_parallel(20, &threads(1), |number, _| (number < 4).then_some(number));
    assert_eq!(few, [0, 1, 2, 3]);
    assert_eq!(in_parallel(0, &threads(0), |number, _| Some(number)), [] as [usize; 0]);
}
