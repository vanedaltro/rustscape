//! Measures how analysis time grows with model size.
//!
//! Fails if it grows faster than `n^1.2` from 1,000 to 100,000 equations.

#![allow(clippy::many_single_char_names, clippy::cast_precision_loss)]

use std::time::Instant;

use rustscape_compile::{Options, compile};
use rustscape_ir::{ComponentBuilder, Diagnostic, DomainBuilder, Expr, Library, Model, Shape};

/// A chain of resistors with a capacitor or another resistor from each joint
/// to ground.
fn ladder(sections: usize, capacitive: bool) -> Result<Model, Diagnostic> {
    let mut library = Library::new();
    let mut d = DomainBuilder::new(&library, "electrical");
    d.across("v", "V", Shape::SCALAR)?;
    d.through("i", "A", Shape::SCALAR)?;
    let domain = d.finish()?;
    let domain = library.add_domain(domain);
    let mut c = ComponentBuilder::new(&library, "Resistor");
    let (p, n) = (c.node("p", domain)?, c.node("n", domain)?);
    let i = c.branch("i", "i", p, Some(n))?;
    let r = c.parameter("R", 1.0, "kOhm")?;
    c.equation(c.across(p, "v")? - c.across(n, "v")?, r * i)?;
    let resistor = c.finish()?;
    let resistor = library.add(resistor);
    let mut c = ComponentBuilder::new(&library, "Shunt");
    let p = c.node("p", domain)?;
    let i = c.branch("i", "i", p, None)?;
    let v = c.variable("v", "V")?;
    c.equation(&v, c.across(p, "v")?)?;
    if capacitive {
        c.equation(i, Expr::quantity(1.0, "uF") * v.der())?;
    } else {
        c.equation(v, Expr::quantity(2.0, "kOhm") * i)?;
    }
    let shunt = c.finish()?;
    let shunt = library.add(shunt);
    let mut c = ComponentBuilder::new(&library, "Source");
    let p = c.node("p", domain)?;
    c.branch("i", "i", p, None)?;
    c.equation(c.across(p, "v")?, Expr::quantity(5.0, "V"))?;
    let source = c.finish()?;
    let source = library.add(source);
    let mut c = ComponentBuilder::new(&library, "Ladder");
    let s = c.child("s", source)?;
    let mut last = c.port(s, "p")?;
    for k in 0..sections {
        let (r, q) = (c.child(&format!("r{k}"), resistor)?, c.child(&format!("q{k}"), shunt)?);
        c.connect(last, c.port(r, "p")?)?;
        last = c.port(r, "n")?;
        c.connect(last, c.port(q, "p")?)?;
    }
    let ladder = c.finish()?;
    let ladder = library.add(ladder);
    library.flatten(ladder).map_err(|mut errors| errors.remove(0))
}

fn main() {
    // `cargo test --benches` only checks that this builds and runs.
    let quick = !std::env::args().any(|argument| argument == "--bench");
    let sizes: &[usize] = if quick { &[250] } else { &[250, 2_500, 25_000] };
    let mut failed = false;
    for capacitive in [true, false] {
        let name = if capacitive { "RC ladder" } else { "resistor ladder" };
        let mut first = None;
        for &sections in sizes {
            let model = ladder(sections, capacitive).expect("a valid model");
            // The fastest of a few runs is the least disturbed one.
            let runs = if sections > 10_000 { 3 } else { 10 };
            let seconds = (0..runs)
                .map(|_| {
                    let start = Instant::now();
                    let compiled = compile(&model, &Options::default()).expect("compiles");
                    let system = compiled.system(&compiled.mode(|_, _| true)).expect("solvable");
                    assert_eq!(system.states().len(), if capacitive { sections } else { 0 });
                    start.elapsed().as_secs_f64()
                })
                .fold(f64::INFINITY, f64::min);
            let equations = model.equations.len() as f64;
            let (start_size, start_time) = *first.get_or_insert((equations, seconds));
            print!("{name}: {equations} equations in {:.1} ms", seconds * 1e3);
            if equations > start_size {
                let exponent = (seconds / start_time).ln() / (equations / start_size).ln();
                print!(", growth n^{exponent:.2}");
                failed |= exponent > 1.2;
            }
            println!();
        }
    }
    if failed {
        eprintln!("analysis time grows faster than n^1.2");
        std::process::exit(1);
    }
}
