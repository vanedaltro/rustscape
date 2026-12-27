//! Solids and pictures from files with triangles.
//!
//! The files may come from anywhere. Everything in them is checked before it
//! is used, no number in them decides how much memory is taken, and no other
//! file is opened outside the folder that the caller names.

mod files;
mod given;
mod gltf;
mod obj;
mod parts;
mod stl;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use crate::Shape;
use crate::mass::MassProperties;
use crate::math::{Vector, cross, dot, length, sub};

pub(crate) use files::within;
pub use given::Files;

/// The most triangles of one mesh.
const TRIANGLES: usize = 2_000_000;

/// Corners nearer to each other than this part of the size of a mesh are the
/// same one, if edges would not meet otherwise.
const NEAR: f64 = 1e-6;

/// Triangles that describe a body, with corners in m.
///
/// Reads STL (text and binary), OBJ, and glTF 2.0 (`.gltf` and `.glb`) with
/// all parts of its scene. In glTF, the axis y points upwards; here, z does.
/// Colours, pictures on surfaces and motions in these files are not used.
/// A mesh is a [`Shape::Mesh`] for pictures and contact.
///
/// ```
/// use rustscape_multibody::Mesh;
///
/// // A tetrahedron with edges of 60 mm along the axes, in mm.
/// let text = "v 0 0 0\nv 60 0 0\nv 0 60 0\nv 0 0 60\nf 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n";
/// let mesh = Mesh::read("corner.obj", text.as_bytes(), 0.001)?;
/// // Of steel, it weighs 7850 * 0.06^3 / 6 kg.
/// let mass = mesh.mass_properties(7850.0)?;
/// assert!((mass.mass - 0.2826).abs() < 1e-12);
/// assert!((mass.centre[0] - 0.015).abs() < 1e-15);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Clone)]
pub struct Mesh(Arc<Data>);

struct Data {
    /// What messages call it.
    name: String,
    corners: Vec<Vector>,
    triangles: Vec<[usize; 3]>,
}

impl PartialEq for Mesh {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || self.0.corners == other.0.corners && self.0.triangles == other.0.triangles
    }
}

impl fmt::Debug for Mesh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.0.triangles.len();
        f.debug_struct("Mesh").field("name", &self.0.name).field("triangles", &count).finish()
    }
}

/// Triangles as a file has them, before corners are joined.
#[derive(Debug, Default)]
struct Soup {
    corners: Vec<Vector>,
    triangles: Vec<[usize; 3]>,
}

fn invalid(name: &str, why: impl fmt::Display) -> Diagnostic {
    Diagnostic::error("invalid-mesh", format!("cannot use the mesh `{name}`: {why}"))
}

impl Mesh {
    /// A mesh of triangles whose corners are listed anticlockwise as seen from
    /// outside. `name` is for messages.
    ///
    /// # Errors
    ///
    /// Fails if a triangle has an unknown corner, a coordinate is not finite,
    /// there are no triangles with an area, or more than 2 million.
    pub fn new(
        name: &str,
        corners: Vec<Vector>,
        triangles: Vec<[usize; 3]>,
    ) -> Result<Self, Diagnostic> {
        Self::made(name, Soup { corners, triangles }, [1.0; 3])
    }

    /// Reads a file. `scale` is the length in m that one unit in the file has,
    /// such as 0.001 for a drawing in millimetres; glTF is always in metres, so
    /// its scale is 1. The parts of a `.gltf` file must be in the same folder.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, has more than 100 MiB, is broken, or
    /// is of another kind.
    pub fn open(path: impl AsRef<Path>, scale: f64) -> Result<Self, Diagnostic> {
        let path = path.as_ref();
        let folder = path.parent().filter(|own| !own.as_os_str().is_empty());
        Self::open_within(path, folder.unwrap_or(Path::new(".")), [scale; 3])
    }

    /// As [`open`](Self::open), with the folder in which all parts must be.
    pub(crate) fn open_within(
        path: &Path,
        folder: &Path,
        scale: Vector,
    ) -> Result<Self, Diagnostic> {
        let name = path.display().to_string();
        let bytes = files::read(path)?;
        let next_to = path.parent().unwrap_or(Path::new("."));
        let part = |uri: &str| files::read(&within(folder, next_to, uri)?);
        Self::made(&name, soup(&name, &bytes, &part)?, scale)
    }

    /// As [`open`](Self::open), from files in memory.
    ///
    /// # Errors
    ///
    /// Fails as [`open`](Self::open) does.
    pub fn open_given(
        files: &Files,
        path: impl AsRef<Path>,
        scale: f64,
    ) -> Result<Self, Diagnostic> {
        let path = path.as_ref();
        Self::given(files, path, path.parent().unwrap_or(Path::new("")), [scale; 3])
    }

    /// As [`open_within`](Self::open_within), from files in memory.
    pub(crate) fn given(
        files: &Files,
        path: &Path,
        folder: &Path,
        scale: Vector,
    ) -> Result<Self, Diagnostic> {
        let name = path.display().to_string();
        let bytes = files.read(path)?;
        let next_to = path.parent().unwrap_or(Path::new("."));
        let part =
            |uri: &str| Ok(files.read(&Files::within(folder, next_to, uri)?)?.as_ref().to_vec());
        Self::made(&name, soup(&name, &bytes, &part)?, scale)
    }

    /// Reads the content of a file. The end of `name` says of which kind it is.
    /// A `.gltf` file must have its data inside.
    ///
    /// # Errors
    ///
    /// Fails as [`open`](Self::open) does.
    pub fn read(name: &str, bytes: &[u8], scale: f64) -> Result<Self, Diagnostic> {
        let part = |uri: &str| {
            let text = format!("its data are in another file, `{uri}`");
            Err(invalid(name, text).help("open it with its path instead"))
        };
        Self::made(name, soup(name, bytes, &part)?, [scale; 3])
    }

    /// The same mesh with other lengths along x, y and z. Negative factors
    /// mirror it.
    ///
    /// # Errors
    ///
    /// Fails if a factor is zero or not finite, or the mesh becomes too large.
    pub fn scaled(&self, scale: Vector) -> Result<Self, Diagnostic> {
        let Data { name, corners, triangles } = &*self.0;
        let soup = Soup { corners: corners.clone(), triangles: triangles.clone() };
        Self::made(name, soup, scale)
    }

    fn made(name: &str, soup: Soup, scale: Vector) -> Result<Self, Diagnostic> {
        if !scale.iter().all(|x| x.is_finite() && *x != 0.0) {
            return Err(invalid(name, "its scale must be finite and not zero"));
        }
        let Soup { mut corners, mut triangles } = soup;
        check_count(name, triangles.len())?;
        if triangles.iter().flatten().any(|k| *k >= corners.len()) {
            return Err(invalid(name, "a triangle has a corner that does not exist"));
        }
        for corner in &mut corners {
            // Adding zero makes both zeros the same.
            *corner = std::array::from_fn(|k| corner[k] * scale[k] + 0.0);
        }
        if !corners.iter().flatten().all(|x| x.is_finite() && x.abs() < 1e30) {
            return Err(invalid(name, "a coordinate is not finite or too large"));
        }
        if scale.iter().product::<f64>() < 0.0 {
            for triangle in &mut triangles {
                triangle.swap(1, 2);
            }
        }
        let (corners, triangles) = joined(&corners, triangles);
        if triangles.is_empty() {
            return Err(invalid(name, "it has no triangles with an area"));
        }
        Ok(Self(Arc::new(Data { name: name.to_owned(), corners, triangles })))
    }

    /// What messages call it, usually the path of its file.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Its corners in m, each once.
    #[must_use]
    pub fn corners(&self) -> &[Vector] {
        &self.0.corners
    }

    /// Its triangles, as places in the list of corners.
    #[must_use]
    pub fn triangles(&self) -> &[[usize; 3]] {
        &self.0.triangles
    }

    /// Mass, centre of mass and inertia of a solid body with this surface and
    /// a density in kg/m^3.
    ///
    /// Several closed surfaces count together, and one inside another that
    /// faces the other way is a hole. If all triangles face inwards, they are
    /// taken the other way round.
    ///
    /// # Errors
    ///
    /// Fails if the density is not above zero, if the surface is not closed, or
    /// if a part beside the others faces the other way. The message says where.
    pub fn mass_properties(&self, density: f64) -> Result<MassProperties, Diagnostic> {
        if !(density > 0.0 && density.is_finite()) {
            let text = format!("the density {density} kg/m^3 is not above zero");
            return Err(Diagnostic::error("invalid-argument", text));
        }
        if let Some(gap) = self.gap() {
            return Err(gap);
        }
        let Data { name, corners, triangles } = &*self.0;
        let origin = corners[0];
        let volume = |[a, b, c]: &[usize; 3]| {
            let [a, b, c] = [a, b, c].map(|k| sub(&corners[*k], &origin));
            dot(&a, &cross(&b, &c)) / 6.0
        };
        let volume: f64 = triangles.iter().map(volume).sum();
        if let Some(at) = parts::reversed(corners, triangles, volume) {
            let text = format!(
                "a separate part of it near {} is inside out, and it is no hole in another part",
                place(&at)
            );
            let help = "turn the triangles of this part round in the program that made it";
            return Err(invalid(name, text).help(help));
        }
        let mass = density * volume.abs();
        let own = if volume < 0.0 {
            let turned: Vec<[usize; 3]> = triangles.iter().map(|[a, b, c]| [*a, *c, *b]).collect();
            MassProperties::solid(mass, corners, &turned)
        } else {
            MassProperties::solid(mass, corners, triangles)
        };
        let own = own.map_err(|_| invalid(name, "its surface encloses no volume"))?;
        match own.problem() {
            Some(problem) => Err(invalid(name, format!("{problem}; do its surfaces overlap?"))),
            None => Ok(own),
        }
    }

    /// Where its surface is not closed, if there is such a place.
    fn gap(&self) -> Option<Diagnostic> {
        let Data { name, corners, triangles } = &*self.0;
        let edges = loose(triangles);
        let [from, to, _] = *edges.first()?;
        let between = format!("the edge from {} to {}", place(&corners[from]), place(&corners[to]));
        // Two triangles that go along an edge in the same direction.
        let twisted = edges.iter().all(|[_, _, twice]| *twice == 1);
        let text = if twisted {
            format!(
                "the triangles of the mesh `{name}` do not face the same way: at {between}, both \
                 are listed in the same direction"
            )
        } else {
            format!(
                "the mesh `{name}` is not closed, so it has no volume: {between} belongs to one \
                 triangle, without another one beside it"
            )
        };
        let text = match edges.len() {
            1 => text,
            count => format!("{text}; {count} edges are like this"),
        };
        let help = "close the surface in the program that made it, or give the mass and inertia";
        Some(Diagnostic::error("open-mesh", text).help(help))
    }

    /// Whether every edge has a triangle on each side, so that the mesh has a
    /// volume.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        loose(&self.0.triangles).is_empty()
    }

    /// The hull around it with at most this many corners, and how far those
    /// that are left out stand out in m. `None` if all corners are in a plane.
    pub(crate) fn hull(&self, most: usize) -> Option<(Shape, f64)> {
        let (corners, lost) = crate::polytope::extreme(&self.0.corners, most)?;
        Some((Shape::Hull { corners }, lost))
    }
}

/// How messages write a place.
fn place(own: &Vector) -> String {
    let [x, y, z] = own.map(|x| x * 1e3);
    format!("({x:.6}, {y:.6}, {z:.6}) mm")
}

/// Fails if there are too many triangles for a mesh.
fn check_count(name: &str, count: usize) -> Result<(), Diagnostic> {
    if count > TRIANGLES {
        return Err(invalid(name, format!("it has more than {TRIANGLES} triangles")));
    }
    Ok(())
}

/// Reads one kind of file. `part` opens another file that it names.
fn soup(
    name: &str,
    bytes: &[u8],
    part: &dyn Fn(&str) -> Result<Vec<u8>, Diagnostic>,
) -> Result<Soup, Diagnostic> {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    let found = match ending.as_deref() {
        Some("stl") => stl::read(bytes),
        Some("obj") => obj::read(&plain_text(bytes)),
        Some("gltf" | "glb") => return gltf::read(name, bytes, part),
        _ => {
            let help = "convert it to one of these with a program for 3-D models";
            let why = "only the kinds `.stl`, `.obj`, `.gltf` and `.glb` are known";
            return Err(invalid(name, why).help(help));
        }
    };
    found.map_err(|why| invalid(name, why))
}

/// A text without the mark that some programs put in front, and with the usual
/// ends of lines if it has only those of old computers.
fn plain_text(bytes: &[u8]) -> Cow<'_, [u8]> {
    let own = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if own.contains(&b'\n') || !own.contains(&b'\r') {
        return own.into();
    }
    own.iter().map(|byte| if *byte == b'\r' { b'\n' } else { *byte }).collect()
}

/// Joins corners at the same place and leaves out triangles without an area
/// and corners without a triangle.
fn joined(corners: &[Vector], triangles: Vec<[usize; 3]>) -> (Vec<Vector>, Vec<[usize; 3]>) {
    let mut places: HashMap<[u64; 3], usize> = HashMap::new();
    let mut known = Vec::new();
    // By the order in which triangles use them, so that results do not depend
    // on corners that nothing uses.
    let mut numbers = vec![usize::MAX; corners.len()];
    let mut found: Vec<[usize; 3]> = Vec::with_capacity(triangles.len());
    for triangle in triangles {
        let own = triangle.map(|k| {
            if numbers[k] == usize::MAX {
                let next = known.len();
                numbers[k] = *places.entry(corners[k].map(f64::to_bits)).or_insert(next);
                if numbers[k] == next {
                    known.push(corners[k]);
                }
            }
            numbers[k]
        });
        found.push(own);
    }
    let has_area = |[a, b, c]: &[usize; 3]| a != b && b != c && c != a;
    found.retain(has_area);
    let edges = loose(&found);
    if !edges.is_empty() {
        let to = near(&known, &edges);
        for corner in found.iter_mut().flatten() {
            *corner = to.get(corner).copied().unwrap_or(*corner);
        }
        found.retain(has_area);
    }
    (known, found)
}

/// Corners of loose edges that are almost at the same place as another one,
/// with that one.
fn near(corners: &[Vector], edges: &[[usize; 3]]) -> HashMap<usize, usize> {
    let first = corners[0];
    let size = corners.iter().map(|p| length(&sub(p, &first))).fold(0.0, f64::max);
    let width = NEAR * size;
    if width <= f64::MIN_POSITIVE {
        // So small that squares of its lengths vanish.
        return HashMap::new();
    }
    let mut ends: Vec<usize> = edges.iter().flat_map(|[a, b, _]| [*a, *b]).collect();
    ends.sort_unstable();
    ends.dedup();
    // The numbers are at most 1e6, so nothing is cut off.
    #[allow(clippy::cast_possible_truncation)]
    let cell = |p: &Vector| sub(p, &first).map(|x| (x / width).floor() as i64);
    let mut kept: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut found = HashMap::new();
    for own in ends {
        let [x, y, z] = cell(&corners[own]);
        let beside = (0..27).map(|k| [x + k % 3 - 1, y + k / 3 % 3 - 1, z + k / 9 - 1]);
        let mut others = beside.filter_map(|cell| kept.get(&cell)).flatten();
        let same = others.find(|k| length(&sub(&corners[**k], &corners[own])) <= width);
        if let Some(same) = same {
            found.insert(own, *same);
        } else {
            // Those that are kept are apart, so each cell has only a few.
            kept.entry([x, y, z]).or_default().push(own);
        }
    }
    found
}

/// Edges that are not used once in each direction, sorted, and whether the
/// other direction is missing though two triangles are there.
fn loose(triangles: &[[usize; 3]]) -> Vec<[usize; 3]> {
    let mut edges: Vec<[usize; 3]> = Vec::with_capacity(3 * triangles.len());
    for [a, b, c] in triangles {
        for [from, to] in [[*a, *b], [*b, *c], [*c, *a]] {
            edges.push([from.min(to), from.max(to), usize::from(from > to)]);
        }
    }
    edges.sort_unstable();
    let mut found = Vec::new();
    for group in edges.chunk_by(|a, b| a[..2] == b[..2]) {
        let back = group.iter().filter(|edge| edge[2] == 1).count();
        let there = group.len() - back;
        if back != there {
            let [low, high, _] = group[0];
            let twice = usize::from(group.len() % 2 == 0);
            found.push(if back > there { [high, low, twice] } else { [low, high, twice] });
        }
    }
    found
}
