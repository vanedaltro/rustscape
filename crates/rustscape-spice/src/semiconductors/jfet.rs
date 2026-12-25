//! Junction field effect transistors.
//!
//! The square law of Shichman and Hodges ("Modeling and simulation of
//! insulated-gate field-effect transistor switching circuits", IEEE J.
//! Solid-State Circuits 3, 1968) with two gate junctions, as in Antognetti and
//! Massobrio, "Semiconductor Device Modeling with SPICE", McGraw-Hill, 1988,
//! chapter 3, and with the doping tail parameter `b` of Parker and Skellern.

use super::{AREA, Device, Parameter, any, positive, size};
use crate::deck::{Element, Parsed};
use crate::elements::{Plan, Reader};
use crate::expression::{Tree, formula};

pub(super) const PARAMETERS: [Parameter; 21] = [
    any(&["vto", "vt0"], "V", -2.0),
    size(&["beta"], "A/V^2", 1e-4),
    any(&["lambda"], "1/V", 0.0),
    size(&["rd"], "Ohm", 0.0),
    size(&["rs"], "Ohm", 0.0),
    size(&["cgs"], "F", 0.0),
    size(&["cgd"], "F", 0.0),
    positive(&["pb"], "V", 1.0),
    positive(&["is"], "A", 1e-14),
    positive(&["n"], "1", 1.0),
    size(&["fc"], "1", 0.5),
    any(&["b"], "1", 1.0),
    any(&["tcv"], "V", 0.0),
    any(&["vtotc"], "V", 0.0),
    any(&["bex"], "1", 0.0),
    any(&["betatce"], "1", 0.0),
    any(&["xti"], "1", 0.0),
    any(&["eg"], "V", 1.11),
    size(&["m"], "1", 0.5),
    // Noise is read, but nothing uses it yet.
    size(&["kf"], "1", 0.0),
    any(&["af"], "1", 1.0),
];

/// The voltages of a transistor whose drain and source can change their places,
/// from `gs` and `gd`.
pub(super) const TURNED: [(&str, &str); 2] =
    [("ds", "if(gs >= gd, gs - gd, gd - gs)"), ("on", "if(gs >= gd, gs, gd)")];

/// The starts of a transistor from `ic=vds, vgs`: the voltages from the gate to
/// the source and to the drain.
pub(super) fn gate_starts(
    values: &[Tree],
    at: &rustscape_ir::Origin,
) -> Parsed<(Option<Tree>, Option<Tree>)> {
    let (ds, gs) = (values.first(), values.get(1));
    let gd = match (ds, gs) {
        (Some(ds), Some(gs)) => Some(formula("a - b", &[("a", gs), ("b", ds)], at)?),
        _ => None,
    };
    Ok((gs.cloned(), gd))
}

impl Reader<'_, '_> {
    /// `J1 drain gate source model [area] [options]`.
    pub(crate) fn junction_transistor(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (nodes, card) = self.device(&mut cursor, (3, 3), &["njf", "pjf"])?;
        self.level(&card, &[1])?;
        let sign = if card.kind == "njf" { "1" } else { "-1" };
        let options = ("junction_transistor", &["area"][..], 2);
        let (mut own, start) = Device::begin(self, element, &mut cursor, card, options)?;
        own.option(&AREA)?;
        own.parameters(&[&PARAMETERS])?;
        own.sheet.define("s", sign)?;
        let (d, g) = (own.pin("d", &nodes[0])?, own.pin("g", &nodes[1])?);
        let s = own.pin("s", &nodes[2])?;
        let drain = own.behind((d, "di"), ("rd", "rd/area"))?;
        let source = own.behind((s, "si"), ("rs", "rs/area"))?;
        let (gs, gd) = gate_starts(&start, &own.at)?;
        own.start("vgs", gs, (1, 2));
        own.start("vgd", gd, (1, 0));
        own.sheet.voltage("vgs", g, source)?;
        own.sheet.voltage("vgd", g, drain)?;
        own.sheet.defines(&[("gs", "s*vgs"), ("gd", "s*vgd")])?;
        own.junction_channel()?;
        own.sheet.flow("i_ds", (drain, source), "mult*s*channel")?;
        own.sheet.flow("i_gs", (g, source), "mult*s*(junction(gs, isat, vn) + gmin*gs + igs)")?;
        own.sheet.flow("i_gd", (g, drain), "mult*s*(junction(gd, isat, vn) + gmin*gd + igd)")?;
        own.sheet.show("i", "A", "i_ds - i_gd")?;
        own.sheet.show("ig", "A", "i_gs + i_gd")?;
        own.sheet.show("is_", "A", "-i - ig")?;
        own.finish()
    }
}

impl Device<'_, '_, '_> {
    /// Defines the current of the channel, that of saturation of the junctions,
    /// and their charges.
    fn junction_channel(&mut self) -> Parsed<()> {
        self.sheet.defines(&TURNED)?;
        let threshold = if self.given(&["vtotc"]) { "vto + vtotc*rise" } else { "vto - tcv*rise" };
        let factor = if self.given(&["bex"]) {
            "beta*area*exp(bex*ln(ratio))"
        } else {
            "beta*area*exp(betatce*rise*ln(1.01))"
        };
        self.sheet.defines(&[
            ("vn", "n*vt"),
            ("isat", "is*area*exp((ratio - 1)*eg/vn + xti*ln(ratio))"),
            ("vtt", threshold),
            ("slope", factor),
            ("over", "max(on - vtt, 0)"),
            ("tail", "(1 - b)/(pb - vto)"),
            // Above saturation, the voltage across the channel no longer counts.
            ("vx", "min(ds, over)"),
            ("shape", "vx*(vx*(tail*vx - b) + over*(2*b + 3*tail*(over - vx)))"),
            ("channel", "slope*(1 + lambda*ds)*shape*if(gs >= gd, 1, -1)"),
            ("limit", "min(fc, 0.95)"),
            ("pbt", "warmed(pb, t, tn)"),
        ])?;
        for (current, size, v) in [("igs", "cgs", "gs"), ("igd", "cgd", "gd")] {
            let text = format!("depletion({v}, widened({size}, m, pb, t, tn)*area, pbt, m, limit)");
            let size = if self.has(size)? { format!("{size}*area") } else { String::new() };
            self.charging(current, &text, &size)?;
        }
        Ok(())
    }
}
