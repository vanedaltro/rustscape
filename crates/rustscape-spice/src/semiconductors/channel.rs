//! The channel of a field effect transistor at each level.
//!
//! Each level defines `channel`, the current from drain to source, `von`, the
//! voltage at which the gate turns it on, and `vdsat`, at which it saturates, from
//! the voltages `on` (gate), `ds` (drain) and `back` (bulk) to the source.

use super::Device;
use crate::deck::Parsed;

impl Device<'_, '_, '_> {
    /// The square law of Shichman and Hodges (IEEE J. Solid-State Circuits 3,
    /// 1968).
    pub(super) fn first_level(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("surface", "if(back <= 0, sqrt(max(phit - back, 0)), max(root - back/(2*root), 0))"),
            ("von", "vbi + gamma*surface"),
            ("vdsat", "max(on - von, 0)"),
            ("vx", "min(ds, vdsat)"),
            ("channel", "beta*(1 + lambda*ds)*vx*(vdsat - vx/2)"),
        ])
    }

    /// The equation of Ihantola and Moll (Solid-State Electronics 7, 1964) with
    /// the charge of the bulk along the channel, and with the effects of small
    /// sizes and high fields as in ERL-M80/7, section 3.
    pub(super) fn second_level(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("least", "phit - back"),
            ("surface", "if(back <= 0, sqrt(max(least, 0)), root/(1 + back/(2*phit)))"),
            ("drain", "if(ds >= back, sqrt(max(least + ds, 0)), root/(1 + (back - ds)/(2*phit)))"),
            ("narrow", "0"),
            ("short", "gamma"),
        ])?;
        if self.has("delta")? {
            self.sheet.define("narrow", "delta*pi*eps/(4*cox*we)")?;
        }
        self.sheet.defines(&[("eta", "1 + narrow"), ("vbin", "vbi + narrow*least")])?;
        if self.has("xj")? {
            // Drain and source take over a part of the charge of the bulk.
            self.sheet.defines(&[
                ("shared", "xj/(2*le)"),
                ("near", "shared*(sqrt(1 + 2*xd*surface/xj) - 1)"),
                ("far", "shared*(sqrt(1 + 2*xd*drain/xj) - 1)"),
                ("short", "gamma*(1 - near - far)"),
            ])?;
        }
        self.sheet.defines(&[
            ("vth", "vbin + short*surface"),
            ("von", "vth"),
            // With a positive bulk, `surface` is not the root any more, and the
            // charge at the source vanishes at another voltage than `von`.
            ("begin", "vbin + short*sqrt(max(least, 0))"),
        ])?;
        let weak = self.has("nfs")?;
        if weak {
            self.weak_inversion()?;
        }
        if weak || self.has("vmax")? {
            self.sheet.define("begin", "von")?;
        }
        self.sheet.defines(&[("x", "max(on, begin)"), ("slow", "1")])?;
        if self.has("uexp")? {
            let text = "raised(min(ucrit*100*eps/(cox*max(on - von, 1e-12)), 1), uexp)";
            self.sheet.define("slow", text)?;
        }
        self.second_saturation()?;
        self.second_length()?;
        self.sheet.defines(&[
            ("vx", "min(ds, vdsat)"),
            ("end", "if(ds >= vdsat, sat3, drain)"),
            ("bulk", "2/3*short*(cube(end) - cube(surface))"),
            ("channel", "beta*slow/shrink*((x - vbin - eta*vx/2)*vx - bulk)"),
        ])?;
        let below = if weak { "exp(min((on - von)/swing, 0))" } else { "if(on > begin, 1, 0)" };
        self.sheet.define("channel", &format!("channel*{below}"))
    }

    /// Below the threshold, the current falls exponentially (Swanson and Meindl,
    /// IEEE J. Solid-State Circuits 7, 1972).
    fn weak_inversion(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("steep", "if(back <= 0, -1/(2*surface), -square(surface)/(2*phit*root))"),
            ("change", "0"),
        ])?;
        if self.has("xj")? {
            self.sheet.defines(&[
                ("steepd", "if(ds >= back, -1/(2*drain), -square(drain)/(2*phit*root))"),
                (
                    "change",
                    "-gamma*xd/(2*le)*(steep/sqrt(1 + 2*xd*surface/xj) \
                     + steepd/sqrt(1 + 2*xd*drain/xj))",
                ),
            ])?;
        }
        self.sheet.defines(&[
            ("swing", "vt*(1 + q*nfs*1e4/cox - (short*steep + change*surface) + narrow)"),
            ("von", "von + swing"),
        ])
    }

    /// Where the charge at the drain vanishes, or where the carriers reach their
    /// highest speed. The latter leads to an equation of the fourth degree (Baum
    /// and Beneking, IEEE Trans. Electron Devices 17, 1970).
    fn second_saturation(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("ge", "max(short/eta, 0)"),
            ("way", "(x - vbin)/eta"),
            ("total", "max(way + least, 0)"),
            ("vdsat", "max(way + ge*(ge - sqrt(ge*ge + 4*total))/2, 0)"),
        ])?;
        if self.has("vmax")? {
            self.sheet.defines(&[
                ("speed", "vmax*le/(uo*1e-4*slow)"),
                ("b3", "ge*4/3"),
                ("b2", "-2*(total + speed)"),
                ("b1", "-2*ge*speed"),
                ("b0", "2*total*(least + speed) - least*least - 4/3*ge*cube(surface)"),
                // The solution lies between the source and the drain where the
                // charge vanishes. It is positive below and negative above.
                // With a positive bulk, `surface` is no longer the root, and the
                // solution can lie anywhere.
                ("low", "max(surface, 1e-6)"),
                ("high", "max(sqrt(max(vdsat + least, 0)), low)"),
                ("r", "if(back > 0, sqrt(max(vdsat + least, 1e-12)), low)"),
            ])?;
            // Newton's method, but never beyond what is known already.
            for _ in 0..10 {
                self.sheet.defines(&[
                    ("miss", "(((r + b3)*r + b2)*r + b1)*r + b0"),
                    ("low", "if(miss > 0, r, low)"),
                    ("high", "if(miss > 0, high, r)"),
                    ("next", "r - miss/(((4*r + 3*b3)*r + 2*b2)*r + b1)"),
                    ("r", "if(back > 0 || next >= low && next <= high, next, (low + high)/2)"),
                ])?;
            }
            self.sheet.define("vdsat", "max(r*r - least, 0)")?;
        }
        self.sheet.define(
            "sat3",
            "if(vdsat >= back, sqrt(max(least + vdsat, 0)), root/(1 + (back - vdsat)/(2*phit)))",
        )
    }

    /// Above saturation, the channel becomes shorter: `shrink` is the part that
    /// is left.
    fn second_length(&mut self) -> Parsed<()> {
        let doped = self.trees.contains_key("nsub") && self.has("nsub")?;
        let text = if self.has("lambda")? {
            "lambda*ds"
        } else if !doped {
            "0"
        } else if self.has("vmax")? {
            self.sheet
                .defines(&[("xdv", "xd/sqrt(neff)"), ("xlv", "vmax*xdv/(2*uo*1e-4*slow)")])?;
            "xdv/le*(sqrt(xlv*xlv + max(ds - vdsat, 0)) - xlv)"
        } else {
            self.sheet.define("beyond", "(ds - vdsat)/4")?;
            "xd/le*sqrt(beyond + sqrt(1 + square(beyond)))"
        };
        self.sheet.define("less", text)?;
        self.sheet.defines(&[
            ("bound", if doped { "xd*sqrt(warmed(pb, t, tn))" } else { "0.25e-6" }),
            ("left", "le*(1 - less)"),
            // It never vanishes altogether.
            ("shrink", "if(left < bound, bound/(1 + (bound - left)/bound), left)/le"),
        ])
    }

    /// The half empirical model of level 3 with Dang's correction for short
    /// channels (IEEE J. Solid-State Circuits 14, 1979), as in ERL-M80/7,
    /// section 4.
    pub(super) fn third_level(&mut self) -> Parsed<()> {
        self.sheet.defines(&[
            ("surface", "if(back <= 0, sqrt(max(phit - back, 0)), root/(1 + back/(2*phit)))"),
            ("least", "square(surface)"),
            ("part", "1"),
            ("narrow", "delta*pi*eps/(2*cox*we)"),
        ])?;
        let doped = self.trees.contains_key("nsub") && self.has("nsub")?;
        if doped && self.has("xj")? {
            self.sheet.defines(&[
                ("wp", "xd*surface/xj"),
                ("wc", "0.0631353 + 0.8013292*wp - 0.01110777*wp*wp"),
                ("part", "1 - xj/le*((wc + ld/xj)*sqrt(max(1 - square(wp/(1 + wp)), 0)) - ld/xj)"),
            ])?;
        }
        self.sheet.defines(&[
            ("short", "gamma*part"),
            ("body", "short/(4*surface) + narrow"),
            ("charge", "short*surface + narrow*least"),
            ("vth", "vbi - eta*8.15e-22/(cox*cube(le))*ds + charge"),
            ("von", "vth"),
        ])?;
        let weak = self.has("nfs")?;
        if weak {
            self.sheet.defines(&[
                ("swing", "vt*(1 + q*nfs*1e4/cox + charge/(2*least))"),
                ("von", "vth + swing"),
            ])?;
        }
        self.sheet.defines(&[
            ("above", "max(on, von) - vth"),
            ("slow", "1/(1 + theta*above)"),
            ("vdsat", "above/(1 + body)"),
        ])?;
        let fast = self.has("vmax")?;
        if fast {
            self.sheet.defines(&[
                ("vc", "le*vmax/(ut*slow)"),
                ("vdsat", "vdsat + vc - sqrt(square(vdsat) + square(vc))"),
            ])?;
        }
        self.sheet.defines(&[
            ("vx", "min(ds, vdsat)"),
            ("flow", "beta*slow*(above - (1 + body)*vx/2)*vx"),
            ("beyond", "max(ds - vdsat, 0)"),
            ("widens", "square(xd)*kappa"),
        ])?;
        if fast {
            self.sheet.defines(&[
                ("drag", "1/(1 + vx/vc)"),
                ("flow", "flow*drag"),
                // The field at the point where the channel ends.
                ("field", "kappa*vc/(le*max(1 - drag, 1e-12))"),
                ("half", "square(xd)*field/2"),
                ("gone", "widens*beyond/(half + sqrt(square(half) + widens*beyond + 1e-60))"),
            ])?;
        } else {
            // The square begins below saturation already, so that the current has
            // no edge there.
            self.sheet.defines(&[
                ("rate", "vx/max(vdsat, 1e-12)"),
                ("near", "vdsat/8*square(square(square(rate)))"),
                ("gone", "sqrt(widens*(beyond + near) + 1e-60)"),
            ])?;
        }
        self.sheet.defines(&[
            ("gone", "if(gone > le/2, le - le*le/(4*gone), gone)"),
            ("channel", "flow/(1 - gone/le)"),
        ])?;
        let below = if weak { "exp(min((on - von)/swing, 0))" } else { "if(on > von, 1, 0)" };
        self.sheet.define("channel", &format!("channel*{below}"))
    }
}
