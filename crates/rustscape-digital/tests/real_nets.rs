//! Nets with real numbers, built by hand.

use rustscape_digital::{
    Bit, Bits, Declared, Delay, Driver, Engine, Item, Op, Part, Program, Resolution, Scope,
    ScopeKind, Settings, Signal, SignalKind, Source, Strength, Value, Variable,
};

fn item(name: &str, declared: Declared, part: Part) -> Item {
    let (range, elements) = (None, None);
    let parts = vec![part];
    Item { name: name.into(), scope: 0, declared, range, elements, signed: true, parts }
}

/// Real variables, each of which drives one net.
fn program(drivers: u32, resolution: Resolution, delay: u64) -> Program {
    let mut program = Program { tick: -9, ..Program::default() };
    let delay = Delay { rise: delay, fall: delay, off: delay };
    let kind = SignalKind::RealNet { resolution, delay };
    program.signals.push(Signal { name: "net".into(), kind });
    let (name, definition) = ("top".to_owned(), "top".to_owned());
    program.scopes.push(Scope { name, parent: None, kind: ScopeKind::Module, definition });
    program.items.push(item("net", Declared::RealNet, Part { signal: 0, offset: 0, width: 64 }));
    for index in 0..drivers {
        let signal = index + 1;
        program.signals.push(Signal { name: format!("v{signal}"), kind: SignalKind::Real });
        let part = Part { signal, offset: 0, width: 1 };
        program.items.push(item(&format!("v{signal}"), Declared::Real, part));
        let entry = u32::try_from(program.code.len()).unwrap();
        program.code.extend([Op::Load(Variable::Signal(signal)), Op::End]);
        program.drivers.push(Driver {
            source: Source::Code(entry),
            inputs: vec![part],
            targets: vec![Part { signal: 0, offset: 0, width: 64 }],
            strength: (Strength::Strong, Strength::Strong),
            delay: Delay::default(),
        });
    }
    program
}

fn net(engine: &Engine) -> Value {
    engine.value(0).unwrap()
}

/// The value of a net with three drivers.
fn resolved(resolution: Resolution) -> Value {
    let mut engine = Engine::new(program(3, resolution, 0), Settings::default()).unwrap();
    engine.advance(0).unwrap();
    for (signal, value) in [(1, 1.5), (2, -4.0), (3, 7.0)] {
        engine.set(signal, &Value::Real(value)).unwrap();
    }
    engine.advance(0).unwrap();
    net(&engine)
}

#[test]
fn several_drivers_are_resolved() {
    assert_eq!(resolved(Resolution::Sum), Value::Real(4.5));
    assert_eq!(resolved(Resolution::Average), Value::Real(1.5));
    assert_eq!(resolved(Resolution::Minimum), Value::Real(-4.0));
    assert_eq!(resolved(Resolution::Maximum), Value::Real(7.0));
}

#[test]
fn a_net_without_a_driver_is_zero() {
    let mut engine = Engine::new(program(0, Resolution::Single, 0), Settings::default()).unwrap();
    engine.advance(5).unwrap();
    assert_eq!(net(&engine), Value::Real(0.0));
}

#[test]
fn a_value_from_outside_is_a_driver_that_can_be_turned_off() {
    let mut engine = Engine::new(program(1, Resolution::Sum, 0), Settings::default()).unwrap();
    engine.advance(0).unwrap();
    engine.set(1, &Value::Real(2.0)).unwrap();
    engine.set(0, &Value::Real(0.5)).unwrap();
    engine.advance(1).unwrap();
    assert_eq!(net(&engine), Value::Real(2.5));
    engine.set(0, &Value::Bits(Bits::filled(1, Bit::Z))).unwrap();
    engine.advance(2).unwrap();
    assert_eq!(net(&engine), Value::Real(2.0));
}

#[test]
fn a_net_delays_its_value() {
    let mut engine = Engine::new(program(1, Resolution::Single, 10), Settings::default()).unwrap();
    engine.advance(20).unwrap();
    engine.set(1, &Value::Real(3.0)).unwrap();
    engine.advance(29).unwrap();
    assert_eq!(net(&engine), Value::Real(0.0));
    let before = engine.snapshot();
    engine.advance(30).unwrap();
    assert_eq!(net(&engine), Value::Real(3.0));
    engine.restore(&before);
    assert_eq!(net(&engine), Value::Real(0.0));
    engine.advance(30).unwrap();
    assert_eq!(net(&engine), Value::Real(3.0));
}
