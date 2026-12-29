//! Lines that hang at rest, and how they hold a body.
//!
//! The equations are those of a uniform elastic line that hangs in water, of
//! which a part may lie on the seabed. J. M. Jonkman, *Dynamics Modeling and
//! Loads Analysis of an Offshore Floating Wind Turbine*, NREL/TP-500-41958
//! (2007), section 2.5.2. A line cannot push or bend.

use rustscape_ir::Diagnostic;

use crate::numbers::Matrix;
use crate::unusable;

/// A uniform elastic line in water.
///
/// ```
/// use rustscape_waves::Catenary;
///
/// // A chain with 902.2 m from an anchor to a point 848.67 m away, 250 m above it.
/// let chain = Catenary::new(902.2, 698.094, 384.243e6);
/// let hanging = chain.hang(848.67, 250.0, true)?;
/// // Three of them pull a platform down with 1607 kN.
/// assert!((3.0 * hanging.vertical / 1607e3 - 1.0).abs() < 1e-3);
/// assert!(hanging.lying > 0.0 && hanging.tension() > hanging.horizontal);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Catenary {
    /// Its length without tension in m.
    pub length: f64,
    /// What a metre of it weighs in the water, in N/m. It is below zero for a line
    /// that floats up.
    pub weight: f64,
    /// Its stiffness in N: the tension for which it would have twice its length.
    pub stiffness: f64,
    /// The friction of the part on the seabed, as a part of its weight.
    pub friction: f64,
}

/// How a [`Catenary`] hangs between an anchor and a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hanging {
    line: Catenary,
    /// The level distance that was asked for.
    away: f64,
    /// The level force in N on the point, towards the anchor.
    pub horizontal: f64,
    /// The force in N on the point, downwards.
    pub vertical: f64,
    /// How many metres of the line lie on the seabed.
    pub lying: f64,
    /// How the two forces grow, in N/m: the rows are for the level and the
    /// vertical force, the columns for the level and the vertical distance.
    pub growth: [[f64; 2]; 2],
}

/// Two distances for two forces, and how they change with these.
struct Reach {
    away: f64,
    up: f64,
    by_level: [f64; 2],
    by_upright: [f64; 2],
}

/// Where a rising function is zero. It gives a value and a slope, and is
/// searched around `start` in growing steps.
fn root(own: impl Fn(f64) -> (f64, f64), start: f64, step: f64) -> Option<f64> {
    let (mut low, mut high) = (start, start);
    let mut wide = step;
    while own(low).0 > 0.0 {
        (high, low) = (low, low - wide);
        wide *= 2.0;
        if !low.is_finite() {
            return None;
        }
    }
    wide = step;
    // Values that are not numbers end the search as well.
    while high <= low || own(high).0 < 0.0 {
        high += wide;
        wide *= 2.0;
        if !high.is_finite() {
            return None;
        }
    }
    let mut x = f64::midpoint(low, high);
    for _ in 0..200 {
        let (value, slope) = own(x);
        if value > 0.0 {
            high = x;
        } else {
            low = x;
        }
        let next = x - value / slope;
        // Close to a slope of zero, Newton's method leaves the interval.
        let next = if next > low && next < high { next } else { f64::midpoint(low, high) };
        if (next - x).abs() <= f64::EPSILON * (x.abs() + step * 1e-6) || value == 0.0 {
            return Some(if value == 0.0 { x } else { next });
        }
        x = next;
    }
    x.is_finite().then_some(x)
}

impl Catenary {
    /// A line from its length in m, its weight in the water in N/m, and its
    /// stiffness in N, which is Young's modulus times its cross section.
    #[must_use]
    pub fn new(length: f64, weight: f64, stiffness: f64) -> Self {
        Self { length, weight, stiffness, friction: 0.0 }
    }

    /// Sets the friction of the part on the seabed, as a part of its weight. It
    /// only lowers the tension of that part.
    #[must_use]
    pub fn rubbing(mut self, friction: f64) -> Self {
        self.friction = friction;
        self
    }

    /// How far a line with a weight reaches with these forces at its end.
    fn reach(&self, level: f64, upright: f64, grounded: bool) -> Reach {
        let Self { length, weight, stiffness, friction } = *self;
        let above = upright - weight * length;
        let (u, v) = (upright / level, above / level);
        let (r, s) = ((1.0 + u * u).sqrt(), (1.0 + v * v).sqrt());
        if !grounded || above >= 0.0 {
            // Without the difference of two numbers that are almost the same.
            let between = weight * length / level;
            let turned = if u * v > 0.0 {
                libm::asinh(between * (u + v) / (u * s + v * r))
            } else {
                libm::asinh(u) - libm::asinh(v)
            };
            let risen = between * (u + v) / (r + s);
            let mixed = (1.0 / r - 1.0 / s) / weight;
            let sines = u / r - v / s;
            return Reach {
                away: level / weight * turned + level * length / stiffness,
                up: level / weight * risen + (upright - 0.5 * weight * length) * length / stiffness,
                by_level: [(turned - sines) / weight + length / stiffness, mixed],
                by_upright: [mixed, sines / weight + length / stiffness],
            };
        }
        if upright <= 0.0 {
            // Below the seabed there is nothing; this only keeps the way back.
            return Reach {
                away: length * (1.0 + level / stiffness),
                up: upright / weight,
                by_level: [length / stiffness, 0.0],
                by_upright: [0.0, 1.0 / weight],
            };
        }
        let lying = length - upright / weight;
        let turned = libm::asinh(u);
        let mixed = (1.0 / r - 1.0) / weight;
        let mut own = Reach {
            away: lying + level / weight * turned + level * length / stiffness,
            up: level / weight * u * u / (1.0 + r) + upright * upright / (2.0 * stiffness * weight),
            by_level: [(turned - u / r) / weight + length / stiffness, mixed],
            by_upright: [mixed, u / (r * weight) + upright / (stiffness * weight)],
        };
        let rub = friction * weight;
        if rub > 0.0 {
            // The part next to the anchor may have no tension at all.
            if lying * rub <= level {
                own.away -= rub * lying * lying / (2.0 * stiffness);
                own.by_upright[0] += friction * lying / stiffness;
            } else {
                own.away -= level * (lying - 0.5 * level / rub) / stiffness;
                own.by_level[0] -= (lying - level / rub) / stiffness;
                own.by_upright[0] += level / (weight * stiffness);
            }
        }
        own
    }

    /// How the line hangs from an anchor to a point that is `away` from it in the
    /// level direction and `up` above it. If the anchor is on the seabed, a part
    /// of the line can lie there.
    ///
    /// # Errors
    ///
    /// Fails for numbers that no line can have, and for a point below the seabed.
    pub fn hang(&self, away: f64, up: f64, on_seabed: bool) -> Result<Hanging, Diagnostic> {
        let Self { length, weight, stiffness, friction } = *self;
        let positive = |x: f64| x > 0.0 && x.is_finite();
        if !(positive(length) && positive(stiffness) && weight.is_finite()) {
            let why = "a line needs a length and a stiffness above zero, and a weight";
            return Err(unusable(why));
        }
        if !(friction >= 0.0 && friction.is_finite()) {
            return Err(unusable("the friction of a line is not negative"));
        }
        if !(away >= 0.0 && away.is_finite() && up.is_finite()) {
            return Err(unusable("a line ends at a finite distance that is not negative"));
        }
        let grounded = on_seabed && weight > 0.0;
        if grounded && up < 0.0 {
            return Err(unusable("the line ends below the seabed on which its anchor is"));
        }
        if weight == 0.0 {
            return Ok(self.straight(away, up));
        }
        if weight < 0.0 {
            // It is a heavy line seen in a mirror.
            let other = Self { weight: -weight, friction: 0.0, ..*self };
            let own = other.hang(away, -up, false)?;
            let [[a, b], [c, d]] = own.growth;
            return Ok(Hanging {
                line: *self,
                vertical: -own.vertical,
                growth: [[a, -b], [-c, d]],
                ..own
            });
        }
        if grounded {
            // What hangs straight down, while the rest is loose.
            let upright = 2.0 * weight * up / (1.0 + (1.0 + 2.0 * weight * up / stiffness).sqrt());
            let lying = length - upright / weight;
            if lying >= 0.0 && away <= lying {
                let growth = weight / (1.0 + upright / stiffness);
                return Ok(Hanging {
                    line: *self,
                    away,
                    horizontal: 0.0,
                    vertical: upright,
                    lying,
                    growth: [[0.0, 0.0], [0.0, growth]],
                });
            }
        }
        // Both halves beside each other are the limit of a small distance.
        let wanted = away.max(1e-9 * length);
        let whole = weight * length;
        let upright = |level: f64| {
            let start = 0.5 * whole + level * up / wanted;
            root(
                |own| {
                    let reach = self.reach(level, own, grounded);
                    (reach.up - up, reach.by_upright[1])
                },
                start,
                whole + 1e-3 * start.abs(),
            )
        };
        let level = root(
            |own| {
                let level = libm::exp(own);
                let Some(upright) = upright(level) else { return (f64::NAN, f64::NAN) };
                let Reach { away, by_level, by_upright, .. } = self.reach(level, upright, grounded);
                let slope = by_level[0] - by_upright[0] * by_level[1] / by_upright[1];
                (away - wanted, slope * level)
            },
            libm::log(whole),
            1.0,
        );
        let level = level.map(libm::exp);
        let (Some(level), Some(upright)) = (level, level.and_then(upright)) else {
            return Err(unusable("this line has no position of rest with a finite tension"));
        };
        let own = self.reach(level, upright, grounded);
        let ([a, c], [b, d]) = (own.by_level, own.by_upright);
        let whole = a * d - b * c;
        Ok(Hanging {
            line: *self,
            away,
            horizontal: level,
            vertical: upright,
            lying: if grounded { (length - upright / weight).max(0.0) } else { 0.0 },
            growth: [[d / whole, -b / whole], [-c / whole, a / whole]],
        })
    }

    /// A line without weight.
    fn straight(&self, away: f64, up: f64) -> Hanging {
        let far = libm::hypot(away, up);
        let tension = self.stiffness * (far / self.length - 1.0).max(0.0);
        let mut own = Hanging {
            line: *self,
            away,
            horizontal: 0.0,
            vertical: 0.0,
            lying: 0.0,
            growth: [[0.0; 2]; 2],
        };
        if tension > 0.0 {
            let (x, z) = (away / far, up / far);
            (own.horizontal, own.vertical) = (tension * x, tension * z);
            let (along, across) = (self.stiffness / self.length, tension / far);
            let mixed = (along - across) * x * z;
            own.growth =
                [[along * x * x + across * z * z, mixed], [mixed, along * z * z + across * x * x]];
        }
        own
    }

    /// The forces of the line over a grid of distances, as a table of
    /// `rustscape-multibody` takes them: for each height one row with a value for
    /// each level distance. The first list has the level forces and the second one
    /// the forces downwards.
    ///
    /// # Errors
    ///
    /// Fails if [`hang`](Self::hang) does for one of the points.
    pub fn table(
        &self,
        distances: &[f64],
        heights: &[f64],
        on_seabed: bool,
    ) -> Result<[Vec<f64>; 2], Diagnostic> {
        let mut found = [Vec::new(), Vec::new()];
        for up in heights {
            for away in distances {
                let own = self.hang(*away, *up, on_seabed)?;
                found[0].push(own.horizontal);
                found[1].push(own.vertical);
            }
        }
        Ok(found)
    }
}

impl Hanging {
    /// The tension at the point in N.
    #[must_use]
    pub fn tension(&self) -> f64 {
        libm::hypot(self.horizontal, self.vertical)
    }

    /// The tension at the anchor in N.
    #[must_use]
    pub fn anchor_tension(&self) -> f64 {
        let Catenary { length, weight, friction, .. } = self.line;
        if self.lying > 0.0 {
            return (self.horizontal - friction * weight * self.lying).max(0.0);
        }
        libm::hypot(self.horizontal, self.vertical - weight * length)
    }

    /// How far from the anchor a point of the part on the seabed is, where friction
    /// lowers the tension towards the anchor.
    fn grounded(&self, along: f64) -> f64 {
        let Catenary { weight, stiffness, friction, .. } = self.line;
        let tension = |along: f64| self.horizontal - friction * weight * (self.lying - along);
        // Next to the anchor there may be no tension.
        let tight = if tension(0.0) >= 0.0 {
            along
        } else {
            (along - self.lying + self.horizontal / (friction * weight)).max(0.0)
        };
        along + 0.5 * tight * (tension(along) + tension(along - tight)) / stiffness
    }

    /// Where a point of the line is, seen from the anchor: its level distance and
    /// its height. `along` is the length of the line without tension from the
    /// anchor to this point.
    #[must_use]
    pub fn at(&self, along: f64) -> [f64; 2] {
        let Catenary { length, weight, stiffness, .. } = self.line;
        let level = self.horizontal;
        if weight == 0.0 || (level == 0.0 && self.lying == 0.0) {
            let part = along / length;
            let up = if self.tension() > 0.0 {
                let far = length * (1.0 + self.tension() / stiffness);
                far * self.vertical / self.tension()
            } else {
                0.0
            };
            return [self.away * part, up * part];
        }
        if self.lying > 0.0 {
            // On the seabed it is stretched by the level force alone.
            let more = along - self.lying;
            if more <= 0.0 {
                let end =
                    if level > 0.0 { self.grounded(along) } else { self.away * along / self.lying };
                return [end, 0.0];
            }
            let up = 0.5 * weight * more * more / stiffness;
            if level == 0.0 {
                return [self.away, more + up];
            }
            let slope = weight * more / level;
            let turned = libm::asinh(slope) / weight + more / stiffness;
            let risen = (1.0 + slope * slope).sqrt() - 1.0;
            let first = self.grounded(self.lying);
            return [first + level * turned, level / weight * risen + up];
        }
        let above = self.vertical - weight * length;
        let (first, own) = (above / level, (above + weight * along) / level);
        let turned = libm::asinh(own) - libm::asinh(first);
        let risen = (1.0 + own * own).sqrt() - (1.0 + first * first).sqrt();
        let stretched = (above + 0.5 * weight * along) * along / stiffness;
        [level / weight * turned + level * along / stiffness, level / weight * risen + stretched]
    }
}

/// A [`Catenary`] from an anchor to a point on a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MooredLine {
    /// The line.
    pub line: Catenary,
    /// Where its anchor is, seen from the ground.
    pub anchor: [f64; 3],
    /// Where it holds the body, seen from the ground while the body rests.
    pub fairlead: [f64; 3],
}

impl MooredLine {
    /// Whether the anchor is on the seabed, at the height `-depth`.
    pub(crate) fn on_seabed(&self, depth: f64) -> Result<bool, Diagnostic> {
        let deep = self.anchor[2] + depth;
        let near = 1e-6 * (1.0 + depth.abs());
        if deep < -near {
            return Err(unusable("the anchor is below the seabed"));
        }
        Ok(deep <= near)
    }
}

/// What lines do to a body near a position: its forces there, and how they change.
#[derive(Debug, Clone, PartialEq)]
pub struct Holding {
    /// Six rows of the forces against six small motions, along and about the axes
    /// of the ground, in N/m, N and N*m. It is symmetric.
    pub stiffness: Matrix,
    /// The force on the body at rest in N.
    pub force: [f64; 3],
    /// The moment on it at rest in N*m, about the point that is at `rest`.
    pub moment: [f64; 3],
}

impl Holding {
    /// The sum of several lines, for motions of a point that is at `rest`. Anchors
    /// at the height `-depth` are on the seabed.
    ///
    /// The matrix is that of the energy of all lines. It has the part by which the
    /// arms of the forces change when the body turns, so that it is right for a
    /// body that keeps its weight and its lift.
    ///
    /// # Errors
    ///
    /// Fails if a line has no position of rest; the message says which.
    pub fn new(lines: &[MooredLine], rest: [f64; 3], depth: f64) -> Result<Self, Diagnostic> {
        let mut stiffness = Matrix::zeros(6, 6);
        let mut force = [0.0; 6];
        for (number, own) in lines.iter().enumerate() {
            let [x, y, z]: [f64; 3] = std::array::from_fn(|k| own.fairlead[k] - own.anchor[k]);
            let far = libm::hypot(x, y);
            let on_seabed = own.on_seabed(depth).map_err(|mut error| {
                error.message = format!("line {}: {}", number + 1, error.message);
                error
            })?;
            let hanging = own.line.hang(far, z, on_seabed).map_err(|mut error| {
                error.message = format!("line {}: {}", number + 1, error.message);
                error
            })?;
            let ahead = if far > 0.0 { [x / far, y / far] } else { [1.0, 0.0] };
            let [[level, over], [under, upright]] = hanging.growth;
            // Friction on the seabed makes a small difference between both.
            let mixed = f64::midpoint(over, under);
            let aside = if far > 0.0 { hanging.horizontal / far } else { level };
            let mut own_growth = [[0.0; 3]; 3];
            for i in 0..2 {
                for k in 0..2 {
                    let same = if i == k { aside } else { 0.0 };
                    own_growth[i][k] = same + (level - aside) * ahead[i] * ahead[k];
                }
                (own_growth[i][2], own_growth[2][i]) = (mixed * ahead[i], mixed * ahead[i]);
            }
            own_growth[2][2] = upright;
            let pull =
                [-hanging.horizontal * ahead[0], -hanging.horizontal * ahead[1], -hanging.vertical];
            let arm: [f64; 3] = std::array::from_fn(|k| own.fairlead[k] - rest[k]);
            // How the point moves for each of the six motions.
            let [rx, ry, rz] = arm;
            let ways = [
                [1.0, 0.0, 0.0, 0.0, rz, -ry],
                [0.0, 1.0, 0.0, -rz, 0.0, rx],
                [0.0, 0.0, 1.0, ry, -rx, 0.0],
            ];
            for i in 0..6 {
                force[i] += (0..3).map(|k| ways[k][i] * pull[k]).sum::<f64>();
                for n in 0..6 {
                    let row = |k: usize| (0..3).map(|m| own_growth[k][m] * ways[m][n]).sum::<f64>();
                    stiffness[(i, n)] += (0..3).map(|k| ways[k][i] * row(k)).sum::<f64>();
                }
            }
            let inner: f64 = (0..3).map(|k| arm[k] * pull[k]).sum();
            for i in 0..3 {
                for k in 0..3 {
                    let same = if i == k { inner } else { 0.0 };
                    let both = f64::midpoint(pull[i] * arm[k], arm[i] * pull[k]);
                    stiffness[(3 + i, 3 + k)] += same - both;
                }
            }
        }
        // Sums have small errors, and only a matrix that is even gives back all.
        for i in 0..6 {
            for k in 0..i {
                let mean = f64::midpoint(stiffness[(i, k)], stiffness[(k, i)]);
                (stiffness[(i, k)], stiffness[(k, i)]) = (mean, mean);
            }
        }
        let [x, y, z, roll, pitch, yaw] = force;
        Ok(Self { stiffness, force: [x, y, z], moment: [roll, pitch, yaw] })
    }
}
