//! What a file has.

use std::path::Path;

use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, MassProperties};

use crate::records::Records;
use crate::{Solid, tree};

/// How much a file may take. A file that needs more ends in an error.
#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    /// The size of a file in bytes; 100 MiB if nothing else is given.
    pub bytes: u64,
    /// Computing steps for each result of a solid. It is no time, so all
    /// computers decide the same. The usual 200 million took half a minute for
    /// the worst damaged file that was found.
    pub work: u64,
    /// Metres of one unit of length, used instead of what the file says, such
    /// as 0.001 for a file in mm without its unit.
    pub length_unit: Option<f64>,
}

impl Default for Limits {
    fn default() -> Self {
        Self { bytes: 100 << 20, work: 200_000_000, length_unit: None }
    }
}

/// The parts of a STEP file.
///
/// ```
/// # let bytes = include_bytes!("../tests/files/cylinder.step");
/// use rustscape_step::{Feature, Model};
///
/// let model = Model::read("cylinder.step", bytes)?;
/// let solid = &model.parts()[0].solids()[0];
/// // Of steel. The radius is 20 mm and the height 50 mm.
/// let mass = solid.mass_properties(7850.0)?;
/// let expected = 7850.0 * std::f64::consts::PI * 0.02_f64.powi(2) * 0.05;
/// assert!((mass.mass / expected - 1.0).abs() < 1e-9);
/// // A frame on its axis, for a hinge.
/// let hinge = solid.frame("hinge", &Feature::axis([0.0, 0.0, 0.025]))?;
/// assert!((hinge.position[2] - 0.025).abs() < 1e-12);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone)]
pub struct Model {
    schema: String,
    parts: Vec<Part>,
    warnings: Vec<Diagnostic>,
}

/// One part or assembly of a file.
#[derive(Debug, Clone)]
pub struct Part {
    pub(crate) name: String,
    pub(crate) solids: Vec<Solid>,
    pub(crate) children: Vec<Placed>,
    /// The numbers of its shapes in the file.
    pub(crate) shapes: Vec<u64>,
}

/// A part in its place in an assembly.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Its place in the list of [parts](Model::parts).
    pub part: usize,
    /// The name of this copy.
    pub name: String,
    /// Where it is in the assembly.
    pub frame: Frame,
}

impl Model {
    /// Reads a file with the usual [`Limits`].
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be opened, is damaged, is larger than the
    /// limits, or has a solid with a surface that is not known.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Diagnostic> {
        Self::open_with(path, &Limits::default())
    }

    /// Reads a file with other limits.
    ///
    /// # Errors
    ///
    /// Fails as [`open`](Self::open) does.
    pub fn open_with(path: impl AsRef<Path>, limits: &Limits) -> Result<Self, Diagnostic> {
        use std::io::Read as _;
        let name = path.as_ref().display().to_string();
        let fail = |error: std::io::Error| {
            Diagnostic::error("unreadable-file", format!("cannot open `{name}`: {error}"))
        };
        let file = std::fs::File::open(path.as_ref()).map_err(fail)?;
        let mut bytes = Vec::new();
        file.take(limits.bytes.saturating_add(1)).read_to_end(&mut bytes).map_err(fail)?;
        Self::read_with(&name, &bytes, limits)
    }

    /// Reads the content of a file. `name` is for messages.
    ///
    /// # Errors
    ///
    /// Fails as [`open`](Self::open) does.
    pub fn read(name: &str, bytes: &[u8]) -> Result<Self, Diagnostic> {
        Self::read_with(name, bytes, &Limits::default())
    }

    /// Reads the content of a file with other limits.
    ///
    /// # Errors
    ///
    /// Fails as [`open`](Self::open) does.
    pub fn read_with(name: &str, bytes: &[u8], limits: &Limits) -> Result<Self, Diagnostic> {
        let named =
            |own: Diagnostic| Diagnostic { message: format!("`{name}`: {}", own.message), ..own };
        if bytes.len() as u64 > limits.bytes.min(u64::from(u32::MAX - 1)) {
            let text = format!("`{name}` has more than {} bytes", limits.bytes);
            return Err(Diagnostic::error("step-limit", text).help("raise the limit `bytes`"));
        }
        if limits.length_unit.is_some_and(|own| !(own > 1e-12 && own < 1e12)) {
            return Err(Diagnostic::error(
                "invalid-argument",
                "the unit of length is not above zero",
            ));
        }
        let records = Records::read(bytes).map_err(named)?;
        let (parts, warnings) = tree::read(&records, limits).map_err(named)?;
        let warnings = warnings.into_iter().map(named).collect();
        Ok(Self { schema: records.schema, parts, warnings })
    }

    /// The first word of its schema, such as `AUTOMOTIVE_DESIGN` for AP214.
    #[must_use]
    pub fn schema(&self) -> &str {
        &self.schema
    }

    /// All parts and assemblies, each once.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The parts that are in no assembly, as places in the list of parts.
    #[must_use]
    pub fn roots(&self) -> Vec<usize> {
        let mut inside = vec![false; self.parts.len()];
        for child in self.parts.iter().flat_map(|part| &part.children) {
            inside[child.part] = true;
        }
        (0..inside.len()).filter(|part| !inside[*part]).collect()
    }

    /// What was left out of the file or is not known.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }
}

impl Part {
    /// Its name in the file.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its own solids, without those of its children.
    #[must_use]
    pub fn solids(&self) -> &[Solid] {
        &self.solids
    }

    /// The parts of an assembly in their places.
    #[must_use]
    pub fn children(&self) -> &[Placed] {
        &self.children
    }

    /// Mass, centre and inertia of its own solids, all with one density in
    /// kg/m^3.
    ///
    /// # Errors
    ///
    /// Fails as [`Solid::mass_properties`] does.
    pub fn mass_properties(&self, density: f64) -> Result<MassProperties, Diagnostic> {
        self.solids.iter().try_fold(MassProperties::NONE, |sum, own| {
            Ok(sum.joined(&own.mass_properties(density)?))
        })
    }
}
