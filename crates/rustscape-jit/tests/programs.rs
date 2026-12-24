//! Tables, host functions, long programs, limits and invalid input.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use rustscape_compile::native::{Acceleration, Accelerator, Listing, Native, Operand, Step};
use rustscape_ir::{
    BinaryOp, Extrapolation, HostId, Interpolation, Library, Partial, Table, UnaryOp,
};
use rustscape_jit::Jit;

const X: Operand = Operand::Given(0, 0);
const Y: Operand = Operand::Given(0, 1);

fn number(k: usize) -> u32 {
    u32::try_from(k).unwrap()
}

fn listing(steps: Vec<Step>, results: &[Operand]) -> Listing {
    let results: Vec<_> = results.iter().copied().zip(0..).collect();
    let scratch = number(results.len());
    Listing { tables: Vec::new(), steps, results, scratch }
}

fn run(listing: &Listing, given: &[f64]) -> Vec<f64> {
    let native = Jit::new().compile(listing).unwrap();
    let mut memory = vec![f64::NAN; native.room()];
    native.run(&[given], &mut memory, None);
    memory.truncate(listing.results.len());
    memory
}

fn line() -> Table {
    let library = Library::new();
    let (x, y) = ([0.0, 1.0, 3.0], [0.0, 10.0, 0.0]);
    library
        .gridded_table(&[(&x, "1")], (&y, "1"), Interpolation::Linear, Extrapolation::Linear)
        .unwrap()
}

#[test]
fn tables_can_depend_on_each_other() {
    let steps = vec![
        Step::Unary(UnaryOp::Negate, X),
        // 10 * 0.25 = 2.5, on the first piece.
        Step::Lookup(0, Partial::VALUE, vec![Y]),
        // At 2.5 the table falls: 10 - 5 * 1.5 = 2.5.
        Step::Lookup(0, Partial::VALUE, vec![Operand::Step(1)]),
        Step::Binary(BinaryOp::Add, Operand::Step(0), Operand::Step(2)),
        // At -4 + 2.5 it goes on with slope 10.
        Step::Lookup(0, Partial::VALUE, vec![Operand::Step(3)]),
        Step::Lookup(0, Partial([1, 0, 0, 0]), vec![Operand::Constant(2.0)]),
        Step::Inside(0, vec![Operand::Step(3)]),
        Step::Inside(0, vec![Y]),
        Step::Select(Operand::Step(6), X, Operand::Step(5)),
    ];
    let picks = [2, 3, 4, 5, 6, 7, 8].map(Operand::Step);
    let program = Listing { tables: vec![line()], ..listing(steps, &picks) };
    assert_eq!(run(&program, &[4.0, 0.25]), [2.5, -1.5, -15.0, -5.0, 0.0, 1.0, -5.0]);
}

#[test]
fn host_functions_get_their_arguments() {
    let host = HostId::from_index(3);
    let sum = Operand::Step(0);
    let steps = vec![
        Step::Binary(BinaryOp::Add, X, Y),
        Step::Call(host, vec![sum, Operand::Constant(7.0), X, X, X, Y]),
        // The derivative of a square at 5 is 10.
        Step::CallDifference(HostId::from_index(4), 0, vec![sum]),
        Step::Binary(BinaryOp::Multiply, Operand::Step(1), Operand::Constant(2.0)),
    ];
    let program = listing(steps, &[Operand::Step(3), Operand::Step(2)]);
    let native = Jit::new().compile(&program).unwrap();
    let mut memory = vec![0.0; native.room()];
    let function = |id: HostId, arguments: &[f64]| match id.index() {
        3 => {
            assert_eq!(arguments, [5.0, 7.0, 2.0, 2.0, 2.0, 3.0]);
            21.0
        }
        _ => arguments[0] * arguments[0],
    };
    native.run(&[&[2.0, 3.0]], &mut memory, Some(&function));
    assert_eq!(memory[0], 42.0);
    assert!((memory[1] - 10.0).abs() < 1e-8);
    native.run(&[&[2.0, 3.0]], &mut memory, None);
    assert!(memory[0].is_nan() && memory[1].is_nan());
}

#[test]
fn a_panic_in_a_host_function_reaches_the_caller() {
    let steps = vec![
        Step::Unary(UnaryOp::Negate, X),
        Step::Call(HostId::from_index(0), vec![Operand::Step(0)]),
    ];
    let native = Jit::new().compile(&listing(steps, &[Operand::Step(1)])).unwrap();
    let mut memory = vec![0.0; native.room()];
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        native.run(&[&[1.0]], &mut memory, Some(&|_, _| std::panic::resume_unwind(Box::new(5))));
    }));
    assert_eq!(result.unwrap_err().downcast_ref(), Some(&5));
}

#[test]
fn given_numbers_and_repeated_steps_can_be_results() {
    let steps = vec![Step::Binary(BinaryOp::Less, X, Y)];
    let results = [X, Operand::Step(0), Operand::Constant(-0.0), Operand::Step(0), Y];
    assert_eq!(run(&listing(steps, &results), &[1.0, 2.0]), [1.0, 1.0, 0.0, 1.0, 2.0]);
    assert_eq!(run(&listing(Vec::new(), &[Y, X]), &[1.0, 2.0]), [2.0, 1.0]);
    assert_eq!(run(&listing(Vec::new(), &[]), &[]), [0.0; 0]);
}

/// The same for a step that native code does not compute itself.
#[test]
fn values_of_tables_can_be_wanted_several_times() {
    let steps = vec![
        Step::Lookup(0, Partial::VALUE, vec![X]),
        Step::Binary(BinaryOp::Add, Operand::Step(0), Y),
    ];
    let results = [0, 0, 1, 0].map(Operand::Step);
    let program = Listing { tables: vec![line()], ..listing(steps, &results) };
    assert_eq!(run(&program, &[0.5, 1.0]), [5.0, 5.0, 6.0, 5.0]);
}

/// A long recursion that uses the value before and one from half as far, so that
/// values pass from one native function to later ones.
#[test]
fn long_programs_are_divided() {
    const COUNT: usize = 5000;
    let given = [0.3, 0.4];
    let mut steps = Vec::new();
    let mut expected: Vec<f64> = Vec::new();
    for k in 0..COUNT {
        let (a, b) = if k < 2 {
            ((X, given[0]), (Y, given[1]))
        } else {
            let old = |k: usize| (Operand::Step(number(k)), expected[k]);
            (old(k - 1), old(k / 2))
        };
        steps.push(if k % 2 == 0 {
            Step::Binary(BinaryOp::Subtract, a.0, b.0)
        } else {
            Step::Binary(BinaryOp::Add, a.0, Operand::Constant(0.25))
        });
        expected.push(if k % 2 == 0 { a.1 - b.1 } else { a.1 + 0.25 });
    }
    let picks = [0, 1, 999, 1000, 1001, 2500, COUNT - 1];
    let results = picks.map(|k| Operand::Step(number(k)));
    assert_eq!(run(&listing(steps, &results), &given), picks.map(|k| expected[k]));
}

#[test]
fn invalid_programs_are_refused() {
    let negate = |operand| vec![Step::Unary(UnaryOp::Negate, operand)];
    let lookup = |table, count| vec![Step::Lookup(table, Partial::VALUE, vec![X; count])];
    let far = u32::MAX;
    let step = Operand::Step(0);
    let host = HostId::from_index(0);
    for (steps, results) in [
        (negate(Operand::Step(0)), vec![]),
        (negate(Operand::Step(1)), vec![]),
        (negate(Operand::Place(far)), vec![step]),
        (negate(Operand::Given(0, far)), vec![step]),
        (negate(Operand::Given(4, 0)), vec![step]),
        (negate(X), vec![Operand::Step(1)]),
        (lookup(1, 1), vec![step]),
        (lookup(0, 5), vec![step]),
        (vec![Step::CallDifference(host, 1, vec![X])], vec![step]),
    ] {
        let program = Listing { tables: vec![line()], ..listing(steps, &results) };
        let error = Jit::new().compile(&program).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("no-native-program"), "{program:?}");
    }
    let mut program = listing(negate(X), &[step]);
    program.scratch = far;
    assert!(Jit::new().compile(&program).is_err());
    program.scratch = 1;
    program.results[0].1 = far;
    assert!(Jit::new().compile(&program).is_err());
}

/// Otherwise the result would depend on the order of the steps.
#[test]
fn places_with_two_purposes_are_refused() {
    let place = Operand::Place;
    let step = |k| Operand::Step(k);
    let steps = vec![
        Step::Unary(UnaryOp::Negate, place(0)),
        Step::Lookup(0, Partial::VALUE, vec![step(0)]),
        Step::Binary(BinaryOp::Add, step(1), place(0)),
    ];
    let program = |results: &[(Operand, u32)], scratch| Listing {
        tables: vec![line()],
        steps: steps.clone(),
        results: results.to_vec(),
        scratch,
    };
    assert!(Jit::new().compile(&program(&[(step(2), 1), (step(1), 2)], 3)).is_ok());
    for wrong in [
        // Two results at one place.
        program(&[(step(2), 1), (step(1), 1)], 3),
        // A result where a step reads.
        program(&[(step(1), 0), (step(2), 1)], 3),
        // A result that takes the place of another one as its value.
        program(&[(step(2), 1), (place(1), 2)], 3),
        // Results and values that are read among the intermediate ones.
        program(&[(step(2), 1)], 1),
        program(&[], 0),
    ] {
        let error = Jit::new().compile(&wrong).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("no-native-program"), "{wrong:?}");
        assert!(error.message.contains("for two purposes"), "{}", error.message);
    }
}

/// A program that reads the wrong table still only gives no number.
#[test]
fn a_wrong_number_of_coordinates_gives_no_number() {
    let steps = vec![Step::Lookup(0, Partial::VALUE, vec![X, Y])];
    let program = Listing { tables: vec![line()], ..listing(steps, &[Operand::Step(0)]) };
    assert!(run(&program, &[1.0, 1.0])[0].is_nan());
}

fn small() -> (Listing, Arc<dyn Native>) {
    let steps = vec![Step::Binary(BinaryOp::Add, X, Operand::Given(1, 2))];
    let program = listing(steps, &[Operand::Step(0)]);
    let native = Jit::new().compile(&program).unwrap();
    (program, native)
}

#[test]
#[should_panic(expected = "a list is too short")]
fn short_given_lists_are_noticed() {
    small().1.run(&[&[1.0], &[1.0, 2.0]], &mut [0.0; 4], None);
}

#[test]
#[should_panic(expected = "a list is too short")]
fn missing_given_lists_are_noticed() {
    small().1.run(&[&[1.0]], &mut [0.0; 4], None);
}

#[test]
#[should_panic(expected = "a list is too short")]
fn a_short_memory_is_noticed() {
    small().1.run(&[&[1.0], &[1.0; 3]], &mut [], None);
}

#[test]
fn the_memory_limit_holds_and_memory_is_returned() {
    let (program, native) = small();
    let page = native.cost().bytes;
    assert!(page >= 4096 && page.is_power_of_two(), "{page}");
    let jit = Jit::new().with_limit(2 * page + 1);
    let mut account = Acceleration::default();
    let first = account.translate(&jit, &program);
    let second = account.translate(&jit.clone(), &program);
    assert!(first.is_some() && second.is_some());
    assert_eq!(jit.used(), 2 * page);
    for _ in 0..3 {
        assert!(account.translate(&jit, &program).is_none());
    }
    assert_eq!((account.programs, account.refused, account.cost.bytes), (2, 3, 2 * page));
    assert_eq!(account.notes.len(), 1);
    assert_eq!(account.notes[0].code.as_deref(), Some("native-code-limit"));
    drop(first);
    assert_eq!(jit.used(), page);
    assert!(jit.compile(&program).is_ok());
    drop(second);
    assert_eq!(jit.used(), 0);
}

#[test]
fn code_runs_on_many_threads() {
    let (_, native) = small();
    std::thread::scope(|scope| {
        for thread in 0..4_u8 {
            let native = Arc::clone(&native);
            scope.spawn(move || {
                let x = f64::from(thread);
                let mut memory = [0.0; 1];
                for _ in 0..1000 {
                    native.run(&[&[x], &[0.0, 0.0, 0.5]], &mut memory, None);
                    assert_eq!(memory[0], x + 0.5);
                }
            });
        }
    });
}

/// Prints the time to translate a very large program:
/// `cargo test -p rustscape-jit --release --test programs -- --ignored --nocapture`.
#[test]
#[ignore = "takes long and is only a measurement"]
fn a_million_steps() {
    let steps = (0..1_000_000_u32).map(|k| match k {
        0 | 1 => Step::Unary(UnaryOp::Negate, X),
        k if k % 3 == 0 => Step::Binary(BinaryOp::Add, Operand::Step(k - 1), Operand::Step(k / 2)),
        k => Step::Binary(BinaryOp::Multiply, Operand::Step(k - 2), Operand::Given(0, k % 2)),
    });
    let program = listing(steps.collect(), &[Operand::Step(999_999)]);
    println!("{:?}", Jit::new().compile(&program).unwrap().cost());
}
