//! The first program of `docs/language/mixed-signal.md`.

use rustscape::session::{MixedOptions, Options, Project};

#[test]
fn the_example_of_the_page_oscillates_with_the_period_from_the_circuit() {
    let page = include_str!("../../../../docs/language/mixed-signal.md");
    let program = page.split("```").nth(1).unwrap().strip_prefix("verilog\n").unwrap();
    let directory = crate::common::Directory::new();
    let project = Project::open(directory.write("top.vams", program)).unwrap();
    let model = project.mixed(None, &[], &MixedOptions::default()).unwrap();
    let mut run = model.simulate(&Options::until(5e-6)).unwrap();
    let item = run.digital().unwrap().find("top.u.q").unwrap();
    run.record(&[item]);
    run.advance_to(5e-6).unwrap();
    #[expect(clippy::cast_precision_loss, reason = "femtoseconds do not matter")]
    let times: Vec<f64> = run.take_moments().iter().map(|own| own.time as f64 * 1e-15).collect();
    // Up at 10 ns, to 3 V after ln(5 / 2) us, and then ln(3 / 2) us each way:
    // from 3 V to 2 V towards 0 V, and from 2 V to 3 V towards 5 V.
    let edges: Vec<f64> = times.into_iter().filter(|time| *time > 0.0).collect();
    assert_eq!(edges.len(), 12, "{edges:?}");
    for (index, time) in edges.iter().enumerate().skip(1) {
        let steps = f64::from(u32::try_from(index - 1).unwrap());
        let expected = 1e-8 + 1e-6 * (2.5_f64.ln() + steps * 1.5_f64.ln());
        // The default tolerance of `cross` makes each edge a little late.
        assert!((time - expected).abs() < 1e-9, "{index}: {time} instead of {expected}");
    }
}
