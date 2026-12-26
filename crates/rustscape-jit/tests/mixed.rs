//! Programs in which native steps, tables and host functions alternate, and runs
//! in which only some programs are native.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use proptest::prelude::*;
use rustscape_compile::native::{Accelerator, Listing, Operand, Step};
use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Draw, Expr, Extrapolation, HostError, HostId, Interpolation, Law,
    Library, Number, Partial, Priority, Table, UnaryOp,
};
use rustscape_jit::Jit;
use rustscape_lang::model::Project;
use rustscape_realtime::{Initial, SplitSettings, Stepper, prepare, prepare_split};
use rustscape_solve::{Settings, Simulator};

const VALUES: [f64; 14] = [
    0.0,
    -0.0,
    1.0,
    -1.5,
    0.3,
    2.5,
    700.0,
    1e-310,
    -5e-324,
    1e200,
    f64::MAX,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

const UNARY: [UnaryOp; 10] = [
    UnaryOp::Quiet,
    UnaryOp::Negate,
    UnaryOp::Not,
    UnaryOp::Abs,
    UnaryOp::Sign,
    UnaryOp::Floor,
    UnaryOp::Sqrt,
    UnaryOp::Exp,
    UnaryOp::Sin,
    UnaryOp::Tanh,
];

const BINARY: [BinaryOp; 12] = [
    BinaryOp::Add,
    BinaryOp::Subtract,
    BinaryOp::Multiply,
    BinaryOp::Divide,
    BinaryOp::Atan2,
    BinaryOp::Minimum,
    BinaryOp::Maximum,
    BinaryOp::Modulo,
    BinaryOp::Less,
    BinaryOp::NotEqual,
    BinaryOp::And,
    BinaryOp::Or,
];

/// Numbers in each given list, and places that a program only reads.
const LENGTH: u32 = 5;

fn table() -> Table {
    let library = Library::new();
    let (x, y) = ([-1.0, 0.0, 1.0, 3.0], [2.0, 0.0, 10.0, 0.0]);
    let (kind, outside) = (Interpolation::Linear, Extrapolation::Nearest);
    library.gridded_table(&[(&x, "1")], (&y, "1"), kind, outside).unwrap()
}

fn host(id: HostId, arguments: &[f64]) -> f64 {
    arguments.iter().fold(f64::from(u8::try_from(id.index()).unwrap()), |sum, x| 0.5 * sum - x)
}

/// What the bytecode does for a step.
fn reference(step: &Step, tables: &[Table], get: impl Fn(&Operand) -> f64) -> f64 {
    let all = |list: &[Operand]| list.iter().map(&get).collect::<Vec<f64>>();
    match step {
        Step::Unary(op, a) => get(a).unary(*op),
        Step::Binary(op, a, b) => get(a).binary(*op, get(b)),
        Step::Select(c, a, b) => get(if get(c) == 0.0 { b } else { a }),
        Step::Lookup(table, partial, point) => {
            tables[*table as usize].evaluate(*partial, &all(point))
        }
        Step::Inside(table, point) => f64::from(tables[*table as usize].contains(&all(point))),
        Step::Call(id, list) => host(*id, &all(list)),
        Step::Draw(draw, list) => draw.evaluate(&all(list)),
        Step::CallDifference(..) => panic!("not used here"),
    }
}

type Raw = (u8, u32, [(u8, u32); 3]);

/// Steps that refer to earlier ones, near and far, to three given lists and to
/// places.
fn steps(raw: &[Raw]) -> Vec<Step> {
    let one = |(index, (kind, which, operands)): (u32, &Raw)| {
        let [a, b, c] = operands.map(|(kind, k)| match kind {
            0 => Operand::Constant(VALUES[k as usize % VALUES.len()]),
            1..=3 => Operand::Given(u32::from(kind) - 1, k % LENGTH),
            4 => Operand::Place(k % LENGTH),
            _ if index == 0 => Operand::Place(0),
            5..=8 => Operand::Step(index - 1 - k % index.min(6)),
            _ => Operand::Step(k % index),
        });
        let (k, which) = (*which, *which as usize);
        match kind {
            0..=3 => Step::Unary(UNARY[which % UNARY.len()], a),
            4..=9 => Step::Binary(BINARY[which % BINARY.len()], a, b),
            10 | 11 => Step::Select(a, b, c),
            12 => Step::Lookup(0, Partial([u8::from(which % 2 == 1), 0, 0, 0]), vec![a]),
            13 => Step::Inside(0, vec![a]),
            14 => {
                let draw = Draw { law: Law::Uniform, seed: which % 2 == 1 };
                Step::Draw(draw, vec![a, b, c])
            }
            _ => Step::Call(HostId::from_index(k % 3), vec![a, b, c]),
        }
    };
    (0..).zip(raw).map(one).collect()
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn check(raw: &[Raw], given: &[Vec<f64>], picks: &[(u8, u32)]) {
    let steps = steps(raw);
    let count = u32::try_from(steps.len()).unwrap();
    // Results begin after the places that are read.
    let results: Vec<_> = picks
        .iter()
        .zip(LENGTH..)
        .map(|((kind, k), place)| match kind {
            0 => (Operand::Given(1, k % LENGTH), place),
            1 => (Operand::Place(k % LENGTH), place),
            2 => (Operand::Constant(-0.0), place),
            _ => (Operand::Step(k % count), place),
        })
        .collect();
    let scratch = LENGTH + u32::try_from(results.len()).unwrap();
    let listing = Listing { tables: vec![table()], steps, results, scratch };
    let mut values: Vec<f64> = Vec::new();
    let get = |values: &[f64], operand: &Operand| match *operand {
        Operand::Given(list, k) => given[list as usize][k as usize],
        Operand::Place(k) => given[3][k as usize],
        Operand::Constant(value) => value,
        Operand::Step(k) => values[k as usize],
    };
    for step in &listing.steps {
        let value = reference(step, &listing.tables, |operand| get(&values, operand));
        values.push(value);
    }
    let native = Jit::new().compile(&listing).unwrap();
    assert!(native.room() <= (scratch + count) as usize, "more room than allowed");
    let mut memory = given[3].clone();
    memory.resize(native.room().max(scratch as usize), f64::NAN);
    let lists = [&given[0][..], &given[1][..], &given[2][..]];
    // The second run finds what the first one left.
    for _ in 0..2 {
        native.run(&lists, &mut memory, Some(&host));
        for (operand, place) in &listing.results {
            let (found, expected) = (memory[*place as usize], get(&values, operand));
            assert!(same(found, expected), "{operand:?} is {found:e} instead of {expected:e}");
        }
        assert!(memory.iter().zip(&given[3]).all(|(a, b)| same(*a, *b)), "a place was changed");
    }
}

fn any_number() -> impl Strategy<Value = f64> {
    prop_oneof![
        any::<u64>().prop_map(f64::from_bits),
        -5.0..5.0_f64,
        prop::sample::select(VALUES.to_vec()),
    ]
}

fn any_raw(kinds: u8, count: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Raw>> {
    let operand = || (0..10_u8, any::<u32>());
    let one = (0..kinds, any::<u32>(), [operand(), operand(), operand()]);
    prop::collection::vec(one, count)
}

fn any_given() -> impl Strategy<Value = Vec<Vec<f64>>> {
    prop::collection::vec(prop::collection::vec(any_number(), LENGTH as usize), 4)
}

fn any_picks() -> impl Strategy<Value = Vec<(u8, u32)>> {
    prop::collection::vec((0..12_u8, any::<u32>()), 1..12)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn native_steps_tables_and_host_functions_alternate(
        raw in any_raw(16, 1..150), given in any_given(), picks in any_picks(),
    ) {
        check(&raw, &given, &picks);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// Longer than one native function.
    #[test]
    fn long_mixed_programs_agree(
        raw in any_raw(13, 2500..4000), given in any_given(), picks in any_picks(),
    ) {
        check(&raw, &given, &picks);
    }
}

/// Many programs of one translator run on many threads, which give them up in
/// different orders.
#[test]
fn programs_can_be_shared_and_given_up_in_any_order() {
    let jit = Jit::new();
    let make = |k: u32| {
        let steps = vec![
            Step::Binary(BinaryOp::Add, Operand::Given(0, 0), Operand::Constant(f64::from(k))),
            Step::Unary(UnaryOp::Exp, Operand::Step(0)),
        ];
        let results = vec![(Operand::Step(1), 0)];
        jit.compile(&Listing { tables: Vec::new(), steps, results, scratch: 1 }).unwrap()
    };
    let programs: Vec<_> = (0..24).map(make).collect();
    std::thread::scope(|scope| {
        for thread in 0..6_usize {
            let mut own: Vec<_> = (0..).zip(programs.iter().cloned()).collect();
            let make = &make;
            scope.spawn(move || {
                while !own.is_empty() {
                    for (k, native) in &own {
                        let mut memory = [0.0; 1];
                        native.run(&[&[0.25]], &mut memory, None);
                        let exact = (0.25 + f64::from(*k)).unary(UnaryOp::Exp);
                        assert_eq!(memory[0].to_bits(), exact.to_bits());
                    }
                    own.swap_remove((thread * 7 + own.len() * 5) % own.len());
                    drop(make(99));
                }
            });
        }
        drop(programs);
    });
    assert_eq!(jit.used(), 0);
}

const SWITCHED: &str = "
component switched
  parameters
    rate = 2;
    goal = 1.5;
  end
  variables
    x = {value = 0, priority = priority.high};
    y = {value = 1, priority = priority.high};
  end
  equations
    if x > 1
      {1, 's'}*der(x) == rate*(goal - x)*(2 + sin(y));
    else
      {1, 's'}*der(x) == rate*(goal - x);
    end
    {1, 's'}*der(y) == goal - y^3 + tanh(x);
  end
end";

fn switched() -> Arc<CompiledModel> {
    let model = Project::new().source("switched.scape", SWITCHED).model("switched", &[]).unwrap();
    let adjustable = vec!["rate".to_owned(), "goal".to_owned()];
    Arc::new(compile(&model, &Options { adjustable, ..Options::default() }).unwrap())
}

/// Native and other programs work on the same numbers, whichever of them there
/// was no memory for, also after parameters changed.
#[test]
fn any_part_of_a_run_can_be_native() {
    let model = switched();
    let settings = rustscape_realtime::Settings::new(1e-2);
    let plan = Arc::new(prepare(&model, &settings, &Initial::default()).unwrap());
    let split = prepare_split(&model, &settings, &Initial::default(), &SplitSettings::default());
    let split = Arc::new(split.unwrap());
    for reference in [Stepper::new(plan), Stepper::split(split)] {
        let everything = Jit::new();
        let all = reference.clone().accelerate(&everything);
        assert!(all.programs >= 3 && all.refused == 0, "{all:?}");
        let page = all.cost.bytes / all.programs;
        for programs in 0..=all.programs {
            let (mut slow, mut fast) = (reference.clone(), reference.clone());
            let account = fast.accelerate(&Jit::new().with_limit(programs * page));
            assert_eq!((account.programs, account.refused), (programs, all.programs - programs));
            for step in 0..300 {
                if step == 100 {
                    for run in [&mut slow, &mut fast] {
                        run.set_parameter("goal", 0.5).unwrap();
                        run.set_parameter("rate", 7.0).unwrap();
                    }
                }
                assert_eq!(slow.step().flags, fast.step().flags);
                for (a, b) in slow.values().iter().zip(fast.values()) {
                    assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs()), "{a} and {b} in {step}");
                }
            }
            assert_eq!(slow.work(), fast.work());
        }
    }
}

fn simulator(model: &Arc<CompiledModel>, jit: Option<&Jit>) -> Simulator {
    let mut run = Simulator::new(Arc::clone(model), Settings::default()).unwrap();
    if let Some(jit) = jit {
        run.set_accelerator(Arc::new(jit.clone()));
    }
    run
}

/// Parameters and saved states work as without native code.
#[test]
fn parameters_and_saved_states_reach_native_code() {
    let model = switched();
    let end = |jit: Option<&Jit>, other: Option<&Jit>| {
        let mut run = simulator(&model, jit);
        run.advance(1.0).unwrap();
        run.set_parameter("goal", 0.2).unwrap();
        run.advance(2.0).unwrap();
        let mut next = simulator(&model, other);
        next.restore(&run.snapshot()).unwrap();
        next.set_parameter("rate", 0.7).unwrap();
        next.advance(4.0).unwrap();
        ["x", "y"].map(|name| next.value(name).unwrap())
    };
    let jit = Jit::new();
    let expected = end(None, None);
    for (first, second) in [(None, Some(&jit)), (Some(&jit), None), (Some(&jit), Some(&jit))] {
        for (a, b) in expected.iter().zip(end(first, second)) {
            assert!((a - b).abs() < 1e-5, "{a} and {b}");
        }
    }
    assert_eq!(jit.used(), 0);
}

/// Setting the accelerator again replaces the old programs, their memory and
/// what was said about them.
#[test]
fn an_accelerator_can_be_replaced() {
    let model = switched();
    let nothing = Jit::new().with_limit(0);
    let mut run = simulator(&model, Some(&nothing));
    run.advance(0.5).unwrap();
    assert!(run.warnings().iter().any(|note| note.code.as_deref() == Some("native-code-limit")));
    let jit = Jit::new();
    run.set_accelerator(Arc::new(jit.clone()));
    assert_eq!(run.acceleration().refused, 0);
    assert_eq!(run.warnings(), &[], "everything is native now");
    // There is exactly enough memory for the programs of one translation.
    let used = jit.used();
    let tight = Jit::new().with_limit(used);
    for _ in 0..3 {
        run.set_accelerator(Arc::new(tight.clone()));
        assert_eq!((run.acceleration().refused, tight.used()), (0, used));
    }
    run.advance(1.0).unwrap();
}

/// x' = -x^2 from 1 is 1 / (1 + t). The square comes from the host program.
#[test]
fn host_functions_of_a_model_reach_native_code() {
    let mut library = Library::new();
    let square = library.add_host_function("square", &["1"], "1", &[None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "Test");
    let x = c.variable("x", "1").unwrap();
    c.initial(&x, 1.0, Priority::High).unwrap();
    let second = Expr::quantity(1.0, "s");
    c.equation(x.der() * second, -Expr::call(square, vec![x])).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let model = Arc::new(compile(&model, &Options::default()).unwrap());
    let mut run = simulator(&model, Some(&Jit::new()));
    run.set_host_functions(Arc::new(|_, values: &[f64], _| Ok(values[0] * values[0])));
    run.advance(3.0).unwrap();
    assert!(run.acceleration().programs > 0 && run.acceleration().refused == 0);
    assert!((run.value("x").unwrap() - 0.25).abs() < 1e-5);
    // A failure ends the run at the last good step, with the original error.
    run.set_host_functions(Arc::new(|_, values: &[f64], time| match time {
        ..4.0 => Ok(values[0] * values[0]),
        _ => Err(HostError::new("no more data", 42_u8)),
    }));
    let errors = run.advance(9.0).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("host-function-failed"));
    assert!(errors[0].message.contains("no more data"), "{}", errors[0].message);
    assert!(run.time() < 4.0 && run.time() > 3.0);
    assert!((run.value("x").unwrap() * (1.0 + run.time()) - 1.0).abs() < 1e-5);
}
