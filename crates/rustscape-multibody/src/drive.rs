//! Motions that are given.

use rustscape_ir::{ComponentBuilder, Environment, Expr, ExprKind, Graph, HostId, Library, Op};

/// Knows the time and nothing else.
struct Moment(f64);

impl Environment<f64> for Moment {
    fn atom(&self, _: &Graph, atom: &Op, _: u32) -> f64 {
        if let Op::Time = atom { self.0 } else { f64::NAN }
    }

    fn call(&self, _: HostId, _: &[f64]) -> f64 {
        f64::NAN
    }
}

/// How far from the start the velocity is measured, in s.
const NEAR: f64 = 1e-5;

/// The value and its rate at the start of a run, if it depends on nothing but
/// time. The simulation starts from there, but computes its own.
pub(crate) fn start(value: &Expr) -> Option<[f64; 2]> {
    // Anything else has no value here.
    let unknown = |_: &Expr| Expr::from(f64::NAN);
    let value = Expr::rename(std::slice::from_ref(value), unknown).pop()?;
    let library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "start");
    let kept = builder.keep(&value).ok()?;
    let ExprKind::Kept(id, ..) = kept.kind() else { return None };
    let id = builder.graph_mut().elements(*id).first().copied()?;
    // The graph computes in SI units.
    let at = |time: f64| builder.graph().evaluate(id, &Moment(time));
    let found = [at(0.0), (at(NEAR) - at(-NEAR)) / (2.0 * NEAR)];
    found.iter().all(|x| x.is_finite()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustscape_ir::UnaryOp;

    #[test]
    fn knows_where_a_motion_starts() {
        let phase = Expr::time() * Expr::quantity(3.0, "rad/s") + 0.5;
        let value = Expr::quantity(2.0, "mm") * phase.apply(UnaryOp::Sin);
        let [place, speed] = start(&value).unwrap();
        assert!((place - 2e-3 * 0.5_f64.sin()).abs() < 1e-15);
        assert!((speed - 6e-3 * 0.5_f64.cos()).abs() < 1e-9);
        assert_eq!(start(&(Expr::quantity(1.0, "m") / Expr::time())), None);
        assert_eq!(start(&(Expr::quantity(1.0, "m") + Expr::quantity(1.0, "s"))), None);
    }
}
