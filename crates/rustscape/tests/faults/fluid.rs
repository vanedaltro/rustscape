//! Restrictions, valves and machines with liquids and gases. Each stands beside a
//! healthy restriction whose opening is what the fault should leave.

use crate::faults::{Case, case, check};

struct Fluid {
    package: &'static str,
    high: &'static str,
    low: &'static str,
}

const LIQUIDS: [Fluid; 2] = [
    Fluid { package: "isothermal_liquid", high: "{8e6, 'Pa'}", low: "{1e6, 'Pa'}" },
    Fluid { package: "thermal_liquid", high: "{8e6, 'Pa'}", low: "{1e6, 'Pa'}" },
];
const OTHERS: [Fluid; 3] = [
    Fluid { package: "gas", high: "{3e5, 'Pa'}", low: "{1e5, 'Pa'}" },
    Fluid { package: "moist_air", high: "{3e5, 'Pa'}", low: "{1e5, 'Pa'}" },
    Fluid { package: "two_phase_fluid", high: "{3e5, 'Pa'}", low: "{1e5, 'Pa'}" },
];

impl Fluid {
    /// A part between two reservoirs, and a restriction with the area `twin` in mm^2.
    fn between(&self, part: &str, extra: [&str; 2], choice: &str, twin: f64) -> Case {
        let Self { package, high, low } = self;
        let name = part.split('(').next().unwrap();
        let fault = choice.split(['.', '(']).nth(1).unwrap();
        let opening = if twin == 0.0 { 1e-4 } else { twin };
        case(
            &format!("{package}.elements.{name}.{fault}"),
            &format!(
                "high = foundation.{package}.elements.reservoir(p0 = {high});
                 low = foundation.{package}.elements.reservoir(p0 = {low}); {}
                 x = foundation.{package}.elements.{part};
                 twin = foundation.{package}.elements.local_restriction(area = {{{opening}, 'mm^2'}});",
                extra[0]
            ),
            &format!("high.A x.A twin.A; x.B twin.B low.A; {}", extra[1]),
            choice,
            2.0,
        )
        .same("x.mdot", "twin.mdot", 1e-9)
    }

    fn restrictions(&self) -> Vec<Case> {
        // The opening shrinks from 5 mm^2 by 1 mm^2 in each second.
        let closing = [
            "hand = foundation.signal.sources.ramp(slope = {-1e-6, 'm^2/s'}, start = {5e-6, 'm^2'});",
            "hand.y x.S",
        ];
        let shut = ["hand = foundation.signal.sources.constant(c = {0, 'm^2'});", "hand.y x.S"];
        let mut cases = vec![
            self.between(
                "local_restriction(area = {4, 'mm^2'})",
                ["", ""],
                "x.clogged(from = 1 s, share = 0.25, growth = 2 s)",
                2.5,
            ),
            self.between("variable_local_restriction", closing, "x.stuck(from = 0.5 s)", 4.5),
            self.between(
                "variable_local_restriction",
                shut,
                "x.leaking(from = 1 s, gap = 0.3 mm^2)",
                0.3,
            ),
        ];
        if self.package != "two_phase_fluid" {
            cases.push(self.between(
                "variable_local_restriction",
                closing,
                "x.clogged(from = 1 s)",
                0.6,
            ));
        }
        cases
    }

    /// Valves that the pressure moves. The pressure difference of 70 bar opens them,
    /// or a source in series takes most of it away.
    fn valves(&self) -> Vec<Case> {
        let relief = "pressure_relief_valve(area_max = {4, 'mm^2'}, dp_set = {80, 'bar'}, dp_range = {10, 'bar'})";
        let open = "pressure_relief_valve(area_max = {4, 'mm^2'}, dp_set = {50, 'bar'}, dp_range = {10, 'bar'})";
        vec![
            self.between(
                "check_valve(area_max = {4, 'mm^2'})",
                ["", ""],
                "x.stuck_shut(from = 1 s)",
                0.0,
            ),
            self.reversed("check_valve(area_max = {4, 'mm^2'})", "x.stuck(from = 1 s)", 4.0),
            self.reversed(
                "check_valve(area_max = {4, 'mm^2'})",
                "x.leaking(from = 1 s, gap = 0.5 mm^2)",
                0.5,
            ),
            self.between(open, ["", ""], "x.stuck_shut(from = 1 s)", 0.0),
            self.reversed(open, "x.stuck(from = 1 s)", 4.0),
            self.between(relief, ["", ""], "x.leaking(from = 1 s, gap = 0.5 mm^2)", 0.5),
            // The middle of the range is half open: 80 bar become 65 bar.
            self.between(relief, ["", ""], "x.weak_spring(from = 1 s, share = 0.8125)", 2.00005),
        ]
    }

    /// Like `between`, with a pressure that turns round after 1.5 s.
    fn reversed(&self, part: &str, choice: &str, twin: f64) -> Case {
        let Self { package, high, .. } = self;
        let name = part.split('(').next().unwrap();
        let fault = choice.split(['.', '(']).nth(1).unwrap();
        let (warm, nets) = if *package == "thermal_liquid" {
            ("heat = foundation.signal.sources.constant(c = {293.15, 'K'});", "heat.y source.S")
        } else {
            ("", "")
        };
        case(
            &format!("{package}.elements.{name}.{fault}"),
            &format!(
                "high = foundation.{package}.elements.reservoir(p0 = {high});
                 source = foundation.{package}.elements.controlled_reservoir; {warm}
                 order = foundation.signal.sources.step(before = {{15e6, 'Pa'}}, after = {{1e6, 'Pa'}}, t_step = {{1.5, 's'}});
                 x = foundation.{package}.elements.{part};
                 twin = foundation.{package}.elements.local_restriction(area = {{{twin}, 'mm^2'}});"
            ),
            &format!("source.A x.A twin.A; x.B twin.B high.A; order.y source.P; {nets}"),
            choice,
            2.0,
        )
        .same("x.mdot", "twin.mdot", 1e-9)
    }

    /// A pump with a leak of 5 % and a friction of 1/9 at its rated point, beside one
    /// that has what the fault makes of these from the start.
    fn pump(&self) -> Case {
        let Self { package, .. } = self;
        let side = |name: &str, leak: f64, rub: f64| {
            format!(
                "{name} = foundation.{package}.elements.fixed_displacement_pump(efficiency_volumetric = {}, ...
                 efficiency_mechanical = {});",
                1.0 - leak,
                1.0 / (1.0 + rub)
            )
        };
        case(
            &format!("{package}.displacement_machine.worn"),
            &format!(
                "low = foundation.{package}.elements.reservoir(p0 = {{1e6, 'Pa'}});
                 high = foundation.{package}.elements.reservoir(p0 = {{8e6, 'Pa'}});
                 drive = foundation.mechanical.sources.constant_angular_velocity(w0 = {{1000, 'rpm'}});
                 frame = foundation.mechanical.rotational.reference; {} {}",
                side("x", 0.05, 0.1),
                side("twin", 0.15, 0.2)
            ),
            "low.A x.A twin.A; high.A x.B twin.B; drive.R x.R twin.R; frame.W drive.C x.C twin.C",
            "x.worn(from = 1 s, friction = 2)",
            2.0,
        )
        .same("x.mdot", "twin.mdot", 1e-9)
        .same("x.t", "twin.t", 1e-7)
    }
}

pub fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for fluid in &LIQUIDS {
        cases.extend(fluid.restrictions());
        cases.extend(fluid.valves());
        cases.push(fluid.pump());
    }
    cases.extend(OTHERS.iter().flat_map(Fluid::restrictions));
    cases
}

#[test]
fn faults_of_parts_with_fluids_do_what_they_say() {
    check("", "", &cases());
}
