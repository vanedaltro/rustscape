//! The primitives that Annex E of the manual gives to programs, as modules in
//! the language itself.

use std::fmt::Write as _;

/// One primitive. Its text uses no access functions of a discipline, so that
/// it works for each that has a potential and a flow.
#[derive(Debug)]
pub(crate) struct Primitive {
    pub name: &'static str,
    pub ports: &'static [&'static str],
    parameters: &'static str,
    /// Which part of the text makes its behaviour.
    body: Body,
}

#[derive(Debug)]
enum Body {
    Plain(&'static str),
    /// A source whose value follows one of the waveforms; `true` for a flow.
    Source(&'static Wave, bool),
}

/// How the value of a source follows time.
#[derive(Debug)]
struct Wave {
    parameters: &'static str,
    /// Whether any of its parameters is given.
    given: &'static str,
    variables: &'static str,
    /// What calculates `value` at the time `now`.
    text: &'static str,
}

/// What the ports of all primitives have that names no discipline.
pub(crate) const ELECTRICAL: &str = "electrical";

/// The parameter with the number of elements of `wave`. No program can have
/// this name by accident.
pub(crate) const WAVE_SIZE: &str = "wave.size";
/// The number of points, at least two.
pub(crate) const WAVE_COUNT: &str = "wave.count";
/// The times of the points, their values, and their numbers from zero.
pub(crate) const WAVE_COLUMNS: [&str; 3] = ["wave.times", "wave.levels", "wave.places"];

const EXPONENTIAL: Wave = Wave {
    parameters: "parameter real val0 = 0; parameter real val1 = 0; parameter real td0 = 0; \
        parameter real tau0 = 1n from (0:inf); parameter real td1 = td0 + tau0; \
        parameter real tau1 = tau0 from (0:inf);",
    given: "$param_given(val0) || $param_given(val1)",
    variables: "real turned;",
    text: "@(timer(td0) or timer(td1)) ;
        turned = val1 + (val0 - val1)*exp(-max(td1 - td0, 0)/tau0);
        if (now < td0 && now < td1) value = val0;
        else if (now < td1) value = val1 + (val0 - val1)*exp(-max(now - td0, 0)/tau0);
        else if (td1 < td0) value = val0;
        else value = val0 + (turned - val0)*exp(-max(now - td1, 0)/tau1);",
};

/// The edges are found by timers. What happens after the end of a period
/// belongs to none.
const PULSE: Wave = Wave {
    parameters: "parameter real val0 = 0; parameter real val1 = 0; parameter real td = 0; \
        parameter real rise = 0 from [0:inf); parameter real fall = 0 from [0:inf); \
        parameter real width = 1e30 from [0:inf); parameter real period = 0 from [0:inf);",
    given: "$param_given(val0) || $param_given(val1)",
    variables: "integer part; real since; localparam real span = period > 0 ? period : 1e30; \
        localparam real t2 = rise + width; localparam real t3 = t2 + fall;",
    text: "@(initial_step) begin part = 0; since = 0;
            if (td < 0) begin
                since = period > 0 ? td + period*floor(-td/period) : td;
                part = -since < rise ? 1 : -since < t2 ? 2 : -since < t3 ? 3 : 0;
                if (part == 3) since = since + t2;
            end
        end
        @(timer(td + t3, period, 0, t3 < span)) if (now >= td + t3) part = 0;
        @(timer(td, period)) if (now >= td) begin part = 1; since = now; end
        @(timer(td + rise, period, 0, rise < span)) if (now >= td + rise) part = 2;
        @(timer(td + t2, period, 0, t2 < span)) if (now >= td + t2) begin
            part = fall > 0 ? 3 : 0; since = now; end
        case (part)
            1: value = val0 + (rise > 0 ? (val1 - val0)*(now - since)/rise : 0);
            2: value = val1;
            3: value = val1 + (fall > 0 ? (val0 - val1)*(now - since)/fall : 0);
            default: value = val0;
        endcase
        if (now <= 0 && td >= 0) value = val0;",
};

/// The points as tables, so that a value is found quickly among many: from the
/// time to the value and to the number of the point, and from there to the time.
const LINES: Wave = Wave {
    parameters: "parameter integer \\wave.size = 2; parameter integer \\wave.count = 2; \
        parameter real wave[0:\\wave.size -1] = '{\\wave.size {0}}; \
        parameter real \\wave.times [0:\\wave.count -1] = '{\\wave.count {0}}; \
        parameter real \\wave.levels [0:\\wave.count -1] = '{\\wave.count {0}}; \
        parameter real \\wave.places [0:\\wave.count -1] = '{\\wave.count {0}};",
    given: "$param_given(wave)",
    variables: "integer at; real next; real place;",
    text: "@(initial_step or timer(next)) begin
            place = $table_model(now, \\wave.times , \\wave.places , \"1C\");
            if (now < \\wave.times [0]) at = 0; else at = floor(place) + 1;
            next = at < \\wave.count
                ? $table_model(at, \\wave.places , \\wave.times , \"1C\") : 1e30;
        end
        value = $table_model(now, \\wave.times , \\wave.levels , \"1C\");",
};

/// All phases are in degrees, as that for the small signal. The modulation has
/// the form of the table; without it, this is the sine of SPICE.
const SINE: Wave = Wave {
    parameters: "parameter real offset = 0; parameter real ampl = 0; \
        parameter real freq = 1k from [0:inf); parameter real td = 0; parameter real damp = 0; \
        parameter real sinephase = 0; parameter real ammodindex = 0; \
        parameter real ammodfreq = 0; parameter real ammodphase = 0; \
        parameter real fmmodindex = 0; parameter real fmmodfreq = 0;",
    given: "$param_given(ampl) || $param_given(offset)",
    variables: "real late; localparam real pi = 3.14159265358979323846;",
    text: "@(timer(td)) ;
        late = now > td ? now - td : 0;
        value = offset + ampl*(1 + ammodindex*cos(2*pi*ammodfreq*late - ammodphase*pi/180))
            *exp(-damp*late)
            *sin(2*pi*freq*(1 + fmmodindex*cos(2*pi*fmmodfreq*late))*late + sinephase*pi/180);",
};

const PAIR: &[&str] = &["p", "n"];

const fn source(name: &'static str, wave: &'static Wave, flow: bool) -> Primitive {
    Primitive { name, ports: PAIR, parameters: "", body: Body::Source(wave, flow) }
}

const fn plain(
    name: &'static str,
    ports: &'static [&'static str],
    parameters: &'static str,
    text: &'static str,
) -> Primitive {
    Primitive { name, ports, parameters, body: Body::Plain(text) }
}

/// The names and the order of ports and parameters are those of table E.1.
pub(crate) const PRIMITIVES: [Primitive; 14] = [
    plain(
        "resistor",
        PAIR,
        "parameter real r = 1k; parameter real tc1 = 0; parameter real tc2 = 0;",
        "real own; real warm;
        analog begin
            warm = $temperature - 300.15;
            own = r*(1 + warm*(tc1 + warm*tc2));
            potential(p, n) <+ own*flow(p, n)NOISE;
        end",
    ),
    plain(
        "capacitor",
        PAIR,
        "parameter real c = 1p; parameter real ic = 0;",
        "analog if ($param_given(ic) && analysis(\"ic\")) potential(p, n) <+ ic;
        else flow(p, n) <+ ddt(c*potential(p, n));",
    ),
    plain(
        "inductor",
        PAIR,
        "parameter real l = 1n; parameter real ic = 0;",
        "analog if ($param_given(ic) && analysis(\"ic\")) flow(p, n) <+ ic;
        else potential(p, n) <+ ddt(l*flow(p, n));",
    ),
    source("iexp", &EXPONENTIAL, true),
    source("ipulse", &PULSE, true),
    source("ipwl", &LINES, true),
    source("isine", &SINE, true),
    source("vexp", &EXPONENTIAL, false),
    source("vpulse", &PULSE, false),
    source("vpwl", &LINES, false),
    source("vsine", &SINE, false),
    plain(
        "tline",
        &["t1", "b1", "t2", "b2"],
        "parameter real z0 = 50 from (0:inf); parameter real td = 0 from [0:inf); \
         parameter real f = 0 from [0:inf); parameter real nl = 0.25 from (0:inf);",
        "localparam real late = $param_given(td) || f == 0 ? td : nl/f;
        analog begin
            potential(t1, b1) <+ z0*flow(t1, b1)
                + absdelay(potential(t2, b2) + z0*flow(t2, b2), late);
            potential(t2, b2) <+ z0*flow(t2, b2)
                + absdelay(potential(t1, b1) + z0*flow(t1, b1), late);
        end",
    ),
    plain(
        "vccs",
        &["sink", "src", "ps", "ns"],
        "parameter real gm = 1;",
        "analog flow(sink, src) <+ gm*potential(ps, ns);",
    ),
    plain(
        "vcvs",
        &["p", "n", "ps", "ns"],
        "parameter real gain = 1;",
        "analog potential(p, n) <+ gain*potential(ps, ns);",
    ),
];

impl Primitive {
    /// The primitive with a name, in which case does not matter.
    pub fn find(name: &str) -> Option<&'static Self> {
        PRIMITIVES.iter().find(|own| own.name.eq_ignore_ascii_case(name))
    }

    /// The name of the module for ports with these disciplines.
    pub fn variant(&self, disciplines: &[&str]) -> String {
        if disciplines.iter().all(|own| *own == ELECTRICAL) {
            return self.name.to_owned();
        }
        format!("{}({})", self.name, disciplines.join(","))
    }

    /// The module for ports with these disciplines.
    pub fn module(&self, disciplines: &[&str]) -> String {
        let electrical = disciplines.iter().all(|own| *own == ELECTRICAL);
        let ports = self.ports.join(", ");
        let mut text =
            format!("module \\{} ({ports});\ninout {ports};\n", self.variant(disciplines));
        for (port, discipline) in self.ports.iter().zip(disciplines) {
            let _ = writeln!(text, "\\{discipline} {port};");
        }
        text += self.parameters;
        match &self.body {
            Body::Plain(body) => {
                let noise = "+ white_noise(own > 0 ? 4*1.380649e-23*$temperature*own : 0, \
                    \"thermal\")";
                text += &body.replace("NOISE", if electrical { noise } else { "" });
            }
            Body::Source(wave, flow) => {
                let access = if *flow { "flow" } else { "potential" };
                let _ = write!(
                    text,
                    "parameter real dc = 0; parameter real mag = 0; parameter real phase = 0;
                    {}
                    localparam integer waves = {};
                    localparam integer steady = waves && !$param_given(dc);
                    real value; real now; {}
                    analog begin
                        now = $abstime;
                        value = dc;
                        if (waves && (steady || analysis(\"tran\"))) begin
                            {}
                        end
                        {access}(p, n) <+ value
                            + ac_stim(\"ac\", mag, phase*3.14159265358979323846/180);
                    end",
                    wave.parameters, wave.given, wave.variables, wave.text
                );
            }
        }
        text += "\nendmodule\n";
        text
    }
}
