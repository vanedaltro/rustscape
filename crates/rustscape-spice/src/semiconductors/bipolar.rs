//! Bipolar transistors.
//!
//! The model of Gummel and Poon ("An integral charge control model of bipolar
//! transistors", Bell Syst. Tech. J. 49, 1970) as SPICE2 has it: Nagel,
//! Memorandum ERL-M520, Berkeley, 1975, and Antognetti and Massobrio,
//! "Semiconductor Device Modeling with SPICE", McGraw-Hill, 1988, chapter 2. The
//! base resistance that falls with the current is Hauser's (IEEE Trans. Electron
//! Devices 11, 1964) in the closed form of SPICE.

use rustscape_ir::NodeRef;

use super::{AREA, Device, Parameter, Range, any, optional, positive, size};
use crate::deck::{Element, Parsed};
use crate::elements::{Plan, Reader};
use crate::expression::formula;

pub(super) const PARAMETERS: [Parameter; 51] = [
    positive(&["is"], "A", 1e-16),
    positive(&["bf"], "1", 100.0),
    positive(&["nf"], "1", 1.0),
    size(&["vaf", "va"], "V", 0.0),
    size(&["ikf", "ik"], "A", 0.0),
    size(&["ise"], "A", 0.0),
    positive(&["ne"], "1", 1.5),
    positive(&["br"], "1", 1.0),
    positive(&["nr"], "1", 1.0),
    size(&["var", "vb"], "V", 0.0),
    size(&["ikr"], "A", 0.0),
    size(&["isc"], "A", 0.0),
    positive(&["nc"], "1", 2.0),
    size(&["nkf", "nk"], "1", 0.5),
    size(&["rb"], "Ohm", 0.0),
    size(&["irb"], "A", 0.0),
    optional(&["rbm"], "Ohm"),
    size(&["re"], "Ohm", 0.0),
    size(&["rc"], "Ohm", 0.0),
    size(&["cje"], "F", 0.0),
    positive(&["vje", "pe"], "V", 0.75),
    size(&["mje", "me"], "1", 0.33),
    size(&["tf"], "s", 0.0),
    size(&["xtf"], "1", 0.0),
    size(&["vtf"], "V", 0.0),
    size(&["itf"], "A", 0.0),
    size(&["cjc"], "F", 0.0),
    positive(&["vjc", "pc"], "V", 0.75),
    size(&["mjc", "mc"], "1", 0.33),
    size(&["xcjc"], "1", 1.0),
    size(&["tr"], "s", 0.0),
    size(&["cjs", "ccs", "csub"], "F", 0.0),
    positive(&["vjs", "ps"], "V", 0.75),
    size(&["mjs", "ms"], "1", 0.0),
    size(&["iss"], "A", 0.0),
    positive(&["ns"], "1", 1.0),
    optional(&["subs"], "1"),
    any(&["xtb"], "1", 0.0),
    any(&["eg"], "V", 1.11),
    any(&["xti", "pt"], "1", 3.0),
    size(&["fc"], "1", 0.5),
    any(&["trb1", "trb"], "1", 0.0),
    any(&["trb2"], "1", 0.0),
    any(&["trm1", "trm"], "1", 0.0),
    any(&["trm2"], "1", 0.0),
    any(&["trc1", "trc"], "1", 0.0),
    any(&["trc2"], "1", 0.0),
    any(&["tre1", "tre"], "1", 0.0),
    any(&["tre2"], "1", 0.0),
    // Noise is read, but nothing uses it yet.
    size(&["kf"], "1", 0.0),
    any(&["af"], "1", 1.0),
];

/// The nodes inside of all resistances, and the substrate.
struct Inner {
    c: NodeRef,
    b: NodeRef,
    e: NodeRef,
    /// The base outside of its resistance.
    outer: NodeRef,
    s: NodeRef,
}

impl Reader<'_, '_> {
    /// `Q1 collector base emitter [substrate] model [area] [options]`.
    pub(crate) fn bipolar(&mut self, element: &Element) -> Parsed<Plan> {
        let mut cursor = element.cursor();
        let (nodes, card) = self.device(&mut cursor, (3, 4), &["npn", "pnp"])?;
        self.level(&card, &[1])?;
        let npn = card.kind == "npn";
        let options = ("bipolar_transistor", &["area"][..], 2);
        let (mut own, start) = Device::begin(self, element, &mut cursor, card, options)?;
        own.option(&AREA)?;
        own.parameters(&[&PARAMETERS])?;
        own.limit(&["rbm"], Range::NotNegative)?;
        own.sheet.define("s", if npn { "1" } else { "-1" })?;
        let pins = [("c", &nodes[0]), ("b", &nodes[1]), ("e", &nodes[2])];
        let [c, b, e] = pins.map(|(name, node)| own.pin(name, node));
        let (c, b, e) = (c?, b?, e?);
        let s = own.pin("s", nodes.get(3).map_or("0", |node| node))?;
        let inner = Inner {
            c: own.behind((c, "ci"), ("rc", "rc*(1 + trc1*rise + trc2*rise*rise)/area"))?,
            b: if own.has("rb")? {
                own.sheet.c.node("bi", own.reader.maker.electrical)?
            } else {
                b
            },
            e: own.behind((e, "ei"), ("re", "re*(1 + tre1*rise + tre2*rise*rise)/area"))?,
            outer: b,
            s,
        };
        own.bipolar_starts(start)?;
        own.sheet.voltage("vbe", inner.b, inner.e)?;
        own.sheet.voltage("vbc", inner.b, inner.c)?;
        own.sheet.defines(&[("be", "s*vbe"), ("bc", "s*vbc")])?;
        own.bipolar_currents()?;
        own.bipolar_charges()?;
        own.bipolar_flows(&inner, npn)?;
        own.finish()
    }
}

impl Device<'_, '_, '_> {
    /// `ic=vbe, vce`.
    fn bipolar_starts(&mut self, start: Vec<crate::expression::Tree>) -> Parsed<()> {
        let mut start = start.into_iter();
        let (be, ce) = (start.next(), start.next());
        let bc = match (&be, &ce) {
            (Some(be), Some(ce)) => Some(formula("a - b", &[("a", be), ("b", ce)], &self.at)?),
            _ => None,
        };
        self.start("vbe", be, (1, 2));
        self.start("vbc", bc, (1, 0));
        Ok(())
    }

    /// Defines the currents `icc` into the collector and `ibb` into the base,
    /// without charges.
    fn bipolar_currents(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("growth", "(ratio - 1)*eg/vt + xti*ln(ratio)"),
            ("gain", "exp(xtb*ln(ratio))"),
            ("isat", "is*area*exp(growth)"),
            ("cbe", "junction(be, isat, nf*vt)"),
            ("cbc", "junction(bc, isat, nr*vt)"),
            ("cben", "0"),
            ("cbcn", "0"),
            ("early", "1"),
            ("high", "0"),
        ])?;
        if self.has("ise")? {
            let text = "junction(be, ise*area*exp(growth/ne)/gain, ne*vt)";
            self.sheet.define("cben", text)?;
        }
        if self.has("isc")? {
            let text = "junction(bc, isc*area*exp(growth/nc)/gain, nc*vt)";
            self.sheet.define("cbcn", text)?;
        }
        for (name, text) in [("vaf", "early - bc/vaf"), ("var", "early - be/var")] {
            if self.has(name)? {
                self.sheet.define("early", text)?;
            }
        }
        for (name, text) in [("ikf", "high + cbe/(ikf*area)"), ("ikr", "high + cbc/(ikr*area)")] {
            if self.has(name)? {
                self.sheet.define("high", text)?;
            }
        }
        let root = if self.given(&["nkf", "nk"]) {
            "raised(max(1 + 4*high, 0), nkf)"
        } else {
            "sqrt(max(1 + 4*high, 0))"
        };
        let bends = self.has("ikf")? || self.has("ikr")?;
        self.sheet.define("root", if bends { root } else { "1" })?;
        self.sheet.defines(&[
            ("qb", "(1 + root)/(2*early)"),
            ("ibc", "cbc/(br*gain) + cbcn + gmin*bc"),
            ("icc", "(cbe - cbc)/qb - ibc"),
            ("ibb", "cbe/(bf*gain) + cben + gmin*be + ibc"),
        ])
    }

    /// Defines the currents into the charges: `ide` and `idc` from the inner base
    /// to the emitter and collector, `i_bx` from the outer base to the collector.
    fn bipolar_charges(&mut self) -> Parsed<()> {
        self.sheet.defines(&[("qbe", "0"), ("qbc", "0"), ("limit", "min(fc, 0.95)")])?;
        let (mut emitter, mut collector) = (Vec::new(), Vec::new());
        if self.has("tf")? {
            self.sheet.define("spread", "1")?;
            if self.has("xtf")? {
                self.sheet.define("spread", "1 + xtf")?;
                if self.has("vtf")? {
                    self.sheet.define("spread", "1 + xtf*limexp(bc/(1.44*vtf))")?;
                }
                if self.has("itf")? {
                    self.sheet.defines(&[
                        ("share", "max(cbe, 0)/(max(cbe, 0) + itf*area)"),
                        ("spread", "1 + (spread - 1)*square(share)"),
                    ])?;
                }
            }
            emitter.push("tf");
            self.sheet.define("qbe", "tf*(cbe*if(be > 0, spread/qb, 1) + gmin*be)")?;
        }
        if self.has("tr")? {
            collector.push("tr");
            self.sheet.define("qbc", "tr*(cbc + gmin*bc)")?;
        }
        if self.has("cje")? {
            emitter.push("cje*area");
            self.sheet.defines(&[
                ("cjet", "widened(cje, mje, vje, t, tn)*area"),
                ("qbe", "qbe + depletion(be, cjet, warmed(vje, t, tn), mje, limit)"),
            ])?;
        }
        if self.has("cjc")? {
            self.sheet.defines(&[
                ("cjct", "widened(cjc, mjc, vjc, t, tn)*area"),
                ("vjct", "warmed(vjc, t, tn)"),
                ("qbc", "qbc + xcjc*depletion(bc, cjct, vjct, mjc, limit)"),
            ])?;
            collector.push("cjc*area");
        }
        self.charging("ide", "qbe", &emitter.join(" + "))?;
        self.charging("idc", "qbc", &collector.join(" + "))
    }

    /// The current through the base resistance, which falls if much current flows.
    fn base_resistance(&mut self) -> Parsed<()> {
        let least = if self.trees.contains_key("rbm") && self.has("rbm")? { "rbm" } else { "rb" };
        self.sheet.defines(&[
            ("rbt", "rb*(1 + trb1*rise + trb2*rise*rise)/area"),
            ("rbl", &format!("{least}*(1 + trm1*rise + trm2*rise*rise)/area")),
        ])?;
        if self.has("irb")? {
            self.sheet.defines(&[
                ("much", "max(abs(ibb)/(irb*area), 1e-9)"),
                ("z", "(sqrt(1 + 14.59025*much) - 1)/(2.4317*sqrt(much))"),
                ("rbb", "rbl + 3*(rbt - rbl)*(tan(z) - z)/(z*square(tan(z)))"),
            ])
        } else {
            self.sheet.define("rbb", "rbl + (rbt - rbl)/qb")
        }
    }

    /// Connects everything.
    fn bipolar_flows(&mut self, inner: &Inner, npn: bool) -> Parsed<()> {
        let Inner { c, b, e, outer, .. } = *inner;
        self.sheet.flow("i_ce", (c, e), "mult*s*(icc - idc)")?;
        self.sheet.flow("i_be", (b, e), "mult*s*(ibb + ide + idc)")?;
        let (mut collector, mut base) = ("i_ce".to_owned(), "i_be".to_owned());
        if self.has("rb")? {
            self.base_resistance()?;
            self.sheet.resistance("i_bi", (outer, b), "rbb/mult")?;
            base = String::from("i_bi");
            if self.has("cjc")? {
                self.sheet.voltage("vbx", outer, c)?;
                self.start("vbx", None, (1, 0));
                self.sheet.define("qbx", "(1 - xcjc)*depletion(s*vbx, cjct, vjct, mjc, limit)")?;
                self.charging("idx", "qbx", "cjc*area")?;
                self.sheet.flow("i_bx", (outer, c), "mult*s*idx")?;
                base += " + i_bx";
                collector += " - i_bx";
            }
        } else if self.has("cjc")? {
            self.sheet.define("qbx", "(1 - xcjc)*depletion(bc, cjct, vjct, mjc, limit)")?;
            self.charging("idx", "qbx", "cjc*area")?;
            self.sheet.flow("i_bx", (outer, c), "mult*s*idx")?;
            base += " + i_bx";
            collector += " - i_bx";
        }
        let vertical = self.bipolar_substrate(inner, npn)?;
        if vertical {
            collector += " - i_sub";
        } else {
            base += " - i_sub";
        }
        // With a resistance, everything passes through it.
        let collector = if self.has("rc")? { "i_ci" } else { &collector };
        let base = if self.has("rb")? {
            if self.has("cjc")? { "i_bi + i_bx" } else { "i_bi" }
        } else {
            &base
        };
        self.sheet.show("i", "A", collector)?;
        self.sheet.show("ib", "A", base)?;
        self.sheet.show("ie", "A", "-i - ib - i_sub")
    }

    /// The junction between the substrate and the collector, or the base of a
    /// lateral transistor. Returns whether the transistor is vertical.
    fn bipolar_substrate(&mut self, inner: &Inner, npn: bool) -> Parsed<bool> {
        let vertical = match self.trees.get("subs").cloned() {
            Some(tree) => self.reader.fixed(&tree)? > 0.0,
            None => npn,
        };
        let near = if vertical { inner.c } else { inner.b };
        self.sheet.voltage("vsub", inner.s, near)?;
        self.start("vsub", None, (3, usize::from(!vertical)));
        // The substrate is of the type of the base of a vertical transistor.
        let along = vertical == npn;
        self.sheet.defines(&[
            ("sub", if along { "vsub" } else { "-vsub" }),
            ("ds", "0"),
            ("ids", "0"),
        ])?;
        if self.has("iss")? {
            self.sheet.define("ds", "junction(sub, iss*area*exp(growth), ns*vt)")?;
        }
        if self.has("cjs")? {
            self.sheet.defines(&[
                ("cjst", "widened(cjs, mjs, vjs, t, tn)*area"),
                ("qs", "depletion(sub, cjst, warmed(vjs, t, tn), mjs, 0)"),
            ])?;
            self.charging("ids", "qs", "cjs*area")?;
        }
        let sign = if along { "mult" } else { "-mult" };
        let text = format!("{sign}*(ds + gmin*sub + ids)");
        self.sheet.flow("i_sub", (inner.s, near), &text)?;
        Ok(vertical)
    }
}
