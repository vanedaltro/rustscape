//! Averaged converters with sampled control, and parts built in Rust.

use std::f64::consts::PI;

use rustscape::session::{Options, Results};
use rustscape::{ComponentBuilder, DomainBuilder, Expr, Library, Priority, Shape, UnaryOp};

use crate::bench::{Both, build, close};

/// An averaged converter of three phases. A controller with a sampling time
/// sets its voltages in the frame of the grid.
const CONVERTER: &str = "component converter
   parameters
     T = {0.25, 'ms'};
     Kp = {1, 'Ohm'};
     Ki = {50, 'Ohm/s'};
     U = {325, 'V'};
   end
   inputs
     wanted = {0, 'V'};
   end
   nodes
     a = foundation.electrical.three_phase;
   end
   variables
     I = {[0, 0, 0], 'A'};
     id = {0, 'A'};
     iq = {0, 'A'};
   end
   variables (Event = true)
     next = T;
     sum_d = {0, 'V'};
     sum_q = {0, 'V'};
     vd = {0, 'V'};
     vq = {0, 'V'};
   end
   branches
     I : * -> a.I;
   end
   events
     when edge(time >= next)
       next = next + T;
       sum_d = sum_d + Ki*T*(10*wanted*{1, 'A/V'} - id);
       sum_q = sum_q - Ki*T*iq;
       vd = sum_d + Kp*(10*wanted*{1, 'A/V'} - id);
       vq = sum_q - Kp*iq;
     end
   end
   equations
     let
       th = 2*pi*{50, 'Hz'}*time - [0, 2*pi/3, 4*pi/3];
     in
       id == 2/3*sum(sin(th).*I);
       iq == 2/3*sum(cos(th).*I);
       a.V == (U + vd)*sin(th) + vq*cos(th);
     end
   end
 end";

#[test]
fn a_sampled_controller_of_an_averaged_converter_works() {
    let text = "components
           s = three_phase_voltage(amp = {325, 'V'}, frequency = {50, 'Hz'});
           l = line3(R = {0.1, 'Ohm'}, L = {2, 'mH'});
           c = converter;
           k = step(at = {20.1, 'ms'});
         end
         connections
           connect(s.n, *);
           connect(c.a, l.a);
           connect(l.b, s.p);
           connect(k.y, c.wanted);
         end";
    let both = Both::new(&build(text, &[("converter", CONVERTER)]), 50.0, &[], 0.12);
    both.same_waves(&["l.I(1)", "l.I(3)", "c.id", "c.vd"], 0.0, 1e-3);
}

/// A source and a load of three phases, each with arrays that keep their shape.
fn arrays() -> Result<rustscape::Model, rustscape::Diagnostic> {
    let mut library = Library::new();
    let mut domain = DomainBuilder::new(&library, "bus");
    domain.across("v", "V", Shape::vector(3))?;
    domain.through("i", "A", Shape::vector(3))?;
    let domain = domain.finish()?;
    let bus = library.add_domain(domain);

    let mut source = ComponentBuilder::new(&library, "Source");
    let port = source.node("p", bus)?;
    source.branch("i", "i", port, None)?;
    let angle = Expr::quantity(100.0 * PI, "1/s") * Expr::time();
    let phase = |shift: f64| {
        let argument = angle.clone() + Expr::from(shift);
        vec![argument.apply(UnaryOp::Sin)]
    };
    let phases = Expr::array([0.0, -1.0, 1.0].map(phase).to_vec());
    source.equation(source.across(port, "v")?, Expr::quantity(100.0, "V") * phases)?;
    let source = source.finish()?;
    let source = library.add(source);

    let mut load = ComponentBuilder::new(&library, "Load");
    let port = load.node("p", bus)?;
    let current = load.branch("i", "i", port, None)?;
    load.initial(&current, Expr::quantity(2.0, "A"), Priority::High)?;
    let drop = Expr::quantity(3.0, "Ohm") * current.clone();
    let induced = Expr::quantity(5.0, "mH") * current.der();
    load.equation(load.across(port, "v")?, drop + induced)?;
    let load = load.finish()?;
    let load = library.add(load);

    let mut bench = ComponentBuilder::new(&library, "Bench");
    let (a, b) = (bench.child("a", source)?, bench.child("b", load)?);
    bench.connect(bench.port(a, "p")?, bench.port(b, "p")?)?;
    let bench = bench.finish()?;
    let bench = library.add(bench);
    library.flatten(bench).map_err(|mut errors| errors.remove(0))
}

#[test]
fn arrays_built_in_rust_have_amplitudes() {
    let model = rustscape::session::Model::from(arrays().unwrap());
    let both = Both::new(&model, 50.0, &[], 0.1);
    both.same_waves(&["b.i[0, 0]", "b.i[2, 0]", "a.i[1, 0]"], 0.0, 1e-3);
    let results: Results = both.phasor.results();
    let sizes = results.amplitude("b.i[1, 0]", None).unwrap();
    close(*sizes.last().unwrap(), 100.0 / f64::hypot(3.0, 0.5 * PI), 1e-5);
    let energy = crate::bench::run(
        &crate::bench::compiled(&model, &crate::bench::phasor(50.0, &[])),
        &Options { energy: true, ..Options::until(0.2) },
    );
    let report = energy.energy().unwrap();
    let account = report.account("b").unwrap();
    let power = 1.5 * 3.0 * 1e4 / (9.0 + 0.25 * PI.powi(2));
    close(account.absorbed, 0.2 * power, 0.02 * 0.2 * power);
}
