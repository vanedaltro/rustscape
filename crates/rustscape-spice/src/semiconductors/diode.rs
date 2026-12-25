//! Junction diodes.
//!
//! Shockley's equation with the additions of SPICE: series resistance, breakdown,
//! high injection and recombination, stored and junction charge, and all of them
//! with temperature. After Antognetti and Massobrio, "Semiconductor Device
//! Modeling with SPICE", McGraw-Hill, 1988, chapter 1.

use super::{AREA, Device, Parameter, Range, any, optional, positive, size};
use crate::deck::{Element, Parsed};
use crate::elements::{Plan, Reader};

pub(super) const PARAMETERS: [Parameter; 31] = [
    positive(&["is", "js"], "A", 1e-14),
    size(&["jsw"], "A", 0.0),
    positive(&["n"], "1", 1.0),
    positive(&["ns"], "1", 1.0),
    size(&["rs"], "Ohm", 0.0),
    any(&["trs1", "trs", "tc1"], "1", 0.0),
    any(&["trs2", "tc2"], "1", 0.0),
    size(&["tt"], "s", 0.0),
    any(&["ttt1"], "1", 0.0),
    any(&["ttt2"], "1", 0.0),
    size(&["cjo", "cj0", "cj"], "F", 0.0),
    positive(&["vj", "pb"], "V", 1.0),
    size(&["m", "mj"], "1", 0.5),
    any(&["tm1"], "1", 0.0),
    any(&["tm2"], "1", 0.0),
    size(&["cjp", "cjsw"], "F", 0.0),
    positive(&["php"], "V", 1.0),
    size(&["mjsw"], "1", 0.33),
    size(&["fc"], "1", 0.5),
    size(&["fcs"], "1", 0.5),
    size(&["ikf", "ik"], "A", 0.0),
    size(&["ikr"], "A", 0.0),
    any(&["eg"], "V", 1.11),
    any(&["xti"], "1", 3.0),
    optional(&["isr"], "A"),
    positive(&["nr"], "1", 2.0),
    optional(&["bv"], "V"),
    positive(&["ibv"], "A", 1e-3),
    optional(&["nbv"], "1"),
    any(&["tcv", "tbv1"], "1", 0.0),
    // Noise is read, but nothing uses it yet.
    size(&["kf"], "1", 0.0),
];

pub(super) const NOISE: [Parameter; 1] = [any(&["af"], "1", 1.0)];

impl Reader<'_, '_> {
    /// `D1 anode cathode model [area] [options]`.
    pub(crate) fn diode(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (nodes, card) = self.device(&mut cursor, (2, 2), &["d"])?;
        self.level(&card, &[1])?;
        let options = ("diode", &["area", "pj"][..], 1);
        let (mut own, start) = Device::begin(self, element, &mut cursor, card, options)?;
        own.option(&AREA)?;
        own.option(&size(&["pj"], "1", 0.0))?;
        own.parameters(&[&PARAMETERS, &NOISE])?;
        own.limit(&["isr"], Range::NotNegative)?;
        own.limit(&["nbv"], Range::Positive)?;
        let (p, n) = (own.pin("anode", &nodes[0])?, own.pin("cathode", &nodes[1])?);
        let rs = "rs*(1 + trs1*rise + trs2*rise*rise)/area";
        let inner = own.behind((p, "a"), ("rs", rs))?;
        own.sheet.voltage("vd", inner, n)?;
        own.start("vd", start.into_iter().next(), (0, 1));
        let current = own.junction_current()?;
        let charge = own.stored_charge()?;
        own.sheet.flow("i", (inner, n), &format!("mult*({current} + {charge})"))?;
        own.finish()
    }
}

impl Device<'_, '_, '_> {
    /// Defines the current without charges, and returns its name.
    fn junction_current(&mut self) -> Parsed<&'static str> {
        self.sheet.defines(&[
            ("vn", "n*vt"),
            ("grade", "min(m*(1 + tm1*rise + tm2*rise*rise), 0.9)"),
            ("vjt", "warmed(vj, t, tn)"),
            ("isat", "is*area*exp((ratio - 1)*eg/vn + xti/n*ln(ratio))"),
            ("forward", "junction(vd, isat, vn)"),
        ])?;
        if self.trees.contains_key("bv") && self.has("bv")? {
            if !self.trees.contains_key("nbv") {
                self.sheet.define("nbv", "n")?;
            }
            self.breakdown()?;
        }
        if self.has("isr")? {
            self.sheet.defines(&[
                ("isrt", "isr*area*exp((ratio - 1)*eg/(nr*vt) + xti/nr*ln(ratio))"),
                // Below this voltage, the current stays, as that of the junction.
                ("vr", "max(vd, -3*vn)"),
                ("width", "raised(square(1 - vr/vjt) + 0.005, grade/2)"),
                ("forward", "forward + isrt*(limexp(vr/(nr*vt)) - 1)*width"),
            ])?;
        }
        if self.has("ikf")? {
            let text = "if(vd > 0, forward/(1 + sqrt(max(forward, 0)/(ikf*area))), forward)";
            self.sheet.define("forward", text)?;
        }
        if self.has("ikr")? {
            let text = "if(vd < 0, forward/(1 + sqrt(max(-forward, 0)/(ikr*area))), forward)";
            self.sheet.define("forward", text)?;
        }
        if self.has("jsw")? && self.has("pj")? {
            // The edge has the emission coefficient of the area if it has none of
            // its own. That of its temperature is `ns` all the same.
            let edge = if self.given(&["ns"]) { "ns*vt" } else { "vn" };
            let isat = "jsw*pj*exp(((ratio - 1)*eg/vt + xti*ln(ratio))/ns)";
            self.sheet.define("forward", &format!("forward + junction(vd, {isat}, {edge})"))?;
        }
        self.sheet.define("id", "forward + least_g*vd")?;
        Ok("id")
    }

    /// Below the breakdown voltage, the current rises like that of a junction in
    /// the other direction. It is `ibv` at `bv`, which moves the exponential
    /// function a little; a few steps of a rapid iteration find how much.
    fn breakdown(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("vb", "bv - tcv*rise"),
            ("vz", "nbv*vt"),
            ("knee", "ibv/isat"),
            ("vx", "vb - vz*ln(1 + knee)"),
        ])?;
        for _ in 0..4 {
            self.sheet.define("vx", "vb - vz*ln(max(knee + 1 - vx/vt, 1))")?;
        }
        // The knee cannot be sharper than the current that flows before it.
        self.sheet.define("vx", "if(knee < vb/vt, vb, vx)")?;
        let text = "if(vd >= -vx, forward, -isat*limexp(-(vx + vd)/vz))";
        self.sheet.define("forward", text)
    }

    /// The current into the charge of the device.
    fn stored_charge(&mut self) -> Parsed<&'static str> {
        let (mut parts, mut sizes) = (Vec::new(), Vec::new());
        if self.has("tt")? {
            self.sheet.define("qd", "tt*(1 + ttt1*rise + ttt2*rise*rise)*id")?;
            parts.push("qd");
            // As if the diode had 1 S.
            sizes.push("tt");
        }
        if self.has("cjo")? {
            self.sheet.defines(&[
                ("cjt", "widened(cjo, grade, vj, t, tn)*area"),
                ("qj", "depletion(vd, cjt, vjt, grade, min(fc, 0.95))"),
            ])?;
            parts.push("qj");
            sizes.push("cjo*area");
        }
        if self.has("cjp")? && self.has("pj")? {
            self.sheet.defines(&[
                ("cpt", "widened(cjp, mjsw, php, t, tn)*pj"),
                ("qp", "depletion(vd, cpt, warmed(php, t, tn), mjsw, min(fcs, 0.95))"),
            ])?;
            parts.push("qp");
            sizes.push("cjp*pj");
        }
        self.charging("charging", &parts.join(" + "), &sizes.join(" + "))?;
        Ok("charging")
    }
}
