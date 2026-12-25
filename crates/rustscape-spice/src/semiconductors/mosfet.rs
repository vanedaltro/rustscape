//! Insulated gate field effect transistors, levels 1 to 3.
//!
//! What all levels share: parameters that follow from the process, temperature,
//! the junctions of drain and source, and Meyer's capacitances of the gate ("MOS
//! models and circuit simulation", RCA Review 32, 1971). The rest is in
//! [`channel`](super::channel). After Vladimirescu and Liu, "The simulation of MOS
//! integrated circuits using SPICE2", Memorandum ERL-M80/7, Berkeley, 1980.

use rustscape_ir::NodeRef;

use super::jfet::gate_starts;
use super::{Device, Parameter, Range, any, optional, positive, size};
use crate::deck::{Element, Parsed};
use crate::elements::{Plan, Reader};

/// Parameters of all levels.
pub(super) const COMMON: [Parameter; 28] = [
    optional(&["vto", "vt0"], "V"),
    optional(&["kp"], "A/V^2"),
    // In the root of volts, which units cannot express.
    optional(&["gamma"], "1"),
    optional(&["phi"], "V"),
    optional(&["tox"], "m"),
    optional(&["nsub"], "1/cm^3"),
    any(&["nss"], "1/cm^2", 0.0),
    any(&["tpg"], "1", 1.0),
    positive(&["uo", "u0"], "cm^2/(V*s)", 600.0),
    any(&["ld"], "m", 0.0),
    size(&["rd"], "Ohm", 0.0),
    size(&["rs"], "Ohm", 0.0),
    size(&["rsh"], "Ohm", 0.0),
    optional(&["cbd"], "F"),
    optional(&["cbs"], "F"),
    positive(&["is"], "A", 1e-14),
    size(&["js"], "A/m^2", 0.0),
    positive(&["pb"], "V", 0.8),
    size(&["cj"], "F/m^2", 0.0),
    size(&["mj"], "1", 0.5),
    size(&["cjsw"], "F/m", 0.0),
    size(&["fc"], "1", 0.5),
    size(&["cgso"], "F/m", 0.0),
    size(&["cgdo"], "F/m", 0.0),
    size(&["cgbo"], "F/m", 0.0),
    // Noise is read, but nothing uses it yet.
    size(&["kf"], "1", 0.0),
    any(&["af"], "1", 1.0),
    any(&["nlev"], "1", 2.0),
];

pub(super) const FIRST: [Parameter; 2] = [any(&["lambda"], "1/V", 0.0), size(&["mjsw"], "1", 0.5)];

pub(super) const SECOND: [Parameter; 9] = [
    any(&["lambda"], "1/V", 0.0),
    size(&["mjsw"], "1", 0.33),
    size(&["delta"], "1", 0.0),
    any(&["uexp"], "1", 0.0),
    size(&["ucrit"], "V/cm", 1e4),
    size(&["vmax"], "m/s", 0.0),
    size(&["xj"], "m", 0.0),
    positive(&["neff"], "1", 1.0),
    size(&["nfs"], "1/cm^2", 0.0),
];

pub(super) const THIRD: [Parameter; 11] = [
    size(&["mjsw"], "1", 0.33),
    any(&["delta"], "1", 0.0),
    size(&["vmax"], "m/s", 0.0),
    size(&["xj"], "m", 0.0),
    size(&["nfs"], "1/cm^2", 0.0),
    any(&["eta"], "1", 0.0),
    any(&["theta"], "1/V", 0.0),
    size(&["kappa"], "1", 0.2),
    any(&["xl"], "m", 0.0),
    any(&["wd"], "m", 0.0),
    any(&["xw"], "m", 0.0),
];

/// What the element itself can have.
const SHAPE: [Parameter; 8] = [
    positive(&["l"], "m", 1e-4),
    positive(&["w"], "m", 1e-4),
    size(&["ad"], "m^2", 0.0),
    size(&["as"], "m^2", 0.0),
    size(&["pd"], "m", 0.0),
    size(&["ps"], "m", 0.0),
    size(&["nrd"], "1", 1.0),
    size(&["nrs"], "1", 1.0),
];

/// The nodes inside of the resistances.
struct Inner {
    d: NodeRef,
    g: NodeRef,
    s: NodeRef,
    b: NodeRef,
}

impl Reader<'_, '_> {
    /// `M1 drain gate source bulk model [options]`.
    pub(crate) fn transistor(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (nodes, card) = self.device(&mut cursor, (4, 4), &["nmos", "pmos"])?;
        let level = self.level(&card, &[1, 2, 3])?;
        let sign = if card.kind == "nmos" { "1" } else { "-1" };
        let known = ["l", "w", "ad", "as", "pd", "ps", "nrd", "nrs"];
        let options = ("field_effect_transistor", &known[..], 3);
        let (mut own, start) = Device::begin(self, element, &mut cursor, card, options)?;
        for option in &SHAPE {
            own.option(option)?;
        }
        let further: &[Parameter] = match level {
            1 => &FIRST,
            2 => &SECOND,
            _ => &THIRD,
        };
        own.parameters(&[&COMMON, further])?;
        own.limit(&["kp", "gamma", "nsub", "cbd", "cbs"], Range::NotNegative)?;
        own.limit(&["phi"], Range::Positive)?;
        // At level 1, no thickness means that there are no such effects.
        own.limit(&["tox"], if level == 1 { Range::NotNegative } else { Range::Positive })?;
        own.sheet.define("s", sign)?;
        let pins = [("d", &nodes[0]), ("g", &nodes[1]), ("s", &nodes[2]), ("b", &nodes[3])];
        let [d, g, s, b] = pins.map(|(name, node)| own.pin(name, node));
        let (d, g, s, b) = (d?, g?, s?, b?);
        let d = own.contact((d, "di"), ("rd", "nrd"))?;
        let s = own.contact((s, "si"), ("rs", "nrs"))?;
        let (gs, gd) = gate_starts(&start, &own.at)?;
        own.start("vgs", gs, (1, 2));
        own.start("vgd", gd, (1, 0));
        own.start("vbs", start.into_iter().nth(2), (3, 2));
        let inner = Inner { d, g, s, b };
        own.process(level)?;
        own.voltages(&inner)?;
        match level {
            1 => own.first_level()?,
            2 => own.second_level()?,
            _ => own.third_level()?,
        }
        own.junctions(level)?;
        own.gate()?;
        own.connect(&inner)?;
        own.finish()
    }
}

impl Device<'_, '_, '_> {
    /// The node behind the resistance of drain or source, which can come from
    /// the number of squares.
    fn contact(
        &mut self,
        pin: (NodeRef, &str),
        (resistance, squares): (&str, &str),
    ) -> Parsed<NodeRef> {
        if !self.has(resistance)? && self.has("rsh")? && self.has(squares)? {
            return self.behind(pin, ("rsh", &format!("rsh*{squares}")));
        }
        self.behind(pin, (resistance, resistance))
    }

    /// Finds parameters that the card does not have from those of the process,
    /// and takes all to the temperature of the device.
    fn process(&mut self, level: u8) -> Parsed<()> {
        let sheet = &mut self.sheet;
        sheet.defines(&[
            ("eps", "11.7*8.854214871e-12"),
            ("q", "1.602176634e-19"),
            ("gapn", "gap(tn)"),
        ])?;
        let insulated = if level > 1 && !self.given(&["tox"]) {
            self.sheet.define("tox", "1e-7")?;
            true
        } else {
            self.trees.contains_key("tox") && self.has("tox")?
        };
        self.sheet.define("cox", if insulated { "3.9*8.854214871e-12/tox" } else { "0" })?;
        let doped = insulated && self.trees.contains_key("nsub") && self.has("nsub")?;
        if doped {
            let intrinsic = if level == 3 {
                "1.45e10*raised(tn/300, 1.5)*exp(gapn/2*(1/thermal(300) - 1/thermal(tn)))"
            } else {
                "1.45e10"
            };
            self.sheet.define("ni", intrinsic)?;
            self.sheet.define("xd", "sqrt(2*eps/(q*nsub*1e6))")?;
        } else {
            self.sheet.define("xd", "0")?;
        }
        let missing = |own: &Self, name: &'static str| !own.trees.contains_key(name);
        let speed = if insulated && (level > 1 || self.given(&["uo", "u0", "tox"])) {
            "uo*1e-4*cox"
        } else {
            "2e-5"
        };
        if missing(self, "kp") {
            self.sheet.define("kp", speed)?;
        }
        if missing(self, "phi") {
            let text = if doped { "max(2*thermal(tn)*ln(nsub/ni), 0.1)" } else { "0.6" };
            self.sheet.define("phi", text)?;
        }
        if missing(self, "gamma") {
            let text = if doped { "sqrt(2*eps*q*nsub*1e6)/cox" } else { "0" };
            self.sheet.define("gamma", text)?;
        }
        if missing(self, "vto") {
            let text = if doped {
                "s*(if(tpg == 0, -s*(0.05 + gapn/2), -tpg*gapn/2) - s*nss*1e4*q/cox \
                 + phi/2 + gamma*sqrt(phi))"
            } else {
                "0"
            };
            self.sheet.define("vto", text)?;
        }
        self.sheet.defines(&[
            ("slower", "raised(ratio, 1.5)"),
            ("kpt", "kp/slower"),
            ("ut", "uo*1e-4/slower"),
            ("phit", "warmed(phi, t, tn)"),
            ("vbi", "s*vto - gamma*sqrt(phi) + s*(gapn - gap(t))/2 + (phit - phi)/2"),
            ("root", "sqrt(phit)"),
        ])?;
        if level == 3 {
            self.sheet.defines(&[("le", "l - 2*ld + xl"), ("we", "w - 2*wd + xw")])?;
        } else {
            self.sheet.defines(&[("le", "l - 2*ld"), ("we", "w")])?;
        }
        for (name, text) in [
            ("le", "the effective length of the channel must be greater than zero"),
            ("we", "the effective width of the channel must be greater than zero"),
            ("phit", "the surface potential must be greater than zero"),
        ] {
            let value = self.sheet.value(name, "1")?;
            self.check(value, super::Range::Positive, "1", text)?;
        }
        self.sheet.defines(&[("oxide", "cox*we*le"), ("beta", "kpt*we/le")])
    }

    /// The voltages of the transistor, with drain and source such that the
    /// current flows from the first to the second.
    fn voltages(&mut self, inner: &Inner) -> Parsed<()> {
        let Inner { d, g, s, b } = *inner;
        for (name, from, to) in [("vgs", g, s), ("vgd", g, d), ("vbs", b, s), ("vbd", b, d)] {
            self.sheet.voltage(name, from, to)?;
        }
        self.sheet.defines(&[
            ("gs", "s*vgs"),
            ("gd", "s*vgd"),
            ("bs", "s*vbs"),
            ("bd", "s*vbd"),
            ("ds", "if(gs >= gd, gs - gd, gd - gs)"),
            ("on", "if(gs >= gd, gs, gd)"),
            ("back", "if(gs >= gd, bs, bd)"),
        ])
    }

    /// The junctions between the bulk and drain and source.
    fn junctions(&mut self, level: u8) -> Parsed<()> {
        self.sheet.defines(&[
            ("warm", "exp(gapn/thermal(tn) - gap(t)/vt)"),
            ("isd", "is*warm"),
            ("iss", "is*warm"),
            ("limit", "min(fc, 0.95)"),
            ("pbt", "warmed(pb, t, tn)"),
        ])?;
        if self.has("js")? && self.has("ad")? && self.has("as")? {
            self.sheet.defines(&[("isd", "js*ad*warm"), ("iss", "js*as*warm")])?;
        }
        if level == 3 {
            self.sheet
                .defines(&[("jbd", "junction(bd, isd, vt)"), ("jbs", "junction(bs, iss, vt)")])?;
        } else {
            self.sheet.defines(&[
                ("jbd", "isd*(limexp(bd/vt) - 1)"),
                ("jbs", "iss*(limexp(bs/vt) - 1)"),
            ])?;
        }
        for (name, own, area, edge, v) in
            [("ibd", "cbd", "ad", "pd", "bd"), ("ibs", "cbs", "as", "ps", "bs")]
        {
            let (mut charge, mut size) = (Vec::new(), Vec::new());
            if self.trees.contains_key(own) && self.has(own)? {
                charge
                    .push(format!("depletion({v}, widened({own}, mj, pb, t, tn), pbt, mj, limit)"));
                size.push(own.to_owned());
            } else if self.has("cj")? && self.has(area)? {
                charge.push(format!(
                    "depletion({v}, widened(cj, mj, pb, t, tn)*{area}, pbt, mj, limit)"
                ));
                size.push(format!("cj*{area}"));
            }
            if self.has("cjsw")? && self.has(edge)? {
                charge.push(format!(
                    "depletion({v}, widened(cjsw, mjsw, pb, t, tn)*{edge}, pbt, mjsw, limit)"
                ));
                size.push(format!("cjsw*{edge}"));
            }
            self.charging(name, &charge.join(" + "), &size.join(" + "))?;
        }
        Ok(())
    }

    /// Meyer's capacitances of the gate, which depend on how far the voltages are
    /// from the threshold `von` and from saturation at `vdsat`.
    fn gate(&mut self) -> Parsed<()> {
        // Without any charge, nothing would determine how fast the voltage of a
        // node behind a resistance changes. This is too little to notice.
        let behind = self.has("rd")? || self.has("rs")? || self.has("rsh")?;
        self.sheet.define("least_c", if behind { "1e-4*oxide" } else { "0" })?;
        self.sheet.defines(&[
            ("over", "on - von"),
            ("cb", "oxide*min(max(-over/phit, 0), 1)"),
            ("full", "2/3*oxide*min(max(1 + 2*over/phit, 0), 1)"),
            ("sat", "max(vdsat, 0.025)"),
            ("rest", "max(sat - ds, 0)"),
            ("cn", "full*(1 - square(rest/(sat + rest)))"),
            ("cf", "full*(1 - square(sat/(sat + rest)))"),
            ("igs", "(if(gs >= gd, cn, cf) + cgso*we + least_c)*s*ddt(vgs)"),
            ("igd", "(if(gs >= gd, cf, cn) + cgdo*we + least_c)*s*ddt(vgd)"),
            ("igb", "(cb + cgbo*le)*s*(ddt(vgs) - ddt(vbs))"),
        ])
    }

    fn connect(&mut self, inner: &Inner) -> Parsed<()> {
        let Inner { d, g, s, b } = *inner;
        self.sheet.flow("i_ds", (d, s), "mult*s*channel*if(gs >= gd, 1, -1) + aid*(vgs - vgd)")?;
        self.sheet.flow("i_bd", (b, d), "mult*s*(jbd + least_g*bd + ibd)")?;
        self.sheet.flow("i_bs", (b, s), "mult*s*(jbs + least_g*bs + ibs)")?;
        self.sheet.flow("i_gs", (g, s), "mult*s*igs")?;
        self.sheet.flow("i_gd", (g, d), "mult*s*igd")?;
        self.sheet.flow("i_gb", (g, b), "mult*s*igb")?;
        self.sheet.show("i", "A", "i_ds - i_bd - i_gd")?;
        self.sheet.show("ig", "A", "i_gs + i_gd + i_gb")?;
        self.sheet.show("ib", "A", "i_bs + i_bd - i_gb")
    }
}
