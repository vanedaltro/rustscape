//! Writes a body in heave as a component in Scape.

use std::fmt::Write as _;

use rustscape_ir::Diagnostic;

use crate::{Coefficients, Harmonic, Memory, Motion, Sea, Wave, unusable};

/// How many numbers a line of a list has.
const LINE: usize = 5;

/// A body that moves up and down only, with all that the water does to it: added
/// mass, memory, buoyancy and the force of a sea.
///
/// The component can record the force of the sea as `wave` and its height as
/// `surface`, which has the same bits as [`Sea::height`].
///
/// [`Self::text`] makes a component with a mechanical port on the body, from
/// which a spring, a damper or a generator can go to the seabed. The component
/// says what it stores and what it loses, so an account of energy closes: what the
/// waves give is a gain, and what the waves of the body carry away a loss.
#[derive(Debug, Clone, Copy)]
pub struct Heave<'a> {
    /// The name of the component.
    pub name: &'a str,
    /// The coefficients.
    pub coefficients: &'a Coefficients,
    /// The number of the body in them, from zero.
    pub body: usize,
    /// A memory for the heave of this body alone.
    pub memory: &'a Memory,
    /// The mass in kg. Without it, the body has that of the water that it
    /// displaces.
    pub mass: Option<f64>,
    /// The sea. Without it, the water is at rest.
    pub sea: Option<&'a Sea>,
}

impl Heave<'_> {
    /// The text of the component.
    ///
    /// # Errors
    /// Fails if the memory belongs to other motions, if the coefficients lack the
    /// volume or the stiffness of the body, or if they have no wave force for a
    /// wave of the sea.
    pub fn text(&self) -> Result<String, Diagnostic> {
        let own = self.coefficients;
        if !is_name(self.name) {
            return Err(unusable(format!("`{}` cannot be the name of a component", self.name)));
        }
        let Some(body) = own.bodies.get(self.body) else {
            return Err(unusable("there is no such body"));
        };
        let place = Coefficients::place(self.body, Motion::Heave);
        if self.memory.places != [place] {
            return Err(unusable("the memory must be that of the heave of this body alone"));
        }
        let stiffness = body.stiffness.as_ref().map(|own| own[(2, 2)]);
        let stiffness = stiffness.ok_or_else(|| {
            unusable(format!("the file does not have the hydrostatic stiffness of `{}`", body.name))
        })?;
        if !stiffness.is_finite() {
            return Err(unusable(format!("the stiffness of `{}` is not a number", body.name)));
        }
        let area = stiffness / (own.density * own.gravity);
        let size = body.volume.and_then(|volume| extent(volume, area));
        let mass =
            self.mass.or(body.volume.map(|volume| volume * own.density)).ok_or_else(|| {
                unusable(format!("the file does not have the volume of `{}`", body.name))
                    .help("give its mass")
            })?;
        if !(mass > 0.0 && mass.is_finite()) {
            return Err(unusable("the mass of a body must be above zero"));
        }
        let waves = self.sea.map(|sea| Ok::<_, Diagnostic>((sea, sea.force(own, place)?)));
        let waves = waves.transpose()?;
        let mut text = String::new();
        self.write(&mut text, (mass, stiffness, size), waves.as_ref())
            .map_err(|_| unusable("the text cannot be written"))?;
        Ok(text)
    }

    #[expect(clippy::too_many_lines, reason = "it is the text from top to bottom")]
    fn write(
        &self,
        text: &mut String,
        (mass, stiffness, size): (f64, f64, Option<f64>),
        waves: Option<&(&Sea, Vec<Harmonic>)>,
    ) -> std::fmt::Result {
        let (memory, own) = (self.memory, self.coefficients);
        let states = memory.states();
        let added = memory.added_mass_infinite[(0, 0)];
        // The states of the memory are roots of energies. As speeds of a mass that
        // is a power of four they need no rounding.
        let scale =
            if added > 0.0 { libm::exp2(libm::round(0.5 * libm::log2(added))) } else { 1.0 };
        let feel: Vec<f64> = memory.input.values().iter().map(|own| own / scale).collect();
        let give: Vec<f64> = memory.input.values().iter().map(|own| own * scale).collect();
        let estimate = if size.is_some() {
            "
    % The size is an estimate: the height or the width, whichever is less, of a
    % round body with the same volume and the same buoyancy whose sides are
    % straight, half of it under water. A run warns when the body moves by more
    % than a fifth of it."
        } else {
            ""
        };
        writeln!(
            text,
            "component {}
    % Body in heave, with the water around it
    % Made by rustscape from coefficients of {}.
    %
    % Assumptions: linear theory, so the motion is small against the body, and
    % its section at the surface stays the same over the way that it moves. It
    % moves up and down only.
    % Equations: (mass + added)*der(v) = force of the waves - stiffness*z - force
    % of the memory + force at the port. The memory gives out no more energy than
    % it got. Its damping differs from that of the table by at most {:.2} % of
    % the largest one.
    % Energy: stores that of the motion, of the buoyancy and of the memory. What
    % the waves give is a gain, and what the memory takes a loss.{estimate}

    nodes
        R = foundation.mechanical.translational.translational;   % R:top
    end

    parameters
        mass = {{{mass:?}, 'kg'}};   % Mass of the body
        z0 = {{0, 'm'}};   % Height above the position at rest at the start
        added = {{{added:?}, 'kg'}};   % Added mass at infinite frequency
        stiffness = {{{stiffness:?}, 'N/m'}};   % Buoyancy by depth",
            self.name,
            printable(&own.source),
            100.0 * memory.errors.damping,
        )?;
        if let Some(size) = size {
            writeln!(
                text,
                "        size = {{{size:?}, 'm'}};   % Size for the warning about large motions, an \
                 estimate"
            )?;
        }
        writeln!(text, "    end\n\n    parameters(Access = private)")?;
        if states > 0 {
            list(text, "change", memory.state.values(), states, "1/s")?;
            list(text, "feel", &feel, 1, "1/s")?;
            list(text, "give", &give, states, "kg/s")?;
            writeln!(
                text,
                "        share = {{{:?}, 'kg'}};   % Mass that has the energy of x",
                scale * scale
            )?;
        }
        writeln!(text, "    end")?;
        if let Some((sea, forces)) = waves {
            let count = forces.len();
            let part = |pick: fn(&Harmonic) -> f64| forces.iter().map(pick).collect::<Vec<_>>();
            let wave = |pick: fn(&Wave) -> f64| sea.waves.iter().map(pick).collect::<Vec<_>>();
            // Public, so that another sea can take the place of this one.
            writeln!(text, "\n    parameters")?;
            list(text, "frequencies", &wave(|own| own.frequency), count, "rad/s")?;
            list(text, "heights", &wave(|own| own.amplitude), count, "m")?;
            list(text, "phases", &wave(|own| own.phase), count, "rad")?;
            list(text, "forces", &part(|own| own.amplitude), count, "N")?;
            list(text, "delays", &part(|own| own.phase), count, "rad")?;
            if sea.soft_start > 0.0 {
                let time = sea.soft_start;
                writeln!(
                    text,
                    "        soft_start = {{{time:?}, 's'}};   % Time over which the waves grow"
                )?;
            }
            writeln!(text, "    end")?;
        }
        writeln!(
            text,
            "
    variables
        z = {{value = z0, priority = priority.high}};   % Height above the position at rest
        v = {{value = {{0, 'm/s'}}, priority = priority.high}};   % Velocity, up"
        )?;
        if states > 0 {
            writeln!(
                text,
                "        x = {{value = {{zeros({states}, 1), 'm/s'}}, priority = priority.high}};   \
                 % Memory of the water"
            )?;
        }
        if waves.is_some() {
            writeln!(text, "        surface = {{0, 'm'}};   % Height of the waves at the origin")?;
            writeln!(text, "        wave = {{0, 'N'}};   % Force of the waves")?;
        }
        writeln!(
            text,
            "        f = {{0, 'N'}};   % Force at the port
    end"
        )?;
        if size.is_some() {
            writeln!(
                text,
                "
    variables(Event = true, Access = private)
        far = 0;   % Whether the body was too far from its rest
    end

    events
        when edge(abs(z) > size/5)
            far = 1;
        end
    end"
            )?;
        }
        let (stored, lost) = if states > 0 {
            (" + share*(x'*x)/2", "-share*(x'*change*x)")
        } else {
            ("", "{0, 'W'}")
        };
        let gain = if waves.is_some() { " - wave*v" } else { "" };
        writeln!(
            text,
            "
    intermediates(Access = private, Energy = stored)
        moving = (mass + added)*v^2/2 + stiffness*z^2/2{stored};
    end"
        )?;
        if states > 0 || waves.is_some() {
            writeln!(
                text,
                "
    intermediates(Access = private, Energy = lost)
        sent = {lost}{gain};
    end"
            )?;
        }
        writeln!(
            text,
            "

    branches
        f : R.f -> *;
    end

    equations
        v == R.v;
        v == der(z);"
        )?;
        let mut force = String::from("f == (mass + added)*der(v) + stiffness*z");
        if states > 0 {
            writeln!(text, "        der(x) == change*x + feel*v;")?;
            force += " + give*x";
        }
        if let Some((sea, _)) = waves {
            force += " - wave;";
            let sums = [
                ("surface", "sum(heights .* cos(frequencies*time + phases))"),
                ("wave", "sum(forces .* cos(frequencies*time + delays))"),
            ];
            if sea.soft_start > 0.0 {
                writeln!(text, "        if time < soft_start")?;
                for (name, sum) in sums {
                    writeln!(
                        text,
                        "            {name} == {sum}*(0.5 - 0.5*cos({{pi, 'rad'}}*time/soft_start));"
                    )?;
                }
                writeln!(text, "        else")?;
            }
            let space = if sea.soft_start > 0.0 { "    " } else { "" };
            for (name, sum) in sums {
                writeln!(text, "        {space}{name} == {sum};")?;
            }
            if sea.soft_start > 0.0 {
                writeln!(text, "        end")?;
            }
        } else {
            force += ";";
        }
        if size.is_some() {
            writeln!(
                text,
                "        assert(abs(z0) <= size/5 && far < 1, ['The body moves by more than a fifth \
                 of ', ...
            'its size; the linear theory is for small motions'], ...
            Action = simscape.enum.assert.action.warn);"
            )?;
        }
        writeln!(text, "        {force}\n    end\nend")
    }
}

/// An estimate of the smallest extent of a body, from its volume under water and
/// its area at the surface: the height or the width of a round body with straight
/// sides, half of it under water. Three digits say enough about it.
pub(crate) fn extent(volume: f64, area: f64) -> Option<f64> {
    let own = (2.0 * volume / area).min(libm::sqrt(area * 4.0 / std::f64::consts::PI));
    (area > 0.0 && own > 0.0).then(|| format!("{own:.2e}").parse().unwrap_or(own))
}

/// Whether a component or a body can have this name.
pub(crate) fn is_name(own: &str) -> bool {
    let mut letters = own.chars();
    letters.next().is_some_and(|own| own.is_ascii_alphabetic())
        && letters.all(|own| own.is_ascii_alphanumeric() || own == '_')
}

/// Text from a file without letters that would end a comment.
pub(crate) fn printable(own: &str) -> String {
    own.chars().filter(|own| !own.is_control()).take(80).collect()
}

/// A parameter with a matrix, whose rows have `columns` numbers.
fn list(
    text: &mut String,
    name: &str,
    values: &[f64],
    columns: usize,
    unit: &str,
) -> std::fmt::Result {
    write!(text, "        {name} = {{[")?;
    for (row, part) in values.chunks(columns).enumerate() {
        if row > 0 {
            write!(text, "; ...\n            ")?;
        }
        for (k, own) in part.iter().enumerate() {
            match k {
                0 => {}
                k if k % LINE == 0 => write!(text, ", ...\n            ")?,
                _ => write!(text, ", ")?,
            }
            // Not `-0.0`.
            write!(text, "{:?}", own + 0.0)?;
        }
    }
    writeln!(text, "], '{unit}'}};")
}
