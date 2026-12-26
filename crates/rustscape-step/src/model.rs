//! What a file has.

use std::path::Path;

use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, MassProperties, Mesh};

use crate::records::Records;
use crate::{Feature, Solid, tree};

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

/// The content of a file, and at most one byte more than is allowed.
pub(crate) fn content(path: &Path, most: u64) -> Result<Vec<u8>, Diagnostic> {
    use std::io::Read as _;
    let fail = |error: std::io::Error| {
        let text = format!("cannot open `{}`: {error}", path.display());
        Diagnostic::error("unreadable-file", text)
    };
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(fail)?;
    file.take(most.saturating_add(1)).read_to_end(&mut bytes).map_err(fail)?;
    Ok(bytes)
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
        let bytes = content(path.as_ref(), limits.bytes)?;
        let name = path.as_ref().display().to_string();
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

    /// Triangles of all its own solids, as [`Solid::mesh`] makes them.
    ///
    /// # Errors
    ///
    /// Fails as [`Solid::mesh`] does, or if the part has no solid.
    pub fn mesh(&self, deviation: Option<f64>) -> Result<Mesh, Diagnostic> {
        if let [own] = &*self.solids {
            return own.mesh(deviation);
        }
        let (mut corners, mut triangles) = (Vec::new(), Vec::new());
        for own in &self.solids {
            let mesh = own.mesh(deviation)?;
            let first = corners.len();
            corners.extend_from_slice(mesh.corners());
            triangles.extend(mesh.triangles().iter().map(|own| own.map(|k| first + k)));
        }
        Mesh::new(&self.name, corners, triangles)
    }

    /// A frame on the feature of one of its solids that is nearest to the
    /// given place. `name` is for messages.
    ///
    /// # Errors
    ///
    /// Fails as [`Solid::frame`] does, or if two solids have different frames
    /// that are equally near.
    pub fn frame(&self, name: &str, feature: &Feature) -> Result<Frame, Diagnostic> {
        let mut best: Option<(Frame, f64)> = None;
        let mut failed = None;
        for own in &self.solids {
            match crate::features::find(own, name, feature) {
                Ok(new) => {
                    let Some(old) = &best else {
                        best = Some(new);
                        continue;
                    };
                    let near = 1e-6 * own.size();
                    let apart = new.0.position.iter().zip(old.0.position);
                    let apart = apart.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                    let turned =
                        new.0.rotation.iter().flatten().zip(old.0.rotation.iter().flatten());
                    let turned = turned.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                    if (new.1 - old.1).abs() <= near && (apart > near || turned > 1e-6) {
                        let text = format!(
                            "two solids of the part `{}` have such a feature equally near to the \
                             frame `{name}` at {}",
                            self.name,
                            crate::place(feature.near)
                        );
                        let help = "give a place that is on only one of them, or a radius";
                        return Err(Diagnostic::error("ambiguous-feature", text).help(help));
                    }
                    if new.1 < old.1 {
                        best = Some(new);
                    }
                }
                Err(own) if own.code.as_deref() == Some("no-feature") => {
                    failed.get_or_insert(own);
                }
                Err(own) => return Err(own),
            }
        }
        best.map(|own| own.0).ok_or_else(|| {
            failed.unwrap_or_else(|| {
                let text = format!("the part `{}` has no solid for the frame `{name}`", self.name);
                Diagnostic::error("no-feature", text)
            })
        })
    }
}
